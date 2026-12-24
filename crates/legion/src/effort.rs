//! Local, deterministic effort routing. Only user-supplied task text influences the choice.
use crate::Effort;
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct Scale(pub [Option<Effort>; 3]);

impl Default for Scale {
    fn default() -> Self {
        Self([Some(Effort::Low), Some(Effort::Medium), Some(Effort::High)])
    }
}

impl std::str::FromStr for Scale {
    type Err = String;
    fn from_str(raw: &str) -> Result<Self, String> {
        let levels: Vec<_> = raw
            .split(',')
            .map(|s| match s.trim() {
                "default" => Ok(None),
                level => level.parse::<Effort>().map(Some),
            })
            .collect::<Result<_, String>>()?;
        Ok(Self(levels.try_into().map_err(
            |_| "Indica tres niveles separados por comas, por ejemplo low,medium,high",
        )?))
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Levels {
    pub effort: Option<Effort>,
    pub executor_effort: Option<Effort>,
}
impl Levels {
    pub fn overlay(self, overrides: Self) -> Self {
        Self {
            effort: overrides.effort.or(self.effort),
            executor_effort: overrides.executor_effort.or(self.executor_effort),
        }
    }
}

#[derive(Default, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Policy {
    pub automatic: bool,
    pub levels: Scale,
    pub executor_levels: Option<Scale>,
    pub manual: Levels,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Complexity {
    Simple,
    Standard,
    Complex,
}

#[derive(Debug, Serialize)]
pub struct Decision {
    pub automatic: bool,
    pub complexity: Option<Complexity>,
    pub reason: &'static str,
    pub requested: Levels,
    pub overrides: Levels,
}

impl Policy {
    pub fn decide(
        &self,
        task: &str,
        profile: Levels,
        overrides: Levels,
        has_executor: bool,
    ) -> Result<Decision> {
        ensure!(!task.trim().is_empty(), "El objetivo está vacío");
        ensure!(
            has_executor || overrides.executor_effort.is_none(),
            "El perfil no tiene ejecutor"
        );
        let (complexity, reason, levels) = if self.automatic {
            let (class, reason) = classify(task);
            let index = class as usize;
            (
                Some(class),
                reason,
                Levels {
                    effort: self.levels.0[index],
                    executor_effort: self.executor_levels.unwrap_or(self.levels).0[index],
                },
            )
        } else {
            (
                None,
                "Configuración manual del proyecto",
                profile.overlay(self.manual),
            )
        };
        let mut requested = levels.overlay(overrides);
        if !has_executor {
            requested.executor_effort = None;
        }
        Ok(Decision {
            automatic: self.automatic,
            complexity,
            reason,
            requested,
            overrides,
        })
    }
}

pub(crate) fn classify(task: &str) -> (Complexity, &'static str) {
    use Complexity::*;
    let text = task
        .to_lowercase()
        .replace('á', "a")
        .replace('é', "e")
        .replace('í', "i")
        .replace('ó', "o")
        .replace('ú', "u");
    let words: Vec<_> = text
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let has = |terms: &[&str]| words.iter().any(|w| terms.contains(w));
    let normalized = format!(" {} ", words.join(" "));
    let phrase = |s: &str| normalized.contains(&format!(" {s} "));
    let explanation = has(&[
        "explica",
        "explicame",
        "resume",
        "documenta",
        "explain",
        "summarize",
        "describe",
        "traducir",
        "traduce",
    ]);
    let change = has(&[
        "implementa",
        "implementar",
        "implement",
        "build",
        "migra",
        "migrar",
        "migrate",
        "refactoriza",
        "refactorizar",
        "refactor",
        "rediseña",
        "rediseñar",
        "redesign",
        "optimiza",
        "corrige",
        "fix",
        "integra",
        "crea",
        "cambia",
        "sustituye",
        "modifica",
        "diseña",
        "design",
        "rewrite",
    ]);
    let wide = phrase("todo el proyecto")
        || phrase("todo el repositorio")
        || phrase("todo el sistema")
        || phrase("sistema completo")
        || phrase("toda la aplicacion")
        || phrase("entire project")
        || phrase("across services")
        || phrase("all modules")
        || phrase("varios servicios")
        || phrase("varios modulos")
        || phrase("multiples servicios")
        || phrase("sin downtime")
        || phrase("sin interrupciones")
        || phrase("sin perder datos")
        || phrase("zero downtime");
    let risks = has(&[
        "migracion",
        "migration",
        "migrate",
        "migra",
        "migrar",
        "concurrencia",
        "concurrency",
        "deadlock",
        "deadlocks",
        "autenticacion",
        "authentication",
        "arquitectura",
        "architecture",
        "cifrado",
        "encryption",
        "rollback",
        "pagos",
        "payments",
        "credenciales",
        "permisos",
        "permissions",
        "multiplataforma",
        "distribuido",
        "distribuida",
        "seguridad",
        "security",
        "produccion",
        "production",
    ]) || phrase("race condition")
        || phrase("condicion de carrera");
    let stages = [
        change,
        has(&[
            "prueba",
            "pruebas",
            "tests",
            "test",
            "verifica",
            "validar",
            "validate",
            "comprueba",
        ]),
        has(&[
            "documenta",
            "documentar",
            "documentacion",
            "document",
            "docs",
        ]),
        has(&["despliega", "desplegar", "deploy", "publica", "release"]),
        has(&[
            "investiga",
            "analiza",
            "diagnostica",
            "debug",
            "investigate",
        ]),
    ]
    .into_iter()
    .filter(|v| *v)
    .count();
    if wide || (risks && (change || !explanation)) {
        return (Complex, "Cambio sensible o de alcance amplio");
    }
    if stages >= 3 {
        return (Complex, "Tres o más fases de trabajo");
    }
    if stages >= 2 || words.len() > 55 || risks {
        return (
            Standard,
            "Varias fases, contexto extenso o análisis técnico",
        );
    }
    let significant = has(&[
        "refactor",
        "refactoriza",
        "refactorizar",
        "implementa",
        "implementar",
        "implement",
        "build",
        "integra",
        "rediseña",
        "rediseñar",
        "redesign",
        "optimiza",
        "investiga",
        "diagnostica",
        "debug",
        "reescribe",
        "rewrite",
    ]);
    if !significant
        && words.len() <= 32
        && (explanation
            || has(&[
                "typo",
                "color",
                "texto",
                "icono",
                "espaciado",
                "icon",
                "margen",
                "margin",
                "ortografico",
                "errata",
                "ortografia",
                "renombra",
                "renombrar",
                "rename",
                "formato",
                "format",
                "comentario",
                "comentarios",
                "titulo",
                "etiqueta",
                "label",
                "mayusculas",
                "minusculas",
                "traduccion",
            ])
            || (has(&["mostrar", "muestra", "display"])
                && text.contains(':')
                && text.chars().any(|c| c.is_ascii_digit())))
    {
        return (Simple, "Consulta breve o ajuste localizado");
    }
    (
        Standard,
        "Tarea general sin indicios suficientes para bajar o subir el esfuerzo",
    )
}

impl Levels {
    /// Aplica solo los valores presentes. Con `reset` se borran ambos.
    pub fn update(&mut self, new: Levels, reset: bool) {
        crate::pair::merge_pair(
            &mut self.effort,
            &mut self.executor_effort,
            new.effort,
            new.executor_effort,
            reset,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Complexity::*;
    use Effort::*;

    #[test]
    fn scope_risks_and_phases_take_priority_over_short_keywords() {
        for (task, expected) in [
            ("Corrige una errata del título", Simple),
            ("Cambia el color del botón", Simple),
            ("Rename the local variable", Simple),
            ("Explica el propósito de esta función", Simple),
            ("Añade un filtro con pruebas", Standard),
            ("Implementa formato de texto enriquecido", Standard),
            ("Mejora esto", Standard),
            ("Explica la arquitectura", Standard),
            ("Migra la base de datos sin perder datos", Complex),
            ("Renombra el módulo en todo el proyecto", Complex),
            (
                "Diagnostica el fallo, corrige el código y añade pruebas",
                Complex,
            ),
            ("Fix a race condition in the cache", Complex),
            ("Rediseña el sistema de autenticación", Complex),
        ] {
            assert_eq!(classify(task).0, expected, "{task}");
        }
    }

    #[test]
    fn custom_levels_and_per_task_override_do_not_mutate_profile() {
        let p = Policy {
            automatic: true,
            levels: "default,medium,xhigh".parse().unwrap(),
            executor_levels: Some("low,low,high".parse().unwrap()),
            ..Policy::default()
        };
        let profile = Levels {
            effort: Some(Max),
            executor_effort: Some(Medium),
        };
        let d = p
            .decide("Traduce el título", profile, Levels::default(), true)
            .unwrap();
        assert_eq!(
            d.requested,
            Levels {
                effort: None,
                executor_effort: Some(Low)
            }
        );
        let task = "Migra el almacenamiento";
        let d = p
            .decide(
                task,
                profile,
                Levels {
                    effort: Some(Low),
                    executor_effort: None,
                },
                true,
            )
            .unwrap();
        assert_eq!(
            d.requested,
            Levels {
                effort: Some(Low),
                executor_effort: Some(High)
            }
        );
        let d = p.decide(task, profile, Levels::default(), false).unwrap();
        assert_eq!(
            d.requested,
            Levels {
                effort: Some(Xhigh),
                executor_effort: None
            }
        );
        assert!(p.decide("   ", profile, Levels::default(), true).is_err());
    }

    #[test]
    fn manual_is_default_and_never_uses_complexity() {
        let p = Policy::default();
        let profile = Levels {
            effort: Some(Low),
            executor_effort: Some(Max),
        };
        let d = p
            .decide("Migra la arquitectura", profile, Levels::default(), true)
            .unwrap();
        assert_eq!(d.requested, profile);
        assert!(d.complexity.is_none());
        for raw in ["high,low", "low,auto,high", "low,low,low,max"] {
            assert!(raw.parse::<Scale>().is_err());
        }
    }
}
