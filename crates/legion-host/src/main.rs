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
    }
    server::run(&Args::parse().profile)
}
#[cfg(not(unix))]
fn main() -> anyhow::Result<()> {
    anyhow::bail!("El transporte de este sistema aún no está disponible")
}
