#![forbid(unsafe_code)]
//! Type-safe X12 document builder and generator.
//!
//! Provides fluent builder APIs for constructing valid X12 documents.
//! Manages ISA/GS/ST envelope control numbers automatically.
//!
//! # Example
//!
//! ```rust
//! use trame_generate::{InterchangeBuilder, Delimiters};
//!
//! let x12 = InterchangeBuilder::new()
//!     .sender("ZZ", "SENDER")
//!     .receiver("ZZ", "RECEIVER")
//!     .functional_group("HC", "SENDER", "RECEIVER", "005010X222A1")
//!         .transaction("837", |tx| {
//!             tx.segment("BHT", &["0019", "00", "12345", "20260404", "1200", "CH"])
//!               .segment("NM1", &["41", "2", "SUBMITTER CO", "", "", "", "", "46", "123456789"]);
//!         })
//!     .build();
//! ```

pub mod builder;
pub mod envelope;
pub mod fake;

pub use builder::{FunctionalGroupBuilder, InterchangeBuilder, TransactionBuilder};
pub use fake::FakeGenerator;
pub use trame_wire::Delimiters;
