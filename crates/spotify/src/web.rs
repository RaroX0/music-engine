//! Spotify Web API client for search and the user's saved tracks.
//!
//! Uses the user's own Spotify developer app (`CLIENT_ID`, Personal tier)
//! with the PKCE sign-in flow, so no client secret is needed. The refresh
//! token is kept in the app's cache folder so the browser is only needed once.
//! Only endpoints in the Personal-tier OpenAPI spec are used: `GET /search`,
//! `GET /me/tracks`, `GET /me`, `POST /me/playlists`, `PUT /playlists/{id}`,
//! `POST`/`DELETE /playlists/{id}/items` and `DELETE /me/library`. See AGENTS.md, "Spotify Web API".

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use librespot::oauth::{OAuthClient, OAuthClientBuilder, OAuthToken};
use rusty_models::Track;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use tokio::runtime::Runtime;

use crate::webmodel::{
    CreatedPlaylist, ErrorBody, Paging, Profile, QUOTA_MESSAGE, REDIRECT_URI, SavedItem,
    SearchResponse, explain, map_track,
};
use crate::{SpotifyError, SpotifySession};

const API: &str = "https://api.spotify.com/v1";
/// `/search` and `/me` need no scope; `/me/tracks` needs
/// `user-library-read`; liking and unliking songs needs
/// `user-library-modify`; creating and editing playlists (and removing one
/// from the library) need the two `playlist-modify` scopes.
const SCOPES: &[&str] = &[
    "user-library-read",
    "user-library-modify",
    "playlist-modify-private",
    "playlist-modify-public",
];
/// Most items per add/remove request (the Web API limit).
const ITEMS_PER_REQUEST: usize = 100;
const TOKEN_FILE: &str = "web-api-token.json";
/// Search results asked for per query (the Personal-tier maximum is 10).
const SEARCH_LIMIT: &str = "10";
/// Most searches kept in the response cache.
const SEARCH_CACHE: usize = 100;
/// Saved tracks per page (the Web API maximum).
const SAVED_PAGE: &str = "50";
/// Stop after this many saved tracks so a huge library can't stall the UI.
const SAVED_MAX: usize = 2_000;
/// Refresh the access token when it has less than this left.
const EXPIRY_MARGIN: Duration = Duration::from_secs(60);
/// Longest wait honoured when the Web API rate-limits us.
const MAX_RETRY_AFTER: Duration = Duration::from_secs(10);
/// Retries after a rate limit (429 without `QUOTA_EXCEEDED`).
const MAX_RATE_LIMIT_RETRIES: u32 = 3;

#[derive(Serialize, Deserialize)]
struct SavedToken {
    refresh_token: String,
    /// Scopes the token was granted for. A sign-in from before a new scope
    /// was needed lacks it, so the user is asked again once.
    #[serde(default)]
    scopes: Vec<String>,
}

impl SavedToken {
    fn covers(&self, wanted: &[&str]) -> bool {
        wanted.iter().all(|w| self.scopes.iter().any(|s| s == w))
    }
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
    /// Set once Spotify says the quota is used up: no more calls this run.
    quota_exceeded: AtomicBool,
    searches: Mutex<HashMap<String, Vec<Track>>>,
    /// The user's Spotify display name, read once after sign-in.
    display_name: Option<String>,
    /// The user's Spotify id, read once after sign-in.
    user_id: Option<String>,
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
                "Search is ready. You can close this tab and go back to Music Engine.",
            )
            .build()
            .map_err(|e| SpotifyError::SignIn(e.to_string()))?;
        let token_file = cache_dir.join(TOKEN_FILE);

        let saved = std::fs::read(&token_file)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<SavedToken>(&bytes).ok())
            .filter(|saved| saved.covers(SCOPES));
        let refreshed = saved.and_then(|saved| {
            let mut token = spotify
                .runtime
                .block_on(oauth.refresh_token_async(&saved.refresh_token))
                .map_err(|e| log::warn!("saved Web API token rejected: {e}"))
                .ok()?;
            // Spotify doesn't always send a new refresh token; the saved one
            // stays valid then. Dropping it would force a sign-in next start.
            if token.refresh_token.is_empty() {
                token.refresh_token = saved.refresh_token;
            }
            Some(token)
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
            quota_exceeded: AtomicBool::new(false),
            searches: Mutex::new(HashMap::new()),
            display_name: None,
            user_id: None,
        };
        web.save_refresh_token();
        // Best effort: without it the app shows the account id instead.
        let profile = match web
            .runtime
            .block_on(web.get::<Profile>(&format!("{API}/me"), &[]))
        {
            Ok(profile) => Some(profile),
            Err(e) => {
                log::warn!("couldn't read the Spotify profile: {e}");
                None
            }
        };
        let user_id = profile.as_ref().map(|p| p.id.clone());
        let display_name = profile
            .and_then(|p| p.display_name)
            .filter(|n| !n.trim().is_empty());
        Ok(Arc::new(Self {
            display_name,
            user_id,
            ..web
        }))
    }

    /// The user's Spotify display name, if they have one.
    pub fn display_name(&self) -> Option<&str> {
        self.display_name.as_deref()
    }

    /// Creates an empty private playlist; Spotify adds it to the library.
    pub fn create_playlist(&self, name: &str) -> Result<CreatedPlaylist, SpotifyError> {
        let body = serde_json::json!({ "name": name, "public": false });
        let text = self.runtime.block_on(self.send(
            reqwest::Method::POST,
            &format!("{API}/me/playlists"),
            &[],
            Some(body),
        ))?;
        serde_json::from_str(&text).map_err(|e| SpotifyError::Web(e.to_string()))
    }

    /// Renames a playlist the user owns.
    pub fn rename_playlist(&self, playlist_id: &str, name: &str) -> Result<(), SpotifyError> {
        let body = serde_json::json!({ "name": name });
        self.runtime.block_on(self.send(
            reqwest::Method::PUT,
            &format!("{API}/playlists/{playlist_id}"),
            &[],
            Some(body),
        ))?;
        Ok(())
    }

    /// Removes a playlist from the user's library (Spotify's "delete" for
    /// playlists they own).
    pub fn remove_playlist_from_library(&self, playlist_id: &str) -> Result<(), SpotifyError> {
        let uri = format!("spotify:playlist:{playlist_id}");
        self.runtime.block_on(self.send(
            reqwest::Method::DELETE,
            &format!("{API}/me/library"),
            &[("uris", &uri)],
            None,
        ))?;
        Ok(())
    }

    /// Likes (`saved`) or unlikes a song (base62 id).
    pub fn set_track_saved(&self, track_id: &str, saved: bool) -> Result<(), SpotifyError> {
        let uri = format!("spotify:track:{track_id}");
        let method = if saved {
            reqwest::Method::PUT
        } else {
            reqwest::Method::DELETE
        };
        self.runtime.block_on(self.send(
            method,
            &format!("{API}/me/library"),
            &[("uris", &uri)],
            None,
        ))?;
        Ok(())
    }

    /// Appends tracks (base62 ids) to a playlist.
    pub fn add_tracks(&self, playlist_id: &str, track_ids: &[&str]) -> Result<(), SpotifyError> {
        self.runtime.block_on(async {
            for chunk in track_ids.chunks(ITEMS_PER_REQUEST) {
                let uris: Vec<String> = chunk
                    .iter()
                    .map(|id| format!("spotify:track:{id}"))
                    .collect();
                self.send(
                    reqwest::Method::POST,
                    &format!("{API}/playlists/{playlist_id}/items"),
                    &[],
                    Some(serde_json::json!({ "uris": uris })),
                )
                .await?;
            }
            Ok(())
        })
    }

    /// Removes every occurrence of these tracks (base62 ids) from a playlist.
    pub fn remove_tracks(&self, playlist_id: &str, track_ids: &[&str]) -> Result<(), SpotifyError> {
        self.runtime.block_on(async {
            for chunk in track_ids.chunks(ITEMS_PER_REQUEST) {
                let items: Vec<serde_json::Value> = chunk
                    .iter()
                    .map(|id| serde_json::json!({ "uri": format!("spotify:track:{id}") }))
                    .collect();
                self.send(
                    reqwest::Method::DELETE,
                    &format!("{API}/playlists/{playlist_id}/items"),
                    &[],
                    Some(serde_json::json!({ "items": items })),
                )
                .await?;
            }
            Ok(())
        })
    }

    /// The signed-in user's Spotify id, if the profile could be read.
    pub fn user_id(&self) -> Option<&str> {
        self.user_id.as_deref()
    }

    /// Tracks matching `query`, most relevant first. Repeated queries are
    /// answered from a small cache to stay within the request quota.
    pub fn search_tracks(&self, query: &str) -> Result<Vec<Track>, SpotifyError> {
        let key = query.trim().to_lowercase();
        if let Some(hit) = self.searches.lock().ok().and_then(|c| c.get(&key).cloned()) {
            return Ok(hit);
        }
        let response: SearchResponse = self.runtime.block_on(self.get(
            &format!("{API}/search"),
            &[("q", query), ("type", "track"), ("limit", SEARCH_LIMIT)],
        ))?;
        let tracks: Vec<Track> = response
            .tracks
            .items
            .into_iter()
            .filter_map(map_track)
            .collect();
        if let Ok(mut cache) = self.searches.lock() {
            if cache.len() >= SEARCH_CACHE {
                cache.clear();
            }
            cache.insert(key, tracks.clone());
        }
        Ok(tracks)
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
        let text = self.send(reqwest::Method::GET, url, query, None).await?;
        serde_json::from_str(&text).map_err(|e| SpotifyError::Web(e.to_string()))
    }

    /// Sends one request with the rate-limit, quota and sign-in handling from
    /// AGENTS.md ("Spotify Web API"). Returns the response body on success.
    async fn send(
        &self,
        method: reqwest::Method,
        url: &str,
        query: &[(&str, &str)],
        body: Option<serde_json::Value>,
    ) -> Result<String, SpotifyError> {
        if self.quota_exceeded.load(Ordering::Relaxed) {
            return Err(SpotifyError::Web(QUOTA_MESSAGE.into()));
        }
        let mut refreshed = false;
        let mut rate_limit_retries = 0;
        loop {
            let access = self.access_token().await?;
            let mut request = self
                .http
                .request(method.clone(), url)
                .query(query)
                .bearer_auth(access);
            if let Some(body) = &body {
                request = request.json(body);
            } else if method == reqwest::Method::PUT || method == reqwest::Method::POST {
                // Spotify rejects a bodiless PUT/POST without a length
                // ("411 Length Required"), e.g. liking a song.
                request = request.header(reqwest::header::CONTENT_LENGTH, "0");
            }
            let response = request.send().await.map_err(web_error)?;
            let status = response.status();
            if status.is_success() {
                return response.text().await.map_err(web_error);
            }
            if status == reqwest::StatusCode::UNAUTHORIZED && !refreshed {
                refreshed = true;
                self.refresh().await?;
                continue;
            }
            let retry_after = response
                .headers()
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse::<u64>().ok())
                .map(Duration::from_secs);
            let text = response.text().await.unwrap_or_default();
            let error = serde_json::from_str::<ErrorBody>(&text)
                .map(|b| b.error)
                .unwrap_or_default();

            if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
                if error.reason.as_deref() == Some("QUOTA_EXCEEDED") {
                    // Never retry a spent quota automatically.
                    self.quota_exceeded.store(true, Ordering::Relaxed);
                    return Err(SpotifyError::Web(QUOTA_MESSAGE.into()));
                }
                let wait = retry_after.unwrap_or(Duration::from_secs(1));
                if rate_limit_retries < MAX_RATE_LIMIT_RETRIES && wait <= MAX_RETRY_AFTER {
                    rate_limit_retries += 1;
                    tokio::time::sleep(wait).await;
                    continue;
                }
            }
            return Err(SpotifyError::Web(explain(status, &error)));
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
            .map_err(|e| {
                // The saved token is no good: the next start asks again.
                let _ = std::fs::remove_file(&self.token_file);
                SpotifyError::SignIn(format!(
                    "{e}. Restart Music Engine to sign in for search again."
                ))
            })?;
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
        if token.refresh.is_empty() {
            return;
        }
        let saved = SavedToken {
            refresh_token: token.refresh.clone(),
            scopes: SCOPES.iter().map(|s| (*s).to_owned()).collect(),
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
