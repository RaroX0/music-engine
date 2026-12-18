//! Main panel: the selected playlist's header and tracks.

use std::sync::Arc;

use gpui::{
    Context, Div, ElementId, FontWeight, IntoElement, KeyDownEvent, MouseButton, ObjectFit, Pixels,
    SharedString, SharedUri, Stateful, Window, div, img, prelude::*, px, relative,
};
use rusty_models::{Artist, Track};

use super::RootView;
use super::foundry::{self, glyph};
use super::library::{song_menu_button, song_menu_handlers};
use crate::theme::Theme;

/// The album column takes this share of a row, up to [`ALBUM_MAX`], so
/// titles keep room in narrow windows.
const ALBUM_SHARE: f32 = 0.3;
const ALBUM_MAX: f32 = 260.;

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
            let row = track_row(view, i, track, theme, cx).on_click(cx.listener(
                move |this, _, _, cx| {
                    let id = id.clone();
                    this.change_track(cx, move |api| api.play_playlist(&id, i));
                },
            ));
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
        .child(div().flex_1().pl(px(52.)).child("TITLE"))
        .child(
            div()
                .w(relative(ALBUM_SHARE))
                .max_w(px(ALBUM_MAX))
                .child("ALBUM"),
        )
        .child(div().w(px(28.)))
        .child(div().w(px(56.)).text_right().pr_2().child("TIME"))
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

/// One track: number (or ▶ when playing), cover, title and artists, album,
/// a heart for liking, and its length. Artist and album names open their
/// pages. Callers attach the click handler that plays it.
pub(super) fn track_row(
    view: &RootView,
    i: usize,
    track: &Track,
    theme: &Theme,
    cx: &mut Context<RootView>,
) -> Stateful<Div> {
    let is_playing = view.playback.current.as_ref().map(|t| &t.id) == Some(&track.id);
    let liked = view.liked.contains(&track.id);
    let album_id = track.album.id.clone();
    let like_id = track.id.clone();
    div()
        .id(("track", i))
        .group("track-row")
        .flex()
        .items_center()
        .px_3()
        .py_1p5()
        .rounded_md()
        .cursor_pointer()
        .hover(|row| row.bg(theme.hover))
        .child(
            div()
                .w(px(32.))
                .flex_shrink_0()
                .text_color(if is_playing {
                    theme.accent
                } else {
                    theme.text_muted
                })
                .when(is_playing, |d| d.child(foundry::icon(glyph::PLAY, 10.)))
                .when(!is_playing, |d| d.child((i % 1000 + 1).to_string())),
        )
        .child(cover(track.album.cover.clone(), px(40.), theme).mr_3())
        .child(
            div()
                .flex_1()
                .min_w_0()
                .pr_3()
                .flex()
                .flex_col()
                .child(
                    div()
                        .truncate()
                        .when(is_playing, |d| d.text_color(theme.accent))
                        .child(track.name.clone()),
                )
                .child(artist_links(("row-artists", i), &track.artists, theme, cx)),
        )
        .child(
            div()
                .id(("row-album", i))
                .w(relative(ALBUM_SHARE))
                .max_w(px(ALBUM_MAX))
                .flex_shrink_0()
                .pr_2()
                .truncate()
                .text_color(theme.text_muted)
                .when(!album_id.as_str().is_empty(), |d| {
                    d.hover(|d| d.text_color(theme.text).underline())
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |view, _, _, cx| {
                                cx.stop_propagation();
                                view.open_album(album_id.clone(), cx);
                            }),
                        )
                })
                .child(track.album.name.clone()),
        )
        .child(
            div()
                .id(("row-like", i))
                .w(px(28.))
                .flex_shrink_0()
                .text_center()
                .rounded_md()
                .text_color(if liked {
                    theme.accent
                } else {
                    theme.text_muted
                })
                .when(!liked, |d| {
                    d.opacity(0.).group_hover("track-row", |d| d.opacity(1.))
                })
                .hover(|d| d.text_color(theme.text))
                .flex()
                .justify_center()
                .child(foundry::icon(foundry::heart(liked), 11.))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |view, _, _, cx| {
                        cx.stop_propagation();
                        view.toggle_like(like_id.clone(), cx);
                    }),
                ),
        )
        .child(
            div()
                .w(px(56.))
                .flex_shrink_0()
                .text_right()
                .pr_2()
                .text_color(theme.text_muted)
                .child(track.duration_label()),
        )
}

/// Album art, or a grey square while there is none.
pub(super) fn cover(url: Option<String>, size: Pixels, theme: &Theme) -> Div {
    let frame = div()
        .size(size)
        .flex_shrink_0()
        .rounded_md()
        .overflow_hidden()
        .bg(theme.selected);
    match url {
        Some(url) => frame.child(
            img(SharedUri::from(url))
                .size_full()
                .object_fit(ObjectFit::Cover),
        ),
        None => frame,
    }
}

/// Artist names, each opening that artist's page.
pub(super) fn artist_links(
    id: impl Into<ElementId>,
    artists: &[Artist],
    theme: &Theme,
    cx: &mut Context<RootView>,
) -> Stateful<Div> {
    let id: ElementId = id.into();
    let mut line = div()
        .id(id.clone())
        .flex()
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_xs()
        .text_color(theme.text_muted);
    for (n, artist) in artists.iter().enumerate() {
        if n > 0 {
            line = line.child(div().flex_shrink_0().child(",\u{a0}"));
        }
        let artist_id = artist.id.clone();
        let link = div()
            .id(ElementId::NamedChild(
                Arc::new(id.clone()),
                format!("artist-{n}").into(),
            ))
            .truncate()
            .child(artist.name.clone());
        line = line.child(if artist_id.as_str().is_empty() {
            link
        } else {
            link.cursor_pointer()
                .hover(|d| d.text_color(theme.text).underline())
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |view, _, _, cx| {
                        cx.stop_propagation();
                        view.open_artist(artist_id.clone(), cx);
                    }),
                )
        });
    }
    line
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
            // Typing here must not trigger the player's shortcuts.
            cx.stop_propagation();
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
            .flex()
            .items_center()
            .gap_1()
            .child(foundry::icon(glyph::PLAY, 10.))
            .child(if view.playback.shuffle {
                "Shuffle play"
            } else {
                "Play"
            })
            .on_click(cx.listener(move |view, _, _, cx| {
                let play_id = play_id.clone();
                view.change_track(cx, move |api| api.play_playlist_from_start(&play_id));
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
