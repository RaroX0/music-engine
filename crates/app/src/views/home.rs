//! Home: a calm welcome with the search bar when nothing is playing, and a
//! "now playing" view (big cover, song, what's next) once music is on.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt, BoxShadow, Context, FontWeight, IntoElement, Window, div, point,
    prelude::*, pulsating_between, px,
};

use super::search::search_field;
use super::track_list::{artist_links, cover, track_row};
use super::{MainPanel, RootView};
use crate::theme::Theme;

/// How many upcoming songs home lists.
const UP_NEXT_SHOWN: usize = 6;
/// One glow cycle (a relaxed ~75 bpm pulse; Spotify gives no tempo).
const PULSE: Duration = Duration::from_millis(800);

pub(super) fn render(
    view: &RootView,
    theme: &Theme,
    window: &Window,
    cx: &mut Context<RootView>,
) -> impl IntoElement {
    let panel = div()
        .id("home")
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .flex_col()
        .p_6()
        .gap_6();
    match view.playback.current.is_some() {
        true => now_playing(view, theme, window, panel, cx).into_any_element(),
        false => welcome(view, theme, window, panel, cx).into_any_element(),
    }
}

fn welcome(
    view: &RootView,
    theme: &Theme,
    window: &Window,
    panel: gpui::Stateful<gpui::Div>,
    cx: &mut Context<RootView>,
) -> impl IntoElement {
    let first_name = view
        .account
        .as_deref()
        .and_then(|name| name.split_whitespace().next())
        .map(str::to_owned);
    let greeting = match first_name {
        Some(name) => format!("Welcome back, {name}"),
        None => "Welcome".to_owned(),
    };
    panel
        .items_center()
        .justify_center()
        .child(
            div()
                .w_full()
                .max_w(px(560.))
                .flex()
                .flex_col()
                .items_center()
                .gap_4()
                .child(
                    div()
                        .text_3xl()
                        .font_weight(FontWeight::BOLD)
                        .child(greeting),
                )
                .child(
                    div()
                        .text_color(theme.text_muted)
                        .child("Search for a song, or pick a playlist on the left."),
                )
                .child(search_field(view, true, theme, window, cx))
                .child(
                    div()
                        .pt_2()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child("Just start typing to search · F1 for keyboard shortcuts"),
                ),
        )
        .with_animation(
            "home-in",
            Animation::new(Duration::from_millis(250)),
            |el, delta| el.opacity(delta),
        )
}

fn now_playing(
    view: &RootView,
    theme: &Theme,
    window: &Window,
    panel: gpui::Stateful<gpui::Div>,
    cx: &mut Context<RootView>,
) -> impl IntoElement {
    let Some(track) = view.playback.current.clone() else {
        return panel.into_any_element();
    };
    let accent = theme.accent;
    // Size the art to the room the main panel has; narrow windows stack
    // the song above the queue instead of beside it.
    let viewport = window.viewport_size();
    let sidebar = if view.compact { 200. } else { 240. };
    let panel_w = f32::from(viewport.width) - sidebar - 70.;
    let panel_h = f32::from(viewport.height) - 200.;
    let narrow = panel_w < 640.;
    let art_size = if narrow {
        112.
    } else {
        (panel_w * 0.36).min(panel_h - 250.).clamp(160., 340.)
    };
    let art = cover(track.album.cover.clone(), px(art_size), theme).rounded_lg();
    // A soft glow that breathes while music plays and rests when paused.
    let glow = move |strength: f32| {
        vec![BoxShadow {
            color: accent.opacity(0.15 + 0.35 * strength),
            offset: point(px(0.), px(0.)),
            blur_radius: px(24. + 36. * strength),
            spread_radius: px(2. + 10. * strength),
            inset: false,
        }]
    };
    // A brass bezel around the art; the furnace glow breathes around it.
    let art_frame = div()
        .flex_shrink_0()
        .rounded_xl()
        .p(px(6.))
        .bg(theme.iron)
        .border_2()
        .border_color(theme.brass.opacity(0.7));
    let art_frame = if view.playback.is_playing {
        art_frame
            .child(art)
            .with_animation(
                "beat",
                Animation::new(PULSE)
                    .repeat()
                    .with_easing(pulsating_between(0.0, 1.0)),
                move |el, delta| el.shadow(glow(delta)),
            )
            .into_any_element()
    } else {
        art_frame.shadow(glow(0.2)).child(art).into_any_element()
    };

    let album_id = track.album.id.clone();
    let liked = view.liked.contains(&track.id);
    let like_id = track.id.clone();
    let song = div()
        .when(narrow, |d| d.flex_1().min_w_0())
        .when(!narrow, |d| d.w(px(art_size + 16.)))
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_2xl()
                        .font_weight(FontWeight::BOLD)
                        .truncate()
                        .child(track.name.clone()),
                )
                .child(
                    div()
                        .id("home-like")
                        .px_2()
                        .text_lg()
                        .cursor_pointer()
                        .text_color(if liked {
                            theme.accent
                        } else {
                            theme.text_muted
                        })
                        .hover(|d| d.text_color(theme.text))
                        .child(if liked { "♥" } else { "♡" })
                        .on_click(cx.listener(move |view, _, _, cx| {
                            view.toggle_like(like_id.clone(), cx);
                        })),
                ),
        )
        .child(artist_links("home-artists", &track.artists, theme, cx).text_sm())
        .child(
            div()
                .id("home-album")
                .text_xs()
                .truncate()
                .text_color(theme.text_muted)
                .cursor_pointer()
                .hover(|d| d.text_color(theme.text).underline())
                .child(track.album.name.clone())
                .on_click(cx.listener(move |view, _, _, cx| {
                    view.open_album(album_id.clone(), cx);
                })),
        );

    let left = div()
        .flex_shrink_0()
        .flex()
        .when(narrow, |d| d.items_center().gap_5())
        .when(!narrow, |d| d.flex_col().gap_6().pt_4())
        .child(art_frame)
        .child(song);

    panel
        .child(search_field(view, false, theme, window, cx))
        .child(
            div()
                .id("home-now-playing")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                // Room inside the scroll area for the art's glow, which the
                // scroll area would otherwise cut off with hard edges.
                .mx(px(-24.))
                .px_6()
                .mt(px(-16.))
                .pt_4()
                .flex()
                .when(narrow, |d| d.flex_col().gap_6())
                .when(!narrow, |d| d.gap_10())
                .child(left)
                .child(up_next(view, theme, cx)),
        )
        .into_any_element()
}

/// The next few songs: queued by hand, then the list, then autoplay.
fn up_next(view: &RootView, theme: &Theme, cx: &mut Context<RootView>) -> impl IntoElement {
    let column = div().flex_1().min_w_0().flex().flex_col().gap_1().child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .pb_2()
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::BOLD)
                    .child("Up next"),
            )
            .child(
                div()
                    .id("open-queue")
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .cursor_pointer()
                    .hover(|d| d.text_color(theme.text))
                    .child("Full queue →")
                    .on_click(cx.listener(|view, _, _, cx| view.navigate_to_queue(cx))),
            ),
    );
    let Some(queue) = view.api().and_then(|api| api.queue().ok()) else {
        return column;
    };

    let mut rows = Vec::new();
    for (i, track) in queue.up_next.iter().enumerate() {
        rows.push(
            track_row(view, 1000 + i, track, theme, cx)
                .on_click(cx.listener(move |view, _, _, cx| {
                    view.command(cx, |api| api.skip_to_queued(i));
                }))
                .into_any_element(),
        );
    }
    for (n, (index, track)) in queue.upcoming.iter().enumerate() {
        let index = *index;
        rows.push(
            track_row(view, 10_000 + n, track, theme, cx)
                .on_click(cx.listener(move |view, _, _, cx| {
                    view.command(cx, |api| api.skip_to_upcoming(index));
                }))
                .into_any_element(),
        );
    }
    for (n, track) in queue.autoplay.iter().enumerate() {
        rows.push(
            track_row(view, 20_000 + n, track, theme, cx)
                .opacity(0.7)
                .into_any_element(),
        );
    }
    let empty = rows.is_empty();
    rows.truncate(UP_NEXT_SHOWN);
    column.children(rows).when(empty, |d| {
        d.child(
            div()
                .text_color(theme.text_muted)
                .child("Nothing lined up. Spotify's autoplay picks up when the song ends."),
        )
    })
}

impl RootView {
    fn navigate_to_queue(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.panel, MainPanel::Queue) {
            self.navigate(MainPanel::Queue);
        }
        cx.notify();
    }
}
