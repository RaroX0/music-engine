//! A view whose content is dragged with a finger.
//!
//! Makepad 1.0 sends no scroll events on Android, so its scroll views only
//! move with a mouse wheel. This one follows the finger, and coasts a
//! little after a flick. Taps still reach the buttons inside; a drag that
//! starts on a child named `scrub` or `dial` is left to that control.

use makepad_widgets::*;

/// Finger travel before a press counts as a drag.
const SLOP: f64 = 7.0;
/// Share of the flick speed that survives each second of coasting.
const COAST: f64 = 0.02;
/// Speed, in points a second, below which coasting stops.
const REST: f64 = 24.0;

live_design! {
    use link::widgets::*;

    pub DragBase = {{Drag}} {}
    // Content taller than the view, dragged up and down.
    pub DragY = <DragBase> {width: Fill, height: Fill, flow: Down}
    // A strip wider than the view, dragged sideways.
    pub DragX = <DragBase> {width: Fill, height: Fit, flow: Right, sideways: true}
}

/// A press that may turn into a drag.
struct Press {
    from: DVec2,
    scroll: f64,
    moving: bool,
    /// Recent positions along the axis with their times, for the flick.
    trail: Vec<(f64, f64)>,
}

/// A finger-dragged scrolling view.
#[derive(Live, LiveHook, Widget)]
pub struct Drag {
    #[deref]
    view: View,
    /// Scrolls sideways when set, up and down otherwise.
    #[live]
    sideways: bool,
    #[rust]
    scroll: f64,
    /// How far the content can move.
    #[rust]
    reach: f64,
    #[rust]
    press: Option<Press>,
    /// Coasting speed in points a second.
    #[rust]
    speed: f64,
    #[rust]
    coast: NextFrame,
    #[rust]
    coast_time: f64,
}

impl Drag {
    fn along(&self, at: DVec2) -> f64 {
        if self.sideways { at.x } else { at.y }
    }

    fn across(&self, at: DVec2) -> f64 {
        if self.sideways { at.y } else { at.x }
    }

    fn move_to(&mut self, cx: &mut Cx, scroll: f64) -> bool {
        let scroll = scroll.clamp(0.0, self.reach.max(0.0));
        if (scroll - self.scroll).abs() < 0.01 {
            return false;
        }
        self.scroll = scroll;
        let at = if self.sideways {
            dvec2(scroll, 0.0)
        } else {
            dvec2(0.0, scroll)
        };
        self.view.set_scroll_pos(cx, at);
        self.view.redraw(cx);
        true
    }

    /// Whether a press at `at` belongs to a control that is dragged itself.
    fn on_a_control(&self, cx: &Cx, at: DVec2) -> bool {
        [id!(scrub), id!(dial)]
            .into_iter()
            .any(|id| self.view.view(id).area().rect(cx).contains(at))
    }

    /// Measures how far the content reaches past the view.
    fn measure(&mut self, cx: &mut Cx) {
        let own = self.view.area().rect(cx);
        let mut end = self.along(own.pos);
        for index in 0..self.view.child_count() {
            let Some(child) = self.view.child_at_index(index) else {
                continue;
            };
            if !child.visible() {
                continue;
            }
            let rect = child.area().rect(cx);
            let child_end = if self.sideways {
                rect.pos.x + rect.size.x
            } else {
                rect.pos.y + rect.size.y
            };
            end = end.max(child_end);
        }
        let padding = self.view.layout.padding;
        let (tail, size, start) = if self.sideways {
            (padding.right, own.size.x, own.pos.x)
        } else {
            (padding.bottom, own.size.y, own.pos.y)
        };
        // Children were laid out shifted by the current scroll.
        self.reach = (end + self.scroll + tail - start - size).max(0.0);
        if self.scroll > self.reach {
            let reach = self.reach;
            self.move_to(cx, reach);
        }
    }
}

impl Widget for Drag {
    fn handle_event(&mut self, cx: &mut Cx, event: &Event, scope: &mut Scope) {
        self.view.handle_event(cx, event, scope);

        if let Some(frame) = self.coast.is_event(event) {
            let step = (frame.time - self.coast_time).clamp(0.0, 0.05);
            self.coast_time = frame.time;
            let target = self.scroll + self.speed * step;
            self.speed *= COAST.powf(step);
            if self.move_to(cx, target) && self.speed.abs() > REST {
                self.coast = cx.new_next_frame();
            } else {
                self.speed = 0.0;
            }
        }

        // Take the press as well as the child under it, so that a drag
        // can start on a button.
        match event.hits_with_capture_overload(cx, self.view.area(), true) {
            Hit::FingerDown(down) if down.is_primary_hit() => {
                self.speed = 0.0;
                self.press = (!self.on_a_control(cx, down.abs)).then(|| Press {
                    from: down.abs,
                    scroll: self.scroll,
                    moving: false,
                    trail: vec![(self.along(down.abs), down.time)],
                });
            }
            Hit::FingerMove(moved) => {
                let (along, across) = match &self.press {
                    Some(press) => (
                        self.along(moved.abs) - self.along(press.from),
                        self.across(moved.abs) - self.across(press.from),
                    ),
                    None => return,
                };
                let at = self.along(moved.abs);
                let Some(press) = &mut self.press else { return };
                if !press.moving {
                    if along.abs() >= SLOP && along.abs() >= across.abs() {
                        press.moving = true;
                    } else if across.abs() >= SLOP {
                        // The finger went the other way: not ours.
                        self.press = None;
                        return;
                    } else {
                        return;
                    }
                }
                press.trail.push((at, moved.time));
                if press.trail.len() > 5 {
                    press.trail.remove(0);
                }
                let target = press.scroll - along;
                self.move_to(cx, target);
            }
            Hit::FingerUp(up) => {
                let Some(press) = self.press.take() else {
                    return;
                };
                if !press.moving {
                    return;
                }
                if let (Some(first), Some(last)) = (press.trail.first(), press.trail.last()) {
                    let time = last.1 - first.1;
                    // A finger that rested before lifting does not flick.
                    if time > 0.005 && up.time - last.1 < 0.08 {
                        self.speed = (-(last.0 - first.0) / time).clamp(-4000.0, 4000.0);
                    }
                }
                if self.speed.abs() > REST {
                    self.coast_time = up.time;
                    self.coast = cx.new_next_frame();
                }
            }
            _ => {}
        }
    }

    fn draw_walk(&mut self, cx: &mut Cx2d, scope: &mut Scope, walk: Walk) -> DrawStep {
        let step = self.view.draw_walk(cx, scope, walk);
        if step.is_done() {
            self.measure(cx);
        }
        step
    }
}
