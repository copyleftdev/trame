#![forbid(unsafe_code)]
//! Bidirectional X12 ↔ JSON transformation.
//!
//! Converts X12 EDI documents to a deterministic JSON representation and back.
//! The JSON format is round-trippable: `x12_to_json` → `json_to_x12` produces
//! byte-identical output.
//!
//! No external dependencies — includes a minimal JSON serializer/deserializer.

pub mod from_json;
pub mod json;
pub mod to_json;

pub use from_json::json_to_x12;
pub use to_json::x12_to_json;
