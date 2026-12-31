#![forbid(unsafe_code)]

// Capacidades negociables: el anfitrión concede solo la intersección.
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineCapability {
    Files,
    FileWrite,
    Git,
    GitStage,
    GitUnstage,
    GitDiscard,
    Memory,
    Settings,
    Chat,
    ExternalChat,
    Tasks,
    Workspace,
    Providers,
    Instances,
    Usage,
    RefreshUsage,
    RunCycles,
    Decisions,
    Terminal,
    SessionControl,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DesktopCapability {
    OpenExternal,
    Reveal,
    ComputerUse,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SessionPermissions {
    pub approve: bool,
    pub apply: bool,
    pub commit: bool,
    pub publish: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Capabilities {
    pub engine: BTreeSet<EngineCapability>,
    pub desktop: BTreeSet<DesktopCapability>,
    pub permissions: SessionPermissions,
}

impl Capabilities {
    // El anfitrión conserva el techo: intersección de conjuntos y permisos.
    pub fn negotiate(&self, requested: &Self) -> Self {
        let (p, q) = (&self.permissions, &requested.permissions);
        Self {
            engine: self
                .engine
                .intersection(&requested.engine)
                .copied()
                .collect(),
            desktop: self
                .desktop
                .intersection(&requested.desktop)
                .copied()
                .collect(),
            permissions: SessionPermissions {
                approve: p.approve && q.approve,
                apply: p.apply && q.apply,
                commit: p.commit && q.commit,
                publish: p.publish && q.publish,
            },
        }
    }

    // Diagnóstico: solo Tareas, sin permisos ni escritorio.
    pub fn diagnostic() -> Self {
        Self {
            engine: BTreeSet::from([EngineCapability::Tasks]),
            ..Self::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn perms(approve: bool, apply: bool, commit: bool, publish: bool) -> SessionPermissions {
        SessionPermissions {
            approve,
            apply,
            commit,
            publish,
        }
    }
    fn caps(
        engine: &[EngineCapability],
        desktop: &[DesktopCapability],
        permissions: SessionPermissions,
    ) -> Capabilities {
        Capabilities {
            engine: engine.iter().copied().collect(),
            desktop: desktop.iter().copied().collect(),
            permissions,
        }
    }

    #[test]
    fn roundtrip() {
        let c = caps(
            &[EngineCapability::Files, EngineCapability::Terminal],
            &[DesktopCapability::Reveal],
            perms(true, false, false, false),
        );
        let v = serde_json::to_value(&c).unwrap();
        assert_eq!(v["engine"], json!(["files", "terminal"]));
        assert_eq!(v["desktop"], json!(["reveal"]));
        assert_eq!(v["permissions"]["publish"], json!(false));
        assert!(serde_json::from_str::<Capabilities>(r#"{"extra":true}"#).is_err());
        assert_eq!(serde_json::from_value::<Capabilities>(v).unwrap(), c);
    }
    #[test]
    fn empty_rights() {
        let c: Capabilities = serde_json::from_str("{}").unwrap();
        assert_eq!(c, Capabilities::default());
        assert!(c.engine.is_empty() && c.desktop.is_empty());
        assert_eq!(c.permissions, SessionPermissions::default());
        let host = Capabilities {
            permissions: perms(true, true, true, true),
            ..Capabilities::diagnostic()
        };
        assert_eq!(host.negotiate(&c), Capabilities::default());
    }
    #[test]
    fn intersection_blocks_elevation() {
        let host = caps(
            &[EngineCapability::Git, EngineCapability::Tasks],
            &[DesktopCapability::OpenExternal],
            perms(true, true, false, false),
        );
        let req = caps(
            &[EngineCapability::Git, EngineCapability::Terminal],
            &[
                DesktopCapability::OpenExternal,
                DesktopCapability::ComputerUse,
            ],
            perms(true, true, true, true),
        );
        let got = host.negotiate(&req);
        assert_eq!(got.engine, BTreeSet::from([EngineCapability::Git]));
        assert_eq!(
            got.desktop,
            BTreeSet::from([DesktopCapability::OpenExternal])
        );
        assert_eq!(got.permissions, perms(true, true, false, false));
    }
    #[test]
    fn desktop_vs_engine() {
        let host = caps(
            &[EngineCapability::Tasks],
            &[],
            perms(false, false, false, false),
        );
        let req = caps(
            &[EngineCapability::Files],
            &[DesktopCapability::Reveal],
            perms(false, false, false, false),
        );
        assert_eq!(host.negotiate(&req), Capabilities::default());
        assert_eq!(
            Capabilities::diagnostic(),
            caps(
                &[EngineCapability::Tasks],
                &[],
                SessionPermissions::default()
            )
        );
    }
}
