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
        /// Register the active Codex account with a read-only quota probe.
        #[arg(long, conflicts_with = "config_profile")]
        current_account: bool,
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
    /// Confirm an interrupted call has stopped. Retain its full estimated debit.
    Reconcile {
        id: Uuid,
        reservation: Uuid,
    },
    Remove {
        id: Uuid,
    },
}
impl Cmd {
    pub fn operation(self) -> Result<Operation> {
        Ok(match self {
            Self::Reconcile { id, reservation } => Operation::Reconcile { id, reservation },
            Self::List => Operation::List,
            Self::Remove { id } => Operation::Remove { id },
            Self::Register {
                alias,
                adapter,
                current_account,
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
                    current_account,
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
