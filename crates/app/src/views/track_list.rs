//! Main panel: the selected playlist's header and tracks.

use gpui::{
    Context, Div, FontWeight, IntoElement, KeyDownEvent, SharedString, Stateful, Window, div,
    prelude::*, px,
};
use rusty_models::Track;

use super::RootView;
use super::library::{song_menu_button, song_menu_handlers};
use crate::theme::Theme;

pub(super) fn render(
    view: &RootView,
    theme: &Theme,
    window: &Window,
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
        .child(title(view, theme, window, cx))
        .child(div().text_color(theme.text_muted).child(if view.loading {
            "Loading tracks…".to_string()
        } else {
            format!("{} tracks", selected.tracks.len())
        }))
        .child(actions(view, theme, cx));

    // Songs can be removed only from playlists you own.
    let remove_from = selected.playlist.owned.then(|| playlist_id.clone());
    let rows: Vec<_> = selected
        .tracks
        .iter()
        .enumerate()
        .map(|(i, track)| {
            let id = playlist_id.clone();
            let row = track_row(i, track, playing_id.as_ref() == Some(&track.id), theme).on_click(
                cx.listener(move |this, _, _, cx| {
                    this.command(cx, |api| api.play_playlist(&id, i));
                }),
            );
            song_menu_handlers(row, track.id.clone(), remove_from.clone(), cx).child(
                song_menu_button(i, track.id.clone(), remove_from.clone(), theme, cx),
            )
        })
        .collect();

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
        .child(div().w(px(56.)).child("TIME"))
        .child(div().w(px(28.)));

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

/// The playlist name, or the rename field while renaming it.
fn title(
    view: &RootView,
    theme: &Theme,
    window: &Window,
    cx: &mut Context<RootView>,
) -> impl IntoElement {
    let Some(selected) = view.selected.as_ref() else {
        return div().into_any_element();
    };
    let playlist = selected.playlist.clone();
    let renaming = view.rename.as_ref().filter(|r| r.id == playlist.id);

    let Some(rename) = renaming else {
        // Double-click the name of a playlist you own to rename it.
        return div()
            .id("playlist-title")
            .text_3xl()
            .font_weight(FontWeight::BOLD)
            .truncate()
            .child(playlist.name.clone())
            .when(playlist.owned, |d| {
                d.on_click(
                    cx.listener(move |view, event: &gpui::ClickEvent, window, cx| {
                        if event.click_count() >= 2 {
                            view.start_rename(&playlist, window, cx);
                        }
                    }),
                )
            })
            .into_any_element();
    };

    let focused = view.rename_focus.is_focused(window);
    let text: SharedString = rename.text.clone().into();
    div()
        .id("rename-field")
        .track_focus(&view.rename_focus)
        .on_key_down(cx.listener(|view, event: &KeyDownEvent, _, cx| {
            view.on_rename_key(event, cx);
        }))
        .on_click(cx.listener(|view, _, window, cx| {
            view.rename_focus.focus(window, cx);
            cx.notify();
        }))
        .flex()
        .items_center()
        .px_2()
        .rounded_md()
        .border_1()
        .border_color(if focused { theme.accent } else { theme.border })
        .text_3xl()
        .font_weight(FontWeight::BOLD)
        .child(
            div()
                .min_w_0()
                .truncate()
                // "Selected" text: the first key replaces it.
                .when(rename.replace, |d| d.bg(theme.selected))
                .child(text),
        )
        .when(focused, |d| {
            d.child(div().text_color(theme.accent).child("|"))
        })
        .child(
            div()
                .ml_3()
                .text_xs()
                .font_weight(FontWeight::NORMAL)
                .text_color(theme.text_muted)
                .child("Enter to save · Esc to cancel"),
        )
        .into_any_element()
}

/// Pin, rename and remove buttons under the playlist name.
fn actions(view: &RootView, theme: &Theme, cx: &mut Context<RootView>) -> impl IntoElement {
    let row = div().flex().gap_2().pt_2();
    let Some(selected) = view.selected.as_ref() else {
        return row;
    };
    let playlist = selected.playlist.clone();
    let play_id = playlist.id.clone();
    let row = row.child(
        div()
            .id("play-playlist")
            .px_4()
            .py_1()
            .rounded_full()
            .bg(theme.accent)
            .text_color(theme.background)
            .font_weight(FontWeight::BOLD)
            .text_xs()
            .cursor_pointer()
            .hover(|d| d.opacity(0.85))
            .child(if view.playback.shuffle {
                "▶ Shuffle play"
            } else {
                "▶ Play"
            })
            .on_click(cx.listener(move |view, _, _, cx| {
                view.command(cx, |api| api.play_playlist_from_start(&play_id));
            })),
    );
    if playlist.id.is_liked_songs() {
        return row;
    }
    let pinned = view.pinned.contains(&playlist.id);
    let armed = view.confirm_remove.as_ref() == Some(&playlist.id);

    let button = |id: &'static str, label: String, danger: bool| {
        div()
            .id(id)
            .px_3()
            .py_1()
            .rounded_full()
            .border_1()
            .border_color(if danger { theme.accent } else { theme.border })
            .text_xs()
            .text_color(if danger { theme.accent } else { theme.text })
            .cursor_pointer()
            .hover(|d| d.bg(theme.hover))
            .child(label)
    };

    let pin_id = playlist.id.clone();
    let row = row.child(
        button("pin", if pinned { "Unpin" } else { "Pin" }.into(), false)
            .on_click(cx.listener(move |view, _, _, cx| view.toggle_pin(pin_id.clone(), cx))),
    );
    let row = if playlist.owned {
        let to_rename = playlist.clone();
        row.child(button("rename", "Rename".into(), false).on_click(
            cx.listener(move |view, _, window, cx| view.start_rename(&to_rename, window, cx)),
        ))
    } else {
        row
    };
    let remove_label = match (armed, playlist.owned) {
        (true, true) => "Click again to delete",
        (true, false) => "Click again to remove",
        (false, true) => "Delete playlist",
        (false, false) => "Remove from library",
    };
    row.child(
        button("remove", remove_label.into(), armed)
            .on_click(cx.listener(move |view, _, _, cx| view.remove_playlist(&playlist, cx))),
    )
}
