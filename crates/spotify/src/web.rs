//! Spotify Web API client for search and the user's saved tracks.
//!
//! Uses the user's own Spotify developer app (`CLIENT_ID`) with the PKCE
//! sign-in flow, so no client secret is needed. The refresh token is kept in
//! the app's cache folder so the browser is only needed once.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use librespot::oauth::{OAuthClient, OAuthClientBuilder, OAuthToken};
use rusty_models::{Album, Artist, Track, TrackId};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use tokio::runtime::Runtime;

use crate::{SpotifyError, SpotifySession};

const API: &str = "https://api.spotify.com/v1";
/// Must be listed under "Redirect URIs" in the developer app's settings.
pub const REDIRECT_URI: &str = "http://127.0.0.1:8898/login";
const SCOPES: &[&str] = &[
    "user-library-read",
    "playlist-read-private",
    "user-read-private",
];
const TOKEN_FILE: &str = "web-api-token.json";
/// Search results asked for per query.
const SEARCH_LIMIT: &str = "20";
/// Saved tracks per page (the Web API maximum).
const SAVED_PAGE: &str = "50";
/// Stop after this many saved tracks so a huge library can't stall the UI.
const SAVED_MAX: usize = 2_000;
/// Refresh the access token when it has less than this left.
const EXPIRY_MARGIN: Duration = Duration::from_secs(60);
/// Longest wait honoured when the Web API rate-limits us.
const MAX_RETRY_AFTER: Duration = Duration::from_secs(5);

#[derive(Serialize, Deserialize)]
struct SavedToken {
    refresh_token: String,
}

struct Token {
    access: String,
    refresh: String,
    expires_at: Instant,
}

impl From<OAuthToken> for Token {
    fn from(t: OAuthToken) -> Self {
        Self {
            access: t.access_token,
            refresh: t.refresh_token,
            expires_at: t.expires_at,
        }
    }
}

/// An authorised Web API client.
pub struct WebApi {
    runtime: Arc<Runtime>,
    http: reqwest::Client,
    oauth: OAuthClient,
    token: Mutex<Token>,
    token_file: PathBuf,
}

impl WebApi {
    /// Authorises with the saved refresh token, or opens Spotify's sign-in
    /// page in the browser. Blocks until done, so call it off the UI thread.
    pub fn connect(
        spotify: &SpotifySession,
        client_id: &str,
        cache_dir: &Path,
    ) -> Result<Arc<Self>, SpotifyError> {
        let oauth = OAuthClientBuilder::new(client_id, REDIRECT_URI, SCOPES.to_vec())
            .open_in_browser()
            .with_custom_message(
                "Search is ready. You can close this tab and go back to Spotify Rusty.",
            )
            .build()
            .map_err(|e| SpotifyError::SignIn(e.to_string()))?;
        let token_file = cache_dir.join(TOKEN_FILE);

        let saved = std::fs::read(&token_file)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<SavedToken>(&bytes).ok());
        let refreshed = saved.and_then(|saved| {
            spotify
                .runtime
                .block_on(oauth.refresh_token_async(&saved.refresh_token))
                .map_err(|e| log::warn!("saved Web API token rejected: {e}"))
                .ok()
        });
        let token = match refreshed {
            Some(token) => token,
            None => spotify
                .runtime
                .block_on(oauth.get_access_token_async())
                .map_err(|e| SpotifyError::SignIn(e.to_string()))?,
        };

        let web = Self {
            runtime: spotify.runtime.clone(),
            http: reqwest::Client::new(),
            oauth,
            token: Mutex::new(token.into()),
            token_file,
        };
        web.save_refresh_token();
        Ok(Arc::new(web))
    }

    /// Tracks matching `query`, most relevant first.
    pub fn search_tracks(&self, query: &str) -> Result<Vec<Track>, SpotifyError> {
        let response: SearchResponse = self.runtime.block_on(self.get(
            &format!("{API}/search"),
            &[("q", query), ("type", "track"), ("limit", SEARCH_LIMIT)],
        ))?;
        Ok(response
            .tracks
            .items
            .into_iter()
            .filter_map(map_track)
            .collect())
    }

    /// The user's saved tracks, most recently saved first.
    pub fn saved_tracks(&self) -> Result<Vec<Track>, SpotifyError> {
        self.runtime.block_on(async {
            let mut tracks = Vec::new();
            let mut page: Paging<SavedItem> = self
                .get(&format!("{API}/me/tracks"), &[("limit", SAVED_PAGE)])
                .await?;
            loop {
                tracks.extend(
                    page.items
                        .into_iter()
                        .filter_map(|i| i.track)
                        .filter_map(map_track),
                );
                match page.next {
                    Some(next) if tracks.len() < SAVED_MAX => page = self.get(&next, &[]).await?,
                    _ => break,
                }
            }
            Ok(tracks)
        })
    }

    async fn get<T: DeserializeOwned>(
        &self,
        url: &str,
        query: &[(&str, &str)],
    ) -> Result<T, SpotifyError> {
        let mut refreshed = false;
        let mut waited = false;
        loop {
            let access = self.access_token().await?;
            let response = self
                .http
                .get(url)
                .query(query)
                .bearer_auth(access)
                .send()
                .await
                .map_err(web_error)?;
            let status = response.status();
            if status == reqwest::StatusCode::UNAUTHORIZED && !refreshed {
                refreshed = true;
                self.refresh().await?;
                continue;
            }
            if status == reqwest::StatusCode::TOO_MANY_REQUESTS && !waited {
                waited = true;
                let wait = response
                    .headers()
                    .get(reqwest::header::RETRY_AFTER)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.parse::<u64>().ok())
                    .map(Duration::from_secs)
                    .unwrap_or(Duration::from_secs(1));
                if wait <= MAX_RETRY_AFTER {
                    tokio::time::sleep(wait).await;
                    continue;
                }
            }
            if !status.is_success() {
                let body = response.text().await.unwrap_or_default();
                return Err(SpotifyError::Web(format!(
                    "{status}: {}",
                    body.chars().take(200).collect::<String>()
                )));
            }
            return response.json::<T>().await.map_err(web_error);
        }
    }

    async fn access_token(&self) -> Result<String, SpotifyError> {
        let fresh = {
            let token = self.lock()?;
            (token.expires_at > Instant::now() + EXPIRY_MARGIN).then(|| token.access.clone())
        };
        match fresh {
            Some(access) => Ok(access),
            None => self.refresh().await,
        }
    }

    async fn refresh(&self) -> Result<String, SpotifyError> {
        let refresh = self.lock()?.refresh.clone();
        let new = self
            .oauth
            .refresh_token_async(&refresh)
            .await
            .map_err(|e| SpotifyError::SignIn(e.to_string()))?;
        let access = new.access_token.clone();
        {
            let mut token = self.lock()?;
            token.access = new.access_token;
            token.expires_at = new.expires_at;
            // Spotify may or may not rotate the refresh token.
            if !new.refresh_token.is_empty() {
                token.refresh = new.refresh_token;
            }
        }
        self.save_refresh_token();
        Ok(access)
    }

    fn save_refresh_token(&self) {
        let Ok(token) = self.lock() else { return };
        let saved = SavedToken {
            refresh_token: token.refresh.clone(),
        };
        let written = serde_json::to_vec(&saved)
            .map_err(|e| e.to_string())
            .and_then(|bytes| std::fs::write(&self.token_file, bytes).map_err(|e| e.to_string()));
        if let Err(e) = written {
            log::warn!("couldn't save the Web API token: {e}");
        }
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, Token>, SpotifyError> {
        self.token
            .lock()
            .map_err(|_| SpotifyError::Web("token lock poisoned".into()))
    }
}

fn web_error(e: reqwest::Error) -> SpotifyError {
    SpotifyError::Web(e.to_string())
}

#[derive(Deserialize)]
struct SearchResponse {
    tracks: Paging<WebTrack>,
}

#[derive(Deserialize)]
struct Paging<T> {
    items: Vec<T>,
    next: Option<String>,
}

#[derive(Deserialize)]
struct SavedItem {
    track: Option<WebTrack>,
}

#[derive(Deserialize)]
struct WebTrack {
    id: Option<String>,
    name: String,
    duration_ms: u64,
    #[serde(default)]
    artists: Vec<WebArtist>,
    album: WebAlbum,
}

#[derive(Deserialize)]
struct WebArtist {
    id: Option<String>,
    name: String,
}

#[derive(Deserialize)]
struct WebAlbum {
    id: Option<String>,
    name: String,
    #[serde(default)]
    artists: Vec<WebArtist>,
}

fn map_artists(artists: Vec<WebArtist>) -> Vec<Artist> {
    artists
        .into_iter()
        .map(|a| Artist {
            id: a.id.unwrap_or_default().as_str().into(),
            name: a.name,
        })
        .collect()
}

/// Maps a Web API track. Local files (no id) are skipped: they can't stream.
fn map_track(t: WebTrack) -> Option<Track> {
    Some(Track {
        id: TrackId::new(t.id?),
        name: t.name,
        artists: map_artists(t.artists),
        album: Album {
            id: t.album.id.unwrap_or_default().as_str().into(),
            name: t.album.name,
            artists: map_artists(t.album.artists),
        },
        duration: Duration::from_millis(t.duration_ms),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_search_response_and_skips_local_files() -> Result<(), serde_json::Error> {
        let json = r#"{"tracks":{"items":[
            {"id":"4uLU6hMCjMI75M1A2tKUQC","name":"Song","duration_ms":201000,
             "artists":[{"id":"a1","name":"Artist"}],
             "album":{"id":"al1","name":"Album","artists":[]}},
            {"id":null,"name":"Local","duration_ms":1000,"artists":[],
             "album":{"id":null,"name":"Local album"}}
        ],"next":null}}"#;
        let response: SearchResponse = serde_json::from_str(json)?;
        let tracks: Vec<Track> = response
            .tracks
            .items
            .into_iter()
            .filter_map(map_track)
            .collect();
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].artist_line(), "Artist");
        assert_eq!(tracks[0].duration, Duration::from_millis(201_000));
        Ok(())
    }
}
