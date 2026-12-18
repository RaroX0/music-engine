//! Web API wire types and their mapping to models, shared by the desktop
//! client (`web.rs`) and the remote-control client (`remote`).

use std::time::Duration;

use rusty_models::{Album, Artist, Track, TrackId};
use serde::Deserialize;

/// Must be listed under "Redirect URIs" in the developer app's settings.
pub const REDIRECT_URI: &str = "http://127.0.0.1:8898/login";

pub(crate) const QUOTA_MESSAGE: &str = "Spotify's request quota for your developer app is used up. \
     Spotify features are paused until you restart the app later.";

/// The `{"error": {...}}` body the Web API sends with error statuses.
#[derive(Deserialize)]
pub(crate) struct ErrorBody {
    pub(crate) error: ApiErrorObject,
}

#[derive(Deserialize, Default)]
pub(crate) struct ApiErrorObject {
    #[serde(default)]
    pub(crate) message: String,
    pub(crate) reason: Option<String>,
}

/// A message the user can act on for each documented error status.
pub(crate) fn explain(status: reqwest::StatusCode, error: &ApiErrorObject) -> String {
    let detail = if error.message.is_empty() {
        String::new()
    } else {
        format!(" (Spotify says: {})", error.message)
    };
    let text = match status.as_u16() {
        400 => "Spotify rejected the request as malformed".to_string(),
        401 => "Spotify sign-in for search expired. Restart the app to sign in again".to_string(),
        403 => "Spotify refused access. Likely causes: your account isn't added under User \
                Management in your developer app, the app owner doesn't have Premium, or a \
                permission is missing (restart and accept the sign-in again)"
            .to_string(),
        404 => "Spotify couldn't find that".to_string(),
        429 => "Spotify is rate-limiting requests. Wait a moment and try again".to_string(),
        500..=599 => format!("Spotify's servers had a problem ({status}). Try again shortly"),
        _ => format!("Spotify returned {status}"),
    };
    text + &detail
}

#[derive(Deserialize)]
pub(crate) struct Profile {
    pub(crate) id: String,
    pub(crate) display_name: Option<String>,
}

/// The part of a created playlist the app needs.
#[derive(Deserialize)]
pub struct CreatedPlaylist {
    /// Base62 id.
    pub id: String,
    /// Name as stored.
    pub name: String,
}

#[derive(Deserialize)]
pub(crate) struct SearchResponse {
    pub(crate) tracks: Paging<WebTrack>,
}

#[derive(Deserialize)]
pub(crate) struct Paging<T> {
    pub(crate) items: Vec<T>,
    pub(crate) next: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct SavedItem {
    pub(crate) track: Option<WebTrack>,
}

#[derive(Deserialize)]
pub(crate) struct WebTrack {
    pub(crate) id: Option<String>,
    pub(crate) name: String,
    pub(crate) duration_ms: u64,
    #[serde(default)]
    pub(crate) artists: Vec<WebArtist>,
    pub(crate) album: WebAlbum,
}

#[derive(Deserialize)]
pub(crate) struct WebArtist {
    pub(crate) id: Option<String>,
    pub(crate) name: String,
}

#[derive(Deserialize)]
pub(crate) struct WebAlbum {
    pub(crate) id: Option<String>,
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) artists: Vec<WebArtist>,
    #[serde(default)]
    pub(crate) images: Vec<WebImage>,
    #[serde(default)]
    pub(crate) release_date: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct WebImage {
    pub(crate) url: String,
    #[serde(default)]
    pub(crate) width: Option<u32>,
}

/// The image closest to 300 px wide (Spotify lists 640, 300 and 64).
pub(crate) fn pick_image(images: &[WebImage]) -> Option<String> {
    images
        .iter()
        .min_by_key(|i| i.width.unwrap_or(300).abs_diff(300))
        .map(|i| i.url.clone())
}

pub(crate) fn map_artists(artists: Vec<WebArtist>) -> Vec<Artist> {
    artists
        .into_iter()
        .map(|a| Artist {
            id: a.id.unwrap_or_default().as_str().into(),
            name: a.name,
        })
        .collect()
}

/// Maps a Web API track. Local files (no id) are skipped: they can't stream.
pub(crate) fn map_track(t: WebTrack) -> Option<Track> {
    Some(Track {
        id: TrackId::new(t.id?),
        name: t.name,
        artists: map_artists(t.artists),
        album: Album {
            id: t.album.id.unwrap_or_default().as_str().into(),
            cover: pick_image(&t.album.images),
            year: t
                .album
                .release_date
                .as_deref()
                .and_then(|d| d.get(..4))
                .and_then(|y| y.parse().ok()),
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

    #[test]
    fn reads_quota_reason_and_explains_403() -> Result<(), serde_json::Error> {
        let body: ErrorBody = serde_json::from_str(
            r#"{"error":{"status":429,"message":"Quota","reason":"QUOTA_EXCEEDED"}}"#,
        )?;
        assert_eq!(body.error.reason.as_deref(), Some("QUOTA_EXCEEDED"));
        let text = explain(reqwest::StatusCode::FORBIDDEN, &ApiErrorObject::default());
        assert!(text.contains("User Management"));
        Ok(())
    }
}
