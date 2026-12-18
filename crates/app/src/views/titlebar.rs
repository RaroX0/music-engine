//! Our own title bar, drawn in the app's colors instead of the plain
//! Windows one. Windows still handles the buttons (snap layouts on the
//! maximize button, double-click to maximize, drag to move) because each
//! area is marked with its [`WindowControlArea`].

use std::sync::{Arc, OnceLock};

use gpui::{
    AnyElement, Context, FontWeight, Hsla, Image, ImageFormat, IntoElement, ObjectFit, Window,
    WindowControlArea, div, img, prelude::*, px, rgb,
};

use super::RootView;
use crate::theme::Theme;

/// Title bar height.
pub(super) const HEIGHT: f32 = 34.;
use super::foundry::ICON_FONT;

pub(super) fn render(theme: &Theme, window: &Window, _cx: &mut Context<RootView>) -> AnyElement {
    let maximized = window.is_maximized();
    let close_hover: Hsla = rgb(0xc42b1c).into();
    div()
        .id("titlebar")
        .h(px(HEIGHT))
        .flex_shrink_0()
        .flex()
        .items_center()
        .bg(theme.iron)
        .border_b_1()
        .border_color(theme.brass.opacity(0.3))
        .child(
            div()
                .id("titlebar-drag")
                .window_control_area(WindowControlArea::Drag)
                .flex_1()
                .h_full()
                .flex()
                .items_center()
                .gap_2()
                .pl_3()
                .child(rivet(theme))
                .child(img(app_icon()).size(px(18.)).object_fit(ObjectFit::Contain))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme.brass)
                        .child("SPOTIFY RUSTY"),
                )
                .child(div().flex_1())
                .child(rivet(theme))
                .child(div().w(px(10.))),
        )
        .child(button(
            "min",
            WindowControlArea::Min,
            "\u{E921}",
            theme.hover,
            theme,
        ))
        .child(button(
            "max",
            WindowControlArea::Max,
            if maximized { "\u{E923}" } else { "\u{E922}" },
            theme.hover,
            theme,
        ))
        .child(button(
            "close",
            WindowControlArea::Close,
            "\u{E8BB}",
            close_hover,
            theme,
        ))
        .into_any_element()
}

/// A brass rivet head.
fn rivet(theme: &Theme) -> impl IntoElement {
    div()
        .size(px(5.))
        .rounded_full()
        .bg(theme.brass.opacity(0.6))
        .border_1()
        .border_color(theme.brass.opacity(0.9))
}

fn button(
    id: &'static str,
    area: WindowControlArea,
    glyph: &'static str,
    hover: Hsla,
    theme: &Theme,
) -> impl IntoElement {
    let text = theme.text;
    div()
        .id(id)
        .window_control_area(area)
        .w(px(46.))
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .font_family(ICON_FONT)
        .text_size(px(10.))
        .text_color(theme.text_muted)
        .hover(move |d| d.bg(hover).text_color(text))
        .child(glyph)
}

/// The app icon (the same art as the .exe icon), for the title bar.
fn app_icon() -> Arc<Image> {
    static ICON: OnceLock<Arc<Image>> = OnceLock::new();
    ICON.get_or_init(|| {
        Arc::new(Image::from_bytes(
            ImageFormat::Png,
            include_bytes!("../../assets/icon-64.png").to_vec(),
        ))
    })
    .clone()
}
