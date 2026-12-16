//! A coordinator may issue exactly one assignment to a configured worker.
//! The returned text is data. It never names a process, flag or filesystem path.
use crate::{Edge, Mode, Team};
use anyhow::{Result, bail, ensure};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Assignment {
    pub worker: String,
    pub task: String,
}

pub trait Coordinator {
    fn id(&self) -> &str;
    fn assign(&self, objective: &str, worker: &str) -> Result<Assignment>;
}

pub trait Worker {
    fn id(&self) -> &str;
    fn respond(&self, objective: &str, task: &str, source: Option<&str>) -> Result<String>;
}

pub struct Delegation<'a> {
    team: &'a Team,
    coordinator: &'a dyn Coordinator,
    worker: &'a dyn Worker,
    record: &'a dyn Fn(&str) -> Result<()>,
}

impl<'a> Delegation<'a> {
    pub fn new(
        mode: &'a Mode,
        coordinator: &'a dyn Coordinator,
        worker: &'a dyn Worker,
        record: &'a dyn Fn(&str) -> Result<()>,
    ) -> Result<Self> {
        let Mode::Team { team } = mode else {
            bail!("El modo directo no admite delegación")
        };
        ensure!(
            team.coordinator
                .trim()
                .eq_ignore_ascii_case(coordinator.id()),
            "El coordinador configurado no coincide con el adaptador"
        );
        ensure!(
            team.eligible()?.iter().any(|id| id == worker.id()),
            "El trabajador no está habilitado"
        );
        Ok(Self {
            team,
            coordinator,
            worker,
            record,
        })
    }

    pub fn run(&self, objective: &str, source: Option<&str>) -> Result<String> {
        ensure!(
            !objective.trim().is_empty() && objective.len() <= 8000,
            "Objetivo vacío o demasiado largo"
        );
        (self.record)(&format!("Coordinador · {}", self.coordinator.id()))?;
        let assignment = self.coordinator.assign(objective, self.worker.id())?;
        ensure!(
            assignment.worker == self.worker.id()
                && self.team.eligible()?.contains(&assignment.worker),
            "Destino de delegación no autorizado"
        );
        let task = assignment.task.trim();
        ensure!(
            !task.is_empty()
                && task.len() <= 4096
                && !task
                    .chars()
                    .any(|c| c.is_control() && c != '\n' && c != '\t'),
            "Instrucciones inválidas"
        );
        (self.record)(&format!(
            "{} → {} · {task}",
            self.coordinator.id(),
            self.worker.id()
        ))?;
        let reply = self.worker.respond(objective, task, source)?;
        let reply = reply.trim();
        ensure!(
            !reply.is_empty()
                && reply.len() <= 32_768
                && !reply
                    .chars()
                    .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t')),
            "Respuesta inválida"
        );
        (self.record)(&format!("Respuesta de {} · {reply}", self.worker.id()))?;
        Ok(reply.into())
    }

    pub fn edges(&self, origin: &str) -> Vec<Edge> {
        vec![
            Edge::new(origin, "coordinada_por", self.coordinator.id()),
            Edge::new(self.coordinator.id(), "delega_en", self.worker.id()),
        ]
    }
}
