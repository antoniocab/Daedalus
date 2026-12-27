//! The transport handles peer access, connection setup and deadlines.
//! A nonblocking accept returns None while there is no new client.
use std::io::{self, Read, Write};
pub trait Channel: Read + Write + Send + 'static {
    fn negotiated(&self) -> io::Result<()>;
}
pub trait Transport {
    type Stream: Channel;
    fn accept(&self) -> io::Result<Option<Self::Stream>>;
}
