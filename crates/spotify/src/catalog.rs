//! Repository implementations backed by Spotify's metadata service.

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use futures_util::{StreamExt, stream};
use librespot::core::{SpotifyUri, spotify_id::SpotifyId};
use librespot::metadata::{self as meta, Metadata};
use librespot::protocol::playlist4_external::SelectedListContent;
use protobuf::Message;
use rusty_models::{
    Album, AlbumDetails, AlbumId, Artist, ArtistDetails, ArtistId, Playlist, PlaylistId, Track,
    TrackId,
};
use rusty_repositories::{
    BrowseRepository, PlaylistRepository, RepositoryError, RepositoryResult, SavedTrackRepository,
    TrackRepository,
};

use crate::{SpotifySession, WebApi};

/// How many metadata requests run at once.
const CONCURRENCY: usize = 16;
/// How long a search or Liked Songs waits for the Web API sign-in.
const WEB_SIGN_IN_WAIT: Duration = Duration::from_secs(180);

/// Reads the signed-in user's playlists and track metadata from Spotify.
/// Fetched records are memoised so re-opening a playlist is instant.
pub struct SpotifyCatalog {
    spotify: SpotifySession,
    tracks: Mutex<HashMap<TrackId, Track>>,
    playlists: Mutex<Option<Vec<Playlist>>>,
    web: Mutex<WebState>,
    /// Signalled whenever `web` changes, so callers can wait for sign-in.
    web_changed: Condvar,
    saved: Mutex<Option<Vec<Track>>>,
}

/// Whether search and saved tracks (which need the Web API) can be used yet.
#[derive(Clone)]
pub enum WebState {
    /// No `CLIENT_ID` configured.
    NotConfigured,
    /// Waiting for the Web API sign-in.
    Connecting,
    /// The Web API sign-in failed.
    Failed(String),
    /// Ready to use.
    Ready(Arc<WebApi>),
}

impl SpotifyCatalog {
    /// Creates a catalog on top of a connected session.
    pub fn new(spotify: SpotifySession) -> Self {
        Self {
            spotify,
            tracks: Mutex::new(HashMap::new()),
            playlists: Mutex::new(None),
            web: Mutex::new(WebState::NotConfigured),
            web_changed: Condvar::new(),
            saved: Mutex::new(None),
        }
    }

    /// Records where the Web API connection stands.
    pub fn set_web(&self, state: WebState) {
        if let Ok(mut web) = self.web.lock() {
            *web = state;
        }
        self.web_changed.notify_all();
    }

    /// The user's Spotify display name, once the Web API sign-in is done.
    /// Never waits.
    pub fn display_name(&self) -> Option<String> {
        match &*self.web.lock().ok()? {
            WebState::Ready(web) => web.display_name().map(str::to_owned),
            _ => None,
        }
    }

    /// The Web API client. While its sign-in is still running this waits for
    /// it (callers are on background threads), so the first search or the
    /// Liked Songs list simply loads once the browser step is done.
    fn web(&self) -> RepositoryResult<Arc<WebApi>> {
        let guard = self.web.lock().map_err(|_| poisoned())?;
        let (guard, _) = self
            .web_changed
            .wait_timeout_while(guard, WEB_SIGN_IN_WAIT, |state| {
                matches!(state, WebState::Connecting)
            })
            .map_err(|_| poisoned())?;
        match &*guard {
            WebState::Ready(web) => Ok(web.clone()),
            WebState::Connecting => Err(RepositoryError::Backend(
                "still waiting for the Spotify sign-in for search: accept it in your browser, \
                 then click Liked Songs or search again"
                    .into(),
            )),
            WebState::Failed(e) => Err(RepositoryError::Backend(format!(
                "search sign-in failed: {e}"
            ))),
            WebState::NotConfigured => Err(RepositoryError::Backend(
                "search needs your Spotify developer app: add CLIENT_ID to .env".into(),
            )),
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
        let mut uris: Vec<SpotifyUri> = Vec::new();
        for uri in rootlist
            .contents
            .items
            .iter()
            .filter_map(|item| SpotifyUri::from_uri(item.uri()).ok())
            .filter(|uri| matches!(uri, SpotifyUri::Playlist { .. }))
        {
            // The rootlist can list one playlist twice (e.g. inside a folder
            // and at the top level); show it once.
            if !uris.iter().any(|u| base62(u) == base62(&uri)) {
                uris.push(uri);
            }
        }

        let session = &self.spotify.session;
        let me = self.spotify.username();
        let me = me.as_str();
        let fetched: Vec<Option<Playlist>> = stream::iter(uris)
            .map(|uri| async move {
                match meta::Playlist::get(session, &uri).await {
                    Ok(playlist) => map_playlist(&uri, &playlist, me),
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

    fn find_by_text(&self, query: &str) -> RepositoryResult<Vec<Track>> {
        let found = self.web()?.search_tracks(query).map_err(backend)?;
        let mut known = self.lock_tracks()?;
        for track in &found {
            known.insert(track.id.clone(), track.clone());
        }
        Ok(found)
    }
}

impl SavedTrackRepository for SpotifyCatalog {
    fn saved_tracks(&self) -> RepositoryResult<Vec<Track>> {
        if let Some(saved) = self.saved.lock().map_err(|_| poisoned())?.clone() {
            return Ok(saved);
        }
        let saved = self.web()?.saved_tracks().map_err(backend)?;
        {
            let mut known = self.lock_tracks()?;
            for track in &saved {
                known.insert(track.id.clone(), track.clone());
            }
        }
        *self.saved.lock().map_err(|_| poisoned())? = Some(saved.clone());
        Ok(saved)
    }

    fn save(&self, track: &Track) -> RepositoryResult<()> {
        self.web()?
            .set_track_saved(track.id.as_str(), true)
            .map_err(backend)?;
        if let Some(saved) = self.saved.lock().map_err(|_| poisoned())?.as_mut() {
            saved.retain(|t| t.id != track.id);
            saved.insert(0, track.clone());
        }
        Ok(())
    }

    fn unsave(&self, id: &TrackId) -> RepositoryResult<()> {
        self.web()?
            .set_track_saved(id.as_str(), false)
            .map_err(backend)?;
        if let Some(saved) = self.saved.lock().map_err(|_| poisoned())?.as_mut() {
            saved.retain(|t| &t.id != id);
        }
        Ok(())
    }
}

/// Most albums (and, separately, singles) shown on an artist page.
const ARTIST_RELEASES: usize = 24;

impl BrowseRepository for SpotifyCatalog {
    fn album(&self, id: &AlbumId) -> RepositoryResult<AlbumDetails> {
        let uri = SpotifyUri::Album {
            id: SpotifyId::from_base62(id.as_str()).map_err(backend)?,
        };
        let album = self
            .spotify
            .runtime
            .block_on(meta::Album::get(&self.spotify.session, &uri))
            .map_err(backend)?;
        let kind = match album.album_type {
            meta::album::AlbumType::SINGLE => "Single",
            meta::album::AlbumType::EP => "EP",
            meta::album::AlbumType::COMPILATION => "Compilation",
            _ => "Album",
        };
        let ids: Vec<TrackId> = album
            .discs
            .0
            .iter()
            .flat_map(|disc| disc.tracks.0.iter())
            .filter_map(base62)
            .map(TrackId::new)
            .collect();
        let tracks = self.get_many(&ids)?;
        Ok(AlbumDetails {
            album: map_album(&album),
            kind: kind.into(),
            tracks,
        })
    }

    fn artist(&self, id: &ArtistId) -> RepositoryResult<ArtistDetails> {
        let uri = SpotifyUri::Artist {
            id: SpotifyId::from_base62(id.as_str()).map_err(backend)?,
        };
        let session = &self.spotify.session;
        let artist = self
            .spotify
            .runtime
            .block_on(meta::Artist::get(session, &uri))
            .map_err(backend)?;

        // Top songs are per country; prefer the account's own.
        let country = session.country();
        let top = artist
            .top_tracks
            .0
            .iter()
            .find(|t| t.country == country)
            .or_else(|| artist.top_tracks.0.first());
        let top_ids: Vec<TrackId> = top
            .map(|t| {
                t.tracks
                    .0
                    .iter()
                    .filter_map(base62)
                    .map(TrackId::new)
                    .collect()
            })
            .unwrap_or_default();
        let top_tracks = self.get_many(&top_ids)?;

        // Each group holds versions of one release; the first is the main one.
        let firsts = |groups: &meta::artist::AlbumGroups| -> Vec<SpotifyUri> {
            groups
                .0
                .iter()
                .filter_map(|g| g.0.0.first().cloned())
                .take(ARTIST_RELEASES)
                .collect()
        };
        let albums = self.fetch_albums(firsts(&artist.albums));
        let singles = self.fetch_albums(firsts(&artist.singles));

        Ok(ArtistDetails {
            artist: Artist {
                id: id.clone(),
                name: artist.name.clone(),
            },
            portrait: pick_cover(&artist.portrait_group).or_else(|| pick_cover(&artist.portraits)),
            top_tracks,
            albums: newest_first(albums),
            singles: newest_first(singles),
        })
    }
}

impl SpotifyCatalog {
    /// Loads album headers (name, cover, year), skipping any that fail.
    fn fetch_albums(&self, uris: Vec<SpotifyUri>) -> Vec<Album> {
        let session = &self.spotify.session;
        self.spotify.runtime.block_on(
            stream::iter(uris)
                .map(|uri| async move {
                    match meta::Album::get(session, &uri).await {
                        Ok(album) => Some(map_album(&album)),
                        Err(e) => {
                            log::warn!("skipping album {uri:?}: {e}");
                            None
                        }
                    }
                })
                .buffered(CONCURRENCY)
                .filter_map(|album| async move { album })
                .collect(),
        )
    }
}

fn newest_first(mut albums: Vec<Album>) -> Vec<Album> {
    albums.sort_by_key(|a| std::cmp::Reverse(a.year));
    albums
}

fn map_album(album: &meta::Album) -> Album {
    Album {
        id: base62(&album.id).unwrap_or_default().as_str().into(),
        name: album.name.clone(),
        artists: map_artists(&album.artists),
        cover: pick_cover(&album.covers).or_else(|| pick_cover(&album.cover_group)),
        year: Some(album.date.year()).filter(|y| *y > 0),
    }
}

/// The ~300 px image ("default" size), else whatever there is.
fn pick_cover(images: &meta::image::Images) -> Option<String> {
    let image = images
        .0
        .iter()
        .find(|i| i.size == meta::image::ImageSize::DEFAULT)
        .or_else(|| images.0.first())?;
    let hex = image.id.to_base16().ok()?;
    Some(format!("https://i.scdn.co/image/{hex}"))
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
            .ok_or_else(|| not_found(id))
    }

    fn create(&self, name: &str) -> RepositoryResult<Playlist> {
        let created = self.web()?.create_playlist(name).map_err(backend)?;
        let playlist = Playlist {
            id: PlaylistId::new(created.id),
            name: created.name,
            owner: "you".to_owned(),
            owned: true,
            track_ids: Vec::new(),
        };
        // Spotify puts new playlists at the top of the library.
        self.edit_cached_list(|list| list.insert(0, playlist.clone()))?;
        Ok(playlist)
    }

    fn rename(&self, id: &PlaylistId, name: &str) -> RepositoryResult<()> {
        self.web()?
            .rename_playlist(id.as_str(), name)
            .map_err(backend)?;
        self.edit_cached(id, |p| p.name = name.to_owned())
    }

    fn remove_from_library(&self, id: &PlaylistId) -> RepositoryResult<()> {
        self.web()?
            .remove_playlist_from_library(id.as_str())
            .map_err(backend)?;
        self.edit_cached_list(|list| list.retain(|p| &p.id != id))
    }

    fn add_tracks(&self, id: &PlaylistId, tracks: &[TrackId]) -> RepositoryResult<()> {
        let ids: Vec<&str> = tracks.iter().map(TrackId::as_str).collect();
        self.web()?.add_tracks(id.as_str(), &ids).map_err(backend)?;
        self.edit_cached(id, |p| p.track_ids.extend_from_slice(tracks))
    }

    fn remove_tracks(&self, id: &PlaylistId, tracks: &[TrackId]) -> RepositoryResult<()> {
        let ids: Vec<&str> = tracks.iter().map(TrackId::as_str).collect();
        self.web()?
            .remove_tracks(id.as_str(), &ids)
            .map_err(backend)?;
        self.edit_cached(id, |p| p.track_ids.retain(|t| !tracks.contains(t)))
    }
}

impl SpotifyCatalog {
    /// Applies a change Spotify already accepted to the cached library, so
    /// the UI shows it without refetching everything.
    fn edit_cached_list(&self, f: impl FnOnce(&mut Vec<Playlist>)) -> RepositoryResult<()> {
        let mut cached = self.playlists.lock().map_err(|_| poisoned())?;
        if let Some(list) = cached.as_mut() {
            f(list);
        }
        Ok(())
    }

    fn edit_cached(&self, id: &PlaylistId, f: impl FnOnce(&mut Playlist)) -> RepositoryResult<()> {
        self.edit_cached_list(|list| {
            if let Some(playlist) = list.iter_mut().find(|p| &p.id == id) {
                f(playlist);
            }
        })
    }
}

fn not_found(id: &PlaylistId) -> RepositoryError {
    RepositoryError::NotFound {
        kind: "playlist",
        id: id.to_string(),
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
            cover: pick_cover(&track.album.covers),
            year: None,
        },
        duration: Duration::from_millis(u64::try_from(track.duration).unwrap_or(0)),
    }
}

fn map_playlist(uri: &SpotifyUri, playlist: &meta::Playlist, me: &str) -> Option<Playlist> {
    // librespot puts the owner's account id into the playlist's URI.
    let owner_id = match &playlist.id {
        SpotifyUri::Playlist {
            user: Some(user), ..
        } => user.as_str(),
        _ => "",
    };
    let owned = !owner_id.is_empty() && owner_id == me;
    Some(Playlist {
        id: PlaylistId::new(base62(uri)?),
        name: playlist.name().to_owned(),
        // Only an account id is available here; say "you" for your own.
        owner: if owned {
            "you".to_owned()
        } else {
            owner_id.to_owned()
        },
        owned,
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
