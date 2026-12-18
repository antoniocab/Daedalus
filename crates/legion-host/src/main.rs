#![forbid(unsafe_code)]
#[cfg(unix)]
mod journal;
#[cfg(unix)]
mod server;
#[cfg(unix)]
mod workspace;
#[cfg(unix)]
fn main() -> anyhow::Result<()> {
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
        /// Database reserved for the whole host lifetime.
        #[arg(long)]
        db: Option<std::path::PathBuf>,
        /// Emit a one-use capability for a diagnostic acknowledgement only.
        #[arg(long)]
        issue_approval: bool,
    }
    let args = Args::parse();
    let Some(transport) = legion_host::unix::Local::bind(&args.profile, args.db.as_deref())? else {
        return Ok(());
    };
    let proof = args.issue_approval.then(uuid::Uuid::new_v4);
    if let Some(key) = proof {
        println!("{key}");
    }
    let database = transport.database_path().to_owned();
    server::run(transport, &args.profile, database, proof)
}
#[cfg(not(unix))]
fn main() -> anyhow::Result<()> {
    anyhow::bail!("El transporte de este sistema aún no está disponible")
}
