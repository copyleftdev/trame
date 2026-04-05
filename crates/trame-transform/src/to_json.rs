//! Convert X12 EDI to JSON representation.
//!
//! The JSON format preserves all envelope fields with named keys and stores
//! body segments as `{id, elements}` objects. This representation is
//! deterministic (sorted keys via `BTreeMap`) and round-trippable.

use crate::json::JsonValue;
use std::collections::BTreeMap;
use trame_wire::{parse_interchanges, FunctionalGroup, Interchange, Segment, TransactionSet};

// ---------------------------------------------------------------------------
// Error type
// ---------------------------------------------------------------------------

/// An error encountered during X12 ↔ JSON transformation.
#[derive(Debug, Clone)]
pub struct TransformError {
    /// Human-readable description.
    pub message: String,
}

impl std::fmt::Display for TransformError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "transform error: {}", self.message)
    }
}

impl std::error::Error for TransformError {}

impl TransformError {
    /// Create a new `TransformError`.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl From<trame_wire::ParseError> for TransformError {
    fn from(e: trame_wire::ParseError) -> Self {
        Self::new(e.to_string())
    }
}

impl From<crate::json::JsonError> for TransformError {
    fn from(e: crate::json::JsonError) -> Self {
        Self::new(e.to_string())
    }
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Convert raw X12 bytes to a pretty-printed JSON string.
///
/// # Errors
///
/// Returns `TransformError` if the X12 input cannot be parsed.
pub fn x12_to_json(input: &[u8]) -> Result<String, TransformError> {
    let value = x12_to_json_value(input)?;
    Ok(value.to_string_pretty())
}

/// Convert raw X12 bytes to a `JsonValue`.
///
/// # Errors
///
/// Returns `TransformError` if the X12 input cannot be parsed.
pub fn x12_to_json_value(input: &[u8]) -> Result<JsonValue, TransformError> {
    let interchanges = parse_interchanges(input)?;
    let ic_values: Vec<JsonValue> = interchanges.iter().map(interchange_to_json).collect();

    let mut root = BTreeMap::new();
    root.insert("interchanges".to_string(), JsonValue::Array(ic_values));
    Ok(JsonValue::Object(root))
}

// ---------------------------------------------------------------------------
// Interchange → JSON
// ---------------------------------------------------------------------------

fn interchange_to_json(ic: &Interchange<'_>) -> JsonValue {
    let mut obj = BTreeMap::new();
    let groups: Vec<JsonValue> = ic.groups.iter().map(group_to_json).collect();
    obj.insert("groups".to_string(), JsonValue::Array(groups));
    obj.insert(
        "iea_group_count".to_string(),
        bytes_to_json(ic.iea_group_count),
    );
    obj.insert("isa".to_string(), isa_to_json(ic));
    JsonValue::Object(obj)
}

fn isa_to_json(ic: &Interchange<'_>) -> JsonValue {
    let isa = &ic.isa;
    let mut obj = BTreeMap::new();
    obj.insert("ack_requested".to_string(), bytes_to_json(isa.ack_requested));
    obj.insert(
        "auth_info".to_string(),
        bytes_to_json(isa.auth_info),
    );
    obj.insert(
        "auth_qualifier".to_string(),
        bytes_to_json(isa.auth_qualifier),
    );
    obj.insert(
        "component_sep".to_string(),
        bytes_to_json(isa.component_sep),
    );
    obj.insert(
        "control_number".to_string(),
        bytes_to_json(isa.control_number),
    );
    obj.insert("date".to_string(), bytes_to_json(isa.date));
    obj.insert(
        "receiver_id".to_string(),
        bytes_to_json(isa.receiver_id),
    );
    obj.insert(
        "receiver_qualifier".to_string(),
        bytes_to_json(isa.receiver_qualifier),
    );
    obj.insert(
        "repetition_sep".to_string(),
        bytes_to_json(isa.repetition_sep),
    );
    obj.insert(
        "security_info".to_string(),
        bytes_to_json(isa.security_info),
    );
    obj.insert(
        "security_qualifier".to_string(),
        bytes_to_json(isa.security_qualifier),
    );
    obj.insert("sender_id".to_string(), bytes_to_json(isa.sender_id));
    obj.insert(
        "sender_qualifier".to_string(),
        bytes_to_json(isa.sender_qualifier),
    );
    obj.insert("time".to_string(), bytes_to_json(isa.time));
    obj.insert(
        "usage_indicator".to_string(),
        bytes_to_json(isa.usage_indicator),
    );
    obj.insert("version".to_string(), bytes_to_json(isa.version));
    JsonValue::Object(obj)
}

fn group_to_json(grp: &FunctionalGroup<'_>) -> JsonValue {
    let mut obj = BTreeMap::new();
    obj.insert(
        "ge_tx_count".to_string(),
        bytes_to_json(grp.ge_tx_count),
    );
    obj.insert("gs".to_string(), gs_to_json(grp));
    let txns: Vec<JsonValue> = grp.transaction_sets.iter().map(transaction_to_json).collect();
    obj.insert("transactions".to_string(), JsonValue::Array(txns));
    JsonValue::Object(obj)
}

fn gs_to_json(grp: &FunctionalGroup<'_>) -> JsonValue {
    let gs = &grp.gs;
    let mut obj = BTreeMap::new();
    obj.insert(
        "control_number".to_string(),
        bytes_to_json(gs.control_number),
    );
    obj.insert("date".to_string(), bytes_to_json(gs.date));
    obj.insert(
        "functional_id".to_string(),
        bytes_to_json(gs.functional_id),
    );
    obj.insert(
        "receiver_code".to_string(),
        bytes_to_json(gs.receiver_code),
    );
    obj.insert(
        "responsible_agency".to_string(),
        bytes_to_json(gs.responsible_agency),
    );
    obj.insert("sender_code".to_string(), bytes_to_json(gs.sender_code));
    obj.insert("time".to_string(), bytes_to_json(gs.time));
    obj.insert("version".to_string(), bytes_to_json(gs.version));
    JsonValue::Object(obj)
}

fn transaction_to_json(txn: &TransactionSet<'_>) -> JsonValue {
    let mut obj = BTreeMap::new();
    obj.insert(
        "se_segment_count".to_string(),
        bytes_to_json(txn.se_segment_count),
    );
    obj.insert("segments".to_string(), segments_to_json(&txn.segments));
    obj.insert("st".to_string(), st_to_json(txn));
    JsonValue::Object(obj)
}

fn st_to_json(txn: &TransactionSet<'_>) -> JsonValue {
    let st = &txn.st;
    let mut obj = BTreeMap::new();
    obj.insert(
        "control_number".to_string(),
        bytes_to_json(st.control_number),
    );
    if let Some(impl_ref) = st.implementation_ref {
        obj.insert(
            "implementation_ref".to_string(),
            bytes_to_json(impl_ref),
        );
    }
    obj.insert(
        "transaction_set_id".to_string(),
        bytes_to_json(st.transaction_set_id),
    );
    JsonValue::Object(obj)
}

fn segments_to_json(segments: &[Segment<'_>]) -> JsonValue {
    let seg_values: Vec<JsonValue> = segments.iter().map(segment_to_json).collect();
    JsonValue::Array(seg_values)
}

fn segment_to_json(seg: &Segment<'_>) -> JsonValue {
    let mut obj = BTreeMap::new();
    let elements: Vec<JsonValue> = seg
        .elements()
        .skip(1) // skip segment ID
        .map(|e| JsonValue::String(std::str::from_utf8(e).unwrap_or("").to_string()))
        .collect();
    obj.insert("elements".to_string(), JsonValue::Array(elements));
    obj.insert(
        "id".to_string(),
        JsonValue::String(seg.id_str().unwrap_or("").to_string()),
    );
    JsonValue::Object(obj)
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn bytes_to_json(bytes: &[u8]) -> JsonValue {
    JsonValue::String(std::str::from_utf8(bytes).unwrap_or("").to_string())
}

// ===========================================================================
// Tests
// ===========================================================================

#[cfg(test)]
mod tests {
    use super::*;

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
    fn converts_to_json_value() {
        let val = x12_to_json_value(&minimal_x12()).unwrap();
        let root = val.as_object().unwrap();
        let interchanges = root.get("interchanges").unwrap().as_array().unwrap();
        assert_eq!(interchanges.len(), 1);

        let ic = interchanges[0].as_object().unwrap();
        let isa = ic.get("isa").unwrap().as_object().unwrap();
        assert_eq!(
            isa.get("sender_qualifier").unwrap().as_str(),
            Some("ZZ")
        );
        assert_eq!(
            isa.get("sender_id").unwrap().as_str(),
            Some("SENDER         ")
        );
        assert_eq!(
            isa.get("control_number").unwrap().as_str(),
            Some("000000001")
        );

        let groups = ic.get("groups").unwrap().as_array().unwrap();
        assert_eq!(groups.len(), 1);

        let grp = groups[0].as_object().unwrap();
        let gs = grp.get("gs").unwrap().as_object().unwrap();
        assert_eq!(gs.get("functional_id").unwrap().as_str(), Some("HP"));
        assert_eq!(
            gs.get("version").unwrap().as_str(),
            Some("005010X222A1")
        );

        let txns = grp.get("transactions").unwrap().as_array().unwrap();
        assert_eq!(txns.len(), 1);

        let txn = txns[0].as_object().unwrap();
        let st = txn.get("st").unwrap().as_object().unwrap();
        assert_eq!(
            st.get("transaction_set_id").unwrap().as_str(),
            Some("837")
        );
        assert_eq!(
            st.get("implementation_ref").unwrap().as_str(),
            Some("005010X222A1")
        );

        let segs = txn.get("segments").unwrap().as_array().unwrap();
        assert_eq!(segs.len(), 1); // BHT only
        let bht = segs[0].as_object().unwrap();
        assert_eq!(bht.get("id").unwrap().as_str(), Some("BHT"));
        let elems = bht.get("elements").unwrap().as_array().unwrap();
        assert_eq!(elems.len(), 6);
        assert_eq!(elems[0].as_str(), Some("0019"));
    }

    #[test]
    fn converts_to_json_string() {
        let json = x12_to_json(&minimal_x12()).unwrap();
        assert!(json.contains("\"interchanges\""));
        assert!(json.contains("\"isa\""));
        assert!(json.contains("\"sender_qualifier\": \"ZZ\""));
        assert!(json.contains("\"BHT\""));
    }

    #[test]
    fn deterministic_output() {
        let json1 = x12_to_json(&minimal_x12()).unwrap();
        let json2 = x12_to_json(&minimal_x12()).unwrap();
        assert_eq!(json1, json2, "same input must produce identical JSON");
    }

    #[test]
    fn st_without_impl_ref() {
        let isa = "ISA*00*          *00*          *ZZ*SENDER         *ZZ*RECEIVER       *210901*1234*U*00401*000000001*0*P*:~";
        let input = format!(
            "{isa}\
             GS*HP*S*R*20210901*1234*1*X*005010~\
             ST*837*0001~\
             SE*1*0001~\
             GE*1*1~\
             IEA*1*000000001~"
        );
        let val = x12_to_json_value(input.as_bytes()).unwrap();
        let root = val.as_object().unwrap();
        let ic = root.get("interchanges").unwrap().as_array().unwrap();
        let txn = ic[0].as_object().unwrap()
            .get("groups").unwrap().as_array().unwrap()[0]
            .as_object().unwrap()
            .get("transactions").unwrap().as_array().unwrap()[0]
            .as_object().unwrap();
        let st = txn.get("st").unwrap().as_object().unwrap();
        // No implementation_ref key when ST03 is absent
        assert!(st.get("implementation_ref").is_none());
    }

    #[test]
    fn transform_error_display() {
        let err = TransformError::new("something broke");
        let s = format!("{err}");
        assert!(s.contains("something broke"));
    }
}
