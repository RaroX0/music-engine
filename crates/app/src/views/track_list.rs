//! Main panel: the selected playlist's header and tracks.

use gpui::{Context, Div, FontWeight, IntoElement, Stateful, div, prelude::*, px};
use rusty_models::Track;

use super::RootView;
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

    let Some(selected) = view.selected.as_ref() else {
        return panel.child(
            div().text_color(theme.text_muted).child(
                view.error
                    .clone()
                    .unwrap_or_else(|| "Pick a playlist".into()),
            ),
        );
    };

    let playlist_id = selected.playlist.id.clone();
    let playing_id = view.playback.current.as_ref().map(|t| t.id.clone());

    let header = div()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .text_xs()
                .text_color(theme.text_muted)
                .child("PLAYLIST"),
        )
        .child(
            div()
                .text_3xl()
                .font_weight(FontWeight::BOLD)
                .child(selected.playlist.name.clone()),
        )
        .child(div().text_color(theme.text_muted).child(if view.loading {
            "Loading tracks…".to_string()
        } else {
            format!("{} tracks", selected.tracks.len())
        }));

    let rows = selected.tracks.iter().enumerate().map(|(i, track)| {
        let id = playlist_id.clone();
        track_row(i, track, playing_id.as_ref() == Some(&track.id), theme).on_click(cx.listener(
            move |this, _, _, cx| {
                this.command(cx, |api| api.play_playlist(&id, i));
            },
        ))
    });

    panel.child(header).child(track_table(theme, rows))
}

/// Column headers above a list of track rows, with the rows scrolling below.
pub(super) fn track_table(
    theme: &Theme,
    rows: impl IntoIterator<Item = impl IntoElement>,
) -> impl IntoElement {
    let column_header = div()
        .flex()
        .px_3()
        .pb_2()
        .border_b_1()
        .border_color(theme.border)
        .text_xs()
        .text_color(theme.text_muted)
        .child(div().w(px(32.)).child("#"))
        .child(div().flex_1().child("TITLE"))
        .child(div().w(px(200.)).child("ALBUM"))
        .child(div().w(px(56.)).child("TIME"));

    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(column_header)
        .child(
            div()
                .id("track-scroll")
                .flex_1()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .children(rows),
        )
}

/// One track: number (or ▶ when playing), title and artists, album, length.
/// Callers attach the click handler.
pub(super) fn track_row(i: usize, track: &Track, is_playing: bool, theme: &Theme) -> Stateful<Div> {
    div()
        .id(("track", i))
        .flex()
        .items_center()
        .px_3()
        .py_2()
        .rounded_md()
        .cursor_pointer()
        .hover(|row| row.bg(theme.hover))
        .child(
            div()
                .w(px(32.))
                .text_color(if is_playing {
                    theme.accent
                } else {
                    theme.text_muted
                })
                .child(if is_playing {
                    "▶".to_string()
                } else {
                    (i + 1).to_string()
                }),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .truncate()
                        .when(is_playing, |d| d.text_color(theme.accent))
                        .child(track.name.clone()),
                )
                .child(
                    div()
                        .truncate()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child(track.artist_line()),
                ),
        )
        .child(
            div()
                .w(px(200.))
                .truncate()
                .text_color(theme.text_muted)
                .child(track.album.name.clone()),
        )
        .child(
            div()
                .w(px(56.))
                .text_color(theme.text_muted)
                .child(track.duration_label()),
        )
}
