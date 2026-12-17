//! Local IPP Everywhere printer bridge for NIIMBOT label printers.
//!
//! The crate runs a small HTTP server that speaks IPP 1.1/2.0, so macOS,
//! Windows 10+ and CUPS can add the NIIMBOT as a normal network printer
//! instead of using a vendor app.
//!
//! # Pipeline
//!
//! ```text
//! OS driver --IPP/HTTP--> server --decode--> packed 1-bit rows
//!                          |                  |
//!                          |                  +-- PDF  (pdftoppm/mutool)
//!                          |                  +-- PNG/JPEG (image crate)
//!                          |                  +-- PWG raster (1-bit)
//!                          |                  +-- label JSON (niimbot-render)
//!                          |                  +-- raw packed rows
//!                          v
//!                   PrinterSession::print_job (MockTransport by default, Serial with `--port`,
//!                                             BLE with `--address`)
//! ```
//!
//! # Embedding
//!
//! ```no_run
//! use niimbot_ipp::{Config, Server};
//!
//! let server = Server::bind(Config::default())?;
//! println!("print to {}", server.handle().printer_uri());
//! server.serve_once()?;
//! # Ok::<(), std::io::Error>(())
//! ```
//!
//! # Formats
//!
//! Advertised: `application/pdf`, `image/png`, `image/jpeg`,
//! `application/pwg-raster` and `application/octet-stream` (already packed
//! rows, or a label document JSON). `application/json` and `text/plain` are
//! accepted aliases for label JSON.

#![forbid(unsafe_code)]

pub mod backend;
pub mod config;
pub mod http;
pub mod ipp;
pub mod mdns;
pub mod pipeline;
pub mod server;

pub use backend::{Backend, MockBackend, MockJob, PrintJobData};
pub use config::{BackendKind, Config};
pub use ipp::{Attribute, AttributeGroup, Message, MessageBuilder};
pub use pipeline::{DecodeError, Decoded, Target, SUPPORTED_FORMATS};
pub use server::{JobInfo, JobState, Server, ServerHandle};
