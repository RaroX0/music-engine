//! Full-window screens shown before the library is ready.

use gpui::{Context, Div, FontWeight, IntoElement, div, prelude::*, px};

use super::RootView;
use super::foundry::{self, Motion};
use super::home::SERIF;
use crate::theme::Theme;

/// Where "Get Spotify Premium" goes.
const PREMIUM_URL: &str = "https://www.spotify.com/premium/";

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

/// Shown when the account signed in isn't Premium: what that means, and
/// what the user can do (upgrade, use another account, or try the demo).
pub(super) fn needs_premium(
    account_type: &str,
    theme: &Theme,
    motion: &Motion,
    cx: &mut Context<RootView>,
) -> impl IntoElement {
    // "free" -> "Free"; anything unexpected is shown as Spotify sent it.
    let mut kind = account_type.to_owned();
    if let Some(first) = kind.get(0..1) {
        kind = first.to_uppercase() + &kind[1..];
    }
    let button = |id: &'static str, label: &'static str| {
        div()
            .id(id)
            .px_4()
            .py_2()
            .rounded_md()
            .cursor_pointer()
            .font_weight(FontWeight::SEMIBOLD)
            .child(label)
    };
    let card = div()
        .relative()
        .w(px(600.))
        .max_w_full()
        .child(foundry::plate(theme, motion.parts[foundry::part::MAIN]))
        .child(
            div()
                .p_8()
                .flex()
                .flex_col()
                .gap_4()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_4()
                        // A cold boiler: the gauge rests at zero.
                        .child(
                            div()
                                .relative()
                                .flex_shrink_0()
                                .size(px(72.))
                                .child(foundry::gauge(0.0, theme)),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme.brass)
                                        .child("BOILER COLD"),
                                )
                                .child(
                                    div()
                                        .font_family(SERIF)
                                        .font_weight(FontWeight::BOLD)
                                        .text_size(px(28.))
                                        .line_height(px(32.))
                                        .child("This engine runs on Premium"),
                                ),
                        ),
                )
                .child(div().child(format!(
                    "You're signed in with a Spotify {kind} account. Music Engine plays music \
                     through Spotify's official player for apps, and Spotify only allows that \
                     with Premium."
                )))
                .child(
                    div()
                        .text_color(theme.text_muted)
                        .child("Nothing on your account was changed."),
                )
                .child(
                    div()
                        .pt_2()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_3()
                        .child(
                            button("get-premium", "Get Spotify Premium")
                                .bg(theme.accent)
                                .text_color(theme.iron)
                                .hover(|d| d.opacity(0.9))
                                .on_click(|_, _, cx| cx.open_url(PREMIUM_URL)),
                        )
                        .child(
                            button("other-account", "Use another account")
                                .border_1()
                                .border_color(theme.brass.opacity(0.6))
                                .hover(|d| d.bg(theme.hover))
                                .on_click(cx.listener(|view, _, _, cx| {
                                    view.use_another_account(cx);
                                })),
                        )
                        .child(
                            button("try-demo", "Try the demo")
                                .text_color(theme.text_muted)
                                .hover(|d| d.text_color(theme.text))
                                .on_click(cx.listener(|view, _, _, cx| view.try_demo(cx))),
                        ),
                )
                .child(div().text_xs().text_color(theme.text_muted).child(
                    "Another account: your browser opens Spotify's sign-in page. If it \
                             signs you straight back in, choose \"Not you?\" there. Got Premium \
                             just now? Restart Music Engine.",
                )),
        );
    centered(theme)
        .bg(gpui::transparent_black())
        .px_6()
        .child(card)
}
