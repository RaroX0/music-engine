//! The steam that rolls over the whole window when the song (or the open
//! playlist) changes, so the change happens out of sight.
//!
//! GPUI has no custom shaders, so the steam is rendered once on the CPU at
//! startup (on background threads) into a short sequence of frames, then
//! played back as an image overlay. A random time offset makes every launch
//! billow a little differently.

use std::sync::Arc;
use std::time::Instant;

use gpui::{AnyElement, ObjectFit, RenderImage, div, img, prelude::*};
use image::{Frame, RgbaImage};

/// How long the steam takes to fill the window.
const RISE: f32 = 0.62;
/// How long the window stays fully covered (the swap happens in here).
const HOLD: f32 = 0.26;
/// How long the steam takes to clear.
const FALL: f32 = 1.30;
/// The whole effect, in seconds.
const TOTAL: f32 = RISE + HOLD + FALL;
/// When, in seconds, the hidden swap happens.
const SWAP_AT: f32 = RISE + HOLD * 0.4;

/// Size of each rendered frame; it is stretched over the window.
const WIDTH: u32 = 400;
const HEIGHT: u32 = 250;
/// Frames over the whole effect (about 29 a second, cross-faded).
const FRAMES: usize = 64;

/// The longest the steam waits for a slow change before clearing anyway.
const MAX_WAIT: f32 = 4.0;
/// While waiting, the covered steam drifts back and forth through its
/// fully covered frames at this fraction of normal speed.
const HOLD_DRIFT: f32 = 0.35;

/// Steam frames (once rendered) and the effect currently running, if any.
///
/// The effect runs on its own clock. While something it hides is still
/// loading, the clock stops at the swap point and the covered steam keeps
/// billowing, so a slow load reads as thick steam rather than a frozen app.
#[derive(Default)]
pub(super) struct Steam {
    frames: Option<Arc<Vec<Arc<RenderImage>>>>,
    /// Seconds into the effect, while it runs.
    clock: Option<f32>,
    last: Option<Instant>,
    swapped: bool,
    /// Something hidden by the steam is still loading.
    waiting: bool,
    /// Seconds spent holding at full cover.
    held: f32,
    /// Hold no longer than this many seconds.
    wait_limit: f32,
}

/// What [`Steam::tick`] says the caller should do this frame.
pub(super) struct Tick {
    /// The steam just covered the window: apply the pending change now.
    pub(super) swap: bool,
    /// The effect is still running: draw another frame.
    pub(super) running: bool,
}

impl Steam {
    /// Stores the frames once the background render finishes.
    pub(super) fn set_frames(&mut self, frames: Vec<Arc<RenderImage>>) {
        self.frames = Some(Arc::new(frames));
    }

    /// Whether the steam can play (frames are ready).
    pub(super) fn ready(&self) -> bool {
        self.frames.is_some()
    }

    /// Whether the steam is rising or covering, i.e. a swap is still to come.
    pub(super) fn before_swap(&self) -> bool {
        self.clock.is_some() && !self.swapped
    }

    /// Starts the effect unless it is already running.
    pub(super) fn start(&mut self) {
        if self.clock.is_none() {
            self.clock = Some(0.0);
            self.last = Some(Instant::now());
            self.swapped = false;
            self.waiting = false;
            self.held = 0.0;
            self.wait_limit = MAX_WAIT;
        }
    }

    /// Keeps waiting, but for at most `seconds` more of holding.
    pub(super) fn wait_at_most(&mut self, seconds: f32) {
        self.wait_limit = self.wait_limit.min(self.held + seconds);
    }

    /// Holds the steam at full cover until [`Steam::done_waiting`].
    pub(super) fn wait(&mut self) {
        if self.before_swap() {
            self.waiting = true;
        }
    }

    /// What the steam was hiding is ready: let it clear.
    pub(super) fn done_waiting(&mut self) {
        self.waiting = false;
    }

    /// How much of the window the steam covers right now (0 to 1).
    pub(super) fn cover(&self) -> f32 {
        self.clock.map_or(0.0, cover_at)
    }

    /// Advances the effect; call once per drawn frame.
    pub(super) fn tick(&mut self) -> Tick {
        let Some(clock) = self.clock else {
            return Tick {
                swap: false,
                running: false,
            };
        };
        let now = Instant::now();
        let dt = self
            .last
            .map_or(0.0, |last| (now - last).as_secs_f32().min(0.1));
        self.last = Some(now);
        let mut clock = clock + dt;
        if self.waiting && clock >= SWAP_AT {
            clock = SWAP_AT;
            self.held += dt;
            if self.held > self.wait_limit {
                self.waiting = false;
            }
        }
        self.clock = Some(clock);
        let swap = !self.swapped && !self.waiting && clock >= SWAP_AT;
        if swap {
            self.swapped = true;
        }
        if clock >= TOTAL {
            self.clock = None;
            return Tick {
                swap: !self.swapped || swap,
                running: false,
            };
        }
        Tick {
            swap,
            running: true,
        }
    }

    /// The overlay for this frame: two neighbouring frames cross-faded.
    pub(super) fn overlay(&self) -> Option<AnyElement> {
        let clock = self.clock?;
        let frames = self.frames.as_ref()?;
        let step = TOTAL / (FRAMES - 1) as f32;
        let mut position = (clock / TOTAL).clamp(0.0, 1.0) * (FRAMES - 1) as f32;
        if self.held > 0.0 && !self.swapped {
            // Drift back and forth through the fully covered frames.
            let first = (RISE / step).ceil();
            let last = ((RISE + HOLD) / step).floor();
            let span = (last - first).max(1.0);
            let travel = (self.held / step * HOLD_DRIFT) % (2.0 * span);
            let offset = if travel > span {
                2.0 * span - travel
            } else {
                travel
            };
            position = (SWAP_AT / step).min(last) - offset.min(span);
            position = position.max(first);
        }
        let index = (position.floor() as usize).min(FRAMES - 1);
        let next = (index + 1).min(FRAMES - 1);
        let blend = position - index as f32;
        let layer = |frame: &Arc<RenderImage>, opacity: f32| {
            img(frame.clone())
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .object_fit(ObjectFit::Fill)
                .opacity(opacity)
        };
        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .child(layer(&frames[index], 1.0))
                .child(layer(&frames[next], blend))
                .into_any_element(),
        )
    }
}

/// Steam cover over time: rise, hold, clear.
fn cover_at(elapsed: f32) -> f32 {
    let ease = |x: f32| {
        let x = x.clamp(0.0, 1.0);
        x * x * (3.0 - 2.0 * x)
    };
    if elapsed < RISE {
        ease(elapsed / RISE)
    } else if elapsed < RISE + HOLD {
        1.0
    } else {
        1.0 - ease((elapsed - RISE - HOLD) / FALL)
    }
}

/// Renders every frame of the effect. Slow-ish (a second or two), so run it
/// on a background thread.
pub(super) fn render_frames(seed: f32) -> Vec<Arc<RenderImage>> {
    // The noise drifts faster while the steam is thick, as in the prototype.
    let step = TOTAL / (FRAMES - 1) as f32;
    let mut times = Vec::with_capacity(FRAMES);
    let mut t = seed;
    for i in 0..FRAMES {
        let cover = cover_at(i as f32 * step);
        times.push((cover, t));
        t += step * (1.0 + 1.8 * cover);
    }
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let mut frames: Vec<Option<RgbaImage>> = vec![None; FRAMES];
    std::thread::scope(|scope| {
        for (chunk_index, chunk) in frames.chunks_mut(FRAMES.div_ceil(threads)).enumerate() {
            let times = &times;
            let start = chunk_index * FRAMES.div_ceil(threads);
            scope.spawn(move || {
                for (offset, slot) in chunk.iter_mut().enumerate() {
                    let (cover, t) = times[start + offset];
                    *slot = Some(render_frame(cover, t));
                }
            });
        }
    });
    frames
        .into_iter()
        .flatten()
        .map(|image| Arc::new(RenderImage::new(vec![Frame::new(image)])))
        .collect()
}

fn hash(x: f32, y: f32) -> f32 {
    let v = (x * 127.1 + y * 311.7).sin() * 43_758.547;
    v - v.floor()
}

fn noise(x: f32, y: f32) -> f32 {
    let (ix, iy) = (x.floor(), y.floor());
    let (fx, fy) = (x - ix, y - iy);
    let (ux, uy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let a = hash(ix, iy);
    let b = hash(ix + 1.0, iy);
    let c = hash(ix, iy + 1.0);
    let d = hash(ix + 1.0, iy + 1.0);
    let top = a + (b - a) * ux;
    let bottom = c + (d - c) * ux;
    top + (bottom - top) * uy
}

/// Five octaves of value noise, rotated between octaves.
fn fbm(mut x: f32, mut y: f32) -> f32 {
    let (mut value, mut amplitude) = (0.0, 0.5);
    for _ in 0..5 {
        value += amplitude * noise(x, y);
        (x, y) = (1.6 * x - 1.2 * y, 1.2 * x + 1.6 * y);
        amplitude *= 0.5;
    }
    value
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Steam density at `(u, v)`, where v = 0 is the bottom of the window. The
/// steam rolls in from the bottom and the right.
fn density(u: f32, v: f32, cover: f32, t: f32) -> f32 {
    let aspect = WIDTH as f32 / HEIGHT as f32;
    let (px, py) = (u * aspect * 1.5, v * 1.5);
    let qx = fbm(px * 0.7, py * 0.7 - t * 0.22);
    let qy = fbm(px * 0.7 + 5.2 - t * 0.06, py * 0.7 + 1.3 - t * 0.16);
    let n = fbm(px + 1.1 * qx + t * 0.03, py + 1.1 * qy - t * 0.28);
    let n = smoothstep(0.25, 0.85, n);
    let edge = v * 0.72 + (1.0 - u) * 0.28;
    smoothstep(-0.12, 0.35, cover * 2.1 - 0.5 - edge + (n - 0.5) * 0.8) * (0.6 + 0.7 * n)
        + cover * cover * 0.5
}

/// One frame: density on a grid, then lit from a lamp at the top left by
/// comparing each point with points nearer the lamp.
fn render_frame(cover: f32, t: f32) -> RgbaImage {
    // Light direction in pixels (towards the top left), and the margin the
    // grid needs so those samples exist at the edges.
    const LX: i32 = -11;
    const LY: i32 = -10;
    const MARGIN: i32 = 28;
    let (w, h) = (WIDTH as i32, HEIGHT as i32);
    let gw = w + MARGIN;
    let gh = h + MARGIN;
    let mut grid = vec![0.0_f32; (gw * gh) as usize];
    for gy in 0..gh {
        for gx in 0..gw {
            let x = gx - MARGIN;
            let y = gy - MARGIN;
            let u = (x as f32 + 0.5) / w as f32;
            let v = 1.0 - (y as f32 + 0.5) / h as f32;
            grid[(gy * gw + gx) as usize] = density(u, v, cover, t);
        }
    }
    let at = |x: i32, y: i32| {
        let gx = (x + MARGIN).clamp(0, gw - 1);
        let gy = (y + MARGIN).clamp(0, gh - 1);
        grid[(gy * gw + gx) as usize]
    };

    let mut image = RgbaImage::new(WIDTH, HEIGHT);
    let solid = smoothstep(0.86, 0.98, cover);
    for y in 0..h {
        for x in 0..w {
            let d = at(x, y);
            let alpha = smoothstep(0.02, 1.05, d).max(solid);
            if alpha <= 0.004 {
                continue;
            }
            let d1 = at(x + LX, y + LY);
            let d2 = at(x + LX * 5 / 2, y + LY * 5 / 2);
            let lit = (0.72 + (d - d1) * 1.3 + (d - d2) * 0.55).clamp(0.3, 1.0);
            let thick = d.clamp(0.0, 1.6);
            let u = (x as f32 + 0.5) / w as f32;
            let v = 1.0 - (y as f32 + 0.5) / h as f32;
            // Dark, warm steam: never brighter than the app's text.
            let shadow = [0.13, 0.11, 0.095];
            let light = [0.50, 0.46, 0.41];
            let dense = smoothstep(0.7, 1.6, thick) * 0.4;
            let lamp = (1.0 - ((u - 0.25).powi(2) + (v - 1.05).powi(2)).sqrt())
                .max(0.0)
                .powi(3)
                * 0.5;
            let rust = (1.0 - v) * 0.30 * thick;
            let tint_dense = [0.82, 0.79, 0.76];
            let tint_rust = [0.22, 0.08, 0.02];
            let tint_lamp = [0.16, 0.11, 0.06];
            let mut pixel = [0u8; 4];
            for c in 0..3 {
                let mut value = shadow[c] + (light[c] - shadow[c]) * lit;
                value += (value * tint_dense[c] - value) * dense;
                value += tint_rust[c] * rust + tint_lamp[c] * lamp;
                pixel[c] = (value.clamp(0.0, 1.0) * 255.0) as u8;
            }
            pixel[3] = (alpha.clamp(0.0, 1.0) * 255.0) as u8;
            // GPUI wants BGRA.
            pixel.swap(0, 2);
            image.put_pixel(x as u32, y as u32, image::Rgba(pixel));
        }
    }
    image
}

/// A seed for this launch, so the steam differs a little each time.
pub(super) fn seed() -> f32 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    (nanos % 50_000) as f32 / 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cover_rises_holds_and_clears() {
        assert!(cover_at(0.0) < 0.01);
        assert!((cover_at(RISE + HOLD / 2.0) - 1.0).abs() < 1e-6);
        assert!(cover_at(TOTAL) < 0.01);
        assert!(cover_at(SWAP_AT) > 0.99, "the swap must be hidden");
    }

    #[test]
    fn full_cover_frame_is_opaque_and_dark() {
        let frame = render_frame(1.0, 3.0);
        let pixel = frame.get_pixel(WIDTH / 2, HEIGHT / 2).0;
        assert_eq!(pixel[3], 255);
        // Never a flash: every channel stays well below white.
        assert!(pixel[0] < 200 && pixel[1] < 200 && pixel[2] < 200);
    }
}
