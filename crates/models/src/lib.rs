//! Core models for Spotify Rusty.
//!
//! Plain data types shared by every layer. Nothing here does I/O, runs async
//! code or knows about storage or the UI.

mod catalog;
mod ids;
mod playback;

pub use catalog::{Album, AlbumDetails, Artist, ArtistDetails, Playlist, Track};
pub use ids::{AlbumId, ArtistId, PlaylistId, TrackId};
pub use playback::{PlaybackContext, PlaybackState, RepeatMode};
