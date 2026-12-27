//! Provider execution shared by local workers and offline commands.
#![forbid(unsafe_code)]
pub mod adapters;
pub mod api;
pub mod chat;
mod claude;
pub mod cycle;
pub mod effort;
pub mod inference;
pub mod native;
pub mod relay;
pub mod routing;
pub mod usage;
pub mod versions;
pub use routing::check_cycle_roles;
