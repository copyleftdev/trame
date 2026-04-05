//! 997 Functional Acknowledgment generator.
//!
//! Builds a 997 transaction set from a [`ValidationReport`], suitable for
//! sending back to the original sender to acknowledge receipt and report
//! any errors detected during validation.

use trame_wire::{Delimiters, Writer};

use crate::validator::ValidationReport;

/// Generate a 997 Functional Acknowledgment from a validation report.
///
/// Returns the raw X12 bytes of the 997 response, including ISA/GS/ST
/// envelope segments.
///
/// # Arguments
///
/// * `report` - The validation report to acknowledge.
/// * `sender_id` - ISA06 sender ID for the 997 (15 characters, padded).
/// * `receiver_id` - ISA08 receiver ID for the 997 (15 characters, padded).
/// * `control_number` - ISA13 / IEA02 interchange control number (9 digits).
/// * `group_control_number` - GS06 / GE02 group control number.
pub fn generate_997(
    report: &ValidationReport,
    sender_id: &str,
    receiver_id: &str,
    control_number: &str,
    group_control_number: &str,
) -> Vec<u8> {
    let mut w = Writer::new(Delimiters::default());

    // Pad sender/receiver to 15 characters (ISA requirement).
    let sender_padded = pad_to_15(sender_id);
    let receiver_padded = pad_to_15(receiver_id);
    let ctrl_padded = pad_control_number(control_number);

    // --- ISA ---
    w.write_segment(
        b"ISA",
        &[
            b"00",
            b"          ",
            b"00",
            b"          ",
            b"ZZ",
            sender_padded.as_bytes(),
            b"ZZ",
            receiver_padded.as_bytes(),
            b"210901",
            b"1234",
            b"U",
            b"00401",
            ctrl_padded.as_bytes(),
            b"0",
            b"P",
            b":",
        ],
    );

    // --- GS ---
    w.write_segment(
        b"GS",
        &[
            b"FA",
            sender_id.trim().as_bytes(),
            receiver_id.trim().as_bytes(),
            b"20210901",
            b"1234",
            group_control_number.as_bytes(),
            b"X",
            b"005010",
        ],
    );

    // --- ST ---
    let st_control = "0001";
    w.write_segment(b"ST", &[b"997", st_control.as_bytes()]);

    // Track segment count for SE (starting at 1 for ST).
    let mut seg_count: u32 = 1;

    // We generate one AK1/AK2+AK5/AK9 sequence for the entire report.
    // In a real implementation we would generate per-group, but this
    // covers the common single-group case.

    // Determine the functional group ID and control number from the first
    // transaction result, or use defaults.
    let (fg_id, fg_ctrl) = if let Some(first) = report.transaction_results.first() {
        // We use the transaction set ID to infer the functional group
        let fg = match first.transaction_set_id.as_str() {
            "835" => "HP",
            "270" => "HS",
            "271" => "HB",
            "276" | "277" => "HN",
            "278" => "HI",
            "997" => "FA",
            // Default to HC (Health Care) for 837 and unknown transaction sets.
            _ => "HC",
        };
        (fg, "1")
    } else {
        ("HC", "1")
    };

    // --- AK1 ---
    w.write_segment(b"AK1", &[fg_id.as_bytes(), fg_ctrl.as_bytes()]);
    seg_count += 1;

    // --- AK2 + AK5 per transaction set ---
    let mut accepted_count: u32 = 0;
    let total_count = u32::try_from(report.transaction_results.len()).unwrap_or(u32::MAX);

    for txn_result in &report.transaction_results {
        // AK2: Transaction Set Response Header
        w.write_segment(
            b"AK2",
            &[
                txn_result.transaction_set_id.as_bytes(),
                txn_result.control_number.as_bytes(),
            ],
        );
        seg_count += 1;

        // AK5: Transaction Set Response Trailer
        // A = Accepted, R = Rejected
        let status = if txn_result.is_valid() {
            accepted_count += 1;
            b"A" as &[u8]
        } else {
            b"R" as &[u8]
        };
        w.write_segment(b"AK5", &[status]);
        seg_count += 1;
    }

    // --- AK9 ---
    // AK901: A = Accepted, R = Rejected (group level)
    let group_status = if report.is_valid() { b"A" } else { b"R" };
    let included_str = total_count.to_string();
    let received_str = total_count.to_string();
    let accepted_str = accepted_count.to_string();

    w.write_segment(
        b"AK9",
        &[
            group_status.as_slice(),
            included_str.as_bytes(),
            received_str.as_bytes(),
            accepted_str.as_bytes(),
        ],
    );
    seg_count += 1;

    // --- SE ---
    seg_count += 1; // count SE itself
    let seg_count_str = seg_count.to_string();
    w.write_segment(b"SE", &[seg_count_str.as_bytes(), st_control.as_bytes()]);

    // --- GE ---
    w.write_segment(b"GE", &[b"1", group_control_number.as_bytes()]);

    // --- IEA ---
    w.write_segment(b"IEA", &[b"1", ctrl_padded.as_bytes()]);

    w.finish()
}

/// Pad a string to 15 characters with trailing spaces.
fn pad_to_15(s: &str) -> String {
    let trimmed = s.trim();
    if trimmed.len() >= 15 {
        trimmed[..15].to_string()
    } else {
        format!("{trimmed:<15}")
    }
}

/// Pad a control number to 9 digits with leading zeros.
fn pad_control_number(s: &str) -> String {
    let trimmed = s.trim();
    if trimmed.len() >= 9 {
        trimmed[..9].to_string()
    } else {
        format!("{trimmed:0>9}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::{Severity, ValidationError, ValidationErrorKind};
    use crate::validator::{ValidationReport, ValidationResult};

    fn clean_report() -> ValidationReport {
        ValidationReport {
            transaction_results: vec![ValidationResult {
                transaction_set_id: "837".into(),
                control_number: "0001".into(),
                errors: vec![],
                segment_count: 10,
            }],
            envelope_errors: vec![],
        }
    }

    fn error_report() -> ValidationReport {
        ValidationReport {
            transaction_results: vec![ValidationResult {
                transaction_set_id: "837".into(),
                control_number: "0001".into(),
                errors: vec![ValidationError {
                    kind: ValidationErrorKind::UnexpectedSegment,
                    severity: Severity::Error,
                    message: "bad segment".into(),
                    segment_index: Some(3),
                    segment_id: Some("ZZZ".into()),
                    element_position: None,
                    loop_id: None,
                }],
                segment_count: 10,
            }],
            envelope_errors: vec![],
        }
    }

    #[test]
    fn generate_997_clean_report() {
        let report = clean_report();
        let bytes = generate_997(&report, "RECEIVER", "SENDER", "000000002", "2");
        let output = std::str::from_utf8(&bytes).expect("997 should be valid UTF-8");

        assert!(output.contains("ISA*"), "should contain ISA");
        assert!(output.contains("GS*FA*"), "should contain GS with FA");
        assert!(output.contains("ST*997*"), "should contain ST*997");
        assert!(output.contains("AK1*HC*"), "should contain AK1");
        assert!(output.contains("AK2*837*0001~"), "should contain AK2");
        assert!(output.contains("AK5*A~"), "should contain AK5*A (accepted)");
        assert!(output.contains("AK9*A*"), "should contain AK9*A (accepted)");
        assert!(output.contains("SE*"), "should contain SE");
        assert!(output.contains("GE*1*"), "should contain GE");
        assert!(output.contains("IEA*1*"), "should contain IEA");
    }

    #[test]
    fn generate_997_error_report() {
        let report = error_report();
        let bytes = generate_997(&report, "RECEIVER", "SENDER", "000000002", "2");
        let output = std::str::from_utf8(&bytes).expect("997 should be valid UTF-8");

        assert!(output.contains("AK5*R~"), "should contain AK5*R (rejected)");
        assert!(output.contains("AK9*R*"), "should contain AK9*R (rejected)");
    }

    #[test]
    fn generate_997_parseable() {
        let report = clean_report();
        let bytes = generate_997(&report, "RECEIVER", "SENDER", "000000002", "2");

        // The generated 997 should be parseable by trame-wire.
        let interchanges = trame_wire::parse_interchanges(&bytes)
            .expect("generated 997 should be parseable");
        assert_eq!(interchanges.len(), 1);
        assert_eq!(interchanges[0].groups.len(), 1);
        assert_eq!(interchanges[0].groups[0].transaction_sets.len(), 1);

        let txn = &interchanges[0].groups[0].transaction_sets[0];
        assert_eq!(txn.st.transaction_set_id, b"997");
    }

    #[test]
    fn generate_997_validates_clean() {
        // Round-trip: validate input -> generate 997 -> parse 997 -> validate 997
        let report = clean_report();
        let bytes = generate_997(&report, "RECEIVER", "SENDER", "000000002", "2");

        let reg = trame_schema::Registry::new();
        let ack_report = crate::validator::validate(&bytes, &reg);
        assert!(
            ack_report.is_valid(),
            "generated 997 should validate cleanly: {:#?}",
            ack_report
        );
    }

    #[test]
    fn generate_997_from_error_validates() {
        // Even a 997 reporting errors should itself be a structurally valid 997.
        let report = error_report();
        let bytes = generate_997(&report, "RECEIVER", "SENDER", "000000003", "3");

        let reg = trame_schema::Registry::new();
        let ack_report = crate::validator::validate(&bytes, &reg);
        assert!(
            ack_report.is_valid(),
            "generated 997 (with rejections) should validate cleanly: {:#?}",
            ack_report
        );
    }

    #[test]
    fn round_trip_validate_generate_validate() {
        // Build a valid 997 input, validate it, generate 997 ack, validate the ack.
        let isa = "ISA*00*          *00*          *ZZ*SENDER         *ZZ*RECEIVER       *210901*1234*U*00401*000000001*0*P*:~";
        let input = format!(
            "{isa}\
             GS*FA*SENDER*RECEIVER*20210901*1234*1*X*005010~\
             ST*997*0001~\
             AK1*HC*000000001~\
             AK9*A*1*1*1~\
             SE*4*0001~\
             GE*1*1~\
             IEA*1*000000001~"
        );

        let reg = trame_schema::Registry::new();

        // Step 1: validate the input.
        let report1 = crate::validator::validate(input.as_bytes(), &reg);
        assert!(report1.is_valid(), "input 997 should be valid: {report1:#?}");

        // Step 2: generate 997 acknowledgment.
        let ack_bytes = generate_997(&report1, "RECEIVER", "SENDER", "000000002", "2");

        // Step 3: parse the generated 997.
        let interchanges = trame_wire::parse_interchanges(&ack_bytes)
            .expect("generated 997 should parse");
        assert_eq!(interchanges.len(), 1);

        // Step 4: validate the generated 997.
        let report2 = crate::validator::validate(&ack_bytes, &reg);
        assert!(
            report2.is_valid(),
            "generated 997 ack should be valid: {report2:#?}"
        );
    }

    #[test]
    fn pad_to_15_works() {
        assert_eq!(pad_to_15("SENDER"), "SENDER         ");
        assert_eq!(pad_to_15("ABCDEFGHIJKLMNOP"), "ABCDEFGHIJKLMNO");
        assert_eq!(pad_to_15("  X  "), "X              ");
    }

    #[test]
    fn pad_control_number_works() {
        assert_eq!(pad_control_number("1"), "000000001");
        assert_eq!(pad_control_number("000000001"), "000000001");
        assert_eq!(pad_control_number("1234567890"), "123456789");
    }

    #[test]
    fn multiple_transactions_in_report() {
        let report = ValidationReport {
            transaction_results: vec![
                ValidationResult {
                    transaction_set_id: "837".into(),
                    control_number: "0001".into(),
                    errors: vec![],
                    segment_count: 10,
                },
                ValidationResult {
                    transaction_set_id: "837".into(),
                    control_number: "0002".into(),
                    errors: vec![ValidationError {
                        kind: ValidationErrorKind::UnexpectedSegment,
                        severity: Severity::Error,
                        message: "bad".into(),
                        segment_index: None,
                        segment_id: None,
                        element_position: None,
                        loop_id: None,
                    }],
                    segment_count: 8,
                },
            ],
            envelope_errors: vec![],
        };

        let bytes = generate_997(&report, "RCV", "SND", "3", "3");
        let output = std::str::from_utf8(&bytes).unwrap();

        // Should have two AK2/AK5 pairs.
        let ak2_count = output.matches("AK2*").count();
        assert_eq!(ak2_count, 2, "should have 2 AK2 segments");

        let ak5_a_count = output.matches("AK5*A~").count();
        let ak5_r_count = output.matches("AK5*R~").count();
        assert_eq!(ak5_a_count, 1, "one accepted");
        assert_eq!(ak5_r_count, 1, "one rejected");

        // AK9 should show R (because not all accepted) with counts 2, 2, 1.
        assert!(output.contains("AK9*R*2*2*1~"), "AK9 should show R*2*2*1, got: {output}");

        // Validate the generated 997.
        let reg = trame_schema::Registry::new();
        let ack_report = crate::validator::validate(&bytes, &reg);
        assert!(
            ack_report.is_valid(),
            "multi-txn 997 should be valid: {ack_report:#?}"
        );
    }
}
