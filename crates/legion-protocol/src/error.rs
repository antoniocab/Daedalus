use serde::{Deserialize, Serialize};

macro_rules! error_codes {
    ($($variant:ident => $wire:literal,)+) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
        pub enum ErrorCode {
            $(
                #[serde(rename = $wire)]
                $variant,
            )+
        }

        impl ErrorCode {
            pub const fn as_str(&self) -> &'static str {
                match self {
                    $(Self::$variant => $wire,)+
                }
            }
        }
    };
}

error_codes! {
    TerminalUnavailable => "terminal_unavailable",
    TerminalBusy => "terminal_busy",
    NotRepository => "not_repository",
    GitUnavailable => "git_unavailable",
    GitIndexLocked => "git_index_locked",
    GitRejected => "git_rejected",
    GitSigningFailed => "git_signing_failed",
    GitIdentityMissing => "git_identity_missing",
    GitConfigUnsupported => "git_config_unsupported",
    GitFilteredPath => "git_filtered_path",
    GitLimit => "git_limit",
    InvalidRequest => "invalid_request",
    IncompatibleVersion => "incompatible_version",
    AlreadyNegotiated => "already_negotiated",
    HelloRequired => "hello_required",
    PermissionDenied => "permission_denied",
    InvalidCursor => "invalid_cursor",
    TaskConflict => "task_conflict",
    UnknownTask => "unknown_task",
    NotActive => "not_active",
    NotCompleted => "not_completed",
    ConnectionLimit => "connection_limit",
    ProfileBusy => "profile_busy",
    ProviderUnavailable => "provider_unavailable",
    UnknownProvider => "unknown_provider",
    UnsupportedRole => "unsupported_role",
    UnknownProject => "unknown_project",
    ProjectIdentityConflict => "project_identity_conflict",
    InvalidTransition => "invalid_transition",
    StorageError => "storage_error",
    MemoryConflict => "memory_conflict",
    ClockStartFailed => "clock_start_failed",
    PatchConflict => "patch_conflict",
    ApprovalRequired => "approval_required",
    OperationUncertain => "operation_uncertain",
    InternalError => "internal_error",
    // D-018 · únicamente para el chat local en desarrollo.
    UnknownThread => "unknown_thread",
    ChatUnavailable => "chat_unavailable",
    DraftConflict => "draft_conflict",
    ChatDenied => "chat_denied",
}

impl std::fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::error::Error for ErrorCode {}
