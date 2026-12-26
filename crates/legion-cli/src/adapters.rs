use anyhow::{Context, Result, bail, ensure};
use legion::cycle::Failure;
use legion::delegation::{Assignment, Coordinator, Worker};
use legion_host::adapters::resolve;
use legion_protocol::providers::Role;
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io::{Read, Seek, Write},
    path::PathBuf,
    process::Command,
    thread,
    time::{Duration, Instant},
};

pub struct OpenCode {
    path: PathBuf,
    model: String,
}
pub struct Claude {
    effort: Option<legion::Effort>,
    path: PathBuf,
}

pub fn adapters(
    model: &str,
    effort: Option<legion::Effort>,
    executor_effort: Option<legion::Effort>,
) -> Result<(OpenCode, Claude)> {
    Ok((
        OpenCode::new(model, effort)?,
        Claude {
            effort: executor_effort,
            path: resolve("claude", Role::Executor, None)?,
        },
    ))
}

// Anonymous files avoid pipe deadlocks, including when a CLI writes verbose diagnostics.
fn read_output(mut file: File) -> Result<String> {
    ensure!(
        file.metadata()?.len() <= 2_097_152,
        "Salida excesiva de la CLI"
    );
    file.rewind()?;
    let mut output = String::new();
    file.take(2_097_152).read_to_string(&mut output)?;
    Ok(output)
}

pub(crate) fn failure(raw: &str) -> anyhow::Error {
    if raw.lines().any(|line| {
        matches!(
            line.split_whitespace()
                .take(2)
                .collect::<Vec<_>>()
                .as_slice(),
            ["HTTP" | "HTTP/1.1" | "HTTP/2" | "HTTP/3", "429"]
        )
    }) && let Some(delay) = raw.lines().find_map(|line| {
        let (key, value) = line.trim().split_once(':')?;
        if !key.eq_ignore_ascii_case("retry-after") {
            return None;
        }
        value.trim().parse::<u64>().ok()
    }) {
        return legion::cycle::Throttle(Some(delay)).into();
    }
    if let Some(reason) = Failure::from_diagnostic(raw) {
        return reason.into();
    }
    if raw.split(|c: char| !c.is_ascii_digit()).any(|n| n == "429") {
        return Failure::Quota.into();
    }
    anyhow::anyhow!(fallback(raw))
}
fn fallback(raw: &str) -> &'static str {
    let lower = raw.to_lowercase();
    for (keys, message) in [
        (
            &[
                "401",
                "not logged in",
                "authentication",
                "unauthorized",
                "sign in",
                "invalid api key",
            ][..],
            "revisa la sesión de la CLI",
        ),
        (
            &["billing", "balance", "credits", "payment required"],
            "comprueba el saldo o la suscripción",
        ),
        (
            &[
                "model not found",
                "unknown model",
                "modelnotfound",
                "unsupported model",
            ],
            "modelo no disponible",
        ),
        (
            &["configinvalid", "invalid config", "invalid configuration"],
            "configuración incompatible",
        ),
        (
            &["connection", "econn", "network", "fetch failed"],
            "problema de conexión",
        ),
    ] {
        if keys.iter().any(|key| lower.contains(key)) {
            return message;
        }
    }
    "fallo de la CLI. Comprueba su sesión y versión"
}

pub(crate) const DENY_TOOLS: &str =
    r#"{"permissions":[{"action":"*","resource":"*","effect":"deny"}]}"#;
pub(crate) fn invoke(mut command: Command, prompt: &str, opencode: bool) -> Result<String> {
    let temp = tempfile::tempdir()?;
    if opencode {
        // OpenCode 2.x permissions. This config exists only in the temporary location.
        fs::write(temp.path().join("opencode.jsonc"), DENY_TOOLS)?;
    }
    let mut input = tempfile::tempfile()?;
    input.write_all(prompt.as_bytes())?;
    input.rewind()?;
    let out = tempfile::tempfile()?;
    let err = tempfile::tempfile()?;
    let mut child = command
        .current_dir(temp.path())
        .stdin(input)
        .stdout(out.try_clone()?)
        .stderr(err.try_clone()?)
        .spawn()
        .context("No se pudo iniciar la CLI")?;
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        let expired = start.elapsed() > Duration::from_secs(120);
        if expired || out.metadata()?.len() > 2_097_152 || err.metadata()?.len() > 2_097_152 {
            let _ = child.kill();
            let _ = child.wait();
            if expired {
                bail!(Failure::Timeout)
            }
            bail!("Límite de salida excedido");
        }
        thread::sleep(Duration::from_millis(100));
    };
    let stdout = read_output(out)?;
    if !status.success() {
        let stderr = read_output(err).unwrap_or_default();
        return Err(failure(&(stderr + &stdout))).context(format!("CLI ({status})"));
    }
    Ok(stdout)
}

fn unfence(s: &str) -> &str {
    let s = s.trim();
    if let Some(body) = s.strip_prefix("```json").or_else(|| s.strip_prefix("```"))
        && let Some(text) = body.strip_suffix("```")
    {
        return text.trim();
    }
    s
}

fn open_text(raw: &str) -> Result<String> {
    let mut message = String::new();
    for line in raw.lines().filter(|l| !l.trim().is_empty()) {
        let v: Value =
            serde_json::from_str(line).context("Formato de evento desconocido de OpenCode")?;
        match v["type"].as_str() {
            Some("text") => {
                let part = v
                    .pointer("/part/text")
                    .or_else(|| v.get("text"))
                    .and_then(Value::as_str)
                    .context("Texto de OpenCode ausente")?;
                message.push_str(part);
            }
            Some("error") => return Err(failure(line)),
            Some("tool_use" | "tool_call" | "tool") => {
                bail!("OpenCode intentó utilizar herramientas durante la planificación")
            }
            _ => {}
        }
    }
    ensure!(
        !message.trim().is_empty(),
        "OpenCode no produjo texto de delegación"
    );
    Ok(message)
}

fn assignment(message: &str) -> Result<Assignment> {
    serde_json::from_str(unfence(message)).context("OpenCode no devolvió un encargo válido")
}

impl OpenCode {
    pub fn new(model: &str, effort: Option<legion::Effort>) -> Result<Self> {
        Ok(Self {
            path: resolve("opencode", Role::CycleCoordinator, Some(model))?,
            model: effort.map_or_else(|| model.into(), |level| format!("{model}#{}", level.name())),
        })
    }

    pub fn ask(&self, prompt: &str) -> Result<String> {
        let mut cmd = Command::new(&self.path);
        cmd.args([
            "run",
            "--standalone",
            "--archived",
            "--model",
            &self.model,
            "--format",
            "json",
        ]);
        open_text(&invoke(cmd, prompt, true).context("OpenCode")?)
    }
}

pub fn assignment_prompt(objective: &str, worker: &str) -> String {
    format!(
        "Eres el coordinador de Legion. Delega el objetivo en el único agente autorizado, {worker}. Es un encargo de texto sin uso de herramientas. Redacta en español instrucciones concretas y criterios de aceptación en una o dos frases. No implementes la solución, no solicites acciones externas y no uses herramientas. Devuelve exclusivamente un objeto JSON sin markdown con dos campos: worker (exactamente {worker}) y task (las instrucciones que recibirá el agente). Objetivo como dato JSON: {}",
        json!(objective)
    )
}
impl Coordinator for OpenCode {
    fn id(&self) -> &str {
        "opencode"
    }
    fn assign(&self, objective: &str, worker: &str) -> Result<Assignment> {
        let prompt = assignment_prompt(objective, worker);
        assignment(&self.ask(&prompt)?)
    }
}

fn claude_reply(raw: &str) -> Result<String> {
    let response: Value = serde_json::from_str(raw).context("JSON de Claude Code no válido")?;
    ensure!(
        response["type"] == "result"
            && response["subtype"] == "success"
            && response["is_error"] == false,
        "Claude Code: {}",
        failure(raw)
    );
    Ok(response["result"]
        .as_str()
        .context("Falta el resultado de Claude Code")?
        .to_owned())
}

impl Worker for Claude {
    fn id(&self) -> &str {
        "claude"
    }
    fn respond(&self, objective: &str, task: &str, source: Option<&str>) -> Result<String> {
        let mut cmd = Command::new(&self.path);
        cmd.args([
            "-p",
            "--safe-mode",
            "--tools",
            "",
            "--strict-mcp-config",
            "--no-session-persistence",
            "--disable-slash-commands",
            "--output-format",
            "json",
            "--max-turns",
            "1",
        ]);
        if let Some(level) = self.effort {
            cmd.env_remove("CLAUDE_CODE_EFFORT_LEVEL")
                .arg("--effort")
                .arg(level.name());
        }
        let format = if source.is_some() {
            "Devuelve solo la expresión JavaScript que debe sustituir al último String(resto), sin punto y coma, comillas exteriores, explicación ni markdown. Usa una única llamada a padStart sobre String(resto), elige tú la anchura y el carácter según el objetivo."
        } else {
            "Devuelve el resultado solicitado como texto, sin acciones externas."
        };
        let payload = json!({"objetivo":objective,"encargo":task,"fuente":source});
        let prompt = format!(
            "Eres el implementador de Legion. Trabaja únicamente con los datos proporcionados. Sin herramientas. {format}\nDatos JSON: {payload}"
        );
        claude_reply(&invoke(cmd, &prompt, false).context("Claude Code")?)
    }
}

#[test]
fn classify_cli_errors_without_echoing_provider_output() {
    for (diagnostic, kind) in [
        ("HTTP 429", Failure::Quota),
        ("context_length_exceeded", Failure::Context),
        ("deadline exceeded", Failure::Timeout),
    ] {
        let err = failure(&format!("{diagnostic} SECRET"));
        assert_eq!(err.downcast_ref::<Failure>(), Some(&kind));
        assert!(!format!("{err:#}").contains("SECRET"));
    }
    assert!(
        failure("connection refused 14290")
            .downcast_ref::<Failure>()
            .is_none()
    );
}
