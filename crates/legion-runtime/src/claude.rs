use anyhow::{Context, Result, ensure};
use serde_json::Value;
#[derive(Default)]
pub(super) struct Claude {
    text: String,
    pub(super) finished: bool,
}
impl Claude {
    pub(super) fn event(
        &mut self,
        line: &[u8],
        emit: &mut impl FnMut(&str) -> Result<()>,
    ) -> Result<()> {
        let item: Value = serde_json::from_slice(line)?;
        ensure!(!self.finished, "Eventos después del resultado");
        match item["type"].as_str() {
            Some("stream_event") => {
                let event = &item["event"];
                ensure!(
                    event["content_block"]["type"] != "tool_use",
                    "Herramienta no autorizada"
                );
                if event["delta"]["type"] == "text_delta" {
                    let text = event["delta"]["text"]
                        .as_str()
                        .context("Fragmento inválido")?;
                    if !text.is_empty() {
                        emit(text)?;
                        self.text.push_str(text);
                    }
                }
            }
            Some("result") => {
                ensure!(
                    item["subtype"] == "success" && item["is_error"] == false,
                    "Claude no completó la conversación"
                );
                let full = item["result"].as_str().context("Sin respuesta")?;
                let tail = full
                    .strip_prefix(&self.text)
                    .context("El resultado difiere del flujo")?;
                if !tail.is_empty() {
                    emit(tail)?;
                }
                self.finished = true;
            }
            Some("assistant")
                if item
                    .pointer("/message/content")
                    .and_then(Value::as_array)
                    .is_some_and(|parts| parts.iter().any(|part| part["type"] == "tool_use")) =>
            {
                anyhow::bail!("Herramienta no autorizada")
            }
            _ => {}
        }
        Ok(())
    }
}
