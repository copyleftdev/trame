use trame_generate::{FakeGenerator, InterchangeBuilder};
use trame_validate::{validate, ValidationReport};
use trame_wire::parse_interchanges;

fn registry() -> trame_schema::Registry {
    trame_schema::Registry::new()
}

/// Helper: validate raw X12 bytes and assert envelope validity.
fn assert_envelope_valid(x12: &[u8]) -> ValidationReport {
    let reg = registry();
    let report = validate(x12, &reg);
    for err in &report.envelope_errors {
        eprintln!("envelope error: {err:?}");
    }
    assert!(
        report
            .envelope_errors
            .iter()
            .all(|e| { e.severity < trame_validate::Severity::Error }),
        "envelope errors found: {:?}",
        report.envelope_errors
    );
    report
}

#[test]
fn builder_output_passes_validation() {
    let x12 = InterchangeBuilder::new()
        .sender("ZZ", "SENDER")
        .receiver("ZZ", "RECEIVER")
        .date("260404")
        .time("1200")
        .functional_group("HC", "SENDER", "RECEIVER", "005010X222A1")
        .transaction("837", |tx| {
            tx.segment(
                "BHT",
                &["0019", "00", "12345", "20260404", "1200", "CH"],
            );
        })
        .build();

    assert_envelope_valid(&x12);
}

#[test]
fn fake_997_passes_envelope_validation() {
    let mut maker = FakeGenerator::new(42);
    let doc = maker.fake_997();
    assert_envelope_valid(&doc);
}

#[test]
fn fake_270_passes_envelope_validation() {
    let mut maker = FakeGenerator::new(42);
    let doc = maker.fake_270();
    assert_envelope_valid(&doc);
}

#[test]
fn fake_837p_passes_envelope_validation() {
    let mut maker = FakeGenerator::new(42);
    let doc = maker.fake_837p(3);
    assert_envelope_valid(&doc);
}

#[test]
fn multiple_fakes_all_parseable_and_valid_envelope() {
    let mut maker = FakeGenerator::new(99999);
    for i in 0..20 {
        let doc = maker.fake_any();
        let parsed = parse_interchanges(&doc);
        assert!(
            parsed.is_ok(),
            "fake_any iteration {i} produced unparseable output"
        );
        assert_envelope_valid(&doc);
    }
}

#[test]
fn round_trip_multi_group() {
    let x12 = InterchangeBuilder::new()
        .sender("ZZ", "SENDER")
        .receiver("ZZ", "RECEIVER")
        .date("260101")
        .time("0800")
        .functional_group("HC", "SENDER", "RECEIVER", "005010X222A1")
        .transaction("837", |tx| {
            tx.segment("BHT", &["0019", "00", "A", "20260101", "0800", "CH"]);
            tx.segment("NM1", &["41", "2", "ACME", "", "", "", "", "46", "123"]);
        })
        .transaction("837", |tx| {
            tx.segment("BHT", &["0019", "00", "B", "20260101", "0800", "CH"]);
        })
        .functional_group("FA", "SENDER", "RECEIVER", "005010")
        .transaction("997", |tx| {
            tx.segment("AK1", &["HC", "1"]);
            tx.segment("AK9", &["A", "1", "1", "1"]);
        })
        .build();

    let interchanges = parse_interchanges(&x12).unwrap();
    assert_eq!(interchanges.len(), 1);

    let ic = &interchanges[0];
    assert_eq!(ic.groups.len(), 2);
    assert_eq!(ic.groups[0].transaction_sets.len(), 2);
    assert_eq!(ic.groups[1].transaction_sets.len(), 1);

    // Verify ISA/IEA control number match
    assert_eq!(ic.isa.control_number, ic.iea_control_number);

    // Verify GS/GE control number match for each group
    for group in &ic.groups {
        assert_eq!(group.gs.control_number, group.ge_control_number);
    }

    // Verify ST/SE control number match for each transaction
    for group in &ic.groups {
        for txn in &group.transaction_sets {
            assert_eq!(txn.st.control_number, txn.se_control_number);
        }
    }

    assert_envelope_valid(&x12);
}
