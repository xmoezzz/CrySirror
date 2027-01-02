// SPDX-License-Identifier: MPL-2.0
//! Owner-granted local byte streams. HTTP grants never imply TCP access.
use crate::{Result, state::ClientId};

/// Each grant names just one transport direction on one loopback port.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum TcpRole {
    Connect,
    Listen,
}

/// Exclusive, non-serializable endpoint. All operations are nonblocking.
/// Dropping the endpoint closes it and cancels any pending connection.
pub trait LocalTcpEndpoint: Send {
    fn client(&self) -> ClientId;
    /// Poll an outgoing connection or accept one inbound peer.
    /// A successful accept replaces the listener with the stream.
    fn poll_connected(&mut self) -> Result<bool>;
    /// None means pending, Some(0) means EOF for a nonempty buffer.
    fn receive(&mut self, buffer: &mut [u8], peek: bool) -> Result<Option<usize>>;
    /// A short write is valid. None means pending.
    fn send(&mut self, bytes: &[u8]) -> Result<Option<usize>>;
}
