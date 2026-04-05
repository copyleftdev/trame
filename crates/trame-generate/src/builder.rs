//! Fluent builder APIs for constructing X12 documents.

use crate::envelope::ControlNumbers;
use trame_wire::Delimiters;

// ---------------------------------------------------------------------------
// TransactionBuilder
// ---------------------------------------------------------------------------

/// Builder for individual transaction sets.
pub struct TransactionBuilder {
    segments: Vec<(String, Vec<String>)>,
}

impl TransactionBuilder {
    /// Create a new empty transaction builder.
    fn new() -> Self {
        Self {
            segments: Vec::new(),
        }
    }

    /// Add a segment with the given ID and elements.
    pub fn segment(&mut self, id: &str, elements: &[&str]) -> &mut Self {
        self.segments.push((
            id.to_string(),
            elements.iter().map(|e| (*e).to_string()).collect(),
        ));
        self
    }

    /// Add multiple segments at once from raw slices.
    pub fn segments_raw(&mut self, raw_segments: &[(&str, &[&str])]) -> &mut Self {
        for &(id, elems) in raw_segments {
            self.segment(id, elems);
        }
        self
    }

    /// Return the accumulated segments.
    fn into_segments(self) -> Vec<(String, Vec<String>)> {
        self.segments
    }
}

impl Default for TransactionBuilder {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// FunctionalGroupBuilder (internal data holder)
// ---------------------------------------------------------------------------

/// A single segment: (`segment_id`, `element_values`).
type SegmentData = (String, Vec<String>);

/// Internal data holder for a functional group being built.
struct FunctionalGroupData {
    functional_id: String,
    sender: String,
    receiver: String,
    version: String,
    transactions: Vec<(String, Vec<SegmentData>)>,
}

// ---------------------------------------------------------------------------
// InterchangeBuilder
// ---------------------------------------------------------------------------

/// Builder for a complete X12 interchange (ISA...IEA).
pub struct InterchangeBuilder {
    sender_qualifier: String,
    sender_id: String,
    receiver_qualifier: String,
    receiver_id: String,
    auth_qualifier: String,
    auth_info: String,
    security_qualifier: String,
    security_info: String,
    date: String,
    time: String,
    version: String,
    usage: String,
    delimiters: Delimiters,
    groups: Vec<FunctionalGroupData>,
    control_numbers: ControlNumbers,
}

#[allow(clippy::return_self_not_must_use)]
impl InterchangeBuilder {
    /// Create a new interchange builder with default settings.
    pub fn new() -> Self {
        Self {
            sender_qualifier: String::new(),
            sender_id: String::new(),
            receiver_qualifier: String::new(),
            receiver_id: String::new(),
            auth_qualifier: "00".to_string(),
            auth_info: "          ".to_string(),
            security_qualifier: "00".to_string(),
            security_info: "          ".to_string(),
            date: String::new(),
            time: String::new(),
            version: "00501".to_string(),
            usage: "P".to_string(),
            delimiters: Delimiters::default(),
            groups: Vec::new(),
            control_numbers: ControlNumbers::new(),
        }
    }

    /// Set the sender qualifier (ISA05) and ID (ISA06).
    pub fn sender(mut self, qualifier: &str, id: &str) -> Self {
        self.sender_qualifier = qualifier.to_string();
        self.sender_id = id.to_string();
        self
    }

    /// Set the receiver qualifier (ISA07) and ID (ISA08).
    pub fn receiver(mut self, qualifier: &str, id: &str) -> Self {
        self.receiver_qualifier = qualifier.to_string();
        self.receiver_id = id.to_string();
        self
    }

    /// Set the interchange date (ISA09, YYMMDD).
    pub fn date(mut self, date: &str) -> Self {
        self.date = date.to_string();
        self
    }

    /// Set the interchange time (ISA10, HHMM).
    pub fn time(mut self, time: &str) -> Self {
        self.time = time.to_string();
        self
    }

    /// Set the interchange control version (ISA12, e.g., "00501").
    pub fn version(mut self, v: &str) -> Self {
        self.version = v.to_string();
        self
    }

    /// Set the usage indicator (ISA15): "P" for production, "T" for test.
    pub fn usage_indicator(mut self, u: &str) -> Self {
        self.usage = u.to_string();
        self
    }

    /// Set custom delimiters.
    pub fn delimiters(mut self, d: Delimiters) -> Self {
        self.delimiters = d;
        self
    }

    /// Set custom control numbers.
    pub fn controls(mut self, c: ControlNumbers) -> Self {
        self.control_numbers = c;
        self
    }

    /// Start a new functional group. Returns a [`FunctionalGroupBuilder`] handle
    /// for adding transaction sets.
    pub fn functional_group(
        self,
        functional_id: &str,
        sender: &str,
        receiver: &str,
        version: &str,
    ) -> FunctionalGroupBuilder {
        FunctionalGroupBuilder {
            parent: self,
            data: FunctionalGroupData {
                functional_id: functional_id.to_string(),
                sender: sender.to_string(),
                receiver: receiver.to_string(),
                version: version.to_string(),
                transactions: Vec::new(),
            },
        }
    }

    /// Build the interchange and return raw X12 bytes.
    pub fn build(mut self) -> Vec<u8> {
        let d = self.delimiters;
        let mut out = Vec::new();

        let isa_control = self.control_numbers.next_isa();

        // ISA date/time: use placeholders if not set
        let isa_date = if self.date.is_empty() {
            "000000"
        } else {
            &self.date
        };
        let isa_time = if self.time.is_empty() {
            "0000"
        } else {
            &self.time
        };

        // ISA11 — repetition separator or "U" for older versions
        let rep_sep = match self.delimiters.repetition {
            Some(b) => String::from(b as char),
            None => "U".to_string(),
        };

        // Component separator as string for ISA16
        let component_sep = String::from(self.delimiters.sub_element as char);

        write_seg(
            &mut out,
            d,
            "ISA",
            &[
                &self.auth_qualifier,
                &self.auth_info,
                &self.security_qualifier,
                &self.security_info,
                &pad(&self.sender_qualifier, 2),
                &pad(&self.sender_id, 15),
                &pad(&self.receiver_qualifier, 2),
                &pad(&self.receiver_id, 15),
                isa_date,
                isa_time,
                &rep_sep,
                &self.version,
                &isa_control,
                "0",
                &self.usage,
                &component_sep,
            ],
        );

        let num_groups = self.groups.len();

        for fg in &self.groups {
            let gs_control = self.control_numbers.next_gs();

            // GS date: CCYYMMDD. If ISA date is YYMMDD, prefix "20".
            let gs_date = if self.date.is_empty() {
                "00000000".to_string()
            } else if self.date.len() == 6 {
                format!("20{}", &self.date)
            } else {
                self.date.clone()
            };
            let gs_time = if self.time.is_empty() {
                "0000"
            } else {
                &self.time
            };

            write_seg(
                &mut out,
                d,
                "GS",
                &[
                    &fg.functional_id,
                    &fg.sender,
                    &fg.receiver,
                    &gs_date,
                    gs_time,
                    &gs_control,
                    "X",
                    &fg.version,
                ],
            );

            let num_txns = fg.transactions.len();

            for (ts_id, segments) in &fg.transactions {
                let st_control = self.control_numbers.next_st();
                write_seg(&mut out, d, "ST", &[ts_id, &st_control]);

                for (seg_id, elements) in segments {
                    let elem_refs: Vec<&str> = elements.iter().map(String::as_str).collect();
                    write_seg(&mut out, d, seg_id, &elem_refs);
                }

                let se_count = (segments.len() + 2).to_string();
                write_seg(&mut out, d, "SE", &[&se_count, &st_control]);
            }

            write_seg(
                &mut out,
                d,
                "GE",
                &[&num_txns.to_string(), &gs_control],
            );
        }

        write_seg(
            &mut out,
            d,
            "IEA",
            &[&num_groups.to_string(), &isa_control],
        );
        out
    }
}

impl Default for InterchangeBuilder {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// FunctionalGroupBuilder
// ---------------------------------------------------------------------------

/// Builder for a functional group (GS...GE) within an interchange.
///
/// Created via [`InterchangeBuilder::functional_group`]. Allows adding
/// transaction sets, then either starting another group or building the
/// final interchange.
pub struct FunctionalGroupBuilder {
    parent: InterchangeBuilder,
    data: FunctionalGroupData,
}

#[allow(clippy::return_self_not_must_use)]
impl FunctionalGroupBuilder {
    /// Add a transaction set to this group.
    pub fn transaction<F>(mut self, ts_id: &str, builder_fn: F) -> Self
    where
        F: FnOnce(&mut TransactionBuilder),
    {
        let mut tx = TransactionBuilder::new();
        builder_fn(&mut tx);
        self.data
            .transactions
            .push((ts_id.to_string(), tx.into_segments()));
        self
    }

    /// Close this functional group and start a new one in the same interchange.
    pub fn functional_group(
        self,
        functional_id: &str,
        sender: &str,
        receiver: &str,
        version: &str,
    ) -> FunctionalGroupBuilder {
        let parent = self.finish_group();
        parent.functional_group(functional_id, sender, receiver, version)
    }

    /// Finish building and return the raw X12 bytes.
    pub fn build(self) -> Vec<u8> {
        let parent = self.finish_group();
        parent.build()
    }

    /// Finalize this group and return the parent builder.
    fn finish_group(self) -> InterchangeBuilder {
        let mut parent = self.parent;
        parent.groups.push(self.data);
        parent
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn write_seg(out: &mut Vec<u8>, d: Delimiters, id: &str, elements: &[&str]) {
    out.extend_from_slice(id.as_bytes());
    for elem in elements {
        out.push(d.element);
        out.extend_from_slice(elem.as_bytes());
    }
    out.push(d.segment);
}

fn pad(s: &str, width: usize) -> String {
    if s.len() >= width {
        s[..width].to_string()
    } else {
        format!("{s:<width$}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use trame_wire::parse_interchanges;

    #[test]
    fn build_minimal_interchange() {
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

        let interchanges = parse_interchanges(&x12).unwrap();
        assert_eq!(interchanges.len(), 1);

        let ic = &interchanges[0];
        assert_eq!(ic.isa.sender_qualifier, b"ZZ");
        assert_eq!(ic.isa.usage_indicator, b"P");
        assert_eq!(ic.groups.len(), 1);
        assert_eq!(ic.groups[0].transaction_sets.len(), 1);
        assert_eq!(
            ic.groups[0].transaction_sets[0].st.transaction_set_id,
            b"837"
        );
    }

    #[test]
    fn isa_fields_padded_correctly() {
        let x12 = InterchangeBuilder::new()
            .sender("ZZ", "A")
            .receiver("01", "B")
            .functional_group("HP", "A", "B", "005010")
            .transaction("270", |_tx| {})
            .build();

        let interchanges = parse_interchanges(&x12).unwrap();
        let isa = &interchanges[0].isa;

        assert_eq!(isa.sender_id.len(), 15);
        assert_eq!(isa.sender_id, b"A              ");
        assert_eq!(isa.receiver_id.len(), 15);
        assert_eq!(isa.receiver_id, b"B              ");
    }

    #[test]
    fn control_numbers_auto_increment() {
        let x12 = InterchangeBuilder::new()
            .sender("ZZ", "S")
            .receiver("ZZ", "R")
            .functional_group("HC", "S", "R", "005010")
            .transaction("837", |tx| {
                tx.segment("BHT", &["0019"]);
            })
            .transaction("837", |tx| {
                tx.segment("BHT", &["0019"]);
            })
            .build();

        let interchanges = parse_interchanges(&x12).unwrap();
        let ic = &interchanges[0];

        assert_eq!(ic.isa.control_number, b"000000001");

        let txns = &ic.groups[0].transaction_sets;
        assert_eq!(txns.len(), 2);
        assert_eq!(txns[0].st.control_number, b"0001");
        assert_eq!(txns[1].st.control_number, b"0002");
        assert_eq!(txns[0].se_control_number, b"0001");
        assert_eq!(txns[1].se_control_number, b"0002");
    }

    #[test]
    fn multi_group_interchange() {
        let x12 = InterchangeBuilder::new()
            .sender("ZZ", "SENDER")
            .receiver("ZZ", "RECEIVER")
            .functional_group("HC", "SENDER", "RECEIVER", "005010X222A1")
            .transaction("837", |tx| {
                tx.segment("BHT", &["0019", "00"]);
            })
            .functional_group("FA", "SENDER", "RECEIVER", "005010")
            .transaction("997", |tx| {
                tx.segment("AK1", &["HC", "000000001"]);
                tx.segment("AK9", &["A", "1", "1", "1"]);
            })
            .build();

        let interchanges = parse_interchanges(&x12).unwrap();
        let ic = &interchanges[0];

        assert_eq!(ic.groups.len(), 2);
        assert_eq!(ic.groups[0].gs.functional_id, b"HC");
        assert_eq!(ic.groups[1].gs.functional_id, b"FA");
        assert_eq!(ic.iea_group_count, b"2");
        assert_eq!(ic.groups[0].gs.control_number, b"1");
        assert_eq!(ic.groups[1].gs.control_number, b"2");
        assert_eq!(ic.groups[0].ge_control_number, b"1");
        assert_eq!(ic.groups[1].ge_control_number, b"2");
        assert_eq!(ic.groups[0].ge_tx_count, b"1");
        assert_eq!(ic.groups[1].ge_tx_count, b"1");
    }

    #[test]
    fn segment_count_correct() {
        let x12 = InterchangeBuilder::new()
            .sender("ZZ", "S")
            .receiver("ZZ", "R")
            .functional_group("HC", "S", "R", "005010")
            .transaction("837", |tx| {
                tx.segment("BHT", &["0019", "00", "12345"]);
                tx.segment("NM1", &["41", "2", "ACME"]);
                tx.segment("CLM", &["PAT1", "500"]);
            })
            .build();

        let interchanges = parse_interchanges(&x12).unwrap();
        let txn = &interchanges[0].groups[0].transaction_sets[0];
        assert_eq!(txn.se_segment_count, b"5");
    }

    #[test]
    fn date_placeholders_when_not_set() {
        let x12 = InterchangeBuilder::new()
            .sender("ZZ", "S")
            .receiver("ZZ", "R")
            .functional_group("HC", "S", "R", "005010")
            .transaction("837", |_tx| {})
            .build();

        let interchanges = parse_interchanges(&x12).unwrap();
        let isa = &interchanges[0].isa;
        assert_eq!(isa.date, b"000000");
        assert_eq!(isa.time, b"0000");
    }

    #[test]
    fn usage_indicator_test_mode() {
        let x12 = InterchangeBuilder::new()
            .sender("ZZ", "S")
            .receiver("ZZ", "R")
            .usage_indicator("T")
            .functional_group("HC", "S", "R", "005010")
            .transaction("837", |_tx| {})
            .build();

        let interchanges = parse_interchanges(&x12).unwrap();
        assert_eq!(interchanges[0].isa.usage_indicator, b"T");
    }

    #[test]
    fn custom_control_numbers() {
        let x12 = InterchangeBuilder::new()
            .sender("ZZ", "S")
            .receiver("ZZ", "R")
            .controls(ControlNumbers::starting_at(100, 50, 10))
            .functional_group("HC", "S", "R", "005010")
            .transaction("837", |_tx| {})
            .build();

        let interchanges = parse_interchanges(&x12).unwrap();
        let ic = &interchanges[0];
        assert_eq!(ic.isa.control_number, b"000000100");
        assert_eq!(ic.groups[0].gs.control_number, b"50");
        assert_eq!(
            ic.groups[0].transaction_sets[0].st.control_number,
            b"0010"
        );
    }

    #[test]
    fn segments_raw_helper() {
        let x12 = InterchangeBuilder::new()
            .sender("ZZ", "S")
            .receiver("ZZ", "R")
            .functional_group("HC", "S", "R", "005010")
            .transaction("837", |tx| {
                tx.segments_raw(&[
                    ("BHT", &["0019", "00", "12345"][..]),
                    ("NM1", &["41", "2", "ACME"][..]),
                ]);
            })
            .build();

        let interchanges = parse_interchanges(&x12).unwrap();
        let txn = &interchanges[0].groups[0].transaction_sets[0];
        assert_eq!(txn.segments.len(), 2);
        assert_eq!(txn.segments[0].id(), b"BHT");
        assert_eq!(txn.segments[1].id(), b"NM1");
    }

    #[test]
    fn round_trip_build_parse_verify() {
        let x12 = InterchangeBuilder::new()
            .sender("ZZ", "TESTSENDER")
            .receiver("ZZ", "TESTRECEIVER")
            .date("260404")
            .time("1530")
            .version("00501")
            .usage_indicator("T")
            .functional_group("HC", "TESTSENDER", "TESTRECEIVER", "005010X222A1")
            .transaction("837", |tx| {
                tx.segment(
                    "BHT",
                    &["0019", "00", "REF001", "20260404", "1530", "CH"],
                );
                tx.segment(
                    "NM1",
                    &["41", "2", "ACME HEALTH", "", "", "", "", "46", "123456789"],
                );
            })
            .build();

        let interchanges = parse_interchanges(&x12).unwrap();
        assert_eq!(interchanges.len(), 1);

        let ic = &interchanges[0];
        assert_eq!(ic.isa.version, b"00501");
        assert_eq!(ic.isa.usage_indicator, b"T");
        assert_eq!(ic.isa.date, b"260404");
        assert_eq!(ic.isa.time, b"1530");

        let txn = &ic.groups[0].transaction_sets[0];
        assert_eq!(txn.segments.len(), 2);
        assert_eq!(txn.segments[0].element_str(1), Some("0019"));
        assert_eq!(txn.segments[1].element_str(1), Some("41"));
        assert_eq!(txn.segments[1].element_str(3), Some("ACME HEALTH"));
    }

    #[test]
    fn multiple_transactions_in_one_group() {
        let x12 = InterchangeBuilder::new()
            .sender("ZZ", "S")
            .receiver("ZZ", "R")
            .functional_group("HC", "S", "R", "005010")
            .transaction("837", |tx| {
                tx.segment("BHT", &["0019"]);
            })
            .transaction("837", |tx| {
                tx.segment("BHT", &["0019"]);
            })
            .transaction("837", |tx| {
                tx.segment("BHT", &["0019"]);
            })
            .build();

        let interchanges = parse_interchanges(&x12).unwrap();
        let group = &interchanges[0].groups[0];
        assert_eq!(group.transaction_sets.len(), 3);
        assert_eq!(group.ge_tx_count, b"3");
    }
}
