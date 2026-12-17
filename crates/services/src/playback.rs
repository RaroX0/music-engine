//! Queue and transport rules: play, pause, next, previous, repeat.

use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

use rusty_models::{PlaybackContext, PlaybackState, RepeatMode, Track};

use crate::{Player, PlayerEvent, ServiceError, ServiceResult};

/// Pressing "previous" later than this restarts the track instead.
const RESTART_THRESHOLD: Duration = Duration::from_secs(3);

#[derive(Default)]
struct Inner {
    queue: Vec<Track>,
    index: usize,
    state: PlaybackState,
    /// When `state.position` was last set while playing; used to extrapolate.
    anchor: Option<Instant>,
}

impl Inner {
    fn live_position(&self) -> Duration {
        let mut position = self.state.position;
        if self.state.is_playing
            && let Some(anchor) = self.anchor
        {
            position += anchor.elapsed();
        }
        match &self.state.current {
            Some(track) => position.min(track.duration),
            None => position,
        }
    }

    fn set_position(&mut self, position: Duration) {
        self.state.position = position;
        self.anchor = self.state.is_playing.then(Instant::now);
    }
}

/// Owns the play queue and drives the [`Player`].
pub struct PlaybackService {
    player: Arc<dyn Player>,
    inner: Mutex<Inner>,
}

impl PlaybackService {
    /// Creates the service around an audio engine.
    pub fn new(player: Arc<dyn Player>) -> Self {
        let inner = Inner {
            state: PlaybackState {
                volume: 0.7,
                ..PlaybackState::default()
            },
            ..Inner::default()
        };
        Self {
            player,
            inner: Mutex::new(inner),
        }
    }

    fn lock(&self) -> ServiceResult<MutexGuard<'_, Inner>> {
        self.inner
            .lock()
            .map_err(|_| ServiceError::StateUnavailable)
    }

    /// Subscribes this service to the player's events so the queue advances
    /// when a track ends. Call once after wrapping the service in an `Arc`.
    pub fn attach(self: &Arc<Self>) {
        let weak: Weak<Self> = Arc::downgrade(self);
        self.player.set_event_handler(Box::new(move |event| {
            if let Some(service) = weak.upgrade() {
                // Errors here have no caller to return to; the next state
                // read shows the outcome.
                let _ = service.handle_event(event);
            }
        }));
    }

    /// Applies an engine event to the playback state.
    pub fn handle_event(&self, event: PlayerEvent) -> ServiceResult<()> {
        match event {
            PlayerEvent::Playing { position } => {
                let mut inner = self.lock()?;
                inner.state.is_playing = true;
                inner.set_position(position);
                Ok(())
            }
            PlayerEvent::Paused { position } => {
                let mut inner = self.lock()?;
                inner.state.is_playing = false;
                inner.set_position(position);
                Ok(())
            }
            PlayerEvent::EndOfTrack | PlayerEvent::Unavailable => self.next(),
            PlayerEvent::Notice(notice) => {
                self.lock()?.state.notice = notice;
                Ok(())
            }
            PlayerEvent::Volume(volume) => {
                self.lock()?.state.volume = f32::from(volume.min(100)) / 100.0;
                Ok(())
            }
        }
    }

    /// Current playback snapshot, with the position extrapolated while playing.
    pub fn state(&self) -> ServiceResult<PlaybackState> {
        let inner = self.lock()?;
        let mut state = inner.state.clone();
        state.position = inner.live_position();
        Ok(state)
    }

    /// Tracks in the queue, in play order.
    pub fn queue(&self) -> ServiceResult<Vec<Track>> {
        Ok(self.lock()?.queue.clone())
    }

    /// Replaces the queue and starts playing `tracks[start]`.
    pub fn play_queue(
        &self,
        tracks: Vec<Track>,
        start: usize,
        context: PlaybackContext,
    ) -> ServiceResult<()> {
        if start >= tracks.len() {
            return Err(ServiceError::Invalid(format!(
                "start index {start} is outside a queue of {}",
                tracks.len()
            )));
        }
        let mut inner = self.lock()?;
        inner.queue = tracks;
        inner.state.context = Some(context);
        self.start_at(&mut inner, start)
    }

    /// Pauses if playing, resumes if paused. Does nothing with an empty queue.
    pub fn toggle_play(&self) -> ServiceResult<()> {
        let mut inner = self.lock()?;
        if inner.state.current.is_none() {
            return Ok(());
        }
        let position = inner.live_position();
        if inner.state.is_playing {
            self.player.pause()?;
        } else {
            self.player.play()?;
        }
        inner.state.is_playing = !inner.state.is_playing;
        inner.set_position(position);
        Ok(())
    }

    /// Skips to the next track, honouring the repeat mode.
    pub fn next(&self) -> ServiceResult<()> {
        let mut inner = self.lock()?;
        if inner.queue.is_empty() {
            return Ok(());
        }
        let next = match inner.state.repeat {
            RepeatMode::One => Some(inner.index),
            RepeatMode::All => Some((inner.index + 1) % inner.queue.len()),
            RepeatMode::Off => (inner.index + 1 < inner.queue.len()).then_some(inner.index + 1),
        };
        match next {
            Some(i) => self.start_at(&mut inner, i),
            None => {
                self.player.pause()?;
                inner.state.is_playing = false;
                inner.set_position(Duration::ZERO);
                Ok(())
            }
        }
    }

    /// Restarts the track if it's past a few seconds, otherwise goes back one.
    pub fn previous(&self) -> ServiceResult<()> {
        let mut inner = self.lock()?;
        if inner.queue.is_empty() {
            return Ok(());
        }
        if inner.live_position() > RESTART_THRESHOLD || inner.index == 0 {
            self.player.seek(Duration::ZERO)?;
            inner.set_position(Duration::ZERO);
            return Ok(());
        }
        let i = inner.index - 1;
        self.start_at(&mut inner, i)
    }

    /// Jumps to `fraction` (0.0 = start, 1.0 = end) of the current track.
    /// Out-of-range values are clamped; with nothing loaded it does nothing.
    pub fn seek_fraction(&self, fraction: f32) -> ServiceResult<()> {
        let mut inner = self.lock()?;
        let Some(duration) = inner.state.current.as_ref().map(|t| t.duration) else {
            return Ok(());
        };
        let fraction = if fraction.is_nan() {
            0.0
        } else {
            fraction.clamp(0.0, 1.0)
        };
        let position = duration.mul_f32(fraction);
        self.player.seek(position)?;
        inner.set_position(position);
        Ok(())
    }

    /// Sets volume, clamped to 0.0..=1.0.
    pub fn set_volume(&self, volume: f32) -> ServiceResult<()> {
        let volume = volume.clamp(0.0, 1.0);
        self.player.set_volume(volume)?;
        self.lock()?.state.volume = volume;
        Ok(())
    }

    /// Flips shuffle. Queue reordering arrives with the real engine.
    pub fn toggle_shuffle(&self) -> ServiceResult<()> {
        let mut inner = self.lock()?;
        inner.state.shuffle = !inner.state.shuffle;
        Ok(())
    }

    /// Cycles repeat Off → All → One.
    pub fn cycle_repeat(&self) -> ServiceResult<()> {
        let mut inner = self.lock()?;
        inner.state.repeat = inner.state.repeat.cycle();
        Ok(())
    }

    fn start_at(&self, inner: &mut Inner, index: usize) -> ServiceResult<()> {
        let track = inner
            .queue
            .get(index)
            .cloned()
            .ok_or_else(|| ServiceError::Invalid(format!("no track at {index}")))?;
        self.player.load(&track)?;
        inner.index = index;
        inner.state.current = Some(track);
        inner.state.is_playing = true;
        inner.set_position(Duration::ZERO);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use rusty_models::{Album, Artist};

    use super::*;
    use crate::SilentPlayer;

    fn track(n: usize) -> Track {
        let artist = Artist {
            id: "a".into(),
            name: "A".into(),
        };
        Track {
            id: format!("t{n}").as_str().into(),
            name: format!("Track {n}"),
            artists: vec![artist.clone()],
            album: Album {
                id: "al".into(),
                name: "Al".into(),
                artists: vec![artist],
            },
            duration: Duration::from_secs(100),
        }
    }

    fn service_with(n: usize, start: usize) -> ServiceResult<PlaybackService> {
        let svc = PlaybackService::new(Arc::new(SilentPlayer));
        svc.play_queue((0..n).map(track).collect(), start, PlaybackContext::Adhoc)?;
        Ok(svc)
    }

    #[test]
    fn seek_fraction_moves_and_clamps() -> ServiceResult<()> {
        let svc = service_with(2, 0)?;
        svc.toggle_play()?; // pause so the position doesn't advance
        svc.seek_fraction(0.25)?;
        assert_eq!(svc.state()?.position, Duration::from_secs(25));
        svc.seek_fraction(7.0)?;
        assert_eq!(svc.state()?.position, Duration::from_secs(100));
        svc.seek_fraction(-1.0)?;
        assert_eq!(svc.state()?.position, Duration::ZERO);
        Ok(())
    }

    #[test]
    fn seek_without_track_does_nothing() -> ServiceResult<()> {
        let svc = PlaybackService::new(Arc::new(SilentPlayer));
        svc.seek_fraction(0.5)?;
        assert_eq!(svc.state()?.position, Duration::ZERO);
        Ok(())
    }

    fn current_name(svc: &PlaybackService) -> ServiceResult<Option<String>> {
        Ok(svc.state()?.current.map(|t| t.name))
    }

    #[test]
    fn out_of_range_start_is_rejected() {
        let svc = PlaybackService::new(Arc::new(SilentPlayer));
        let res = svc.play_queue(vec![track(0)], 1, PlaybackContext::Adhoc);
        assert!(matches!(res, Err(ServiceError::Invalid(_))));
    }

    #[test]
    fn next_stops_at_end_when_repeat_off() -> ServiceResult<()> {
        let svc = service_with(2, 1)?;
        svc.next()?;
        let state = svc.state()?;
        assert!(!state.is_playing);
        assert_eq!(current_name(&svc)?.as_deref(), Some("Track 1"));
        Ok(())
    }

    #[test]
    fn next_wraps_when_repeat_all() -> ServiceResult<()> {
        let svc = service_with(2, 1)?;
        svc.cycle_repeat()?;
        svc.next()?;
        assert_eq!(current_name(&svc)?.as_deref(), Some("Track 0"));
        Ok(())
    }

    #[test]
    fn previous_goes_back_near_track_start() -> ServiceResult<()> {
        let svc = service_with(3, 2)?;
        svc.previous()?;
        assert_eq!(current_name(&svc)?.as_deref(), Some("Track 1"));
        Ok(())
    }

    #[test]
    fn toggle_play_flips_state() -> ServiceResult<()> {
        let svc = service_with(1, 0)?;
        svc.toggle_play()?;
        assert!(!svc.state()?.is_playing);
        svc.toggle_play()?;
        assert!(svc.state()?.is_playing);
        Ok(())
    }

    #[test]
    fn end_of_track_advances_queue() -> ServiceResult<()> {
        let svc = service_with(2, 0)?;
        svc.handle_event(PlayerEvent::EndOfTrack)?;
        assert_eq!(current_name(&svc)?.as_deref(), Some("Track 1"));
        Ok(())
    }

    #[test]
    fn paused_event_freezes_position() -> ServiceResult<()> {
        let svc = service_with(1, 0)?;
        svc.handle_event(PlayerEvent::Paused {
            position: Duration::from_secs(42),
        })?;
        let state = svc.state()?;
        assert!(!state.is_playing);
        assert_eq!(state.position, Duration::from_secs(42));
        Ok(())
    }

    #[test]
    fn engine_volume_is_reflected() -> ServiceResult<()> {
        let svc = service_with(1, 0)?;
        svc.handle_event(PlayerEvent::Volume(40))?;
        assert_eq!(svc.state()?.volume, 0.4);
        Ok(())
    }

    #[test]
    fn volume_is_clamped() -> ServiceResult<()> {
        let svc = service_with(1, 0)?;
        svc.set_volume(4.0)?;
        assert_eq!(svc.state()?.volume, 1.0);
        Ok(())
    }
}
