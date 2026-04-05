use std::fs;
use std::path::{Path, PathBuf};

use crate::error::TransportError;
use crate::transport::{Envelope, Transport};

/// Directory-based EDI transport.
///
/// - **Inbox**: Poll this directory for incoming EDI files.
/// - **Outbox**: Write outgoing EDI files here.
/// - **Archive**: Processed files are moved here after acknowledgment.
/// - **Error**: Files that fail processing go here.
///
/// File naming convention: `{message_id}.edi`
///
/// This is how a huge amount of real-world EDI actually works — a VAN drops
/// files in a directory, and you poll it.
pub struct FileTransport {
    inbox: PathBuf,
    outbox: PathBuf,
    archive: PathBuf,
    error_dir: PathBuf,
}

impl FileTransport {
    /// Create a new `FileTransport` with the given directory paths.
    /// Creates directories if they don't exist.
    pub fn new(
        inbox: impl AsRef<Path>,
        outbox: impl AsRef<Path>,
        archive: impl AsRef<Path>,
        error_dir: impl AsRef<Path>,
    ) -> Result<Self, TransportError> {
        let inbox = inbox.as_ref().to_path_buf();
        let outbox = outbox.as_ref().to_path_buf();
        let archive = archive.as_ref().to_path_buf();
        let error_dir = error_dir.as_ref().to_path_buf();

        fs::create_dir_all(&inbox)?;
        fs::create_dir_all(&outbox)?;
        fs::create_dir_all(&archive)?;
        fs::create_dir_all(&error_dir)?;

        Ok(Self {
            inbox,
            outbox,
            archive,
            error_dir,
        })
    }

    /// Create with a single base directory (creates `inbox/`, `outbox/`,
    /// `archive/`, `error/` subdirectories).
    pub fn with_base_dir(base: impl AsRef<Path>) -> Result<Self, TransportError> {
        let base = base.as_ref();
        Self::new(
            base.join("inbox"),
            base.join("outbox"),
            base.join("archive"),
            base.join("error"),
        )
    }

    /// Move a file to the error directory.
    pub fn move_to_error(&self, message_id: &str) -> Result<(), TransportError> {
        let edi_src = self.inbox.join(format!("{message_id}.edi"));
        let meta_src = self.inbox.join(format!("{message_id}.meta"));

        if edi_src.exists() {
            let edi_dst = self.error_dir.join(format!("{message_id}.edi"));
            fs::rename(&edi_src, &edi_dst)?;
        }
        if meta_src.exists() {
            let meta_dst = self.error_dir.join(format!("{message_id}.meta"));
            fs::rename(&meta_src, &meta_dst)?;
        }
        Ok(())
    }

    /// List all message IDs in the inbox (files with `.edi` extension).
    pub fn list_inbox(&self) -> Result<Vec<String>, TransportError> {
        Self::list_edi_files(&self.inbox)
    }

    /// List all message IDs in the outbox (files with `.edi` extension).
    pub fn list_outbox(&self) -> Result<Vec<String>, TransportError> {
        Self::list_edi_files(&self.outbox)
    }

    /// List `.edi` file stems in a directory, sorted by name for determinism.
    fn list_edi_files(dir: &Path) -> Result<Vec<String>, TransportError> {
        let mut names: Vec<String> = fs::read_dir(dir)?
            .filter_map(|entry| {
                let entry = entry.ok()?;
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) == Some("edi") {
                    path.file_stem()
                        .and_then(|s| s.to_str())
                        .map(String::from)
                } else {
                    None
                }
            })
            .collect();
        names.sort();
        Ok(names)
    }

    /// Read a `.meta` file and parse key-value pairs.
    fn read_meta(path: &Path) -> Option<Vec<(String, String)>> {
        let contents = fs::read_to_string(path).ok()?;
        let pairs = contents
            .lines()
            .filter_map(|line| {
                let (key, value) = line.split_once('=')?;
                Some((key.trim().to_string(), value.trim().to_string()))
            })
            .collect();
        Some(pairs)
    }

    /// Write a `.meta` file with key-value pairs.
    fn write_meta(path: &Path, pairs: &[(String, String)]) -> Result<(), TransportError> {
        let contents: String = pairs
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("\n");
        fs::write(path, contents)?;
        Ok(())
    }

    /// Find the oldest `.edi` file in a directory (by name sort for determinism).
    fn oldest_edi_file(dir: &Path) -> Result<Option<PathBuf>, TransportError> {
        let mut edi_files: Vec<PathBuf> = fs::read_dir(dir)?
            .filter_map(|entry| {
                let entry = entry.ok()?;
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) == Some("edi") {
                    Some(path)
                } else {
                    None
                }
            })
            .collect();
        edi_files.sort();
        Ok(edi_files.into_iter().next())
    }
}

impl Transport for FileTransport {
    fn name(&self) -> &'static str {
        "file"
    }

    fn send(&self, envelope: &Envelope) -> Result<(), TransportError> {
        if envelope.message_id.is_empty() {
            return Err(TransportError::InvalidEnvelope(
                "message_id must not be empty".to_string(),
            ));
        }

        // Write payload to outbox/{message_id}.edi
        let edi_path = self.outbox.join(format!("{}.edi", envelope.message_id));
        fs::write(&edi_path, &envelope.payload)?;

        // Write metadata to outbox/{message_id}.meta
        let meta_path = self.outbox.join(format!("{}.meta", envelope.message_id));
        let mut meta_pairs = vec![
            ("sender".to_string(), envelope.sender.clone()),
            ("receiver".to_string(), envelope.receiver.clone()),
            ("content_type".to_string(), envelope.content_type.clone()),
        ];
        for (k, v) in &envelope.metadata {
            meta_pairs.push((k.clone(), v.clone()));
        }
        Self::write_meta(&meta_path, &meta_pairs)?;

        Ok(())
    }

    fn receive(&self) -> Result<Option<Envelope>, TransportError> {
        let Some(edi_path) = Self::oldest_edi_file(&self.inbox)? else {
            return Ok(None);
        };

        let message_id = edi_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown")
            .to_string();

        let payload = fs::read(&edi_path)?;

        // Try to read corresponding .meta file
        let meta_path = self.inbox.join(format!("{message_id}.meta"));
        let meta_pairs = Self::read_meta(&meta_path).unwrap_or_default();

        let mut sender = String::new();
        let mut receiver = String::new();
        let mut content_type = "application/edi-x12".to_string();
        let mut metadata = Vec::new();

        for (k, v) in meta_pairs {
            match k.as_str() {
                "sender" => sender = v,
                "receiver" => receiver = v,
                "content_type" => content_type = v,
                _ => metadata.push((k, v)),
            }
        }

        // If no meta, try to extract sender/receiver from ISA segment
        if sender.is_empty() || receiver.is_empty() {
            if let Some((isa_sender, isa_receiver)) = extract_isa_ids(&payload) {
                if sender.is_empty() {
                    sender = isa_sender;
                }
                if receiver.is_empty() {
                    receiver = isa_receiver;
                }
            }
        }

        Ok(Some(Envelope {
            message_id,
            sender,
            receiver,
            content_type,
            payload,
            metadata,
        }))
    }

    fn pending_count(&self) -> Result<usize, TransportError> {
        let count = fs::read_dir(&self.inbox)?
            .filter_map(std::result::Result::ok)
            .filter(|entry| {
                entry
                    .path()
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|ext| ext == "edi")
            })
            .count();
        Ok(count)
    }

    fn acknowledge(&self, message_id: &str) -> Result<(), TransportError> {
        let edi_src = self.inbox.join(format!("{message_id}.edi"));
        let meta_src = self.inbox.join(format!("{message_id}.meta"));

        if edi_src.exists() {
            let edi_dst = self.archive.join(format!("{message_id}.edi"));
            fs::rename(&edi_src, &edi_dst)?;
        }
        if meta_src.exists() {
            let meta_dst = self.archive.join(format!("{message_id}.meta"));
            fs::rename(&meta_src, &meta_dst)?;
        }

        Ok(())
    }
}

/// Try to extract sender and receiver IDs from an ISA segment.
///
/// ISA is fixed-width: ISA06 (sender ID) starts at offset 35 (15 chars),
/// ISA08 (receiver ID) starts at offset 54 (15 chars). But this depends
/// on the element separator. We use `trame-wire` to parse properly.
fn extract_isa_ids(payload: &[u8]) -> Option<(String, String)> {
    let parser = trame_wire::Parser::new(payload).ok()?;
    for seg_result in parser {
        let seg = seg_result.ok()?;
        if seg.id_str() == Some("ISA") {
            // ISA06 = element index 6, ISA08 = element index 8
            let sender = seg
                .element_str(6)
                .unwrap_or("")
                .trim()
                .to_string();
            let receiver = seg
                .element_str(8)
                .unwrap_or("")
                .trim()
                .to_string();
            return Some((sender, receiver));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// Create a unique temp directory for test isolation.
    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join("trame_transport_test")
            .join(format!(
                "{name}_{}",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn sample_envelope(id: &str) -> Envelope {
        Envelope {
            message_id: id.to_string(),
            sender: "SENDER01".to_string(),
            receiver: "RECEIVER01".to_string(),
            content_type: "application/edi-x12".to_string(),
            payload: format!("EDI content for {id}").into_bytes(),
            metadata: vec![("key".to_string(), "value".to_string())],
        }
    }

    #[test]
    fn with_base_dir_creates_subdirs() {
        let base = temp_dir("base_dir");
        let transport = FileTransport::with_base_dir(&base).unwrap();
        assert!(base.join("inbox").is_dir());
        assert!(base.join("outbox").is_dir());
        assert!(base.join("archive").is_dir());
        assert!(base.join("error").is_dir());
        assert_eq!(transport.name(), "file");
        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn send_writes_edi_and_meta() {
        let base = temp_dir("send_writes");
        let transport = FileTransport::with_base_dir(&base).unwrap();
        let envelope = sample_envelope("MSG-100");

        transport.send(&envelope).unwrap();

        let edi_path = base.join("outbox/MSG-100.edi");
        let meta_path = base.join("outbox/MSG-100.meta");

        assert!(edi_path.exists());
        assert!(meta_path.exists());

        let edi_content = fs::read_to_string(&edi_path).unwrap();
        assert_eq!(edi_content, "EDI content for MSG-100");

        let meta_content = fs::read_to_string(&meta_path).unwrap();
        assert!(meta_content.contains("sender=SENDER01"));
        assert!(meta_content.contains("receiver=RECEIVER01"));
        assert!(meta_content.contains("content_type=application/edi-x12"));
        assert!(meta_content.contains("key=value"));

        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn receive_reads_from_inbox() {
        let base = temp_dir("receive_reads");
        let transport = FileTransport::with_base_dir(&base).unwrap();

        // Manually place a file in inbox
        fs::write(base.join("inbox/TEST-001.edi"), b"test payload").unwrap();
        fs::write(
            base.join("inbox/TEST-001.meta"),
            "sender=ALICE\nreceiver=BOB\ncontent_type=text/plain",
        )
        .unwrap();

        let envelope = transport.receive().unwrap().unwrap();
        assert_eq!(envelope.message_id, "TEST-001");
        assert_eq!(envelope.sender, "ALICE");
        assert_eq!(envelope.receiver, "BOB");
        assert_eq!(envelope.content_type, "text/plain");
        assert_eq!(envelope.payload, b"test payload");

        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn receive_empty_inbox_returns_none() {
        let base = temp_dir("receive_empty");
        let transport = FileTransport::with_base_dir(&base).unwrap();

        let result = transport.receive().unwrap();
        assert!(result.is_none());

        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn acknowledge_moves_to_archive() {
        let base = temp_dir("ack_archive");
        let transport = FileTransport::with_base_dir(&base).unwrap();

        fs::write(base.join("inbox/ACK-001.edi"), b"payload").unwrap();
        fs::write(base.join("inbox/ACK-001.meta"), "sender=X\nreceiver=Y").unwrap();

        transport.acknowledge("ACK-001").unwrap();

        assert!(!base.join("inbox/ACK-001.edi").exists());
        assert!(!base.join("inbox/ACK-001.meta").exists());
        assert!(base.join("archive/ACK-001.edi").exists());
        assert!(base.join("archive/ACK-001.meta").exists());

        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn pending_count_matches_inbox() {
        let base = temp_dir("pending_count");
        let transport = FileTransport::with_base_dir(&base).unwrap();

        assert_eq!(transport.pending_count().unwrap(), 0);

        fs::write(base.join("inbox/A.edi"), b"a").unwrap();
        assert_eq!(transport.pending_count().unwrap(), 1);

        fs::write(base.join("inbox/B.edi"), b"b").unwrap();
        fs::write(base.join("inbox/C.edi"), b"c").unwrap();
        assert_eq!(transport.pending_count().unwrap(), 3);

        // .meta files should not be counted
        fs::write(base.join("inbox/A.meta"), b"meta").unwrap();
        assert_eq!(transport.pending_count().unwrap(), 3);

        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn move_to_error_moves_files() {
        let base = temp_dir("move_error");
        let transport = FileTransport::with_base_dir(&base).unwrap();

        fs::write(base.join("inbox/ERR-001.edi"), b"bad data").unwrap();
        fs::write(base.join("inbox/ERR-001.meta"), "sender=X").unwrap();

        transport.move_to_error("ERR-001").unwrap();

        assert!(!base.join("inbox/ERR-001.edi").exists());
        assert!(!base.join("inbox/ERR-001.meta").exists());
        assert!(base.join("error/ERR-001.edi").exists());
        assert!(base.join("error/ERR-001.meta").exists());

        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn list_inbox_and_outbox() {
        let base = temp_dir("list_dirs");
        let transport = FileTransport::with_base_dir(&base).unwrap();

        fs::write(base.join("inbox/Z.edi"), b"z").unwrap();
        fs::write(base.join("inbox/A.edi"), b"a").unwrap();
        fs::write(base.join("inbox/M.edi"), b"m").unwrap();
        // .meta should not appear in list
        fs::write(base.join("inbox/Z.meta"), b"meta").unwrap();

        let inbox = transport.list_inbox().unwrap();
        assert_eq!(inbox, vec!["A", "M", "Z"]);

        fs::write(base.join("outbox/OUT-1.edi"), b"o1").unwrap();
        let outbox = transport.list_outbox().unwrap();
        assert_eq!(outbox, vec!["OUT-1"]);

        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn round_trip_between_transports() {
        let base_a = temp_dir("round_trip_a");
        let base_b = temp_dir("round_trip_b");
        let transport_a = FileTransport::with_base_dir(&base_a).unwrap();
        let transport_b = FileTransport::with_base_dir(&base_b).unwrap();

        // Send from A
        let envelope = sample_envelope("RT-001");
        transport_a.send(&envelope).unwrap();

        // Simulate VAN: copy from A's outbox to B's inbox
        fs::copy(
            base_a.join("outbox/RT-001.edi"),
            base_b.join("inbox/RT-001.edi"),
        )
        .unwrap();
        fs::copy(
            base_a.join("outbox/RT-001.meta"),
            base_b.join("inbox/RT-001.meta"),
        )
        .unwrap();

        // Receive at B
        let received = transport_b.receive().unwrap().unwrap();
        assert_eq!(received.message_id, "RT-001");
        assert_eq!(received.sender, "SENDER01");
        assert_eq!(received.receiver, "RECEIVER01");
        assert_eq!(received.payload, b"EDI content for RT-001");

        // Acknowledge at B
        transport_b.acknowledge("RT-001").unwrap();
        assert_eq!(transport_b.pending_count().unwrap(), 0);
        assert!(base_b.join("archive/RT-001.edi").exists());

        fs::remove_dir_all(&base_a).ok();
        fs::remove_dir_all(&base_b).ok();
    }

    #[test]
    fn receive_without_meta_extracts_isa() {
        let base = temp_dir("receive_isa");
        let transport = FileTransport::with_base_dir(&base).unwrap();

        // Write a valid ISA segment to inbox
        let isa = b"ISA*00*          *00*          *ZZ*SENDER         *ZZ*RECEIVER       *210901*1234*U*00401*000000001*0*P*:~IEA*0*000000001~";
        fs::write(base.join("inbox/ISA-001.edi"), isa).unwrap();

        let envelope = transport.receive().unwrap().unwrap();
        assert_eq!(envelope.message_id, "ISA-001");
        assert_eq!(envelope.sender, "SENDER");
        assert_eq!(envelope.receiver, "RECEIVER");
        assert_eq!(envelope.content_type, "application/edi-x12");

        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn send_empty_message_id_rejected() {
        let base = temp_dir("empty_id");
        let transport = FileTransport::with_base_dir(&base).unwrap();

        let envelope = Envelope {
            message_id: String::new(),
            sender: "S".to_string(),
            receiver: "R".to_string(),
            content_type: "text/plain".to_string(),
            payload: vec![],
            metadata: vec![],
        };

        let result = transport.send(&envelope);
        assert!(result.is_err());

        fs::remove_dir_all(&base).ok();
    }
}
