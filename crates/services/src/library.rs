//! Browsing the user's library and searching the catalog.

use std::sync::Arc;

use rusty_models::{Playlist, PlaylistId, Track};
use rusty_repositories::{PlaylistRepository, SavedTrackRepository, TrackRepository};

use crate::ServiceResult;

/// Most search results shown for one query.
const MAX_SEARCH_RESULTS: usize = 50;

/// Library and search use cases.
pub struct LibraryService {
    tracks: Arc<dyn TrackRepository>,
    playlists: Arc<dyn PlaylistRepository>,
    saved: Arc<dyn SavedTrackRepository>,
}

impl LibraryService {
    /// Creates the service on top of the given repositories.
    pub fn new(
        tracks: Arc<dyn TrackRepository>,
        playlists: Arc<dyn PlaylistRepository>,
        saved: Arc<dyn SavedTrackRepository>,
    ) -> Self {
        Self {
            tracks,
            playlists,
            saved,
        }
    }

    /// Playlists in the user's library, with "Liked Songs" always first.
    pub fn playlists(&self) -> ServiceResult<Vec<Playlist>> {
        let mut list = vec![liked_songs(Vec::new())];
        list.extend(
            self.playlists
                .list()?
                .into_iter()
                .filter(|p| !p.id.is_liked_songs()),
        );
        Ok(list)
    }

    /// A playlist together with its tracks in playlist order. "Liked Songs"
    /// is built from the user's saved tracks.
    pub fn playlist_with_tracks(&self, id: &PlaylistId) -> ServiceResult<(Playlist, Vec<Track>)> {
        if id.is_liked_songs() {
            let tracks = self.saved.saved_tracks()?;
            let playlist = liked_songs(tracks.iter().map(|t| t.id.clone()).collect());
            return Ok((playlist, tracks));
        }
        let playlist = self.playlists.get(id)?;
        let tracks = self.tracks.get_many(&playlist.track_ids)?;
        Ok((playlist, tracks))
    }

    /// Searches tracks. Blank queries return nothing without asking the
    /// catalog; results keep the catalog's relevance order, capped at
    /// [`MAX_SEARCH_RESULTS`].
    pub fn search(&self, query: &str) -> ServiceResult<Vec<Track>> {
        let query = query.trim();
        if query.is_empty() {
            return Ok(Vec::new());
        }
        let mut hits = self.tracks.find_by_text(query)?;
        hits.truncate(MAX_SEARCH_RESULTS);
        Ok(hits)
    }
}

/// The virtual "Liked Songs" playlist.
fn liked_songs(track_ids: Vec<rusty_models::TrackId>) -> Playlist {
    Playlist {
        id: PlaylistId::liked_songs(),
        name: "Liked Songs".into(),
        owner: String::new(),
        track_ids,
    }
}

#[cfg(test)]
mod tests {
    use rusty_repositories::memory::sample_catalog;

    use super::*;

    fn service() -> LibraryService {
        let catalog = Arc::new(sample_catalog());
        LibraryService::new(catalog.clone(), catalog.clone(), catalog)
    }

    #[test]
    fn blank_search_returns_nothing() -> ServiceResult<()> {
        assert!(service().search("   ")?.is_empty());
        Ok(())
    }

    #[test]
    fn search_keeps_catalog_order() -> ServiceResult<()> {
        // The in-memory catalog ranks title matches first.
        let hits = service().search("pin")?;
        assert_eq!(hits.first().map(|t| t.name.as_str()), Some("Pinned"));
        Ok(())
    }

    #[test]
    fn liked_songs_comes_first_and_lists_saved_tracks() -> ServiceResult<()> {
        let svc = service();
        let first = svc.playlists()?.remove(0);
        assert!(first.id.is_liked_songs());
        let (playlist, tracks) = svc.playlist_with_tracks(&first.id)?;
        assert_eq!(playlist.name, "Liked Songs");
        assert_eq!(
            tracks.first().map(|t| t.name.as_str()),
            Some("Clippy Says Hi")
        );
        assert_eq!(playlist.track_ids.len(), tracks.len());
        Ok(())
    }

    #[test]
    fn playlist_tracks_keep_order() -> ServiceResult<()> {
        let svc = service();
        let regular = svc.playlists()?.remove(1);
        let (playlist, tracks) = svc.playlist_with_tracks(&regular.id)?;
        let ids: Vec<_> = tracks.into_iter().map(|t| t.id).collect();
        assert_eq!(ids, playlist.track_ids);
        Ok(())
    }
}
