//! The transport abstraction.
//!
//! A transport is a bidirectional byte pipe: writes go to the printer, reads
//! return whatever the link received (for BLE, one notification per read).
//! Framing is *not* a transport concern - the session reassembles frames from
//! the byte stream, so transports may split or coalesce frames freely.

use std::fmt;

use async_trait::async_trait;

/// Errors produced by a transport.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransportError {
    /// The link is gone; no more bytes will arrive.
    Closed,
    /// The underlying link reported an error.
    Io(String),
}

impl TransportError {
    /// Wrap any displayable link error.
    pub fn io(err: impl fmt::Display) -> Self {
        Self::Io(err.to_string())
    }
}

impl fmt::Display for TransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TransportError::Closed => f.write_str("transport closed"),
            TransportError::Io(msg) => write!(f, "transport error: {msg}"),
        }
    }
}

impl std::error::Error for TransportError {}

/// Async byte transport to a printer.
///
/// Object-safe via `async_trait`, so a runtime can hold
/// `Box<dyn Transport + Send>` and pick BLE or mock at run time.
#[async_trait]
pub trait Transport: Send {
    /// Send raw bytes to the printer (a full frame or a fragment).
    async fn write(&mut self, data: &[u8]) -> Result<(), TransportError>;

    /// Wait for the next chunk of received bytes.
    ///
    /// Returns [`TransportError::Closed`] when the link is gone. The session
    /// applies its own timeout on top of this future.
    async fn read(&mut self) -> Result<Vec<u8>, TransportError>;

    /// Shut the link down and release its OS resources.
    ///
    /// The default does nothing (in-memory transports have nothing to close).
    /// BLE disconnects the peripheral, serial closes the port.
    async fn close(&mut self) -> Result<(), TransportError> {
        Ok(())
    }
}

#[async_trait]
impl<T: Transport + ?Sized> Transport for Box<T> {
    async fn write(&mut self, data: &[u8]) -> Result<(), TransportError> {
        (**self).write(data).await
    }

    async fn read(&mut self) -> Result<Vec<u8>, TransportError> {
        (**self).read().await
    }

    async fn close(&mut self) -> Result<(), TransportError> {
        (**self).close().await
    }
}
