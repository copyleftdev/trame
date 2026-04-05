use std::fmt;

/// Status of an interchange in its lifecycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InterchangeStatus {
    /// Received but not yet validated.
    Received,
    /// Validated (may have errors).
    Validated,
    /// Acknowledgment (997/999) sent.
    Acknowledged,
    /// Successfully processed by downstream system.
    Processed,
    /// Rejected (fatal validation errors or business rule failure).
    Rejected,
    /// Archived (moved to cold storage).
    Archived,
}

impl InterchangeStatus {
    /// Return the status as a lowercase string slice.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Received => "received",
            Self::Validated => "validated",
            Self::Acknowledged => "acknowledged",
            Self::Processed => "processed",
            Self::Rejected => "rejected",
            Self::Archived => "archived",
        }
    }

    /// Parse a status from a string (case-insensitive).
    pub fn parse_str(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "received" => Some(Self::Received),
            "validated" => Some(Self::Validated),
            "acknowledged" => Some(Self::Acknowledged),
            "processed" => Some(Self::Processed),
            "rejected" => Some(Self::Rejected),
            "archived" => Some(Self::Archived),
            _ => None,
        }
    }
}

impl fmt::Display for InterchangeStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Direction of the interchange.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Received from a trading partner (inbound).
    Inbound,
    /// Sent to a trading partner (outbound).
    Outbound,
}

impl Direction {
    /// Return the direction as a lowercase string slice.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Inbound => "inbound",
            Self::Outbound => "outbound",
        }
    }

    /// Parse a direction from a string (case-insensitive).
    pub fn parse_str(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "inbound" => Some(Self::Inbound),
            "outbound" => Some(Self::Outbound),
            _ => None,
        }
    }
}

impl fmt::Display for Direction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A stored interchange record.
#[derive(Debug, Clone)]
pub struct InterchangeRecord {
    /// Database primary key.
    pub id: i64,
    /// ISA13 interchange control number.
    pub isa_control_number: String,
    /// ISA05 sender qualifier.
    pub sender_qualifier: String,
    /// ISA06 sender ID.
    pub sender_id: String,
    /// ISA07 receiver qualifier.
    pub receiver_qualifier: String,
    /// ISA08 receiver ID.
    pub receiver_id: String,
    /// ISA09 interchange date.
    pub interchange_date: String,
    /// ISA10 interchange time.
    pub interchange_time: String,
    /// ISA12 version.
    pub version: String,
    /// Direction of this interchange.
    pub direction: Direction,
    /// Current lifecycle status.
    pub status: InterchangeStatus,
    /// Raw X12 bytes.
    pub raw_bytes: Vec<u8>,
    /// Number of functional groups.
    pub group_count: u32,
    /// Number of transaction sets.
    pub transaction_count: u32,
    /// Number of validation errors.
    pub error_count: u32,
    /// ISO 8601 creation timestamp.
    pub created_at: String,
    /// ISO 8601 last-update timestamp.
    pub updated_at: String,
    /// Optional trading partner FK.
    pub partner_id: Option<i64>,
    /// Links 997/999 to original interchange.
    pub ack_interchange_id: Option<i64>,
}

/// A stored functional group record.
#[derive(Debug, Clone)]
pub struct GroupRecord {
    /// Database primary key.
    pub id: i64,
    /// FK to parent interchange.
    pub interchange_id: i64,
    /// GS06 group control number.
    pub gs_control_number: String,
    /// GS01 functional identifier code.
    pub functional_id: String,
    /// GS08 version.
    pub version: String,
    /// Number of transaction sets.
    pub transaction_count: u32,
}

/// A stored transaction set record.
#[derive(Debug, Clone)]
pub struct TransactionRecord {
    /// Database primary key.
    pub id: i64,
    /// FK to parent group.
    pub group_id: i64,
    /// FK to parent interchange.
    pub interchange_id: i64,
    /// ST02 transaction set control number.
    pub st_control_number: String,
    /// ST01 transaction set identifier (e.g. "837", "835").
    pub transaction_set_id: String,
    /// SE01 segment count.
    pub segment_count: u32,
    /// ST03 implementation convention reference.
    pub implementation_ref: Option<String>,
}

/// A trading partner.
#[derive(Debug, Clone)]
pub struct TradingPartner {
    /// Database primary key.
    pub id: i64,
    /// Human-readable name.
    pub name: String,
    /// ISA qualifier (e.g. "ZZ", "01").
    pub qualifier: String,
    /// ISA identifier.
    pub identifier: String,
    /// Direction of communication.
    pub direction: Direction,
    /// Whether the partner is active.
    pub active: bool,
    /// ISO 8601 creation timestamp.
    pub created_at: String,
    /// Free-text notes.
    pub notes: Option<String>,
}

/// An audit log entry.
#[derive(Debug, Clone)]
pub struct AuditEntry {
    /// Database primary key.
    pub id: i64,
    /// Optional FK to interchange.
    pub interchange_id: Option<i64>,
    /// Action performed (e.g. "received", "validated").
    pub action: String,
    /// JSON or free-text detail.
    pub detail: Option<String>,
    /// ISO 8601 creation timestamp.
    pub created_at: String,
}

/// Acknowledgment correlation record.
#[derive(Debug, Clone)]
pub struct AckCorrelation {
    /// Database primary key.
    pub id: i64,
    /// FK to the original interchange.
    pub original_interchange_id: i64,
    /// FK to the acknowledgment interchange.
    pub ack_interchange_id: i64,
    /// Ack type: "997" or "999".
    pub ack_type: String,
    /// Whether the original was accepted.
    pub accepted: bool,
    /// ISO 8601 creation timestamp.
    pub created_at: String,
}
