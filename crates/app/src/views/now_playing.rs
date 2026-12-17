//! Bottom bar: current track, transport controls, progress and volume.

use std::time::Duration;

use gpui::{
    Bounds, Context, DispatchPhase, Div, ElementId, FontWeight, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, SharedString, Stateful, canvas,
    div, prelude::*, px, relative,
};
use rusty_api::{Api, ApiResult};
use rusty_models::RepeatMode;

use super::RootView;
use crate::theme::Theme;

fn control(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    active: bool,
    theme: &Theme,
    cx: &mut Context<RootView>,
    action: impl Fn(&Api) -> ApiResult<()> + 'static,
) -> Stateful<Div> {
    div()
        .id(id.into())
        .px_2()
        .py_1()
        .rounded_md()
        .cursor_pointer()
        .text_color(if active { theme.accent } else { theme.text })
        .hover(|d| d.bg(theme.hover))
        .child(label.into())
        .on_click(cx.listener(move |this, _, _, cx| this.command(cx, &action)))
}

pub(super) fn render(
    view: &RootView,
    theme: &Theme,
    cx: &mut Context<RootView>,
) -> impl IntoElement {
    let state = &view.playback;

    let (title, artists, total) = match &state.current {
        Some(track) => (
            track.name.clone(),
            track.artist_line(),
            track.duration_label(),
        ),
        None => ("Nothing playing".into(), String::new(), "0:00".into()),
    };

    let repeat_label = match state.repeat {
        RepeatMode::Off | RepeatMode::All => "Repeat",
        RepeatMode::One => "Repeat 1",
    };

    let now = div()
        .w(px(260.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap_3()
        .child(div().size(px(56.)).rounded_md().bg(theme.selected))
        .child(
            div()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title),
                )
                .child(
                    div()
                        .truncate()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child(artists),
                ),
        );

    let transport = div()
        .flex()
        .items_center()
        .gap_2()
        .child(control(
            "shuffle",
            "Shuffle",
            state.shuffle,
            theme,
            cx,
            |api| api.toggle_shuffle(),
        ))
        .child(control("prev", "⏮", false, theme, cx, |api| {
            api.previous()
        }))
        .child(control(
            "play",
            if state.is_playing { "⏸" } else { "▶" },
            false,
            theme,
            cx,
            |api| api.toggle_play(),
        ))
        .child(control("next", "⏭", false, theme, cx, |api| api.next()))
        .child(control(
            "repeat",
            repeat_label,
            state.repeat != RepeatMode::Off,
            theme,
            cx,
            |api| api.cycle_repeat(),
        ));

    let duration = state.current.as_ref().map(|t| t.duration);
    let position_label = match (view.scrub, duration) {
        (Some(fraction), Some(duration)) => clock(duration.mul_f32(fraction)),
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
        .child(scrubber(view, theme, cx))
        .child(total);

    let volume = state.volume;
    let volume_controls = div()
        .w(px(260.))
        .flex_shrink_0()
        .flex()
        .justify_end()
        .items_center()
        .gap_1()
        .child(control("vol-down", "−", false, theme, cx, move |api| {
            api.set_volume(volume - 0.1)
        }))
        .child(
            div()
                .w(px(40.))
                .text_center()
                .text_xs()
                .text_color(theme.text_muted)
                .child(format!("{}%", (volume * 100.0).round() as i32)),
        )
        .child(control("vol-up", "+", false, theme, cx, move |api| {
            api.set_volume(volume + 0.1)
        }));

    let bar = div()
        .h(theme.player_height)
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap_6()
        .px_4()
        .bg(theme.surface)
        .border_t_1()
        .border_color(theme.border)
        .child(now)
        .child(
            div()
                .flex_1()
                .min_w_0()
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
        .child(bar)
}

/// Formats a position as m:ss.
fn clock(position: Duration) -> String {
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

/// The progress bar. Click anywhere on it to jump there, or drag to scrub:
/// the time label follows the drag and the seek happens on release.
fn scrubber(view: &RootView, theme: &Theme, cx: &mut Context<RootView>) -> impl IntoElement {
    let has_track = view.playback.current.is_some();
    let scrubbing = view.scrub.is_some();
    let shown = view.scrub.unwrap_or_else(|| view.playback.progress());
    let entity = cx.entity();

    // Mouse handling is registered on the window during paint, so a drag
    // keeps working when the pointer leaves the bar (or the window).
    let input = canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            if !has_track {
                return;
            }
            let on_down = entity.clone();
            window.on_mouse_event(move |event: &MouseDownEvent, phase, _, cx| {
                if phase == DispatchPhase::Bubble
                    && event.button == MouseButton::Left
                    && bounds.contains(&event.position)
                {
                    on_down.update(cx, |view, cx| {
                        view.scrub = Some(fraction_at(bounds, event.position));
                        cx.notify();
                    });
                }
            });
            if !scrubbing {
                return;
            }
            let on_move = entity.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                if phase == DispatchPhase::Bubble {
                    on_move.update(cx, |view, cx| {
                        if view.scrub.is_some() {
                            view.scrub = Some(fraction_at(bounds, event.position));
                            cx.notify();
                        }
                    });
                }
            });
            let on_up = entity.clone();
            window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Bubble && event.button == MouseButton::Left {
                    on_up.update(cx, |view, cx| {
                        if let Some(fraction) = view.scrub.take() {
                            view.command(cx, |api| api.seek(fraction));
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
        .id("progress")
        .group("progress")
        .relative()
        .flex_1()
        .h(px(16.))
        .flex()
        .items_center()
        .when(has_track, |d| d.cursor_pointer())
        .child(
            div()
                .w_full()
                .h(px(4.))
                .rounded_full()
                .bg(theme.selected)
                .child(
                    div()
                        .h_full()
                        .rounded_full()
                        .bg(theme.accent)
                        .w(relative(shown)),
                ),
        )
        .when(has_track, |d| {
            d.child(
                // The handle shows on hover and while dragging.
                div()
                    .absolute()
                    .top(px(2.))
                    .left(relative(shown))
                    .ml(px(-6.))
                    .size(px(12.))
                    .rounded_full()
                    .bg(theme.text)
                    .when(!scrubbing, |h| {
                        h.opacity(0.).group_hover("progress", |h| h.opacity(1.))
                    }),
            )
        })
        .child(input)
}
