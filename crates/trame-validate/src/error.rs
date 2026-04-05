//! Validation error types and severity levels.

use std::fmt;

/// Severity of a validation finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    /// Informational -- not a compliance failure.
    Info,
    /// Warning -- potential issue but document is processable.
    Warning,
    /// Error -- compliance violation, document may be rejected.
    Error,
    /// Fatal -- structural issue preventing further validation.
    Fatal,
}

/// Specific kind of validation error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValidationErrorKind {
    // Envelope errors
    /// ISA segment is missing or could not be parsed.
    MissingIsa,
    /// IEA segment is missing or could not be parsed.
    MissingIea,
    /// GS segment is missing or could not be parsed.
    MissingGs,
    /// GE segment is missing or could not be parsed.
    MissingGe,
    /// ST segment is missing or could not be parsed.
    MissingSt,
    /// SE segment is missing or could not be parsed.
    MissingSe,
    /// A trailer control number does not match its header.
    ControlNumberMismatch,
    /// SE01 segment count does not match the actual count.
    SegmentCountMismatch,
    /// IEA01 or GE01 group/transaction count is wrong.
    GroupCountMismatch,

    // Structural errors
    /// A segment was encountered that is not expected at this position.
    UnexpectedSegment,
    /// A required segment is missing from the transaction set.
    MissingRequiredSegment,
    /// A segment appears more times than its max use allows.
    SegmentExceedsMaxUse,
    /// A loop repeats more times than its max repeat allows.
    LoopExceedsMaxRepeat,

    // Element errors
    /// A required element is empty or missing.
    MissingRequiredElement,
    /// An element value is shorter than the minimum length.
    ElementTooShort,
    /// An element value is longer than the maximum length.
    ElementTooLong,
    /// An element value does not conform to its declared data type.
    InvalidDataType,
    /// An element value is not in the allowed code set.
    InvalidCodeValue,

    // Syntax rule errors
    /// A relational syntax rule between elements was violated.
    SyntaxRuleViolation,

    // Schema errors
    /// The transaction set ID (ST01) is not recognized by the registry.
    UnknownTransactionSet,
    /// The version/release (GS08) is not recognized by the registry.
    UnknownVersion,
}

/// A single validation error with context.
#[derive(Debug, Clone)]
pub struct ValidationError {
    /// The kind of error.
    pub kind: ValidationErrorKind,
    /// The severity level.
    pub severity: Severity,
    /// Human-readable description.
    pub message: String,
    /// Segment index in the transaction (0-based).
    pub segment_index: Option<usize>,
    /// Segment ID where the error occurred.
    pub segment_id: Option<String>,
    /// Element position (1-indexed) within the segment.
    pub element_position: Option<u16>,
    /// Loop ID context.
    pub loop_id: Option<String>,
}

impl fmt::Display for ValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{:?}] {:?}: {}", self.severity, self.kind, self.message)?;
        if let Some(idx) = self.segment_index {
            write!(f, " (segment index {idx})")?;
        }
        if let Some(ref seg) = self.segment_id {
            write!(f, " [segment {seg}]")?;
        }
        if let Some(pos) = self.element_position {
            write!(f, " element {pos}")?;
        }
        if let Some(ref lp) = self.loop_id {
            write!(f, " in loop {lp}")?;
        }
        Ok(())
    }
}

impl std::error::Error for ValidationError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn severity_ordering() {
        assert!(Severity::Info < Severity::Warning);
        assert!(Severity::Warning < Severity::Error);
        assert!(Severity::Error < Severity::Fatal);
    }

    #[test]
    fn display_format() {
        let err = ValidationError {
            kind: ValidationErrorKind::ControlNumberMismatch,
            severity: Severity::Error,
            message: "ST02 does not match SE02".into(),
            segment_index: Some(5),
            segment_id: Some("SE".into()),
            element_position: Some(2),
            loop_id: None,
        };
        let s = err.to_string();
        assert!(s.contains("Error"));
        assert!(s.contains("ControlNumberMismatch"));
        assert!(s.contains("ST02 does not match SE02"));
        assert!(s.contains("segment index 5"));
        assert!(s.contains("[segment SE]"));
        assert!(s.contains("element 2"));
    }

    #[test]
    fn error_trait() {
        let err = ValidationError {
            kind: ValidationErrorKind::MissingIsa,
            severity: Severity::Fatal,
            message: "no ISA".into(),
            segment_index: None,
            segment_id: None,
            element_position: None,
            loop_id: None,
        };
        let _: &dyn std::error::Error = &err;
    }
}
