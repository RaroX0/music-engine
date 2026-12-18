//! The user's library and the catalog, read and edited over the Web API.
//!
//! Responses are kept in memory for this run only, to stay inside the
//! request quota; nothing from Spotify is written to disk.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use reqwest::Method;
use rusty_models::{
    Album, AlbumDetails, AlbumId, Artist, ArtistDetails, ArtistId, Playlist, PlaylistId, Track,
    TrackId,
};
use rusty_repositories::{
    BrowseRepository, PlaylistRepository, RepositoryError, RepositoryResult, SavedTrackRepository,
    TrackRepository,
};
use serde::Deserialize;

use super::API;
use super::auth::RemoteSignIn;
use super::client::Client;
use crate::webmodel::{
    CreatedPlaylist, Paging, Profile, SavedItem, SearchResponse, WebAlbum, WebArtist, WebImage,
    WebTrack, map_artists, map_track, pick_image,
};

/// Most items per add/remove request (the Web API limit).
const ITEMS_PER_REQUEST: usize = 100;
/// Stop paging a list after this many entries so a huge one can't stall.
const LIST_MAX: usize = 2_000;
/// Search results per query, and releases per artist page (the Personal-tier
/// maximum for both).
const TEN: &str = "10";
/// Most searches kept in the response cache.
const SEARCH_CACHE: usize = 100;
/// Pages of an artist's releases read (ten releases each).
const RELEASE_PAGES: usize = 3;

#[derive(Default)]
struct Cache {
    tracks: HashMap<TrackId, Track>,
    playlists: Option<Vec<Playlist>>,
    playlist_items: HashMap<PlaylistId, Vec<TrackId>>,
    saved: Option<Vec<Track>>,
    searches: HashMap<String, Vec<Track>>,
    albums: HashMap<AlbumId, AlbumDetails>,
    artists: HashMap<ArtistId, ArtistDetails>,
}

/// Repository implementations backed by the Spotify Web API.
pub struct RemoteCatalog {
    client: Arc<Client>,
    user_id: Option<String>,
    display_name: Option<String>,
    cache: Mutex<Cache>,
}

impl RemoteCatalog {
    /// Builds the catalog and reads the user's profile once (best effort).
    pub fn new(sign_in: &RemoteSignIn) -> Self {
        let client = sign_in.client.clone();
        let profile = client
            .get::<Profile>(&format!("{API}/me"), &[])
            .map_err(|e| log::warn!("couldn't read the Spotify profile: {e}"))
            .ok();
        Self {
            user_id: profile.as_ref().map(|p| p.id.clone()),
            display_name: profile
                .and_then(|p| p.display_name)
                .filter(|n| !n.trim().is_empty()),
            client,
            cache: Mutex::new(Cache::default()),
        }
    }

    /// The user's display name, else their Spotify id.
    pub fn account(&self) -> Option<String> {
        self.display_name.clone().or_else(|| self.user_id.clone())
    }

    /// Drops everything remembered about the library so the next read asks
    /// Spotify again (pull-to-refresh).
    pub fn forget_library(&self) {
        if let Ok(mut cache) = self.cache.lock() {
            cache.playlists = None;
            cache.playlist_items.clear();
            cache.saved = None;
        }
    }

    fn cache(&self) -> RepositoryResult<MutexGuard<'_, Cache>> {
        self.cache
            .lock()
            .map_err(|_| RepositoryError::Backend("Spotify catalog lock poisoned".into()))
    }

    fn remember(&self, tracks: &[Track]) -> RepositoryResult<()> {
        let mut cache = self.cache()?;
        for track in tracks {
            cache.tracks.insert(track.id.clone(), track.clone());
        }
        Ok(())
    }

    /// Reads every page of a list, up to [`LIST_MAX`] entries.
    fn pages<T: serde::de::DeserializeOwned>(
        &self,
        url: &str,
        limit: &str,
    ) -> RepositoryResult<Vec<T>> {
        let mut page: Paging<T> = self.client.get(url, &[("limit", limit)]).map_err(backend)?;
        let mut items = Vec::new();
        loop {
            items.append(&mut page.items);
            match page.next {
                Some(next) if items.len() < LIST_MAX => {
                    page = self.client.get(&next, &[]).map_err(backend)?;
                }
                _ => return Ok(items),
            }
        }
    }

    fn fetch_playlist_items(&self, id: &PlaylistId) -> RepositoryResult<Vec<TrackId>> {
        let entries: Vec<PlaylistEntry> =
            self.pages(&format!("{API}/playlists/{id}/items"), "100")?;
        // Episodes and local files don't parse as tracks and are skipped.
        let tracks: Vec<Track> = entries
            .into_iter()
            .filter_map(|e| e.item.or(e.track))
            .filter_map(|value| serde_json::from_value::<WebTrack>(value).ok())
            .filter_map(map_track)
            .collect();
        self.remember(&tracks)?;
        let ids: Vec<TrackId> = tracks.into_iter().map(|t| t.id).collect();
        self.cache()?.playlist_items.insert(id.clone(), ids.clone());
        Ok(ids)
    }

    fn map_playlist(&self, p: WebPlaylist) -> Playlist {
        Playlist {
            id: PlaylistId::new(p.id),
            name: p.name,
            owned: self.user_id.is_some() && self.user_id == p.owner.id,
            owner: p
                .owner
                .display_name
                .or(p.owner.id)
                .unwrap_or_else(|| "Spotify".into()),
            track_ids: Vec::new(),
        }
    }
}

impl TrackRepository for RemoteCatalog {
    fn get(&self, id: &TrackId) -> RepositoryResult<Track> {
        if let Some(track) = self.cache()?.tracks.get(id) {
            return Ok(track.clone());
        }
        let web: WebTrack = self
            .client
            .get(&format!("{API}/tracks/{id}"), &[])
            .map_err(backend)?;
        let track = map_track(web).ok_or_else(|| RepositoryError::NotFound {
            kind: "track",
            id: id.to_string(),
        })?;
        self.remember(std::slice::from_ref(&track))?;
        Ok(track)
    }

    fn find_by_text(&self, query: &str) -> RepositoryResult<Vec<Track>> {
        let key = query.trim().to_lowercase();
        if key.is_empty() {
            return Ok(Vec::new());
        }
        if let Some(hit) = self.cache()?.searches.get(&key) {
            return Ok(hit.clone());
        }
        let response: SearchResponse = self
            .client
            .get(
                &format!("{API}/search"),
                &[("q", query.trim()), ("type", "track"), ("limit", TEN)],
            )
            .map_err(backend)?;
        let tracks: Vec<Track> = response
            .tracks
            .items
            .into_iter()
            .filter_map(map_track)
            .collect();
        self.remember(&tracks)?;
        let mut cache = self.cache()?;
        if cache.searches.len() >= SEARCH_CACHE {
            cache.searches.clear();
        }
        cache.searches.insert(key, tracks.clone());
        Ok(tracks)
    }
}

impl SavedTrackRepository for RemoteCatalog {
    fn saved_tracks(&self) -> RepositoryResult<Vec<Track>> {
        if let Some(saved) = &self.cache()?.saved {
            return Ok(saved.clone());
        }
        let items: Vec<SavedItem> = self.pages(&format!("{API}/me/tracks"), "50")?;
        let tracks: Vec<Track> = items
            .into_iter()
            .filter_map(|i| i.track)
            .filter_map(map_track)
            .collect();
        self.remember(&tracks)?;
        self.cache()?.saved = Some(tracks.clone());
        Ok(tracks)
    }

    fn save(&self, track: &Track) -> RepositoryResult<()> {
        let uri = format!("spotify:track:{}", track.id);
        self.client
            .send(
                Method::PUT,
                &format!("{API}/me/library"),
                &[("uris", &uri)],
                None,
            )
            .map_err(backend)?;
        if let Some(saved) = &mut self.cache()?.saved {
            saved.retain(|t| t.id != track.id);
            saved.insert(0, track.clone());
        }
        Ok(())
    }

    fn unsave(&self, id: &TrackId) -> RepositoryResult<()> {
        let uri = format!("spotify:track:{id}");
        self.client
            .send(
                Method::DELETE,
                &format!("{API}/me/library"),
                &[("uris", &uri)],
                None,
            )
            .map_err(backend)?;
        if let Some(saved) = &mut self.cache()?.saved {
            saved.retain(|t| &t.id != id);
        }
        Ok(())
    }
}

impl PlaylistRepository for RemoteCatalog {
    fn list(&self) -> RepositoryResult<Vec<Playlist>> {
        if let Some(playlists) = &self.cache()?.playlists {
            return Ok(playlists.clone());
        }
        let web: Vec<Option<WebPlaylist>> = self.pages(&format!("{API}/me/playlists"), "50")?;
        let playlists: Vec<Playlist> = web
            .into_iter()
            .flatten()
            .map(|p| self.map_playlist(p))
            .collect();
        self.cache()?.playlists = Some(playlists.clone());
        Ok(playlists)
    }

    fn get(&self, id: &PlaylistId) -> RepositoryResult<Playlist> {
        let mut playlist = self
            .list()?
            .into_iter()
            .find(|p| &p.id == id)
            .ok_or_else(|| RepositoryError::NotFound {
                kind: "playlist",
                id: id.to_string(),
            })?;
        let cached = self.cache()?.playlist_items.get(id).cloned();
        playlist.track_ids = match cached {
            Some(ids) => ids,
            None => self.fetch_playlist_items(id)?,
        };
        Ok(playlist)
    }

    fn create(&self, name: &str) -> RepositoryResult<Playlist> {
        let body = serde_json::json!({ "name": name, "public": false });
        let text = self
            .client
            .send(
                Method::POST,
                &format!("{API}/me/playlists"),
                &[],
                Some(body),
            )
            .map_err(backend)?;
        let created: CreatedPlaylist = serde_json::from_str(&text).map_err(backend)?;
        let playlist = Playlist {
            id: PlaylistId::new(created.id),
            name: created.name,
            owner: self.account().unwrap_or_default(),
            owned: true,
            track_ids: Vec::new(),
        };
        let mut cache = self.cache()?;
        if let Some(playlists) = &mut cache.playlists {
            playlists.insert(0, playlist.clone());
        }
        cache.playlist_items.insert(playlist.id.clone(), Vec::new());
        Ok(playlist)
    }

    fn rename(&self, id: &PlaylistId, name: &str) -> RepositoryResult<()> {
        let body = serde_json::json!({ "name": name });
        self.client
            .send(
                Method::PUT,
                &format!("{API}/playlists/{id}"),
                &[],
                Some(body),
            )
            .map_err(backend)?;
        if let Some(playlists) = &mut self.cache()?.playlists {
            for playlist in playlists.iter_mut().filter(|p| &p.id == id) {
                playlist.name = name.to_owned();
            }
        }
        Ok(())
    }

    fn remove_from_library(&self, id: &PlaylistId) -> RepositoryResult<()> {
        let uri = format!("spotify:playlist:{id}");
        self.client
            .send(
                Method::DELETE,
                &format!("{API}/me/library"),
                &[("uris", &uri)],
                None,
            )
            .map_err(backend)?;
        let mut cache = self.cache()?;
        if let Some(playlists) = &mut cache.playlists {
            playlists.retain(|p| &p.id != id);
        }
        cache.playlist_items.remove(id);
        Ok(())
    }

    fn add_tracks(&self, id: &PlaylistId, tracks: &[TrackId]) -> RepositoryResult<()> {
        for chunk in tracks.chunks(ITEMS_PER_REQUEST) {
            let uris: Vec<String> = chunk.iter().map(|t| format!("spotify:track:{t}")).collect();
            self.client
                .send(
                    Method::POST,
                    &format!("{API}/playlists/{id}/items"),
                    &[],
                    Some(serde_json::json!({ "uris": uris })),
                )
                .map_err(backend)?;
        }
        if let Some(items) = self.cache()?.playlist_items.get_mut(id) {
            items.extend(tracks.iter().cloned());
        }
        Ok(())
    }

    fn remove_tracks(&self, id: &PlaylistId, tracks: &[TrackId]) -> RepositoryResult<()> {
        for chunk in tracks.chunks(ITEMS_PER_REQUEST) {
            let items: Vec<serde_json::Value> = chunk
                .iter()
                .map(|t| serde_json::json!({ "uri": format!("spotify:track:{t}") }))
                .collect();
            self.client
                .send(
                    Method::DELETE,
                    &format!("{API}/playlists/{id}/items"),
                    &[],
                    Some(serde_json::json!({ "items": items })),
                )
                .map_err(backend)?;
        }
        if let Some(items) = self.cache()?.playlist_items.get_mut(id) {
            items.retain(|t| !tracks.contains(t));
        }
        Ok(())
    }
}

impl BrowseRepository for RemoteCatalog {
    fn album(&self, id: &AlbumId) -> RepositoryResult<AlbumDetails> {
        if let Some(details) = self.cache()?.albums.get(id) {
            return Ok(details.clone());
        }
        let web: WebAlbumFull = self
            .client
            .get(&format!("{API}/albums/{id}"), &[])
            .map_err(backend)?;
        let album = map_album(web.album);
        let mut songs = web.tracks.items;
        let mut next = web.tracks.next;
        while let Some(url) = next.filter(|_| songs.len() < LIST_MAX) {
            let mut page: Paging<WebAlbumTrack> = self.client.get(&url, &[]).map_err(backend)?;
            songs.append(&mut page.items);
            next = page.next;
        }
        let tracks: Vec<Track> = songs
            .into_iter()
            .filter_map(|t| {
                Some(Track {
                    id: TrackId::new(t.id?),
                    name: t.name,
                    artists: map_artists(t.artists),
                    album: album.clone(),
                    duration: Duration::from_millis(t.duration_ms),
                })
            })
            .collect();
        self.remember(&tracks)?;
        let details = AlbumDetails {
            album,
            kind: kind_label(web.album_type.as_deref()).to_owned(),
            tracks,
        };
        self.cache()?.albums.insert(id.clone(), details.clone());
        Ok(details)
    }

    fn artist(&self, id: &ArtistId) -> RepositoryResult<ArtistDetails> {
        if let Some(details) = self.cache()?.artists.get(id) {
            return Ok(details.clone());
        }
        let web: WebArtistFull = self
            .client
            .get(&format!("{API}/artists/{id}"), &[])
            .map_err(backend)?;

        let mut releases: Vec<WebRelease> = Vec::new();
        let mut url = Some(format!("{API}/artists/{id}/albums"));
        for _ in 0..RELEASE_PAGES {
            let Some(next) = url.take() else { break };
            let query: &[(&str, &str)] = if releases.is_empty() {
                &[("include_groups", "album,single"), ("limit", TEN)]
            } else {
                &[]
            };
            let mut page: Paging<WebRelease> = self.client.get(&next, query).map_err(backend)?;
            releases.append(&mut page.items);
            url = page.next;
        }
        let (albums, singles): (Vec<WebRelease>, Vec<WebRelease>) = releases
            .into_iter()
            .partition(|r| r.album_type.as_deref() == Some("album"));

        // The Personal tier has no "top tracks" endpoint, so the artist's
        // songs come from a search narrowed to their name.
        let found = self.find_by_text(&format!("artist:\"{}\"", web.name))?;
        let top_tracks = found
            .into_iter()
            .filter(|t| t.artists.iter().any(|a| &a.id == id))
            .collect();

        let details = ArtistDetails {
            artist: Artist {
                id: id.clone(),
                name: web.name,
            },
            portrait: pick_image(&web.images),
            top_tracks,
            albums: albums.into_iter().map(|r| map_album(r.album)).collect(),
            singles: singles.into_iter().map(|r| map_album(r.album)).collect(),
        };
        self.cache()?.artists.insert(id.clone(), details.clone());
        Ok(details)
    }
}

fn backend(e: impl std::fmt::Display) -> RepositoryError {
    RepositoryError::Backend(e.to_string())
}

fn map_album(album: WebAlbum) -> Album {
    Album {
        id: album.id.unwrap_or_default().as_str().into(),
        cover: pick_image(&album.images),
        year: album
            .release_date
            .as_deref()
            .and_then(|d| d.get(..4))
            .and_then(|y| y.parse().ok()),
        name: album.name,
        artists: map_artists(album.artists),
    }
}

fn kind_label(album_type: Option<&str>) -> &'static str {
    match album_type {
        Some("single") => "Single",
        Some("compilation") => "Compilation",
        _ => "Album",
    }
}

/// One row of `GET /playlists/{id}/items`. The song is under `item`; older
/// responses used `track`.
#[derive(Deserialize)]
struct PlaylistEntry {
    #[serde(default)]
    item: Option<serde_json::Value>,
    #[serde(default)]
    track: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct WebPlaylist {
    id: String,
    name: String,
    #[serde(default)]
    owner: WebOwner,
}

#[derive(Deserialize, Default)]
struct WebOwner {
    id: Option<String>,
    display_name: Option<String>,
}

#[derive(Deserialize)]
struct WebAlbumFull {
    #[serde(flatten)]
    album: WebAlbum,
    album_type: Option<String>,
    tracks: Paging<WebAlbumTrack>,
}

#[derive(Deserialize)]
struct WebAlbumTrack {
    id: Option<String>,
    name: String,
    duration_ms: u64,
    #[serde(default)]
    artists: Vec<WebArtist>,
}

#[derive(Deserialize)]
struct WebRelease {
    #[serde(flatten)]
    album: WebAlbum,
    album_type: Option<String>,
}

#[derive(Deserialize)]
struct WebArtistFull {
    name: String,
    #[serde(default)]
    images: Vec<WebImage>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playlist_rows_read_item_or_track_and_skip_episodes() -> Result<(), serde_json::Error> {
        let song = r#"{"id":"t1","name":"Song","duration_ms":1000,"artists":[],
                       "album":{"id":"al","name":"Album"}}"#;
        let json = format!(
            r#"{{"items":[{{"item":{song}}},{{"track":{song}}},
                {{"item":{{"id":"e1","name":"Episode","duration_ms":5}}}},{{"item":null}}],
                "next":null}}"#
        );
        let page: Paging<PlaylistEntry> = serde_json::from_str(&json)?;
        let tracks: Vec<Track> = page
            .items
            .into_iter()
            .filter_map(|e| e.item.or(e.track))
            .filter_map(|v| serde_json::from_value::<WebTrack>(v).ok())
            .filter_map(map_track)
            .collect();
        assert_eq!(tracks.len(), 2);
        Ok(())
    }

    #[test]
    fn album_page_parses_with_its_kind() -> Result<(), serde_json::Error> {
        let json = r#"{"id":"al1","name":"Low Pressure","album_type":"single",
            "release_date":"2019-04-02","artists":[{"id":"a1","name":"A"}],
            "images":[{"url":"u640","width":640},{"url":"u300","width":300}],
            "tracks":{"items":[{"id":"t1","name":"One","duration_ms":2000,"artists":[]}],
                      "next":null}}"#;
        let web: WebAlbumFull = serde_json::from_str(json)?;
        assert_eq!(kind_label(web.album_type.as_deref()), "Single");
        let album = map_album(web.album);
        assert_eq!(album.year, Some(2019));
        assert_eq!(album.cover.as_deref(), Some("u300"));
        assert_eq!(web.tracks.items.len(), 1);
        Ok(())
    }
}
