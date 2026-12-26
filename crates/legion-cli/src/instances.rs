use anyhow::{Result, bail};
use legion_protocol::{
    instances::Operation,
    providers::{Probe, Role},
};
use uuid::Uuid;

#[derive(clap::Subcommand)]
pub enum Cmd {
    List,
    Register {
        alias: String,
        adapter: String,
        #[arg(long, default_value = "chat")]
        role: String,
        #[arg(long)]
        model: Option<String>,
        #[arg(long)]
        config_profile: Option<String>,
        #[arg(long)]
        effort: Option<String>,
        #[arg(long)]
        thread: Option<Uuid>,
    },
    Remove {
        id: Uuid,
    },
}
impl Cmd {
    pub fn operation(self) -> Result<Operation> {
        Ok(match self {
            Self::List => Operation::List,
            Self::Remove { id } => Operation::Remove { id },
            Self::Register {
                alias,
                adapter,
                role,
                config_profile,
                model,
                effort,
                thread,
            } => {
                let role = match role.as_str() {
                    "chat" => Role::Chat,
                    "direct" => Role::Direct,
                    "cycle_coordinator" => Role::CycleCoordinator,
                    "executor" => Role::Executor,
                    "reviewer" => Role::Reviewer,
                    _ => bail!("Rol desconocido"),
                };
                Operation::Register {
                    alias,
                    config_profile,
                    target: Probe {
                        adapter,
                        model,
                        effort,
                        role,
                    },
                    thread,
                }
            }
        })
    }
}
