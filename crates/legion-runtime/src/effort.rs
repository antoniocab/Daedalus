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
