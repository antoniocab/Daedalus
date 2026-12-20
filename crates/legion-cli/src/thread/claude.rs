use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::{
    io::{Read, Seek, Write},
    process::Command,
    time::{Duration, Instant},
};

#[derive(Default)]
struct Stream {
    text: String,
    finished: bool,
}
impl Stream {
    fn event(&mut self, line: &[u8], emit: &mut impl FnMut(&str) -> Result<()>) -> Result<()> {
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
            _ => {}
        }
        Ok(())
    }
}
pub fn stream(model: &str, prompt: &str, emit: &mut impl FnMut(&str) -> Result<()>) -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut input = tempfile::tempfile()?;
    input.write_all(prompt.as_bytes())?;
    input.rewind()?;
    let out = tempfile::NamedTempFile::new_in(dir.path())?;
    let mut reader = out.reopen()?;
    let mut child = Command::new(crate::tools::locate("claude").context("Claude no disponible")?)
        .args([
            "-p",
            "--safe-mode",
            "--tools",
            "",
            "--strict-mcp-config",
            "--no-session-persistence",
            "--disable-slash-commands",
            "--output-format",
            "stream-json",
            "--include-partial-messages",
            "--verbose",
            "--max-turns",
            "1",
            "--model",
            model,
        ])
        .current_dir(dir.path())
        .stdin(input)
        .stdout(out.as_file().try_clone()?)
        .stderr(std::process::Stdio::null())
        .spawn()?;
    let result = (|| -> Result<()> {
        let start = Instant::now();
        let mut stream = Stream::default();
        let mut buf = vec![];
        loop {
            emit("")?; // cancellation check even when the provider is quiet
            let status = child.try_wait()?;
            ensure!(
                start.elapsed() < Duration::from_secs(120)
                    && out.as_file().metadata()?.len() <= 4_194_304,
                "Límite de tiempo o salida"
            );
            (&mut reader).take(4_194_305).read_to_end(&mut buf)?;
            let mut used = 0;
            for line in buf.split_inclusive(|b| *b == b'\n') {
                if status.is_none() && !line.ends_with(b"\n") {
                    break;
                }
                if !line.iter().all(u8::is_ascii_whitespace) {
                    stream.event(line, emit)?;
                }
                used += line.len();
            }
            buf.drain(..used);
            if let Some(status) = status {
                ensure!(
                    status.success() && stream.finished,
                    "Claude terminó sin confirmar el resultado"
                );
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    })();
    if result.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    result
}
