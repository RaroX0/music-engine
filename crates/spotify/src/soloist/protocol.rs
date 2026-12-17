//! Soloist WebSocket messages we send and the subset of events we read.
//! Unknown fields and event types are ignored.

use std::time::Duration;

use serde::Deserialize;
use serde_json::{Value, json};

/// Commands we send to Soloist.
#[derive(Debug, Clone)]
pub(super) enum Command {
    GetState,
    Activate,
    Play { uri: Option<String> },
    Pause,
    Seek { position_ms: u64 },
    SetVolume { volume: u8 },
}

impl Command {
    /// The JSON text frame, e.g. `{"type":"command","command":"pause"}`.
    pub(super) fn to_json(&self) -> String {
        let mut frame = json!({ "type": "command" });
        let (name, extra): (&str, Option<(&str, Value)>) = match self {
            Self::GetState => ("get_state", None),
            Self::Activate => ("activate", None),
            Self::Play { uri } => ("play", uri.clone().map(|u| ("uri", Value::from(u)))),
            Self::Pause => ("pause", None),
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
#[derive(Debug, Clone, Deserialize)]
pub(super) struct Item {
    #[serde(default)]
    pub uri: Option<String>,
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

        let unknown: Event = serde_json::from_str(r#"{"type":"queue_changed","items":[]}"#)
            .unwrap_or(Event::AuthState { logged_in: false });
        assert!(matches!(unknown, Event::Other));
    }
}
