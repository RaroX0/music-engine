use rusty_services::ServiceError;
use thiserror::Error;

/// Errors surfaced to front ends.
#[derive(Debug, Error)]
pub enum ApiError {
    /// A service rejected or failed the request.
    #[error(transparent)]
    Service(#[from] ServiceError),
}

/// Result type returned by every API call.
pub type ApiResult<T> = Result<T, ApiError>;
