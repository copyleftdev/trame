use rusqlite::Connection;

use crate::error::StoreError;

/// Current schema version.
pub const SCHEMA_VERSION: u32 = 1;

/// Initialize the database schema (create tables if not exist).
pub fn initialize(conn: &Connection) -> Result<(), StoreError> {
    conn.execute_batch("PRAGMA journal_mode=WAL;")?;
    conn.execute_batch("PRAGMA foreign_keys=ON;")?;
    conn.execute_batch("PRAGMA synchronous=NORMAL;")?;

    conn.execute_batch(SCHEMA_V1)?;

    Ok(())
}

const SCHEMA_V1: &str = r"
CREATE TABLE IF NOT EXISTS trading_partners (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    name        TEXT NOT NULL,
    qualifier   TEXT NOT NULL,
    identifier  TEXT NOT NULL,
    direction   TEXT NOT NULL DEFAULT 'inbound' CHECK(direction IN ('inbound', 'outbound', 'both')),
    active      INTEGER NOT NULL DEFAULT 1,
    notes       TEXT,
    created_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_partner_id
    ON trading_partners(qualifier, identifier, direction);

CREATE TABLE IF NOT EXISTS interchanges (
    id                  INTEGER PRIMARY KEY AUTOINCREMENT,
    isa_control_number  TEXT NOT NULL,
    sender_qualifier    TEXT NOT NULL,
    sender_id           TEXT NOT NULL,
    receiver_qualifier  TEXT NOT NULL,
    receiver_id         TEXT NOT NULL,
    interchange_date    TEXT NOT NULL,
    interchange_time    TEXT NOT NULL,
    version             TEXT NOT NULL,
    direction           TEXT NOT NULL CHECK(direction IN ('inbound', 'outbound')),
    status              TEXT NOT NULL DEFAULT 'received'
                        CHECK(status IN ('received','validated','acknowledged','processed','rejected','archived')),
    raw_bytes           BLOB NOT NULL,
    group_count         INTEGER NOT NULL DEFAULT 0,
    transaction_count   INTEGER NOT NULL DEFAULT 0,
    error_count         INTEGER NOT NULL DEFAULT 0,
    partner_id          INTEGER REFERENCES trading_partners(id),
    ack_interchange_id  INTEGER REFERENCES interchanges(id),
    created_at          TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    updated_at          TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_isa_control
    ON interchanges(isa_control_number, sender_id, receiver_id, direction);

CREATE INDEX IF NOT EXISTS idx_interchange_status ON interchanges(status);
CREATE INDEX IF NOT EXISTS idx_interchange_date ON interchanges(interchange_date);
CREATE INDEX IF NOT EXISTS idx_interchange_partner ON interchanges(partner_id);
CREATE INDEX IF NOT EXISTS idx_interchange_sender ON interchanges(sender_id);
CREATE INDEX IF NOT EXISTS idx_interchange_receiver ON interchanges(receiver_id);

CREATE TABLE IF NOT EXISTS functional_groups (
    id                  INTEGER PRIMARY KEY AUTOINCREMENT,
    interchange_id      INTEGER NOT NULL REFERENCES interchanges(id) ON DELETE CASCADE,
    gs_control_number   TEXT NOT NULL,
    functional_id       TEXT NOT NULL,
    version             TEXT NOT NULL,
    transaction_count   INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_group_interchange ON functional_groups(interchange_id);

CREATE TABLE IF NOT EXISTS transaction_sets (
    id                  INTEGER PRIMARY KEY AUTOINCREMENT,
    group_id            INTEGER NOT NULL REFERENCES functional_groups(id) ON DELETE CASCADE,
    interchange_id      INTEGER NOT NULL REFERENCES interchanges(id) ON DELETE CASCADE,
    st_control_number   TEXT NOT NULL,
    transaction_set_id  TEXT NOT NULL,
    segment_count       INTEGER NOT NULL DEFAULT 0,
    implementation_ref  TEXT
);

CREATE INDEX IF NOT EXISTS idx_txn_interchange ON transaction_sets(interchange_id);
CREATE INDEX IF NOT EXISTS idx_txn_group ON transaction_sets(group_id);
CREATE INDEX IF NOT EXISTS idx_txn_type ON transaction_sets(transaction_set_id);

CREATE TABLE IF NOT EXISTS audit_log (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    interchange_id  INTEGER REFERENCES interchanges(id) ON DELETE SET NULL,
    action          TEXT NOT NULL,
    detail          TEXT,
    created_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE INDEX IF NOT EXISTS idx_audit_interchange ON audit_log(interchange_id);
CREATE INDEX IF NOT EXISTS idx_audit_action ON audit_log(action);
CREATE INDEX IF NOT EXISTS idx_audit_date ON audit_log(created_at);

CREATE TABLE IF NOT EXISTS ack_correlations (
    id                      INTEGER PRIMARY KEY AUTOINCREMENT,
    original_interchange_id INTEGER NOT NULL REFERENCES interchanges(id) ON DELETE CASCADE,
    ack_interchange_id      INTEGER NOT NULL REFERENCES interchanges(id) ON DELETE CASCADE,
    ack_type                TEXT NOT NULL CHECK(ack_type IN ('997', '999')),
    accepted                INTEGER NOT NULL DEFAULT 0,
    created_at              TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE INDEX IF NOT EXISTS idx_ack_original ON ack_correlations(original_interchange_id);
CREATE INDEX IF NOT EXISTS idx_ack_ack ON ack_correlations(ack_interchange_id);

CREATE TABLE IF NOT EXISTS schema_version (
    version INTEGER NOT NULL
);

INSERT OR IGNORE INTO schema_version(version) VALUES (1);
";
