//! Left column: the search box and the user's playlists.

use gpui::{Context, FontWeight, IntoElement, Window, div, prelude::*};

use super::{MainPanel, RootView, attribution, search};
use crate::theme::Theme;

pub(super) fn render(
    view: &RootView,
    theme: &Theme,
    window: &Window,
    cx: &mut Context<RootView>,
) -> impl IntoElement {
    // No playlist is highlighted while search results are showing.
    let selected_id = match view.panel {
        MainPanel::Playlist => view.selected.as_ref().map(|s| s.playlist.id.clone()),
        MainPanel::Search(_) => None,
    };

    let rows = view.playlists.iter().enumerate().map(|(i, playlist)| {
        let id = playlist.id.clone();
        let is_selected = selected_id.as_ref() == Some(&playlist.id);
        div()
            .id(("playlist", i))
            .px_3()
            .py_2()
            .rounded_md()
            .cursor_pointer()
            .truncate()
            .when(is_selected, |row| {
                row.bg(theme.selected).text_color(theme.text)
            })
            .when(!is_selected, |row| row.text_color(theme.text_muted))
            .hover(|row| row.bg(theme.hover).text_color(theme.text))
            .child(playlist.name.clone())
            .on_click(cx.listener(move |this, _, _, cx| this.select_playlist(id.clone(), cx)))
    });
    // Built up front: the search box below needs `cx` too.
    let rows: Vec<_> = rows.collect();

    div()
        .w(theme.sidebar_width)
        .flex_shrink_0()
        .h_full()
        .flex()
        .flex_col()
        .gap_1()
        .p_3()
        .bg(theme.surface)
        .border_r_1()
        .border_color(theme.border)
        .when_some(
            view.api().and_then(|api| api.account()).map(str::to_owned),
            |d, account| {
                // Attribution for the Spotify content below.
                d.child(attribution::spotify_logo()).child(
                    div()
                        .px_3()
                        .pb_2()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child(format!("Signed in as {account}")),
                )
            },
        )
        .child(search::search_box(view, theme, window, cx))
        .child(
            div()
                .px_3()
                .pb_1()
                .text_xs()
                .font_weight(FontWeight::BOLD)
                .text_color(theme.text_muted)
                .child("YOUR LIBRARY"),
        )
        .when(view.playlists.is_empty(), |d| {
            d.child(
                div()
                    .px_3()
                    .text_color(theme.text_muted)
                    .child(if view.loading {
                        "Loading playlists…"
                    } else {
                        "No playlists"
                    }),
            )
        })
        .child(
            div()
                .id("playlist-scroll")
                .flex()
                .flex_col()
                .gap_0p5()
                .overflow_y_scroll()
                .children(rows),
        )
}
