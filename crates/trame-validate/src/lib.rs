#![forbid(unsafe_code)]
//! X12 EDI validation engine.
//!
//! Validates X12 documents against transaction set schemas and implementation
//! guides. Supports syntax validation (segment order, loop cardinality, element
//! types), semantic validation (cross-segment rules), and implementation guide
//! compliance. Generates 997 functional acknowledgments and 999 implementation
//! acknowledgments automatically.
