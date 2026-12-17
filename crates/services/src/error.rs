use rusty_repositories::RepositoryError;
use thiserror::Error;

use crate::PlayerError;

/// Errors a service can report to the API layer.
#[derive(Debug, Error)]
pub enum ServiceError {
    /// Loading or saving data failed.
    #[error(transparent)]
    Repository(#[from] RepositoryError),
    /// The audio engine failed.
    #[error(transparent)]
    Player(#[from] PlayerError),
    /// The request breaks a business rule.
    #[error("invalid request: {0}")]
    Invalid(String),
    /// Internal state could not be accessed.
    #[error("internal state unavailable")]
    StateUnavailable,
}
