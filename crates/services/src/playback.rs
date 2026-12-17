//! Queue and transport rules: play, pause, next, previous, repeat.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use rusty_models::{PlaybackContext, PlaybackState, RepeatMode, Track};

use crate::{Player, ServiceError, ServiceResult};

/// Pressing "previous" later than this restarts the track instead.
const RESTART_THRESHOLD: Duration = Duration::from_secs(3);

#[derive(Default)]
struct Inner {
    queue: Vec<Track>,
    index: usize,
    state: PlaybackState,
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

    /// Current playback snapshot.
    pub fn state(&self) -> ServiceResult<PlaybackState> {
        Ok(self.lock()?.state.clone())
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
        if inner.state.is_playing {
            self.player.pause()?;
        } else {
            self.player.play()?;
        }
        inner.state.is_playing = !inner.state.is_playing;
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
                inner.state.position = Duration::ZERO;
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
        if inner.state.position > RESTART_THRESHOLD || inner.index == 0 {
            self.player.seek(Duration::ZERO)?;
            inner.state.position = Duration::ZERO;
            return Ok(());
        }
        let i = inner.index - 1;
        self.start_at(&mut inner, i)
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
        inner.state.position = Duration::ZERO;
        inner.state.is_playing = true;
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
    fn volume_is_clamped() -> ServiceResult<()> {
        let svc = service_with(1, 0)?;
        svc.set_volume(4.0)?;
        assert_eq!(svc.state()?.volume, 1.0);
        Ok(())
    }
}
