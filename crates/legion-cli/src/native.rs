//! Claude Code's native Agent tool. Keep only routing metadata and the verified expression.
use crate::{delegate, pilot};
use anyhow::{Context, Result, bail, ensure};
use legion::{Agent, Edge, Mode, NativeRoles, State, Store, TextWorker};
use legion_runtime::native::{Trace, matches_model, validated_trace};
use std::cell::RefCell;
trait ClockTrace {
    fn verify(&self, roles: &NativeRoles) -> Result<String>;
}
impl ClockTrace for Trace {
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
        let instruction = if self.roles.executor.is_some() {
            "Delega este ejercicio exactamente una vez mediante Agent en legion-executor en primer plano. No cambies el modelo ni el esfuerzo. Pásale el enunciado, la función y el formato de respuesta. Revisa y reproduce literalmente su expresión como respuesta final."
        } else {
            "Resuelve el ejercicio directamente y sin herramientas."
        };
        let prompt = format!(
            "{instruction}\nEjercicio de texto, sin editar archivos ni ejecutar comandos. {objective}. Devuelve solo la expresión JavaScript que sustituye al último String(resto), una llamada a padStart sobre String(resto) con ancho y carácter adecuados. Sin markdown ni explicaciones.\n{source}"
        );
        let t = validated_trace(self.roles, &prompt)?;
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
