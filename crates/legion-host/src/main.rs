#![forbid(unsafe_code)]
#[cfg(unix)]
mod journal;
#[cfg(unix)]
mod server;
#[cfg(unix)]
fn main() -> anyhow::Result<()> {
    use clap::Parser;
    #[derive(Parser)]
    struct Args {
        #[arg(long)]
        profile: std::path::PathBuf,
        /// Emit a one-use capability for a diagnostic acknowledgement only.
        #[arg(long)]
        issue_approval: bool,
    }
    let args = Args::parse();
    let Some(transport) = legion_host::unix::Local::bind(&args.profile)? else {
        return Ok(());
    };
    let proof = args.issue_approval.then(uuid::Uuid::new_v4);
    if let Some(key) = proof {
        println!("{key}");
    }
    server::run(transport, &args.profile, proof)
}
#[cfg(not(unix))]
fn main() -> anyhow::Result<()> {
    anyhow::bail!("El transporte de este sistema aún no está disponible")
}
