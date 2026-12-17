//! Catalog entities: tracks, albums, artists and playlists.

use std::time::Duration;

use crate::{AlbumId, ArtistId, PlaylistId, TrackId};

/// A performer credited on tracks and albums.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Artist {
    /// Spotify id.
    pub id: ArtistId,
    /// Display name.
    pub name: String,
}

/// An album or single.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Album {
    /// Spotify id.
    pub id: AlbumId,
    /// Display name.
    pub name: String,
    /// Credited artists, primary first.
    pub artists: Vec<Artist>,
}

/// A playable track.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    /// Spotify id.
    pub id: TrackId,
    /// Display name.
    pub name: String,
    /// Credited artists, primary first.
    pub artists: Vec<Artist>,
    /// Album the track belongs to.
    pub album: Album,
    /// Full length of the track.
    pub duration: Duration,
}

impl Track {
    /// Artist names joined for display, e.g. "Artist A, Artist B".
    pub fn artist_line(&self) -> String {
        self.artists
            .iter()
            .map(|a| a.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// Duration formatted as `m:ss`.
    pub fn duration_label(&self) -> String {
        format_duration(self.duration)
    }
}

/// A user or Spotify playlist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Playlist {
    /// Spotify id.
    pub id: PlaylistId,
    /// Display name.
    pub name: String,
    /// Owner's display name.
    pub owner: String,
    /// Whether the signed-in user owns it (and so may rename or edit it).
    pub owned: bool,
    /// Tracks in playlist order.
    pub track_ids: Vec<TrackId>,
}

/// Formats a duration as `m:ss`.
pub(crate) fn format_duration(duration: Duration) -> String {
    let secs = duration.as_secs();
    format!("{}:{:02}", secs / 60, secs % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_durations() {
        assert_eq!(format_duration(Duration::from_secs(0)), "0:00");
        assert_eq!(format_duration(Duration::from_secs(65)), "1:05");
        assert_eq!(format_duration(Duration::from_secs(3600)), "60:00");
    }
}
