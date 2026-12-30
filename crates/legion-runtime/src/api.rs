//! OpenAI-compatible Chat Completions. Only the local process chooses the destination.
use anyhow::{Result, anyhow, bail, ensure};
use legion::cycle::Failure;
use serde::Deserialize;
use std::{env, fs, io::Read, path::PathBuf, time::Duration};
use ureq::http::Uri;

fn endpoint(base: &str) -> Result<Uri> {
    let uri: Uri = format!("{}/chat/completions", base.trim_end_matches('/'))
        .parse()
        .map_err(|_| anyhow!("LEGION_API_BASE_URL inválida"))?;
    let host = uri.host().unwrap_or_default();
    ensure!(
        !host.is_empty()
            && !base.contains(['@', '?', '#', '\\'])
            && (uri.scheme_str() == Some("https")
                || (uri.scheme_str() == Some("http") && local_host(host))),
        "Usa HTTPS o HTTP local, sin credenciales ni parámetros"
    );
    Ok(uri)
}

fn local_host(host: &str) -> bool {
    matches!(host, "127.0.0.1" | "localhost" | "[::1]")
}
fn policy(url: &Uri, seconds: Option<&str>, unload: Option<&str>) -> Result<(u64, Option<Uri>)> {
    if !local_host(url.host().unwrap_or_default()) {
        return Ok((180, None));
    }
    let timeout = seconds
        .unwrap_or("600")
        .parse::<u64>()
        .ok()
        .filter(|s| (1..=3600).contains(s))
        .ok_or_else(|| anyhow!("LEGION_LOCAL_TIMEOUT_SECS requiere entre 1 y 3600 segundos"))?;
    let enabled = match unload {
        None => url.port_u16() == Some(11434) && url.path() == "/v1/chat/completions",
        Some("1") => true,
        Some("0") => false,
        _ => bail!("LEGION_OLLAMA_UNLOAD requiere 0 o 1"),
    };
    let endpoint = if enabled {
        let mut parts = url.clone().into_parts();
        parts.path_and_query = Some("/api/generate".parse()?);
        Some(Uri::from_parts(parts)?)
    } else {
        None
    };
    Ok((timeout, endpoint))
}
fn output_limit(value: Option<&str>) -> Result<u32> {
    let raw = value.unwrap_or("2048");
    ensure!(
        raw.bytes().all(|c| c.is_ascii_digit()),
        "LEGION_API_MAX_TOKENS requiere un entero positivo"
    );
    raw.parse::<u32>()
        .ok()
        .filter(|n| (1..=131072).contains(n))
        .ok_or_else(|| anyhow!("LEGION_API_MAX_TOKENS requiere entre 1 y 131072 tokens"))
}

struct Config {
    max_tokens: u32,
    local: bool,
    timeout: u64,
    unload: Option<Uri>,
    url: Uri,
    token: Option<String>,
    stop: Option<String>,
}
fn config() -> Result<Config> {
    let limit = env::var_os("LEGION_API_MAX_TOKENS")
        .map(|v| {
            v.into_string()
                .map_err(|_| anyhow!("LEGION_API_MAX_TOKENS inválido"))
        })
        .transpose()?;
    let max_tokens = output_limit(limit.as_deref())?;
    let stop = env::var_os("LEGION_API_STOP")
        .map(|s| {
            s.into_string()
                .map_err(|_| anyhow!("LEGION_API_STOP inválido"))
        })
        .transpose()?;
    ensure!(
        stop.as_ref()
            .is_none_or(|s| !s.is_empty() && s.len() <= 128),
        "LEGION_API_STOP requiere entre 1 y 128 bytes"
    );
    let url = endpoint(
        &env::var("LEGION_API_BASE_URL").map_err(|_| anyhow!("Falta LEGION_API_BASE_URL"))?,
    )?;
    let token = env::var_os("LEGION_API_KEY_FILE")
        .map(|name| -> Result<String> {
            let path = PathBuf::from(name);
            ensure!(
                path.is_absolute() && path.is_file(),
                "LEGION_API_KEY_FILE requiere un archivo absoluto"
            );
            let file = legion::local::private(&path)?;
            let mut s = String::new();
            file.take(8193).read_to_string(&mut s)?;
            ensure!(
                s.len() <= 8192
                    && !s.trim().is_empty()
                    && s.trim().bytes().all(|b| b.is_ascii_graphic()),
                "Clave de API inválida"
            );
            Ok(format!("Bearer {}", s.trim()))
        })
        .transpose()?;
    let local = local_host(url.host().unwrap_or_default());
    let (timeout, unload) = policy(
        &url,
        env::var("LEGION_LOCAL_TIMEOUT_SECS").ok().as_deref(),
        env::var("LEGION_OLLAMA_UNLOAD").ok().as_deref(),
    )?;
    Ok(Config {
        max_tokens,
        url,
        token,
        stop,
        local,
        timeout,
        unload,
    })
}

pub fn configured() -> bool {
    config().is_ok()
}

#[derive(Deserialize)]
struct Completion {
    usage: Option<serde_json::Value>,
    choices: Vec<Choice>,
}
#[derive(Deserialize)]
struct Choice {
    finish_reason: String,
    message: Message,
}
#[derive(Deserialize)]
struct Message {
    role: String,
    content: String,
    tool_calls: Option<serde_json::Value>,
    function_call: Option<serde_json::Value>,
}

fn decode(bytes: &[u8]) -> Result<String> {
    decode_with_partial(bytes, &mut |_| Ok(()))
}

// Only chat may display partial text. Planning and execution still reject it.
fn decode_with_partial(
    bytes: &[u8],
    partial: &mut impl FnMut(&str) -> Result<()>,
) -> Result<String> {
    let response: Completion =
        serde_json::from_slice(bytes).map_err(|_| anyhow!(Failure::InvalidEnvelope))?;
    if env::var("LEGION_API_REPORT_USAGE").as_deref() == Ok("1")
        && let Some(usage) = response.usage
    {
        let count = |field: &str| {
            usage[field]
                .as_u64()
                .map(|n| n.to_string())
                .unwrap_or_else(|| "?".to_owned())
        };
        eprintln!(
            "API · tokens de entrada {} · salida {}",
            count("prompt_tokens"),
            count("completion_tokens")
        );
    }
    let [choice]: [Choice; 1] = response
        .choices
        .try_into()
        .map_err(|_| anyhow!("Se esperaba una respuesta"))?;
    let m = choice.message;
    let valid_text = m.role == "assistant"
        && m.tool_calls
            .as_ref()
            .is_none_or(|v| v.as_array().is_some_and(Vec::is_empty))
        && m.function_call.is_none();
    match choice.finish_reason.as_str() {
        "stop" => {}
        "length" => {
            if valid_text && !m.content.trim().is_empty() && m.content.len() <= 262144 {
                partial(&m.content)?;
            }
            bail!(Failure::Truncated)
        }
        "content_filter" => bail!("El proveedor filtró la respuesta"),
        "tool_calls" | "function_call" => bail!("La API solicitó herramientas no habilitadas"),
        _ => bail!("La API no completó la generación"),
    }
    ensure!(
        !m.content.trim().is_empty(),
        "La API devolvió texto vacío. Revisa la plantilla y las secuencias de parada"
    );
    ensure!(
        valid_text && m.content.len() <= 262144,
        "Respuesta de API incompleta o no textual"
    );
    Ok(m.content)
}

pub(crate) fn agent(timeout: u64) -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        .proxy(None)
        .timeout_global(Some(Duration::from_secs(timeout)))
        .build()
        .new_agent()
}
fn retry_delay(headers: &ureq::http::HeaderMap) -> Option<u64> {
    let mut values = headers.get_all("retry-after").iter();
    let value = values.next()?.to_str().ok()?;
    if values.next().is_some() {
        return None;
    }
    crate::inference::retry_seconds(value)
}

fn http_failure(status: u16, headers: &ureq::http::HeaderMap, body: &[u8]) -> anyhow::Error {
    let reason = match status {
        429 => {
            if let Some(delay) = retry_delay(headers) {
                return legion::cycle::Throttle(Some(delay)).into();
            }
            Some(Failure::Quota)
        }
        408 | 504 => Some(Failure::Timeout),
        400 | 422 => serde_json::from_slice::<serde_json::Value>(body)
            .ok()
            .and_then(|v| {
                ["/error/code", "/error/type", "/error/message", "/error"]
                    .iter()
                    .filter_map(|path| v.pointer(path)?.as_str())
                    .find_map(Failure::from_diagnostic)
            }),
        _ => None,
    };
    match reason {
        Some(f) => anyhow!(f).context(format!("API HTTP {status}")),
        None => anyhow!("API HTTP {status}"),
    }
}
fn request_error(err: ureq::Error, timeout: u64) -> anyhow::Error {
    match err {
        ureq::Error::Timeout(_) => anyhow!(Failure::Timeout).context(format!(
            "Tiempo de espera agotado tras {timeout} s en la API"
        )),
        ureq::Error::Io(ref e) if e.kind() == std::io::ErrorKind::TimedOut => {
            anyhow!(Failure::Timeout).context(format!(
                "Tiempo de espera agotado tras {timeout} s en la API"
            ))
        }
        _ => anyhow!("No se pudo completar la petición API"),
    }
}

fn unload_model(url: &Uri, model: &str) -> Result<()> {
    let body = serde_json::json!({"model":model,"keep_alive":0,"stream":false});
    let response = agent(15)
        .post(url.clone())
        .header("Content-Type", "application/json")
        .send(body.to_string().as_bytes())
        .map_err(|_| anyhow!("Ollama no confirmó la liberación del modelo"))?;
    ensure!(
        response.status().is_success(),
        "Ollama rechazó la liberación del modelo"
    );
    Ok(())
}

// The hosted worker may be killed during a blocking request. An independent
// process observes EOF on both normal completion and abrupt worker exit.
#[cfg(unix)]
pub fn ollama_guard() -> Result<()> {
    let url = endpoint(&env::var("LEGION_API_BASE_URL")?)?;
    let (_, unload) = policy(&url, None, Some("1"))?;
    let local = unload.ok_or_else(|| anyhow!("Se requiere Ollama local"))?;
    let model = env::var("LEGION_UNLOAD_MODEL")?;
    ensure!(std::io::stdin().read(&mut [0])? == 0, "Control inesperado");
    unload_model(&local, &model)
}

#[cfg(unix)]
fn guard_model(lease: &fs::File, model: &str) -> Result<std::process::Child> {
    use std::{
        os::unix::process::CommandExt,
        process::{Command, Stdio},
    };
    // stdout is unused. Pass a duplicate of the locked file through it so
    // another session cannot acquire the lease before cleanup finishes.
    Ok(Command::new(env::current_exe()?)
        .arg("ollama-guard")
        .process_group(0)
        .env_clear()
        .env("LEGION_API_BASE_URL", env::var("LEGION_API_BASE_URL")?)
        .env("LEGION_UNLOAD_MODEL", model)
        .stdin(Stdio::piped())
        .stdout(lease.try_clone()?)
        .stderr(Stdio::null())
        .spawn()?)
}

// One lease for a whole chat turn or fixed cycle, including validation and retries.
pub struct Session {
    config: Config,
    _lease: Option<fs::File>,
    #[cfg(unix)]
    guard: Option<std::process::Child>,
    active: Option<String>,
}
impl Session {
    pub fn open() -> Result<Self> {
        let config = config()?;
        let lease = if config.local {
            let home =
                env::home_dir().ok_or_else(|| anyhow!("No se encontró la carpeta personal"))?;
            let file = legion_client::profile::open_lock(&home.join(".legion-local-api.lock"))?;
            match file.try_lock() {
                Ok(()) => Some(file),
                Err(fs::TryLockError::WouldBlock) => {
                    bail!("Ya hay una tarea de API local en curso. Espera a que termine.")
                }
                Err(fs::TryLockError::Error(e)) => return Err(e.into()),
            }
        } else {
            None
        };
        Ok(Self {
            config,
            _lease: lease,
            #[cfg(unix)]
            guard: None,
            active: None,
        })
    }
    fn unload(&mut self) -> Result<()> {
        let (Some(model), Some(url)) = (&self.active, &self.config.unload) else {
            return Ok(());
        };
        #[cfg(unix)]
        if let Some(mut guard) = self.guard.take() {
            // Child::wait closes stdin. The guard owns this unload even if
            // the worker is killed while waiting for the response.
            self.active = None;
            ensure!(
                guard.wait()?.success(),
                "Ollama no confirmó la liberación del modelo"
            );
            return Ok(());
        }
        unload_model(url, model)?;
        self.active = None;
        Ok(())
    }
    pub fn ask(&mut self, model: &str, prompt: &str) -> Result<String> {
        decode(&self.request(model, prompt)?)
    }
    fn request(&mut self, model: &str, prompt: &str) -> Result<Vec<u8>> {
        if self.config.unload.is_some() && self.active.as_deref() != Some(model) {
            self.unload()?;
            #[cfg(unix)]
            if crate::inference::hosted() {
                let lease = self
                    ._lease
                    .as_ref()
                    .ok_or_else(|| anyhow!("Falta el bloqueo local"))?;
                self.guard = Some(guard_model(lease, model)?);
            }
            self.active = Some(model.to_owned());
        }
        let Config {
            url,
            token,
            stop,
            timeout,
            ..
        } = &self.config;
        let agent = agent(*timeout);
        let mut request = agent
            .post(url.clone())
            .header("Content-Type", "application/json");
        if let Some(value) = token {
            request = request.header("Authorization", value.as_str());
        }
        let mut body = serde_json::json!({"model":model,"messages":[{"role":"user","content":prompt}],"stream":false,"max_tokens":self.config.max_tokens});
        if let Some(stop) = stop {
            body["stop"] = serde_json::json!([stop]);
        }
        let mut response = match request.send(body.to_string().as_bytes()) {
            Ok(r) => r,
            Err(ureq::Error::StatusCode(code)) => bail!("API HTTP {code}"),
            Err(err) => return Err(request_error(err, *timeout)),
        };
        if !response.status().is_success() {
            let status = response.status().as_u16();
            let body = if matches!(status, 400 | 422) {
                response
                    .body_mut()
                    .with_config()
                    .limit(16384)
                    .read_to_vec()
                    .unwrap_or_default()
            } else {
                vec![]
            };
            return Err(http_failure(status, response.headers(), &body));
        }
        let bytes = response
            .body_mut()
            .with_config()
            .limit(2_097_152)
            .read_to_vec()
            .map_err(|err| request_error(err, *timeout))?;
        Ok(bytes)
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        if let Err(e) = self.unload() {
            eprintln!("Aviso de Legion: {e}");
        }
    }
}

pub(crate) fn chat(
    model: &str,
    prompt: &str,
    emit: &mut impl FnMut(&str) -> Result<()>,
) -> Result<()> {
    let bytes = Session::open()?.request(model, prompt)?;
    let text = decode_with_partial(&bytes, emit)?;
    emit(&text)
}

pub fn ask(model: &str, prompt: &str) -> Result<String> {
    Session::open()?.ask(model, prompt)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chat_preserves_only_plain_assistant_text_at_the_limit() {
        for (role, expected) in [("assistant", "fragment"), ("tool", "")] {
            let bytes=serde_json::to_vec(&serde_json::json!({"choices":[{"finish_reason":"length","message":{"role":role,"content":"fragment"}}]})).unwrap();
            let mut shown = String::new();
            let err = decode_with_partial(&bytes, &mut |part| {
                shown.push_str(part);
                Ok(())
            })
            .unwrap_err();
            assert_eq!(err.downcast_ref::<Failure>(), Some(&Failure::Truncated));
            assert_eq!(shown, expected);
        }
    }

    #[test]
    fn status_errors_are_classified_without_disclosing_the_body() {
        let body = br#"{"error":{"code":"context_length_exceeded","message":"SECRET"}}"#;
        for (code, kind) in [
            (400, Failure::Context),
            (422, Failure::Context),
            (429, Failure::Quota),
            (504, Failure::Timeout),
        ] {
            let err = http_failure(code, &Default::default(), body);
            assert_eq!(err.downcast_ref::<Failure>(), Some(&kind));
            assert!(!format!("{err:#}").contains("SECRET"));
        }
        assert!(
            http_failure(400, &Default::default(), b"SECRET")
                .downcast_ref::<Failure>()
                .is_none()
        );
    }
    #[test]
    fn retry_after_requires_one_numeric_header() {
        let mut headers = ureq::http::HeaderMap::new();
        assert_eq!(retry_delay(&headers), None);
        for bad in ["+4", "1.5", "2, 3", "18446744073709551616"] {
            headers.insert("retry-after", bad.parse().unwrap());
            assert_eq!(retry_delay(&headers), None);
        }
        headers.insert("Retry-After", "42".parse().unwrap());
        let err = http_failure(429, &headers, b"");
        assert_eq!(
            err.downcast_ref::<legion::cycle::Throttle>().map(|t| t.0),
            Some(Some(42))
        );
        assert!(!http_failure(503, &headers, b"").is::<legion::cycle::Throttle>());
        headers.append("retry-after", "42".parse().unwrap());
        assert_eq!(retry_delay(&headers), None);
    }
    #[test]
    fn output_budget() {
        assert_eq!(output_limit(None).unwrap(), 2048);
        for n in [1, 4096, 131072] {
            assert_eq!(output_limit(Some(&n.to_string())).unwrap(), n);
        }
        for bad in ["", "-1", "0", "+5", " 20", "1.5", "131073", "4294967296"] {
            assert!(output_limit(Some(bad)).is_err());
        }
    }
    #[test]
    fn local_policy() {
        let url = endpoint("http://127.0.0.1:11434/v1").unwrap();
        assert_eq!(
            policy(&url, None, None).unwrap(),
            (
                600,
                Some("http://127.0.0.1:11434/api/generate".parse().unwrap())
            )
        );
        assert_eq!(policy(&url, Some("720"), Some("0")).unwrap(), (720, None));
        for bad in ["0", "3601", "-1", "bad"] {
            assert!(policy(&url, Some(bad), None).is_err());
        }
        assert!(policy(&url, None, Some("yes")).is_err());
        assert_eq!(
            policy(
                &endpoint("https://example.com/v1").unwrap(),
                Some("720"),
                Some("1")
            )
            .unwrap(),
            (180, None)
        );
        assert_eq!(
            policy(&endpoint("http://localhost:9000/v1").unwrap(), None, None).unwrap(),
            (600, None)
        );
    }
    #[test]
    fn restrict_destinations() {
        for base in [
            "http://localhost:11434/v1/",
            "http://[::1]:11434/v1",
            "https://example.org/v1",
        ] {
            assert!(endpoint(base).is_ok());
        }
        for base in [
            "",
            "http://localhost.example",
            "http://localhost@evil.test",
            "https://key@example.org",
            "https://example.org?x",
            "https://example.org#x",
        ] {
            assert!(endpoint(base).is_err());
        }
    }
    #[test]
    fn return_only_final_text() {
        let bytes=br#"{"choices":[{"finish_reason":"stop","message":{"role":"assistant","content":"13","reasoning":"internal","tool_calls":[]}}]}"#;
        assert_eq!(decode(bytes).unwrap(), "13");
    }
    #[test]
    fn reject_incomplete_or_tool_responses() {
        for message in [
            r#"{"role":"assistant","content":" "}"#,
            r#"{"role":"assistant","content":"ok","tool_calls":[{}]}"#,
        ] {
            assert!(
                decode(
                    format!(r#"{{"choices":[{{"finish_reason":"stop","message":{message}}}]}}"#)
                        .as_bytes()
                )
                .is_err()
            );
        }
        assert!(decode(br#"{"choices":[{"finish_reason":"length","message":{"role":"assistant","content":"partial"}}]}"#).unwrap_err().to_string().contains("finish_reason=length"));
    }
}
