#![forbid(unsafe_code)]
pub mod adapters;
pub mod profile;
pub mod transport;
#[cfg(unix)]
pub mod unix;

/// Check fixed-cycle adapter support and the project's allowlist before claiming a job.
/// Session permissions are checked independently by the server.
pub fn check_cycle_roles(
    mode: &legion::Mode,
    mixed: bool,
    worker: Option<&str>,
) -> Result<(), legion_protocol::ErrorCode> {
    use legion::{Agent, Mode};
    use legion_protocol::{
        ErrorCode as E,
        providers::{BUILTIN, Tools},
    };
    match mode {
        Mode::Direct {
            agent: Agent::Claude,
            native: Some(roles),
        } if !mixed && worker.is_none() => {
            BUILTIN.check_cycle("claude", "claude")?;
            if roles.executor.is_some()
                && BUILTIN.profiles["claude"].tools != Tools::NativeDelegation
            {
                return Err(E::UnsupportedRole);
            }
        }
        Mode::Team { team } if mixed => {
            let coordinator = team.coordinator.trim().to_ascii_lowercase();
            let executor = worker.unwrap_or("claude");
            BUILTIN.check_cycle(&coordinator, executor)?;
            // The current mixed adapter speaks OpenCode assignment JSON only.
            if coordinator != "opencode" {
                return Err(E::UnsupportedRole);
            }
            if !team
                .eligible()
                .map_err(|_| E::InvalidRequest)?
                .iter()
                .any(|id| id == executor)
            {
                return Err(E::PermissionDenied);
            }
        }
        _ => return Err(E::UnsupportedRole),
    }
    Ok(())
}
