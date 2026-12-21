//! Claude Code's native Agent tool. Keep only routing metadata and the verified expression.
use crate::{adapters, delegate, pilot, tools};
use anyhow::{Context, Result, bail, ensure};
use legion::{Agent, Edge, Mode, NativeRoles, State, Store, TextWorker};
use serde_json::Value;
use std::{cell::RefCell, process::Command};

#[derive(Default, Debug)]
struct Trace {
    main: String,
    child: String,
    call: String,
    child_text: String,
    answer: String,
    finished: bool,
}

fn matches_model(actual: &str, wanted: &str) -> bool {
    actual == wanted
        || (matches!(wanted, "opus" | "sonnet" | "haiku" | "fable")
            && actual.starts_with(&format!("claude-{wanted}-")))
}

impl Trace {
    fn parse(raw: &str) -> Result<Self> {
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
    fn verify(&self, roles: &NativeRoles) -> Result<String> {
        ensure!(
            self.finished && matches_model(&self.main, &roles.model),
            "No se confirmó el modelo principal solicitado"
        );
        let answer = delegate::clock_expression(&self.answer)?;
        if let Some(worker) = &roles.executor {
            ensure!(
                !self.call.is_empty() && matches_model(&self.child, worker),
                "No se confirmó la ejecución del subagente solicitado"
            );
            ensure!(
                delegate::clock_expression(&self.child_text)? == answer,
                "El resultado del ejecutor difiere de la revisión"
            );
        } else {
            ensure!(
                self.call.is_empty() && self.child.is_empty(),
                "El modo individual no admite delegación"
            );
        }
        Ok(answer)
    }
}

struct Native<'a> {
    roles: &'a NativeRoles,
    record: &'a dyn Fn(&str) -> Result<()>,
    edges: RefCell<Vec<Edge>>,
}
impl TextWorker for Native<'_> {
    fn id(&self) -> &str {
        self.roles.executor.as_deref().unwrap_or(&self.roles.model)
    }
    fn propose(&self, objective: &str, source: &str) -> Result<String> {
        let mut command = restricted(self.roles)?;
        let instruction = if self.roles.executor.is_some() {
            command.args([
                "--tools",
                "Agent",
                "--allowedTools",
                "Agent(legion-executor)",
                "--max-turns",
                "3",
            ]);
            "Delega este ejercicio exactamente una vez mediante Agent en legion-executor en primer plano. No cambies el modelo ni el esfuerzo. Pásale el enunciado, la función y el formato de respuesta. Revisa y reproduce literalmente su expresión como respuesta final."
        } else {
            command.args(["--tools", "", "--max-turns", "1"]);
            "Resuelve el ejercicio directamente y sin herramientas."
        };
        let prompt = format!(
            "{instruction}\nEjercicio de texto, sin editar archivos ni ejecutar comandos. {objective}. Devuelve solo la expresión JavaScript que sustituye al último String(resto), una llamada a padStart sobre String(resto) con ancho y carácter adecuados. Sin markdown ni explicaciones.\n{source}"
        );
        let raw = adapters::invoke(command, &prompt, false)?;
        let t = Trace::parse(&raw)?;
        (self.record)(&format!(
            "Principal observado · {} · llamada Agent · {} · ejecutor observado · {}",
            t.main,
            !t.call.is_empty(),
            t.child
        ))?;
        let expr = t.verify(self.roles)?;
        (self.record)(&format!("Propuesta verificada · {expr}"))?;
        let mut edges = self.edges.borrow_mut();
        edges.push(Edge::new("D-001", "modelo_principal", &t.main));
        if !t.child.is_empty() {
            edges.push(Edge::new(&t.main, "delega_en", &t.child));
        }
        Ok(source.replacen("+ String(resto)", &format!("+ {expr}"), 1))
    }
}

pub fn run(store: &mut Store, key: &str, overrides: legion::effort::Levels) -> Result<()> {
    let mode = store
        .mode()?
        .context("Configura mode direct claude --model <modelo>")?;
    mode.validate()?;
    let decision = crate::effort::decide(store, Some(&mode), pilot::OBJECTIVE, overrides)?;
    let Mode::Direct {
        agent: Agent::Claude,
        native: Some(mut roles),
    } = mode
    else {
        bail!("Selecciona mode direct claude --model <modelo>")
    };
    roles.effort = decision.requested.effort;
    roles.executor_effort = decision.requested.executor_effort;
    let label = format!("D-001 · Claude Code · {}", serde_json::to_string(&roles)?);
    let (goal, started) = store.run_delegation(&label, key, |record| {
        let log = |line: &str| {
            record(line)?;
            eprintln!("{line}");
            Ok(())
        };
        log(&label)?;
        log(&serde_json::to_string(&decision)?)?;
        let worker = Native {
            roles: &roles,
            record: &log,
            edges: RefCell::default(),
        };
        let (detail, mut edges) = pilot::run_with(&worker)?;
        edges.extend(worker.edges.into_inner());
        Ok((detail, edges))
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
    if let Some(event) = store.history(goal.id)?.last() {
        println!("{}", event.detail);
    }
    ensure!(goal.state == State::Review, "No se verificó la prueba");
    Ok(())
}

pub(crate) fn restricted(roles: &NativeRoles) -> Result<Command> {
    let mut command = Command::new(legion_host::adapters::resolve(
        "claude",
        legion_protocol::providers::Role::Executor,
        Some(&roles.model),
    )?);
    tools::configure_claude(&mut command, roles, true);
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

pub(crate) fn exchange(
    roles: &NativeRoles,
    prompt: &str,
) -> Result<(String, String, String, String)> {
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
    Ok((t.main, t.child, t.child_text, t.answer))
}

#[cfg(test)]
mod tests {
    use super::*;
    use legion::{Effort, Role};
    const EVENTS: &str = r#"{"type":"assistant","message":{"model":"claude-opus-5-5","content":[{"type":"tool_use","id":"a1","name":"Agent","input":{"subagent_type":"legion-executor"}}]}}
{"type":"assistant","parent_tool_use_id":"a1","message":{"model":"claude-sonnet-5-5","content":[{"type":"text","text":"String(resto).padStart(2, '0')"}]}}
{"type":"result","subtype":"success","is_error":false,"result":"String(resto).padStart(2, '0')"}"#;
    fn duo() -> NativeRoles {
        NativeRoles {
            model: "opus".into(),
            executor: Some("sonnet".into()),
            role: Role::CoordinateOnly,
            effort: Some(Effort::High),
            executor_effort: Some(Effort::Medium),
        }
    }
    #[test]
    fn verify_linked_models_and_matching_result() {
        let trace = Trace::parse(EVENTS).unwrap();
        assert_eq!(
            trace.verify(&duo()).unwrap(),
            "String(resto).padStart(2, '0')"
        );
        assert!(
            Trace::parse(&EVENTS.replacen("padStart(2", "padStart(3", 1))
                .unwrap()
                .verify(&duo())
                .is_err()
        );
    }
    #[test]
    fn reject_unknown_delegation_or_wrong_worker() {
        assert!(Trace::parse(&EVENTS.replace("legion-executor", "another")).is_err());
        assert!(Trace::parse(&EVENTS.replacen("a1", "different", 1)).is_err());
        assert!(
            Trace::parse(&EVENTS.replace("sonnet", "opus"))
                .unwrap()
                .verify(&duo())
                .is_err()
        );
    }
    #[test]
    fn single_and_dual_evidence_are_not_interchangeable() {
        let solo = NativeRoles {
            executor: None,
            executor_effort: None,
            role: Role::Participate,
            ..duo()
        };
        let single = r#"{"type":"assistant","message":{"model":"claude-opus-5-5","content":[]}}
{"type":"result","subtype":"success","is_error":false,"result":"String(resto).padStart(2, '0')"}"#;
        let trace = Trace::parse(single).unwrap();
        assert!(trace.verify(&solo).is_ok());
        assert!(trace.verify(&duo()).is_err());
        assert!(Trace::parse(EVENTS).unwrap().verify(&solo).is_err());
    }
}
