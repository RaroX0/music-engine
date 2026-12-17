//! The queue panel: now playing, songs queued by hand, then what follows
//! from the current playlist or list.

use gpui::{Context, FontWeight, IntoElement, div, prelude::*, px};
use rusty_models::PlaybackContext;

use super::RootView;
use super::track_list::{track_row, track_table};
use crate::theme::Theme;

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
        Some(PlaybackContext::Adhoc) => "your selection".to_owned(),
        None => String::new(),
    };

    let mut rows: Vec<gpui::AnyElement> = Vec::new();

    rows.push(heading("NOW PLAYING".into()).into_any_element());
    match &view.playback.current {
        Some(track) => rows.push(track_row(0, track, true, theme).into_any_element()),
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
            let row = track_row(1000 + i, track, false, theme)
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
            let row = track_row(10_000 + n, track, false, theme).on_click(cx.listener(
                move |view, _, _, cx| {
                    view.command(cx, |api| api.skip_to_upcoming(index));
                },
            ));
            rows.push(row.into_any_element());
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
