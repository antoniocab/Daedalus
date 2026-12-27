use crate::inference as adapters;
use anyhow::{Context, Result, ensure};
use legion::{NativeRoles, Role};
use serde_json::Value;
use std::process::Command;
#[derive(Default, Debug)]
pub struct Trace {
    pub main: String,
    pub child: String,
    pub call: String,
    pub child_text: String,
    pub answer: String,
    pub finished: bool,
}

pub fn matches_model(actual: &str, wanted: &str) -> bool {
    actual == wanted
        || (matches!(wanted, "opus" | "sonnet" | "haiku" | "fable")
            && actual.starts_with(&format!("claude-{wanted}-")))
}

impl Trace {
    pub fn parse(raw: &str) -> Result<Self> {
        let mut t = Self::default();
        for line in raw.lines().filter(|s| !s.trim().is_empty()) {
            let v: Value = serde_json::from_str(line).context("Evento de Claude inválido")?;
            let parent = v["parent_tool_use_id"].as_str();
            match v["type"].as_str() {
                Some("assistant") => {
                    let msg = &v["message"];
                    let model = msg["model"].as_str().context("Falta el modelo")?;
                    ensure!(
                        model.len() < 128
                            && model
                                .bytes()
                                .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c)),
                        "Modelo no verificable"
                    );
                    let dest = if let Some(id) = parent {
                        ensure!(
                            !t.call.is_empty() && id == t.call,
                            "Respuesta de otro subagente"
                        );
                        &mut t.child
                    } else {
                        &mut t.main
                    };
                    ensure!(
                        dest.is_empty() || dest == model,
                        "Cambio de modelo durante el piloto"
                    );
                    model.clone_into(dest);
                    for block in msg["content"].as_array().context("Mensaje sin contenido")? {
                        match block["type"].as_str() {
                            Some("tool_use") => {
                                ensure!(
                                    parent.is_none()
                                        && t.call.is_empty()
                                        && block["name"] == "Agent"
                                        && block["input"]["subagent_type"] == "legion-executor",
                                    "Herramienta o destino no permitido"
                                );
                                t.call =
                                    block["id"].as_str().context("Falta id del encargo")?.into();
                            }
                            Some("text") if parent.is_some() => t
                                .child_text
                                .push_str(block["text"].as_str().unwrap_or_default()),
                            _ => {}
                        }
                    }
                }
                Some("result") if parent.is_none() => {
                    t.finished = v["subtype"] == "success" && v["is_error"] == false;
                    if !t.finished {
                        return Err(adapters::failure(line));
                    }
                    t.answer = v["result"].as_str().unwrap_or_default().into();
                }
                _ => {}
            }
        }
        Ok(t)
    }
}
pub(crate) fn restricted(roles: &NativeRoles) -> Result<Command> {
    let mut command = Command::new(crate::adapters::resolve(
        "claude",
        legion_protocol::providers::Role::Executor,
        Some(&roles.model),
    )?);
    configure_claude(&mut command, roles, true);
    command.args([
        "-p",
        "--setting-sources",
        "",
        "--settings",
        r#"{"disableAllHooks":true}"#,
        "--strict-mcp-config",
        "--disable-slash-commands",
        "--no-session-persistence",
        "--output-format",
        "stream-json",
        "--verbose",
        "--forward-subagent-text",
        "--permission-mode",
        "dontAsk",
    ]);

    Ok(command)
}

pub fn exchange(roles: &NativeRoles, prompt: &str) -> Result<(String, String, String, String)> {
    let t = validated_trace(roles, prompt)?;
    Ok((t.main, t.child, t.child_text, t.answer))
}
pub fn validated_trace(roles: &NativeRoles, prompt: &str) -> Result<Trace> {
    let mut command = restricted(roles)?;
    if roles.executor.is_some() {
        command.args([
            "--tools",
            "Agent",
            "--allowedTools",
            "Agent(legion-executor)",
            "--max-turns",
            "3",
        ]);
    } else {
        command.args(["--tools", "", "--max-turns", "1"]);
    }
    let raw = adapters::invoke(command, prompt, false)?;
    let t = Trace::parse(&raw)?;
    ensure!(
        t.finished && matches_model(&t.main, &roles.model),
        "No se confirmó el modelo principal"
    );
    match &roles.executor {
        Some(worker) => ensure!(
            !t.call.is_empty()
                && matches_model(&t.child, worker)
                && !t.child_text.trim().is_empty(),
            "No se confirmó el ejecutor"
        ),
        None => ensure!(
            t.call.is_empty() && t.child.is_empty(),
            "Revisión con delegación inesperada"
        ),
    }
    Ok(t)
}

pub fn configure_claude(command: &mut Command, roles: &legion::NativeRoles, test: bool) {
    command.arg("--model").arg(&roles.model);
    if roles.effort.is_some() || roles.executor_effort.is_some() {
        command.env_remove("CLAUDE_CODE_EFFORT_LEVEL");
    }
    if let Some(level) = roles.effort {
        command.arg("--effort").arg(level.name());
    }
    if let Some(executor) = &roles.executor {
        let mut agents = serde_json::json!({"legion-executor":{
            "description":"Realiza las tareas de implementación y pruebas delegadas por el modelo principal.",
            "prompt":"Ejecuta solo la tarea asignada. Respeta los permisos y el alcance del proyecto. Informa de cambios, pruebas y límites.",
            "model":executor
        }});
        if let Some(level) = roles.executor_effort {
            agents["legion-executor"]["effort"] = level.name().into();
        }
        if test {
            agents["legion-executor"]["tools"] = serde_json::json!([]);
        }
        let instruction = match roles.role {
            Role::CoordinateOnly => {
                "Para encargos de implementación, planifica, delega los cambios y las pruebas al subagente legion-executor y revisa el resultado. No implementes por tu cuenta. Si no está disponible, avisa al usuario. Responde directamente a preguntas normales."
            }
            Role::Participate => {
                "Para encargos de implementación, reparte el trabajo con el subagente legion-executor. Puedes implementar también. Evita cambios concurrentes en los mismos archivos. Responde directamente a preguntas normales."
            }
        };
        command
            .arg("--agents")
            .arg(agents.to_string())
            .arg("--append-system-prompt")
            .arg(instruction);
    } else if !test {
        command.args(["--disallowedTools", "Agent"]);
    }
}
