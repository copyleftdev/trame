#![forbid(unsafe_code)]
//! EDI transport protocol implementations.
//!
//! Provides AS2 client/server for EDI message exchange with MDN receipt
//! handling, and SFTP client for VAN connectivity. All transport operations
//! are async and support deterministic testing via trame-dst I/O abstractions.
