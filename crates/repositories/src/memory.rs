//! In-memory repositories, used for the wireframe and in tests.

mod sample;

use std::collections::HashMap;
use std::sync::RwLock;

use rusty_models::{Playlist, PlaylistId, Track, TrackId};

use crate::{
    PlaylistRepository, RepositoryError, RepositoryResult, SavedTrackRepository, TrackRepository,
};

pub use sample::sample_catalog;

/// Tracks and playlists held in memory.
#[derive(Debug, Default)]
pub struct InMemoryCatalog {
    tracks: RwLock<HashMap<TrackId, Track>>,
    playlists: RwLock<Vec<Playlist>>,
    saved: RwLock<Vec<TrackId>>,
}

impl InMemoryCatalog {
    /// Builds a catalog from the given records.
    pub fn new(tracks: Vec<Track>, playlists: Vec<Playlist>) -> Self {
        Self {
            tracks: RwLock::new(tracks.into_iter().map(|t| (t.id.clone(), t)).collect()),
            playlists: RwLock::new(playlists),
            saved: RwLock::default(),
        }
    }

    /// Marks these tracks as saved ("liked"), most recent first.
    pub fn with_saved(self, saved: Vec<TrackId>) -> Self {
        Self {
            saved: RwLock::new(saved),
            ..self
        }
    }
}

impl SavedTrackRepository for InMemoryCatalog {
    fn saved_tracks(&self) -> RepositoryResult<Vec<Track>> {
        let ids = self.saved.read().map_err(poisoned)?.clone();
        self.get_many(&ids)
    }
}

fn poisoned<E>(_: E) -> RepositoryError {
    RepositoryError::Backend("in-memory lock poisoned".into())
}

impl TrackRepository for InMemoryCatalog {
    fn get(&self, id: &TrackId) -> RepositoryResult<Track> {
        self.tracks
            .read()
            .map_err(poisoned)?
            .get(id)
            .cloned()
            .ok_or_else(|| RepositoryError::NotFound {
                kind: "track",
                id: id.to_string(),
            })
    }

    fn find_by_text(&self, query: &str) -> RepositoryResult<Vec<Track>> {
        let needle = query.to_lowercase();
        let tracks = self.tracks.read().map_err(poisoned)?;
        let mut found: Vec<Track> = tracks
            .values()
            .filter(|t| {
                t.name.to_lowercase().contains(&needle)
                    || t.album.name.to_lowercase().contains(&needle)
                    || t.artists
                        .iter()
                        .any(|a| a.name.to_lowercase().contains(&needle))
            })
            .cloned()
            .collect();
        // Title matches first, then by id so results are stable.
        found.sort_by_key(|t| (!t.name.to_lowercase().contains(&needle), t.id.clone()));
        Ok(found)
    }
}

impl PlaylistRepository for InMemoryCatalog {
    fn list(&self) -> RepositoryResult<Vec<Playlist>> {
        Ok(self.playlists.read().map_err(poisoned)?.clone())
    }

    fn get(&self, id: &PlaylistId) -> RepositoryResult<Playlist> {
        self.playlists
            .read()
            .map_err(poisoned)?
            .iter()
            .find(|p| &p.id == id)
            .cloned()
            .ok_or_else(|| RepositoryError::NotFound {
                kind: "playlist",
                id: id.to_string(),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_track_is_not_found() {
        let repo = InMemoryCatalog::default();
        let err = TrackRepository::get(&repo, &TrackId::new("nope"));
        assert!(matches!(err, Err(RepositoryError::NotFound { .. })));
    }

    #[test]
    fn text_search_matches_artist_case_insensitively() -> RepositoryResult<()> {
        let repo = sample_catalog();
        let hits = repo.find_by_text("NEON")?;
        assert!(!hits.is_empty());
        Ok(())
    }
}
