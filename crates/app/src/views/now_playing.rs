//! Bottom bar: current track, transport controls, progress and volume.

use gpui::{
    Context, Div, ElementId, FontWeight, IntoElement, SharedString, Stateful, div, prelude::*, px,
    relative,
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

    let progress = div()
        .w_full()
        .flex()
        .items_center()
        .gap_2()
        .text_xs()
        .text_color(theme.text_muted)
        .child(state.position_label())
        .child(
            div()
                .flex_1()
                .h(px(4.))
                .rounded_full()
                .bg(theme.selected)
                .child(
                    div()
                        .h_full()
                        .rounded_full()
                        .bg(theme.accent)
                        .w(relative(state.progress())),
                ),
        )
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

    let notice = state.notice.clone().or_else(|| view.error.clone());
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
