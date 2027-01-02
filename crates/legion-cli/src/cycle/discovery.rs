use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::Path;
#[derive(Default, Clone, Copy, Debug, clap::ValueEnum, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Method {
    #[default]
    Auto,
    Manual,
    Assisted,
}
#[derive(clap::Args, Clone, Default, Serialize, Deserialize)]
pub struct Options {
    /// En /goal, assisted usa el coordinador sin --advisor. Fuera de /goal usa OpenCode.
    #[arg(long, value_enum, default_value = "auto")]
    pub(super) verification: Method,
    /// Modelo OpenCode explícito para proponer verificaciones adicionales
    #[arg(long)]
    advisor: Option<String>,
}
impl Options {
    pub fn is_default(&self) -> bool {
        self.verification == Method::Auto && self.advisor.is_none()
    }
}
#[derive(clap::Args)]
pub struct Request {
    #[command(flatten)]
    options: Options,
    /// Limita el análisis a fuentes concretas y dependientes declarados
    #[arg(long = "file")]
    files: Vec<String>,
}

impl From<Options> for legion_protocol::cycle::Options {
    fn from(options: Options) -> Self {
        Self {
            verification: match options.verification {
                Method::Auto => "auto",
                Method::Manual => "manual",
                Method::Assisted => "assisted",
            }
            .into(),
            advisor: options.advisor,
        }
    }
}
pub fn run(root: &Path, request: Request, execute: bool) -> Result<()> {
    let opt = request.options.into();
    let (plan, result) =
        legion_runtime::cycle::discovery::inspect(root, &request.files, &opt, execute)?;
    println!("{}", serde_json::to_string_pretty(&plan)?);
    if let Some(result) = result {
        println!("{}", result?);
    }
    Ok(())
}
