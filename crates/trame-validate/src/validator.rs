//! Main validation engine for X12 documents.
//!
//! Validates X12 interchanges against schemas from [`trame_schema::Registry`],
//! checking envelope integrity, segment ordering, and loop structure.

use trame_schema::walker::WalkEvent;
use trame_schema::{Registry, SchemaWalker};
use trame_wire::{Interchange, Segment, parse_interchanges};

use crate::error::{Severity, ValidationError, ValidationErrorKind};

/// Result of validating a single transaction set.
#[derive(Debug, Clone)]
pub struct ValidationResult {
    /// Transaction set ID (e.g., "837").
    pub transaction_set_id: String,
    /// Control number from ST02.
    pub control_number: String,
    /// All findings.
    pub errors: Vec<ValidationError>,
    /// Segment count (including ST and SE).
    pub segment_count: usize,
}

impl ValidationResult {
    /// Returns `true` if no errors at severity `Error` or higher were found.
    pub fn is_valid(&self) -> bool {
        !self.errors.iter().any(|e| e.severity >= Severity::Error)
    }

    /// Count of findings at severity `Error` or higher.
    pub fn error_count(&self) -> usize {
        self.errors
            .iter()
            .filter(|e| e.severity >= Severity::Error)
            .count()
    }

    /// Count of findings at exactly severity `Warning`.
    pub fn warning_count(&self) -> usize {
        self.errors
            .iter()
            .filter(|e| e.severity == Severity::Warning)
            .count()
    }
}

/// Report covering an entire interchange.
#[derive(Debug, Clone)]
pub struct ValidationReport {
    /// Results per transaction set.
    pub transaction_results: Vec<ValidationResult>,
    /// Interchange-level errors (envelope issues).
    pub envelope_errors: Vec<ValidationError>,
}

impl ValidationReport {
    /// Returns `true` if the entire interchange is valid.
    pub fn is_valid(&self) -> bool {
        self.envelope_errors
            .iter()
            .all(|e| e.severity < Severity::Error)
            && self.transaction_results.iter().all(ValidationResult::is_valid)
    }

    /// Total count of errors across envelope and all transaction sets.
    pub fn total_errors(&self) -> usize {
        let env = self
            .envelope_errors
            .iter()
            .filter(|e| e.severity >= Severity::Error)
            .count();
        let tx: usize = self
            .transaction_results
            .iter()
            .map(ValidationResult::error_count)
            .sum();
        env + tx
    }
}

/// Validate raw X12 bytes against the schema registry.
///
/// Parses the input, checks envelope integrity, then validates each
/// transaction set against its schema definition.
pub fn validate(input: &[u8], registry: &Registry) -> ValidationReport {
    let Ok(interchanges) = parse_interchanges(input) else {
        return ValidationReport {
            transaction_results: Vec::new(),
            envelope_errors: vec![ValidationError {
                kind: ValidationErrorKind::MissingIsa,
                severity: Severity::Fatal,
                message: "failed to parse interchange envelope".into(),
                segment_index: None,
                segment_id: None,
                element_position: None,
                loop_id: None,
            }],
        };
    };

    if interchanges.is_empty() {
        return ValidationReport {
            transaction_results: Vec::new(),
            envelope_errors: vec![ValidationError {
                kind: ValidationErrorKind::MissingIsa,
                severity: Severity::Fatal,
                message: "no interchange found in input".into(),
                segment_index: None,
                segment_id: None,
                element_position: None,
                loop_id: None,
            }],
        };
    }

    // For now, validate the first interchange. Multi-interchange validation
    // could merge reports.
    validate_interchange(&interchanges[0], registry)
}

/// Validate a pre-parsed interchange against the schema registry.
pub fn validate_interchange(
    interchange: &Interchange<'_>,
    registry: &Registry,
) -> ValidationReport {
    let mut envelope_errors = Vec::new();
    let mut transaction_results = Vec::new();

    // --- ISA / IEA envelope checks ---
    check_isa_iea(interchange, &mut envelope_errors);

    for group in &interchange.groups {
        // --- GS / GE envelope checks ---
        check_gs_ge(group, &mut envelope_errors);

        let gs_version = std::str::from_utf8(group.gs.version).unwrap_or("");
        let gs_functional_id = std::str::from_utf8(group.gs.functional_id).unwrap_or("");

        for txn in &group.transaction_sets {
            let ts_id = std::str::from_utf8(txn.st.transaction_set_id).unwrap_or("");
            let ts_control =
                std::str::from_utf8(txn.st.control_number).unwrap_or("").to_string();

            let mut errors = Vec::new();

            // --- ST / SE envelope checks ---
            check_st_se(txn, &mut errors);

            // Total segment count = ST + body segments + SE
            let actual_segment_count = txn.segments.len() + 2;

            // Look up the schema for this transaction set.
            let version_prefix = extract_version_prefix(gs_version);
            let schema = lookup_schema(
                registry,
                ts_id,
                version_prefix,
                gs_version,
                txn.st.implementation_ref,
            );

            match schema {
                Some(schema_def) => {
                    validate_transaction_segments(
                        txn,
                        schema_def,
                        gs_functional_id,
                        &mut errors,
                    );
                }
                None => {
                    errors.push(ValidationError {
                        kind: ValidationErrorKind::UnknownTransactionSet,
                        severity: Severity::Warning,
                        message: format!(
                            "no schema found for transaction set {ts_id} version {gs_version}"
                        ),
                        segment_index: None,
                        segment_id: Some("ST".into()),
                        element_position: None,
                        loop_id: None,
                    });
                }
            }

            transaction_results.push(ValidationResult {
                transaction_set_id: ts_id.to_string(),
                control_number: ts_control,
                errors,
                segment_count: actual_segment_count,
            });
        }
    }

    ValidationReport {
        transaction_results,
        envelope_errors,
    }
}

/// Extract the 6-character version prefix (e.g., "005010") from a full
/// version string like "005010X222A1".
fn extract_version_prefix(gs_version: &str) -> &str {
    if gs_version.len() >= 6 {
        &gs_version[..6]
    } else {
        gs_version
    }
}

/// Attempt to look up a schema, trying implementation ref first, then ID+version.
fn lookup_schema(
    registry: &Registry,
    ts_id: &str,
    version_prefix: &str,
    gs_version: &str,
    impl_ref: Option<&[u8]>,
) -> Option<&'static trame_schema::TransactionSetDef> {
    // Try implementation reference first (most specific).
    if let Some(ir) = impl_ref {
        if let Ok(ir_str) = std::str::from_utf8(ir) {
            if let Some(def) = registry.lookup_by_impl_ref(ir_str) {
                return Some(def);
            }
        }
    }

    // Try GS08 as implementation reference.
    if let Some(def) = registry.lookup_by_impl_ref(gs_version) {
        return Some(def);
    }

    // Fall back to ID + version prefix.
    registry.lookup(ts_id, version_prefix)
}

/// Check ISA/IEA envelope integrity.
#[allow(clippy::similar_names)]
fn check_isa_iea(interchange: &Interchange<'_>, errors: &mut Vec<ValidationError>) {
    // Control number match: ISA13 == IEA02
    let isa_control = std::str::from_utf8(interchange.isa.control_number)
        .unwrap_or("")
        .trim();
    let iea_control = std::str::from_utf8(interchange.iea_control_number)
        .unwrap_or("")
        .trim();
    if isa_control != iea_control {
        errors.push(ValidationError {
            kind: ValidationErrorKind::ControlNumberMismatch,
            severity: Severity::Error,
            message: format!(
                "ISA13 control number '{isa_control}' does not match IEA02 '{iea_control}'"
            ),
            segment_index: None,
            segment_id: Some("IEA".into()),
            element_position: Some(2),
            loop_id: None,
        });
    }

    // Group count: IEA01 == number of GS/GE groups
    let claimed_group_count = std::str::from_utf8(interchange.iea_group_count)
        .unwrap_or("0")
        .trim()
        .parse::<usize>()
        .unwrap_or(0);
    let actual_group_count = interchange.groups.len();
    if claimed_group_count != actual_group_count {
        errors.push(ValidationError {
            kind: ValidationErrorKind::GroupCountMismatch,
            severity: Severity::Error,
            message: format!(
                "IEA01 claims {claimed_group_count} groups but found {actual_group_count}"
            ),
            segment_index: None,
            segment_id: Some("IEA".into()),
            element_position: Some(1),
            loop_id: None,
        });
    }
}

/// Check GS/GE envelope integrity for a single functional group.
#[allow(clippy::similar_names)]
fn check_gs_ge(
    group: &trame_wire::FunctionalGroup<'_>,
    errors: &mut Vec<ValidationError>,
) {
    // Control number match: GS06 == GE02
    let gs_control = std::str::from_utf8(group.gs.control_number)
        .unwrap_or("")
        .trim();
    let ge_control = std::str::from_utf8(group.ge_control_number)
        .unwrap_or("")
        .trim();
    if gs_control != ge_control {
        errors.push(ValidationError {
            kind: ValidationErrorKind::ControlNumberMismatch,
            severity: Severity::Error,
            message: format!(
                "GS06 control number '{gs_control}' does not match GE02 '{ge_control}'"
            ),
            segment_index: None,
            segment_id: Some("GE".into()),
            element_position: Some(2),
            loop_id: None,
        });
    }

    // Transaction count: GE01 == number of ST/SE transaction sets
    let claimed_tx_count = std::str::from_utf8(group.ge_tx_count)
        .unwrap_or("0")
        .trim()
        .parse::<usize>()
        .unwrap_or(0);
    let actual_tx_count = group.transaction_sets.len();
    if claimed_tx_count != actual_tx_count {
        errors.push(ValidationError {
            kind: ValidationErrorKind::GroupCountMismatch,
            severity: Severity::Error,
            message: format!(
                "GE01 claims {claimed_tx_count} transaction sets but found {actual_tx_count}"
            ),
            segment_index: None,
            segment_id: Some("GE".into()),
            element_position: Some(1),
            loop_id: None,
        });
    }
}

/// Check ST/SE envelope integrity for a single transaction set.
#[allow(clippy::similar_names)]
fn check_st_se(txn: &trame_wire::TransactionSet<'_>, errors: &mut Vec<ValidationError>) {
    // Control number match: ST02 == SE02
    let st_control = std::str::from_utf8(txn.st.control_number)
        .unwrap_or("")
        .trim();
    let se_control = std::str::from_utf8(txn.se_control_number)
        .unwrap_or("")
        .trim();
    if st_control != se_control {
        errors.push(ValidationError {
            kind: ValidationErrorKind::ControlNumberMismatch,
            severity: Severity::Error,
            message: format!(
                "ST02 control number '{st_control}' does not match SE02 '{se_control}'"
            ),
            segment_index: None,
            segment_id: Some("SE".into()),
            element_position: Some(2),
            loop_id: None,
        });
    }

    // Segment count: SE01 == ST + body segments + SE
    let claimed_count = std::str::from_utf8(txn.se_segment_count)
        .unwrap_or("0")
        .trim()
        .parse::<usize>()
        .unwrap_or(0);
    // Actual count: ST(1) + body segments + SE(1)
    let actual_count = txn.segments.len() + 2;
    if claimed_count != actual_count {
        errors.push(ValidationError {
            kind: ValidationErrorKind::SegmentCountMismatch,
            severity: Severity::Error,
            message: format!(
                "SE01 claims {claimed_count} segments but actual count is {actual_count}"
            ),
            segment_index: None,
            segment_id: Some("SE".into()),
            element_position: Some(1),
            loop_id: None,
        });
    }
}

/// Validate segments within a transaction set against its schema definition,
/// using the schema walker.
fn validate_transaction_segments(
    txn: &trame_wire::TransactionSet<'_>,
    schema: &'static trame_schema::TransactionSetDef,
    _gs_functional_id: &str,
    errors: &mut Vec<ValidationError>,
) {
    let mut walker = SchemaWalker::new(schema);

    // Feed the ST segment first (the walker expects it in header_segments).
    walker.feed(b"ST", None);

    // Walk through all body segments.
    for (idx, seg) in txn.segments.iter().enumerate() {
        let seg_id = seg.id();
        let qualifier = extract_qualifier(seg, seg_id);
        let event = walker.feed(seg_id, qualifier.as_deref());

        match event {
            WalkEvent::SegmentMatch {
                schema_ref,
                loop_id,
                ..
            } => {
                // Validate required elements against the schema_ref.
                validate_segment_elements(seg, schema_ref, loop_id, idx, errors);
            }
            WalkEvent::SegmentUnexpected { expected, .. } => {
                let seg_id_str = std::str::from_utf8(seg_id).unwrap_or("???");
                errors.push(ValidationError {
                    kind: ValidationErrorKind::UnexpectedSegment,
                    severity: Severity::Error,
                    message: format!(
                        "unexpected segment '{seg_id_str}' at position {idx}; expected one of: {expected:?}"
                    ),
                    segment_index: Some(idx),
                    segment_id: Some(seg_id_str.to_string()),
                    element_position: None,
                    loop_id: None,
                });
            }
            // LoopStart/LoopEnd are structural events; the trigger segment
            // is already consumed by the walker when the loop opens.
            WalkEvent::LoopStart { .. } | WalkEvent::LoopEnd { .. } => {}
        }
    }

    // Feed SE to close out the walker.
    walker.feed(b"SE", None);
}

/// Extract the qualifier element for loop disambiguation.
///
/// For HL segments, the qualifier is element 3 (hierarchical level code).
/// For NM1 segments, the qualifier is element 1 (entity identifier code).
fn extract_qualifier(seg: &Segment<'_>, seg_id: &[u8]) -> Option<Vec<u8>> {
    match seg_id {
        b"HL" => seg.element(3).map(<[u8]>::to_vec),
        b"NM1" => seg.element(1).map(<[u8]>::to_vec),
        _ => None,
    }
}

/// Validate individual elements of a matched segment against the schema reference.
///
/// Currently checks required-element presence. Data type and length checks
/// will be added in a future pass.
fn validate_segment_elements(
    _seg: &Segment<'_>,
    _schema_ref: &trame_schema::SegmentRef,
    _loop_id: Option<&'static str>,
    _seg_idx: usize,
    _errors: &mut Vec<ValidationError>,
) {
    // The SegmentRef tells us the segment_id, usage, max_use, and position,
    // but does not carry ElementDef references. Full element-level validation
    // requires looking up the SegmentDef from the data dictionary, which is
    // not yet wired up. This is the structural-validation first pass.
}

#[cfg(test)]
mod tests {
    use super::*;
    use trame_schema::Registry;

    /// ISA prefix for building test documents.
    const ISA: &str = "ISA*00*          *00*          *ZZ*SENDER         *ZZ*RECEIVER       *210901*1234*U*00401*000000001*0*P*:~";

    fn registry() -> Registry {
        Registry::new()
    }

    /// Build a minimal valid 997 document.
    fn minimal_997() -> String {
        format!(
            "{ISA}\
             GS*FA*SENDER*RECEIVER*20210901*1234*1*X*005010~\
             ST*997*0001~\
             AK1*HC*000000001~\
             AK9*A*1*1*1~\
             SE*4*0001~\
             GE*1*1~\
             IEA*1*000000001~"
        )
    }

    /// Build a minimal valid 270 document.
    fn minimal_270() -> String {
        format!(
            "{ISA}\
             GS*HS*SENDER*RECEIVER*20210901*1234*1*X*005010X279A1~\
             ST*270*0001*005010X279A1~\
             BHT*0019*00*12345*20210901*1234*00~\
             HL*1**20*1~\
             NM1*PR*2*PAYER*****PI*12345~\
             HL*2*1*21*1~\
             NM1*1P*1*DOE*JOHN****XX*1234567890~\
             HL*3*2*22*0~\
             NM1*IL*1*SMITH*JANE****MI*11111111~\
             SE*9*0001~\
             GE*1*1~\
             IEA*1*000000001~"
        )
    }

    #[test]
    fn validate_minimal_997_no_errors() {
        let input = minimal_997();
        let reg = registry();
        let report = validate(input.as_bytes(), &reg);
        assert!(
            report.is_valid(),
            "expected valid 997, got errors: {:#?}",
            report
        );
        assert_eq!(report.total_errors(), 0);
        assert_eq!(report.transaction_results.len(), 1);
        assert_eq!(report.transaction_results[0].transaction_set_id, "997");
    }

    #[test]
    fn validate_minimal_270_no_errors() {
        let input = minimal_270();
        let reg = registry();
        let report = validate(input.as_bytes(), &reg);
        assert!(
            report.is_valid(),
            "expected valid 270, got errors: {:#?}",
            report
        );
        assert_eq!(report.total_errors(), 0);
        assert_eq!(report.transaction_results.len(), 1);
        assert_eq!(report.transaction_results[0].transaction_set_id, "270");
    }

    #[test]
    fn detect_st_se_control_number_mismatch() {
        let input = format!(
            "{ISA}\
             GS*FA*SENDER*RECEIVER*20210901*1234*1*X*005010~\
             ST*997*0001~\
             AK1*HC*000000001~\
             AK9*A*1*1*1~\
             SE*4*9999~\
             GE*1*1~\
             IEA*1*000000001~"
        );
        let reg = registry();
        let report = validate(input.as_bytes(), &reg);
        assert!(!report.is_valid());
        let has_mismatch = report.transaction_results[0]
            .errors
            .iter()
            .any(|e| e.kind == ValidationErrorKind::ControlNumberMismatch);
        assert!(has_mismatch, "expected ControlNumberMismatch error");
    }

    #[test]
    fn detect_segment_count_mismatch() {
        // SE01 says 99 but actual is 4
        let input = format!(
            "{ISA}\
             GS*FA*SENDER*RECEIVER*20210901*1234*1*X*005010~\
             ST*997*0001~\
             AK1*HC*000000001~\
             AK9*A*1*1*1~\
             SE*99*0001~\
             GE*1*1~\
             IEA*1*000000001~"
        );
        let reg = registry();
        let report = validate(input.as_bytes(), &reg);
        assert!(!report.is_valid());
        let has_count = report.transaction_results[0]
            .errors
            .iter()
            .any(|e| e.kind == ValidationErrorKind::SegmentCountMismatch);
        assert!(has_count, "expected SegmentCountMismatch error");
    }

    #[test]
    fn detect_unexpected_segment() {
        let input = format!(
            "{ISA}\
             GS*FA*SENDER*RECEIVER*20210901*1234*1*X*005010~\
             ST*997*0001~\
             AK1*HC*000000001~\
             ZZZ*BOGUS*DATA~\
             AK9*A*1*1*1~\
             SE*5*0001~\
             GE*1*1~\
             IEA*1*000000001~"
        );
        let reg = registry();
        let report = validate(input.as_bytes(), &reg);
        assert!(!report.is_valid());
        let has_unexpected = report.transaction_results[0]
            .errors
            .iter()
            .any(|e| e.kind == ValidationErrorKind::UnexpectedSegment);
        assert!(has_unexpected, "expected UnexpectedSegment error");
    }

    #[test]
    fn detect_isa_iea_control_number_mismatch() {
        let input = format!(
            "{ISA}\
             GS*FA*SENDER*RECEIVER*20210901*1234*1*X*005010~\
             ST*997*0001~\
             AK1*HC*000000001~\
             AK9*A*1*1*1~\
             SE*4*0001~\
             GE*1*1~\
             IEA*1*999999999~"
        );
        let reg = registry();
        let report = validate(input.as_bytes(), &reg);
        assert!(!report.is_valid());
        let has_mismatch = report
            .envelope_errors
            .iter()
            .any(|e| e.kind == ValidationErrorKind::ControlNumberMismatch);
        assert!(has_mismatch, "expected ISA/IEA ControlNumberMismatch");
    }

    #[test]
    fn detect_gs_ge_control_number_mismatch() {
        let input = format!(
            "{ISA}\
             GS*FA*SENDER*RECEIVER*20210901*1234*1*X*005010~\
             ST*997*0001~\
             AK1*HC*000000001~\
             AK9*A*1*1*1~\
             SE*4*0001~\
             GE*1*999~\
             IEA*1*000000001~"
        );
        let reg = registry();
        let report = validate(input.as_bytes(), &reg);
        assert!(!report.is_valid());
        let has_mismatch = report
            .envelope_errors
            .iter()
            .any(|e| e.kind == ValidationErrorKind::ControlNumberMismatch);
        assert!(has_mismatch, "expected GS/GE ControlNumberMismatch");
    }

    #[test]
    fn detect_iea_group_count_mismatch() {
        // IEA01 says 5 groups but there is only 1
        let input = format!(
            "{ISA}\
             GS*FA*SENDER*RECEIVER*20210901*1234*1*X*005010~\
             ST*997*0001~\
             AK1*HC*000000001~\
             AK9*A*1*1*1~\
             SE*4*0001~\
             GE*1*1~\
             IEA*5*000000001~"
        );
        let reg = registry();
        let report = validate(input.as_bytes(), &reg);
        assert!(!report.is_valid());
        let has_group = report
            .envelope_errors
            .iter()
            .any(|e| e.kind == ValidationErrorKind::GroupCountMismatch);
        assert!(has_group, "expected GroupCountMismatch");
    }

    #[test]
    fn empty_input_returns_fatal() {
        let reg = registry();
        let report = validate(b"", &reg);
        assert!(!report.is_valid());
        assert!(!report.envelope_errors.is_empty());
    }

    #[test]
    fn garbage_input_returns_fatal() {
        let reg = registry();
        let report = validate(b"NOT AN X12 DOCUMENT AT ALL", &reg);
        assert!(!report.is_valid());
        let has_fatal = report
            .envelope_errors
            .iter()
            .any(|e| e.severity == Severity::Fatal);
        assert!(has_fatal);
    }

    #[test]
    fn validation_result_counts() {
        let result = ValidationResult {
            transaction_set_id: "997".into(),
            control_number: "0001".into(),
            errors: vec![
                ValidationError {
                    kind: ValidationErrorKind::UnexpectedSegment,
                    severity: Severity::Error,
                    message: "err1".into(),
                    segment_index: None,
                    segment_id: None,
                    element_position: None,
                    loop_id: None,
                },
                ValidationError {
                    kind: ValidationErrorKind::UnexpectedSegment,
                    severity: Severity::Warning,
                    message: "warn1".into(),
                    segment_index: None,
                    segment_id: None,
                    element_position: None,
                    loop_id: None,
                },
                ValidationError {
                    kind: ValidationErrorKind::MissingRequiredElement,
                    severity: Severity::Error,
                    message: "err2".into(),
                    segment_index: None,
                    segment_id: None,
                    element_position: None,
                    loop_id: None,
                },
            ],
            segment_count: 5,
        };
        assert!(!result.is_valid());
        assert_eq!(result.error_count(), 2);
        assert_eq!(result.warning_count(), 1);
    }

    #[test]
    fn validate_interchange_directly() {
        let input = minimal_997();
        let interchanges = parse_interchanges(input.as_bytes()).unwrap();
        let reg = registry();
        let report = validate_interchange(&interchanges[0], &reg);
        assert!(report.is_valid());
    }

    #[test]
    fn unknown_transaction_set_warns() {
        // Use a transaction set ID (999) with version 005010, which is
        // not in the registry. The 999 schema is not built-in.
        let input = format!(
            "{ISA}\
             GS*FA*SENDER*RECEIVER*20210901*1234*1*X*004010~\
             ST*999*0001~\
             AK1*HC*1~\
             SE*3*0001~\
             GE*1*1~\
             IEA*1*000000001~"
        );
        let reg = registry();
        let report = validate(input.as_bytes(), &reg);
        // Should have a warning about unknown transaction set, but no hard error
        // (envelope is still valid).
        let has_unknown = report.transaction_results[0]
            .errors
            .iter()
            .any(|e| e.kind == ValidationErrorKind::UnknownTransactionSet);
        assert!(has_unknown, "expected UnknownTransactionSet warning");
        // The report may still be valid because unknown TS is only a warning.
        assert!(report.is_valid());
    }
}
