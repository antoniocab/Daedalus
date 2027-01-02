//! A single generation of text-only workers. IDs and file grants are local to
//! the parent cycle. A provider may refer only to earlier steps and known slots.
use crate::{cycle::Edit, patch::Sources};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Task {
    pub task: String,
    pub slot: usize,
    pub files: Vec<String>,
    pub after: Vec<usize>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    /// Indices into the local verification menu, never commands from an agent.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub checks: Vec<usize>,
    pub reason: String,
    pub tasks: Vec<Task>,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Stage {
    /// Completed, unusable replies still cost one call, including after resume.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub retries: Vec<Retry>,
    /// Hash of the ordered facts actually selected, including an empty selection.
    /// Missing for jobs without recall and checkpoints predating D-024.3.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory_digest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending: Option<Pending>,
    pub base: String,
    pub plan: Plan,
    pub completed: Vec<usize>,
    pub edits: Vec<Edit>,
    /// Missing on old checkpoints. Never infer authorship from a file grant.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub writers: std::collections::BTreeMap<String, usize>,
    /// Fingerprints already checked before each correction, across pauses.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub repairs: Vec<String>,
    /// A rejected diff consumed a review turn. Never submit the same diff again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rejections: Vec<String>,
    /// Last actionable diagnostic, never raw compiler or reviewer output.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_failure: Option<String>,
}
#[derive(Clone, Serialize, Deserialize)]
pub enum Pending {
    Diagnose(String),
    Repair(usize, String),
}
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Retry {
    Plan,
    Task(usize),
    Diagnosis(usize),
    Repair(usize),
}
impl Plan {
    pub fn validate(&self, files: &Sources, slots: usize, budget: usize) -> Result<()> {
        ensure!(
            !self.reason.trim().is_empty() && self.reason.len() <= 1024,
            "Falta justificar el reparto"
        );
        ensure!(
            (1..=8).contains(&self.tasks.len()) && self.tasks.len() + 2 <= budget,
            "Presupuesto de llamadas agotado"
        );
        for (i, t) in self.tasks.iter().enumerate() {
            ensure!(
                t.slot < slots && !t.task.trim().is_empty() && t.task.len() <= 2048,
                "Encargo o destino inválido"
            );
            ensure!(
                !t.files.is_empty()
                    && t.files.len() <= files.len()
                    && t.files.iter().all(|f| files.contains_key(f))
                    && t.files.iter().collect::<BTreeSet<_>>().len() == t.files.len(),
                "Archivo fuera del alcance o duplicado"
            );
            ensure!(
                t.after.len() <= i
                    && t.after.iter().all(|id| *id < i)
                    && t.after.iter().collect::<BTreeSet<_>>().len() == t.after.len(),
                "Dependencia cíclica o desconocida"
            );
        }
        Ok(())
    }
    /// Reserve conflicting writes in plan order even when an earlier task is blocked.
    pub fn ready(&self, done: &[usize], width: usize) -> Vec<usize> {
        if width == 0 {
            return vec![];
        }
        let mut busy = BTreeSet::new();
        let mut wave = Vec::new();
        for (id, t) in self.tasks.iter().enumerate() {
            if done.contains(&id) {
                continue;
            }
            if t.after.iter().all(|d| done.contains(d)) && !t.files.iter().any(|f| busy.contains(f))
            {
                wave.push(id);
                if wave.len() == width {
                    break;
                }
            }
            busy.extend(t.files.iter());
        }
        wave
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn task(file: &str, after: Vec<usize>) -> Task {
        Task {
            slot: 0,
            files: vec![file.into()],
            after,
            task: "edit".into(),
        }
    }
    #[test]
    fn cabra_reserves_writes_and_waits_for_dependencies() {
        let mut p = Plan {
            checks: vec![],
            reason: "two branches".into(),
            tasks: vec![
                task("a", vec![]),
                task("b", vec![]),
                task("a", vec![]),
                task("c", vec![0, 1]),
            ],
        };
        let files = Sources::from([
            ("a".into(), "".into()),
            ("b".into(), "".into()),
            ("c".into(), "".into()),
        ]);
        assert!(p.validate(&files, 1, 6).is_ok());
        assert_eq!(p.ready(&[], 4), [0, 1]);
        assert_eq!(p.ready(&[0], 4), [1, 2]);
        assert_eq!(p.ready(&[0, 1], 4), [2, 3]);
        assert_eq!(p.ready(&[], 1), [0]);
        assert!(p.validate(&files, 1, 5).is_err());
        assert!(p.validate(&files, 0, 6).is_err());
        p.tasks[0].after.push(2);
        assert!(p.validate(&files, 1, 6).is_err());
        assert!(
            serde_json::from_str::<Task>(
                r#"{"task":"x","slot":0,"files":["a"],"after":[],"children":[]}"#
            )
            .is_err()
        );
    }
}
