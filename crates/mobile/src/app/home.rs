//! The home screen's controls: the valve, the scrub bar, the dial and the
//! song, album and artist links.

use makepad_widgets::*;

use super::App;
use crate::model::{Screen, links};
use crate::worker::Play;

impl App {
    pub(super) fn on_home_taps(&mut self, cx: &mut Cx, actions: &Actions) {
        if self.tap(id!(home.playing.valve), actions) {
            self.toggle_play(cx);
        }
        if self.tap(id!(home.playing.next), actions) {
            self.puff(cx);
            self.play(Play::Next);
        }
        if self.tap(id!(home.playing.previous), actions) {
            // "Previous" restarts the song once it is a few seconds in.
            if self.position().as_secs() < 3 {
                self.puff(cx);
            }
            self.play(Play::Previous);
        }
        if self.tap(id!(home.playing.shuffle), actions) {
            self.play(Play::Shuffle);
        }
        if self.tap(id!(home.playing.repeat), actions) {
            self.play(Play::Repeat);
        }
        if self.tap(id!(home.playing.like), actions)
            && let Some(track) = &self.shown
        {
            self.play(Play::Like(track.id.clone()));
        }
        if self.tap(id!(home.playing.open_queue), actions)
            || self.tap(id!(home.next_up.full_queue), actions)
        {
            self.sync_queue(cx);
            self.push(cx, Screen::Queue);
        }
        if let Some(track) = self.shown.clone() {
            let (artist, album) = links(&track);
            if self.tap(id!(home.playing.artist), actions)
                || self.tap(id!(home.more_by.open_artist), actions)
            {
                self.open_artist(cx, artist);
            } else if self.tap(id!(home.playing.album), actions) {
                self.open_album(cx, album);
            }
        }
        if self.tap(id!(home.notice.open_spotify), actions)
            && robius_open::Uri::new("spotify:").open().is_err()
        {
            self.toast(cx, "Couldn't open the Spotify app. Is it installed?");
        }
        for (index, id) in [id!(home.n0), id!(home.n1), id!(home.n2), id!(home.n3)]
            .into_iter()
            .enumerate()
        {
            if self.tap(id, actions) {
                self.skip_ahead(cx, index);
            }
        }
        if let Some(details) = self.model.more_by.clone() {
            let releases: Vec<_> = details.albums.iter().chain(&details.singles).collect();
            for (index, id) in [
                id!(home.a0),
                id!(home.a1),
                id!(home.a2),
                id!(home.a3),
                id!(home.a4),
                id!(home.a5),
            ]
            .into_iter()
            .enumerate()
            {
                if self.tap(id, actions)
                    && let Some(album) = releases.get(index)
                {
                    self.open_album(cx, Some(album.id.clone()));
                }
            }
        }
        self.on_scrub(cx, actions);
        self.on_dial(cx, actions);
    }

    /// Jumps to the `index`-th song of the "up next" preview.
    pub(super) fn skip_ahead(&mut self, cx: &mut Cx, index: usize) {
        let queued = self.model.queue.up_next.len();
        let job = if index < queued {
            Play::SkipQueued(index)
        } else if let Some((position, _)) = self.model.queue.upcoming.get(index - queued) {
            Play::SkipUpcoming(*position)
        } else {
            // Autoplay songs can't be jumped to; "next" gets there.
            return;
        };
        self.puff(cx);
        self.play(job);
    }

    pub(super) fn on_scrub(&mut self, cx: &mut Cx, actions: &Actions) {
        let bar = self.ui.view(id!(home.playing.scrub));
        let rect = bar.area().rect(cx);
        let fraction = |x: f64| ((x - rect.pos.x) / rect.size.x.max(1.0)).clamp(0.0, 1.0) as f32;
        if self.shown.is_none() {
            return;
        }
        if let Some(down) = bar.finger_down(actions) {
            self.scrubbing = Some(fraction(down.abs.x));
            self.sync_progress(cx, true);
        } else if let Some(moved) = bar.finger_move(actions) {
            self.scrubbing = Some(fraction(moved.abs.x));
            self.sync_progress(cx, true);
        } else if let Some(up) = bar.finger_up(actions) {
            let target = fraction(up.abs.x);
            self.scrubbing = None;
            // Show the new spot now; the engine's report follows.
            if let Some(track) = &self.shown {
                self.model.playback.position = track.duration.mul_f32(target);
                self.resync();
            }
            self.play(Play::Seek(target));
            self.sync_progress(cx, true);
        }
    }

    pub(super) fn on_dial(&mut self, cx: &mut Cx, actions: &Actions) {
        let dial = self.ui.view(id!(home.playing.dial));
        let rect = dial.area().rect(cx);
        let centre = rect.pos + rect.size * 0.5;
        // The dial sweeps three quarters of a turn, from lower left round
        // the top to lower right, matching the shader.
        let value = |at: DVec2| {
            let turn =
                ((at.x - centre.x).atan2(-(at.y - centre.y)) / std::f64::consts::PI + 1.0) * 0.5;
            let turn = (turn + 0.5).fract();
            (((turn - 0.125) / 0.75).clamp(0.0, 1.0)) as f32
        };
        if let Some(down) = dial.finger_down(actions) {
            self.dialing = Some(value(down.abs));
        } else if let Some(moved) = dial.finger_move(actions) {
            self.dialing = Some(value(moved.abs));
        } else if let Some(up) = dial.finger_up(actions) {
            let volume = value(up.abs);
            self.dialing = None;
            self.model.playback.volume = volume;
            self.play(Play::Volume(volume));
            self.show_volume(cx, volume);
            return;
        } else {
            return;
        }
        if let Some(volume) = self.dialing {
            self.show_volume(cx, volume);
        }
    }
}
