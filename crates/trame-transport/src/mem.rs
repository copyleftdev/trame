use std::collections::VecDeque;
use std::sync::Mutex;

use crate::error::TransportError;
use crate::transport::{Envelope, Transport};

/// In-memory transport for testing.
///
/// Messages are queued in memory. Send puts to outbox queue,
/// receive pops from inbox queue. Use [`inject()`](MemTransport::inject) to
/// simulate incoming messages.
pub struct MemTransport {
    inbox: Mutex<VecDeque<Envelope>>,
    outbox: Mutex<Vec<Envelope>>,
    acknowledged: Mutex<Vec<String>>,
}

impl MemTransport {
    /// Create a new empty `MemTransport`.
    pub fn new() -> Self {
        Self {
            inbox: Mutex::new(VecDeque::new()),
            outbox: Mutex::new(Vec::new()),
            acknowledged: Mutex::new(Vec::new()),
        }
    }

    /// Inject a message into the inbox (simulates receiving from a partner).
    pub fn inject(&self, envelope: Envelope) {
        self.inbox.lock().unwrap().push_back(envelope);
    }

    /// Get all sent messages (from outbox).
    pub fn sent(&self) -> Vec<Envelope> {
        self.outbox.lock().unwrap().clone()
    }

    /// Get acknowledged message IDs.
    pub fn acknowledged(&self) -> Vec<String> {
        self.acknowledged.lock().unwrap().clone()
    }

    /// Clear all queues.
    pub fn clear(&self) {
        self.inbox.lock().unwrap().clear();
        self.outbox.lock().unwrap().clear();
        self.acknowledged.lock().unwrap().clear();
    }
}

impl Default for MemTransport {
    fn default() -> Self {
        Self::new()
    }
}

impl Transport for MemTransport {
    fn name(&self) -> &'static str {
        "mem"
    }

    fn send(&self, envelope: &Envelope) -> Result<(), TransportError> {
        if envelope.message_id.is_empty() {
            return Err(TransportError::InvalidEnvelope(
                "message_id must not be empty".to_string(),
            ));
        }
        self.outbox.lock().unwrap().push(envelope.clone());
        Ok(())
    }

    fn receive(&self) -> Result<Option<Envelope>, TransportError> {
        Ok(self.inbox.lock().unwrap().pop_front())
    }

    fn pending_count(&self) -> Result<usize, TransportError> {
        Ok(self.inbox.lock().unwrap().len())
    }

    fn acknowledge(&self, message_id: &str) -> Result<(), TransportError> {
        self.acknowledged
            .lock()
            .unwrap()
            .push(message_id.to_string());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_envelope(id: &str) -> Envelope {
        Envelope {
            message_id: id.to_string(),
            sender: "SENDER".to_string(),
            receiver: "RECEIVER".to_string(),
            content_type: "application/edi-x12".to_string(),
            payload: format!("payload-{id}").into_bytes(),
            metadata: vec![],
        }
    }

    #[test]
    fn inject_receive_acknowledge_cycle() {
        let transport = MemTransport::new();

        transport.inject(sample_envelope("MSG-001"));

        let envelope = transport.receive().unwrap().unwrap();
        assert_eq!(envelope.message_id, "MSG-001");
        assert_eq!(envelope.payload, b"payload-MSG-001");

        transport.acknowledge("MSG-001").unwrap();

        let acked = transport.acknowledged();
        assert_eq!(acked, vec!["MSG-001"]);
    }

    #[test]
    fn pending_count_accuracy() {
        let transport = MemTransport::new();

        assert_eq!(transport.pending_count().unwrap(), 0);

        transport.inject(sample_envelope("A"));
        assert_eq!(transport.pending_count().unwrap(), 1);

        transport.inject(sample_envelope("B"));
        transport.inject(sample_envelope("C"));
        assert_eq!(transport.pending_count().unwrap(), 3);

        transport.receive().unwrap();
        assert_eq!(transport.pending_count().unwrap(), 2);
    }

    #[test]
    fn send_check_outbox() {
        let transport = MemTransport::new();

        transport.send(&sample_envelope("OUT-001")).unwrap();
        transport.send(&sample_envelope("OUT-002")).unwrap();

        let sent = transport.sent();
        assert_eq!(sent.len(), 2);
        assert_eq!(sent[0].message_id, "OUT-001");
        assert_eq!(sent[1].message_id, "OUT-002");
    }

    #[test]
    fn fifo_order() {
        let transport = MemTransport::new();

        transport.inject(sample_envelope("FIRST"));
        transport.inject(sample_envelope("SECOND"));
        transport.inject(sample_envelope("THIRD"));

        let first = transport.receive().unwrap().unwrap();
        assert_eq!(first.message_id, "FIRST");

        let second = transport.receive().unwrap().unwrap();
        assert_eq!(second.message_id, "SECOND");

        let third = transport.receive().unwrap().unwrap();
        assert_eq!(third.message_id, "THIRD");
    }

    #[test]
    fn receive_empty_returns_none() {
        let transport = MemTransport::new();
        let result = transport.receive().unwrap();
        assert!(result.is_none());
    }

    #[test]
    fn acknowledge_tracking() {
        let transport = MemTransport::new();

        assert!(transport.acknowledged().is_empty());

        transport.acknowledge("A").unwrap();
        transport.acknowledge("B").unwrap();
        transport.acknowledge("C").unwrap();

        let acked = transport.acknowledged();
        assert_eq!(acked, vec!["A", "B", "C"]);
    }

    #[test]
    fn clear_resets_all_queues() {
        let transport = MemTransport::new();

        transport.inject(sample_envelope("IN"));
        transport.send(&sample_envelope("OUT")).unwrap();
        transport.acknowledge("ACK").unwrap();

        transport.clear();

        assert_eq!(transport.pending_count().unwrap(), 0);
        assert!(transport.sent().is_empty());
        assert!(transport.acknowledged().is_empty());
    }

    #[test]
    fn transport_name() {
        let transport = MemTransport::new();
        assert_eq!(transport.name(), "mem");
    }

    #[test]
    fn default_is_empty() {
        let transport = MemTransport::default();
        assert_eq!(transport.pending_count().unwrap(), 0);
        assert!(transport.sent().is_empty());
        assert!(transport.acknowledged().is_empty());
    }
}
