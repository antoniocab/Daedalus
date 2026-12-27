//! Local IPC, framing and profile leases shared by desktop, host and CLI.
#![forbid(unsafe_code)]
pub mod profile;
pub mod transport;
#[cfg(unix)]
pub mod unix;
