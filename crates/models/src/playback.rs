//! Playback state shared between the services and the UI.

use std::time::Duration;

use crate::{AlbumId, ArtistId, PlaylistId, Track};

/// How the queue repeats when it reaches the end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RepeatMode {
    /// Stop after the last track.
    #[default]
    Off,
    /// Start the queue again from the top.
    All,
    /// Repeat the current track.
    One,
}

impl RepeatMode {
    /// The next mode in the Off → All → One cycle.
    pub fn cycle(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::One,
            Self::One => Self::Off,
        }
    }
}

/// Where the current queue came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaybackContext {
    /// Playing from a playlist.
    Playlist(PlaylistId),
    /// Playing an album.
    Album(AlbumId),
    /// Playing an artist's popular songs.
    Artist(ArtistId),
    /// Playing a hand-picked list (search results, single track).
    Adhoc,
}

/// A snapshot of what the player is doing.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PlaybackState {
    /// Track currently loaded, if any.
    pub current: Option<Track>,
    /// Whether audio is playing (false when paused or stopped).
    pub is_playing: bool,
    /// Position within the current track.
    pub position: Duration,
    /// Volume from 0.0 to 1.0.
    pub volume: f32,
    /// Whether the queue is shuffled.
    pub shuffle: bool,
    /// Repeat behaviour.
    pub repeat: RepeatMode,
    /// Whether Spotify's autoplay keeps the music going after the list ends.
    pub autoplay: bool,
    /// Whether the current song was picked by Spotify's autoplay.
    pub autoplaying: bool,
    /// Source of the queue.
    pub context: Option<PlaybackContext>,
    /// Message from the audio engine the user should see (e.g. pairing needed).
    pub notice: Option<String>,
}

impl PlaybackState {
    /// Progress through the current track from 0.0 to 1.0.
    pub fn progress(&self) -> f32 {
        match &self.current {
            Some(track) if !track.duration.is_zero() => {
                (self.position.as_secs_f32() / track.duration.as_secs_f32()).clamp(0.0, 1.0)
            }
            _ => 0.0,
        }
    }

    /// Position formatted as `m:ss`.
    pub fn position_label(&self) -> String {
        crate::catalog::format_duration(self.position)
    }
}
