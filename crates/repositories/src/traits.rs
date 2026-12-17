use rusty_models::{Playlist, PlaylistId, Track, TrackId};

use crate::RepositoryResult;

/// Loads tracks.
pub trait TrackRepository: Send + Sync {
    /// Fetches one track by id.
    fn get(&self, id: &TrackId) -> RepositoryResult<Track>;

    /// Fetches several tracks, preserving the order of `ids`.
    fn get_many(&self, ids: &[TrackId]) -> RepositoryResult<Vec<Track>> {
        ids.iter().map(|id| self.get(id)).collect()
    }

    /// Raw text match over track name, artist and album. No ranking.
    fn find_by_text(&self, query: &str) -> RepositoryResult<Vec<Track>>;
}

/// Loads and stores playlists.
pub trait PlaylistRepository: Send + Sync {
    /// All playlists in the user's library, in library order.
    fn list(&self) -> RepositoryResult<Vec<Playlist>>;

    /// Fetches one playlist by id.
    fn get(&self, id: &PlaylistId) -> RepositoryResult<Playlist>;
}
