#![forbid(unsafe_code)]
//! X12 transaction set grammars and schema definitions.
//!
//! Provides compiled schema definitions for X12 transaction sets (837, 835,
//! 270/271, 278, 850, 856, etc.) across versions (4010, 5010, 6020+).
//! Schemas define segment order, loop structure, cardinality, element types,
//! and code sets — compiled into state machines for fast validation.
