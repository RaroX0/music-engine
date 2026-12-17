//! Repository implementations backed by Spotify's metadata service.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use futures_util::{StreamExt, stream};
use librespot::core::{SpotifyUri, spotify_id::SpotifyId};
use librespot::metadata::{self as meta, Metadata};
use librespot::protocol::playlist4_external::SelectedListContent;
use protobuf::Message;
use rusty_models::{Album, Artist, Playlist, PlaylistId, Track, TrackId};
use rusty_repositories::{PlaylistRepository, RepositoryError, RepositoryResult, TrackRepository};

use crate::SpotifySession;

/// How many metadata requests run at once.
const CONCURRENCY: usize = 16;

/// Reads the signed-in user's playlists and track metadata from Spotify.
/// Fetched records are memoised so re-opening a playlist is instant.
pub struct SpotifyCatalog {
    spotify: SpotifySession,
    tracks: Mutex<HashMap<TrackId, Track>>,
    playlists: Mutex<Option<Vec<Playlist>>>,
}

impl SpotifyCatalog {
    /// Creates a catalog on top of a connected session.
    pub fn new(spotify: SpotifySession) -> Self {
        Self {
            spotify,
            tracks: Mutex::new(HashMap::new()),
            playlists: Mutex::new(None),
        }
    }

    async fn fetch_track(&self, id: &TrackId) -> RepositoryResult<Track> {
        let uri = track_uri(id)?;
        let track = meta::Track::get(&self.spotify.session, &uri)
            .await
            .map_err(backend)?;
        Ok(map_track(id.clone(), track))
    }

    async fn fetch_playlists(&self) -> RepositoryResult<Vec<Playlist>> {
        let bytes = self
            .spotify
            .session
            .spclient()
            .get_rootlist(0, None)
            .await
            .map_err(backend)?;
        let rootlist = SelectedListContent::parse_from_bytes(&bytes).map_err(backend)?;
        let uris: Vec<SpotifyUri> = rootlist
            .contents
            .items
            .iter()
            .filter_map(|item| SpotifyUri::from_uri(item.uri()).ok())
            .filter(|uri| matches!(uri, SpotifyUri::Playlist { .. }))
            .collect();

        let session = &self.spotify.session;
        let fetched: Vec<Option<Playlist>> = stream::iter(uris)
            .map(|uri| async move {
                match meta::Playlist::get(session, &uri).await {
                    Ok(playlist) => map_playlist(&uri, &playlist),
                    Err(e) => {
                        log::warn!("skipping playlist {uri:?}: {e}");
                        None
                    }
                }
            })
            .buffered(CONCURRENCY)
            .collect()
            .await;
        Ok(fetched.into_iter().flatten().collect())
    }

    fn lock_tracks(&self) -> RepositoryResult<std::sync::MutexGuard<'_, HashMap<TrackId, Track>>> {
        self.tracks.lock().map_err(|_| poisoned())
    }
}

impl TrackRepository for SpotifyCatalog {
    fn get(&self, id: &TrackId) -> RepositoryResult<Track> {
        if let Some(track) = self.lock_tracks()?.get(id) {
            return Ok(track.clone());
        }
        let track = self.spotify.runtime.block_on(self.fetch_track(id))?;
        self.lock_tracks()?.insert(id.clone(), track.clone());
        Ok(track)
    }

    fn get_many(&self, ids: &[TrackId]) -> RepositoryResult<Vec<Track>> {
        let missing: Vec<TrackId> = {
            let known = self.lock_tracks()?;
            ids.iter()
                .filter(|id| !known.contains_key(*id))
                .cloned()
                .collect()
        };
        let fetched: Vec<RepositoryResult<Track>> = self.spotify.runtime.block_on(
            stream::iter(missing.iter())
                .map(|id| self.fetch_track(id))
                .buffer_unordered(CONCURRENCY)
                .collect(),
        );

        let mut known = self.lock_tracks()?;
        for result in fetched {
            match result {
                Ok(track) => {
                    known.insert(track.id.clone(), track);
                }
                // One unavailable track shouldn't hide the whole playlist.
                Err(e) => log::warn!("skipping track: {e}"),
            }
        }
        Ok(ids.iter().filter_map(|id| known.get(id).cloned()).collect())
    }

    fn find_by_text(&self, _query: &str) -> RepositoryResult<Vec<Track>> {
        // Catalog search needs the Web API; it arrives with the search screen.
        Ok(Vec::new())
    }
}

impl PlaylistRepository for SpotifyCatalog {
    fn list(&self) -> RepositoryResult<Vec<Playlist>> {
        if let Some(list) = self.playlists.lock().map_err(|_| poisoned())?.clone() {
            return Ok(list);
        }
        let list = self.spotify.runtime.block_on(self.fetch_playlists())?;
        *self.playlists.lock().map_err(|_| poisoned())? = Some(list.clone());
        Ok(list)
    }

    fn get(&self, id: &PlaylistId) -> RepositoryResult<Playlist> {
        self.list()?
            .into_iter()
            .find(|p| &p.id == id)
            .ok_or_else(|| RepositoryError::NotFound {
                kind: "playlist",
                id: id.to_string(),
            })
    }
}

/// Builds a librespot track URI from our id (a base62 Spotify id).
pub(crate) fn track_uri(id: &TrackId) -> RepositoryResult<SpotifyUri> {
    let id = SpotifyId::from_base62(id.as_str()).map_err(backend)?;
    Ok(SpotifyUri::Track { id })
}

fn base62(uri: &SpotifyUri) -> Option<String> {
    match uri {
        SpotifyUri::Track { id }
        | SpotifyUri::Album { id }
        | SpotifyUri::Artist { id }
        | SpotifyUri::Playlist { id, .. } => id.to_base62().ok(),
        _ => None,
    }
}

fn map_artists(artists: &meta::artist::Artists) -> Vec<Artist> {
    artists
        .0
        .iter()
        .map(|a| Artist {
            id: base62(&a.id).unwrap_or_default().as_str().into(),
            name: a.name.clone(),
        })
        .collect()
}

fn map_track(id: TrackId, track: meta::Track) -> Track {
    Track {
        id,
        name: track.name,
        artists: map_artists(&track.artists),
        album: Album {
            id: base62(&track.album.id).unwrap_or_default().as_str().into(),
            name: track.album.name.clone(),
            artists: map_artists(&track.album.artists),
        },
        duration: Duration::from_millis(u64::try_from(track.duration).unwrap_or(0)),
    }
}

fn map_playlist(uri: &SpotifyUri, playlist: &meta::Playlist) -> Option<Playlist> {
    Some(Playlist {
        id: PlaylistId::new(base62(uri)?),
        name: playlist.name().to_owned(),
        owner: String::new(),
        track_ids: playlist
            .tracks()
            .filter(|uri| matches!(uri, SpotifyUri::Track { .. }))
            .filter_map(base62)
            .map(TrackId::new)
            .collect(),
    })
}

fn backend(e: impl std::fmt::Display) -> RepositoryError {
    RepositoryError::Backend(e.to_string())
}

fn poisoned() -> RepositoryError {
    RepositoryError::Backend("Spotify catalog lock poisoned".into())
}
