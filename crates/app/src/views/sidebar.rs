//! Left column: search placeholder and the user's playlists.

use gpui::{Context, FontWeight, IntoElement, div, prelude::*};

use super::RootView;
use crate::theme::Theme;

pub(super) fn render(
    view: &RootView,
    theme: &Theme,
    cx: &mut Context<RootView>,
) -> impl IntoElement {
    let selected_id = view.selected.as_ref().map(|s| s.playlist.id.clone());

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
        .child(
            div()
                .px_3()
                .py_2()
                .mb_2()
                .rounded_md()
                .border_1()
                .border_color(theme.border)
                .text_color(theme.text_muted)
                .child("Search (coming soon)"),
        )
        .child(
            div()
                .px_3()
                .pb_1()
                .text_xs()
                .font_weight(FontWeight::BOLD)
                .text_color(theme.text_muted)
                .child("YOUR LIBRARY"),
        )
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
