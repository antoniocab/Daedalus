#![forbid(unsafe_code)]
mod adapters;
mod backup;
mod cycle;
mod delegate;
#[cfg(unix)]
mod desktop;
mod effort;
#[cfg(unix)]
mod instances;
#[cfg(unix)]
mod live;
mod native;
mod pilot;
mod relay_demo;
mod settings;
#[cfg(unix)]
mod terminal;
mod thread;
mod tools;
mod versions;

use anyhow::{Result, ensure};
use clap::{Parser, Subcommand};
use legion::{Agent, State, Store, Transition};
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "legion", version, about = "Motor local de Daedalus")]
struct Cli {
    /// Carpeta del proyecto, por defecto el directorio actual
    #[arg(long, global = true, default_value = ".")]
    project: PathBuf,
    /// Base SQLite alternativa
    #[arg(long, global = true)]
    db: Option<PathBuf>,
    /// Perfil privado de un host activo. Exige conexión, sin acceso directo a SQLite.
    #[cfg(unix)]
    #[arg(long, global = true)]
    host_profile: Option<PathBuf>,
    #[command(subcommand)]
    command: Action,
}
#[derive(Subcommand)]
enum Action {
    /// Explora o guarda textos con un permiso de archivos por stdin
    #[cfg(unix)]
    #[command(subcommand)]
    Files(live::Files),
    /// Abre o revela un archivo local y prueba Computer Use en un simulador
    #[cfg(unix)]
    #[command(subcommand)]
    Desktop(desktop::Cmd),
    /// Gestiona instancias usando un permiso de --issue-instances por stdin
    #[cfg(unix)]
    #[command(subcommand)]
    Instances(instances::Cmd),
    /// Cuota por perfil. Por defecto lee solo la caché local
    #[cfg(unix)]
    #[command(name = "/usage", visible_alias = "usage")]
    Usage {
        #[arg(long,value_parser=["codex","opencode","claude"])]
        refresh: Option<String>,
    },
    /// Consulta o modifica Git con el permiso correspondiente por stdin
    #[cfg(unix)]
    #[command(subcommand)]
    Git(live::Git),
    /// Abre una shell interactiva del proyecto con --issue-terminal por stdin
    #[cfg(unix)]
    Terminal {
        #[arg(long)]
        shell: Option<String>,
    },
    /// Hilos persistentes de Legion con historial local
    #[command(subcommand)]
    Thread(thread::Cmd),
    #[cfg(unix)]
    #[command(hide = true)]
    CycleWorker,
    #[cfg(unix)]
    #[command(hide = true)]
    ChatWorker,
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
    /// D-005 y D-006 en una base temporal, sin cuentas ni modelos externos
    RelayDemo,
    /// Simula instancias y cuotas con un escenario JSON por stdin, sin usar modelos
    QuotaSimulate,
    /// Capacidades e inventario local. Solo --versions ejecuta las CLI
    Providers {
        adapter: Option<String>,
        /// Inventario de rutas locales sin ejecutar proveedores
        #[arg(long,conflicts_with_all=["adapter","role","check","versions"])]
        installed: bool,
        /// Ejecuta --version de las CLI locales detectadas sin abrir un proyecto
        #[arg(long,conflicts_with_all=["adapter","role","check"])]
        versions: bool,
        /// direct, chat, cycle_coordinator, executor, reviewer o tool_coordinator
        #[arg(long)]
        role: Option<String>,
        /// Busca la CLI sin ejecutarla. Rol predeterminado chat.
        #[arg(long, requires = "adapter")]
        check: bool,
        #[arg(long, requires = "check")]
        model: Option<String>,
        #[arg(long, requires = "check")]
        effort: Option<String>,
    },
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
        /// Mensaje inicial de Claude Code o tarea directa para DeepSeek Harness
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
    /// Objetivos autónomos del host. Usa /goal "objetivo" con las opciones de run
    #[command(name = "/goal", subcommand)]
    Autonomous(Autonomous),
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
    /// Muestra las rutas permitidas por la configuración sin llamar a agentes
    Plan,
    Show,
    /// Un único agente sin coordinador. Opciones: codex, claude, antigravity, opencode, deepseek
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
        /// Ejecutor preferido del equipo para ciclos, salvo --worker en la tarea
        #[arg(long)]
        default_worker: Option<String>,
        #[arg(long)]
        participate: bool,
    },
}
#[derive(Subcommand)]
enum Autonomous {
    /// Planifica, ejecuta, comprueba y corrige con presupuesto limitado
    Run(Box<cycle::Job>),
    /// Consulta los eventos del objetivo
    Status { id: i64 },
    /// Espera al siguiente punto de control
    Pause { id: i64 },
    /// Autoriza el plan o reanuda una pausa
    Resume { id: i64 },
    /// Detiene la ejecución y conserva el historial
    #[command(visible_alias = "clear")]
    Cancel { id: i64 },
    /// Consulta la propuesta final
    Show { id: i64 },
}
impl Autonomous {
    fn action(self) -> Action {
        use cycle::Cmd;
        Action::Cycle(match self {
            Self::Run(mut job) => {
                job.autonomous = true;
                Cmd::Run(job)
            }
            Self::Status { id } => return Action::History { id },
            Self::Pause { id } => Cmd::Pause { id },
            Self::Resume { id } => Cmd::Continue { id },
            Self::Cancel { id } => Cmd::Cancel { id },
            Self::Show { id } => Cmd::Show { id },
        })
    }
}

// Recognize the shorthand only at the CLI command position. Never parse
// message bodies, clipboard text, completions or model responses as commands.
fn arguments(mut args: Vec<std::ffi::OsString>) -> Vec<std::ffi::OsString> {
    let mut i = 1;
    while let Some(arg) = args.get(i).and_then(|s| s.to_str()) {
        match arg {
            "--project" | "--db" | "--host-profile" => i += 2,
            s if s.starts_with("--project=")
                || s.starts_with("--db=")
                || s.starts_with("--host-profile=") =>
            {
                i += 1
            }
            "/goal" => {
                if let Some(task) = args.get(i + 1).and_then(|s| s.to_str())
                    && !matches!(
                        task,
                        "run"
                            | "status"
                            | "pause"
                            | "resume"
                            | "cancel"
                            | "clear"
                            | "show"
                            | "help"
                            | "-h"
                            | "--help"
                    )
                {
                    args.insert(i + 1, "run".into());
                }
                break;
            }
            _ => break,
        }
    }
    args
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

use legion_host::profile::{DatabaseLease, default_db};

fn show(value: &impl serde::Serialize) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}

fn main() -> Result<()> {
    let mut cli = Cli::parse_from(arguments(std::env::args_os().collect()));
    if let Action::Autonomous(op) = cli.command {
        cli.command = op.action();
    }
    if matches!(cli.command, Action::QuotaSimulate) {
        use std::io::Read;
        let mut data = Vec::new();
        std::io::stdin().take(1_048_577).read_to_end(&mut data)?;
        ensure!(data.len() <= 1_048_576, "Escenario demasiado grande");
        return show(&legion::quota::simulate(serde_json::from_slice(&data)?)?);
    }
    if matches!(cli.command, Action::RelayDemo) {
        return relay_demo::run();
    }
    #[cfg(unix)]
    if matches!(cli.command, Action::ChatWorker) {
        return thread::provider::worker();
    }
    #[cfg(unix)]
    if matches!(cli.command, Action::CycleWorker) {
        return cycle::worker();
    }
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
        return show(&legion_host::unix::diagnose(
            &path,
            cli.db.as_deref(),
            check_stream,
        )?);
    }
    if let Action::Providers {
        adapter,
        installed,
        versions,
        role,
        check,
        model,
        effort,
    } = cli.command
    {
        if installed || versions {
            #[cfg(unix)]
            ensure!(
                cli.host_profile.is_none(),
                "El inventario es local. Omite --host-profile"
            );
            return show(&versions::inventory(versions));
        }
        use legion_protocol::providers::{Probe, Role};
        let role: Option<Role> = role
            .map(|r| serde_json::from_value(serde_json::Value::String(r)))
            .transpose()
            .map_err(|_| legion_protocol::ErrorCode::InvalidRequest)?;
        if check {
            let query = Probe {
                adapter: adapter.ok_or(legion_protocol::ErrorCode::InvalidRequest)?,
                role: role.unwrap_or(Role::Chat),
                model,
                effort,
            };
            #[cfg(unix)]
            if let Some(p) = cli.host_profile.as_deref() {
                return show(&legion_host::unix::check_provider(
                    p,
                    cli.db.as_deref(),
                    query,
                )?);
            }
            return show(&legion_host::adapters::inspect(&query)?);
        }
        use legion_protocol::providers::BUILTIN;
        #[cfg(unix)]
        let remote = cli
            .host_profile
            .as_deref()
            .map(|p| legion_host::unix::providers(p, cli.db.as_deref()))
            .transpose()?;
        #[cfg(not(unix))]
        let remote: Option<legion_protocol::providers::Catalog> = None;
        let catalog = remote.as_ref().unwrap_or(&BUILTIN);
        if let Some(role) = role {
            if let Some(id) = adapter {
                return show(catalog.require(&id, role)?);
            }
            let ids: Vec<_> = catalog
                .profiles
                .iter()
                .filter(|(_, p)| p.supports(role))
                .map(|(id, _)| id)
                .collect();
            return show(&ids);
        }
        return match adapter {
            Some(id) => show(
                catalog
                    .profiles
                    .get(&id)
                    .ok_or(legion_protocol::ErrorCode::UnknownProvider)?,
            ),
            None => show(catalog),
        };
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
        #[cfg(unix)]
        None if cli.host_profile.is_some() => {
            legion_host::unix::selected_db(cli.host_profile.as_deref().unwrap(), None)?
        }
        None => default_db()?,
    };
    // Commands that never open SQLite must remain usable with a running host.
    if let Action::Backup(cmd @ (backup::Cmd::Keygen { .. } | backup::Cmd::Inspect(_))) =
        cli.command
    {
        return backup::run(cmd, &path, &cli.project);
    }
    // Acquire before Store::open, including migrations and backup restore.
    #[cfg(unix)]
    if let Some(profile) = cli.host_profile.as_deref() {
        return live::dispatch(&path, Some(profile), &cli.project, cli.command);
    }
    #[cfg(unix)]
    if matches!(
        cli.command,
        Action::Usage { .. }
            | Action::Instances(_)
            | Action::Desktop(_)
            | Action::Terminal { .. }
            | Action::Git(_)
            | Action::Files(_)
            | Action::Thread(thread::Cmd::Watch { .. })
    ) {
        // A subscriber has no reason to create a database or run migrations.
        return live::dispatch(&path, None, &cli.project, cli.command);
    }
    let lease = match DatabaseLease::cold(&path) {
        Ok(lease) => lease,
        #[cfg(unix)]
        Err(e)
            if e.downcast_ref::<legion_protocol::ErrorCode>()
                == Some(&legion_protocol::ErrorCode::ProfileBusy) =>
        {
            return live::dispatch(&path, None, &cli.project, cli.command);
        }
        Err(e) => return Err(e),
    };
    if let Action::Backup(cmd) = cli.command {
        return backup::run(cmd, lease.path(), &cli.project);
    }
    let mut store = Store::open(lease.path(), &cli.project)?;
    match cli.command {
        #[cfg(unix)]
        Action::Usage { .. }
        | Action::Instances(_)
        | Action::Desktop(_)
        | Action::Terminal { .. }
        | Action::Git(_)
        | Action::Files(_)
        | Action::Ipc { .. }
        | Action::CycleWorker
        | Action::ChatWorker => {
            unreachable!()
        }
        Action::Backup(_)
        | Action::Providers { .. }
        | Action::QuotaSimulate
        | Action::RelayDemo
        | Action::Doctor
        | Action::Discover(_)
        | Action::Verify(_) => {
            unreachable!()
        }
        Action::Thread(cmd) => thread::run(&mut store, &cli.project.canonicalize()?, cmd),
        Action::Autonomous(_) => unreachable!(),
        Action::Cycle(cmd) => cycle::run(&mut store, &cli.project.canonicalize()?, cmd),
        Action::ClaudeTest { key, overrides } => native::run(&mut store, &key, overrides.into()),
        Action::Delegate(job) => delegate::run(&mut store, job),
        cmd @ (Action::Mode(_) | Action::Chat { .. } | Action::Effort(_)) => settings::run(
            settings::Config::Cold {
                store,
                _lease: lease,
            },
            cmd,
            &cli.project,
        ),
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
            if goal.state == State::Review {
                println!("{}", store.pilot_review(goal.id)?);
            } else if let Some(event) = store.history(goal.id)?.last() {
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

#[test]
fn goal_shorthand_is_only_recognized_at_command_position() {
    fn parse(args: &[&str]) -> Vec<std::ffi::OsString> {
        arguments(args.iter().map(Into::into).collect())
    }
    for args in [
        &["legion", "goal", "add", "/goal", "other"][..],
        &["legion", "thread", "send", "1", "/goal", "resume"][..],
        &["legion", "--project", "/goal", "history", "1"][..],
        &["legion", "/goal", "resume", "1"][..],
        &["legion", "/goal", "run", "pause"][..],
    ] {
        assert_eq!(parse(args), args);
    }
    assert_eq!(
        parse(&["legion", "--project=demo", "/goal", "fix value"]),
        ["legion", "--project=demo", "/goal", "run", "fix value"]
    );
}
