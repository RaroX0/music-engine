//! Playback on a Spotify Connect device, steered over the Web API.
//!
//! The device (normally the Spotify app on the same phone) makes the sound.
//! Each song is handed over together with the songs planned after it, so the
//! device keeps going by itself while this app sleeps in the background; a
//! light poll follows along and reports what the device did.

use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

use reqwest::Method;
use rusty_models::{Track, TrackId};
use rusty_services::{Player, PlayerError, PlayerEvent, PlayerEventHandler};
use serde::Deserialize;

use super::API;
use super::auth::RemoteSignIn;
use super::client::{Client, Failure};
use crate::webmodel::{WebTrack, map_track};

/// How often the device is asked what it is doing.
const POLL: Duration = Duration::from_secs(2);
/// After a command the device's report lags; polls are skipped this long.
const SETTLE: Duration = Duration::from_millis(1500);
/// When the plan changed after hand-over, the song is cut this close to its
/// end so the right one starts instead of the stale one.
const CUT_BEFORE_END: Duration = Duration::from_millis(350);
/// Message when no device can be found.
const NO_DEVICE: &str = "Spotify isn't awake on any device. Open the Spotify app on this \
     phone once, then try again.";

#[derive(Default)]
struct State {
    device: Option<String>,
    supports_volume: bool,
    /// Songs handed to the device; `handed[cursor]` is the one the queue
    /// believes is playing.
    handed: Vec<TrackId>,
    cursor: usize,
    /// Set while the queue catches up with a device that moved ahead: the
    /// index in `handed` the device is at.
    catching_up_to: Option<usize>,
    /// The plan changed since hand-over, so the device's next song is wrong.
    stale: bool,
    /// Whether a song is loaded and the device is worth polling.
    active: bool,
    quiet_until: Option<Instant>,
    was_playing: bool,
    /// The device was seen playing since the last load or pause from here.
    /// Until then, "stopped at 0:00" is just buffering, not the end.
    heard: bool,
    last_volume: Option<u8>,
}

struct Shared {
    client: Arc<Client>,
    state: Mutex<State>,
    handler: Mutex<Option<PlayerEventHandler>>,
}

/// A [`Player`] that plays on a Spotify Connect device.
pub struct ConnectPlayer {
    shared: Arc<Shared>,
}

impl ConnectPlayer {
    /// Starts the player and its background poll.
    pub fn start(sign_in: &RemoteSignIn) -> Result<Self, crate::SpotifyError> {
        let shared = Arc::new(Shared {
            client: sign_in.client.clone(),
            state: Mutex::new(State::default()),
            handler: Mutex::new(None),
        });
        let weak: Weak<Shared> = Arc::downgrade(&shared);
        std::thread::Builder::new()
            .name("connect-poll".into())
            .spawn(move || {
                loop {
                    std::thread::sleep(POLL);
                    match weak.upgrade() {
                        Some(shared) => shared.poll(),
                        None => break,
                    }
                }
            })
            .map_err(|e| crate::SpotifyError::Setup(e.to_string()))?;
        Ok(Self { shared })
    }
}

impl Shared {
    fn state(&self) -> Result<MutexGuard<'_, State>, PlayerError> {
        self.state
            .lock()
            .map_err(|_| PlayerError("player state unavailable".into()))
    }

    fn emit(&self, event: PlayerEvent) {
        if let Ok(handler) = self.handler.lock()
            && let Some(handler) = handler.as_ref()
        {
            handler(event);
        }
    }

    /// Picks the device to play on: the active one, else a phone, else any.
    fn find_device(&self) -> Result<Device, PlayerError> {
        let list: Devices = self
            .client
            .get(&format!("{API}/me/player/devices"), &[])
            .map_err(|e| PlayerError(e.to_string()))?;
        let usable = || {
            list.devices
                .iter()
                .filter(|d| d.id.is_some() && !d.is_restricted)
        };
        usable()
            .find(|d| d.is_active)
            .or_else(|| usable().find(|d| d.kind.eq_ignore_ascii_case("smartphone")))
            .or_else(|| usable().next())
            .cloned()
            .ok_or_else(|| PlayerError(NO_DEVICE.into()))
    }

    /// The device id to address, looked up on first use.
    fn device_id(&self) -> Result<String, PlayerError> {
        if let Some(id) = self.state()?.device.clone() {
            return Ok(id);
        }
        let device = self.find_device()?;
        let id = device.id.clone().unwrap_or_default();
        let mut state = self.state()?;
        state.device = Some(id.clone());
        state.supports_volume = device.supports_volume;
        Ok(id)
    }

    /// Sends a player command. If the remembered device has gone away, looks
    /// for one again and retries once.
    fn command(
        &self,
        method: Method,
        path: &str,
        query: &[(&str, &str)],
        body: Option<serde_json::Value>,
    ) -> Result<(), PlayerError> {
        let mut retried = false;
        loop {
            let device = self.device_id()?;
            let mut full: Vec<(&str, &str)> = query.to_vec();
            full.push(("device_id", &device));
            let url = format!("{API}/me/player{path}");
            match self
                .client
                .try_send(method.clone(), &url, &full, body.clone())
            {
                Ok(_) => {
                    self.state()?.quiet_until = Some(Instant::now() + SETTLE);
                    return Ok(());
                }
                Err(failure) if failure.status == 404 && !retried => {
                    retried = true;
                    self.state()?.device = None;
                }
                Err(failure) => return Err(PlayerError(describe(failure))),
            }
        }
    }

    /// Asks the device what it is doing and reports changes.
    fn poll(&self) {
        let skip = self.state.lock().map_or(true, |state| {
            !state.active
                || state
                    .quiet_until
                    .is_some_and(|until| Instant::now() < until)
        });
        if skip {
            return;
        }
        let text = match self
            .client
            .try_send(Method::GET, &format!("{API}/me/player"), &[], None)
        {
            Ok(text) => text,
            Err(failure) => {
                log::warn!("couldn't read the player state: {}", failure.message);
                return;
            }
        };
        // 204 (empty): nothing is playing anywhere.
        let report = serde_json::from_str::<Report>(&text).ok();
        let mut cut_in = None;
        let events = match self.state.lock() {
            Ok(mut state) => {
                // A command may have gone out while the request was in flight.
                if state
                    .quiet_until
                    .is_some_and(|until| Instant::now() < until)
                {
                    return;
                }
                let events = digest(&mut state, report.as_ref());
                if let Some(report) = &report
                    && state.stale
                    && report.is_playing
                    && let Some(left) = report.left_of_current(&state)
                    && left < POLL + CUT_BEFORE_END + SETTLE
                {
                    cut_in = Some(left.saturating_sub(CUT_BEFORE_END));
                    state.active = false;
                    state.was_playing = false;
                }
                events
            }
            Err(_) => return,
        };
        for event in events {
            self.emit(event);
        }
        if let Some(wait) = cut_in {
            // The device would play a stale song next: end this one ourselves
            // so the queue starts the right one.
            std::thread::sleep(wait);
            self.emit(PlayerEvent::EndOfTrack);
        }
    }
}

/// Turns one device report into events, updating the bookkeeping.
fn digest(state: &mut State, report: Option<&Report>) -> Vec<PlayerEvent> {
    let mut events = Vec::new();
    let Some(report) = report else {
        if state.was_playing {
            state.was_playing = false;
            events.push(PlayerEvent::Paused {
                position: Duration::ZERO,
            });
        }
        return events;
    };
    if let Some(device) = &report.device {
        state.supports_volume = device.supports_volume;
        if let Some(volume) = device.volume_percent
            && state.last_volume != Some(volume)
        {
            let first = state.last_volume.is_none();
            state.last_volume = Some(volume);
            if !first || device.supports_volume {
                events.push(PlayerEvent::Volume(volume));
            }
        }
    }
    let position = Duration::from_millis(report.progress_ms.unwrap_or(0));
    let Some(playing) = report.item.as_ref().and_then(|i| i.id.as_deref()) else {
        return events;
    };
    let known = state.handed.iter().position(|id| id.as_str() == playing);
    match known {
        // The device moved ahead inside the plan (it kept playing while the
        // app slept): step the queue forward once per song.
        Some(index) if index > state.cursor => {
            state.catching_up_to = Some(index);
            if let Some(track) = report.track() {
                for _ in state.cursor..index {
                    events.push(PlayerEvent::Moved(track.clone()));
                }
            }
        }
        // The plan ran out: the device stopped and rewound.
        Some(_) if !report.is_playing && position.is_zero() && state.heard => {
            state.active = false;
            state.was_playing = false;
            state.heard = false;
            events.push(PlayerEvent::EndOfTrack);
            return events;
        }
        Some(_) => {}
        // A song outside the plan: Spotify's autoplay, or a pick made in the
        // Spotify app.
        None => {
            if let Some(track) = report.track() {
                state.handed = vec![track.id.clone()];
                state.cursor = 0;
                state.stale = false;
                state.heard = false;
                events.push(PlayerEvent::Moved(track));
            }
        }
    }
    if report.is_playing {
        state.heard = true;
        events.push(PlayerEvent::Playing { position });
    } else if state.was_playing {
        events.push(PlayerEvent::Paused { position });
    }
    state.was_playing = report.is_playing;
    events
}

impl Player for ConnectPlayer {
    fn load(&self, track: &Track) -> Result<(), PlayerError> {
        self.load_with_upcoming(track, &[])
    }

    fn load_with_upcoming(&self, track: &Track, upcoming: &[Track]) -> Result<(), PlayerError> {
        {
            let mut state = self.shared.state()?;
            // The device already moved to this song by itself: follow along
            // without restarting it.
            if let Some(target) = state.catching_up_to {
                let from = state.cursor + 1;
                let found = state
                    .handed
                    .iter()
                    .enumerate()
                    .skip(from)
                    .take(target + 1 - from.min(target + 1))
                    .find(|(_, id)| **id == track.id)
                    .map(|(i, _)| i);
                if let Some(index) = found {
                    state.cursor = index;
                    if index == target {
                        state.catching_up_to = None;
                    }
                    let planned = state.handed.iter().skip(index + 1);
                    state.stale = !planned.eq(upcoming.iter().map(|t| &t.id));
                    return Ok(());
                }
                state.catching_up_to = None;
            }
        }
        let ids: Vec<TrackId> = std::iter::once(track)
            .chain(upcoming)
            .map(|t| t.id.clone())
            .collect();
        let uris: Vec<String> = ids.iter().map(|id| format!("spotify:track:{id}")).collect();
        self.shared.command(
            Method::PUT,
            "/play",
            &[],
            Some(serde_json::json!({ "uris": uris })),
        )?;
        let mut state = self.shared.state()?;
        state.handed = ids;
        state.cursor = 0;
        state.stale = false;
        state.active = true;
        state.was_playing = true;
        state.heard = false;
        Ok(())
    }

    fn plan_changed(&self, upcoming: &[Track]) {
        if let Ok(mut state) = self.shared.state.lock() {
            let planned = state.handed.iter().skip(state.cursor + 1);
            state.stale = !planned.eq(upcoming.iter().map(|t| &t.id));
        }
    }

    fn play(&self) -> Result<(), PlayerError> {
        self.shared.command(Method::PUT, "/play", &[], None)?;
        let mut state = self.shared.state()?;
        state.active = true;
        state.was_playing = true;
        Ok(())
    }

    fn pause(&self) -> Result<(), PlayerError> {
        self.shared.command(Method::PUT, "/pause", &[], None)?;
        let mut state = self.shared.state()?;
        state.was_playing = false;
        state.heard = false;
        Ok(())
    }

    fn skip_next(&self) -> Result<(), PlayerError> {
        self.shared.command(Method::POST, "/next", &[], None)
    }

    fn seek(&self, position: Duration) -> Result<(), PlayerError> {
        let ms = position.as_millis().to_string();
        self.shared
            .command(Method::PUT, "/seek", &[("position_ms", &ms)], None)
    }

    fn set_volume(&self, volume: f32) -> Result<(), PlayerError> {
        self.shared.device_id()?;
        if !self.shared.state()?.supports_volume {
            return Err(PlayerError(
                "Spotify doesn't let apps set this device's volume. Use its volume buttons.".into(),
            ));
        }
        // Clamped to 0..=100 first, so the cast can't truncate.
        let percent = (volume.clamp(0.0, 1.0) * 100.0).round() as u8;
        self.shared.command(
            Method::PUT,
            "/volume",
            &[("volume_percent", &percent.to_string())],
            None,
        )?;
        self.shared.state()?.last_volume = Some(percent);
        Ok(())
    }

    fn set_event_handler(&self, handler: PlayerEventHandler) {
        if let Ok(mut slot) = self.shared.handler.lock() {
            *slot = Some(handler);
        }
    }
}

/// A message the user can act on for a failed player command.
fn describe(failure: Failure) -> String {
    match (failure.status, failure.reason.as_deref()) {
        (404, _) | (_, Some("NO_ACTIVE_DEVICE")) => NO_DEVICE.into(),
        (403, Some("PREMIUM_REQUIRED")) => "Playback control needs Spotify Premium.".into(),
        (403, _) => format!(
            "{}. For playback, Spotify Premium is also required",
            failure.message
        ),
        _ => failure.message,
    }
}

#[derive(Deserialize)]
struct Devices {
    #[serde(default)]
    devices: Vec<Device>,
}

#[derive(Deserialize, Clone, Default)]
struct Device {
    id: Option<String>,
    #[serde(default)]
    is_active: bool,
    #[serde(default)]
    is_restricted: bool,
    #[serde(default, rename = "type")]
    kind: String,
    volume_percent: Option<u8>,
    #[serde(default)]
    supports_volume: bool,
}

/// The part of `GET /me/player` the player follows.
#[derive(Deserialize, Default)]
struct Report {
    device: Option<Device>,
    #[serde(default)]
    is_playing: bool,
    progress_ms: Option<u64>,
    item: Option<Item>,
}

#[derive(Deserialize)]
struct Item {
    id: Option<String>,
    #[serde(default)]
    duration_ms: u64,
    #[serde(flatten)]
    rest: serde_json::Value,
}

impl Report {
    /// The playing song as a model, when it is a track.
    fn track(&self) -> Option<Track> {
        let item = self.item.as_ref()?;
        let mut value = item.rest.clone();
        let object = value.as_object_mut()?;
        object.insert("id".into(), serde_json::json!(item.id));
        object.insert("duration_ms".into(), serde_json::json!(item.duration_ms));
        serde_json::from_value::<WebTrack>(value)
            .ok()
            .and_then(map_track)
    }

    /// Time left in the song, when it is the one the queue believes plays.
    fn left_of_current(&self, state: &State) -> Option<Duration> {
        let item = self.item.as_ref()?;
        let current = state.handed.get(state.cursor)?;
        (item.id.as_deref() == Some(current.as_str())).then(|| {
            Duration::from_millis(
                item.duration_ms
                    .saturating_sub(self.progress_ms.unwrap_or(0)),
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(id: &str, is_playing: bool, progress_ms: u64) -> Report {
        let json = serde_json::json!({
            "is_playing": is_playing,
            "progress_ms": progress_ms,
            "device": {"id": "d", "volume_percent": 40, "supports_volume": false},
            "item": {"id": id, "name": id, "duration_ms": 200_000, "artists": [],
                     "album": {"id": "al", "name": "Al"}}
        });
        serde_json::from_value(json).unwrap_or_default()
    }

    fn state(handed: &[&str]) -> State {
        State {
            handed: handed.iter().map(|id| TrackId::new(*id)).collect(),
            active: true,
            was_playing: true,
            heard: true,
            ..State::default()
        }
    }

    #[test]
    fn a_device_that_moved_ahead_steps_the_queue_once_per_song() {
        let mut state = state(&["a", "b", "c"]);
        let events = digest(&mut state, Some(&report("c", true, 5_000)));
        let moved = events
            .iter()
            .filter(|e| matches!(e, PlayerEvent::Moved(t) if t.id.as_str() == "c"))
            .count();
        assert_eq!(moved, 2);
        assert_eq!(state.catching_up_to, Some(2));
        assert!(matches!(
            events.last(),
            Some(PlayerEvent::Playing { position }) if *position == Duration::from_secs(5)
        ));
    }

    #[test]
    fn a_stopped_and_rewound_device_means_the_plan_ended() {
        let mut state = state(&["a"]);
        let events = digest(&mut state, Some(&report("a", false, 0)));
        assert_eq!(events, [PlayerEvent::EndOfTrack]);
        assert!(!state.active);
        // Right after a load the same report only means "still buffering".
        let mut loading = State {
            heard: false,
            ..self::state(&["a"])
        };
        let events = digest(&mut loading, Some(&report("a", false, 0)));
        assert!(!events.contains(&PlayerEvent::EndOfTrack));
    }

    #[test]
    fn a_song_outside_the_plan_is_reported_as_a_move() {
        let mut state = state(&["a", "b"]);
        let events = digest(&mut state, Some(&report("zzz", true, 1_000)));
        assert!(matches!(&events[0], PlayerEvent::Moved(t) if t.id.as_str() == "zzz"));
        assert_eq!(state.handed, [TrackId::new("zzz")]);
    }

    #[test]
    fn pausing_is_reported_once_and_phone_volume_is_left_alone() {
        let mut state = state(&["a"]);
        let events = digest(&mut state, Some(&report("a", false, 9_000)));
        assert_eq!(
            events,
            [PlayerEvent::Paused {
                position: Duration::from_secs(9)
            }]
        );
        assert!(digest(&mut state, Some(&report("a", false, 9_000))).is_empty());
    }
}
