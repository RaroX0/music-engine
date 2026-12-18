//! Spotify Rusty desktop app.
//!
//! Presentation only: every piece of data and every action goes through
//! [`rusty_api::Api`].
//!
//! Run with `--demo` to use the sample library and a silent player instead of
//! signing in to Spotify.

// Hide the console window on Windows release builds.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod http;
mod theme;
mod views;

use std::path::PathBuf;

use gpui::{
    App, AppContext, Bounds, TaskExt, TitlebarOptions, WindowBounds, WindowOptions, px, size,
};

use rusty_api::SoloistConfig;

use crate::theme::Theme;
use crate::views::{Backend, RootView};

fn backend_from_args() -> Backend {
    if std::env::args().any(|arg| arg == "--demo") {
        return Backend::Demo;
    }
    // Secrets such as SOLOIST_API_KEY may live in a `.env` next to where the
    // app is started. A missing file is fine.
    let _ = dotenvy::dotenv();

    let config_dir = dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("spotify-rusty");
    let soloist_exe = std::env::var_os("SOLOIST_EXE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            dirs::data_local_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .join("spotify-rusty")
                .join("soloist")
                .join(if cfg!(windows) {
                    "soloist.exe"
                } else {
                    "soloist"
                })
        });
    let soloist = SoloistConfig {
        executable: soloist_exe,
        api_key: std::env::var("SOLOIST_API_KEY").unwrap_or_default(),
        data_dir: config_dir.join("soloist"),
        device_name: "Spotify Rusty".into(),
        log_file: std::env::var_os("SOLOIST_LOG").map(PathBuf::from),
    };
    // Search and Liked Songs use the Web API through your own developer app.
    let web_client_id = std::env::var("CLIENT_ID")
        .ok()
        .filter(|id| !id.trim().is_empty());
    Backend::Spotify {
        cache_dir: config_dir,
        soloist: Box::new(soloist),
        web_client_id,
    }
}

fn main() {
    let backend = backend_from_args();

    gpui_platform::application().run(move |cx: &mut App| {
        cx.set_global(Theme::dark());
        // Album covers and artist pictures are loaded from Spotify's CDN.
        if let Some(client) = http::ImageClient::new() {
            cx.set_http_client(client);
        }

        let bounds = Bounds::centered(None, size(px(1200.), px(760.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            // Below this the player bar and track list run out of room.
            window_min_size: Some(size(px(720.), px(500.))),
            titlebar: Some(TitlebarOptions {
                title: Some("Spotify Rusty".into()),
                // We draw our own title bar (views/titlebar.rs).
                appears_transparent: true,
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
