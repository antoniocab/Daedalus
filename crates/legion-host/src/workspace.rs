mod chat;
mod cycles;
pub(crate) mod desktop;
pub(crate) mod files;
pub(crate) mod git;
mod goals;
mod instances;
mod project;
mod slots;
pub(crate) mod terminal;
mod usage;
mod worker;
use std::sync::{Arc, atomic::AtomicBool};
type Active = std::collections::HashMap<(Uuid, i64), Arc<AtomicBool>>;
use std::path::PathBuf;
use std::sync::Mutex;

use anyhow::Result;
use legion::{Goal, GoalError, Store, Transition};
use legion_protocol::{Command, ErrorCode, GoalAction, Reply};
use uuid::Uuid;

pub struct Workspace {
    pub(crate) quota_roots: Vec<PathBuf>,
    path: PathBuf,
    store: Mutex<Option<Store>>,
    active: Mutex<Active>,
    workers: Arc<slots::Slots>,
    refreshing: Mutex<()>,
    writes: Arc<slots::Slots>,
    chat_workers: chat::ChatWorkers,
    chat_changed: std::sync::Condvar,
    cabra_delay: std::time::Duration,
}

impl Workspace {
    pub fn new(path: PathBuf, cabra_delay: std::time::Duration) -> Self {
        Self {
            quota_roots: vec![],
            path,
            store: Mutex::new(None),
            active: Mutex::default(),
            workers: Arc::default(),
            refreshing: Mutex::default(),
            writes: Arc::default(),
            chat_workers: Default::default(),
            chat_changed: std::sync::Condvar::new(),
            cabra_delay,
        }
    }

    // A timer can borrow the workspace just to poll. Only a worker
    // permit represents work that should restart the idle timeout.
    pub(crate) fn has_workers(&self) -> bool {
        self.workers.busy()
    }

    fn catalog(&self) -> Result<std::sync::MutexGuard<'_, Option<Store>>> {
        let mut guard = self.store.lock().map_err(|_| ErrorCode::StorageError)?;
        if guard.is_none() {
            let mut store = Store::open_catalog(&self.path)?;
            store.recover_host_cycles()?;
            store.recover_chats()?;
            store.recover_reservations()?;
            *guard = Some(store);
        }
        Ok(guard)
    }
    fn with_store<T>(&self, work: impl FnOnce(&mut Store) -> Result<T>) -> Result<T> {
        work(self.catalog()?.as_mut().ok_or(ErrorCode::StorageError)?)
    }
    pub(super) fn pin(&self, project: Uuid, profile: &std::path::Path) -> Result<files::Root> {
        let path = self.with_store(|store| {
            anyhow::ensure!(store.select_project(project)?, ErrorCode::UnknownProject);
            store.cycle_root()
        })?;
        files::Root::open(&path, profile, &self.path)
    }
    pub fn handle(&self, command: Command) -> Reply {
        self.with_store(|store| {
            use legion_protocol::project::MemoryOp;
            if let Command::Memory {
                project,
                operation: MemoryOp::DeleteThread { thread, .. },
            } = &command
            {
                anyhow::ensure!(
                    !self.chat_busy(*project, *thread)?,
                    ErrorCode::InvalidTransition
                );
            }
            let mut answer = dispatch(store, command)?;
            if let Reply::Notebook {
                project,
                active,
                thread: Some(thread),
                ..
            } = &mut answer
            {
                *active |= self.chat_busy(*project, *thread)?;
            }
            Ok(answer)
        })
        .unwrap_or_else(failure)
    }
}

fn failure(error: anyhow::Error) -> Reply {
    use legion::CycleError;
    if let Some(code) = error.downcast_ref::<ErrorCode>() {
        return Reply::error(*code);
    }
    if let Some(error) = error.downcast_ref::<CycleError>() {
        return Reply::error(match error {
            CycleError::Conflict => ErrorCode::PatchConflict,
            CycleError::ApprovalRequired => ErrorCode::ApprovalRequired,
            CycleError::Uncertain => ErrorCode::OperationUncertain,
            CycleError::NotActive => ErrorCode::NotActive,
        });
    }
    Reply::error(match error.downcast_ref::<GoalError>() {
        Some(GoalError::Conflict) => ErrorCode::TaskConflict,
        Some(GoalError::UnknownThread) => ErrorCode::UnknownThread,
        Some(GoalError::Missing) => ErrorCode::UnknownTask,
        Some(GoalError::InvalidTransition) => ErrorCode::InvalidTransition,
        _ if error.is::<legion::ProjectIdentityConflict>() => ErrorCode::ProjectIdentityConflict,
        _ if error.is::<legion::MemoryInput>() => ErrorCode::InvalidRequest,
        _ => ErrorCode::StorageError,
    })
}
fn dispatch(store: &mut Store, command: Command) -> Result<Reply> {
    match command {
        Command::Memory { project, operation } => project::memory(store, project, operation),
        Command::Settings { project, operation } => project::settings(store, project, operation),
        Command::ProjectOpen { root } => project_open(store, root),
        Command::ProjectNext { after } => project_next(store, after),
        Command::GoalCreate {
            project,
            key,
            objective,
            thread,
        } => goal_add(store, project, &key, objective, thread),
        Command::GoalAdd {
            project,
            key,
            objective,
            thread,
        } if !key.is_nil() => goal_add(store, project, &key.to_string(), objective, thread),
        Command::GoalText {
            project,
            goal,
            uuid,
            offset,
        } => goals::text(store, project, goal, uuid, offset),
        Command::GoalNext { project, after } => goal_next(store, project, after),
        Command::GoalChange {
            project,
            goal,
            action,
        } => goal_change(store, project, goal, action),
        Command::GoalEvent {
            project,
            goal,
            after,
        } => goal_event(store, project, goal, after),
        _ => Ok(Reply::error(ErrorCode::InvalidRequest)),
    }
}

fn project_open(store: &mut Store, root: String) -> Result<Reply> {
    let path = PathBuf::from(root);
    if !path.is_absolute() {
        return Ok(Reply::error(ErrorCode::InvalidRequest));
    }

    let Ok(canonical) = std::fs::canonicalize(path) else {
        return Ok(Reply::error(ErrorCode::InvalidRequest));
    };

    if !canonical.is_dir() {
        return Ok(Reply::error(ErrorCode::InvalidRequest));
    }

    let Some(root) = canonical.to_str() else {
        return Ok(Reply::error(ErrorCode::InvalidRequest));
    };
    let root = root.to_owned();

    let project = store.register_project(&canonical)?;
    Ok(Reply::Project { project, root })
}

fn project_next(store: &mut Store, after: Option<Uuid>) -> Result<Reply> {
    match store.next_project(after)? {
        Some((project, root)) => Ok(Reply::Project { project, root }),
        None => Ok(Reply::End),
    }
}

fn goal_add(
    store: &mut Store,
    project: Uuid,
    key: &str,
    objective: String,
    thread: Option<Uuid>,
) -> Result<Reply> {
    if !store.select_project(project)? {
        return Ok(Reply::error(ErrorCode::UnknownProject));
    }

    if key.trim().is_empty() {
        return Ok(Reply::error(ErrorCode::InvalidRequest));
    }

    let objective = objective.trim();
    if objective.is_empty() || objective.len() > 2048 {
        return Ok(Reply::error(ErrorCode::InvalidRequest));
    }

    let (goal, created) = store.add_in_thread(key, objective, thread)?;
    Ok(goal_reply(project, goal, !created))
}

fn goal_next(store: &mut Store, project: Uuid, after: i64) -> Result<Reply> {
    if !store.select_project(project)? {
        return Ok(Reply::error(ErrorCode::UnknownProject));
    }

    if after < 0 {
        return Ok(Reply::error(ErrorCode::InvalidCursor));
    }

    match store.next_goal(after)? {
        Some(goal) => Ok(goal_reply(project, goal, false)),
        None => Ok(Reply::End),
    }
}

fn goal_change(store: &mut Store, project: Uuid, goal: i64, action: GoalAction) -> Result<Reply> {
    if !store.select_project(project)? {
        return Ok(Reply::error(ErrorCode::UnknownProject));
    }

    let transition = match action {
        GoalAction::Pause => Transition::Pause,
        GoalAction::Resume => Transition::Resume,
        GoalAction::Cancel => Transition::Cancel,
    };

    let goal = store.change(goal, transition)?;
    Ok(goal_reply(project, goal, false))
}

fn goal_event(store: &mut Store, project: Uuid, goal: i64, after: i64) -> Result<Reply> {
    if !store.select_project(project)? {
        return Ok(Reply::error(ErrorCode::UnknownProject));
    }

    if after < 0 {
        return Ok(Reply::error(ErrorCode::InvalidCursor));
    }

    match store.next_event(goal, after)? {
        Some(event) => {
            let (detail, truncated) = preview(event.detail);
            Ok(Reply::GoalEvent {
                project,
                goal,
                seq: event.seq,
                created: event.created,
                state: event.state,
                detail,
                truncated,
            })
        }
        None => Ok(Reply::End),
    }
}

fn goal_reply(project: Uuid, goal: Goal, duplicate: bool) -> Reply {
    let (objective, truncated) = preview(goal.objective);
    let id = goal.id;
    let state = goal.state.name().to_owned();
    Reply::Goal {
        project,
        goal: id,
        objective,
        truncated,
        state,
        duplicate,
    }
}

// Legacy goals and cycle receipts may exceed the frame limit. Even JSON control
// escapes (six bytes per input byte) fit in one frame at this length.
fn preview(mut value: String) -> (String, bool) {
    let limit = value.floor_char_boundary(2048);
    let truncated = limit < value.len();
    value.truncate(limit);
    (value, truncated)
}

#[test]
fn preview_keeps_complete_utf8_and_flags_long_values() {
    let text = "a".repeat(2047);
    assert_eq!(preview(format!("{text}🦀")), (text, true));
    assert_eq!(preview("hello".into()), ("hello".into(), false));
}
