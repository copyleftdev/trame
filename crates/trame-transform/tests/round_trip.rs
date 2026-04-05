//! Integration tests for X12 ↔ JSON round-trip fidelity.

use trame_dst::prng::SplitMix64;
use trame_transform::{json_to_x12, x12_to_json};

/// Build a random but valid X12 interchange from a PRNG.
///
/// The generated document has:
/// - 1 interchange with random sender/receiver IDs
/// - 1-3 functional groups, each with 1-3 transaction sets
/// - Each transaction set has 1-5 body segments with random elements
#[allow(clippy::too_many_lines)]
fn generate_random_x12(rng: &mut SplitMix64) -> Vec<u8> {
    let mut out = Vec::new();
    let elem_sep = b'*';
    let seg_term = b'~';

    // Random padded IDs
    let sender_id = random_padded_id(rng, 15);
    let receiver_id = random_padded_id(rng, 15);
    let isa_control = format!("{:09}", rng.range(1, 999_999_999));

    // ISA
    write_seg(
        &mut out,
        elem_sep,
        seg_term,
        "ISA",
        &[
            "00",
            "          ",
            "00",
            "          ",
            "ZZ",
            &sender_id,
            "ZZ",
            &receiver_id,
            "210901",
            "1234",
            "U",
            "00401",
            &isa_control,
            "0",
            "P",
            ":",
        ],
    );

    #[allow(clippy::cast_possible_truncation)]
    let num_groups = rng.range(1, 3) as usize;
    let func_ids = ["HP", "HC", "FA"];

    for gi in 0..num_groups {
        let gs_control = format!("{}", gi + 1);
        let func_id = func_ids[gi % func_ids.len()];
        let gs_version = random_version(rng);

        write_seg(
            &mut out,
            elem_sep,
            seg_term,
            "GS",
            &[
                func_id,
                sender_id.trim(),
                receiver_id.trim(),
                "20210901",
                "1234",
                &gs_control,
                "X",
                &gs_version,
            ],
        );

        #[allow(clippy::cast_possible_truncation)]
        let num_txns = rng.range(1, 3) as usize;

        for ti in 0..num_txns {
            let st_control = format!("{:04}", ti + 1);
            let tx_id = *rng.choose(&["837", "835", "270", "271", "999"]);

            write_seg(
                &mut out,
                elem_sep,
                seg_term,
                "ST",
                &[tx_id, &st_control],
            );

            #[allow(clippy::cast_possible_truncation)]
            let num_segs = rng.range(1, 5) as usize;
            let seg_ids = ["BHT", "CLM", "NM1", "SV1", "DTP", "REF", "DMG"];

            for _ in 0..num_segs {
                let seg_id = *rng.choose(&seg_ids);
                let num_elems = rng.range(1, 6);
                let mut elems: Vec<String> = Vec::new();
                for _ in 0..num_elems {
                    elems.push(random_element(rng));
                }
                let elem_refs: Vec<&str> = elems.iter().map(String::as_str).collect();
                write_seg(&mut out, elem_sep, seg_term, seg_id, &elem_refs);
            }

            // SE: count = ST + body segments + SE
            let se_count = format!("{}", num_segs + 2);
            write_seg(
                &mut out,
                elem_sep,
                seg_term,
                "SE",
                &[&se_count, &st_control],
            );
        }

        let ge_count = format!("{num_txns}");
        write_seg(
            &mut out,
            elem_sep,
            seg_term,
            "GE",
            &[&ge_count, &gs_control],
        );
    }

    let iea_count = format!("{num_groups}");
    write_seg(
        &mut out,
        elem_sep,
        seg_term,
        "IEA",
        &[&iea_count, &isa_control],
    );

    out
}

fn write_seg(out: &mut Vec<u8>, elem_sep: u8, seg_term: u8, id: &str, elements: &[&str]) {
    out.extend_from_slice(id.as_bytes());
    for elem in elements {
        out.push(elem_sep);
        out.extend_from_slice(elem.as_bytes());
    }
    out.push(seg_term);
}

#[allow(clippy::cast_possible_truncation)]
fn random_padded_id(rng: &mut SplitMix64, width: usize) -> String {
    let chars = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let id_len = rng.range(3, width as u64) as usize;
    let mut s = String::with_capacity(width);
    for _ in 0..id_len {
        s.push(*rng.choose(chars) as char);
    }
    // Pad with spaces
    while s.len() < width {
        s.push(' ');
    }
    s
}

fn random_version(rng: &mut SplitMix64) -> String {
    let versions = ["005010", "005010X222A1", "005010X224A3", "004010"];
    (*rng.choose(&versions)).to_string()
}

#[allow(clippy::cast_possible_truncation)]
fn random_element(rng: &mut SplitMix64) -> String {
    let chars = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let len = rng.range(0, 10) as usize;
    let mut s = String::with_capacity(len);
    for _ in 0..len {
        s.push(*rng.choose(chars) as char);
    }
    s
}

// ---------------------------------------------------------------------------
// VOPR test: random X12 → JSON → X12 round-trip
// ---------------------------------------------------------------------------

#[test]
fn vopr_round_trip_100_seeds() {
    for seed in 0..100_u64 {
        let mut rng = SplitMix64::new(seed);
        let original = generate_random_x12(&mut rng);

        let json = x12_to_json(&original).unwrap_or_else(|e| {
            panic!("seed {seed}: x12_to_json failed: {e}\ninput: {}", String::from_utf8_lossy(&original));
        });

        let reconstructed = json_to_x12(&json).unwrap_or_else(|e| {
            panic!("seed {seed}: json_to_x12 failed: {e}\njson: {json}");
        });

        assert_eq!(
            original, reconstructed,
            "seed {seed}: round-trip mismatch\n\
             original:      {}\n\
             reconstructed: {}",
            String::from_utf8_lossy(&original),
            String::from_utf8_lossy(&reconstructed),
        );
    }
}

// ---------------------------------------------------------------------------
// Static round-trip: complex multi-group, multi-transaction interchange
// ---------------------------------------------------------------------------

#[test]
fn round_trip_complex_interchange() {
    let isa = "ISA*00*          *00*          *ZZ*SENDER         *ZZ*RECEIVER       *210901*1234*U*00401*000000001*0*P*:~";
    let input = format!(
        "{isa}\
         GS*HP*SENDER*RECEIVER*20210901*1234*1*X*005010X222A1~\
         ST*837*0001*005010X222A1~\
         BHT*0019*00*12345*20210901*1234*CH~\
         NM1*41*2*SUBMITTER*****46*123456~\
         CLM*PATIENT1*100***11:B:1*Y*A*Y*I~\
         SV1***25~\
         DTP*472*D8*20210901~\
         SE*7*0001~\
         ST*837*0002~\
         BHT*0019*00*67890*20210901*1234*CH~\
         SE*2*0002~\
         GE*2*1~\
         GS*FA*SENDER*RECEIVER*20210901*1234*2*X*005010~\
         ST*999*0001~\
         AK1*HC*1~\
         AK9*A*1*1*1~\
         SE*3*0001~\
         GE*1*2~\
         IEA*2*000000001~"
    );
    let original = input.as_bytes();
    let json = x12_to_json(original).unwrap();
    let reconstructed = json_to_x12(&json).unwrap();
    assert_eq!(
        original,
        reconstructed.as_slice(),
        "complex interchange round-trip failed\n\
         original:      {}\n\
         reconstructed: {}",
        String::from_utf8_lossy(original),
        String::from_utf8_lossy(&reconstructed),
    );
}

// ---------------------------------------------------------------------------
// JSON structure validation
// ---------------------------------------------------------------------------

#[test]
fn json_structure_has_expected_keys() {
    let isa = "ISA*00*          *00*          *ZZ*SENDER         *ZZ*RECEIVER       *210901*1234*U*00401*000000001*0*P*:~";
    let input = format!(
        "{isa}\
         GS*HP*SENDER*RECEIVER*20210901*1234*1*X*005010X222A1~\
         ST*837*0001*005010X222A1~\
         BHT*0019*00*12345*20210901*1234*CH~\
         SE*3*0001~\
         GE*1*1~\
         IEA*1*000000001~"
    );

    let json = x12_to_json(input.as_bytes()).unwrap();

    // Parse JSON manually to verify structure
    let value = trame_transform::json::JsonValue::parse(&json).unwrap();
    let root = value.as_object().unwrap();

    // Root has "interchanges"
    assert!(root.contains_key("interchanges"));

    let ics = root.get("interchanges").unwrap().as_array().unwrap();
    let ic = ics[0].as_object().unwrap();

    // Interchange has "isa" and "groups"
    assert!(ic.contains_key("isa"));
    assert!(ic.contains_key("groups"));
    assert!(ic.contains_key("iea_group_count"));

    let isa_obj = ic.get("isa").unwrap().as_object().unwrap();
    // ISA has all 16 fields
    for key in &[
        "auth_qualifier", "auth_info", "security_qualifier", "security_info",
        "sender_qualifier", "sender_id", "receiver_qualifier", "receiver_id",
        "date", "time", "repetition_sep", "version", "control_number",
        "ack_requested", "usage_indicator", "component_sep",
    ] {
        assert!(isa_obj.contains_key(*key), "ISA missing key: {key}");
    }

    let grp = ic.get("groups").unwrap().as_array().unwrap()[0].as_object().unwrap();
    assert!(grp.contains_key("gs"));
    assert!(grp.contains_key("transactions"));
    assert!(grp.contains_key("ge_tx_count"));

    let gs = grp.get("gs").unwrap().as_object().unwrap();
    for key in &[
        "functional_id", "sender_code", "receiver_code", "date",
        "time", "control_number", "responsible_agency", "version",
    ] {
        assert!(gs.contains_key(*key), "GS missing key: {key}");
    }

    let txn = grp.get("transactions").unwrap().as_array().unwrap()[0].as_object().unwrap();
    assert!(txn.contains_key("st"));
    assert!(txn.contains_key("segments"));
    assert!(txn.contains_key("se_segment_count"));

    let st = txn.get("st").unwrap().as_object().unwrap();
    assert!(st.contains_key("transaction_set_id"));
    assert!(st.contains_key("control_number"));

    // Body segment has "id" and "elements"
    let seg = txn.get("segments").unwrap().as_array().unwrap()[0].as_object().unwrap();
    assert!(seg.contains_key("id"));
    assert!(seg.contains_key("elements"));
}

// ---------------------------------------------------------------------------
// Determinism: same input, same JSON (via BTreeMap)
// ---------------------------------------------------------------------------

#[test]
fn determinism_across_runs() {
    let mut rng = SplitMix64::new(42);
    let input = generate_random_x12(&mut rng);
    let json1 = x12_to_json(&input).unwrap();
    let json2 = x12_to_json(&input).unwrap();
    assert_eq!(json1, json2);
}
