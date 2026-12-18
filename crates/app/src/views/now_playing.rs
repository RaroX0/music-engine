//! Bottom bar: current track, transport controls, progress and volume.

use std::time::Duration;

use gpui::{
    Bounds, Context, DispatchPhase, Div, ElementId, FontWeight, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollEvent, SharedString,
    Stateful, canvas, div, prelude::*, px, relative,
};
use rusty_api::{Api, ApiResult};
use rusty_models::RepeatMode;

use super::foundry::{ICON_FONT, glyph};
use super::track_list::{artist_links, cover};
use super::{MainPanel, RootView, Slider, foundry};
use crate::theme::Theme;

pub(super) fn control(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    active: bool,
    changes_track: bool,
    theme: &Theme,
    cx: &mut Context<RootView>,
    action: impl Fn(&Api) -> ApiResult<()> + Clone + Send + 'static,
) -> Stateful<Div> {
    div()
        .id(id.into())
        .px_2()
        .py_1()
        .rounded_md()
        .cursor_pointer()
        .font_family(ICON_FONT)
        .text_size(px(14.))
        .text_color(if active { theme.accent } else { theme.text })
        .hover(|d| d.bg(theme.hover))
        .child(label.into())
        .on_click(cx.listener(move |this, _, _, cx| {
            if changes_track {
                let action = action.clone();
                this.change_track(cx, move |api| action(api));
            } else {
                this.command(cx, &action);
            }
        }))
}

/// Cover, song name (opens the album), artists (open their pages) and a
/// heart to like the song.
fn now_playing(view: &RootView, theme: &Theme, cx: &mut Context<RootView>) -> gpui::AnyElement {
    let row = div()
        .w(px(300.))
        .min_w(px(140.))
        .flex()
        .items_center()
        .gap_3();
    let Some(track) = view.playback.current.clone() else {
        return row
            .child(bezel(
                cover(None, px(56.), theme),
                view.motion.parts[foundry::part::BEZEL],
                theme,
            ))
            .child(div().text_color(theme.text_muted).child("Nothing playing"))
            .into_any_element();
    };
    let liked = view.liked.contains(&track.id);
    let album_id = track.album.id.clone();
    let like_id = track.id.clone();
    row.child(bezel(
        cover(track.album.cover.clone(), px(56.), theme),
        view.motion.parts[foundry::part::BEZEL],
        theme,
    ))
    .child(
        div()
            .min_w_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .id("now-title")
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .when(!album_id.as_str().is_empty(), |d| {
                        d.cursor_pointer()
                            .hover(|d| d.underline())
                            .on_click(cx.listener(move |view, _, _, cx| {
                                view.open_album(album_id.clone(), cx);
                            }))
                    })
                    .child(track.name.clone()),
            )
            .child(artist_links("now-artists", &track.artists, theme, cx)),
    )
    .child(
        div()
            .id("now-like")
            .rounded_md()
            .cursor_pointer()
            .text_color(if liked {
                theme.accent
            } else {
                theme.text_muted
            })
            .hover(|d| d.text_color(theme.text))
            .child(foundry::icon(foundry::heart(liked), 12.))
            .on_click(cx.listener(move |view, _, _, cx| view.toggle_like(like_id.clone(), cx))),
    )
    .into_any_element()
}

/// The player bar, with any notice above it. `show_bar` is false where the
/// page carries its own controls (Home while playing); notices still show.
pub(super) fn render(
    view: &RootView,
    show_bar: bool,
    theme: &Theme,
    cx: &mut Context<RootView>,
) -> impl IntoElement {
    let state = &view.playback;

    let total = state
        .current
        .as_ref()
        .map_or_else(|| "0:00".into(), |t| t.duration_label());

    let repeat_label = match state.repeat {
        RepeatMode::Off | RepeatMode::All => "\u{E8EE}",
        RepeatMode::One => "\u{E8ED}",
    };

    let now = now_playing(view, theme, cx);

    let transport = div()
        .flex()
        .items_center()
        .gap_2()
        .child(control(
            "shuffle",
            "\u{E8B1}",
            state.shuffle,
            false,
            theme,
            cx,
            |api| api.toggle_shuffle(),
        ))
        .child(control(
            "prev",
            glyph::PREVIOUS,
            false,
            true,
            theme,
            cx,
            |api| api.previous(),
        ))
        .child(valve_button("play", 44., view, theme, cx))
        .child(control(
            "next",
            glyph::NEXT,
            false,
            true,
            theme,
            cx,
            |api| api.next(),
        ))
        .child(control(
            "repeat",
            repeat_label,
            state.repeat != RepeatMode::Off,
            false,
            theme,
            cx,
            |api| api.cycle_repeat(),
        ));

    let duration = state.current.as_ref().map(|t| t.duration);
    let position_label = match (view.drag, duration) {
        (Some((Slider::Progress, fraction)), Some(duration)) => clock(duration.mul_f32(fraction)),
        _ => state.position_label(),
    };
    let progress = div()
        .w_full()
        .flex()
        .items_center()
        .gap_2()
        .text_xs()
        .text_color(theme.text_muted)
        .child(position_label)
        .child(slider(
            Slider::Progress,
            view.playback.progress(),
            view.playback.current.is_some(),
            view,
            theme,
            cx,
        ))
        .child(total);

    let volume = match view.drag {
        Some((Slider::Volume, value)) => value,
        _ => state.volume,
    };
    let queue_open = matches!(view.panel, MainPanel::Queue);
    let volume_controls = div()
        .w(px(300.))
        .min_w(px(if view.compact { 150. } else { 210. }))
        .flex()
        .justify_end()
        .items_center()
        .gap_1()
        // Narrow windows keep only Queue, the dial and the level.
        .when(!view.compact, |d| {
            d.child(
                div()
                    .id("shortcuts-help")
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .cursor_pointer()
                    .text_xs()
                    .hover(|d| d.bg(theme.hover))
                    .child("?")
                    .on_click(cx.listener(|view, _, _, cx| {
                        view.show_shortcuts = !view.show_shortcuts;
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .id("mini-toggle")
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .cursor_pointer()
                    .text_xs()
                    .text_color(if view.mini.is_some() {
                        theme.accent
                    } else {
                        theme.text
                    })
                    .hover(|d| d.bg(theme.hover))
                    .child("Mini")
                    .on_click(
                        cx.listener(|view, _, window, cx| view.toggle_mini_player(window, cx)),
                    ),
            )
        })
        .child(
            div()
                .id("queue-toggle")
                .px_2()
                .py_1()
                .rounded_md()
                .cursor_pointer()
                .text_xs()
                .text_color(if queue_open { theme.accent } else { theme.text })
                .hover(|d| d.bg(theme.hover))
                .child("Queue")
                .on_click(cx.listener(|view, _, _, cx| view.toggle_queue(cx))),
        )
        .child(volume_dial("volume-dial", 40., volume, view, theme, cx))
        .child(
            div()
                .w(px(36.))
                .text_right()
                .text_xs()
                .text_color(theme.text_muted)
                .child(format!("{}%", (volume * 100.0).round() as i32)),
        );

    let bar = div()
        .h(theme.player_height)
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap_4()
        .px_4()
        .relative()
        .child(foundry::plate(
            theme,
            view.motion.parts[foundry::part::PLAYER],
        ))
        .child(now)
        .child(
            div()
                .flex_1()
                .min_w(px(280.))
                .flex()
                .flex_col()
                .items_center()
                .gap_1()
                .child(transport)
                .child(progress),
        )
        .child(volume_controls);

    let notice = view
        .message
        .clone()
        .or_else(|| state.notice.clone())
        .or_else(|| view.error.clone());
    div()
        .flex_shrink_0()
        .flex()
        .flex_col()
        .when_some(notice, |d, text| {
            d.child(
                div()
                    .px_4()
                    .py_2()
                    .bg(theme.selected)
                    .text_color(theme.text)
                    .child(text),
            )
        })
        .when(show_bar, |d| d.child(bar))
}

/// A brass ring around album art.
fn bezel(inner: impl IntoElement, shake: (f32, f32), theme: &Theme) -> impl IntoElement {
    div()
        .relative()
        .left(px(shake.0))
        .top(px(shake.1))
        .p(px(3.))
        .rounded_lg()
        .bg(theme.iron)
        .border_1()
        .border_color(theme.brass.opacity(0.7))
        .child(inner)
}

/// Play/pause on a valve wheel that spins when turned.
pub(super) fn valve_button(
    id: &'static str,
    size: f32,
    view: &RootView,
    theme: &Theme,
    cx: &mut Context<RootView>,
) -> impl IntoElement {
    let playing = view.playback.is_playing;
    div()
        .id(id)
        .relative()
        .size(px(size))
        .flex_shrink_0()
        .mx_1()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .text_color(theme.text)
        .hover(|d| d.text_color(theme.brass))
        .child(foundry::valve(view.motion.valve, playing, theme))
        .on_click(cx.listener(|view, _, _, cx| {
            view.motion.kick_valve();
            view.command_in_background(cx, |api| api.toggle_play());
        }))
}

/// The volume dial: scroll over it, or drag up and down.
pub(super) fn volume_dial(
    id: &'static str,
    size: f32,
    value: f32,
    view: &RootView,
    theme: &Theme,
    cx: &mut Context<RootView>,
) -> impl IntoElement {
    let entity = cx.entity();
    let dragging = view.dial_anchor.is_some();
    let input = canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let on_down = entity.clone();
            window.on_mouse_event(move |event: &MouseDownEvent, phase, _, cx| {
                if phase == DispatchPhase::Bubble
                    && event.button == MouseButton::Left
                    && bounds.contains(&event.position)
                {
                    on_down.update(cx, |view, cx| {
                        let start = match view.drag {
                            Some((Slider::Volume, v)) => v,
                            _ => view.playback.volume,
                        };
                        view.dial_anchor = Some((event.position.y, start));
                        view.drag = Some((Slider::Volume, start));
                        cx.notify();
                    });
                }
            });
            if !dragging {
                return;
            }
            let on_move = entity.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                if phase == DispatchPhase::Bubble {
                    on_move.update(cx, |view, cx| {
                        if let Some((y, start)) = view.dial_anchor {
                            let value =
                                (start + f32::from(y - event.position.y) / 150.0).clamp(0.0, 1.0);
                            view.slider_moved(Slider::Volume, value, cx);
                        }
                    });
                }
            });
            let on_up = entity.clone();
            window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Bubble && event.button == MouseButton::Left {
                    on_up.update(cx, |view, cx| {
                        if view.dial_anchor.take().is_some() {
                            view.slider_released(cx);
                        }
                    });
                }
            });
        },
    )
    .absolute()
    .size_full();

    div()
        .id(id)
        .relative()
        .size(px(size))
        .flex_shrink_0()
        .cursor_ns_resize()
        .child(foundry::dial(value, theme))
        .child(input)
        .on_scroll(cx.listener(|view, event: &ScrollEvent, _, cx| {
            let step = f32::from(event.delta.pixel_delta(px(20.)).y) / 400.0;
            let value = (view.playback.volume + step).clamp(0.0, 1.0);
            view.command(cx, |api| api.set_volume(value));
        }))
}

/// Formats a position as m:ss.
pub(super) fn clock(position: Duration) -> String {
    let secs = position.as_secs();
    format!("{}:{:02}", secs / 60, secs % 60)
}

/// Where `point` falls along `bounds`, from 0.0 (left) to 1.0 (right).
fn fraction_at(bounds: Bounds<Pixels>, point: Point<Pixels>) -> f32 {
    let fraction = (point.x - bounds.origin.x) / bounds.size.width;
    if fraction.is_finite() {
        fraction.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

impl RootView {
    fn slider_moved(&mut self, kind: Slider, value: f32, cx: &mut Context<Self>) {
        let previous = self.drag.map(|(_, v)| v);
        self.drag = Some((kind, value));
        // Volume follows the drag live; skip repeats of the same percent.
        let changed = previous.is_none_or(|p| (p * 100.0).round() != (value * 100.0).round());
        if kind == Slider::Volume && changed {
            self.command(cx, |api| api.set_volume(value));
        }
        cx.notify();
    }

    fn slider_released(&mut self, cx: &mut Context<Self>) {
        match self.drag.take() {
            Some((Slider::Progress, value)) => self.command(cx, |api| api.seek(value)),
            Some((Slider::Volume, value)) => self.command(cx, |api| api.set_volume(value)),
            None => {}
        }
    }
}

/// A horizontal slider (progress or volume). Click anywhere to jump there,
/// or drag the handle. Progress seeks on release so Soloist isn't flooded;
/// volume changes live.
pub(super) fn slider(
    kind: Slider,
    value: f32,
    enabled: bool,
    view: &RootView,
    theme: &Theme,
    cx: &mut Context<RootView>,
) -> impl IntoElement {
    let dragging = matches!(view.drag, Some((k, _)) if k == kind);
    let shown = match view.drag {
        Some((k, v)) if k == kind => v,
        _ => value,
    }
    .clamp(0.0, 1.0);
    let entity = cx.entity();
    let group: SharedString = match kind {
        Slider::Progress => "progress-slider",
        Slider::Volume => "volume-slider",
    }
    .into();

    // Mouse handling is registered on the window during paint, so a drag
    // keeps working when the pointer leaves the slider (or the window).
    let input = canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            if !enabled {
                return;
            }
            let on_down = entity.clone();
            window.on_mouse_event(move |event: &MouseDownEvent, phase, _, cx| {
                if phase == DispatchPhase::Bubble
                    && event.button == MouseButton::Left
                    && bounds.contains(&event.position)
                {
                    on_down.update(cx, |view, cx| {
                        view.slider_moved(kind, fraction_at(bounds, event.position), cx);
                    });
                }
            });
            if !dragging {
                return;
            }
            let on_move = entity.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                if phase == DispatchPhase::Bubble {
                    on_move.update(cx, |view, cx| {
                        if view.drag.is_some_and(|(k, _)| k == kind) {
                            view.slider_moved(kind, fraction_at(bounds, event.position), cx);
                        }
                    });
                }
            });
            let on_up = entity.clone();
            window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Bubble && event.button == MouseButton::Left {
                    on_up.update(cx, |view, cx| {
                        if view.drag.is_some_and(|(k, _)| k == kind) {
                            view.slider_released(cx);
                        }
                    });
                }
            });
        },
    )
    .absolute()
    .size_full();

    // A taller invisible hit area around the thin visible track.
    div()
        .id(group.clone())
        .group(group.clone())
        .relative()
        .flex_1()
        .h(px(16.))
        .flex()
        .items_center()
        .when(enabled, |d| d.cursor_pointer())
        .child(foundry::segments(shown, theme))
        .when(enabled, |d| {
            d.child(
                // The handle shows on hover and while dragging.
                div()
                    .absolute()
                    .top(px(2.))
                    .left(relative(shown))
                    .ml(px(-6.))
                    .size(px(12.))
                    .rounded_full()
                    .bg(theme.brass)
                    .border_2()
                    .border_color(theme.iron)
                    .when(!dragging, |h| {
                        h.opacity(0.).group_hover(group.clone(), |h| h.opacity(1.))
                    }),
            )
        })
        .child(input)
}
