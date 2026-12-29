//! The transport handles peer access, connection setup and deadlines.
//! A nonblocking accept returns None while there is no new client.
use std::io::{self, Read, Write};
pub trait Channel: Read + Write + Send + 'static {
    /// Bound a single best-effort read of a rejected peer's request ID.
    fn rejection_timeout(&self) -> io::Result<()>;
    fn negotiated(&self) -> io::Result<()>;
    /// Wake a blocked owner on explicit credential rotation.
    fn disconnect_handle(&self) -> io::Result<Box<dyn Fn() + Send + Sync>>;
}
pub trait Transport {
    type Stream: Channel;
    fn accept(&self) -> io::Result<Option<Self::Stream>>;
}
