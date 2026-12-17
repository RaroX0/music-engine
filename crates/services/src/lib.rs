//! Business logic for Spotify Rusty.
//!
//! Services hold the rules (what "next track" means, how search is ranked,
//! what happens at the end of a queue). They talk to storage only through the
//! repository traits and to audio only through the [`Player`] trait.

mod error;
mod library;
mod playback;
mod player;

pub use error::ServiceError;
pub use library::LibraryService;
pub use playback::{PlaybackService, QueueSnapshot};
pub use player::{Player, PlayerError, PlayerEvent, PlayerEventHandler, SilentPlayer};

/// Result type returned by every service.
pub type ServiceResult<T> = Result<T, ServiceError>;
