//! Spotify Rusty desktop app.
//!
//! Presentation only: every piece of data and every action goes through
//! [`rusty_api::Api`].

// Hide the console window on Windows release builds.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod theme;
mod views;

use gpui::{
    App, AppContext, Bounds, TaskExt, TitlebarOptions, WindowBounds, WindowOptions, px, size,
};
use rusty_api::Api;

use crate::theme::Theme;
use crate::views::RootView;

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        cx.set_global(Theme::dark());

        let api = Api::wireframe();
        let bounds = Bounds::centered(None, size(px(1200.), px(760.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("Spotify Rusty".into()),
                ..Default::default()
            }),
            ..Default::default()
        };

        cx.open_window(options, |window, cx| {
            cx.new(|cx| RootView::new(api, window, cx))
        })
        .detach_and_log_err(cx);

        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        cx.activate(true);
    });
}
