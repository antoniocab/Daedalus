pub mod discovery;
use anyhow::{Context, Result, bail, ensure};
use clap::{Args, Subcommand};
use legion::{
    State, Store,
    patch::{Receipt, token},
};
use legion_runtime::cycle::{clean, prepare};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    io::{self, IsTerminal, Write},
    path::Path,
};
#[derive(Subcommand)]
pub enum Cmd {
    /// Configura el reparto de los ciclos de equipo de este proyecto
    Policy {
        #[arg(value_parser=["manual","auto","propose","adaptive"])]
        mode: String,
    },
    /// Autoriza el plan de subtareas en pausa y continúa desde el último grupo
    Continue { id: i64 },
    /// Los agentes seleccionados reciben el objetivo, los archivos seleccionados y diagnósticos. Consume cuota
    Run(Box<Job>),
    /// Recupera la revisión y el diff sin reanudar los modelos
    Show { id: i64 },
    /// Inspecciona un intento incierto. Confirma la decisión sin modificar archivos.
    Reconcile {
        id: i64,
        #[arg(long)]
        confirm: Option<String>,
    },
    /// Aplica únicamente la propuesta revisada identificada por la huella
    Approve { id: i64, token: String },
    /// Registra la aprobación sin escribir archivos (host)
    Authorize { id: i64, token: String },
    /// Aplica una propuesta aprobada previamente (host)
    Apply { id: i64, token: String },
    /// Pausa al confirmar el siguiente grupo o antes de revisar el parche
    Pause { id: i64 },
    /// Autoriza a otro coordinador del equipo a concluir el ciclo pausado
    Switch {
        id: i64,
        #[arg(long, requires = "share_diff")]
        coordinator: String,
        #[arg(long)]
        share_diff: bool,
    },
    /// Cancela un ciclo en ejecución (host)
    Cancel { id: i64 },
    /// Descarta la propuesta sin modificar el proyecto
    Reject { id: i64 },
}

#[derive(Args, Clone, Serialize, Deserialize)]
pub struct Job {
    #[arg(skip)]
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub autonomous: bool,
    /// Gestiona la cuota de /goal con un host autorizado. Sin esta opción se conserva el modo manual
    #[arg(long,value_parser=["balanced","saving","night"])]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quota: Option<String>,
    /// Coste preventivo por llamada en puntos básicos (100 = 1 %)
    #[arg(long,requires="quota",value_parser=clap::value_parser!(u16).range(1..=10000))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quota_cost: Option<u16>,
    /// Expected local Codex profile UUID for managed goals. Never switches accounts.
    #[arg(long, requires = "quota")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codex_profile: Option<uuid::Uuid>,
    /// Prioriza este objetivo sin tocar la reserva manual
    #[arg(long, requires = "quota")]
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub important: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// Reparto por encargo. Requiere host y equipo
    #[arg(long,value_parser=["manual","auto","propose","adaptive"])]
    delegation: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    /// Autoriza otro ejecutor adaptador/modelo del equipo
    #[arg(long = "agent")]
    agents: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// Llamadas totales, incluidos plan y revisión (6 por defecto)
    #[arg(long)]
    call_budget: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// Segundos activos acumulados del ciclo con host, incluidas las reanudaciones (1–3600)
    #[arg(long,value_parser=clap::value_parser!(u64).range(1..=3600))]
    time_budget: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// Segundos máximos por grupo de subagentes o corrección (1–3600)
    #[arg(long,value_parser=clap::value_parser!(u64).range(1..=3600))]
    subtask_timeout: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// Máximo simultáneo de 1 a 4 (2 por defecto)
    #[arg(long)]
    parallel: Option<usize>,

    #[command(flatten)]
    #[serde(default, skip_serializing_if = "discovery::Options::is_default")]
    options: discovery::Options,
    task: String,
    /// Envía a los agentes recuerdos locales de esta consulta (máximo 2048 bytes)
    #[arg(long)]
    #[serde(skip_serializing_if = "Option::is_none")]
    recall: Option<String>,
    /// En modo equipo, modelo del coordinador para plan y revisión
    #[arg(long, requires = "worker_model")]
    #[serde(skip_serializing_if = "Option::is_none")]
    coordinator_model: Option<String>,
    /// Ejecutor del equipo. Si se omite, usa el preferido o el único compatible
    #[arg(long, requires = "worker_model")]
    #[serde(skip_serializing_if = "Option::is_none")]
    worker: Option<String>,
    /// Permite al coordinador ejecutar solo este encargo. Indica su ID en --worker.
    #[arg(long, requires = "worker")]
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    participate: bool,
    /// Modelo del ejecutor en modo equipo
    #[arg(long, requires = "coordinator_model")]
    #[serde(skip_serializing_if = "Option::is_none")]
    worker_model: Option<String>,
    /// Revisor adicional del equipo en formato adaptador/modelo (por ejemplo api/qwen4:iq3)
    #[arg(long, requires_all=["share_diff","coordinator_model"])]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reviewer: Option<String>,
    /// Autoriza compartir el objetivo, el diff con contexto y el resumen de pruebas con el revisor
    #[arg(long, requires = "reviewer")]
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    share_diff: bool,
    /// Consulta --version de los participantes antes del ciclo y registra solo las versiones
    #[arg(long)]
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    record_versions: bool,
    #[arg(long)]
    key: String,
    /// Ruta relativa editable, repetir por archivo
    #[arg(long = "file", required = true)]
    files: Vec<String>,
    /// Fuente o prueba de solo lectura que también se envía al modelo
    #[arg(long = "context")]
    context: Vec<String>,
    #[arg(long,default_value_t=3,default_value_if("reviewer",clap::builder::ArgPredicate::IsPresent,"1"),value_parser=clap::value_parser!(u8).range(1..=4))]
    /// Intentos de verificación del ciclo fijo o /goal. cycle run con reparto utiliza uno.
    attempts: u8,
}

impl From<Job> for legion_protocol::cycle::Job {
    fn from(job: Job) -> Self {
        Self {
            autonomous: job.autonomous,
            quota: job.quota,
            quota_cost: job.quota_cost,
            codex_profile: job.codex_profile,
            important: job.important,
            delegation: job.delegation,
            agents: job.agents,
            call_budget: job.call_budget,
            time_budget: job.time_budget,
            subtask_timeout: job.subtask_timeout,
            parallel: job.parallel,
            options: job.options.into(),
            task: job.task,
            recall: job.recall,
            coordinator_model: job.coordinator_model,
            worker: job.worker,
            participate: job.participate,
            worker_model: job.worker_model,
            reviewer: job.reviewer,
            share_diff: job.share_diff,
            record_versions: job.record_versions,
            key: job.key,
            files: job.files,
            context: job.context,
            attempts: job.attempts,
        }
    }
}
fn display(store: &Store, id: i64) -> Result<(State, String)> {
    let (state, detail) = store.cycle_review(id)?;
    let code = token(id, &detail, &store.approval_salt()?)?;
    render(id, state, &detail, code)
}
fn render(id: i64, state: State, detail: &str, code: String) -> Result<(State, String)> {
    let receipt: Receipt = serde_json::from_str(detail)?;
    let r = receipt.result;
    println!(
        "{}",
        clean(&format!(
            "#{} · {} · intento {}\n{}\n{}\n{}\nRevisión · {}\n{}",
            id,
            state.name(),
            r.attempt,
            receipt.task,
            r.plan,
            r.evidence,
            r.review,
            r.diff
        ))
    );
    if state == State::Review {
        println!(
            "Si la aplicación quedó incierta, usa cycle reconcile {id} antes de decidir.\n¿Apruebas estos cambios?\n  cycle approve {id} {code}\n  cycle reject {id}\nUsa el mismo proyecto y la misma base de datos."
        );
    }
    Ok((state, code))
}
fn approve(store: &mut Store, root: &Path, id: i64, code: &str) -> Result<()> {
    ensure!(store.cycle_root()? == root, "Proyecto incorrecto");
    store.approve_receipt(id, code)?;
    store.apply_receipt(id, code)?;
    println!("#{id} aplicado. No se prepararon archivos ni se creó un commit.");
    Ok(())
}
fn reject(store: &mut Store, id: i64) -> Result<()> {
    store.decide_cycle(id, false, |_| Ok(()))?;
    println!("#{id} rechazado. Proyecto intacto.");
    Ok(())
}

fn preview_recovery(id: i64, outcome: &str, confirmation: &str) -> Result<()> {
    let action = match outcome {
        "applied" => "El resultado coincide. Registrar como aplicado.",
        "review" => "La base está intacta. Retirar la aprobación y volver a revisión.",
        "rejected" => {
            "El contenido difiere. Cerrar la propuesta como rechazada, conservando incluso los cambios parciales."
        }
        _ => bail!("Resultado de recuperación desconocido"),
    };
    ensure!(
        confirmation.len() == 64 && confirmation.bytes().all(|c| c.is_ascii_hexdigit()),
        "Confirmación inválida"
    );
    println!(
        "#{id} · {action}\nRevisa el diff y los archivos. Esta decisión no modifica archivos ni repite el parche.\n  cycle reconcile {id} --confirm {confirmation}"
    );
    Ok(())
}
pub fn run(store: &mut Store, root: &Path, cmd: Cmd) -> Result<()> {
    let job = match cmd {
        Cmd::Reconcile { id, confirm } => {
            ensure!(store.cycle_root()? == root, "Proyecto incorrecto");
            let check = store.patch_intent(id)?.inspect()?;
            if let Some(code) = confirm {
                let state = store.confirm_recovery(check, &code)?;
                println!("#{id} · {} · Archivos conservados", state.name());
                return Ok(());
            }
            return preview_recovery(id, check.outcome().name(), &check.confirmation()?);
        }
        Cmd::Show { id } => return display(store, id).map(|_| ()),
        Cmd::Approve { id, token } => return approve(store, root, id, &token),
        Cmd::Reject { id } => return reject(store, id),
        Cmd::Policy { .. }
        | Cmd::Continue { .. }
        | Cmd::Pause { .. }
        | Cmd::Switch { .. }
        | Cmd::Authorize { .. }
        | Cmd::Apply { .. }
        | Cmd::Cancel { .. } => {
            bail!("Se requiere un host activo")
        }
        Cmd::Run(j) => j,
    };
    let mode = store
        .mode()?
        .context("Configura mode direct claude --model opus --executor sonnet")?;
    let memories = match &job.recall {
        Some(q) => store.recall(q, 2, 12, 2048)?,
        None => vec![],
    };
    ensure!(
        !job.autonomous && job.time_budget.is_none() && job.subtask_timeout.is_none(),
        "/goal y los límites de tiempo requieren un host activo y --host-profile"
    );
    // Keep the historical cold-mode label byte-for-byte for idempotency.
    let identity = job;
    let job = legion_protocol::cycle::Job::from((*identity).clone());
    let (label, work) = prepare(
        root,
        &job,
        mode,
        &store.effort_policy()?,
        memories,
        None,
        &identity,
    )?;
    let (goal, started) = store.run_cycle(&label, &job.key, work)?;

    if !started {
        println!("Recuperado sin repetir llamadas");
    }
    ensure!(
        matches!(goal.state, State::Review | State::Applied | State::Rejected),
        "Ciclo #{} en estado {}. Consulta history",
        goal.id,
        goal.state.name()
    );
    let (state, code) = display(store, goal.id)?;
    if started && state == State::Review && io::stdin().is_terminal() && io::stdout().is_terminal()
    {
        print!("Escribe APLICAR, RECHAZAR o pulsa Intro para dejarlo pendiente > ");
        io::stdout().flush()?;
        let mut line = String::new();
        io::stdin().read_line(&mut line)?;
        match line.trim() {
            "APLICAR" => approve(store, root, goal.id, &code)?,
            "RECHAZAR" => reject(store, goal.id)?,
            _ => println!("Pendiente de aprobación."),
        }
    }
    Ok(())
}

#[cfg(unix)]
pub fn live(
    db: &Path,
    profile: Option<&Path>,
    root: &Path,
    cmd: Cmd,
    mut caps: legion_protocol::capabilities::Capabilities,
) -> Result<()> {
    use legion_client::unix::Live;
    use legion_protocol::{
        Command, ErrorCode, Reply, capabilities::EngineCapability as Cap, cycle::CycleOp as Op,
    };
    let proof = if matches!(cmd, Cmd::Show { .. } | Cmd::Reconcile { confirm: None, .. }) {
        None
    } else {
        ensure!(
            profile.is_some() && !io::stdin().is_terminal(),
            "Usa --host-profile y proporciona el permiso de un uso por stdin"
        );
        let mut line = String::new();
        io::stdin().read_line(&mut line)?;
        Some(
            line.trim()
                .parse()
                .map_err(|_| ErrorCode::PermissionDenied)?,
        )
    };
    match cmd {
        Cmd::Policy { .. }
        | Cmd::Continue { .. }
        | Cmd::Pause { .. }
        | Cmd::Switch { .. }
        | Cmd::Run(_)
        | Cmd::Cancel { .. } => {
            caps.engine.insert(Cap::RunCycles);
        }
        Cmd::Show { .. } | Cmd::Reconcile { confirm: None, .. } => {}
        Cmd::Reconcile {
            confirm: Some(_), ..
        } => {
            caps.engine.insert(Cap::Decisions);
            caps.permissions.apply = true;
        }
        _ => {
            caps.engine.insert(Cap::Decisions);
            caps.permissions.approve = !matches!(cmd, Cmd::Apply { .. });
            caps.permissions.apply = matches!(cmd, Cmd::Approve { .. } | Cmd::Apply { .. });
        }
    }
    let mut client = Live::open_with_proof(db, profile, root, caps, proof)?;
    let project = client.project();
    let mut call = |operation| client.call(Command::Cycle { project, operation });
    let action = match cmd {
        Cmd::Reconcile { id, confirm: None } => {
            let Reply::PatchRecovery {
                project: p,
                goal,
                outcome,
                confirmation,
            } = call(Op::Reconcile {
                goal: id,
                confirm: None,
            })?
            else {
                bail!("Respuesta inesperada")
            };
            ensure!(
                p == project && goal == id,
                "Respuesta de otro proyecto o ciclo"
            );
            return preview_recovery(id, &outcome, &confirmation);
        }
        Cmd::Reconcile { id, confirm } => Op::Reconcile { goal: id, confirm },
        Cmd::Show { id } => {
            let mut detail = String::new();
            let mut fingerprint = None;
            loop {
                let Reply::CycleReview {
                    project: p,
                    goal,
                    state,
                    token,
                    chunk,
                    next,
                } = call(Op::Show {
                    goal: id,
                    offset: detail.len(),
                })?
                else {
                    bail!("Respuesta inesperada")
                };
                ensure!(
                    p == project
                        && goal == id
                        && !chunk.is_empty()
                        && fingerprint.get_or_insert(token.clone()) == &token,
                    "Revisión incompatible"
                );
                detail.push_str(&chunk);
                if let Some(after) = next {
                    ensure!(
                        detail.len() == after && after <= 2 * 1024 * 1024,
                        "Cursor inválido"
                    );
                } else {
                    let state = match state.as_str() {
                        "review" => State::Review,
                        "applied" => State::Applied,
                        "rejected" => State::Rejected,
                        _ => bail!("Estado incompatible"),
                    };
                    return render(id, state, &detail, token).map(|_| ());
                }
            }
        }
        Cmd::Run(job) => {
            let job = Box::new((*job).into());
            let Reply::Goal {
                project: p,
                goal,
                state,
                duplicate,
                ..
            } = call(Op::Run { job })?
            else {
                bail!("Respuesta inesperada")
            };
            ensure!(p == project, "Proyecto incorrecto");
            return crate::show(&json!({"id":goal,"state":state,"duplicate":duplicate}));
        }
        Cmd::Policy { mode } => Op::Policy { mode },
        Cmd::Continue { id } => Op::Continue { goal: id },
        Cmd::Pause { id } => Op::Pause { goal: id },
        Cmd::Switch {
            id,
            coordinator,
            share_diff,
        } => Op::Switch {
            goal: id,
            coordinator,
            share_diff,
        },
        Cmd::Cancel { id } => Op::Cancel { goal: id },
        Cmd::Reject { id } => Op::Reject { goal: id },
        Cmd::Authorize { id, token } => Op::Approve { goal: id, token },
        Cmd::Apply { id, token } => Op::Apply { goal: id, token },
        Cmd::Approve { id, token } => {
            ensure!(
                matches!(
                    call(Op::Approve {
                        goal: id,
                        token: token.clone()
                    })?,
                    Reply::Accepted { .. }
                ),
                "Aprobación no confirmada"
            );
            Op::Apply { goal: id, token }
        }
    };
    ensure!(
        matches!(call(action)?, Reply::Accepted { .. }),
        "Operación no confirmada"
    );
    println!("Operación confirmada por Legion Host");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[derive(Parser)]
    struct Request {
        #[command(flatten)]
        job: Job,
    }

    #[test]
    fn typed_cycle_keeps_legacy_context_and_identity() {
        let job = Request::parse_from([
            "legion",
            "implement",
            "--key",
            "test",
            "--file",
            "src/lib.rs",
            "--context",
            "test.rs",
            "--recall",
            "graph",
            "--quota",
            "balanced",
            "--important",
        ])
        .job;
        let old: legion_protocol::cycle::Job =
            serde_json::from_value(serde_json::to_value(&job).unwrap()).unwrap();
        let typed = legion_protocol::cycle::Job::from(job);
        assert_eq!(
            serde_json::to_value(typed).unwrap(),
            serde_json::to_value(old).unwrap()
        );
    }
}
