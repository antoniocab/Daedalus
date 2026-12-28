#![forbid(unsafe_code)]
#[cfg(unix)]
mod journal;
#[cfg(unix)]
mod server;
#[cfg(unix)]
mod workspace;
#[cfg(unix)]
fn main() -> anyhow::Result<()> {
    // Workers are isolated processes with a private stdin channel. Dispatch
    // before acquiring a lease so a child never opens its parent's catalog.
    let mut args = std::env::args_os().skip(1);
    let first = args.next();
    let second = args.next();
    match (
        first.as_deref().and_then(|a| a.to_str()),
        second.as_deref().and_then(|a| a.to_str()),
        args.next(),
    ) {
        (Some("ollama-guard"), None, None) if second.is_none() => {
            return legion_runtime::api::ollama_guard();
        }
        (Some("provider-guard"), None, None) if second.is_none() => {
            return Ok(legion_runtime::inference::provider_guard()?);
        }
        (Some("cycle-worker"), None, None) if second.is_none() => {
            return legion_runtime::cycle::worker();
        }
        (Some("chat-worker"), None, None) if second.is_none() => {
            return legion_runtime::chat::worker();
        }
        (Some("providers"), Some(probe @ ("--installed" | "--versions")), None) => {
            serde_json::to_writer(
                std::io::stdout().lock(),
                &legion_runtime::versions::inventory(probe == "--versions"),
            )?;
            return Ok(());
        }
        _ => {}
    }
    match run() {
        Err(e)
            if e.downcast_ref::<legion_protocol::ErrorCode>()
                == Some(&legion_protocol::ErrorCode::ProfileBusy) =>
        {
            eprintln!("{e}");
            std::process::exit(75)
        }
        result => result,
    }
}
#[cfg(unix)]
fn run() -> anyhow::Result<()> {
    use clap::Parser;
    #[derive(Parser)]
    struct Args {
        #[arg(long)]
        profile: std::path::PathBuf,
        /// Autoriza lecturas y reanudaciones automáticas de /goal --quota en esta raíz
        #[arg(long,conflicts_with_all=["chat_db","issue_approval"])]
        quota_root: Vec<std::path::PathBuf>,
        /// Print a single-use controller ticket to the launching desktop's private pipe.
        #[arg(long,conflicts_with_all=["chat_db","issue_approval"])]
        issue_desktop: bool,
        /// Pace local Cabra chunks for streaming and reconnection exercises.
        #[arg(long,default_value_t=0,value_parser=clap::value_parser!(u64).range(0..=500))]
        cabra_delay_ms: u64,
        /// Database reserved for the whole host lifetime.
        #[arg(long, conflicts_with = "chat_db")]
        db: Option<std::path::PathBuf>,
        /// Emit a one-use capability for a diagnostic acknowledgement only.
        #[arg(long)]
        issue_approval: bool,
        /// Allow read-only chat streaming for a single project in this database.
        #[arg(long, requires = "chat_project")]
        chat_db: Option<std::path::PathBuf>,
        #[arg(long, requires = "chat_db")]
        chat_project: Option<uuid::Uuid>,
        /// Print a one-use ticket for one external chat turn.
        #[arg(long,action=clap::ArgAction::Count,conflicts_with_all=["chat_db","issue_approval","issue_cycle"])]
        issue_chat: u8,
        /// One ticket per flag. Each permits run, approve, apply or approve+apply.
        #[arg(long,conflicts_with_all=["issue_approval","chat_db"],value_parser=["run","approve","apply","approve+apply"])]
        issue_cycle: Vec<String>,
        /// One single-session file ticket per root. Read only.
        #[arg(long, conflicts_with_all=["chat_db","issue_approval"])]
        issue_files: Vec<std::path::PathBuf>,
        /// One single-session ticket to read and save existing text in a root.
        #[arg(long, conflicts_with_all=["chat_db","issue_approval"])]
        issue_edit: Vec<std::path::PathBuf>,
        /// One single-session read-only Git ticket per repository root.
        #[arg(long, conflicts_with_all=["chat_db","issue_approval"])]
        issue_git: Vec<std::path::PathBuf>,
        /// One interactive shell as this user. The directory is not a sandbox.
        #[arg(long,conflicts_with_all=["chat_db","issue_approval"])]
        issue_terminal: Vec<std::path::PathBuf>,
        /// Concede gestión del registro de instancias de una raíz, sin permiso de ejecución
        #[arg(long,conflicts_with_all=["chat_db","issue_approval"])]
        issue_instances: Vec<std::path::PathBuf>,
        /// Consulta la caché de cuotas del proyecto sin contactar proveedores
        #[arg(long,conflicts_with_all=["chat_db","issue_approval"])]
        issue_usage: Vec<std::path::PathBuf>,
        /// Autoriza una actualización de cuota para un proveedor registrado
        #[arg(long,conflicts_with_all=["chat_db","issue_approval"])]
        issue_usage_refresh: Vec<std::path::PathBuf>,
        /// Allow one external document open in this project.
        #[arg(long,conflicts_with_all=["chat_db","issue_approval"])]
        issue_open: Vec<std::path::PathBuf>,
        /// Allow one reveal in the local file manager.
        #[arg(long,conflicts_with_all=["chat_db","issue_approval"])]
        issue_reveal: Vec<std::path::PathBuf>,
        /// Allow one simulated clock session. No real desktop input.
        #[arg(long,conflicts_with_all=["chat_db","issue_approval"])]
        issue_simulation: Vec<std::path::PathBuf>,
        /// One attempt to stage a single path.
        #[arg(long, conflicts_with_all=["chat_db","issue_approval"])]
        issue_stage: Vec<std::path::PathBuf>,
        /// One attempt to unstage a single change.
        #[arg(long, conflicts_with_all=["chat_db","issue_approval"])]
        issue_unstage: Vec<std::path::PathBuf>,
        /// One attempt to commit the reviewed index.
        #[arg(long, conflicts_with_all=["chat_db","issue_approval"])]
        issue_commit: Vec<std::path::PathBuf>,
        /// One attempt to publish the reviewed HEAD.
        #[arg(long, conflicts_with_all=["chat_db","issue_approval"])]
        issue_publish: Vec<std::path::PathBuf>,
    }
    let args = Args::parse();
    let Some(transport) = legion_client::unix::Local::bind(
        &args.profile,
        args.db.as_deref().or(args.chat_db.as_deref()),
    )?
    else {
        return Ok(());
    };
    use legion_protocol::capabilities::{Capabilities, EngineCapability};
    let mut tickets = std::collections::HashMap::new();
    if args.issue_desktop {
        use std::os::{fd::AsFd, unix::fs::FileTypeExt};
        let output = std::fs::File::from(std::io::stdout().as_fd().try_clone_to_owned()?);
        anyhow::ensure!(
            output.metadata()?.file_type().is_fifo(),
            "El cliente debe capturar el permiso por una tubería privada"
        );
        let key = uuid::Uuid::new_v4();
        let mut grant = Capabilities::default();
        grant.engine.insert(EngineCapability::SessionControl);
        tickets.insert(key, (grant, None));
        println!("{key}");
    }
    if args.issue_approval {
        let mut grant = Capabilities::default();
        grant.permissions.approve = true;
        tickets.insert(uuid::Uuid::new_v4(), (grant, None));
    }
    for _ in 0..args.issue_chat {
        let key = uuid::Uuid::new_v4();
        let mut grant = Capabilities::default();
        grant.engine.insert(EngineCapability::ExternalChat);
        tickets.insert(key, (grant, None));
        println!("{key}");
    }
    for name in &args.issue_cycle {
        let mut grant = Capabilities::default();
        if name == "run" {
            grant.engine.insert(EngineCapability::RunCycles);
        } else {
            grant.engine.insert(EngineCapability::Decisions);
            grant.permissions.approve = matches!(name.as_str(), "approve" | "approve+apply");
            grant.permissions.apply = matches!(name.as_str(), "apply" | "approve+apply");
        }
        let key = uuid::Uuid::new_v4();
        tickets.insert(key, (grant, None));
        println!("{key}");
    }
    for (paths, cap) in [
        (&args.issue_files, EngineCapability::Files),
        (&args.issue_edit, EngineCapability::FileWrite),
        (&args.issue_git, EngineCapability::Git),
        (&args.issue_terminal, EngineCapability::Terminal),
        (&args.issue_instances, EngineCapability::Instances),
        (&args.issue_usage, EngineCapability::Usage),
        (&args.issue_usage_refresh, EngineCapability::RefreshUsage),
    ] {
        for path in paths {
            let root =
                workspace::files::Root::open(path, &args.profile, transport.database_path())?;
            let mut grant = Capabilities::default();
            grant.engine.insert(cap);
            if cap == EngineCapability::FileWrite {
                grant.engine.insert(EngineCapability::Files);
            }
            let key = uuid::Uuid::new_v4();
            tickets.insert(key, (grant, Some(root)));
            println!("{key}");
        }
    }
    use legion_protocol::capabilities::DesktopCapability as Desktop;
    for (paths, cap) in [
        (&args.issue_open, Desktop::OpenExternal),
        (&args.issue_reveal, Desktop::Reveal),
        (&args.issue_simulation, Desktop::ComputerUse),
    ] {
        for path in paths {
            let root =
                workspace::files::Root::open(path, &args.profile, transport.database_path())?;
            let mut grant = Capabilities::default();
            grant.desktop.insert(cap);
            let key = uuid::Uuid::new_v4();
            tickets.insert(key, (grant, Some(root)));
            println!("{key}");
        }
    }
    use legion_protocol::git::MutationKind;
    for (paths, kind) in [
        (&args.issue_stage, MutationKind::Stage),
        (&args.issue_unstage, MutationKind::Unstage),
        (&args.issue_commit, MutationKind::Commit),
        (&args.issue_publish, MutationKind::Publish),
    ] {
        for path in paths {
            let root =
                workspace::files::Root::open(path, &args.profile, transport.database_path())?;
            let mut grant = Capabilities::default();
            grant.engine.insert(EngineCapability::Git);
            kind.request(&mut grant);
            let key = uuid::Uuid::new_v4();
            tickets.insert(key, (grant, Some(root)));
            println!("{key}");
        }
    }
    let scope = args
        .chat_project
        .map(|id| (transport.database_path().to_owned(), id));
    if args.issue_approval {
        for key in tickets.keys() {
            println!("{key}");
        }
    }
    let database = transport.database_path().to_owned();
    server::run(
        transport,
        &args.profile,
        database,
        tickets,
        scope,
        std::time::Duration::from_millis(args.cabra_delay_ms),
        args.quota_root
            .iter()
            .map(|p| p.canonicalize())
            .collect::<std::io::Result<_>>()?,
    )
}
#[cfg(not(unix))]
fn main() -> anyhow::Result<()> {
    anyhow::bail!("El transporte de este sistema aún no está disponible")
}
