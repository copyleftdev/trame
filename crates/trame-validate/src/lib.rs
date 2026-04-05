#![forbid(unsafe_code)]
//! X12 EDI validation engine.
//!
//! Validates X12 documents against transaction set schemas and implementation
//! guides. Generates 997 functional acknowledgments and 999 implementation
//! acknowledgments.

pub mod ack997;
pub mod error;
pub mod validator;

pub use ack997::generate_997;
pub use error::{Severity, ValidationError, ValidationErrorKind};
pub use validator::{validate, validate_interchange, ValidationReport, ValidationResult};
