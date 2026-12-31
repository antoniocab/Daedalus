use anyhow::{Result, bail};
use legion::{
    Agent, Mode,
    effort::{Decision, Levels},
};
pub fn resolve(
    policy: &legion::effort::Policy,
    mode: Option<&Mode>,
    task: &str,
    overrides: Levels,
) -> Result<Decision> {
    let (profile, has_executor) = match mode {
        Some(Mode::Direct {
            agent: Agent::Claude,
            native: Some(r),
        }) => (
            Levels {
                effort: r.effort,
                executor_effort: r.executor_effort,
            },
            r.executor.is_some(),
        ),
        Some(Mode::Direct {
            agent: Agent::Claude,
            native: None,
        }) => (Levels::default(), false),
        Some(Mode::Direct { .. }) => {
            bail!("Este adaptador directo no admite ajustes de esfuerzo en Legion")
        }
        Some(Mode::Team { team }) => (Levels::default(), !team.eligible()?.is_empty()),
        None => (Levels::default(), false),
    };
    policy.decide(task, profile, overrides, has_executor)
}

/// Explicit per-turn effort uses only the levels declared for this connection.
/// Project policy is left intact for jobs without a selection.
pub fn selected(
    level: &str,
    task: &str,
    adapter: &str,
) -> Result<Option<legion::Effort>, legion_protocol::ErrorCode> {
    use legion_protocol::{
        ErrorCode as E,
        providers::{BUILTIN, Role},
    };
    let p = BUILTIN.require(adapter, Role::Chat)?;
    if level == "default" {
        return Ok(None);
    }
    if level == "auto" {
        let policy = legion::effort::Policy {
            automatic: true,
            ..Default::default()
        };
        let result = policy
            .decide(task, Default::default(), Default::default(), false)
            .map_err(|_| E::InvalidRequest)?
            .requested
            .effort
            .ok_or(E::InvalidRequest)?;
        p.check_chat(Some(result.name()))?;
        return Ok(Some(result));
    }
    p.check_chat(Some(level))?;
    Ok(Some(level.parse().map_err(|_| E::InvalidRequest)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explicit_levels_are_scoped_to_the_adapter() {
        assert_eq!(
            selected("low", "t", "codex").unwrap(),
            Some(legion::Effort::Low)
        );
        assert!(
            selected("auto", "Revisa esto", "opencode")
                .unwrap()
                .is_some()
        );
        assert_eq!(selected("default", "t", "api").unwrap(), None);
        assert!(selected("high", "t", "api").is_err());
        assert!(selected("auto", "t", "api").is_err());
        assert!(selected("max", "t", "codex").is_err());
    }
}
