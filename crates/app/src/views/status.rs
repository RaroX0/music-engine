//! Full-window screens shown before the library is ready.

use gpui::{Div, FontWeight, IntoElement, div, prelude::*};

use crate::theme::Theme;

fn centered(theme: &Theme) -> Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_2()
        .bg(theme.background)
}

/// Shown while signing in.
pub(super) fn connecting(theme: &Theme) -> impl IntoElement {
    centered(theme)
        .child(
            div()
                .text_xl()
                .font_weight(FontWeight::BOLD)
                .child("Connecting to Spotify…"),
        )
        .child(
            div().text_color(theme.text_muted).child(
                "If your browser opened Spotify's sign-in page, log in there and come back.",
            ),
        )
}

/// Shown when sign-in failed.
pub(super) fn failed(message: &str, theme: &Theme) -> impl IntoElement {
    centered(theme)
        .child(
            div()
                .text_xl()
                .font_weight(FontWeight::BOLD)
                .child("Couldn't connect to Spotify"),
        )
        .child(div().text_color(theme.text_muted).child(message.to_owned()))
        .child(
            div()
                .text_color(theme.text_muted)
                .child("Restart the app to try again, or run with --demo to use sample data."),
        )
}
