//! Mock transport backed by the virtual printer.
//!
//! Writes are fed to [`niimbot_mock::MockPrinter`]; its responses are queued
//! and returned by [`Transport::read`]. Two knobs make failure paths testable:
//!
//! * [`MockTransport::with_chunk_size`] splits responses into small reads,
//!   the way BLE notifications fragment a frame;
//! * [`MockTransport::drop_next_reads`] silently discards the next queued
//!   responses, so a request times out and the session retries.

use std::collections::VecDeque;

use async_trait::async_trait;
use niimbot_mock::MockPrinter;
use tokio::sync::mpsc;

use crate::transport::{Transport, TransportError};

/// A [`Transport`] that talks to a virtual printer.
#[derive(Debug)]
pub struct MockTransport {
    printer: MockPrinter,
    tx: mpsc::UnboundedSender<Vec<u8>>,
    rx: mpsc::UnboundedReceiver<Vec<u8>>,
    /// Bytes of the current response that were not returned yet (chunking).
    pending: VecDeque<u8>,
    /// When set, reads return at most this many bytes.
    chunk_size: Option<usize>,
    /// Responses to discard before the next real read.
    drop_reads: usize,
}

impl MockTransport {
    /// Wrap an existing printer state machine.
    pub fn new(printer: MockPrinter) -> Self {
        let (tx, rx) = mpsc::unbounded_channel();
        Self {
            printer,
            tx,
            rx,
            pending: VecDeque::new(),
            chunk_size: None,
            drop_reads: 0,
        }
    }

    /// Transport around a default [`MockPrinter`] (384 dots, protocol 302).
    pub fn default_printer() -> Self {
        Self::new(MockPrinter::new())
    }

    /// Split every response into reads of at most `n` bytes.
    pub fn with_chunk_size(mut self, n: usize) -> Self {
        self.chunk_size = Some(n.max(1));
        self
    }

    /// Discard the next `n` queued responses (for timeout/retry tests).
    pub fn drop_next_reads(&mut self, n: usize) {
        self.drop_reads = n;
    }

    /// The virtual printer, for assertions.
    pub fn printer(&self) -> &MockPrinter {
        &self.printer
    }

    /// Mutable access to the virtual printer.
    pub fn printer_mut(&mut self) -> &mut MockPrinter {
        &mut self.printer
    }

    /// Consume the transport and return the virtual printer.
    pub fn into_printer(self) -> MockPrinter {
        self.printer
    }
}

#[async_trait]
impl Transport for MockTransport {
    async fn write(&mut self, data: &[u8]) -> Result<(), TransportError> {
        let response = self.printer.feed(data);
        if !response.is_empty() {
            // The receiver lives in `self`, so the send cannot fail.
            let _ = self.tx.send(response);
        }
        Ok(())
    }

    async fn read(&mut self) -> Result<Vec<u8>, TransportError> {
        // Simulated loss: consume one queued response and keep waiting, so the
        // session's timeout fires and it retries the request.
        if self.pending.is_empty() && self.drop_reads > 0 {
            self.drop_reads -= 1;
            if self.rx.recv().await.is_none() {
                return Err(TransportError::Closed);
            }
        }
        loop {
            if let Some(chunk_size) = self.chunk_size {
                if !self.pending.is_empty() {
                    let n = chunk_size.min(self.pending.len());
                    return Ok(self.pending.drain(..n).collect());
                }
            }
            match self.rx.recv().await {
                Some(response) => match self.chunk_size {
                    Some(_) => self.pending.extend(response),
                    None => return Ok(response),
                },
                None => return Err(TransportError::Closed),
            }
        }
    }
}
