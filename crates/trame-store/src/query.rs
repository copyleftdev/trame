use std::fmt::Write as _;

use rusqlite::Connection;

use crate::error::StoreError;
use crate::models::{Direction, InterchangeRecord, InterchangeStatus};

/// Fluent query builder for interchanges.
pub struct Query<'a> {
    conn: &'a Connection,
    status: Option<InterchangeStatus>,
    direction: Option<Direction>,
    sender_id: Option<String>,
    receiver_id: Option<String>,
    transaction_type: Option<String>,
    date_from: Option<String>,
    date_to: Option<String>,
    partner_id: Option<i64>,
    limit: Option<u32>,
    offset: Option<u32>,
}

#[allow(clippy::return_self_not_must_use)]
impl<'a> Query<'a> {
    /// Create a new query with no filters.
    pub fn new(conn: &'a Connection) -> Self {
        Self {
            conn,
            status: None,
            direction: None,
            sender_id: None,
            receiver_id: None,
            transaction_type: None,
            date_from: None,
            date_to: None,
            partner_id: None,
            limit: None,
            offset: None,
        }
    }

    /// Filter by interchange status.
    pub fn status(mut self, s: InterchangeStatus) -> Self {
        self.status = Some(s);
        self
    }

    /// Filter by direction (inbound/outbound).
    pub fn direction(mut self, d: Direction) -> Self {
        self.direction = Some(d);
        self
    }

    /// Filter by sender ID.
    pub fn sender(mut self, id: &str) -> Self {
        self.sender_id = Some(id.to_string());
        self
    }

    /// Filter by receiver ID.
    pub fn receiver(mut self, id: &str) -> Self {
        self.receiver_id = Some(id.to_string());
        self
    }

    /// Filter by transaction type (e.g. "837", "997"). Joins to `transaction_sets`.
    pub fn transaction_type(mut self, t: &str) -> Self {
        self.transaction_type = Some(t.to_string());
        self
    }

    /// Filter by interchange date range (inclusive, ISO/YYMMDD format).
    pub fn date_range(mut self, from: &str, to: &str) -> Self {
        self.date_from = Some(from.to_string());
        self.date_to = Some(to.to_string());
        self
    }

    /// Filter by trading partner ID.
    pub fn partner(mut self, id: i64) -> Self {
        self.partner_id = Some(id);
        self
    }

    /// Limit the number of results.
    pub fn limit(mut self, n: u32) -> Self {
        self.limit = Some(n);
        self
    }

    /// Offset into the result set (for pagination).
    pub fn offset(mut self, n: u32) -> Self {
        self.offset = Some(n);
        self
    }

    /// Execute the query and return matching interchanges.
    pub fn execute(self) -> Result<Vec<InterchangeRecord>, StoreError> {
        let (where_clause, params) = self.build_where();
        let join = if self.transaction_type.is_some() {
            "JOIN transaction_sets ts ON ts.interchange_id = i.id"
        } else {
            ""
        };

        let mut sql = format!(
            "SELECT DISTINCT i.id, i.isa_control_number, i.sender_qualifier, i.sender_id, \
             i.receiver_qualifier, i.receiver_id, i.interchange_date, i.interchange_time, \
             i.version, i.direction, i.status, i.raw_bytes, i.group_count, \
             i.transaction_count, i.error_count, i.created_at, i.updated_at, \
             i.partner_id, i.ack_interchange_id \
             FROM interchanges i {join}"
        );

        if !where_clause.is_empty() {
            sql.push_str(" WHERE ");
            sql.push_str(&where_clause);
        }

        sql.push_str(" ORDER BY i.id DESC");

        if let Some(limit) = self.limit {
            let _ = write!(sql, " LIMIT {limit}");
        }
        if let Some(offset) = self.offset {
            let _ = write!(sql, " OFFSET {offset}");
        }

        let mut stmt = self.conn.prepare(&sql)?;
        let param_refs: Vec<&dyn rusqlite::types::ToSql> =
            params.iter().map(|p| p as &dyn rusqlite::types::ToSql).collect();
        let rows = stmt.query_map(param_refs.as_slice(), row_to_interchange)?;

        let mut results = Vec::new();
        for row in rows {
            results.push(row?);
        }
        Ok(results)
    }

    /// Execute and return just the count.
    pub fn count(self) -> Result<u64, StoreError> {
        let (where_clause, params) = self.build_where();
        let join = if self.transaction_type.is_some() {
            "JOIN transaction_sets ts ON ts.interchange_id = i.id"
        } else {
            ""
        };

        let mut sql = format!("SELECT COUNT(DISTINCT i.id) FROM interchanges i {join}");

        if !where_clause.is_empty() {
            sql.push_str(" WHERE ");
            sql.push_str(&where_clause);
        }

        let param_refs: Vec<&dyn rusqlite::types::ToSql> =
            params.iter().map(|p| p as &dyn rusqlite::types::ToSql).collect();
        let count: u64 = self.conn.query_row(&sql, param_refs.as_slice(), |row| row.get(0))?;
        Ok(count)
    }

    /// Build the WHERE clause and parameter vector.
    fn build_where(&self) -> (String, Vec<String>) {
        let mut conditions = Vec::new();
        let mut params = Vec::new();

        if let Some(status) = &self.status {
            conditions.push("i.status = ?".to_string());
            params.push(status.as_str().to_string());
        }
        if let Some(dir) = &self.direction {
            conditions.push("i.direction = ?".to_string());
            params.push(dir.as_str().to_string());
        }
        if let Some(sender) = &self.sender_id {
            conditions.push("i.sender_id = ?".to_string());
            params.push(sender.clone());
        }
        if let Some(receiver) = &self.receiver_id {
            conditions.push("i.receiver_id = ?".to_string());
            params.push(receiver.clone());
        }
        if let Some(tx_type) = &self.transaction_type {
            conditions.push("ts.transaction_set_id = ?".to_string());
            params.push(tx_type.clone());
        }
        if let Some(from) = &self.date_from {
            conditions.push("i.interchange_date >= ?".to_string());
            params.push(from.clone());
        }
        if let Some(to) = &self.date_to {
            conditions.push("i.interchange_date <= ?".to_string());
            params.push(to.clone());
        }
        if let Some(pid) = &self.partner_id {
            conditions.push("i.partner_id = ?".to_string());
            params.push(pid.to_string());
        }

        (conditions.join(" AND "), params)
    }
}

/// Map a database row to an `InterchangeRecord`.
fn row_to_interchange(row: &rusqlite::Row<'_>) -> rusqlite::Result<InterchangeRecord> {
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
        status: InterchangeStatus::parse_str(&status_str).unwrap_or(InterchangeStatus::Received),
        raw_bytes: row.get(11)?,
        group_count: row.get(12)?,
        transaction_count: row.get(13)?,
        error_count: row.get(14)?,
        created_at: row.get(15)?,
        updated_at: row.get(16)?,
        partner_id: row.get(17)?,
        ack_interchange_id: row.get(18)?,
    })
}
