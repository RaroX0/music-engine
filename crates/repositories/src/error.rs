use thiserror::Error;

/// Errors raised by a storage backend.
#[derive(Debug, Error)]
pub enum RepositoryError {
    /// The requested record doesn't exist.
    #[error("{kind} `{id}` not found")]
    NotFound {
        /// Kind of record, e.g. "track".
        kind: &'static str,
        /// The id that was looked up.
        id: String,
    },
    /// The backend failed (I/O, network, database).
    #[error("storage backend failed: {0}")]
    Backend(String),
}
