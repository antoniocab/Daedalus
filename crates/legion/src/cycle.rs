//! Bounded plan / implementation / validation / review. No approval or filesystem
//! mutation of the original project is available through this interface.
use anyhow::{Result, bail, ensure};
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Edit {
    pub file: String,
    pub before: String,
    pub after: String,
}

pub struct Draft {
    pub plan: String,
    pub edits: Vec<Edit>,
}
pub struct Checked {
    pub diff: String,
    pub evidence: String,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Verdict {
    pub approved: bool,
    pub review: String,
}

pub trait Engine {
    fn propose(&mut self, feedback: &str) -> Result<Draft>;
    fn check(&mut self, edits: &[Edit]) -> Result<Checked>;
    fn review(&mut self, draft: &Draft, checked: &Checked) -> Result<Verdict>;
}

#[derive(Serialize, Deserialize)]
pub struct Proposal {
    pub plan: String,
    pub review: String,
    pub evidence: String,
    pub diff: String,
    pub attempt: u8,
}

pub fn run(
    engine: &mut impl Engine,
    attempts: u8,
    log: &dyn Fn(&str) -> Result<()>,
) -> Result<Proposal> {
    run_checked(engine, attempts, log, |_, _, _| Ok(()))
}

pub fn run_checked(
    engine: &mut impl Engine,
    attempts: u8,
    log: &dyn Fn(&str) -> Result<()>,
    mut verified: impl FnMut(&Draft, &Checked, u8) -> Result<()>,
) -> Result<Proposal> {
    ensure!((1..=4).contains(&attempts), "Elige de 1 a 4 intentos");
    let mut feedback = String::new();
    for attempt in 1..=attempts {
        log(&format!(
            "Intento {attempt}/{attempts} · planificación y delegación"
        ))?;
        let draft = match engine.propose(&feedback) {
            Ok(draft) => draft,
            Err(error) if error.is::<serde_json::Error>() => {
                feedback="Propuesta ilegible. Devuelve únicamente una lista JSON de ediciones con file, before y after.".into();
                log(&feedback)?;
                continue;
            }
            Err(error) => return Err(error),
        };
        ensure!(!draft.plan.trim().is_empty(), "Plan vacío");
        log(&draft.plan)?;
        log("Comprobación de alcance, formato, compilación, pruebas y Clippy")?;
        let problem = match engine.check(&draft.edits) {
            Err(e) => format!("Validación fallida · {e:#}"),
            Ok(check) => {
                ensure!(
                    !check.diff.is_empty() && !check.evidence.is_empty(),
                    "Faltan pruebas o cambios"
                );
                log(&check.evidence)?;
                verified(&draft, &check, attempt)?;
                log("Revisión final del diff y las pruebas")?;
                let verdict = engine.review(&draft, &check)?;
                ensure!(!verdict.review.trim().is_empty(), "Revisión vacía");
                log(&verdict.review)?;
                if verdict.approved {
                    return Ok(Proposal {
                        plan: draft.plan,
                        review: verdict.review,
                        evidence: check.evidence,
                        diff: check.diff,
                        attempt,
                    });
                }
                format!("Cambios solicitados en revisión · {}", verdict.review)
            }
        };
        log(&problem)?;
        feedback = format!(
            "{}\nPropuesta anterior (descartada): {}",
            problem,
            serde_json::to_string(&draft.edits)?
        );
    }
    bail!("Agotados {attempts} intentos. Consulta el historial. No se aplicaron cambios")
}

#[derive(Serialize, Deserialize)]
pub struct Checkpoint {
    pub receipt: crate::patch::Receipt,
    pub worker: String,
    pub edges: Vec<crate::Edge>,
}

/// Private protocol over dedicated pipes. The worker never opens the catalog.
#[derive(Serialize, Deserialize)]
pub enum WorkerEvent {
    Verified(Box<Checkpoint>),
    Progress(String),
    Complete(String, Vec<crate::Edge>),
    Failed(String),
}
