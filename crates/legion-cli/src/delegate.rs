use crate::{adapters, pilot};
use anyhow::{Context, Result, ensure};
use clap::Args;
use legion::{State, Store, TextWorker, delegation::Delegation};

#[derive(Args)]
#[command(group(clap::ArgGroup::new("input").required(true).args(["pilot","text"])))]
pub struct Job {
    /// Corrige el reloj D-001 en una copia temporal
    #[arg(long)]
    pilot: bool,
    /// Encargo de texto sin acceso al proyecto
    #[arg(long)]
    text: Option<String>,
    /// Identificador para recuperar el mismo resultado sin consumir cuota otra vez
    #[arg(long, required = true)]
    key: String,
    /// Modelo coordinador de la suscripción OpenCode Go
    #[arg(long, default_value = "opencode-go/deepseek-v4.1-flash")]
    model: String,
    /// Variante de razonamiento del coordinador, si el modelo de Go la ofrece
    #[arg(long)]
    effort: Option<legion::Effort>,
    /// Esfuerzo pedido al trabajador de Claude Code
    #[arg(long)]
    executor_effort: Option<legion::Effort>,
}

struct Clock<'a>(&'a Delegation<'a>);

impl TextWorker for Clock<'_> {
    fn id(&self) -> &str {
        "claude"
    }
    fn propose(&self, objective: &str, source: &str) -> Result<String> {
        let expr = self.0.run(objective, Some(source))?;
        let expr = clock_expression(&expr)?;
        Ok(source.replacen("+ String(resto)", &format!("+ {expr}"), 1))
    }
}

// Limit the proposal to a tiny grammar before Node sees it. Only numeric arguments
// survive. The test suite, not this parser, decides if the chosen arguments are right.
pub(crate) fn clock_expression(text: &str) -> Result<String> {
    let text = text.trim().trim_end_matches(';').trim();
    let args = text
        .strip_prefix("String(resto).padStart(")
        .and_then(|s| s.strip_suffix(')'))
        .context("Expresión de reloj fuera de alcance")?;
    let (width, fill) = args
        .split_once(',')
        .context("Faltan argumentos de padStart")?;
    let width = width.trim().parse::<u8>()?;
    let fill = fill.trim().as_bytes();
    ensure!(
        width <= 9
            && fill.len() == 3
            && matches!(fill[0], b'\'' | b'"')
            && fill[0] == fill[2]
            && fill[1].is_ascii_digit(),
        "Argumentos de relleno no permitidos"
    );
    Ok(format!(
        "String(resto).padStart({width}, '{}')",
        char::from(fill[1])
    ))
}

pub fn run(store: &mut Store, mut job: Job) -> Result<()> {
    let mode = store
        .mode()?
        .context("Configura mode team --coordinator opencode --worker claude")?;
    let objective = job.text.as_deref().unwrap_or(pilot::OBJECTIVE).trim();
    let decision = crate::effort::decide(
        store,
        Some(&mode),
        objective,
        legion::effort::Levels {
            effort: job.effort,
            executor_effort: job.executor_effort,
        },
    )?;
    job.effort = decision.requested.effort;
    job.executor_effort = decision.requested.executor_effort;
    let kind = if job.pilot { "D-001" } else { "Texto" };
    let coordinator = job.effort.map_or_else(
        || job.model.clone(),
        |e| format!("{}#{}", job.model, e.name()),
    );
    let worker = job
        .executor_effort
        .map_or_else(|| "claude".to_string(), |e| format!("claude#{}", e.name()));
    let title = format!("{kind} · {coordinator} → {worker} · {objective}");
    let (goal, started) = store.run_delegation(&title, &job.key, |record| {
        let (brain, worker) = adapters::adapters(&job.model, job.effort, job.executor_effort)?;
        let log = |line: &str| {
            record(line)?;
            eprintln!("{line}");
            Ok(())
        };
        log(&serde_json::to_string(&decision)?)?;
        let route = Delegation::new(&mode, &brain, &worker, &log)?;
        let origin = if job.pilot { "D-001" } else { "Tarea" };
        let mut edges = route.edges(origin);
        edges.push(legion::Edge::new("opencode", "modelo", &coordinator));
        if let Some(level) = job.executor_effort {
            edges.push(legion::Edge::new(
                "claude",
                "esfuerzo_solicitado",
                level.name(),
            ));
        }
        if job.pilot {
            let (detail, proof) = pilot::run_with(&Clock(&route))?;
            edges.extend(proof);
            Ok((detail, edges))
        } else {
            let answer = route.run(objective, None)?;
            Ok((answer, edges))
        }
    })?;
    println!(
        "#{} · {} · {}",
        goal.id,
        goal.state.name(),
        if started {
            "ejecutado"
        } else {
            "recuperado sin repetir"
        }
    );
    if let Some(last) = store.history(goal.id)?.last() {
        println!("{}", last.detail);
    }
    ensure!(goal.state == State::Review, "No hay resultado para revisar");
    Ok(())
}

#[test]
fn clock_never_executes_arbitrary_model_output() {
    for s in [
        "String(resto).padStart(2, '0'); run()",
        "String(resto).padStart(10000, '0')",
        "process.exit()",
    ] {
        assert!(clock_expression(s).is_err());
    }
    assert_eq!(
        clock_expression("String(resto).padStart(2,\"0\")").unwrap(),
        "String(resto).padStart(2, '0')"
    );
}
