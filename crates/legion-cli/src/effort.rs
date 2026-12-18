use crate::show;
use anyhow::{Result, bail};
use clap::{Args, Subcommand};
use legion::{
    Agent, Effort, Mode, Store,
    effort::{Decision, Levels, Scale},
};

#[derive(Args, Debug, Clone, Copy, Default)]
pub struct Overrides {
    /// Fija el esfuerzo principal para este encargo
    #[arg(long)]
    effort: Option<Effort>,
    /// Fija el esfuerzo del ejecutor para este encargo
    #[arg(long)]
    executor_effort: Option<Effort>,
}
impl From<Overrides> for Levels {
    fn from(v: Overrides) -> Self {
        Self {
            effort: v.effort,
            executor_effort: v.executor_effort,
        }
    }
}

#[derive(Subcommand)]
pub enum Cmd {
    /// Consulta la política guardada en esta carpeta
    Show,
    /// Elige el nivel según el objetivo, de simple a complejo
    Auto {
        /// Tres niveles ordenados, por ejemplo low,medium,high. default omite el parámetro
        #[arg(long)]
        levels: Option<Scale>,
        /// Escala propia del ejecutor, por ejemplo low,low,medium
        #[arg(long, conflicts_with = "same_levels")]
        executor_levels: Option<Scale>,
        /// Vuelve a compartir la escala con el principal
        #[arg(long)]
        same_levels: bool,
    },
    /// Restaura los niveles del perfil o guarda niveles fijos para el proyecto
    Manual {
        /// Descarta los niveles fijos del proyecto y vuelve a los del perfil
        #[arg(long,conflicts_with_all=["effort","executor_effort"])]
        profile: bool,
        #[arg(long)]
        effort: Option<Effort>,
        #[arg(long)]
        executor_effort: Option<Effort>,
    },
    /// Calcula el esfuerzo sin iniciar agentes ni consumir cuota
    Preview {
        task: String,
        #[command(flatten)]
        overrides: Overrides,
    },
}
pub fn run(store: &mut crate::settings::Config, cmd: Cmd) -> Result<()> {
    let policy = match cmd {
        Cmd::Show => return show(&store.snapshot()?.1),
        Cmd::Preview { task, overrides } => {
            let (mode, policy) = store.snapshot()?;
            return show(&resolve(&policy, mode.as_ref(), &task, overrides.into())?);
        }
        Cmd::Auto {
            levels,
            executor_levels,
            same_levels,
        } => store.update_effort_policy(move |policy| {
            policy.automatic = true;
            if let Some(levels) = levels {
                policy.levels = levels;
            }
            if same_levels || executor_levels.is_some() {
                policy.executor_levels = executor_levels;
            }
            Ok(())
        })?,
        Cmd::Manual {
            profile,
            effort,
            executor_effort,
        } => store.update_effort_policy(move |policy| {
            policy.automatic = false;
            policy.manual.update(
                Levels {
                    effort,
                    executor_effort,
                },
                profile,
            );
            Ok(())
        })?,
    };
    show(&policy)
}

pub fn decide(
    store: &Store,
    mode: Option<&Mode>,
    task: &str,
    overrides: Levels,
) -> Result<Decision> {
    resolve(&store.effort_policy()?, mode, task, overrides)
}
pub fn resolve(
    policy: &legion::effort::Policy,
    mode: Option<&Mode>,
    task: &str,
    overrides: Levels,
) -> Result<Decision> {
    let (profile, has_executor) = match mode {
        Some(Mode::Direct {
            agent: Agent::Claude,
            native: Some(r),
        }) => (
            Levels {
                effort: r.effort,
                executor_effort: r.executor_effort,
            },
            r.executor.is_some(),
        ),
        Some(Mode::Direct {
            agent: Agent::Claude,
            native: None,
        }) => (Levels::default(), false),
        Some(Mode::Direct { .. }) => {
            bail!("Este adaptador directo no admite ajustes de esfuerzo en Legion")
        }
        Some(Mode::Team { team }) => (Levels::default(), !team.eligible()?.is_empty()),
        None => (Levels::default(), false),
    };
    policy.decide(task, profile, overrides, has_executor)
}
