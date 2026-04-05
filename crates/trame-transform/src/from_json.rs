//! Convert JSON representation back to X12 EDI.
//!
//! Reads the deterministic JSON schema produced by [`crate::to_json`] and
//! reconstructs byte-identical X12 output using [`trame_wire::Writer`].

use crate::json::JsonValue;
use crate::to_json::TransformError;
use std::collections::BTreeMap;
use trame_wire::{Delimiters, Writer};

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Convert a JSON string (produced by [`crate::x12_to_json`]) back to raw X12 bytes.
///
/// # Errors
///
/// Returns `TransformError` if the JSON is invalid or does not conform to the
/// expected X12 JSON schema.
pub fn json_to_x12(json_input: &str) -> Result<Vec<u8>, TransformError> {
    let value = JsonValue::parse(json_input)?;
    json_value_to_x12(&value)
}

/// Convert a `JsonValue` (produced by [`crate::to_json::x12_to_json_value`])
/// back to raw X12 bytes.
///
/// # Errors
///
/// Returns `TransformError` if the value does not conform to the expected
/// X12 JSON schema.
pub fn json_value_to_x12(value: &JsonValue) -> Result<Vec<u8>, TransformError> {
    let root = value
        .as_object()
        .ok_or_else(|| TransformError::new("expected root JSON object"))?;

    let interchanges = get_array(root, "interchanges")?;

    // Determine delimiters from the first ISA if available.
    // Default to standard delimiters.
    let delimiters = if let Some(first_ic) = interchanges.first() {
        delimiters_from_interchange(first_ic)?
    } else {
        Delimiters::default()
    };

    let mut writer = Writer::new(delimiters);

    for ic_val in interchanges {
        write_interchange(&mut writer, ic_val)?;
    }

    Ok(writer.finish())
}

// ---------------------------------------------------------------------------
// Interchange reconstruction
// ---------------------------------------------------------------------------

fn write_interchange(writer: &mut Writer, ic_val: &JsonValue) -> Result<(), TransformError> {
    let ic = ic_val
        .as_object()
        .ok_or_else(|| TransformError::new("expected interchange object"))?;

    let isa_obj = get_object(ic, "isa")?;
    write_isa(writer, isa_obj)?;

    let groups = get_array(ic, "groups")?;
    let isa_control = get_str(isa_obj, "control_number")?;
    let iea_group_count = get_str(ic, "iea_group_count")?;

    for grp_val in groups {
        write_group(writer, grp_val)?;
    }

    // IEA trailer — use preserved count for round-trip fidelity
    writer.write_iea(iea_group_count.as_bytes(), isa_control.as_bytes());

    Ok(())
}

fn write_isa(writer: &mut Writer, isa: &BTreeMap<String, JsonValue>) -> Result<(), TransformError> {
    let isa_struct = trame_wire::Isa {
        auth_qualifier: get_str(isa, "auth_qualifier")?.as_bytes(),
        auth_info: get_str(isa, "auth_info")?.as_bytes(),
        security_qualifier: get_str(isa, "security_qualifier")?.as_bytes(),
        security_info: get_str(isa, "security_info")?.as_bytes(),
        sender_qualifier: get_str(isa, "sender_qualifier")?.as_bytes(),
        sender_id: get_str(isa, "sender_id")?.as_bytes(),
        receiver_qualifier: get_str(isa, "receiver_qualifier")?.as_bytes(),
        receiver_id: get_str(isa, "receiver_id")?.as_bytes(),
        date: get_str(isa, "date")?.as_bytes(),
        time: get_str(isa, "time")?.as_bytes(),
        repetition_sep: get_str(isa, "repetition_sep")?.as_bytes(),
        version: get_str(isa, "version")?.as_bytes(),
        control_number: get_str(isa, "control_number")?.as_bytes(),
        ack_requested: get_str(isa, "ack_requested")?.as_bytes(),
        usage_indicator: get_str(isa, "usage_indicator")?.as_bytes(),
        component_sep: get_str(isa, "component_sep")?.as_bytes(),
    };
    writer.write_isa(&isa_struct);
    Ok(())
}

fn write_group(writer: &mut Writer, grp_val: &JsonValue) -> Result<(), TransformError> {
    let grp = grp_val
        .as_object()
        .ok_or_else(|| TransformError::new("expected group object"))?;

    let gs_obj = get_object(grp, "gs")?;
    let gs_control = get_str(gs_obj, "control_number")?;

    let gs_struct = trame_wire::Gs {
        functional_id: get_str(gs_obj, "functional_id")?.as_bytes(),
        sender_code: get_str(gs_obj, "sender_code")?.as_bytes(),
        receiver_code: get_str(gs_obj, "receiver_code")?.as_bytes(),
        date: get_str(gs_obj, "date")?.as_bytes(),
        time: get_str(gs_obj, "time")?.as_bytes(),
        control_number: gs_control.as_bytes(),
        responsible_agency: get_str(gs_obj, "responsible_agency")?.as_bytes(),
        version: get_str(gs_obj, "version")?.as_bytes(),
    };
    writer.write_gs(&gs_struct);

    let txns = get_array(grp, "transactions")?;
    let ge_tx_count = get_str(grp, "ge_tx_count")?;

    for txn_val in txns {
        write_transaction(writer, txn_val)?;
    }

    // GE trailer — use preserved count for round-trip fidelity
    writer.write_ge(ge_tx_count.as_bytes(), gs_control.as_bytes());

    Ok(())
}

fn write_transaction(writer: &mut Writer, txn_val: &JsonValue) -> Result<(), TransformError> {
    let txn = txn_val
        .as_object()
        .ok_or_else(|| TransformError::new("expected transaction object"))?;

    let st_obj = get_object(txn, "st")?;
    let st_control = get_str(st_obj, "control_number")?;
    let tx_set_id = get_str(st_obj, "transaction_set_id")?;

    // Check for optional implementation_ref
    let impl_ref = st_obj
        .get("implementation_ref")
        .and_then(|v| v.as_str())
        .map(String::from);

    let st_struct = trame_wire::St {
        transaction_set_id: tx_set_id.as_bytes(),
        control_number: st_control.as_bytes(),
        implementation_ref: impl_ref.as_deref().map(str::as_bytes),
    };
    writer.write_st(&st_struct);

    let segments = get_array(txn, "segments")?;
    let se_segment_count = get_str(txn, "se_segment_count")?;

    for seg_val in segments {
        write_body_segment(writer, seg_val)?;
    }

    // SE trailer — use preserved count for round-trip fidelity
    writer.write_se(se_segment_count.as_bytes(), st_control.as_bytes());

    Ok(())
}

fn write_body_segment(writer: &mut Writer, seg_val: &JsonValue) -> Result<(), TransformError> {
    let seg = seg_val
        .as_object()
        .ok_or_else(|| TransformError::new("expected segment object with 'id' and 'elements'"))?;

    let id = get_str(seg, "id")?;
    let elements_val = seg
        .get("elements")
        .and_then(|v| v.as_array())
        .ok_or_else(|| TransformError::new("segment missing 'elements' array"))?;

    let element_strings: Vec<String> = elements_val
        .iter()
        .map(|e| e.as_str().unwrap_or("").to_string())
        .collect();

    let element_refs: Vec<&[u8]> = element_strings.iter().map(String::as_bytes).collect();

    writer.write_segment(id.as_bytes(), &element_refs);

    Ok(())
}

// ---------------------------------------------------------------------------
// Delimiter detection from JSON
// ---------------------------------------------------------------------------

/// Try to detect the component separator from the ISA JSON to reconstruct
/// the correct `Delimiters`. We always use `*` element, `~` segment (the
/// standard), plus whatever `component_sep` the ISA specifies.
fn delimiters_from_interchange(ic_val: &JsonValue) -> Result<Delimiters, TransformError> {
    let ic = ic_val
        .as_object()
        .ok_or_else(|| TransformError::new("expected interchange object"))?;
    let isa = get_object(ic, "isa")?;
    let comp_sep_str = get_str(isa, "component_sep")?;
    let sub_element = if comp_sep_str.len() == 1 {
        comp_sep_str.as_bytes()[0]
    } else {
        b':'
    };

    Ok(Delimiters {
        element: b'*',
        sub_element,
        segment: b'~',
        repetition: None,
    })
}

// ---------------------------------------------------------------------------
// JSON helpers
// ---------------------------------------------------------------------------

fn get_str<'a>(
    map: &'a BTreeMap<String, JsonValue>,
    key: &str,
) -> Result<&'a str, TransformError> {
    map.get(key)
        .and_then(|v| v.as_str())
        .ok_or_else(|| TransformError::new(format!("missing or non-string field: {key}")))
}

fn get_array<'a>(
    map: &'a BTreeMap<String, JsonValue>,
    key: &str,
) -> Result<&'a [JsonValue], TransformError> {
    map.get(key)
        .and_then(|v| v.as_array())
        .ok_or_else(|| TransformError::new(format!("missing or non-array field: {key}")))
}

fn get_object<'a>(
    map: &'a BTreeMap<String, JsonValue>,
    key: &str,
) -> Result<&'a BTreeMap<String, JsonValue>, TransformError> {
    map.get(key)
        .and_then(|v| v.as_object())
        .ok_or_else(|| TransformError::new(format!("missing or non-object field: {key}")))
}

// ===========================================================================
// Tests
// ===========================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::to_json::{x12_to_json, x12_to_json_value};

    fn minimal_x12() -> Vec<u8> {
        let isa = "ISA*00*          *00*          *ZZ*SENDER         *ZZ*RECEIVER       *210901*1234*U*00401*000000001*0*P*:~";
        format!(
            "{isa}\
             GS*HP*SENDER*RECEIVER*20210901*1234*1*X*005010X222A1~\
             ST*837*0001*005010X222A1~\
             BHT*0019*00*12345*20210901*1234*CH~\
             SE*3*0001~\
             GE*1*1~\
             IEA*1*000000001~"
        )
        .into_bytes()
    }

    #[test]
    fn round_trip_minimal() {
        let original = minimal_x12();
        let json = x12_to_json(&original).unwrap();
        let reconstructed = json_to_x12(&json).unwrap();
        assert_eq!(
            original, reconstructed,
            "round-trip must produce byte-identical output\n\
             original:      {}\n\
             reconstructed: {}",
            String::from_utf8_lossy(&original),
            String::from_utf8_lossy(&reconstructed),
        );
    }

    #[test]
    fn round_trip_via_json_value() {
        let original = minimal_x12();
        let value = x12_to_json_value(&original).unwrap();
        let reconstructed = json_value_to_x12(&value).unwrap();
        assert_eq!(original, reconstructed);
    }

    #[test]
    fn round_trip_multiple_transactions() {
        let isa = "ISA*00*          *00*          *ZZ*SENDER         *ZZ*RECEIVER       *210901*1234*U*00401*000000001*0*P*:~";
        let input = format!(
            "{isa}\
             GS*HP*S*R*20210901*1234*1*X*005010~\
             ST*837*0001~\
             BHT*0019*00*A~\
             SE*2*0001~\
             ST*837*0002~\
             BHT*0019*00*B~\
             SE*2*0002~\
             GE*2*1~\
             IEA*1*000000001~"
        );
        let original = input.as_bytes();
        let json = x12_to_json(original).unwrap();
        let reconstructed = json_to_x12(&json).unwrap();
        assert_eq!(
            original,
            reconstructed.as_slice(),
            "round-trip with multiple transactions failed"
        );
    }

    #[test]
    fn round_trip_multiple_groups() {
        let isa = "ISA*00*          *00*          *ZZ*SENDER         *ZZ*RECEIVER       *210901*1234*U*00401*000000001*0*P*:~";
        let input = format!(
            "{isa}\
             GS*HP*S*R*20210901*1234*1*X*005010~\
             ST*837*0001~\
             SE*1*0001~\
             GE*1*1~\
             GS*FA*S*R*20210901*1234*2*X*005010~\
             ST*999*0001~\
             SE*1*0001~\
             GE*1*2~\
             IEA*2*000000001~"
        );
        let original = input.as_bytes();
        let json = x12_to_json(original).unwrap();
        let reconstructed = json_to_x12(&json).unwrap();
        assert_eq!(
            original,
            reconstructed.as_slice(),
            "round-trip with multiple groups failed"
        );
    }

    #[test]
    fn round_trip_empty_elements() {
        let isa = "ISA*00*          *00*          *ZZ*SENDER         *ZZ*RECEIVER       *210901*1234*U*00401*000000001*0*P*:~";
        let input = format!(
            "{isa}\
             GS*HP*S*R*20210901*1234*1*X*005010~\
             ST*837*0001~\
             SV1***25~\
             CLM*12345*100***11:B:1*Y*A*Y*I~\
             SE*3*0001~\
             GE*1*1~\
             IEA*1*000000001~"
        );
        let original = input.as_bytes();
        let json = x12_to_json(original).unwrap();
        let reconstructed = json_to_x12(&json).unwrap();
        assert_eq!(
            original,
            reconstructed.as_slice(),
            "round-trip with empty elements failed"
        );
    }

    #[test]
    fn error_on_invalid_json() {
        let result = json_to_x12("{not valid json");
        assert!(result.is_err());
    }

    #[test]
    fn error_on_missing_interchanges() {
        let result = json_to_x12("{}");
        assert!(result.is_err());
    }

    #[test]
    fn error_on_missing_isa() {
        let result = json_to_x12(r#"{"interchanges": [{}]}"#);
        assert!(result.is_err());
    }

    #[test]
    fn error_on_non_object_root() {
        let result = json_to_x12("[1, 2, 3]");
        assert!(result.is_err());
    }
}
