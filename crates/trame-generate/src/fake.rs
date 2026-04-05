//! Fake X12 document generator for testing.
//!
//! Uses `trame_dst::prng::SplitMix64` for deterministic randomness.

use trame_dst::prng::SplitMix64;

use crate::builder::InterchangeBuilder;

// ---------------------------------------------------------------------------
// Name / code data pools
// ---------------------------------------------------------------------------

const FIRST_NAMES: &[&str] = &[
    "JAMES", "MARY", "JOHN", "PATRICIA", "ROBERT", "JENNIFER", "MICHAEL", "LINDA",
    "DAVID", "ELIZABETH", "WILLIAM", "BARBARA", "RICHARD", "SUSAN", "JOSEPH", "JESSICA",
    "THOMAS", "SARAH", "CHARLES", "KAREN",
];

const LAST_NAMES: &[&str] = &[
    "SMITH", "JOHNSON", "WILLIAMS", "BROWN", "JONES", "GARCIA", "MILLER", "DAVIS",
    "RODRIGUEZ", "MARTINEZ", "HERNANDEZ", "LOPEZ", "GONZALEZ", "WILSON", "ANDERSON",
    "THOMAS", "TAYLOR", "MOORE", "JACKSON", "MARTIN",
];

const ORG_NAMES: &[&str] = &[
    "ACME HEALTH SERVICES",
    "SUNRISE MEDICAL GROUP",
    "PREMIER HEALTHCARE",
    "NATIONAL HEALTH INC",
    "PACIFIC CARE SYSTEMS",
    "MIDWEST MEDICAL ASSOC",
    "COASTAL HEALTH PLAN",
    "METRO HEALTH NETWORK",
];

const CPT_CODES: &[&str] = &[
    "99213", "99214", "99215", "99203", "99204", "99205", "99211", "99212",
    "99201", "99202", "99231", "99232", "99233", "99281", "99282", "99283",
];

const ICD10_CODES: &[&str] = &[
    "J06.9", "M54.5", "E11.9", "I10", "J18.9", "K21.0", "N39.0", "R10.9",
    "Z00.00", "Z23", "F32.9", "G43.909", "J45.20", "M79.3", "R05.9", "Z12.31",
];

const PAYER_NAMES: &[&str] = &[
    "BLUE CROSS BLUE SHIELD",
    "AETNA",
    "CIGNA",
    "UNITED HEALTHCARE",
    "HUMANA",
    "KAISER PERMANENTE",
    "ANTHEM",
    "CENTENE",
];

const PLACE_OF_SERVICE: &[&str] = &["11", "21", "22", "23", "24", "31", "32", "81"];

// ---------------------------------------------------------------------------
// FakeGenerator
// ---------------------------------------------------------------------------

/// Generates realistic fake X12 documents for testing.
///
/// Uses a deterministic PRNG (`SplitMix64`) so two generators created with
/// the same seed produce identical output.
pub struct FakeGenerator {
    rng: SplitMix64,
}

impl FakeGenerator {
    /// Create a new generator from the given seed.
    pub fn new(seed: u64) -> Self {
        Self {
            rng: SplitMix64::new(seed),
        }
    }

    /// Generate a fake 997 Functional Acknowledgment.
    pub fn fake_997(&mut self) -> Vec<u8> {
        let sender = self.random_org();
        let receiver = self.random_org();
        let ack_code = self.rng.choose(&["A", "E", "R"]).to_string();
        let orig_control = self.random_digits(9);

        InterchangeBuilder::new()
            .sender("ZZ", &sender)
            .receiver("ZZ", &receiver)
            .date(&self.random_date_yymmdd())
            .time(&self.random_time())
            .functional_group("FA", &sender, &receiver, "005010")
            .transaction("997", |tx| {
                tx.segment("AK1", &["HC", &orig_control]);
                tx.segment("AK9", &[&ack_code, "1", "1", "1"]);
            })
            .build()
    }

    /// Generate a fake 270 Eligibility Inquiry.
    pub fn fake_270(&mut self) -> Vec<u8> {
        let sender = self.random_org();
        let receiver = self.random_org();
        let payer = self.rng.choose(PAYER_NAMES).to_string();
        let payer_id = self.random_digits(9);
        let provider_last = self.rng.choose(LAST_NAMES).to_string();
        let provider_first = self.rng.choose(FIRST_NAMES).to_string();
        let provider_npi = self.random_npi();
        let member_last = self.rng.choose(LAST_NAMES).to_string();
        let member_first = self.rng.choose(FIRST_NAMES).to_string();
        let member_id = self.random_member_id();
        let date = self.random_date_yymmdd();
        let time = self.random_time();
        let ref_id = self.random_digits(8);
        let svc_date = self.random_date_ccyymmdd();

        InterchangeBuilder::new()
            .sender("ZZ", &sender)
            .receiver("ZZ", &receiver)
            .date(&date)
            .time(&time)
            .functional_group("HS", &sender, &receiver, "005010X279A1")
            .transaction("270", |tx| {
                tx.segment(
                    "BHT",
                    &["0019", "00", &ref_id, &svc_date, &time, "00"],
                );
                tx.segment("HL", &["1", "", "20", "1"]);
                tx.segment(
                    "NM1",
                    &["PR", "2", &payer, "", "", "", "", "PI", &payer_id],
                );
                tx.segment("HL", &["2", "1", "21", "1"]);
                tx.segment(
                    "NM1",
                    &[
                        "1P",
                        "1",
                        &provider_last,
                        &provider_first,
                        "",
                        "",
                        "",
                        "XX",
                        &provider_npi,
                    ],
                );
                tx.segment("HL", &["3", "2", "22", "0"]);
                tx.segment(
                    "NM1",
                    &[
                        "IL",
                        "1",
                        &member_last,
                        &member_first,
                        "",
                        "",
                        "",
                        "MI",
                        &member_id,
                    ],
                );
                tx.segment("DTP", &["291", "D8", &svc_date]);
                tx.segment("EQ", &["30"]);
            })
            .build()
    }

    /// Generate a fake 837P Professional Claim with the given number of
    /// service lines.
    #[allow(clippy::too_many_lines)]
    pub fn fake_837p(&mut self, service_lines: usize) -> Vec<u8> {
        let sender = self.random_org();
        let receiver = self.random_org();
        let payer = self.rng.choose(PAYER_NAMES).to_string();
        let payer_id = self.random_digits(9);
        let date = self.random_date_yymmdd();
        let time = self.random_time();
        let ref_id = self.random_digits(10);
        let svc_date = self.random_date_ccyymmdd();

        // Provider
        let billing_org = self.random_org();
        let billing_npi = self.random_npi();
        let rendering_last = self.rng.choose(LAST_NAMES).to_string();
        let rendering_first = self.rng.choose(FIRST_NAMES).to_string();
        let rendering_npi = self.random_npi();

        // Patient / subscriber
        let sub_last = self.rng.choose(LAST_NAMES).to_string();
        let sub_first = self.rng.choose(FIRST_NAMES).to_string();
        let member_id = self.random_member_id();

        // Claim
        let claim_id = self.random_digits(12);
        let total_amount = self.random_dollar_amount();
        let pos = self.rng.choose(PLACE_OF_SERVICE).to_string();
        let diag = self.rng.choose(ICD10_CODES).to_string();
        let ein = self.random_digits(9);

        // Pre-generate service line data
        let lines: Vec<(String, String, String)> = (0..service_lines.max(1))
            .map(|_| {
                let cpt = self.rng.choose(CPT_CODES).to_string();
                let amt = self.random_dollar_amount();
                let units = self.rng.range(1, 4).to_string();
                (cpt, amt, units)
            })
            .collect();

        InterchangeBuilder::new()
            .sender("ZZ", &sender)
            .receiver("ZZ", &receiver)
            .date(&date)
            .time(&time)
            .functional_group("HC", &sender, &receiver, "005010X222A1")
            .transaction("837", |tx| {
                tx.segment(
                    "BHT",
                    &["0019", "00", &ref_id, &svc_date, &time, "CH"],
                );

                // Submitter
                tx.segment(
                    "NM1",
                    &["41", "2", &sender, "", "", "", "", "46", &billing_npi],
                );
                tx.segment("PER", &["IC", &sender, "TE", "5551234567"]);

                // Receiver
                tx.segment(
                    "NM1",
                    &["40", "2", &receiver, "", "", "", "", "46", &payer_id],
                );

                // Billing provider HL
                tx.segment("HL", &["1", "", "20", "1"]);
                tx.segment(
                    "NM1",
                    &[
                        "85",
                        "2",
                        &billing_org,
                        "",
                        "",
                        "",
                        "",
                        "XX",
                        &billing_npi,
                    ],
                );
                tx.segment("N3", &["123 MAIN ST"]);
                tx.segment("N4", &["ANYTOWN", "CA", "90210"]);
                tx.segment("REF", &["EI", &ein]);

                // Subscriber HL
                tx.segment("HL", &["2", "1", "22", "0"]);
                tx.segment("SBR", &["P", "18", "", "", "", "", "", "", &payer_id]);
                tx.segment(
                    "NM1",
                    &[
                        "IL",
                        "1",
                        &sub_last,
                        &sub_first,
                        "",
                        "",
                        "",
                        "MI",
                        &member_id,
                    ],
                );
                tx.segment("N3", &["456 OAK AVE"]);
                tx.segment("N4", &["SOMEWHERE", "TX", "75001"]);
                tx.segment("DMG", &["D8", "19800101", "M"]);

                // Payer
                tx.segment(
                    "NM1",
                    &["PR", "2", &payer, "", "", "", "", "PI", &payer_id],
                );

                // Claim
                let freq = format!("{pos}:B:1");
                tx.segment(
                    "CLM",
                    &[&claim_id, &total_amount, "", "", &freq, "Y", "A", "Y", "I"],
                );
                tx.segment("HI", &[&format!("ABK:{diag}")]);

                // Rendering provider
                tx.segment(
                    "NM1",
                    &[
                        "82",
                        "1",
                        &rendering_last,
                        &rendering_first,
                        "",
                        "",
                        "",
                        "XX",
                        &rendering_npi,
                    ],
                );

                // Service lines
                for (cpt, amt, units) in &lines {
                    let composite = format!("HC:{cpt}");
                    tx.segment("SV1", &[&composite, amt, "UN", units, "", "", "1"]);
                    tx.segment("DTP", &["472", "D8", &svc_date]);
                }
            })
            .build()
    }

    /// Generate a random transaction set (picks type randomly).
    pub fn fake_any(&mut self) -> Vec<u8> {
        let choice = self.rng.range(0, 2);
        match choice {
            0 => self.fake_997(),
            1 => self.fake_270(),
            _ => {
                #[allow(clippy::cast_possible_truncation)]
                let lines = self.rng.range(1, 5) as usize;
                self.fake_837p(lines)
            }
        }
    }

    // -----------------------------------------------------------------------
    // Helper methods
    // -----------------------------------------------------------------------

    fn random_org(&mut self) -> String {
        self.rng.choose(ORG_NAMES).to_string()
    }

    #[allow(clippy::cast_possible_truncation)]
    fn random_digits(&mut self, count: usize) -> String {
        let mut s = String::with_capacity(count);
        for _ in 0..count {
            let d = (self.rng.next_u64() % 10) as u8;
            s.push((b'0' + d) as char);
        }
        s
    }

    /// Generate a 10-digit NPI that passes the Luhn check.
    fn random_npi(&mut self) -> String {
        let base_digits: Vec<u8> = (0..9)
            .map(|_| {
                #[allow(clippy::cast_possible_truncation)]
                let d = (self.rng.next_u64() % 10) as u8;
                d
            })
            .collect();

        // Build the 14-digit number for Luhn: "80840" + 9 digits + placeholder
        let mut luhn_digits: Vec<u8> = vec![8, 0, 8, 4, 0];
        luhn_digits.extend_from_slice(&base_digits);
        luhn_digits.push(0); // placeholder for check digit

        let check = luhn_check_digit(&luhn_digits);
        let mut npi = String::with_capacity(10);
        for &d in &base_digits {
            npi.push((b'0' + d) as char);
        }
        npi.push((b'0' + check) as char);
        npi
    }

    fn random_member_id(&mut self) -> String {
        let prefix = self.rng.choose(&["MBR", "SUB", "ID", "MEM"]);
        let digits = self.random_digits(8);
        format!("{prefix}{digits}")
    }

    fn random_date_yymmdd(&mut self) -> String {
        let year = self.rng.range(20, 26);
        let month = self.rng.range(1, 12);
        let day = self.rng.range(1, 28);
        format!("{year:02}{month:02}{day:02}")
    }

    fn random_date_ccyymmdd(&mut self) -> String {
        let year = self.rng.range(2020, 2026);
        let month = self.rng.range(1, 12);
        let day = self.rng.range(1, 28);
        format!("{year}{month:02}{day:02}")
    }

    fn random_time(&mut self) -> String {
        let hour = self.rng.range(0, 23);
        let minute = self.rng.range(0, 59);
        format!("{hour:02}{minute:02}")
    }

    fn random_dollar_amount(&mut self) -> String {
        let dollars = self.rng.range(25, 5000);
        let cents = self.rng.range(0, 99);
        format!("{dollars}.{cents:02}")
    }
}

/// Compute the Luhn check digit for a number represented as a vector of
/// single digits. The last element is treated as the check-digit placeholder.
fn luhn_check_digit(digits: &[u8]) -> u8 {
    let len = digits.len();
    let mut sum: u32 = 0;

    for (i, &d) in digits[..len - 1].iter().rev().enumerate() {
        let mut val = u32::from(d);
        if i % 2 == 0 {
            val *= 2;
            if val > 9 {
                val -= 9;
            }
        }
        sum += val;
    }

    let remainder = sum % 10;
    if remainder == 0 {
        0
    } else {
        #[allow(clippy::cast_possible_truncation)]
        let check = (10 - remainder) as u8;
        check
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use trame_wire::parse_interchanges;

    #[test]
    fn fake_997_is_parseable() {
        let mut maker = FakeGenerator::new(42);
        let doc = maker.fake_997();
        let interchanges = parse_interchanges(&doc).unwrap();
        assert_eq!(interchanges.len(), 1);
        assert_eq!(
            interchanges[0].groups[0].transaction_sets[0]
                .st
                .transaction_set_id,
            b"997"
        );
    }

    #[test]
    fn fake_270_is_parseable() {
        let mut maker = FakeGenerator::new(42);
        let doc = maker.fake_270();
        let interchanges = parse_interchanges(&doc).unwrap();
        assert_eq!(interchanges.len(), 1);
        assert_eq!(
            interchanges[0].groups[0].transaction_sets[0]
                .st
                .transaction_set_id,
            b"270"
        );
    }

    #[test]
    fn fake_837p_is_parseable() {
        let mut maker = FakeGenerator::new(42);
        let doc = maker.fake_837p(3);
        let interchanges = parse_interchanges(&doc).unwrap();
        assert_eq!(interchanges.len(), 1);
        assert_eq!(
            interchanges[0].groups[0].transaction_sets[0]
                .st
                .transaction_set_id,
            b"837"
        );
    }

    #[test]
    fn fake_any_is_parseable() {
        let mut maker = FakeGenerator::new(42);
        for _ in 0..10 {
            let doc = maker.fake_any();
            let result = parse_interchanges(&doc);
            assert!(result.is_ok(), "fake_any produced unparseable output");
        }
    }

    #[test]
    fn deterministic_output() {
        let mut maker1 = FakeGenerator::new(12345);
        let mut maker2 = FakeGenerator::new(12345);

        assert_eq!(maker1.fake_997(), maker2.fake_997());
        assert_eq!(maker1.fake_270(), maker2.fake_270());
        assert_eq!(maker1.fake_837p(2), maker2.fake_837p(2));
    }

    #[test]
    fn different_seeds_different_output() {
        let mut maker1 = FakeGenerator::new(1);
        let mut maker2 = FakeGenerator::new(2);

        assert_ne!(maker1.fake_997(), maker2.fake_997());
    }

    #[test]
    fn npi_passes_luhn() {
        let mut maker = FakeGenerator::new(42);
        for _ in 0..100 {
            let npi = maker.random_npi();
            assert_eq!(npi.len(), 10, "NPI should be 10 digits");
            assert!(
                npi.chars().all(|c| c.is_ascii_digit()),
                "NPI should be all digits"
            );

            // Verify Luhn check with 80840 prefix
            let mut digits: Vec<u8> = vec![8, 0, 8, 4, 0];
            for c in npi.chars() {
                digits.push(c as u8 - b'0');
            }
            assert!(verify_luhn(&digits), "NPI {npi} failed Luhn check");
        }
    }

    /// Verify a Luhn checksum.
    fn verify_luhn(digits: &[u8]) -> bool {
        let mut sum: u32 = 0;
        for (i, &d) in digits.iter().rev().enumerate() {
            let mut val = u32::from(d);
            if i % 2 == 1 {
                val *= 2;
                if val > 9 {
                    val -= 9;
                }
            }
            sum += val;
        }
        sum % 10 == 0
    }

    #[test]
    fn fake_837p_service_lines_count() {
        let mut maker = FakeGenerator::new(42);
        let doc = maker.fake_837p(5);
        let interchanges = parse_interchanges(&doc).unwrap();
        let txn = &interchanges[0].groups[0].transaction_sets[0];

        let sv1_count = txn
            .segments
            .iter()
            .filter(|seg| seg.id() == b"SV1")
            .count();
        assert_eq!(sv1_count, 5);
    }
}
