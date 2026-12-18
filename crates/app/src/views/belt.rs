//! The page change: the new page rides into the main plate on a steam-driven
//! conveyor belt. A piston pushes the belt in strokes, so it lurches forward,
//! nearly stops, and lurches again, rattling as it goes, then clunks to a
//! halt. Up when opening something, down when going back. When the next
//! page has to load first, the old page rides off at once and the belt runs
//! empty until it's ready, so the wait looks like the machine working.

use std::f32::consts::TAU;
use std::time::Instant;

use gpui::{Bounds, IntoElement, Pixels, canvas, point, prelude::*, px, size};

use crate::theme::Theme;

/// How far below (or above) the page starts, in pixels.
const TRAVEL: f32 = 120.0;
/// Seconds the ride takes with the engine running, and when it's idle
/// (less pressure: a slower, more sluggish belt).
const RIDE_PLAYING: f32 = 0.46;
const RIDE_IDLE: f32 = 0.58;
/// Piston strokes in one ride.
const STROKES: f32 = 3.0;
/// How hard each stroke lurches: 0 is a smooth glide, 1 stops dead between
/// strokes.
const LURCH: f32 = 0.85;
/// Rattle at the start of the ride, in pixels; it dies down as it settles.
const RATTLE: f32 = 2.6;
/// Space between the belt's treads along the plate edges, in pixels.
const TREAD_GAP: f32 = 22.0;

/// Where the page is this frame.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Frame {
    /// Page offset, in pixels.
    pub(super) dx: f32,
    pub(super) dy: f32,
    /// Page opacity.
    pub(super) opacity: f32,
    /// How far the belt has moved so far, in pixels (for the treads).
    pub(super) moved: f32,
    /// How visible the treads are (1 while moving, fading to 0 at the end).
    pub(super) treads: f32,
}

/// The belt: idle, carrying the old page off, running empty while the next
/// page loads, or carrying the new page in.
#[derive(Debug)]
pub(super) struct Belt {
    state: State,
    /// What page the main plate showed last frame.
    shown: Option<String>,
    /// Where the belt was last frame along its run, in pixels; the treads
    /// follow it so they never jump between stages.
    last_position: f32,
    /// How far the treads have moved in all, in pixels.
    moved: f32,
    seed: u32,
}

#[derive(Debug, Clone, Copy)]
enum State {
    Idle,
    /// The old page is riding off; then the belt runs empty.
    Leaving {
        start: Instant,
        direction: f32,
    },
    /// The new page is riding in.
    Arriving {
        start: Instant,
        seconds: f32,
        /// 1 when the page comes up from below, -1 down from above.
        direction: f32,
    },
}

impl Default for Belt {
    fn default() -> Self {
        Self {
            state: State::Idle,
            shown: None,
            last_position: 0.0,
            moved: 0.0,
            seed: 0x51ab_e7c3,
        }
    }
}

/// Seconds the old page takes to ride off.
const LEAVE: f32 = 0.2;
/// How fast the empty belt runs while the next page loads, pixels a second.
const RUN_EMPTY: f32 = 360.0;
/// Longest the belt runs empty before bringing in whatever is showing
/// (a safety net; the caller normally swaps sooner).
const MAX_EMPTY: f32 = 3.0;

impl Belt {
    /// Starts carrying the current page off (upwards, or down if `back`)
    /// while the next one loads. Bring it in with [`Belt::arrive`].
    pub(super) fn leave(&mut self, back: bool, reduce: bool) {
        if reduce {
            return;
        }
        self.state = State::Leaving {
            start: Instant::now(),
            direction: if back { -1.0 } else { 1.0 },
        };
    }

    /// Whether the old page is riding off or the belt is running empty.
    pub(super) fn leaving(&self) -> bool {
        matches!(self.state, State::Leaving { .. })
    }

    /// Seconds the belt has been running empty, once the old page is off.
    pub(super) fn empty_for(&self) -> Option<f32> {
        match self.state {
            State::Leaving { start, .. } => {
                let seconds = start.elapsed().as_secs_f32();
                (seconds >= LEAVE).then_some(seconds - LEAVE)
            }
            _ => None,
        }
    }

    /// Brings in whatever page is showing now.
    pub(super) fn arrive(&mut self, playing: bool) {
        let direction = match self.state {
            State::Leaving { direction, .. } | State::Arriving { direction, .. } => direction,
            State::Idle => 1.0,
        };
        self.state = State::Arriving {
            start: Instant::now(),
            seconds: if playing { RIDE_PLAYING } else { RIDE_IDLE },
            direction,
        };
    }

    /// Call each frame with what page is showing. When it changes, the belt
    /// carries the new one in (down from above if `back`).
    pub(super) fn show(&mut self, page: String, back: bool, playing: bool, reduce: bool) {
        if self.shown.as_ref() == Some(&page) {
            return;
        }
        // The first page of the session just appears.
        let first = self.shown.is_none();
        self.shown = Some(page);
        if first || reduce {
            self.state = State::Idle;
            return;
        }
        if let State::Idle = self.state {
            self.state = State::Leaving {
                start: Instant::now(),
                direction: if back { -1.0 } else { 1.0 },
            };
        }
        self.arrive(playing);
    }

    /// Whether the belt is moving (keep drawing frames).
    pub(super) fn moving(&self) -> bool {
        !matches!(self.state, State::Idle)
    }

    /// Where the page is this frame.
    pub(super) fn frame(&mut self) -> Frame {
        let still = Frame {
            opacity: 1.0,
            ..Frame::default()
        };
        let (frame, position) = match self.state {
            State::Idle => return still,
            State::Leaving { start, direction } => {
                let seconds = start.elapsed().as_secs_f32();
                if seconds - LEAVE > MAX_EMPTY {
                    self.arrive(false);
                    return self.frame();
                }
                // Lurches off quickly (eases in), then the belt runs on empty.
                let t = (seconds / LEAVE).min(1.0);
                let gone = t * t;
                let position = if t < 1.0 {
                    TRAVEL * gone
                } else {
                    TRAVEL + RUN_EMPTY * (seconds - LEAVE)
                };
                let rattle = RATTLE * t;
                let frame = Frame {
                    dx: self.random() * rattle,
                    dy: -direction * TRAVEL * gone + self.random() * rattle * 0.6,
                    opacity: 1.0 - t,
                    moved: 0.0,
                    treads: (t * 4.0).min(1.0),
                };
                (frame, direction * position)
            }
            State::Arriving {
                start,
                seconds,
                direction,
            } => {
                let t = (start.elapsed().as_secs_f32() / seconds).min(1.0);
                if t >= 1.0 {
                    self.state = State::Idle;
                    return still;
                }
                // Eases out, with the piston strokes on top: speed swells and
                // drops to almost nothing between strokes, but never runs
                // backwards.
                let eased = 1.0 - (1.0 - t).powi(3);
                let stroked = eased - LURCH * (TAU * STROKES * eased).sin() / (TAU * STROKES);
                let left = 1.0 - stroked;
                // A clunk as it lands: a short dip past the end that springs
                // back.
                let clunk = if t > 0.82 {
                    let k = (t - 0.82) / 0.18;
                    3.0 * (k * std::f32::consts::PI).sin() * (1.0 - k)
                } else {
                    0.0
                };
                let rattle = RATTLE * (1.0 - t).powi(2);
                let frame = Frame {
                    dx: self.random() * rattle,
                    dy: direction * (TRAVEL * left - clunk) + self.random() * rattle * 0.6,
                    opacity: 0.25 + 0.75 * (t * 3.5).min(1.0),
                    moved: 0.0,
                    treads: ((1.0 - t) * 4.0).min(1.0),
                };
                (frame, direction * TRAVEL * stroked)
            }
        };
        // Follow the belt's travel; a new stage restarts its position, so
        // only count movement within a stage.
        let step = position - self.last_position;
        if step.abs() < TRAVEL {
            self.moved += step;
        }
        self.last_position = position;
        Frame {
            moved: self.moved,
            ..frame
        }
    }

    fn random(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        (self.seed as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

/// The belt's treads: brass slats running up the left and right edges of
/// the main plate while a page rides in. Put it in a `relative()` div.
pub(super) fn treads(frame: Frame, theme: &Theme) -> impl IntoElement {
    let color = theme.brass.opacity(0.55 * frame.treads);
    let shade = theme.iron.opacity(0.6 * frame.treads);
    canvas(
        |_, _, _| {},
        move |b: Bounds<Pixels>, (), window, _| {
            if frame.treads <= 0.0 {
                return;
            }
            let top = b.origin.y + px(14.);
            let bottom = b.origin.y + b.size.height - px(14.);
            let phase = (-frame.moved).rem_euclid(TREAD_GAP);
            for x in [b.origin.x + px(4.), b.origin.x + b.size.width - px(10.)] {
                // The track the slats run in.
                window.paint_quad(gpui::fill(
                    Bounds::new(point(x - px(1.), top), size(px(8.), bottom - top)),
                    shade,
                ));
                let mut y = top + px(phase);
                while y + px(3.) < bottom {
                    window.paint_quad(gpui::fill(
                        Bounds::new(point(x, y), size(px(6.), px(3.))),
                        color,
                    ));
                    y += px(TREAD_GAP);
                }
            }
        },
    )
    .absolute()
    .size_full()
    .top_0()
    .left_0()
}
