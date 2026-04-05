use rusqlite::Connection;

use crate::error::StoreError;
use crate::models::{
    AckCorrelation, AuditEntry, Direction, GroupRecord, InterchangeRecord, InterchangeStatus,
    TradingPartner, TransactionRecord,
};
use crate::query::Query;
use crate::schema;

/// The main EDI interchange store.
pub struct Store {
    conn: Connection,
}

impl Store {
    /// Open or create a store at the given path.
    pub fn open(path: &str) -> Result<Self, StoreError> {
        let conn = Connection::open(path)?;
        schema::initialize(&conn)?;
        Ok(Self { conn })
    }

    /// Open an in-memory store (for testing).
    pub fn in_memory() -> Result<Self, StoreError> {
        let conn = Connection::open_in_memory()?;
        schema::initialize(&conn)?;
        Ok(Self { conn })
    }

    // ========================================================================
    // Interchange CRUD
    // ========================================================================

    /// Receive a raw X12 interchange. Parses it, stores it, returns the record.
    ///
    /// Returns `DuplicateControlNumber` if ISA13 + sender + receiver + direction
    /// already exists.
    #[allow(clippy::too_many_lines)]
    pub fn receive(&self, raw: &[u8], direction: Direction) -> Result<InterchangeRecord, StoreError> {
        let interchanges = trame_wire::parse_interchanges(raw)
            .map_err(|e| StoreError::Parse(e.to_string()))?;

        if interchanges.is_empty() {
            return Err(StoreError::Parse("no interchange found in input".into()));
        }

        let ic = &interchanges[0];
        let isa = &ic.isa;

        let sender_qualifier = bytes_to_string(isa.sender_qualifier);
        let sender_id = bytes_to_trimmed_string(isa.sender_id);
        let receiver_qualifier = bytes_to_string(isa.receiver_qualifier);
        let receiver_id = bytes_to_trimmed_string(isa.receiver_id);
        let control_number = bytes_to_trimmed_string(isa.control_number);
        let interchange_date = bytes_to_string(isa.date);
        let interchange_time = bytes_to_string(isa.time);
        let version = bytes_to_string(isa.version);

        // Check for duplicate control number.
        if let Some(existing_id) =
            self.control_number_exists(&control_number, &sender_id, &receiver_id, direction)?
        {
            return Err(StoreError::DuplicateControlNumber {
                isa_control: control_number,
                existing_id,
            });
        }

        // Count groups and transactions.
        #[allow(clippy::cast_possible_truncation)]
        let group_count = ic.groups.len() as u32;
        #[allow(clippy::cast_possible_truncation)]
        let transaction_count: u32 = ic
            .groups
            .iter()
            .map(|g| g.transaction_sets.len() as u32)
            .sum();

        // Auto-match trading partner.
        let partner_id = self.find_partner_id(&sender_qualifier, &sender_id, direction)?;

        // Use a transaction for atomicity.
        self.conn.execute_batch("BEGIN")?;

        let insert_result = (|| -> Result<InterchangeRecord, StoreError> {
            self.conn.execute(
                "INSERT INTO interchanges \
                 (isa_control_number, sender_qualifier, sender_id, receiver_qualifier, \
                  receiver_id, interchange_date, interchange_time, version, direction, \
                  status, raw_bytes, group_count, transaction_count, error_count, partner_id) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
                rusqlite::params![
                    control_number,
                    sender_qualifier,
                    sender_id,
                    receiver_qualifier,
                    receiver_id,
                    interchange_date,
                    interchange_time,
                    version,
                    direction.as_str(),
                    InterchangeStatus::Received.as_str(),
                    raw,
                    group_count,
                    transaction_count,
                    0_u32,
                    partner_id,
                ],
            )?;

            let interchange_id = self.conn.last_insert_rowid();

            // Insert functional groups and transaction sets.
            for group in &ic.groups {
                let gs_control = bytes_to_string(group.gs.control_number);
                let functional_id = bytes_to_string(group.gs.functional_id);
                let gs_version = bytes_to_string(group.gs.version);
                #[allow(clippy::cast_possible_truncation)]
                let gs_tx_count = group.transaction_sets.len() as u32;

                self.conn.execute(
                    "INSERT INTO functional_groups \
                     (interchange_id, gs_control_number, functional_id, version, transaction_count) \
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    rusqlite::params![
                        interchange_id,
                        gs_control,
                        functional_id,
                        gs_version,
                        gs_tx_count,
                    ],
                )?;

                let group_id = self.conn.last_insert_rowid();

                for txn in &group.transaction_sets {
                    let st_control = bytes_to_string(txn.st.control_number);
                    let ts_id = bytes_to_string(txn.st.transaction_set_id);
                    #[allow(clippy::cast_possible_truncation)]
                    let seg_count = (txn.segments.len() + 2) as u32; // ST + body + SE
                    let impl_ref = txn
                        .st
                        .implementation_ref
                        .map(|b| String::from_utf8_lossy(b).to_string());

                    self.conn.execute(
                        "INSERT INTO transaction_sets \
                         (group_id, interchange_id, st_control_number, transaction_set_id, \
                          segment_count, implementation_ref) \
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                        rusqlite::params![
                            group_id,
                            interchange_id,
                            st_control,
                            ts_id,
                            seg_count,
                            impl_ref,
                        ],
                    )?;
                }
            }

            // Log audit entry.
            self.conn.execute(
                "INSERT INTO audit_log (interchange_id, action, detail) VALUES (?1, ?2, ?3)",
                rusqlite::params![interchange_id, "received", Option::<String>::None],
            )?;

            self.get_interchange(interchange_id)
        })();

        match insert_result {
            Ok(record) => {
                self.conn.execute_batch("COMMIT")?;
                Ok(record)
            }
            Err(e) => {
                let _ = self.conn.execute_batch("ROLLBACK");
                Err(e)
            }
        }
    }

    /// Get an interchange by ID.
    pub fn get_interchange(&self, id: i64) -> Result<InterchangeRecord, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, isa_control_number, sender_qualifier, sender_id, \
             receiver_qualifier, receiver_id, interchange_date, interchange_time, \
             version, direction, status, raw_bytes, group_count, \
             transaction_count, error_count, created_at, updated_at, \
             partner_id, ack_interchange_id \
             FROM interchanges WHERE id = ?1",
        )?;

        stmt.query_row(rusqlite::params![id], |row| {
            let direction_str: String = row.get(9)?;
            let status_str: String = row.get(10)?;

            Ok(InterchangeRecord {
                id: row.get(0)?,
                isa_control_number: row.get(1)?,
                sender_qualifier: row.get(2)?,
                sender_id: row.get(3)?,
                receiver_qualifier: row.get(4)?,
                receiver_id: row.get(5)?,
                interchange_date: row.get(6)?,
                interchange_time: row.get(7)?,
                version: row.get(8)?,
                direction: Direction::parse_str(&direction_str).unwrap_or(Direction::Inbound),
                status: InterchangeStatus::parse_str(&status_str)
                    .unwrap_or(InterchangeStatus::Received),
                raw_bytes: row.get(11)?,
                group_count: row.get(12)?,
                transaction_count: row.get(13)?,
                error_count: row.get(14)?,
                created_at: row.get(15)?,
                updated_at: row.get(16)?,
                partner_id: row.get(17)?,
                ack_interchange_id: row.get(18)?,
            })
        })
        .map_err(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => StoreError::NotFound { id },
            other => StoreError::Sqlite(other),
        })
    }

    /// Get the raw bytes of an interchange.
    pub fn get_raw(&self, id: i64) -> Result<Vec<u8>, StoreError> {
        self.conn
            .query_row(
                "SELECT raw_bytes FROM interchanges WHERE id = ?1",
                rusqlite::params![id],
                |row| row.get(0),
            )
            .map_err(|e| match e {
                rusqlite::Error::QueryReturnedNoRows => StoreError::NotFound { id },
                other => StoreError::Sqlite(other),
            })
    }

    /// Update interchange status (validates state machine transitions).
    ///
    /// Valid transitions:
    /// - Received -> Validated, Rejected
    /// - Validated -> Acknowledged, Processed, Rejected
    /// - Acknowledged -> Processed, Rejected
    /// - Processed -> Archived
    /// - Rejected -> Archived
    pub fn update_status(
        &self,
        id: i64,
        new_status: InterchangeStatus,
    ) -> Result<(), StoreError> {
        let current = self.get_interchange(id)?;
        let allowed = valid_transitions(current.status);

        if !allowed.contains(&new_status) {
            return Err(StoreError::InvalidTransition {
                from: current.status.as_str().to_string(),
                to: new_status.as_str().to_string(),
            });
        }

        self.conn.execute(
            "UPDATE interchanges SET status = ?1, updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE id = ?2",
            rusqlite::params![new_status.as_str(), id],
        )?;

        // Log the transition.
        self.conn.execute(
            "INSERT INTO audit_log (interchange_id, action, detail) VALUES (?1, ?2, ?3)",
            rusqlite::params![
                id,
                new_status.as_str(),
                Some(format!(
                    "{} -> {}",
                    current.status.as_str(),
                    new_status.as_str()
                )),
            ],
        )?;

        Ok(())
    }

    // ========================================================================
    // Control Number Dedup
    // ========================================================================

    /// Check if a control number already exists.
    /// Returns `Some(id)` of the existing interchange, or `None`.
    pub fn control_number_exists(
        &self,
        isa_control: &str,
        sender: &str,
        receiver: &str,
        direction: Direction,
    ) -> Result<Option<i64>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id FROM interchanges \
             WHERE isa_control_number = ?1 AND sender_id = ?2 AND receiver_id = ?3 AND direction = ?4",
        )?;

        let result = stmt.query_row(
            rusqlite::params![isa_control, sender, receiver, direction.as_str()],
            |row| row.get::<_, i64>(0),
        );

        match result {
            Ok(id) => Ok(Some(id)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(StoreError::Sqlite(e)),
        }
    }

    // ========================================================================
    // Trading Partners
    // ========================================================================

    /// Register a trading partner.
    pub fn register_partner(
        &self,
        name: &str,
        qualifier: &str,
        identifier: &str,
        direction: Direction,
    ) -> Result<TradingPartner, StoreError> {
        self.conn.execute(
            "INSERT INTO trading_partners (name, qualifier, identifier, direction) \
             VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![name, qualifier, identifier, direction.as_str()],
        )?;

        let id = self.conn.last_insert_rowid();

        let mut stmt = self.conn.prepare(
            "SELECT id, name, qualifier, identifier, direction, active, created_at, notes \
             FROM trading_partners WHERE id = ?1",
        )?;

        stmt.query_row(rusqlite::params![id], row_to_partner)
            .map_err(StoreError::from)
    }

    /// Get a partner by qualifier + identifier.
    pub fn get_partner(
        &self,
        qualifier: &str,
        identifier: &str,
    ) -> Result<Option<TradingPartner>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, qualifier, identifier, direction, active, created_at, notes \
             FROM trading_partners WHERE qualifier = ?1 AND identifier = ?2",
        )?;

        let result = stmt.query_row(
            rusqlite::params![qualifier, identifier],
            row_to_partner,
        );

        match result {
            Ok(p) => Ok(Some(p)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(StoreError::Sqlite(e)),
        }
    }

    /// List all partners.
    pub fn list_partners(&self) -> Result<Vec<TradingPartner>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, qualifier, identifier, direction, active, created_at, notes \
             FROM trading_partners ORDER BY id",
        )?;

        let rows = stmt.query_map([], row_to_partner)?;
        let mut partners = Vec::new();
        for row in rows {
            partners.push(row?);
        }
        Ok(partners)
    }

    // ========================================================================
    // Acknowledgment Correlation
    // ========================================================================

    /// Link an acknowledgment interchange to its original.
    pub fn correlate_ack(
        &self,
        original_id: i64,
        ack_id: i64,
        ack_type: &str,
        accepted: bool,
    ) -> Result<AckCorrelation, StoreError> {
        self.conn.execute(
            "INSERT INTO ack_correlations \
             (original_interchange_id, ack_interchange_id, ack_type, accepted) \
             VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![original_id, ack_id, ack_type, i32::from(accepted)],
        )?;

        // Also update the original interchange's ack_interchange_id.
        self.conn.execute(
            "UPDATE interchanges SET ack_interchange_id = ?1 WHERE id = ?2",
            rusqlite::params![ack_id, original_id],
        )?;

        let id = self.conn.last_insert_rowid();

        let mut stmt = self.conn.prepare(
            "SELECT id, original_interchange_id, ack_interchange_id, ack_type, accepted, created_at \
             FROM ack_correlations WHERE id = ?1",
        )?;

        stmt.query_row(rusqlite::params![id], |row| {
            let accepted_int: i32 = row.get(4)?;
            Ok(AckCorrelation {
                id: row.get(0)?,
                original_interchange_id: row.get(1)?,
                ack_interchange_id: row.get(2)?,
                ack_type: row.get(3)?,
                accepted: accepted_int != 0,
                created_at: row.get(5)?,
            })
        })
        .map_err(StoreError::from)
    }

    /// Get ack status for an interchange.
    pub fn get_ack_status(&self, interchange_id: i64) -> Result<Option<AckCorrelation>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, original_interchange_id, ack_interchange_id, ack_type, accepted, created_at \
             FROM ack_correlations WHERE original_interchange_id = ?1",
        )?;

        let result = stmt.query_row(rusqlite::params![interchange_id], |row| {
            let accepted_int: i32 = row.get(4)?;
            Ok(AckCorrelation {
                id: row.get(0)?,
                original_interchange_id: row.get(1)?,
                ack_interchange_id: row.get(2)?,
                ack_type: row.get(3)?,
                accepted: accepted_int != 0,
                created_at: row.get(5)?,
            })
        });

        match result {
            Ok(ack) => Ok(Some(ack)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(StoreError::Sqlite(e)),
        }
    }

    // ========================================================================
    // Audit Trail
    // ========================================================================

    /// Log an audit entry.
    pub fn audit(
        &self,
        interchange_id: Option<i64>,
        action: &str,
        detail: Option<&str>,
    ) -> Result<(), StoreError> {
        self.conn.execute(
            "INSERT INTO audit_log (interchange_id, action, detail) VALUES (?1, ?2, ?3)",
            rusqlite::params![interchange_id, action, detail],
        )?;
        Ok(())
    }

    /// Get audit trail for an interchange.
    pub fn get_audit_trail(&self, interchange_id: i64) -> Result<Vec<AuditEntry>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, interchange_id, action, detail, created_at \
             FROM audit_log WHERE interchange_id = ?1 ORDER BY id",
        )?;

        let rows = stmt.query_map(rusqlite::params![interchange_id], |row| {
            Ok(AuditEntry {
                id: row.get(0)?,
                interchange_id: row.get(1)?,
                action: row.get(2)?,
                detail: row.get(3)?,
                created_at: row.get(4)?,
            })
        })?;

        let mut entries = Vec::new();
        for row in rows {
            entries.push(row?);
        }
        Ok(entries)
    }

    // ========================================================================
    // Query
    // ========================================================================

    /// Query interchanges with filters.
    pub fn query(&self) -> Query<'_> {
        Query::new(&self.conn)
    }

    // ========================================================================
    // Stats
    // ========================================================================

    /// Get counts by status.
    pub fn status_counts(&self) -> Result<Vec<(InterchangeStatus, u64)>, StoreError> {
        let mut stmt = self
            .conn
            .prepare("SELECT status, COUNT(*) FROM interchanges GROUP BY status")?;

        let rows = stmt.query_map([], |row| {
            let status_str: String = row.get(0)?;
            let count: u64 = row.get(1)?;
            Ok((status_str, count))
        })?;

        let mut counts = Vec::new();
        for row in rows {
            let (status_str, count) = row?;
            if let Some(status) = InterchangeStatus::parse_str(&status_str) {
                counts.push((status, count));
            }
        }
        Ok(counts)
    }

    /// Get total interchange count.
    pub fn count(&self) -> Result<u64, StoreError> {
        let count: u64 =
            self.conn
                .query_row("SELECT COUNT(*) FROM interchanges", [], |row| row.get(0))?;
        Ok(count)
    }

    // ========================================================================
    // Functional Groups & Transactions
    // ========================================================================

    /// Get functional groups for an interchange.
    pub fn get_groups(&self, interchange_id: i64) -> Result<Vec<GroupRecord>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, interchange_id, gs_control_number, functional_id, version, transaction_count \
             FROM functional_groups WHERE interchange_id = ?1 ORDER BY id",
        )?;

        let rows = stmt.query_map(rusqlite::params![interchange_id], |row| {
            Ok(GroupRecord {
                id: row.get(0)?,
                interchange_id: row.get(1)?,
                gs_control_number: row.get(2)?,
                functional_id: row.get(3)?,
                version: row.get(4)?,
                transaction_count: row.get(5)?,
            })
        })?;

        let mut groups = Vec::new();
        for row in rows {
            groups.push(row?);
        }
        Ok(groups)
    }

    /// Get transaction sets for an interchange.
    pub fn get_transactions(&self, interchange_id: i64) -> Result<Vec<TransactionRecord>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, group_id, interchange_id, st_control_number, transaction_set_id, \
             segment_count, implementation_ref \
             FROM transaction_sets WHERE interchange_id = ?1 ORDER BY id",
        )?;

        let rows = stmt.query_map(rusqlite::params![interchange_id], |row| {
            Ok(TransactionRecord {
                id: row.get(0)?,
                group_id: row.get(1)?,
                interchange_id: row.get(2)?,
                st_control_number: row.get(3)?,
                transaction_set_id: row.get(4)?,
                segment_count: row.get(5)?,
                implementation_ref: row.get(6)?,
            })
        })?;

        let mut txns = Vec::new();
        for row in rows {
            txns.push(row?);
        }
        Ok(txns)
    }

    // ========================================================================
    // Private helpers
    // ========================================================================

    /// Find a matching partner ID by qualifier and identifier.
    fn find_partner_id(
        &self,
        qualifier: &str,
        identifier: &str,
        direction: Direction,
    ) -> Result<Option<i64>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id FROM trading_partners \
             WHERE qualifier = ?1 AND identifier = ?2 AND (direction = ?3 OR direction = 'both') \
             AND active = 1 LIMIT 1",
        )?;

        let result = stmt.query_row(
            rusqlite::params![qualifier, identifier, direction.as_str()],
            |row| row.get::<_, i64>(0),
        );

        match result {
            Ok(id) => Ok(Some(id)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(StoreError::Sqlite(e)),
        }
    }
}

/// Valid status transitions from a given state.
fn valid_transitions(from: InterchangeStatus) -> &'static [InterchangeStatus] {
    match from {
        InterchangeStatus::Received => &[InterchangeStatus::Validated, InterchangeStatus::Rejected],
        InterchangeStatus::Validated => &[
            InterchangeStatus::Acknowledged,
            InterchangeStatus::Processed,
            InterchangeStatus::Rejected,
        ],
        InterchangeStatus::Acknowledged => {
            &[InterchangeStatus::Processed, InterchangeStatus::Rejected]
        }
        InterchangeStatus::Processed | InterchangeStatus::Rejected => {
            &[InterchangeStatus::Archived]
        }
        InterchangeStatus::Archived => &[],
    }
}

/// Convert a byte slice to a `String` via lossy UTF-8.
fn bytes_to_string(b: &[u8]) -> String {
    String::from_utf8_lossy(b).to_string()
}

/// Convert a byte slice to a trimmed `String` via lossy UTF-8.
fn bytes_to_trimmed_string(b: &[u8]) -> String {
    String::from_utf8_lossy(b).trim().to_string()
}

/// Map a database row to a `TradingPartner`.
fn row_to_partner(row: &rusqlite::Row<'_>) -> rusqlite::Result<TradingPartner> {
    let direction_str: String = row.get(4)?;
    let active_int: i32 = row.get(5)?;

    Ok(TradingPartner {
        id: row.get(0)?,
        name: row.get(1)?,
        qualifier: row.get(2)?,
        identifier: row.get(3)?,
        direction: Direction::parse_str(&direction_str).unwrap_or(Direction::Inbound),
        active: active_int != 0,
        created_at: row.get(6)?,
        notes: row.get(7)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use trame_generate::FakeGenerator;

    /// Helper: build a minimal valid X12 interchange as raw bytes.
    fn minimal_x12(sender: &str, receiver: &str, control_number: &str) -> Vec<u8> {
        trame_generate::InterchangeBuilder::new()
            .sender("ZZ", sender)
            .receiver("ZZ", receiver)
            .date("210901")
            .time("1234")
            .controls(trame_generate::envelope::ControlNumbers::starting_at(
                control_number.parse::<u64>().unwrap_or(1),
                1,
                1,
            ))
            .functional_group("HP", sender, receiver, "005010X222A1")
            .transaction("837", |tx| {
                tx.segment("BHT", &["0019", "00", "12345", "20210901", "1234", "CH"]);
                tx.segment(
                    "CLM",
                    &["PATIENT1", "100", "", "", "11:B:1", "Y", "A", "Y", "I"],
                );
            })
            .build()
    }

    /// Helper: build a minimal 997 ack interchange.
    fn minimal_997(sender: &str, receiver: &str, control_number: u64) -> Vec<u8> {
        trame_generate::InterchangeBuilder::new()
            .sender("ZZ", sender)
            .receiver("ZZ", receiver)
            .date("210901")
            .time("1234")
            .controls(trame_generate::envelope::ControlNumbers::starting_at(
                control_number,
                1,
                1,
            ))
            .functional_group("FA", sender, receiver, "005010")
            .transaction("997", |tx| {
                tx.segment("AK1", &["HC", "000000001"]);
                tx.segment("AK9", &["A", "1", "1", "1"]);
            })
            .build()
    }

    // ========================================================================
    // Store basics
    // ========================================================================

    #[test]
    fn test_open_in_memory() {
        let store = Store::in_memory().unwrap();
        // Verify tables exist by querying schema_version.
        let version: u32 = store
            .conn
            .query_row("SELECT version FROM schema_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, 1);
    }

    #[test]
    fn test_receive_and_get() {
        let store = Store::in_memory().unwrap();
        let raw = minimal_x12("SENDER", "RECEIVER", "1");

        let record = store.receive(&raw, Direction::Inbound).unwrap();
        assert_eq!(record.isa_control_number, "000000001");
        assert_eq!(record.sender_qualifier, "ZZ");
        assert_eq!(record.sender_id, "SENDER");
        assert_eq!(record.receiver_id, "RECEIVER");
        assert_eq!(record.status, InterchangeStatus::Received);
        assert_eq!(record.direction, Direction::Inbound);
        assert_eq!(record.group_count, 1);
        assert_eq!(record.transaction_count, 1);
        assert_eq!(record.error_count, 0);
        assert!(record.partner_id.is_none());

        // Get it back.
        let retrieved = store.get_interchange(record.id).unwrap();
        assert_eq!(retrieved.id, record.id);
        assert_eq!(retrieved.isa_control_number, "000000001");
    }

    #[test]
    fn test_duplicate_control_number() {
        let store = Store::in_memory().unwrap();
        let raw = minimal_x12("SENDER", "RECEIVER", "1");

        store.receive(&raw, Direction::Inbound).unwrap();
        let result = store.receive(&raw, Direction::Inbound);
        assert!(result.is_err());
        match result.unwrap_err() {
            StoreError::DuplicateControlNumber { isa_control, .. } => {
                assert_eq!(isa_control, "000000001");
            }
            other => panic!("expected DuplicateControlNumber, got {other:?}"),
        }
    }

    #[test]
    fn test_update_status_lifecycle() {
        let store = Store::in_memory().unwrap();
        let raw = minimal_x12("SENDER", "RECEIVER", "1");
        let record = store.receive(&raw, Direction::Inbound).unwrap();
        let id = record.id;

        // received -> validated
        store
            .update_status(id, InterchangeStatus::Validated)
            .unwrap();
        assert_eq!(
            store.get_interchange(id).unwrap().status,
            InterchangeStatus::Validated
        );

        // validated -> acknowledged
        store
            .update_status(id, InterchangeStatus::Acknowledged)
            .unwrap();
        assert_eq!(
            store.get_interchange(id).unwrap().status,
            InterchangeStatus::Acknowledged
        );

        // acknowledged -> processed
        store
            .update_status(id, InterchangeStatus::Processed)
            .unwrap();
        assert_eq!(
            store.get_interchange(id).unwrap().status,
            InterchangeStatus::Processed
        );

        // processed -> archived
        store
            .update_status(id, InterchangeStatus::Archived)
            .unwrap();
        assert_eq!(
            store.get_interchange(id).unwrap().status,
            InterchangeStatus::Archived
        );
    }

    #[test]
    fn test_invalid_transition() {
        let store = Store::in_memory().unwrap();
        let raw = minimal_x12("SENDER", "RECEIVER", "1");
        let record = store.receive(&raw, Direction::Inbound).unwrap();

        // received -> processed is not valid
        let result = store.update_status(record.id, InterchangeStatus::Processed);
        assert!(result.is_err());
        match result.unwrap_err() {
            StoreError::InvalidTransition { from, to } => {
                assert_eq!(from, "received");
                assert_eq!(to, "processed");
            }
            other => panic!("expected InvalidTransition, got {other:?}"),
        }
    }

    #[test]
    fn test_groups_and_transactions() {
        let store = Store::in_memory().unwrap();
        let raw = minimal_x12("SENDER", "RECEIVER", "1");
        let record = store.receive(&raw, Direction::Inbound).unwrap();

        let groups = store.get_groups(record.id).unwrap();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].functional_id, "HP");
        assert_eq!(groups[0].transaction_count, 1);

        let txns = store.get_transactions(record.id).unwrap();
        assert_eq!(txns.len(), 1);
        assert_eq!(txns[0].transaction_set_id, "837");
        assert_eq!(txns[0].segment_count, 4); // ST + BHT + CLM + SE
    }

    #[test]
    fn test_audit_trail() {
        let store = Store::in_memory().unwrap();
        let raw = minimal_x12("SENDER", "RECEIVER", "1");
        let record = store.receive(&raw, Direction::Inbound).unwrap();

        // receive() logs a "received" entry.
        store
            .update_status(record.id, InterchangeStatus::Validated)
            .unwrap();

        let trail = store.get_audit_trail(record.id).unwrap();
        assert_eq!(trail.len(), 2);
        assert_eq!(trail[0].action, "received");
        assert_eq!(trail[1].action, "validated");
    }

    #[test]
    fn test_get_raw() {
        let store = Store::in_memory().unwrap();
        let raw = minimal_x12("SENDER", "RECEIVER", "1");
        let record = store.receive(&raw, Direction::Inbound).unwrap();

        let retrieved_raw = store.get_raw(record.id).unwrap();
        assert_eq!(retrieved_raw, raw);
    }

    #[test]
    fn test_not_found() {
        let store = Store::in_memory().unwrap();
        let result = store.get_interchange(9999);
        assert!(result.is_err());
        match result.unwrap_err() {
            StoreError::NotFound { id } => assert_eq!(id, 9999),
            other => panic!("expected NotFound, got {other:?}"),
        }
    }

    // ========================================================================
    // Trading partner tests
    // ========================================================================

    #[test]
    fn test_register_partner() {
        let store = Store::in_memory().unwrap();
        let partner = store
            .register_partner("Acme Health", "ZZ", "ACME", Direction::Inbound)
            .unwrap();

        assert_eq!(partner.name, "Acme Health");
        assert_eq!(partner.qualifier, "ZZ");
        assert_eq!(partner.identifier, "ACME");
        assert!(partner.active);

        // Get it back.
        let found = store.get_partner("ZZ", "ACME").unwrap();
        assert!(found.is_some());
        assert_eq!(found.unwrap().name, "Acme Health");
    }

    #[test]
    fn test_list_partners() {
        let store = Store::in_memory().unwrap();
        store
            .register_partner("Acme", "ZZ", "ACME", Direction::Inbound)
            .unwrap();
        store
            .register_partner("Beta Corp", "ZZ", "BETA", Direction::Outbound)
            .unwrap();

        let partners = store.list_partners().unwrap();
        assert_eq!(partners.len(), 2);
    }

    #[test]
    fn test_partner_auto_match() {
        let store = Store::in_memory().unwrap();
        store
            .register_partner("Sender Co", "ZZ", "SENDER", Direction::Inbound)
            .unwrap();

        let raw = minimal_x12("SENDER", "RECEIVER", "1");
        let record = store.receive(&raw, Direction::Inbound).unwrap();

        assert!(record.partner_id.is_some(), "partner_id should be set");
    }

    // ========================================================================
    // Ack correlation tests
    // ========================================================================

    #[test]
    fn test_correlate_ack() {
        let store = Store::in_memory().unwrap();

        // Receive the original interchange.
        let raw_orig = minimal_x12("SENDER", "RECEIVER", "1");
        let original = store.receive(&raw_orig, Direction::Inbound).unwrap();

        // Receive the 997 ack.
        let raw_ack = minimal_997("RECEIVER", "SENDER", 2);
        let ack = store.receive(&raw_ack, Direction::Outbound).unwrap();

        // Correlate them.
        let correlation = store
            .correlate_ack(original.id, ack.id, "997", true)
            .unwrap();
        assert_eq!(correlation.original_interchange_id, original.id);
        assert_eq!(correlation.ack_interchange_id, ack.id);
        assert_eq!(correlation.ack_type, "997");
        assert!(correlation.accepted);

        // Verify get_ack_status.
        let status = store.get_ack_status(original.id).unwrap();
        assert!(status.is_some());
        assert!(status.unwrap().accepted);

        // Verify the original's ack_interchange_id is updated.
        let updated = store.get_interchange(original.id).unwrap();
        assert_eq!(updated.ack_interchange_id, Some(ack.id));
    }

    // ========================================================================
    // Query tests
    // ========================================================================

    #[test]
    fn test_query_by_status() {
        let store = Store::in_memory().unwrap();

        let raw1 = minimal_x12("SENDER1", "RECEIVER", "1");
        let r1 = store.receive(&raw1, Direction::Inbound).unwrap();
        store
            .update_status(r1.id, InterchangeStatus::Validated)
            .unwrap();

        let raw2 = minimal_x12("SENDER2", "RECEIVER", "2");
        store.receive(&raw2, Direction::Inbound).unwrap();

        let validated = store
            .query()
            .status(InterchangeStatus::Validated)
            .execute()
            .unwrap();
        assert_eq!(validated.len(), 1);
        assert_eq!(validated[0].sender_id, "SENDER1");

        let received = store
            .query()
            .status(InterchangeStatus::Received)
            .execute()
            .unwrap();
        assert_eq!(received.len(), 1);
        assert_eq!(received[0].sender_id, "SENDER2");
    }

    #[test]
    fn test_query_by_sender() {
        let store = Store::in_memory().unwrap();

        let raw1 = minimal_x12("ALPHA", "RECEIVER", "1");
        store.receive(&raw1, Direction::Inbound).unwrap();

        let raw2 = minimal_x12("BETA", "RECEIVER", "2");
        store.receive(&raw2, Direction::Inbound).unwrap();

        let results = store.query().sender("ALPHA").execute().unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].sender_id, "ALPHA");
    }

    #[test]
    fn test_query_by_date_range() {
        let store = Store::in_memory().unwrap();

        // This interchange has date "210901" from our helper.
        let raw = minimal_x12("SENDER", "RECEIVER", "1");
        store.receive(&raw, Direction::Inbound).unwrap();

        // Should match.
        let results = store
            .query()
            .date_range("210101", "211231")
            .execute()
            .unwrap();
        assert_eq!(results.len(), 1);

        // Should not match.
        let results = store
            .query()
            .date_range("220101", "221231")
            .execute()
            .unwrap();
        assert_eq!(results.len(), 0);
    }

    #[test]
    fn test_query_by_transaction_type() {
        let store = Store::in_memory().unwrap();

        let raw = minimal_x12("SENDER", "RECEIVER", "1");
        store.receive(&raw, Direction::Inbound).unwrap();

        // Matches: our interchange has an 837.
        let results = store.query().transaction_type("837").execute().unwrap();
        assert_eq!(results.len(), 1);

        // No match.
        let results = store.query().transaction_type("835").execute().unwrap();
        assert_eq!(results.len(), 0);
    }

    #[test]
    fn test_query_limit_offset() {
        let store = Store::in_memory().unwrap();

        for i in 1..=5 {
            let sender = format!("SENDER{i}");
            let raw = minimal_x12(&sender, "RECEIVER", &i.to_string());
            store.receive(&raw, Direction::Inbound).unwrap();
        }

        // Limit 2
        let results = store.query().limit(2).execute().unwrap();
        assert_eq!(results.len(), 2);

        // Offset 3, limit 10 (should get 2 remaining)
        let results = store.query().limit(10).offset(3).execute().unwrap();
        assert_eq!(results.len(), 2);
    }

    #[test]
    fn test_query_count() {
        let store = Store::in_memory().unwrap();

        for i in 1..=3 {
            let sender = format!("SENDER{i}");
            let raw = minimal_x12(&sender, "RECEIVER", &i.to_string());
            store.receive(&raw, Direction::Inbound).unwrap();
        }

        let count = store.query().count().unwrap();
        assert_eq!(count, 3);

        let count = store.query().sender("SENDER1").count().unwrap();
        assert_eq!(count, 1);
    }

    // ========================================================================
    // Stats tests
    // ========================================================================

    #[test]
    fn test_status_counts() {
        let store = Store::in_memory().unwrap();

        let raw1 = minimal_x12("SENDER1", "RECEIVER", "1");
        let r1 = store.receive(&raw1, Direction::Inbound).unwrap();
        store
            .update_status(r1.id, InterchangeStatus::Validated)
            .unwrap();

        let raw2 = minimal_x12("SENDER2", "RECEIVER", "2");
        store.receive(&raw2, Direction::Inbound).unwrap();

        let raw3 = minimal_x12("SENDER3", "RECEIVER", "3");
        let r3 = store.receive(&raw3, Direction::Inbound).unwrap();
        store
            .update_status(r3.id, InterchangeStatus::Rejected)
            .unwrap();

        let counts = store.status_counts().unwrap();
        let received_count = counts
            .iter()
            .find(|(s, _)| *s == InterchangeStatus::Received)
            .map_or(0, |(_, c)| *c);
        let validated_count = counts
            .iter()
            .find(|(s, _)| *s == InterchangeStatus::Validated)
            .map_or(0, |(_, c)| *c);
        let rejected_count = counts
            .iter()
            .find(|(s, _)| *s == InterchangeStatus::Rejected)
            .map_or(0, |(_, c)| *c);

        assert_eq!(received_count, 1);
        assert_eq!(validated_count, 1);
        assert_eq!(rejected_count, 1);
    }

    #[test]
    fn test_count() {
        let store = Store::in_memory().unwrap();
        assert_eq!(store.count().unwrap(), 0);

        let raw = minimal_x12("SENDER", "RECEIVER", "1");
        store.receive(&raw, Direction::Inbound).unwrap();
        assert_eq!(store.count().unwrap(), 1);
    }

    // ========================================================================
    // FakeGenerator integration tests
    // ========================================================================

    #[test]
    fn test_receive_fake_837() {
        let store = Store::in_memory().unwrap();
        let mut faker = FakeGenerator::new(42);
        let raw = faker.fake_837p(3);

        let record = store.receive(&raw, Direction::Inbound).unwrap();
        assert_eq!(record.group_count, 1);
        assert_eq!(record.transaction_count, 1);
        assert_eq!(record.status, InterchangeStatus::Received);
    }

    #[test]
    fn test_receive_fake_997() {
        let store = Store::in_memory().unwrap();
        let mut faker = FakeGenerator::new(42);
        let raw = faker.fake_997();

        let record = store.receive(&raw, Direction::Inbound).unwrap();
        let txns = store.get_transactions(record.id).unwrap();
        assert_eq!(txns.len(), 1);
        assert_eq!(txns[0].transaction_set_id, "997");
    }

    #[test]
    fn test_receive_fake_270() {
        let store = Store::in_memory().unwrap();
        let mut faker = FakeGenerator::new(42);
        let raw = faker.fake_270();

        let record = store.receive(&raw, Direction::Inbound).unwrap();
        let txns = store.get_transactions(record.id).unwrap();
        assert_eq!(txns.len(), 1);
        assert_eq!(txns[0].transaction_set_id, "270");
    }
}
