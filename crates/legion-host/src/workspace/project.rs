use legion_protocol::{ErrorCode, Reply, project::*};
use uuid::Uuid;

fn convert<T, U>(value: T) -> anyhow::Result<U>
where
    T: serde::Serialize,
    U: serde::de::DeserializeOwned,
{
    Ok(serde_json::from_value(serde_json::to_value(value)?)?)
}

pub(super) fn memory(
    store: &mut legion::Store,
    project: Uuid,
    op: MemoryOp,
) -> anyhow::Result<Reply> {
    if !store.select_project(project)? {
        return Ok(Reply::error(ErrorCode::UnknownProject));
    }

    match op {
        MemoryOp::Notebook { thread } => {
            let view = store.notebook(thread)?;
            Ok(Reply::Notebook {
                request_key: thread
                    .map(|t| store.active_request(t))
                    .transpose()?
                    .flatten(),
                thread,
                project,
                decisions: convert(view.decisions)?,
                active: view.active,
                confirmation: view.confirmation,
                title: view.title,
            })
        }
        MemoryOp::Decide {
            thread,
            source,
            relation,
            target,
            pending,
        } => {
            let id = store.decide(thread, &source, &relation, &target, pending)?;
            Ok(Reply::Remembered { project, id })
        }
        MemoryOp::Revise { decision } => {
            store.revise_decision(&convert(decision)?)?;
            Ok(Reply::Saved { project })
        }
        MemoryOp::DeleteThread {
            thread,
            confirmation,
            keep,
        } => {
            store.delete_reviewed(thread, &confirmation, &keep)?;
            Ok(Reply::Saved { project })
        }
        MemoryOp::Remember {
            source,
            relation,
            target,
        } => {
            let id = store.remember(&source, &relation, &target)?;
            Ok(Reply::Remembered { project, id })
        }
        MemoryOp::Forget { id } => {
            store.forget(id)?;
            Ok(Reply::Forgotten { project, id })
        }
        MemoryOp::Recall {
            query,
            hops,
            limit,
            bytes,
        } => {
            if bytes > 14_000 {
                return Ok(Reply::error(ErrorCode::InvalidRequest));
            }
            let facts: Vec<Fact> =
                convert(store.recall(&query, hops, limit as usize, bytes as usize)?)?;
            Ok(Reply::Facts { project, facts })
        }
        MemoryOp::Evidence {
            goal,
            origin,
            depth,
        } => {
            let (edges, truncated) = store.bounded_memory(goal, &origin, depth)?;
            let edges: Vec<Edge> = convert(edges)?;
            Ok(Reply::Evidence {
                project,
                edges,
                truncated,
            })
        }
    }
}

pub(super) fn settings(
    store: &mut legion::Store,
    project: Uuid,
    op: SettingsOp,
) -> anyhow::Result<Reply> {
    if !store.select_project(project)? {
        return Ok(Reply::error(ErrorCode::UnknownProject));
    }

    match op {
        SettingsOp::Get => {
            let mode: Option<Mode> = convert(store.mode()?)?;
            let effort: Policy = convert(store.effort_policy()?)?;
            let reply = Reply::Settings {
                project,
                mode,
                effort,
            };
            // Legacy CLI profiles may exceed the frame size. Keep the stream usable.
            if serde_json::to_vec(&reply)?.len() > legion_protocol::MAX_FRAME - 128 {
                return Ok(Reply::error(ErrorCode::StorageError));
            }
            Ok(reply)
        }
        SettingsOp::SetMode { value } => {
            let mode: legion::Mode = convert(value)?;
            if legion_runtime::routing::validate(&mode).is_err()
                || serde_json::to_vec(&mode)?.len() > 14_000
            {
                return Ok(Reply::error(ErrorCode::InvalidRequest));
            }
            store.set_mode(&mode)?;
            Ok(Reply::Saved { project })
        }
        SettingsOp::CompareEffort { expected, value } => {
            // The workspace mutex covers both the comparison and the write.
            let previous: Policy = convert(store.effort_policy()?)?;
            if previous != expected {
                return Ok(Reply::error(ErrorCode::TaskConflict));
            }
            store.set_effort_policy(&convert(value)?)?;
            Ok(Reply::Saved { project })
        }
        SettingsOp::SetEffort { value } => {
            let policy: legion::effort::Policy = convert(value)?;
            store.set_effort_policy(&policy)?;
            Ok(Reply::Saved { project })
        }
    }
}

#[test]
fn evidence_is_scoped_and_fits_a_frame() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let other = tempfile::tempdir()?;
    let mut store = legion::Store::open(&dir.path().join("data.db"), dir.path())?;
    let p = store.project_id().parse()?;
    let q = store.register_project(other.path())?;
    let (goal, _) = store.run_pilot("test", None, || {
        Ok((
            "ok".into(),
            (0..20)
                .map(|i| legion::Edge::new("root", "ref", &format!("{i}{}", "🦀".repeat(300))))
                .collect(),
        ))
    })?;
    let evidence = || MemoryOp::Evidence {
        goal: goal.id,
        origin: "root".into(),
        depth: 1,
    };
    let err = memory(&mut store, q, evidence()).unwrap_err();
    assert!(matches!(
        err.downcast_ref::<legion::GoalError>(),
        Some(legion::GoalError::Missing)
    ));
    let reply = memory(&mut store, p, evidence())?;
    assert!(
        matches!(&reply,Reply::Evidence{edges,truncated:true,..} if !edges.is_empty() && edges.len()<20)
    );
    legion_protocol::send(
        &mut Vec::new(),
        &legion_protocol::Response {
            version: legion_protocol::VERSION,
            request: Some(Uuid::new_v4()),
            result: reply,
        },
    )?;
    Ok(())
}
