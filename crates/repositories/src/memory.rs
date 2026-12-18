//! In-memory repositories, used for the wireframe and in tests.

mod sample;

use std::collections::HashMap;
use std::sync::RwLock;

use rusty_models::{
    AlbumDetails, AlbumId, ArtistDetails, ArtistId, Playlist, PlaylistId, Track, TrackId,
};

use crate::{
    BrowseRepository, PinRepository, PlaylistRepository, RepositoryError, RepositoryResult,
    SavedTrackRepository, TrackRepository,
};

pub use sample::sample_catalog;

/// Tracks and playlists held in memory.
#[derive(Debug, Default)]
pub struct InMemoryCatalog {
    tracks: RwLock<HashMap<TrackId, Track>>,
    playlists: RwLock<Vec<Playlist>>,
    saved: RwLock<Vec<TrackId>>,
    pinned: RwLock<Vec<PlaylistId>>,
    created: RwLock<usize>,
}

impl InMemoryCatalog {
    /// Builds a catalog from the given records.
    pub fn new(tracks: Vec<Track>, playlists: Vec<Playlist>) -> Self {
        Self {
            tracks: RwLock::new(tracks.into_iter().map(|t| (t.id.clone(), t)).collect()),
            playlists: RwLock::new(playlists),
            saved: RwLock::default(),
            pinned: RwLock::default(),
            created: RwLock::default(),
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

    fn save(&self, track: &Track) -> RepositoryResult<()> {
        self.tracks
            .write()
            .map_err(poisoned)?
            .entry(track.id.clone())
            .or_insert_with(|| track.clone());
        let mut saved = self.saved.write().map_err(poisoned)?;
        saved.retain(|id| id != &track.id);
        saved.insert(0, track.id.clone());
        Ok(())
    }

    fn unsave(&self, id: &TrackId) -> RepositoryResult<()> {
        self.saved.write().map_err(poisoned)?.retain(|s| s != id);
        Ok(())
    }
}

impl BrowseRepository for InMemoryCatalog {
    fn album(&self, id: &AlbumId) -> RepositoryResult<AlbumDetails> {
        let tracks = self.tracks.read().map_err(poisoned)?;
        let mut songs: Vec<Track> = tracks
            .values()
            .filter(|t| &t.album.id == id)
            .cloned()
            .collect();
        songs.sort_by(|a, b| a.id.cmp(&b.id));
        let album =
            songs
                .first()
                .map(|t| t.album.clone())
                .ok_or_else(|| RepositoryError::NotFound {
                    kind: "album",
                    id: id.to_string(),
                })?;
        Ok(AlbumDetails {
            album,
            kind: "Album".into(),
            tracks: songs,
        })
    }

    fn artist(&self, id: &ArtistId) -> RepositoryResult<ArtistDetails> {
        let tracks = self.tracks.read().map_err(poisoned)?;
        let mut songs: Vec<Track> = tracks
            .values()
            .filter(|t| t.artists.iter().any(|a| &a.id == id))
            .cloned()
            .collect();
        songs.sort_by(|a, b| a.id.cmp(&b.id));
        let artist = songs
            .iter()
            .flat_map(|t| t.artists.iter())
            .find(|a| &a.id == id)
            .cloned()
            .ok_or_else(|| RepositoryError::NotFound {
                kind: "artist",
                id: id.to_string(),
            })?;
        let mut albums: Vec<_> = songs.iter().map(|t| t.album.clone()).collect();
        albums.dedup_by(|a, b| a.id == b.id);
        Ok(ArtistDetails {
            artist,
            portrait: None,
            top_tracks: songs,
            albums,
            singles: Vec::new(),
        })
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
            .ok_or_else(|| not_found(id))
    }

    fn create(&self, name: &str) -> RepositoryResult<Playlist> {
        let mut created = self.created.write().map_err(poisoned)?;
        *created += 1;
        let playlist = Playlist {
            id: PlaylistId::new(format!("new-{created}")),
            name: name.to_owned(),
            owner: "you".to_owned(),
            owned: true,
            track_ids: Vec::new(),
        };
        self.playlists
            .write()
            .map_err(poisoned)?
            .insert(0, playlist.clone());
        Ok(playlist)
    }

    fn rename(&self, id: &PlaylistId, name: &str) -> RepositoryResult<()> {
        self.edit(id, |p| p.name = name.to_owned())
    }

    fn remove_from_library(&self, id: &PlaylistId) -> RepositoryResult<()> {
        let mut playlists = self.playlists.write().map_err(poisoned)?;
        let before = playlists.len();
        playlists.retain(|p| &p.id != id);
        if playlists.len() == before {
            return Err(not_found(id));
        }
        Ok(())
    }

    fn add_tracks(&self, id: &PlaylistId, tracks: &[TrackId]) -> RepositoryResult<()> {
        self.edit(id, |p| p.track_ids.extend_from_slice(tracks))
    }

    fn remove_tracks(&self, id: &PlaylistId, tracks: &[TrackId]) -> RepositoryResult<()> {
        self.edit(id, |p| p.track_ids.retain(|t| !tracks.contains(t)))
    }
}

impl InMemoryCatalog {
    fn edit(&self, id: &PlaylistId, f: impl FnOnce(&mut Playlist)) -> RepositoryResult<()> {
        let mut playlists = self.playlists.write().map_err(poisoned)?;
        let playlist = playlists
            .iter_mut()
            .find(|p| &p.id == id)
            .ok_or_else(|| not_found(id))?;
        f(playlist);
        Ok(())
    }
}

impl PinRepository for InMemoryCatalog {
    fn pinned(&self) -> RepositoryResult<Vec<PlaylistId>> {
        Ok(self.pinned.read().map_err(poisoned)?.clone())
    }

    fn set_pinned(&self, pinned: &[PlaylistId]) -> RepositoryResult<()> {
        *self.pinned.write().map_err(poisoned)? = pinned.to_vec();
        Ok(())
    }
}

fn not_found(id: &PlaylistId) -> RepositoryError {
    RepositoryError::NotFound {
        kind: "playlist",
        id: id.to_string(),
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
