use std::fmt;

/// Errors that can occur during store operations.
#[derive(Debug)]
pub enum StoreError {
    /// `SQLite` error.
    Sqlite(rusqlite::Error),
    /// Duplicate control number.
    DuplicateControlNumber {
        /// The ISA control number that was duplicated.
        isa_control: String,
        /// The ID of the existing interchange with this control number.
        existing_id: i64,
    },
    /// Interchange not found.
    NotFound {
        /// The ID that was not found.
        id: i64,
    },
    /// Invalid state transition.
    InvalidTransition {
        /// The current status.
        from: String,
        /// The attempted target status.
        to: String,
    },
    /// Parse error from trame-wire.
    Parse(String),
    /// Validation error.
    Validation(String),
}

impl From<rusqlite::Error> for StoreError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Sqlite(e)
    }
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Sqlite(e) => write!(f, "sqlite error: {e}"),
            Self::DuplicateControlNumber {
                isa_control,
                existing_id,
            } => write!(
                f,
                "duplicate control number '{isa_control}' (existing id {existing_id})"
            ),
            Self::NotFound { id } => write!(f, "interchange not found: {id}"),
            Self::InvalidTransition { from, to } => {
                write!(f, "invalid status transition: {from} -> {to}")
            }
            Self::Parse(msg) => write!(f, "parse error: {msg}"),
            Self::Validation(msg) => write!(f, "validation error: {msg}"),
        }
    }
}

impl std::error::Error for StoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Sqlite(e) => Some(e),
            _ => None,
        }
    }
}
