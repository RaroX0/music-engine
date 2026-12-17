//! The librespot audio engine behind the [`Player`] trait.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use librespot::playback::{
    audio_backend,
    config::{AudioFormat, PlayerConfig},
    mixer::{self, Mixer, MixerConfig},
    player::{Player as Engine, PlayerEvent as EngineEvent},
};
use rusty_models::Track;
use rusty_services::{Player, PlayerError, PlayerEvent, PlayerEventHandler};

use crate::catalog::track_uri;
use crate::{SpotifyError, SpotifySession};

type SharedHandler = Arc<Mutex<Option<PlayerEventHandler>>>;

/// Plays Spotify audio through the default output device.
pub struct LibrespotPlayer {
    engine: Arc<Engine>,
    mixer: Arc<dyn Mixer>,
    handler: SharedHandler,
}

impl LibrespotPlayer {
    /// Opens the default audio output and starts the engine.
    pub fn new(spotify: &SpotifySession) -> Result<Self, SpotifyError> {
        let backend =
            audio_backend::find(None).ok_or_else(|| SpotifyError::Audio("no backend".into()))?;
        let mixer_fn = mixer::find(None).ok_or_else(|| SpotifyError::Audio("no mixer".into()))?;
        let mixer =
            mixer_fn(MixerConfig::default()).map_err(|e| SpotifyError::Audio(e.to_string()))?;

        let _guard = spotify.runtime.enter();
        let engine = Engine::new(
            PlayerConfig::default(),
            spotify.session.clone(),
            mixer.get_soft_volume(),
            move || backend(None, AudioFormat::default()),
        );

        let handler: SharedHandler = Arc::new(Mutex::new(None));
        let mut events = engine.get_player_event_channel();
        let forward = handler.clone();
        spotify.runtime.spawn(async move {
            while let Some(event) = events.recv().await {
                let Some(event) = translate(event) else {
                    continue;
                };
                if let Ok(guard) = forward.lock()
                    && let Some(handler) = guard.as_ref()
                {
                    handler(event);
                }
            }
        });

        Ok(Self {
            engine,
            mixer,
            handler,
        })
    }
}

fn translate(event: EngineEvent) -> Option<PlayerEvent> {
    let ms = |position_ms: u32| Duration::from_millis(u64::from(position_ms));
    match event {
        EngineEvent::Playing { position_ms, .. } => Some(PlayerEvent::Playing {
            position: ms(position_ms),
        }),
        EngineEvent::Paused { position_ms, .. } => Some(PlayerEvent::Paused {
            position: ms(position_ms),
        }),
        EngineEvent::EndOfTrack { .. } => Some(PlayerEvent::EndOfTrack),
        EngineEvent::Unavailable { .. } => Some(PlayerEvent::Unavailable),
        _ => None,
    }
}

impl Player for LibrespotPlayer {
    fn load(&self, track: &Track) -> Result<(), PlayerError> {
        let uri = track_uri(&track.id).map_err(|e| PlayerError(e.to_string()))?;
        self.engine.load(uri, true, 0);
        Ok(())
    }

    fn play(&self) -> Result<(), PlayerError> {
        self.engine.play();
        Ok(())
    }

    fn pause(&self) -> Result<(), PlayerError> {
        self.engine.pause();
        Ok(())
    }

    fn seek(&self, position: Duration) -> Result<(), PlayerError> {
        let ms = u32::try_from(position.as_millis()).unwrap_or(u32::MAX);
        self.engine.seek(ms);
        Ok(())
    }

    fn set_volume(&self, volume: f32) -> Result<(), PlayerError> {
        // librespot volume is 0..=u16::MAX.
        let level = (volume.clamp(0.0, 1.0) * f32::from(u16::MAX)).round() as u16;
        self.mixer.set_volume(level);
        Ok(())
    }

    fn set_event_handler(&self, handler: PlayerEventHandler) {
        if let Ok(mut slot) = self.handler.lock() {
            *slot = Some(handler);
        }
    }
}
