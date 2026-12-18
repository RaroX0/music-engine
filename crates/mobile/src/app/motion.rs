//! The animation clock: gears, the valve, pipe wisps and the steam that
//! hides a song change. Motion starts on the tap and runs on its own clock;
//! the slow work it hides happens on the background lanes.

use std::sync::Arc;
use std::time::{Duration, Instant};

use makepad_widgets::image_cache::ImageBuffer;
use makepad_widgets::*;

use super::{App, SteamPhase};
use crate::feed::Thumbs;
use crate::model::links;
use crate::worker::Load;

/// Gear speed while music plays, in radians a second.
const GEAR_SPEED: f64 = 0.22;
/// Seconds for the steam to cover the window, and to thin out again.
const STEAM_RISE: f64 = 0.32;
const STEAM_THIN: f64 = 0.85;
/// The steam never lifts sooner than this after covering.
const STEAM_MIN_HOLD: f64 = 0.16;
/// Give up waiting for cover art, or for a song that never came.
const ART_WAIT: f64 = 1.2;
const SONG_WAIT: f64 = 4.0;
/// How far plates tremble while the engine runs, in pixels.
const TREMBLE: f64 = 0.55;

impl App {
    /// Makes sure the animation clock is running.
    pub(super) fn wake(&mut self, cx: &mut Cx) {
        if !self.animating {
            self.animating = true;
            self.last_frame = None;
            self.frame = cx.new_next_frame();
        }
    }

    /// Whether music is playing, as the screen should show it: a tap on the
    /// valve shows at once, before the engine confirms.
    pub(super) fn shows_playing(&self) -> bool {
        match self.tapped_playing {
            Some((playing, at)) if at.elapsed() < Duration::from_millis(2500) => playing,
            _ => self.model.playback.is_playing,
        }
    }

    /// Starts the steam at once, for a tap that will change the song.
    pub(super) fn puff(&mut self, cx: &mut Cx) {
        self.expecting = true;
        if matches!(self.steam, SteamPhase::Clear | SteamPhase::Thinning) {
            self.steam = SteamPhase::Rising;
        }
        self.steam_held = 0.0;
        self.wake(cx);
    }

    /// The engine reported its state.
    pub(super) fn on_playback(&mut self, cx: &mut Cx) {
        if self
            .tapped_playing
            .is_some_and(|(playing, _)| playing == self.model.playback.is_playing)
        {
            self.tapped_playing = None;
        }
        let current = self.model.playback.current.as_ref().map(|t| &t.id);
        let shown = self.shown.as_ref().map(|t| &t.id);
        if current != shown {
            match self.steam {
                // Already covered: swap underneath right away.
                SteamPhase::Covering => self.swap_song(cx),
                SteamPhase::Rising => {}
                SteamPhase::Clear | SteamPhase::Thinning => {
                    if current.is_none() || shown.is_none() {
                        // Nothing to hide when the stage is empty.
                        self.swap_song(cx);
                    } else {
                        self.steam = SteamPhase::Rising;
                    }
                }
            }
        }
        self.sync_state(cx);
        self.sync_progress(cx, true);
        self.sync_next(cx);
        self.sync_queue(cx);
        self.sync_list(cx, false);
        self.sync_search(cx, false);
        self.wake(cx);
    }

    /// Puts the playing song on screen (called while the steam covers it).
    fn swap_song(&mut self, cx: &mut Cx) {
        self.expecting = false;
        self.shown = self.model.playback.current.clone();
        let artist = self.shown.as_ref().and_then(|t| links(t).0);
        if self.model.more_by.as_ref().map(|d| &d.artist.id) != artist.as_ref() {
            self.model.more_by = None;
            if let Some(artist) = artist {
                self.send(Load::Artist(artist));
            }
        }
        self.sync_playing(cx);
        self.sync_more_by(cx);
        self.sync_progress(cx, true);
    }

    /// Whether the big cover for the shown song is on screen (or it has none).
    fn cover_ready(&self) -> bool {
        let wanted = self.shown.as_ref().and_then(|t| self.model.cover(&t.album));
        wanted.is_none() || wanted == self.cover_shown
    }

    pub(super) fn on_frame(&mut self, cx: &mut Cx, time: f64) {
        let dt = self
            .last_frame
            .map_or(0.0, |last| (time - last).clamp(0.0, 0.05));
        self.last_frame = Some(time);
        self.clock += dt;

        let playing = self.shows_playing();
        let target = if playing { GEAR_SPEED } else { 0.0 };
        self.speed += (target - self.speed) * (dt * 2.2).min(1.0);
        self.spin += self.speed * dt;
        self.valve_kick *= (1.0 - dt * 3.5).max(0.0);
        self.valve += (self.speed * 2.6 + self.valve_kick) * dt;

        match self.steam {
            SteamPhase::Clear => {}
            SteamPhase::Rising => {
                self.steam_amount += dt / STEAM_RISE;
                if self.steam_amount >= 1.0 {
                    self.steam_amount = 1.0;
                    self.steam = SteamPhase::Covering;
                    self.steam_held = 0.0;
                    let current = self.model.playback.current.as_ref().map(|t| &t.id);
                    if current != self.shown.as_ref().map(|t| &t.id) {
                        self.swap_song(cx);
                    }
                }
            }
            SteamPhase::Covering => {
                self.steam_held += dt;
                let arrived = !self.expecting || self.steam_held > SONG_WAIT;
                let dressed = self.cover_ready() || self.steam_held > ART_WAIT;
                if self.steam_held > STEAM_MIN_HOLD && arrived && dressed {
                    self.expecting = false;
                    self.steam = SteamPhase::Thinning;
                }
            }
            SteamPhase::Thinning => {
                self.steam_amount -= dt / STEAM_THIN;
                if self.steam_amount <= 0.0 {
                    self.steam_amount = 0.0;
                    self.steam = SteamPhase::Clear;
                }
            }
        }

        let tremble = TREMBLE * (self.speed / GEAR_SPEED).clamp(0.0, 1.0);
        let shake_x = (self.clock * 61.0).sin() * tremble;
        let shake_y = (self.clock * 47.0).cos() * tremble;
        let wisps = (self.speed / GEAR_SPEED).clamp(0.0, 1.0);

        let backdrop = self.ui.view(id!(backdrop));
        backdrop.apply_over(
            cx,
            live! {draw_bg: {spin: (self.spin), shake_x: (shake_x), shake_y: (shake_y)}},
        );
        backdrop.redraw(cx);
        let frame = self.ui.view(id!(home.playing.frame));
        frame.apply_over(
            cx,
            live! {draw_bg: {spin: (-self.spin * 1.6), shake_x: (shake_x), shake_y: (shake_y)}},
        );
        frame.redraw(cx);
        let valve = self.ui.view(id!(home.playing.valve));
        valve.apply_over(cx, live! {draw_bg: {angle: (self.valve)}});
        valve.redraw(cx);
        let pipe = self.ui.view(id!(pipe));
        pipe.apply_over(cx, live! {draw_bg: {t: (self.clock), steam: (wisps)}});
        pipe.redraw(cx);
        let steam = self.ui.view(id!(steam));
        steam.apply_over(
            cx,
            live! {draw_bg: {t: (self.clock), amount: (self.steam_amount)}},
        );
        steam.redraw(cx);

        self.sync_progress(cx, false);

        let moving = self.speed > 0.002
            || self.valve_kick > 0.02
            || playing
            || self.steam != SteamPhase::Clear;
        if moving {
            self.frame = cx.new_next_frame();
        } else {
            self.animating = false;
        }
    }

    /// Cover art arrived from the art lane.
    pub(super) fn on_art(
        &mut self,
        cx: &mut Cx,
        url: &str,
        big: bool,
        width: usize,
        height: usize,
        rgba: &Arc<Vec<u8>>,
    ) {
        let Ok(buffer) = ImageBuffer::new(rgba, width, height) else {
            return;
        };
        let texture = buffer.into_new_texture(cx);
        if big {
            let wanted = self.shown.as_ref().and_then(|t| self.model.cover(&t.album));
            if wanted.as_deref() == Some(url) {
                let image = self.ui.image(id!(home.playing.frame.cover));
                image.set_texture(cx, Some(texture));
                image.set_visible(cx, true);
                self.cover_shown = Some(url.to_owned());
                self.ui.view(id!(home)).redraw(cx);
            }
        } else {
            cx.get_global::<Thumbs>()
                .textures
                .insert(url.to_owned(), texture);
            // Thumbnails outside the lists are set by hand.
            self.sync_next(cx);
            self.sync_more_by(cx);
            self.sync_mini(cx);
            self.ui.redraw(cx);
        }
    }

    /// Asks the art lane for the covers the lists found missing.
    pub(super) fn fetch_wanted_art(&mut self, cx: &mut Cx) {
        let wanted = std::mem::take(&mut cx.get_global::<Thumbs>().wanted);
        if let Some(workers) = &self.workers {
            for url in wanted {
                workers.art(url, false);
            }
        }
    }

    /// Shows a message for a few seconds.
    pub(super) fn toast(&mut self, cx: &mut Cx, message: &str) {
        self.ui.label(id!(toast.text)).set_text(cx, message);
        self.ui.view(id!(toast)).set_visible(cx, true);
        cx.stop_timer(self.toast_timer);
        self.toast_timer = cx.start_timeout(4.5);
        self.ui.redraw(cx);
    }

    /// The playback position right now, extrapolated since the last report.
    pub(super) fn position(&self) -> Duration {
        let state = &self.model.playback;
        let mut position = state.position;
        if state.is_playing
            && let Some(at) = self.synced
        {
            position += at.elapsed();
        }
        match &state.current {
            Some(track) => position.min(track.duration),
            None => Duration::ZERO,
        }
    }

    /// Marks "now" as the moment the position was last known.
    pub(super) fn resync(&mut self) {
        self.synced = Some(Instant::now());
    }
}
