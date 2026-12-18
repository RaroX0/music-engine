//! Left column: Home, Search and the user's playlists.

use gpui::{Context, FontWeight, IntoElement, div, prelude::*, px};

use super::{MainPanel, RootView, attribution, foundry};
use crate::theme::Theme;

fn nav_row(
    id: &'static str,
    icon: &'static str,
    label: &'static str,
    active: bool,
    theme: &Theme,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .px_3()
        .py_2()
        .rounded_md()
        .cursor_pointer()
        .font_weight(FontWeight::SEMIBOLD)
        .flex()
        .items_center()
        .gap_2()
        .when(active, |d| d.bg(theme.selected).text_color(theme.text))
        .when(!active, |d| d.text_color(theme.text_muted))
        .hover(|d| d.bg(theme.hover).text_color(theme.text))
        .child(foundry::icon(icon, 13.))
        .child(label)
}

pub(super) fn render(
    view: &RootView,
    theme: &Theme,
    cx: &mut Context<RootView>,
) -> impl IntoElement {
    // No playlist is highlighted while search results are showing.
    let selected_id = match view.panel {
        MainPanel::Playlist => view.selected.as_ref().map(|s| s.playlist.id.clone()),
        _ => None,
    };

    let rows = view.playlists.iter().enumerate().map(|(i, playlist)| {
        let id = playlist.id.clone();
        let is_selected = selected_id.as_ref() == Some(&playlist.id);
        let is_pinned = view.pinned.contains(&playlist.id);
        div()
            .id(("playlist", i))
            .px_3()
            .py_2()
            .rounded_md()
            .cursor_pointer()
            .flex()
            .items_center()
            .gap_2()
            .when(is_selected, |row| {
                row.bg(theme.selected).text_color(theme.text)
            })
            .when(!is_selected, |row| row.text_color(theme.text_muted))
            .hover(|row| row.bg(theme.hover).text_color(theme.text))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(playlist.name.clone()),
            )
            .when(is_pinned, |row| {
                row.child(foundry::icon(foundry::glyph::PIN, 11.).text_color(theme.accent))
            })
            .on_click(cx.listener(move |this, _, _, cx| this.open_playlist(id.clone(), cx)))
    });
    // Built up front: the search box below needs `cx` too.
    let rows: Vec<_> = rows.collect();

    div()
        .w(if view.compact {
            px(200.)
        } else {
            theme.sidebar_width
        })
        .flex_shrink_0()
        .h_full()
        .flex()
        .flex_col()
        .gap_1()
        .p_3()
        .relative()
        .child(foundry::plate(
            theme,
            view.motion.parts[foundry::part::SIDEBAR],
        ))
        .when_some(view.account.clone(), |d, account| {
            // Attribution for the Spotify content below.
            d.child(attribution::spotify_logo(view.scale)).child(
                div()
                    .px_3()
                    .pb_2()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child(format!("Signed in as {account}")),
            )
        })
        .child(
            nav_row(
                "nav-home",
                foundry::glyph::HOME,
                "Home",
                matches!(view.panel, MainPanel::Home),
                theme,
            )
            .on_click(cx.listener(|view, _, _, cx| view.go_home(cx))),
        )
        .child(
            nav_row(
                "nav-search",
                foundry::glyph::SEARCH,
                "Search",
                matches!(view.panel, MainPanel::Search(_)),
                theme,
            )
            .mb_2()
            .on_click(cx.listener(|view, _, window, cx| view.focus_search(window, cx))),
        )
        .child(
            div()
                .pl_3()
                .pb_1()
                .flex()
                .items_center()
                .justify_between()
                .text_xs()
                .font_weight(FontWeight::BOLD)
                .text_color(theme.text_muted)
                .child("YOUR LIBRARY")
                .child(
                    div()
                        .id("new-playlist")
                        .px_2()
                        .rounded_md()
                        .cursor_pointer()
                        .text_sm()
                        .hover(|d| d.bg(theme.hover).text_color(theme.text))
                        .child("+ New")
                        .on_click(cx.listener(|view, _, window, cx| view.new_playlist(window, cx))),
                ),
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
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .children(rows),
        )
        .child(pressure_gauge(view, theme))
}

/// The boiler gauge: rises while music plays.
fn pressure_gauge(view: &RootView, theme: &Theme) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap_3()
        .px_3()
        .pt_2()
        .border_t_1()
        .border_color(theme.border)
        .child(
            div()
                .relative()
                .size(px(44.))
                .flex_shrink_0()
                .child(foundry::gauge(view.motion.needle, theme)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme.brass)
                        .child("PRESSURE"),
                )
                .child(div().text_xs().text_color(theme.text_muted).child(
                    if view.playback.is_playing {
                        "Steady, music playing"
                    } else {
                        "Idle"
                    },
                )),
        )
}
