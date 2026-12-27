use crate::{Action, ModeCmd, effort, show, tools};
use anyhow::{Context, Result, ensure};
use legion::{Agent, Mode, Role, Store, Team, effort::Policy};
use legion_client::profile::DatabaseLease;
#[cfg(unix)]
use legion_client::unix::Live;
#[cfg(unix)]
use legion_protocol::{Command, Reply, project::SettingsOp};
use std::path::Path;

pub(super) enum Config {
    Cold {
        store: Store,
        _lease: DatabaseLease,
    },
    #[cfg(unix)]
    Host(Live),
}
#[cfg(unix)]
fn convert<T: serde::Serialize, U: serde::de::DeserializeOwned>(v: T) -> Result<U> {
    Ok(serde_json::from_value(serde_json::to_value(v)?)?)
}
#[cfg(unix)]
fn save(client: &mut Live, operation: SettingsOp) -> Result<()> {
    let project = client.project();
    let reply = client.call(Command::Settings { project, operation })?;
    ensure!(
        matches!(reply,Reply::Saved{project:id} if id==project),
        "No se confirmó la configuración"
    );
    Ok(())
}
impl Config {
    pub fn snapshot(&mut self) -> Result<(Option<Mode>, Policy)> {
        match self {
            Self::Cold { store, .. } => Ok((store.mode()?, store.effort_policy()?)),
            #[cfg(unix)]
            Self::Host(client) => {
                let project = client.project();
                match client.call(Command::Settings {
                    project,
                    operation: SettingsOp::Get,
                })? {
                    Reply::Settings {
                        project: id,
                        mode,
                        effort,
                    } if id == project => Ok((convert(mode)?, convert(effort)?)),
                    _ => anyhow::bail!("Respuesta de configuración incompatible"),
                }
            }
        }
    }
    fn set_mode(&mut self, mode: &Mode) -> Result<()> {
        match self {
            Self::Cold { store, .. } => store.set_mode(mode),
            #[cfg(unix)]
            Self::Host(client) => save(
                client,
                SettingsOp::SetMode {
                    value: convert(mode)?,
                },
            ),
        }
    }
    pub fn update_effort_policy(
        &mut self,
        edit: impl FnOnce(&mut Policy) -> Result<()>,
    ) -> Result<Policy> {
        match self {
            Self::Cold { store, .. } => store.update_effort_policy(edit),
            #[cfg(unix)]
            Self::Host(_) => {
                let (_, mut policy) = self.snapshot()?;
                let expected = convert(&policy)?;
                edit(&mut policy)?;
                let Self::Host(client) = self else {
                    unreachable!()
                };
                save(
                    client,
                    SettingsOp::CompareEffort {
                        expected,
                        value: convert(&policy)?,
                    },
                )?;
                Ok(policy)
            }
        }
    }
}
pub(super) fn run(mut store: Config, cmd: Action, project: &Path) -> Result<()> {
    match cmd {
        Action::Effort(cmd) => effort::run(&mut store, cmd),
        Action::Mode(cmd) => {
            let saving = !matches!(cmd, ModeCmd::Show);
            let mode = match cmd {
                ModeCmd::Plan => {
                    let mode = store
                        .snapshot()?
                        .0
                        .context("Configura el proyecto con mode direct o mode team")?;
                    return show(&legion_runtime::routing::plan(&mode)?);
                }
                ModeCmd::Show => store.snapshot()?.0,
                ModeCmd::Direct {
                    agent,
                    model,
                    effort,
                    executor_effort,
                    executor,
                    participate,
                } => Some(Mode::Direct {
                    agent,
                    native: model.map(|model| legion::NativeRoles {
                        model,
                        effort,
                        executor_effort,
                        role: if participate || executor.is_none() {
                            Role::Participate
                        } else {
                            Role::CoordinateOnly
                        },
                        executor,
                    }),
                }),
                ModeCmd::Team {
                    coordinator,
                    workers,
                    default_worker,
                    participate,
                } => Some(Mode::Team {
                    team: Team {
                        default_worker: default_worker.map(|w| w.trim().to_ascii_lowercase()),
                        coordinator,
                        workers,
                        role: if participate {
                            Role::Participate
                        } else {
                            Role::CoordinateOnly
                        },
                    },
                }),
            };
            if saving && let Some(m) = &mode {
                legion_runtime::routing::validate(m)?;
                store.set_mode(m)?;
            }
            if let Some(Mode::Team { team }) = &mode {
                show(&serde_json::json!({"config":mode,"eligible":team.eligible()?}))
            } else {
                show(&mode)
            }
        }
        Action::Chat {
            bin,
            check,
            task,
            overrides,
        } => {
            let (mode, mut policy) = store.snapshot()?;
            let mode = mode.context("Elige primero un agente con mode direct <agente>")?;
            let overrides = legion::effort::Levels::from(overrides);
            let mut selected = None;
            if !check && mode.direct_agent()? == Agent::DeepSeek {
                ensure!(
                    task.as_ref().is_some_and(|s| !s.trim().is_empty())
                        && overrides == Default::default(),
                    "DeepSeek Harness requiere chat --task y usa su propio perfil de esfuerzo"
                );
            } else if !check && mode.direct_agent()? == Agent::Claude {
                let automatic = policy.automatic;
                if automatic && task.is_none() {
                    eprintln!(
                        "Sin objetivo inicial. Se mantienen los niveles del perfil. Usa chat --task para calcular el esfuerzo."
                    );
                }
                if !automatic || task.is_some() || overrides != Default::default() {
                    if task.is_none() && automatic {
                        policy = Default::default();
                    }
                    let decision = effort::resolve(
                        &policy,
                        Some(&mode),
                        task.as_deref().unwrap_or("chat"),
                        overrides,
                    )?;
                    if task.is_some() || overrides != Default::default() {
                        eprintln!("{}", serde_json::to_string(&decision)?);
                    }
                    selected = Some(decision.requested);
                }
            } else {
                ensure!(
                    task.is_none() && overrides == Default::default(),
                    "El objetivo y el esfuerzo del chat requieren Claude Code sin --check"
                );
            }
            drop(store);

            tools::launch(project, &mode, bin, check, task.as_deref(), selected)
        }
        _ => unreachable!(),
    }
}
