//! Project intent is independent of installed binaries and session permissions.
use legion::{Agent, Mode, Team};
use legion_protocol::{
    ErrorCode as E,
    providers::{BUILTIN, Role, Tools},
};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct Plan {
    pub chat: Option<String>,
    pub primary_model: Option<String>,
    pub executor_model: Option<String>,
    pub coordinator: Option<String>,
    pub participation: Option<legion::Role>,
    pub executors: Vec<String>,
    pub selected: Option<String>,
    pub reviewer: Option<String>,
    pub blocked: Option<&'static str>,
}

fn supports(id: &str, role: Role) -> bool {
    BUILTIN.require(id, role).is_ok()
}

pub fn chat_id(mode: &Mode) -> Result<String, E> {
    let id = match mode {
        Mode::Direct { agent, .. } => agent.adapter_id().to_owned(),
        Mode::Team { team } => team.coordinator.trim().to_ascii_lowercase(),
    };
    BUILTIN.require(&id, Role::Chat)?;
    Ok(id)
}

fn candidates(team: &Team) -> Result<Vec<String>, E> {
    Ok(team
        .eligible()
        .map_err(|_| E::InvalidRequest)?
        .into_iter()
        .filter(|w| supports(w, Role::Executor))
        .collect())
}

pub fn validate(mode: &Mode) -> Result<(), E> {
    mode.validate().map_err(|_| E::InvalidRequest)?;
    if let Mode::Team { team } = mode
        && let Some(w) = &team.default_worker
    {
        BUILTIN.require(w, Role::Executor)?;
    }
    Ok(())
}

/// Apply an explicit one-job opt-in to a snapshot, never to the saved team.
pub fn task_mode(mut mode: Mode, participate: bool, worker: Option<&str>) -> Result<Mode, E> {
    if participate {
        let Mode::Team { team } = &mut mode else {
            return Err(E::InvalidRequest);
        };
        if worker != Some(team.coordinator.trim().to_ascii_lowercase().as_str()) {
            return Err(E::InvalidRequest);
        }
        team.role = legion::Role::Participate;
    }
    Ok(mode)
}
pub fn plan(mode: &Mode) -> Result<Plan, E> {
    validate(mode)?;
    let mut p = Plan {
        chat: chat_id(mode).ok(),
        primary_model: None,
        executor_model: None,
        coordinator: None,
        participation: None,
        executors: vec![],
        selected: None,
        reviewer: None,
        blocked: None,
    };
    match mode {
        Mode::Direct {
            agent: Agent::Claude,
            native: Some(roles),
        } => {
            native(roles)?;
            p.primary_model = Some(roles.model.clone());
            p.executor_model = Some(
                roles
                    .executor
                    .clone()
                    .unwrap_or_else(|| roles.model.clone()),
            );
            p.executors.push("claude".into());
            p.selected = Some("claude".into());
            if roles.executor.is_some() {
                p.coordinator = Some("claude".into());
                p.participation = Some(roles.role);
            }
            p.reviewer = Some("claude".into());
        }
        Mode::Direct { .. } => p.blocked = Some("no_fixed_cycle"),
        Mode::Team { team } => {
            let id = team.coordinator.trim().to_ascii_lowercase();
            p.coordinator = Some(id.clone());
            p.participation = Some(team.role);
            if !supports(&id, Role::CycleCoordinator) {
                p.blocked = Some("unsupported_cycle_coordinator");
            } else {
                p.reviewer = Some(id);
                p.executors = candidates(team)?;
                p.selected = team
                    .default_worker
                    .clone()
                    .or_else(|| match p.executors.as_slice() {
                        [one] => Some(one.clone()),
                        _ => None,
                    });
                if p.selected.is_none() {
                    p.blocked = Some(if p.executors.is_empty() {
                        "no_eligible_executor"
                    } else {
                        "choose_worker"
                    });
                }
            }
        }
    }
    Ok(p)
}

/// Check fixed-cycle adapter support and the project's allowlist before claiming a job.
/// Session permissions are checked independently by the server.
pub fn check_cycle_roles(
    mode: &legion::Mode,
    mixed: bool,
    worker: Option<&str>,
) -> Result<String, E> {
    match mode {
        Mode::Direct {
            agent: Agent::Claude,
            native: Some(roles),
        } if !mixed && worker.is_none() => {
            native(roles)?;
            Ok("claude".into())
        }
        Mode::Team { .. } if mixed => {
            let route = plan(mode)?;
            let coordinator = route.coordinator.ok_or(E::UnsupportedRole)?;
            BUILTIN.require(&coordinator, Role::CycleCoordinator)?;
            let selected = worker.map(str::to_owned).or(route.selected).ok_or(
                if route.executors.is_empty() {
                    E::PermissionDenied
                } else {
                    E::InvalidRequest
                },
            )?;
            BUILTIN.check_cycle(&coordinator, &selected)?;
            if !route.executors.contains(&selected) {
                return Err(E::PermissionDenied);
            }
            Ok(selected)
        }
        _ => Err(E::UnsupportedRole),
    }
}

fn native(roles: &legion::NativeRoles) -> Result<(), E> {
    BUILTIN.check_cycle("claude", "claude")?;
    if roles.executor.is_some() && BUILTIN.profiles["claude"].tools != Tools::NativeDelegation {
        return Err(E::UnsupportedRole);
    }
    Ok(())
}
