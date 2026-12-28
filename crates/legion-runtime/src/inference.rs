use crate::adapters::resolve;
use anyhow::{Context, Result, bail, ensure};
use legion::cycle::Failure;
use legion::delegation::{Assignment, Coordinator, Worker};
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

// A diagnostic can contain several responses. Only the last status is
// authoritative, and its delay must come from its own contiguous headers.
pub(crate) fn retry_seconds(raw: &str) -> Option<u64> {
    let value = raw.trim_matches([' ', '\t']);
    if !value.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    value.parse().ok()
}

fn retry_after(lines: std::str::Lines<'_>) -> Option<u64> {
    let mut delay = None;
    for line in lines {
        let Some((key, value)) = line.split_once(':') else {
            break;
        };
        if key.is_empty() || key.bytes().any(|b| b.is_ascii_whitespace()) {
            break;
        }
        if key.eq_ignore_ascii_case("retry-after") {
            if delay.is_some() {
                return None;
            }
            delay = Some(retry_seconds(value)?);
        }
    }
    delay
}

fn response_status(raw: &str) -> Option<(u64, Option<u64>)> {
    let mut status = None;
    let mut lines = raw.lines();
    while let Some(line) = lines.next() {
        let mut words = line.split_whitespace();
        if matches!(
            words.next(),
            Some("HTTP" | "HTTP/1.0" | "HTTP/1.1" | "HTTP/2" | "HTTP/3")
        ) && let Some(code) = words
            .next()
            .filter(|s| s.len() == 3)
            .and_then(|s| s.parse::<u64>().ok())
            && (100..600).contains(&code)
        {
            status = Some((
                code,
                if code == 429 {
                    retry_after(lines.clone())
                } else {
                    None
                },
            ));
        } else if line.trim_start().starts_with('{')
            && let Ok(json) = serde_json::from_str::<Value>(line)
            && let Some(code) = [
                "/statusCode",
                "/error/statusCode",
                "/error/data/statusCode",
                "/response/status",
            ]
            .iter()
            .find_map(|path| {
                json.pointer(path)?
                    .as_u64()
                    .filter(|n| (100..600).contains(n))
            })
        {
            // Some CLIs echo the same HTTP status in a final JSON diagnostic.
            // A new HTTP status line always starts its own header block.
            if !matches!(status, Some((previous, _)) if previous == code) {
                status = Some((code, None));
            }
        }
    }
    status
}

pub(crate) fn failure(raw: &str) -> anyhow::Error {
    let status = response_status(raw);
    match status {
        Some((429, Some(delay))) => return legion::cycle::Throttle(Some(delay)).into(),
        Some((429, None)) => return Failure::Quota.into(),
        _ => {}
    }
    if let Some(reason) = Failure::from_diagnostic(raw)
        && (reason != Failure::Quota || status.is_none())
    {
        return reason.into();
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
#[cfg(unix)]
mod process;
#[cfg(unix)]
pub use process::provider_guard;
#[cfg(unix)]
pub(crate) use process::{Provider as ProviderProcess, hosted, watch_worker};

// Keep the direct-child fallback on platforms without Unix process groups.
#[cfg(not(unix))]
pub(crate) struct ProviderProcess(std::process::Child);
#[cfg(not(unix))]
impl ProviderProcess {
    pub(crate) fn spawn(mut command: Command) -> std::io::Result<Self> {
        command.spawn().map(Self)
    }

    pub(crate) fn try_wait(&mut self) -> std::io::Result<Option<std::process::ExitStatus>> {
        self.0.try_wait()
    }
}
#[cfg(not(unix))]
impl Drop for ProviderProcess {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub(crate) fn invoke(command: Command, prompt: &str, opencode: bool) -> Result<String> {
    invoke_with_timeout(command, prompt, opencode, Duration::from_secs(120))
}

fn invoke_with_timeout(
    mut command: Command,
    prompt: &str,
    opencode: bool,
    timeout: Duration,
) -> Result<String> {
    let temp = legion::local::scratch()?;
    if opencode {
        // OpenCode 2.x permissions. This config exists only in the temporary location.
        fs::write(temp.path().join("opencode.jsonc"), DENY_TOOLS)?;
    }
    let mut input = tempfile::tempfile()?;
    input.write_all(prompt.as_bytes())?;
    input.rewind()?;
    let out = tempfile::tempfile()?;
    let err = tempfile::tempfile()?;
    command
        .current_dir(temp.path())
        .stdin(input)
        .stdout(out.try_clone()?)
        .stderr(err.try_clone()?);
    let mut child = ProviderProcess::spawn(command).context("No se pudo iniciar la CLI")?;
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        let expired = start.elapsed() > timeout;
        if expired || out.metadata()?.len() > 2_097_152 || err.metadata()?.len() > 2_097_152 {
            if expired {
                bail!(Failure::Timeout)
            }
            bail!("Límite de salida excedido");
        }
        thread::sleep(Duration::from_millis(100));
    };
    drop(child);
    let stdout = read_output(out)?;
    if !status.success() {
        let stderr = read_output(err).unwrap_or_default();
        return Err(failure(&(stderr + "\n\n" + &stdout))).context(format!("CLI ({status})"));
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
    if response["type"] != "result"
        || response["subtype"] != "success"
        || response["is_error"] != false
    {
        return Err(failure(raw).context("Claude Code"));
    }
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

#[test]
fn quota_needs_a_status_or_provider_signal() {
    for raw in [
        "429 tokens",
        "id 429",
        "14290",
        "429",
        "HTTP 4290",
        "HTTP 0429",
        "HTTP 500\nRetry-After: 429",
        r#"{"tokens":429}"#,
    ] {
        let err = failure(&format!("{raw} PRIVATE"));
        assert!(
            !err.is::<legion::cycle::Throttle>() && !err.is::<Failure>(),
            "{raw}"
        );
        assert!(!err.to_string().contains("PRIVATE"));
    }
    for raw in [
        "HTTP/1.1 429",
        "HTTP/2 429",
        r#"{"error":{"data":{"statusCode":429}}}"#,
    ] {
        assert_eq!(
            failure(raw).downcast_ref::<Failure>(),
            Some(&Failure::Quota)
        );
    }
    assert_eq!(
        failure("HTTP 429\r\nRetry-After: 7")
            .downcast_ref::<legion::cycle::Throttle>()
            .unwrap()
            .0,
        Some(7)
    );
}

#[cfg(unix)]
#[test]
#[ignore = "Unix processes outside the verification sandbox"]
fn provider_group_is_reaped_on_timeout_and_overflow() -> Result<()> {
    use rustix::process::{Pid, test_kill_process};
    for overflow in [false, true] {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("pids");
        let mut command = Command::new("/bin/sh");
        command
            .arg("-c")
            .arg(
                r#"
            /bin/sleep 45 &
            echo "$$ $!" > "$1"
            if [ "$2" = yes ]; then /bin/dd if=/dev/zero bs=1048576 count=3; fi
            wait
        "#,
            )
            .arg("fake")
            .arg(&path)
            .arg(if overflow { "yes" } else { "no" });
        let error = invoke_with_timeout(
            command,
            "",
            false,
            Duration::from_secs(if overflow { 5 } else { 1 }),
        )
        .unwrap_err();
        if overflow {
            assert!(error.to_string().contains("salida excedido"), "{error:#}");
        } else {
            assert_eq!(
                error.downcast_ref::<Failure>(),
                Some(&Failure::Timeout),
                "{error:#}"
            );
        }
        let pids = fs::read_to_string(path)?;
        assert_eq!(pids.split_whitespace().count(), 2);
        for id in pids.split_whitespace() {
            let pid = Pid::from_raw(id.parse()?).unwrap();
            let start = Instant::now();
            while test_kill_process(pid) != Err(rustix::io::Errno::SRCH) {
                assert!(
                    start.elapsed() < Duration::from_secs(2),
                    "pid {id} sigue vivo"
                );
                thread::sleep(Duration::from_millis(20));
            }
        }
    }
    Ok(())
}

#[test]
fn retry_after_belongs_to_the_final_response_headers() {
    use legion::cycle::Throttle;
    let err = failure(
        "HTTP/1.1 503 Busy\r\nRetry-After: 90\r\n\r\nHTTP/2 429\r\nX-Id: a\r\nretry-after: 2",
    );
    assert_eq!(err.downcast_ref::<Throttle>().map(|t| t.0), Some(Some(2)));
    for raw in [
        "HTTP 503\nRetry-After: 8\nHTTP 429",
        "HTTP 429\n\nRetry-After: 90",
        "HTTP 429\nbody\nRetry-After: 90",
        "HTTP 429\nRetry-After: +7",
        "HTTP 429\nRetry-After: 7\nRetry-After: 9",
    ] {
        assert_eq!(
            failure(raw).downcast_ref::<Failure>(),
            Some(&Failure::Quota),
            "{raw}"
        );
    }
}

#[test]
fn avoid_pausing_on_quota_chatter_or_superseded_errors() {
    for raw in [
        "quota check passed\ninvalid configuration",
        "rate limit remaining: 42",
        "usage limit check passed",
        "HTTP 429\nRetry-After: 90\nHTTP 503",
        "HTTP 401\n\nquota exceeded",
        r#"{"error":{"statusCode":400,"message":"quota exceeded"}}"#,
    ] {
        let err = failure(raw);
        assert!(
            !err.is::<legion::cycle::Throttle>()
                && err.downcast_ref::<Failure>() != Some(&Failure::Quota),
            "{raw}"
        );
    }
    for raw in [
        "quota exceeded",
        "insufficient_quota",
        "rate_limit_error",
        "rate limit reached",
        "You've hit your usage limit",
        "Too many requests",
    ] {
        assert_eq!(
            failure(raw).downcast_ref::<Failure>(),
            Some(&Failure::Quota),
            "{raw}"
        );
    }
}

#[test]
fn json_echo_preserves_only_the_current_http_delay() {
    let raw = "HTTP/2 429\nRetry-After: 5\n\n";
    assert_eq!(
        response_status(&format!("{raw}{}", r#"{"error":{"statusCode":429}}"#)),
        Some((429, Some(5)))
    );
    assert_eq!(
        response_status(&format!("{raw}{}", r#"{"statusCode":503}"#)),
        Some((503, None))
    );
    assert_eq!(
        response_status(&format!("{raw}HTTP/2 429")),
        Some((429, None))
    );
    assert_eq!(
        claude_reply(r#"{"type":"result","is_error":true,"statusCode":429}"#)
            .unwrap_err()
            .downcast_ref::<Failure>(),
        Some(&Failure::Quota)
    );
}
