//! Raw data access for Spotify Rusty.
//!
//! Each aggregate gets a trait describing how to load and store it. Services
//! depend on these traits only, so storage (in-memory, SQLite, the Spotify Web
//! API) can be swapped without touching business logic. Repositories map data;
//! they never make decisions.

mod error;
pub mod file;
pub mod memory;
mod traits;

pub use error::RepositoryError;
pub use traits::{
    BrowseRepository, PinRepository, PlaylistRepository, SavedTrackRepository, TrackRepository,
};

/// Result type returned by every repository.
pub type RepositoryResult<T> = Result<T, RepositoryError>;
