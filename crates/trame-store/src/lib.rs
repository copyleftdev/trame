#![forbid(unsafe_code)]
//! SQLite-backed EDI interchange storage, tracking, and audit.
//!
//! `trame-store` provides persistent storage for X12 interchanges with:
//! - **Interchange lifecycle** -- Received -> Validated -> Acknowledged -> Processed/Rejected
//! - **Control number dedup** -- prevents reprocessing of duplicate ISA13/GS06/ST02
//! - **Trading partner registry** -- named sender/receiver pairs with config
//! - **Ack correlation** -- links 997/999 responses to original interchanges
//! - **Audit trail** -- timestamped record of all operations
//! - **Querying** -- by partner, date range, transaction type, status
//!
//! Built on `SQLite` (bundled, no runtime dependency) with WAL mode for
//! concurrent read access.

pub mod error;
pub mod models;
pub mod query;
pub mod schema;
pub mod store;

pub use error::StoreError;
pub use models::*;
pub use query::Query;
pub use store::Store;
