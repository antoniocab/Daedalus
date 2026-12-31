//! Additive v1 commands for a persistent local client.
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    Command,
    capabilities::{Capabilities, EngineCapability as Cap},
    cycle::CycleOp,
};

// The wire name is the requestable permission. Actions are only effective
// while an authenticated connection holds that permission for this root.
macro_rules! permissions {
    ($($name:ident => [$($action:literal),+]),+ $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum Permission { $($name),+ }

        impl Permission {
            pub const ALL: &'static [Self] = &[$(Self::$name),+];
            pub fn actions(self) -> &'static [&'static str] {
                match self { $(Self::$name => &[$($action),+]),+ }
            }
        }
    }
}

permissions! {
    Files => ["files.list","files.read"],
    FileWrite => ["files.save"],
    Git => ["git.status","git.diff","git.review"],
    Stage => ["git.review","git.stage"],
    Discard => ["git.review","git.discard"],
    Unstage => ["git.review","git.unstage"],
    Commit => ["git.review","git.commit"],
    Publish => ["git.review","git.publish"],
    Terminal => ["terminal.open","terminal.read","terminal.write","terminal.resize",
        "terminal.interrupt","terminal.processes","terminal.stop_job","terminal.close"],
    ExternalChat => ["chat.send_provider","chat.share_files"],
    Usage => ["usage.read"],
    RefreshUsage => ["usage.refresh"],
    Instances => ["instances.list"],
    RegisterInstance => ["instances.register"],
    RemoveInstance => ["instances.remove"],
    ReconcileInstance => ["instances.reconcile"],
    OpenExternal => ["desktop.open_external"],
    Reveal => ["desktop.reveal"],
    TemporaryClock => ["desktop.clock_temporary","desktop.clock_restore"],
    PersistClock => ["desktop.clock_keep12","desktop.clock_keep24"],
    TestClock => ["desktop.test_clock"],
    ObserveClock => ["desktop.observe_clock"],
    ComputerUse => ["desktop.simulate_clock"],
    Run => ["cycle.run"],
    Pause => ["cycle.pause"],
    Continue => ["cycle.continue"],
    Switch => ["cycle.switch"],
    Cancel => ["cycle.cancel"],
    Policy => ["cycle.policy"],
    Reject => ["cycle.reject"],
    Approve => ["cycle.approve"],
    Apply => ["cycle.apply","cycle.reconcile_confirm"],
}

impl Permission {
    pub fn available(self, base: &Capabilities) -> bool {
        base.engine.contains(&Cap::SessionControl)
            && base.engine.contains(&Cap::Workspace)
            && (self != Self::ExternalChat || base.engine.contains(&Cap::Chat))
    }

    pub fn single_use(self) -> bool {
        !matches!(
            self,
            Self::Files
                | Self::Git
                | Self::Usage
                | Self::Instances
                | Self::Terminal
                | Self::ComputerUse
        )
    }

    /// The CLI's existing RunCycles and Decisions bundles are coarser.
    /// The desktop checks the exact operation before calling the same engine.
    pub fn cycle(op: &CycleOp) -> Option<Self> {
        Some(match op {
            CycleOp::Run { .. } => Self::Run,
            CycleOp::Cancel { .. } => Self::Cancel,
            CycleOp::Pause { .. } => Self::Pause,
            CycleOp::Switch { .. } => Self::Switch,
            CycleOp::Continue { .. } => Self::Continue,
            CycleOp::Policy { .. } => Self::Policy,
            CycleOp::Approve { .. } => Self::Approve,
            CycleOp::Reject { .. } => Self::Reject,
            CycleOp::Apply { .. }
            | CycleOp::Reconcile {
                confirm: Some(_), ..
            } => Self::Apply,
            CycleOp::Show { .. } | CycleOp::Reconcile { confirm: None, .. } => return None,
        })
    }

    pub fn allowed_cycle(self, session: &Capabilities) -> bool {
        match self {
            Self::Run
            | Self::Pause
            | Self::Switch
            | Self::Continue
            | Self::Policy
            | Self::Cancel => session.engine.contains(&Cap::RunCycles),
            Self::Reject | Self::Approve => {
                session.engine.contains(&Cap::Decisions) && session.permissions.approve
            }
            Self::Apply => session.engine.contains(&Cap::Decisions) && session.permissions.apply,
            _ => false,
        }
    }

    pub fn required(cmd: &Command) -> Option<(Uuid, Self)> {
        use crate::{
            chat::ChatOp, desktop::DesktopOp, files::FileOp, git::MutationKind,
            instances::Operation,
        };
        Some(match cmd {
            Command::Cycle { project, operation } => (*project, Self::cycle(operation)?),
            Command::Files { project, operation } => (
                *project,
                match operation {
                    FileOp::Save { .. } => Self::FileWrite,
                    FileOp::Read { .. } | FileOp::List { .. } => Self::Files,
                },
            ),
            Command::Git { project, .. } => (*project, Self::Git),
            Command::GitChange {
                project, change, ..
            } => (
                *project,
                match change.kind() {
                    MutationKind::Stage => Self::Stage,
                    MutationKind::Discard => Self::Discard,
                    MutationKind::Unstage => Self::Unstage,
                    MutationKind::Commit => Self::Commit,
                    MutationKind::Publish => Self::Publish,
                },
            ),
            Command::Chat {
                project,
                operation: ChatOp::SendProvider { preview: false, .. },
            } => (*project, Self::ExternalChat),
            Command::Terminal { project, .. } => (*project, Self::Terminal),
            Command::Usage { project, refresh } => (
                *project,
                if refresh.is_some() {
                    Self::RefreshUsage
                } else {
                    Self::Usage
                },
            ),
            Command::Instances { project, operation } => (
                *project,
                match operation {
                    Operation::List => Self::Instances,
                    Operation::Register { .. } => Self::RegisterInstance,
                    Operation::Remove { .. } => Self::RemoveInstance,
                    Operation::Reconcile { .. } => Self::ReconcileInstance,
                },
            ),
            Command::Desktop { project, operation } => (
                *project,
                match operation {
                    DesktopOp::OpenExternal { .. } => Self::OpenExternal,
                    DesktopOp::Reveal { .. } => Self::Reveal,
                    DesktopOp::ClockFormat { mode, .. } => {
                        use crate::desktop::ClockAdjustment::*;
                        match mode {
                            Temporary | Restore => Self::TemporaryClock,
                            Keep12 | Keep24 => Self::PersistClock,
                        }
                    }
                    DesktopOp::TestClock { .. } => Self::TestClock,
                    DesktopOp::AgentClock { .. } | DesktopOp::ObserveClock { .. } => {
                        Self::ObserveClock
                    }
                    DesktopOp::Request { .. } | DesktopOp::Control { .. } => Self::ComputerUse,
                },
            ),
            _ => return None,
        })
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Grant {
    pub project: Uuid,
    pub permission: Permission,
    pub remaining_ms: u64,
    #[serde(default)]
    pub actions: Vec<String>,
    #[serde(default)]
    pub single_use: bool,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WaitReason {
    Queued,
    Paused,
    Quota,
    Approval,
    Application,
    Applying,
    Uncertain,
}
