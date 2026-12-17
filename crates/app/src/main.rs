//! Spotify Rusty desktop app.
//!
//! Presentation only: every piece of data and every action goes through
//! [`rusty_api::Api`].
//!
//! Run with `--demo` to use the sample library and a silent player instead of
//! signing in to Spotify.

// Hide the console window on Windows release builds.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod theme;
mod views;

use std::path::PathBuf;

use gpui::{
    App, AppContext, Bounds, TaskExt, TitlebarOptions, WindowBounds, WindowOptions, px, size,
};

use crate::theme::Theme;
use crate::views::{Backend, RootView};

fn backend_from_args() -> Backend {
    if std::env::args().any(|arg| arg == "--demo") {
        return Backend::Demo;
    }
    let cache_dir = dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("spotify-rusty");
    Backend::Spotify { cache_dir }
}

fn main() {
    let backend = backend_from_args();

    gpui_platform::application().run(move |cx: &mut App| {
        cx.set_global(Theme::dark());

        let bounds = Bounds::centered(None, size(px(1200.), px(760.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("Spotify Rusty".into()),
                ..Default::default()
            }),
            ..Default::default()
        };

        cx.open_window(options, move |window, cx| {
            cx.new(|cx| RootView::new(backend, window, cx))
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
