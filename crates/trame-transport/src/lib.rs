#![forbid(unsafe_code)]
//! EDI transport abstractions and implementations.
//!
//! Provides a `Transport` trait for sending and receiving EDI messages,
//! with built-in implementations:
//!
//! - [`FileTransport`] — directory-based: poll inbox for incoming files,
//!   write outgoing to outbox. The simplest and most common EDI transport.
//! - [`MemTransport`] — in-memory queues for testing.
//!
//! Future implementations (requiring additional dependencies):
//! - AS2 (HTTP + S/MIME) — the standard for internet EDI
//! - SFTP — secure file transfer
//! - HTTP webhooks — modern REST-based EDI exchange

pub mod error;
pub mod file;
pub mod mem;
pub mod transport;

pub use error::TransportError;
pub use file::FileTransport;
pub use mem::MemTransport;
pub use transport::{Envelope, Transport, TransportId};
