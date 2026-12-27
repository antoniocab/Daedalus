//! D-005/006 runs entirely on synthetic data. This never dispatches an installed CLI.
use crate::{pilot, show};
use anyhow::{Result, ensure};
use legion::{Edge, Mode, Role, State, Store, Team, TextWorker};
use legion_protocol::providers::{BUILTIN, Tools};
use legion_runtime::relay::{Adapter, Packet, Registry, Request, Step};
use serde_json::json;
use sha2::{Digest, Sha256};
use uuid::Uuid;

struct Initial;
impl TextWorker for Initial {
    fn id(&self) -> &str {
        "initial"
    }
    fn propose(&self, objective: &str, source: &str) -> Result<String> {
        pilot::Cabra.propose(objective, source)
    }
}

struct Local(&'static str);
impl Adapter for Local {
    fn id(&self) -> &str {
        self.0
    }
    fn receive(&self, p: &Packet) -> Result<String> {
        Ok(match p.step {
            Step::Explain => "El reloj omite el cero a la izquierda de los segundos.".into(),
            Step::Coordinate => format!(
                "{} · Mantener la propuesta en revisión.",
                p.evidence
                    .as_deref()
                    .ok_or_else(|| anyhow::anyhow!("Falta la evidencia"))?
            ),
            Step::Test => "Caso límite propuesto: 65 segundos.".into(),
            Step::Implement => {
                "Comprobar el relleno con dos dígitos en la propuesta existente.".into()
            }
            Step::Verify => "Verificar también 75 segundos.".into(),
            Step::Review => "Revisión simulada. Pendiente de decisión humana.".into(),
        })
    }
}

pub fn run() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = dir.path().join("demo.sqlite3");
    let mut store = Store::open(&db, dir.path())?;
    let (goal, created) = store.run_pilot(pilot::OBJECTIVE, Some("clock"), || {
        pilot::run_with(&Initial)
    })?;
    ensure!(created && goal.state == State::Review, "Falta la propuesta");
    let id = goal.id;
    let patch = store.pilot_review(id)?;
    let memory = store.memory(id, "D-001", 3)?;
    let team = Mode::Team {
        team: Team {
            coordinator: "cabra".into(),
            workers: vec!["sim-a".into(), "sim-b".into()],
            role: Role::CoordinateOnly,
            default_worker: None,
        },
    };
    store.set_mode(&team)?;
    drop(store);
    let mut store = Store::open(&db, dir.path())?;
    let mut catalog = BUILTIN.clone();
    let mut results = vec![];
    let preview = |step, destination, summary, evidence| Request {
        key: Uuid::new_v4(),
        destination,
        step,
        summary,
        evidence,
        participation: None,
    };
    let text = Registry {
        catalog: &catalog,
        aliases: Default::default(),
    };
    results.push(
        text.preview(
            &mut store,
            id,
            preview(Step::Explain, "cabra", "65 s produce 01:5", None),
        )?
        .approve(&Local("cabra"))?,
    );
    let proof = Edge::new("P1", "verificado_por", "Node · 2/2");
    ensure!(
        text.preview(
            &mut store,
            id,
            preview(Step::Coordinate, "cabra", "Consultar prueba", Some(&proof))
        )
        .is_err(),
        "Cabra de texto recibió herramientas"
    );
    // Install test-only profiles. No changes to the production catalog.
    let mut tools = catalog.profiles["cabra"].clone();
    tools.assign = true;
    tools.tools = Tools::Legion;
    tools.review = true;
    tools.propose_edits = true;
    for id in ["cabra", "sim-a", "sim-b"] {
        catalog.profiles.insert(id.into(), tools.clone());
    }
    let registry = Registry {
        catalog: &catalog,
        aliases: Default::default(),
    };
    for (step, to, summary, edge) in [
        (
            Step::Coordinate,
            "cabra",
            "Consultar resultado de Node",
            Some(&proof),
        ),
        (Step::Test, "sim-a", "Proponer caso límite", None),
        (
            Step::Implement,
            "sim-b",
            "Explicar la corrección pendiente",
            None,
        ),
        (
            Step::Verify,
            "sim-a",
            "Proponer una comprobación adicional",
            None,
        ),
        (Step::Review, "cabra", "Revisar sin aplicar", None),
    ] {
        // Only the synthetic answer explicitly selected for this hop is shared.
        let prior = &results.last().expect("initial explanation").answer;
        let approved = format!("{summary} · {prior}");
        let mut request = preview(step, to, summary, edge);
        request.summary = &approved;
        results.push(
            registry
                .preview(&mut store, id, request)?
                .approve(&Local(to))?,
        );
    }
    let (same, started) = store.run_pilot(pilot::OBJECTIVE, Some("clock"), || {
        anyhow::bail!("D-001 no debe repetirse")
    })?;
    ensure!(
        !started
            && same.id == id
            && same.state == State::Review
            && store.list()?.len() == 1
            && store.pilot_review(id)? == patch
            && store.memory(id, "D-001", 3)? == memory,
        "Cambió la propuesta o la memoria"
    );
    show(
        &json!({"simulated":true,"goal":id,"state":same.state,"review_sha256":format!("{:x}",Sha256::digest(patch.as_bytes())),"replayed":started,"handoffs":results}),
    )
}
