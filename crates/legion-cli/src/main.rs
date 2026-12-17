#![forbid(unsafe_code)]
mod adapters;
mod backup;
mod cycle;
mod delegate;
mod effort;
mod native;
mod pilot;
mod tools;

use anyhow::{Context, Result, ensure};
use clap::{Parser, Subcommand};
use legion::{Agent, Mode, Role, State, Store, Team, Transition};
use std::{env, fs, path::PathBuf};

#[derive(Parser)]
#[command(name = "legion", version, about = "Motor local de Daedalus")]
struct Cli {
    /// Carpeta del proyecto, por defecto el directorio actual
    #[arg(long, global = true, default_value = ".")]
    project: PathBuf,
    /// Base SQLite alternativa
    #[arg(long, global = true)]
    db: Option<PathBuf>,
    #[command(subcommand)]
    command: Action,
}
#[derive(Subcommand)]
enum Action {
    /// Consulta el proceso local sin abrir la base del proyecto ni invocar modelos
    #[cfg(unix)]
    Ipc {
        /// Ejecuta una tarea de diagnóstico y reanuda el flujo desde su cursor
        #[arg(long)]
        check_stream: bool,
        #[arg(long)]
        profile: Option<PathBuf>,
    },
    /// Copias portables cifradas, identidades y restauración
    #[command(subcommand)]
    Backup(backup::Cmd),
    /// Detecta ejecutables sin iniciar agentes
    Doctor,
    /// Inspecciona los componentes y los comandos sin ejecutarlos
    Discover(cycle::discovery::Request),
    /// Ejecuta la verificación en una copia aislada
    Verify(cycle::discovery::Request),
    /// Ciclo autónomo con aprobación final
    #[command(subcommand)]
    Cycle(cycle::Cmd),
    /// Ajuste automático o manual del esfuerzo por proyecto
    #[command(subcommand)]
    Effort(effort::Cmd),
    /// Prueba D-001 con el perfil local de Claude Code (consume cuota)
    ClaudeTest {
        #[command(flatten)]
        overrides: effort::Overrides,
        #[arg(long)]
        key: String,
    },
    /// OpenCode Go delega un encargo a Claude Code (consume cuota)
    Delegate(delegate::Job),
    /// Guarda o consulta el modo del proyecto
    #[command(subcommand)]
    Mode(ModeCmd),
    /// Abre la CLI interactiva del agente directo en la terminal actual
    Chat {
        /// Primer mensaje de Claude Code. En automático define el esfuerzo de la sesión
        #[arg(long, conflicts_with = "check")]
        task: Option<String>,
        #[command(flatten)]
        overrides: effort::Overrides,
        /// Ruta absoluta de confianza para esta sesión
        #[arg(long)]
        bin: Option<PathBuf>,
        /// Consulta la versión sin abrir una conversación
        #[arg(long)]
        check: bool,
    },
    /// Registra y administra objetivos locales
    #[command(subcommand)]
    Goal(GoalCmd),
    /// Eventos de un objetivo
    History { id: i64 },
    /// Relaciones del grafo de una ejecución
    Memory {
        id: i64,
        #[arg(long, default_value = "D-001")]
        origin: String,
        #[arg(long, default_value_t = 3)]
        depth: u8,
    },
    /// Guarda una relación explícita en la memoria del proyecto
    Remember {
        source: String,
        relation: String,
        target: String,
    },
    /// Busca recuerdos y vecinos en el proyecto sin llamar a agentes
    Recall {
        query: String,
        #[arg(long, default_value_t = 2)]
        hops: u8,
        #[arg(long, default_value_t = 12)]
        limit: usize,
        #[arg(long, default_value_t = 2048)]
        bytes: usize,
    },
    /// Retira un recuerdo del grafo y su índice. Conserva el historial de ejecución
    Forget { id: i64 },
    /// Ejecuta la prueba local D-001 con Cabra en una copia temporal
    Pilot {
        #[arg(long)]
        key: Option<String>,
    },
}

#[derive(Subcommand)]
enum ModeCmd {
    Show,
    /// Un único agente sin coordinador. Opciones: codex, claude, antigravity, opencode
    Direct {
        agent: Agent,
        /// Modelo principal de Claude Code
        #[arg(long)]
        model: Option<String>,
        /// Esfuerzo del modelo principal o único (low, medium, high, xhigh, max)
        #[arg(long, requires = "model")]
        effort: Option<legion::Effort>,
        /// Esfuerzo del ejecutor, independiente del principal
        #[arg(long, requires = "executor")]
        executor_effort: Option<legion::Effort>,
        /// Modelo del subagente nativo de Claude Code
        #[arg(long, requires = "model")]
        executor: Option<String>,
        /// Permite al principal implementar junto al subagente
        #[arg(long, requires = "executor")]
        participate: bool,
    },
    /// Configura el reparto. Repite --worker para añadir perfiles
    Team {
        #[arg(long)]
        coordinator: String,
        #[arg(long = "worker")]
        workers: Vec<String>,
        #[arg(long)]
        participate: bool,
    },
}
#[derive(Subcommand)]
enum GoalCmd {
    Add {
        objective: String,
        #[arg(long)]
        key: Option<String>,
    },
    List,
    Pause {
        id: i64,
    },
    Resume {
        id: i64,
    },
    Cancel {
        id: i64,
    },
}

fn default_db() -> Result<PathBuf> {
    let dir = if cfg!(target_os = "macos") {
        env::var_os("HOME").map(|p| PathBuf::from(p).join("Library/Application Support"))
    } else if cfg!(windows) {
        env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else {
        env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/share")))
    }
    .context("Indica el archivo SQLite mediante --db")?;
    Ok(dir.join("Daedalus/legion.sqlite3"))
}

fn show(value: &impl serde::Serialize) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    #[cfg(unix)]
    if let Action::Ipc {
        profile,
        check_stream,
    } = cli.command
    {
        let path = match profile {
            Some(path) => path,
            None => default_db()?.with_file_name("ipc"),
        };
        return show(&legion_host::unix::diagnose(&path, check_stream)?);
    }
    if matches!(cli.command, Action::Doctor) {
        tools::doctor();
        return Ok(());
    }
    match cli.command {
        Action::Discover(req) => {
            return cycle::discovery::run(&cli.project.canonicalize()?, req, false);
        }
        Action::Verify(req) => {
            return cycle::discovery::run(&cli.project.canonicalize()?, req, true);
        }
        _ => {}
    }
    let path = match cli.db {
        Some(p) => p,
        None => default_db()?,
    };
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    if let Action::Backup(cmd) = cli.command {
        return backup::run(cmd, &path, &cli.project);
    }
    let mut store = Store::open(&path, &cli.project)?;
    match cli.command {
        #[cfg(unix)]
        Action::Ipc { .. } => unreachable!(),
        Action::Backup(_) | Action::Doctor | Action::Discover(_) | Action::Verify(_) => {
            unreachable!()
        }
        Action::Cycle(cmd) => cycle::run(&mut store, &cli.project.canonicalize()?, cmd),
        Action::ClaudeTest { key, overrides } => native::run(&mut store, &key, overrides.into()),
        Action::Effort(cmd) => effort::run(&mut store, cmd),
        Action::Delegate(job) => delegate::run(&mut store, job),
        Action::Mode(cmd) => {
            let saving = !matches!(cmd, ModeCmd::Show);
            let mode = match cmd {
                ModeCmd::Show => store.mode()?,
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
                    participate,
                } => Some(Mode::Team {
                    team: Team {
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
            let mode = store
                .mode()?
                .context("Elige primero un agente con mode direct <agente>")?;
            let overrides = legion::effort::Levels::from(overrides);
            let mut selected = None;
            if !check && mode.direct_agent()? == Agent::Claude {
                let mut policy = store.effort_policy()?;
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
            tools::launch(&cli.project, &mode, bin, check, task.as_deref(), selected)
        }
        Action::Goal(cmd) => match cmd {
            GoalCmd::List => show(&store.list()?),
            GoalCmd::Add { objective, key } => show(&store.add(&objective, key.as_deref())?),
            GoalCmd::Pause { id } => show(&store.change(id, Transition::Pause)?),
            GoalCmd::Resume { id } => show(&store.change(id, Transition::Resume)?),
            GoalCmd::Cancel { id } => show(&store.change(id, Transition::Cancel)?),
        },
        Action::History { id } => show(&store.history(id)?),
        Action::Remember {
            source,
            relation,
            target,
        } => show(&store.remember(&source, &relation, &target)?),
        Action::Recall {
            query,
            hops,
            limit,
            bytes,
        } => {
            println!(
                "{}",
                serde_json::to_string(&store.recall(&query, hops, limit, bytes)?)?
            );
            Ok(())
        }
        Action::Forget { id } => store.forget(id),
        Action::Memory { id, origin, depth } => show(&store.memory(id, &origin, depth)?),
        Action::Pilot { key } => {
            let (goal, started) = store.run_pilot(pilot::OBJECTIVE, key.as_deref(), pilot::run)?;
            println!(
                "#{} · {} · {}",
                goal.id,
                goal.state.name(),
                if started {
                    "ejecutado"
                } else {
                    "recuperado sin repetir"
                }
            );
            if let Some(event) = store.history(goal.id)?.last() {
                println!("{}", event.detail);
            }
            ensure!(
                goal.state == State::Review,
                "Piloto sin resultado verificable"
            );
            Ok(())
        }
    }
}
