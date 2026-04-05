#![forbid(unsafe_code)]
//! Bidirectional X12 transformation engine.
//!
//! Converts X12 EDI documents to and from JSON, XML, and FHIR formats.
//! JSON output is deterministic and round-trippable. Integrates with
//! seuil-rs for JSONata-based custom transformations.
