//! The queue panel: now playing, songs queued by hand, then what follows
//! from the current playlist or list.

use gpui::{Context, FontWeight, IntoElement, div, prelude::*, px};
use rusty_models::PlaybackContext;

use super::RootView;
use super::track_list::{track_row as table_row, track_table};
use crate::theme::Theme;

/// A table row plus an empty song-menu column, so queue rows line up with
/// the table header.
fn track_row(
    view: &RootView,
    i: usize,
    track: &rusty_models::Track,
    theme: &Theme,
    cx: &mut Context<RootView>,
) -> gpui::Stateful<gpui::Div> {
    table_row(view, i, track, theme, cx).child(div().w(px(28.)).flex_shrink_0())
}

pub(super) fn render(
    view: &RootView,
    theme: &Theme,
    cx: &mut Context<RootView>,
) -> impl IntoElement {
    let panel = div()
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .flex_col()
        .p_6()
        .gap_4();
    let Some(api) = view.api() else {
        return panel;
    };
    let queue = match api.queue() {
        Ok(queue) => queue,
        Err(e) => return panel.child(div().text_color(theme.accent).child(e.to_string())),
    };

    let heading = |text: String| {
        div()
            .pt_2()
            .text_xs()
            .font_weight(FontWeight::BOLD)
            .text_color(theme.text_muted)
            .child(text)
    };
    let context_name = match &queue.context {
        Some(PlaybackContext::Playlist(id)) => view
            .playlists
            .iter()
            .find(|p| &p.id == id)
            .map_or_else(|| "playlist".to_owned(), |p| p.name.clone()),
        Some(PlaybackContext::Album(_)) => "album".to_owned(),
        Some(PlaybackContext::Artist(_)) => "artist's popular songs".to_owned(),
        Some(PlaybackContext::Adhoc) => "your selection".to_owned(),
        None => String::new(),
    };

    let mut rows: Vec<gpui::AnyElement> = Vec::new();

    rows.push(
        heading(if view.playback.autoplaying {
            "NOW PLAYING · PICKED BY SPOTIFY AUTOPLAY".into()
        } else {
            "NOW PLAYING".into()
        })
        .into_any_element(),
    );
    match &view.playback.current {
        Some(track) => rows.push(track_row(view, 0, track, theme, cx).into_any_element()),
        None => rows.push(
            div()
                .px_3()
                .text_color(theme.text_muted)
                .child("Nothing playing")
                .into_any_element(),
        ),
    }

    if !queue.up_next.is_empty() {
        rows.push(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(heading("NEXT IN QUEUE".into()))
                .child(
                    div()
                        .id("clear-queue")
                        .px_2()
                        .rounded_md()
                        .text_xs()
                        .cursor_pointer()
                        .text_color(theme.text_muted)
                        .hover(|d| d.bg(theme.hover).text_color(theme.text))
                        .child("Clear queue")
                        .on_click(cx.listener(|view, _, _, cx| {
                            view.command(cx, |api| api.clear_queue());
                        })),
                )
                .into_any_element(),
        );
        for (i, track) in queue.up_next.iter().enumerate() {
            let row = track_row(view, 1000 + i, track, theme, cx)
                .on_click(cx.listener(move |view, _, _, cx| {
                    view.command(cx, |api| api.skip_to_queued(i));
                }))
                .child(
                    div()
                        .id(("unqueue", i))
                        .w(px(28.))
                        .text_center()
                        .rounded_md()
                        .cursor_pointer()
                        .text_color(theme.text_muted)
                        .hover(|d| d.bg(theme.selected).text_color(theme.text))
                        .child("✕")
                        .on_mouse_down(
                            gpui::MouseButton::Left,
                            cx.listener(move |view, _, _, cx| {
                                // Don't let the row start playing.
                                cx.stop_propagation();
                                view.command(cx, |api| api.remove_from_queue(i));
                            }),
                        ),
                );
            rows.push(row.into_any_element());
        }
    }

    if !queue.upcoming.is_empty() {
        rows.push(
            heading(format!("NEXT FROM: {}", context_name.to_uppercase())).into_any_element(),
        );
        for (n, (index, track)) in queue.upcoming.iter().enumerate() {
            let index = *index;
            let row = track_row(view, 10_000 + n, track, theme, cx).on_click(cx.listener(
                move |view, _, _, cx| {
                    view.command(cx, |api| api.skip_to_upcoming(index));
                },
            ));
            rows.push(row.into_any_element());
        }
    }

    // Spotify's autoplay: what it will play once the list runs out.
    let autoplay_on = view.playback.autoplay;
    rows.push(
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(heading("THEN AUTOPLAY (SPOTIFY'S PICKS)".into()))
            .child(
                div()
                    .id("autoplay-toggle")
                    .px_3()
                    .py_0p5()
                    .rounded_full()
                    .text_xs()
                    .cursor_pointer()
                    .when(autoplay_on, |d| {
                        d.bg(theme.accent).text_color(theme.background)
                    })
                    .when(!autoplay_on, |d| {
                        d.border_1()
                            .border_color(theme.border)
                            .text_color(theme.text_muted)
                    })
                    .hover(|d| d.opacity(0.85))
                    .child(if autoplay_on {
                        "Autoplay on"
                    } else {
                        "Autoplay off"
                    })
                    .on_click(cx.listener(|view, _, _, cx| {
                        view.command(cx, |api| api.toggle_autoplay());
                    })),
            )
            .into_any_element(),
    );
    if !autoplay_on {
        rows.push(
            div()
                .px_3()
                .text_color(theme.text_muted)
                .child("Playback stops when the list ends.")
                .into_any_element(),
        );
    } else if queue.autoplay.is_empty() {
        rows.push(
            div()
                .px_3()
                .text_color(theme.text_muted)
                .child("Spotify keeps playing similar songs when the list ends.")
                .into_any_element(),
        );
    } else {
        for (n, track) in queue.autoplay.iter().enumerate() {
            rows.push(
                track_row(view, 20_000 + n, track, theme, cx)
                    .opacity(0.7)
                    .into_any_element(),
            );
        }
    }

    panel
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(div().text_xs().text_color(theme.text_muted).child("PLAYBACK"))
                .child(div().text_3xl().font_weight(FontWeight::BOLD).child("Queue"))
                .child(
                    div()
                        .text_color(theme.text_muted)
                        .child("Click a song to jump to it. Add songs with right-click → Play next / Add to queue."),
                ),
        )
        .child(track_table(theme, rows))
}
