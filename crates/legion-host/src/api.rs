//! OpenAI-compatible Chat Completions. Only the local process chooses the destination.
use anyhow::{Result, anyhow, bail, ensure};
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
                || (uri.scheme_str() == Some("http")
                    && matches!(host, "127.0.0.1" | "localhost" | "[::1]"))),
        "Usa HTTPS o HTTP local, sin credenciales ni parámetros"
    );
    Ok(uri)
}

struct Config {
    url: Uri,
    token: Option<String>,
    stop: Option<String>,
}
fn config() -> Result<Config> {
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
            let file = fs::File::open(path)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                ensure!(
                    file.metadata()?.permissions().mode() & 0o077 == 0,
                    "Protege LEGION_API_KEY_FILE con chmod 600"
                );
            }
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
    Ok(Config { url, token, stop })
}

pub fn configured() -> bool {
    config().is_ok()
}

#[derive(Deserialize)]
struct Completion {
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
    let response: Completion =
        serde_json::from_slice(bytes).map_err(|_| anyhow!("Respuesta de API incompatible"))?;
    let [choice]: [Choice; 1] = response
        .choices
        .try_into()
        .map_err(|_| anyhow!("Se esperaba una respuesta"))?;
    let m = choice.message;
    ensure!(
        choice.finish_reason == "stop",
        "La API no completó la generación"
    );
    ensure!(
        !m.content.trim().is_empty(),
        "La API devolvió texto vacío. Revisa la plantilla y las secuencias de parada"
    );
    ensure!(
        m.role == "assistant"
            && m.tool_calls
                .as_ref()
                .is_none_or(|v| v.as_array().is_some_and(Vec::is_empty))
            && m.function_call.is_none()
            && m.content.len() <= 262144,
        "Respuesta de API incompleta o no textual"
    );
    Ok(m.content)
}

pub fn ask(model: &str, prompt: &str) -> Result<String> {
    let Config { url, token, stop } = config()?;
    let agent = ureq::Agent::config_builder()
        .max_redirects(0)
        .proxy(None)
        .timeout_global(Some(Duration::from_secs(180)))
        .build()
        .new_agent();
    let mut request = agent.post(url).header("Content-Type", "application/json");
    if let Some(value) = token {
        request = request.header("Authorization", value);
    }
    let mut body = serde_json::json!({"model":model,"messages":[{"role":"user","content":prompt}],"stream":false,"max_tokens":2048});
    if let Some(stop) = stop {
        body["stop"] = serde_json::json!([stop]);
    }
    let mut response = match request.send(body.to_string().as_bytes()) {
        Ok(r) => r,
        Err(ureq::Error::StatusCode(code)) => bail!("API HTTP {code}"),
        Err(_) => bail!("No se pudo completar la petición API"),
    };
    ensure!(
        response.status().is_success(),
        "API HTTP {}",
        response.status().as_u16()
    );
    let bytes = response
        .body_mut()
        .with_config()
        .limit(2_097_152)
        .read_to_vec()
        .map_err(|_| anyhow!("Respuesta inválida o demasiado grande"))?;
    decode(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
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
        assert!(decode(br#"{"choices":[{"finish_reason":"length","message":{"role":"assistant","content":"partial"}}]}"#).is_err());
    }
}
