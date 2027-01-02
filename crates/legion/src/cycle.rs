//! Bounded plan / implementation / validation / review. No approval or filesystem
//! mutation of the original project is available through this interface.
use anyhow::{Result, bail, ensure};
use serde::{Deserialize, Serialize};

#[derive(Clone, Deserialize, Serialize, Debug)]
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

/// Only malformed model payloads may be requested again. Transport errors
/// and truncated generations do not establish a safe retry boundary.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Failure {
    InvalidPlan,
    InvalidEdits,
    InvalidReview,
    InvalidEnvelope,
    Context,
    Truncated,
    Timeout,
    Quota,
}
impl Failure {
    pub fn from_diagnostic(raw: &str) -> Option<Self> {
        let text = raw.to_ascii_lowercase();
        [
            (
                Self::Context,
                &[
                    "context_length_exceeded",
                    "context window",
                    "maximum context length",
                    "context limit exceeded",
                    "prompt is too long",
                    "input too long",
                    "context overflow",
                ][..],
            ),
            (
                Self::Quota,
                &[
                    "rate limit exceeded",
                    "rate limit reached",
                    "rate limited",
                    "rate_limit_exceeded",
                    "rate_limit_error",
                    "rate_limit_reached",
                    "rate_limit_exhausted",
                    "exceeded your quota",
                    "exceeded your rate limit",
                    "exceeded your usage limit",
                    "quota has been exceeded",
                    "insufficient_quota",
                    "quota exceeded",
                    "quota exhausted",
                    "exceeded your current quota",
                    "quota_exceeded",
                    "usage limit reached",
                    "usage limit exceeded",
                    "hit your usage limit",
                    "hit your rate limit",
                    "too many requests",
                ],
            ),
            (
                Self::Timeout,
                &["timed out", "timeout", "deadline exceeded"],
            ),
        ]
        .into_iter()
        .find(|(_, words)| words.iter().any(|w| text.contains(w)))
        .map(|(f, _)| f)
    }
    fn correction(self) -> Option<&'static str> {
        match self {
            Self::InvalidPlan => Some("Devuelve el encargo JSON con worker y task."),
            Self::InvalidEdits => {
                Some("Devuelve una lista JSON de ediciones con file, before y after.")
            }
            _ => None,
        }
    }
}
impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::InvalidPlan => "[invalid_json] JSON inválido en el plan",
            Self::InvalidEdits => "[invalid_json] JSON inválido en las ediciones",
            Self::InvalidReview => "[invalid_json] JSON inválido en la revisión",
            Self::InvalidEnvelope => "[invalid_response] Respuesta del proveedor incompatible",
            Self::Context => {
                "[context_exhausted] Contexto agotado. Reduce los archivos o recuerdos"
            }
            Self::Truncated => "[truncated] Respuesta truncada (finish_reason=length)",
            Self::Timeout => "[timeout] Tiempo de espera agotado",
            Self::Quota => "[quota] Cuota o límite de uso alcanzado",
        })
    }
}
impl std::error::Error for Failure {}

#[derive(Debug)]
pub struct Throttle(pub Option<u64>);
impl std::fmt::Display for Throttle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("[quota] HTTP 429")
    }
}
impl std::error::Error for Throttle {}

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
            Err(error)
                if attempt < attempts
                    && let Some(hint) =
                        error.downcast_ref::<Failure>().and_then(|f| f.correction()) =>
            {
                feedback = format!("{error}. {hint}");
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
pub enum Barrier {
    Admission(Box<Admission>),
    Goal(GoalBoundary),
    GoalStage(Box<crate::subtasks::Stage>),
    Verified(Box<Checkpoint>),
    Stage(Box<crate::subtasks::Stage>),
}
#[derive(Serialize, Deserialize)]
pub enum GoalBoundary {
    Plan,
    RetryPlan,
    Wave(Vec<usize>),
    Diagnose,
    Repair(usize),
    Stalled,
}
#[derive(Serialize, Deserialize, Clone)]
pub struct Admission {
    pub memory_digest: Option<String>,
    pub adapter: String,
    pub model: String,
    pub base: String,
    pub stage: Option<crate::subtasks::Stage>,
}
#[derive(Serialize, Deserialize)]
pub enum WorkerEvent {
    Throttled { after: Option<u64> },
    Barrier(Barrier),
    Progress(String),
    Complete(String, Vec<crate::Edge>),
    ChatFailed(crate::chat::Cause),
    Failed(String),
}

/// Bind a checkpoint to the exact prompt context without persisting graph text.
pub fn memory_digest(facts: &[crate::Fact]) -> anyhow::Result<String> {
    crate::patch::digest(&serde_json::to_vec(facts)?)
}
