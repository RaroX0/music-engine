//! Queue and transport rules: play, pause, next, previous, repeat, shuffle,
//! and the user's "up next" queue ("Play next" / "Add to queue").
//!
//! Two lists feed playback:
//! - the **context**: the playlist or song list you started (in play order;
//!   shuffled when shuffle is on), and
//! - **up next**: songs you queued by hand. They play before the context
//!   continues, then the context resumes where it left off.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

use rusty_models::{PlaybackContext, PlaybackState, RepeatMode, Track};

use crate::{Player, PlayerEvent, ServiceError, ServiceResult};

/// Pressing "previous" later than this restarts the track instead.
const RESTART_THRESHOLD: Duration = Duration::from_secs(3);

#[derive(Default)]
struct Inner {
    /// The context in play order (shuffled when shuffle is on).
    queue: Vec<Track>,
    /// The context in its original order, to restore when unshuffling.
    original: Vec<Track>,
    /// Position of the current context track in `queue`.
    index: usize,
    /// Songs queued by hand; they play before the context continues.
    up_next: VecDeque<Track>,
    /// Whether the current song came from `up_next` (the context is paused
    /// at `index`, which has already played).
    on_up_next: bool,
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

/// Most context songs listed as coming up.
const UPCOMING_SHOWN: usize = 50;

/// What plays after the current song, for the queue view.
#[derive(Debug, Clone, Default)]
pub struct QueueSnapshot {
    /// Songs queued by hand, in play order.
    pub up_next: Vec<Track>,
    /// The rest of the context, with each song's position in it.
    pub upcoming: Vec<(usize, Track)>,
    /// Where the context comes from.
    pub context: Option<PlaybackContext>,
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

    /// What plays next: the hand-made queue, then the rest of the context.
    pub fn queue(&self) -> ServiceResult<QueueSnapshot> {
        let inner = self.lock()?;
        // From up next, the context resumes after `index`, which already played.
        let from = inner.index + 1;
        Ok(QueueSnapshot {
            up_next: inner.up_next.iter().cloned().collect(),
            upcoming: inner
                .queue
                .iter()
                .cloned()
                .enumerate()
                .skip(from)
                .take(UPCOMING_SHOWN)
                .collect(),
            context: inner.state.context.clone(),
        })
    }

    /// Plays a list from its start: the first song, or a random one when
    /// shuffle is on.
    pub fn play_from_start(
        &self,
        tracks: Vec<Track>,
        context: PlaybackContext,
    ) -> ServiceResult<()> {
        if tracks.is_empty() {
            return Err(ServiceError::Invalid("this playlist has no songs".into()));
        }
        let shuffle = self.lock()?.state.shuffle;
        let start = if shuffle {
            fastrand::usize(..tracks.len())
        } else {
            0
        };
        self.play_queue(tracks, start, context)
    }

    /// Queues songs to play right after the current one, in the given order.
    pub fn play_next(&self, tracks: Vec<Track>) -> ServiceResult<()> {
        let mut inner = self.lock()?;
        for track in tracks.into_iter().rev() {
            inner.up_next.push_front(track);
        }
        Ok(())
    }

    /// Queues songs after everything already queued by hand.
    pub fn add_to_queue(&self, tracks: Vec<Track>) -> ServiceResult<()> {
        self.lock()?.up_next.extend(tracks);
        Ok(())
    }

    /// Removes one song from the hand-made queue.
    pub fn remove_from_queue(&self, index: usize) -> ServiceResult<()> {
        let mut inner = self.lock()?;
        if inner.up_next.remove(index).is_none() {
            return Err(ServiceError::Invalid(format!("no queued song at {index}")));
        }
        Ok(())
    }

    /// Empties the hand-made queue (the context is untouched).
    pub fn clear_queue(&self) -> ServiceResult<()> {
        self.lock()?.up_next.clear();
        Ok(())
    }

    /// Plays a song from the hand-made queue now, dropping the ones before it.
    pub fn skip_to_queued(&self, index: usize) -> ServiceResult<()> {
        let mut inner = self.lock()?;
        if index >= inner.up_next.len() {
            return Err(ServiceError::Invalid(format!("no queued song at {index}")));
        }
        inner.up_next.drain(..index);
        let Some(track) = inner.up_next.pop_front() else {
            return Ok(());
        };
        self.start_up_next(&mut inner, track)
    }

    /// Jumps to a song further along the context.
    pub fn skip_to_upcoming(&self, index: usize) -> ServiceResult<()> {
        let mut inner = self.lock()?;
        self.start_at(&mut inner, index)
    }

    /// Replaces the context and starts playing `tracks[start]`. Songs queued
    /// by hand stay queued.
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
        inner.original = tracks.clone();
        inner.state.context = Some(context);
        if inner.state.shuffle {
            inner.queue = shuffled_from(tracks, start);
            self.start_at(&mut inner, 0)
        } else {
            inner.queue = tracks;
            self.start_at(&mut inner, start)
        }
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

    /// Skips to the next track: songs queued by hand first, then the
    /// context, honouring the repeat mode.
    pub fn next(&self) -> ServiceResult<()> {
        let mut inner = self.lock()?;
        if inner.state.repeat == RepeatMode::One
            && let Some(current) = inner.state.current.clone()
        {
            return self.replay(&mut inner, current);
        }
        if let Some(track) = inner.up_next.pop_front() {
            return self.start_up_next(&mut inner, track);
        }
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
        if inner.live_position() > RESTART_THRESHOLD || (inner.index == 0 && !inner.on_up_next) {
            self.player.seek(Duration::ZERO)?;
            inner.set_position(Duration::ZERO);
            return Ok(());
        }
        // From a hand-queued song, "previous" returns to the context song
        // that played before it.
        let i = if inner.on_up_next {
            inner.index
        } else {
            inner.index - 1
        };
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

    /// Flips shuffle. Turning it on shuffles the rest of the context
    /// (the current song stays first); turning it off restores the original
    /// order and continues after the current song.
    pub fn toggle_shuffle(&self) -> ServiceResult<()> {
        let mut inner = self.lock()?;
        inner.state.shuffle = !inner.state.shuffle;
        if inner.queue.is_empty() {
            return Ok(());
        }
        let current = inner.queue.get(inner.index).cloned();
        if inner.state.shuffle {
            let original = inner.original.clone();
            let start = current
                .as_ref()
                .and_then(|c| original.iter().position(|t| t.id == c.id))
                .unwrap_or(0);
            inner.queue = shuffled_from(original, start);
            inner.index = 0;
        } else {
            inner.queue = inner.original.clone();
            inner.index = current
                .and_then(|c| inner.queue.iter().position(|t| t.id == c.id))
                .unwrap_or(0);
        }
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
        inner.on_up_next = false;
        inner.state.current = Some(track);
        inner.state.is_playing = true;
        inner.set_position(Duration::ZERO);
        Ok(())
    }

    fn start_up_next(&self, inner: &mut Inner, track: Track) -> ServiceResult<()> {
        self.player.load(&track)?;
        inner.on_up_next = true;
        inner.state.current = Some(track);
        inner.state.is_playing = true;
        inner.set_position(Duration::ZERO);
        Ok(())
    }

    fn replay(&self, inner: &mut Inner, track: Track) -> ServiceResult<()> {
        self.player.load(&track)?;
        inner.state.is_playing = true;
        inner.set_position(Duration::ZERO);
        Ok(())
    }
}

/// `tracks` with `tracks[first]` moved to the front and the rest shuffled.
fn shuffled_from(mut tracks: Vec<Track>, first: usize) -> Vec<Track> {
    if first < tracks.len() {
        let head = tracks.remove(first);
        fastrand::shuffle(&mut tracks);
        tracks.insert(0, head);
    }
    tracks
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

    fn names(tracks: &[Track]) -> Vec<String> {
        tracks.iter().map(|t| t.name.clone()).collect()
    }

    #[test]
    fn queued_songs_play_before_the_context_resumes() -> ServiceResult<()> {
        let svc = service_with(3, 0)?; // playing Track 0
        svc.add_to_queue(vec![track(10)])?;
        svc.play_next(vec![track(20), track(21)])?;
        let queue = svc.queue()?;
        assert_eq!(names(&queue.up_next), ["Track 20", "Track 21", "Track 10"]);
        let mut played = Vec::new();
        for _ in 0..5 {
            svc.next()?;
            played.push(current_name(&svc)?.unwrap_or_default());
        }
        assert_eq!(
            played,
            ["Track 20", "Track 21", "Track 10", "Track 1", "Track 2"]
        );
        Ok(())
    }

    #[test]
    fn previous_from_a_queued_song_returns_to_the_context() -> ServiceResult<()> {
        let svc = service_with(3, 1)?;
        svc.play_next(vec![track(20)])?;
        svc.next()?;
        assert_eq!(current_name(&svc)?.as_deref(), Some("Track 20"));
        svc.previous()?;
        assert_eq!(current_name(&svc)?.as_deref(), Some("Track 1"));
        Ok(())
    }

    #[test]
    fn skipping_into_the_queue_drops_earlier_songs() -> ServiceResult<()> {
        let svc = service_with(2, 0)?;
        svc.add_to_queue(vec![track(10), track(11), track(12)])?;
        svc.skip_to_queued(1)?;
        assert_eq!(current_name(&svc)?.as_deref(), Some("Track 11"));
        assert_eq!(names(&svc.queue()?.up_next), ["Track 12"]);
        svc.remove_from_queue(0)?;
        assert!(svc.queue()?.up_next.is_empty());
        Ok(())
    }

    #[test]
    fn shuffle_keeps_the_current_song_and_unshuffle_restores_order() -> ServiceResult<()> {
        let svc = service_with(20, 5)?;
        svc.toggle_shuffle()?;
        assert_eq!(current_name(&svc)?.as_deref(), Some("Track 5"));
        let upcoming: Vec<String> = svc
            .queue()?
            .upcoming
            .into_iter()
            .map(|(_, t)| t.name)
            .collect();
        assert_eq!(upcoming.len(), 19);
        assert!(!upcoming.contains(&"Track 5".to_string()));
        svc.toggle_shuffle()?;
        let upcoming: Vec<String> = svc
            .queue()?
            .upcoming
            .into_iter()
            .map(|(_, t)| t.name)
            .collect();
        assert_eq!(upcoming.first().map(String::as_str), Some("Track 6"));
        Ok(())
    }

    #[test]
    fn play_from_start_begins_at_the_top_without_shuffle() -> ServiceResult<()> {
        let svc = PlaybackService::new(Arc::new(SilentPlayer));
        svc.play_from_start((0..4).map(track).collect(), PlaybackContext::Adhoc)?;
        assert_eq!(current_name(&svc)?.as_deref(), Some("Track 0"));
        assert!(
            svc.play_from_start(Vec::new(), PlaybackContext::Adhoc)
                .is_err()
        );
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
