//! Abstraction over the audio engine (librespot later, silent for now).

use std::time::Duration;

use rusty_models::Track;
use thiserror::Error;

/// Errors raised by an audio engine.
#[derive(Debug, Error)]
#[error("player error: {0}")]
pub struct PlayerError(pub String);

/// Something the audio engine reports back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlayerEvent {
    /// Audio is playing from this position.
    Playing {
        /// Position when the event was raised.
        position: Duration,
    },
    /// Audio paused at this position.
    Paused {
        /// Position when the event was raised.
        position: Duration,
    },
    /// The current track finished on its own.
    EndOfTrack,
    /// The engine moved on to another song by itself: Spotify's autoplay
    /// after our song ended, or a skip from another device.
    Moved(Track),
    /// Songs Spotify's autoplay has lined up after the current one.
    Autoplay(Vec<Track>),
    /// The track couldn't be loaded (region lock, removed, etc.).
    Unavailable,
    /// A message for the user from the engine, or `None` to clear it.
    Notice(Option<String>),
    /// The engine's volume changed, in percent (0 to 100), e.g. from the
    /// phone app.
    Volume(u8),
}

/// Callback that receives [`PlayerEvent`]s. Called from an engine thread.
pub type PlayerEventHandler = Box<dyn Fn(PlayerEvent) + Send + Sync>;

/// Something that can play audio. Services own the queue; the player only
/// plays what it's told.
pub trait Player: Send + Sync {
    /// Loads a track and starts playing it from the beginning.
    fn load(&self, track: &Track) -> Result<(), PlayerError>;
    /// Loads a track like [`Player::load`], and tells the engine which
    /// songs are planned after it. Engines that can line songs up themselves
    /// (a remote Spotify device) use this to keep playing while the app
    /// sleeps; the default ignores the plan.
    fn load_with_upcoming(&self, track: &Track, _upcoming: &[Track]) -> Result<(), PlayerError> {
        self.load(track)
    }
    /// Tells the engine the plan after the current song changed (the queue
    /// was edited, shuffle or repeat toggled). The default ignores it.
    fn plan_changed(&self, _upcoming: &[Track]) {}
    /// Resumes playback.
    fn play(&self) -> Result<(), PlayerError>;
    /// Pauses playback.
    fn pause(&self) -> Result<(), PlayerError>;
    /// Skips to whatever the engine would play next (Spotify's autoplay
    /// once our own list has run out).
    fn skip_next(&self) -> Result<(), PlayerError> {
        Ok(())
    }
    /// Jumps to a position in the current track.
    fn seek(&self, position: Duration) -> Result<(), PlayerError>;
    /// Sets output volume from 0.0 to 1.0.
    fn set_volume(&self, volume: f32) -> Result<(), PlayerError>;
    /// Registers the callback for engine events. Engines that never emit
    /// events can keep the default, which drops the handler.
    fn set_event_handler(&self, _handler: PlayerEventHandler) {}
}

/// A player that accepts every command and makes no sound. Used by the
/// wireframe and in tests until the librespot engine lands.
#[derive(Debug, Default)]
pub struct SilentPlayer;

impl Player for SilentPlayer {
    fn load(&self, _track: &Track) -> Result<(), PlayerError> {
        Ok(())
    }
    fn play(&self) -> Result<(), PlayerError> {
        Ok(())
    }
    fn pause(&self) -> Result<(), PlayerError> {
        Ok(())
    }
    fn seek(&self, _position: Duration) -> Result<(), PlayerError> {
        Ok(())
    }
    fn set_volume(&self, _volume: f32) -> Result<(), PlayerError> {
        Ok(())
    }
}
