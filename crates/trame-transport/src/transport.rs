use crate::error::TransportError;

/// Unique transport identifier.
pub type TransportId = String;

/// An EDI message envelope for transport.
#[derive(Debug, Clone)]
pub struct Envelope {
    /// Unique message ID (for tracking/dedup).
    pub message_id: String,
    /// Sender identifier.
    pub sender: String,
    /// Receiver identifier.
    pub receiver: String,
    /// Content type hint (e.g., "application/edi-x12").
    pub content_type: String,
    /// The raw EDI payload bytes.
    pub payload: Vec<u8>,
    /// Optional metadata (key-value pairs).
    pub metadata: Vec<(String, String)>,
}

/// Trait for EDI transport mechanisms.
///
/// Implementations handle the physical delivery of EDI messages
/// between trading partners.
pub trait Transport {
    /// Transport name (e.g., "file", "as2", "sftp").
    fn name(&self) -> &str;

    /// Send an EDI message to a trading partner.
    fn send(&self, envelope: &Envelope) -> Result<(), TransportError>;

    /// Receive the next available EDI message (non-blocking).
    /// Returns `None` if no messages are available.
    fn receive(&self) -> Result<Option<Envelope>, TransportError>;

    /// Poll for available messages without consuming them.
    /// Returns the count of pending messages.
    fn pending_count(&self) -> Result<usize, TransportError>;

    /// Acknowledge receipt of a message (remove from inbox).
    fn acknowledge(&self, message_id: &str) -> Result<(), TransportError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelope_construction() {
        let envelope = Envelope {
            message_id: "MSG-001".to_string(),
            sender: "SENDER01".to_string(),
            receiver: "RECEIVER01".to_string(),
            content_type: "application/edi-x12".to_string(),
            payload: b"ISA*00*...".to_vec(),
            metadata: vec![
                ("priority".to_string(), "high".to_string()),
                ("transaction_type".to_string(), "837".to_string()),
            ],
        };

        assert_eq!(envelope.message_id, "MSG-001");
        assert_eq!(envelope.sender, "SENDER01");
        assert_eq!(envelope.receiver, "RECEIVER01");
        assert_eq!(envelope.content_type, "application/edi-x12");
        assert_eq!(envelope.payload, b"ISA*00*...");
        assert_eq!(envelope.metadata.len(), 2);
        assert_eq!(envelope.metadata[0].0, "priority");
        assert_eq!(envelope.metadata[0].1, "high");
    }

    #[test]
    fn envelope_clone() {
        let original = Envelope {
            message_id: "MSG-002".to_string(),
            sender: "A".to_string(),
            receiver: "B".to_string(),
            content_type: "application/edi-x12".to_string(),
            payload: vec![1, 2, 3],
            metadata: vec![],
        };

        let cloned = original.clone();
        assert_eq!(cloned.message_id, original.message_id);
        assert_eq!(cloned.payload, original.payload);
    }

    #[test]
    fn envelope_debug() {
        let envelope = Envelope {
            message_id: "MSG-003".to_string(),
            sender: "S".to_string(),
            receiver: "R".to_string(),
            content_type: "text/plain".to_string(),
            payload: vec![],
            metadata: vec![],
        };
        let debug = format!("{envelope:?}");
        assert!(debug.contains("MSG-003"));
        assert!(debug.contains("Envelope"));
    }
}
