//! Browsing the user's library and searching the catalog.

use std::sync::Arc;

use rusty_models::{Playlist, PlaylistId, Track};
use rusty_repositories::{PlaylistRepository, TrackRepository};

use crate::ServiceResult;

/// Library and search use cases.
pub struct LibraryService {
    tracks: Arc<dyn TrackRepository>,
    playlists: Arc<dyn PlaylistRepository>,
}

impl LibraryService {
    /// Creates the service on top of the given repositories.
    pub fn new(tracks: Arc<dyn TrackRepository>, playlists: Arc<dyn PlaylistRepository>) -> Self {
        Self { tracks, playlists }
    }

    /// Playlists in the user's library.
    pub fn playlists(&self) -> ServiceResult<Vec<Playlist>> {
        Ok(self.playlists.list()?)
    }

    /// A playlist together with its tracks in playlist order.
    pub fn playlist_with_tracks(&self, id: &PlaylistId) -> ServiceResult<(Playlist, Vec<Track>)> {
        let playlist = self.playlists.get(id)?;
        let tracks = self.tracks.get_many(&playlist.track_ids)?;
        Ok((playlist, tracks))
    }

    /// Searches tracks. Blank queries return nothing; tracks whose title
    /// matches rank above artist or album matches.
    pub fn search(&self, query: &str) -> ServiceResult<Vec<Track>> {
        let query = query.trim();
        if query.is_empty() {
            return Ok(Vec::new());
        }
        let needle = query.to_lowercase();
        let mut hits = self.tracks.find_by_text(query)?;
        hits.sort_by_key(|t| !t.name.to_lowercase().contains(&needle));
        Ok(hits)
    }
}

#[cfg(test)]
mod tests {
    use rusty_repositories::memory::sample_catalog;

    use super::*;

    fn service() -> LibraryService {
        let catalog = Arc::new(sample_catalog());
        LibraryService::new(catalog.clone(), catalog)
    }

    #[test]
    fn blank_search_returns_nothing() -> ServiceResult<()> {
        assert!(service().search("   ")?.is_empty());
        Ok(())
    }

    #[test]
    fn title_matches_rank_first() -> ServiceResult<()> {
        // "pin" matches the title "Pinned" and nothing else ranks above it.
        let hits = service().search("pin")?;
        assert_eq!(hits.first().map(|t| t.name.as_str()), Some("Pinned"));
        Ok(())
    }

    #[test]
    fn playlist_tracks_keep_order() -> ServiceResult<()> {
        let svc = service();
        let first = svc.playlists()?.remove(0);
        let (playlist, tracks) = svc.playlist_with_tracks(&first.id)?;
        let ids: Vec<_> = tracks.into_iter().map(|t| t.id).collect();
        assert_eq!(ids, playlist.track_ids);
        Ok(())
    }
}
