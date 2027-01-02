//! Offline acceptance engine. Only the owner supplies the catalog, identities and
//! approved summary. Adapters get no store, host ticket, tools or inherited session.
use anyhow::{Context, Result, ensure};
use legion::{Mode, Role, Store};
use legion_protocol::providers::{Catalog, Role as Capability};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    Explain,
    Coordinate,
    Test,
    Implement,
    Verify,
    Review,
}

impl Step {
    fn capability(self) -> Capability {
        match self {
            Self::Explain => Capability::Chat,
            Self::Coordinate => Capability::ToolCoordinator,
            Self::Review => Capability::Reviewer,
            Self::Test | Self::Implement | Self::Verify => Capability::Executor,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Packet {
    pub step: Step,
    pub summary: String,
    pub evidence: Option<String>,
    pub previous: Option<Step>,
}

pub trait Adapter {
    fn id(&self) -> &str;
    fn receive(&self, packet: &Packet) -> Result<String>;
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct Entry {
    key: Uuid,
    from: String,
    to: String,
    step: Step,
    participation: Role,
    self_review: bool,
    done: bool,
}
impl Entry {
    fn encode(&self) -> Result<String> {
        Ok(format!("relay-v1 {}", serde_json::to_string(self)?))
    }
}

pub struct Request<'a> {
    pub key: Uuid,
    pub destination: &'a str,
    pub step: Step,
    pub summary: &'a str,
    /// Explicit exception for this assignment only.
    pub participation: Option<Role>,
    /// A single selected evidence edge, never the entire graph.
    pub evidence: Option<&'a legion::Edge>,
}

pub struct Registry<'a> {
    pub catalog: &'a Catalog,
    /// Map aliases directly to their canonical connection, never to other aliases.
    pub aliases: BTreeMap<String, String>,
}

impl Registry<'_> {
    fn canonical(&self, id: &str) -> Result<String> {
        let id = id.trim().to_ascii_lowercase();
        let id = self.aliases.get(&id).cloned().unwrap_or(id);
        ensure!(
            !self.aliases.contains_key(&id) && !id.is_empty() && id.len() <= 128,
            "Alias inválido"
        );
        Ok(id)
    }

    pub fn preview<'a>(
        &self,
        store: &'a mut Store,
        goal: i64,
        request: Request<'_>,
    ) -> Result<Preview<'a>> {
        ensure!(
            !request.key.is_nil()
                && !request.summary.trim().is_empty()
                && request.summary.len() <= 2048,
            "Resumen o clave inválidos"
        );
        store
            .pilot_review(goal)
            .context("Pausa para reconciliar el estado del piloto")?;
        let mode = store.mode()?.context("Configura el equipo")?;
        let Mode::Team { team } = &mode else {
            anyhow::bail!("El modo directo no admite relevos")
        };
        let leader = self.canonical(&team.coordinator)?;
        let to = self.canonical(request.destination)?;
        let role = request.participation.unwrap_or(team.role);
        let step = request.step;
        if to == leader {
            ensure!(
                matches!(step, Step::Coordinate | Step::Explain | Step::Review)
                    || role == Role::Participate,
                "El coordinador está excluido"
            );
        } else {
            ensure!(
                step != Step::Coordinate
                    && team
                        .workers
                        .iter()
                        .any(|id| self.canonical(id).is_ok_and(|w| w == to)),
                "Destino fuera del equipo"
            );
        }
        self.catalog.require(&to, step.capability())?;
        let evidence = if let Some(edge) = request.evidence {
            self.catalog.require(&to, Capability::ToolCoordinator)?;
            ensure!(
                edge.relation == "verificado_por"
                    && edge.target.len() <= 256
                    && store
                        .bounded_memory(goal, &edge.source, 1)?
                        .0
                        .contains(edge),
                "Evidencia no disponible"
            );
            Some(edge.target.clone())
        } else {
            None
        };
        let history = store.history(goal)?;
        let after = history.last().context("Sin historial")?.seq;
        let mut last: Option<Entry> = None;
        let origin = store.pilot_origin(goal)?;
        let mut author = self.canonical(&origin)?;
        for event in history.iter().filter(|e| e.detail.starts_with("relay-v1 ")) {
            let e: Entry = serde_json::from_str(&event.detail[9..])?;
            ensure!(e.key != request.key, "Clave ya utilizada");
            ensure!(e.step != step, "Sin avance en esta propuesta");
            if e.done && e.step == Step::Implement {
                author = e.to.clone();
            }
            last = Some(e);
        }
        ensure!(
            last.as_ref().is_none_or(|e| e.done),
            "Operación incierta, reconciliar antes de continuar"
        );
        let previous = last.as_ref().map(|e| e.step);
        let from = match last {
            Some(e) => e.to,
            None => origin,
        };
        let self_review = step == Step::Review && author == to;
        let entry = Entry {
            key: request.key,
            from,
            to,
            step,
            participation: role,
            self_review,
            done: false,
        };
        let packet = Packet {
            step,
            summary: request.summary.into(),
            evidence,
            previous,
        };
        Ok(Preview {
            store,
            goal,
            after,
            entry,
            packet,
            mode,
        })
    }
}

/// Dropping a preview cancels it. Only explicit approval consumes the cursor.
pub struct Preview<'a> {
    store: &'a mut Store,
    goal: i64,
    after: i64,
    entry: Entry,
    packet: Packet,
    mode: Mode,
}
impl Preview<'_> {
    pub fn packet(&self) -> &Packet {
        &self.packet
    }
    pub fn destination(&self) -> &str {
        &self.entry.to
    }
    pub fn approve(mut self, adapter: &dyn Adapter) -> Result<Outcome> {
        ensure!(
            adapter.id() == self.entry.to && self.store.mode()?.as_ref() == Some(&self.mode),
            "El destino o el equipo ha cambiado"
        );
        let seq = self.store.record_pilot_relay(
            self.goal,
            self.after,
            &self.mode,
            &self.entry.encode()?,
        )?;
        let answer = adapter.receive(&self.packet)?;
        ensure!(
            !answer.trim().is_empty() && answer.len() <= 4096,
            "Respuesta inválida"
        );
        self.entry.done = true;
        self.store
            .record_pilot_relay(self.goal, seq, &self.mode, &self.entry.encode()?)?;
        Ok(Outcome {
            from: self.entry.from,
            to: self.entry.to,
            step: self.entry.step,
            self_review: self.entry.self_review,
            answer,
        })
    }
}

#[derive(Debug, Serialize)]
pub struct Outcome {
    pub from: String,
    pub to: String,
    pub step: Step,
    pub self_review: bool,
    pub answer: String,
}

/// A single, preauthorized review of a verified production diff. Separate from
/// the simulation catalog. No relay retries or feedback to a different account.
pub struct ReviewRoute {
    pub(crate) coordinator_inputs: bool,
    pub(crate) effort: Option<legion::Effort>,
    adapter: String,
    model: String,
}
impl ReviewRoute {
    pub fn adapter(&self) -> &str {
        &self.adapter
    }
    pub fn model(&self) -> &str {
        &self.model
    }

    pub fn packet(&self, task: &str, checked: &legion::cycle::Checked) -> Result<String> {
        self.review_packet(task, checked, || serde_json::json!({}))
    }

    pub(crate) fn review_packet(
        &self,
        task: &str,
        checked: &legion::cycle::Checked,
        inputs: impl FnOnce() -> serde_json::Value,
    ) -> Result<String> {
        ensure!(
            !checked.diff.is_empty() && !checked.evidence.is_empty(),
            "Faltan pruebas o cambios"
        );
        let mut data = if self.coordinator_inputs {
            inputs()
        } else {
            serde_json::json!({})
        };
        data["objetivo"] = serde_json::json!(task);
        data["diff"] = serde_json::json!(checked.diff);
        data["pruebas"] = serde_json::json!(checked.evidence);
        let body = serde_json::to_string(&data)?;
        ensure!(body.len() <= 65536, "Relevo superior a 64 KiB");
        Ok(body)
    }
}

/// Only the exact coordinator route can reuse explicitly shared planning inputs.
/// A selected reviewer can share a connection with another role.
pub fn goal_review(
    mode: &Mode,
    job: &legion_protocol::cycle::Job,
) -> Result<Option<ReviewRoute>, legion_protocol::ErrorCode> {
    use legion_protocol::ErrorCode as E;
    let Some(s) = &job.selection else {
        return Ok(None);
    };
    let Mode::Team { team } = mode else {
        return Err(E::UnsupportedRole);
    };
    if !(job.autonomous && matches!(job.delegation.as_deref(), Some("auto" | "propose"))
        || (job.delegation.as_deref() == Some("adaptive") && job.share_inputs))
        || job.reviewer.is_some()
        || !job.agents.is_empty()
        || job.share_diff
    {
        return Err(E::InvalidRequest);
    }
    let id = &s.review_adapter;
    let leader = team.coordinator.trim().to_ascii_lowercase();
    if leader != s.coordinator
        || !s.share_review
        || (*id != leader && !team.eligible().map_err(|_| E::InvalidRequest)?.contains(id))
    {
        return Err(E::PermissionDenied);
    }
    crate::effort::selected(&s.coordinator_effort, &job.task, &leader)?;
    crate::effort::selected(
        &s.worker_effort,
        &job.task,
        job.worker.as_deref().ok_or(E::InvalidRequest)?,
    )?;
    let effort = crate::effort::selected(&s.review_effort, &job.task, id)?;
    crate::adapters::check(id, Capability::Reviewer, &s.review_model)?;
    Ok(Some(ReviewRoute {
        coordinator_inputs: job.share_inputs
            && *id == leader
            && job.coordinator_model.as_ref() == Some(&s.review_model),
        adapter: id.clone(),
        model: s.review_model.clone(),
        effort,
    }))
}

/// A replacement needs both roles and a fresh disclosure grant.
pub fn replacement(
    mode: &Mode,
    worker: &str,
    target: &str,
    share: bool,
) -> Result<ReviewRoute, legion_protocol::ErrorCode> {
    let route = review_route(mode, worker, Some(target), share, 1)?
        .ok_or(legion_protocol::ErrorCode::InvalidRequest)?;
    crate::adapters::check(route.adapter(), Capability::CycleCoordinator, route.model())?;
    Ok(route)
}

/// Check the route before claiming a job and again in the subprocess.
pub fn review_route(
    mode: &Mode,
    worker: &str,
    reviewer: Option<&str>,
    share_diff: bool,
    attempts: u8,
) -> Result<Option<ReviewRoute>, legion_protocol::ErrorCode> {
    use legion_protocol::ErrorCode as E;
    let Some(target) = reviewer else {
        return if share_diff {
            Err(E::InvalidRequest)
        } else {
            Ok(None)
        };
    };
    if !share_diff {
        return Err(E::PermissionDenied);
    }
    if attempts != 1 {
        return Err(E::InvalidRequest);
    }
    let (id, model) = target.split_once('/').ok_or(E::InvalidRequest)?;
    let Mode::Team { team } = mode else {
        return Err(E::UnsupportedRole);
    };
    crate::check_cycle_roles(mode, true, Some(worker))?;
    let coordinator = team.coordinator.trim().to_ascii_lowercase();
    // Returning to the coordinator is the default review, never a new grant.
    if id == coordinator || id == worker {
        return Err(E::UnsupportedRole);
    }
    legion_protocol::providers::BUILTIN.require(id, Capability::Reviewer)?;
    if !team
        .eligible()
        .map_err(|_| E::InvalidRequest)?
        .iter()
        .any(|m| m == id)
    {
        return Err(E::PermissionDenied);
    }
    crate::adapters::check(id, Capability::Reviewer, model)?;
    Ok(Some(ReviewRoute {
        coordinator_inputs: false,
        effort: None,
        adapter: id.into(),
        model: model.into(),
    }))
}

#[test]
fn selected_review_is_scoped_to_the_exact_coordinator() -> Result<()> {
    let mode: Mode = serde_json::from_value(
        serde_json::json!({"mode":"team","team":{"coordinator":"codex","workers":["claude"],"role":"coordinate_only","default_worker":"claude"}}),
    )?;
    let mut job: legion_protocol::cycle::Job = serde_json::from_value(serde_json::json!({
        "task":"test","key":"test","files":[],"context":[],"attempts":2,
        "worker":"claude","worker_model":"sonnet","coordinator_model":"luna",
        "autonomous":true,"delegation":"auto",
        "selection":{"coordinator":"codex","coordinator_effort":"auto","worker_effort":"low",
          "review_adapter":"codex","review_model":"luna","review_effort":"high","share_review":true}
    }))?;
    let checked = legion::cycle::Checked {
        diff: "change".into(),
        evidence: "pass".into(),
    };
    for (share, model, full) in [
        (false, "luna", false),
        (true, "other", false),
        (true, "luna", true),
    ] {
        job.share_inputs = share;
        job.selection.as_mut().unwrap().review_model = model.into();
        let route = goal_review(&mode, &job).unwrap().unwrap();
        let packet =
            route.review_packet("test", &checked, || serde_json::json!({"plan":"private"}))?;
        assert_eq!(packet.contains("private"), full);
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&packet)?
                .as_object()
                .unwrap()
                .len(),
            if full { 4 } else { 3 }
        );
        assert_eq!(
            route
                .review_packet(
                    "test",
                    &checked,
                    || serde_json::json!({"plan":"x".repeat(65536)})
                )
                .is_err(),
            full
        );
    }
    Ok(())
}
