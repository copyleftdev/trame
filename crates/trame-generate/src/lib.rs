#![forbid(unsafe_code)]
//! Type-safe X12 document builder and generator.
//!
//! Provides fluent builder APIs for constructing valid X12 documents with
//! compile-time and runtime validation. Manages envelope control numbers
//! (ISA/GS/ST) automatically. Supports all major transaction sets.
