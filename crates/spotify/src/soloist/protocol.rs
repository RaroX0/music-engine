//! Soloist WebSocket messages we send and the subset of events we read.
//! Unknown fields and event types are ignored.

use std::time::Duration;

use rusty_models::{Album, Artist, Track};
use serde::Deserialize;
use serde_json::{Value, json};

/// Commands we send to Soloist.
#[derive(Debug, Clone)]
pub(super) enum Command {
    GetState,
    /// Asks for the upcoming songs (answered with `queue_changed`).
    GetQueue,
    Activate,
    Play {
        uri: Option<String>,
    },
    Pause,
    SkipNext,
    Seek {
        position_ms: u64,
    },
    SetVolume {
        volume: u8,
    },
}

impl Command {
    /// The JSON text frame, e.g. `{"type":"command","command":"pause"}`.
    pub(super) fn to_json(&self) -> String {
        let mut frame = json!({ "type": "command" });
        let (name, extra): (&str, Option<(&str, Value)>) = match self {
            Self::GetState => ("get_state", None),
            Self::GetQueue => ("get_queue", Some(("limit", json!(10)))),
            Self::Activate => ("activate", None),
            Self::Play { uri } => ("play", uri.clone().map(|u| ("uri", Value::from(u)))),
            Self::Pause => ("pause", None),
            Self::SkipNext => ("skip_next", None),
            Self::Seek { position_ms } => ("seek", Some(("position_ms", json!(position_ms)))),
            Self::SetVolume { volume } => ("set_volume", Some(("volume", json!(volume)))),
        };
        frame["command"] = Value::from(name);
        if let Some((key, value)) = extra {
            frame[key] = value;
        }
        frame.to_string()
    }
}

/// Playback status reported by Soloist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Status {
    Idle,
    Playing,
    Paused,
    Buffering,
    #[serde(other)]
    Unknown,
}

/// A position anchor: `position_ms` was true at `timestamp_ms` (epoch ms).
#[derive(Debug, Clone, Copy, Deserialize)]
pub(super) struct Position {
    pub position_ms: u64,
    pub timestamp_ms: u64,
    #[serde(default)]
    pub speed: f64,
}

impl Position {
    /// Where playback is right now.
    pub(super) fn now(&self) -> Duration {
        super::extrapolate(self.position_ms, self.timestamp_ms, self.speed)
    }
}

/// The part of Soloist's entity envelope we use.
#[derive(Debug, Clone, Default, Deserialize)]
pub(super) struct Item {
    #[serde(default)]
    pub uri: Option<String>,
    #[serde(default)]
    pub decorations: Decorations,
}

/// Display data Soloist attaches to an entity. Every part is optional.
#[derive(Debug, Clone, Default, Deserialize)]
pub(super) struct Decorations {
    #[serde(default)]
    identity: Option<Identity>,
    #[serde(default)]
    parent: Option<Parent>,
    #[serde(default)]
    creators: Vec<Parent>,
    #[serde(default)]
    playback: Option<PlaybackInfo>,
    #[serde(default)]
    visual_identity: Option<VisualIdentity>,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct VisualIdentity {
    #[serde(default)]
    cover: Vec<Cover>,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct Cover {
    url: String,
    #[serde(default)]
    size: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct Identity {
    #[serde(default)]
    name: String,
}

/// A linked entity (album or artist), wrapped as `{"entity": {...}}`.
#[derive(Debug, Clone, Default, Deserialize)]
struct Parent {
    #[serde(default)]
    entity: Option<Box<Item>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct PlaybackInfo {
    #[serde(default)]
    duration_ms: u64,
}

impl Item {
    fn name(&self) -> String {
        self.decorations
            .identity
            .as_ref()
            .map(|i| i.name.clone())
            .unwrap_or_default()
    }

    /// The id part of a `spotify:<kind>:<id>` URI.
    fn id(&self, kind: &str) -> Option<String> {
        let uri = self.uri.as_deref()?;
        uri.strip_prefix("spotify:")?
            .strip_prefix(kind)?
            .strip_prefix(':')
            .map(str::to_owned)
    }

    /// The track this entity describes, if it is one.
    pub(super) fn to_track(&self) -> Option<Track> {
        let id = self.id("track")?;
        let artist = |p: &Parent| {
            p.entity.as_ref().map(|e| Artist {
                id: e.id("artist").unwrap_or_default().as_str().into(),
                name: e.name(),
            })
        };
        let artists: Vec<Artist> = self
            .decorations
            .creators
            .iter()
            .filter_map(artist)
            .collect();
        let album = self
            .decorations
            .parent
            .as_ref()
            .and_then(|p| p.entity.as_ref())
            .map(|e| Album {
                id: e.id("album").unwrap_or_default().as_str().into(),
                name: e.name(),
                artists: artists.clone(),
                ..Album::default()
            })
            .unwrap_or_else(|| Album {
                artists: artists.clone(),
                ..Album::default()
            });
        let covers = self
            .decorations
            .visual_identity
            .as_ref()
            .map(|v| v.cover.as_slice())
            .unwrap_or_default();
        let album = Album {
            cover: covers
                .iter()
                .find(|c| c.size == "default")
                .or_else(|| covers.first())
                .map(|c| c.url.clone()),
            ..album
        };
        Some(Track {
            id: id.as_str().into(),
            name: self.name(),
            artists,
            album,
            duration: Duration::from_millis(
                self.decorations
                    .playback
                    .as_ref()
                    .map_or(0, |p| p.duration_ms),
            ),
        })
    }
}

/// One entry of Soloist's play queue.
#[derive(Debug, Clone, Deserialize)]
pub(super) struct QueueEntry {
    /// `context`, `queue` or `autoplay`.
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub item: Option<Item>,
}

/// Events from Soloist.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(super) enum Event {
    AuthState {
        logged_in: bool,
    },
    PlaybackState {
        status: Status,
        #[serde(default)]
        position: Option<Position>,
        #[serde(default)]
        item: Option<Item>,
        #[serde(default)]
        volume: Option<f64>,
    },
    VolumeChanged {
        volume: f64,
    },
    PlaybackChanged {
        status: Status,
    },
    PositionSync {
        position: Position,
    },
    TrackChanged {
        #[serde(default)]
        item: Option<Item>,
    },
    QueueChanged {
        #[serde(default)]
        upcoming: Vec<QueueEntry>,
    },
    Error {
        message: String,
    },
    #[serde(other)]
    Other,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn play_command_includes_uri() {
        let json = Command::Play {
            uri: Some("spotify:track:abc".into()),
        }
        .to_json();
        let value: Value = serde_json::from_str(&json).unwrap_or_default();
        assert_eq!(value["type"], "command");
        assert_eq!(value["command"], "play");
        assert_eq!(value["uri"], "spotify:track:abc");
    }

    #[test]
    fn reads_a_track_from_its_decorations() {
        let item: Item = serde_json::from_str(
            r#"{"uri":"spotify:track:t1","entity_type":"track","decorations":{
                "identity":{"name":"Song"},
                "parent":{"entity":{"uri":"spotify:album:al","decorations":{"identity":{"name":"Album"}}}},
                "creators":[{"entity":{"uri":"spotify:artist:ar","decorations":{"identity":{"name":"Band"}}}}],
                "playback":{"duration_ms":220125}}}"#,
        )
        .unwrap_or_default();
        let track = item.to_track();
        assert_eq!(track.as_ref().map(|t| t.name.as_str()), Some("Song"));
        assert_eq!(track.as_ref().map(|t| t.album.name.as_str()), Some("Album"));
        assert_eq!(
            track.as_ref().map(Track::artist_line).as_deref(),
            Some("Band")
        );
        assert_eq!(
            track.map(|t| t.duration),
            Some(Duration::from_millis(220_125))
        );
        let episode = Item {
            uri: Some("spotify:episode:e".into()),
            ..Item::default()
        };
        assert!(episode.to_track().is_none());
    }

    #[test]
    fn resume_has_no_uri() {
        let value: Value =
            serde_json::from_str(&Command::Play { uri: None }.to_json()).unwrap_or_default();
        assert!(value.get("uri").is_none());
    }

    #[test]
    fn parses_documented_events() {
        let auth: Event = serde_json::from_str(
            r#"{"type":"auth_state","logged_in":true,"is_active":true,"device_name":"x"}"#,
        )
        .unwrap_or(Event::Other);
        assert!(matches!(auth, Event::AuthState { logged_in: true }));

        let changed: Event =
            serde_json::from_str(r#"{"type":"playback_changed","status":"paused"}"#)
                .unwrap_or(Event::Other);
        assert!(matches!(
            changed,
            Event::PlaybackChanged {
                status: Status::Paused
            }
        ));

        let unknown: Event = serde_json::from_str(r#"{"type":"context_changed","context":{}}"#)
            .unwrap_or(Event::AuthState { logged_in: false });
        assert!(matches!(unknown, Event::Other));
    }
}
