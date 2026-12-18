//! Music Engine desktop app.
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

use std::path::{Path, PathBuf};

use gpui::{
    App, AppContext, Bounds, TaskExt, TitlebarOptions, WindowBounds, WindowOptions, px, size,
};

use rusty_api::SoloistConfig;

use crate::theme::Theme;
use crate::views::{Backend, RootView};

/// The app's folder inside `base` (%APPDATA% or %LOCALAPPDATA%).
///
/// The app used to be called Spotify Rusty; a folder left under that name is
/// moved over once, so sign-ins and the playback engine carry across. If it
/// can't be moved (for example a file in it is in use), the old folder is
/// used as it is.
fn app_dir(base: Option<PathBuf>) -> PathBuf {
    let base = base.unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("music-engine");
    let old = base.join("spotify-rusty");
    if !dir.exists() && old.is_dir() && std::fs::rename(&old, &dir).is_err() {
        return old;
    }
    dir
}

fn backend_from_args() -> Backend {
    if std::env::args().any(|arg| arg == "--demo") {
        return Backend::Demo;
    }
    if std::env::args().any(|arg| arg == "--preview-free") {
        return Backend::PreviewFree;
    }
    // Secrets such as SOLOIST_API_KEY may live in a `.env` where the app is
    // started (the repo folder) or next to the exe (a downloaded build).
    // Missing files are fine; the first value found wins.
    let _ = dotenvy::dotenv();
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_owned))
    {
        let _ = dotenvy::from_path(dir.join(".env"));
    }

    let config_dir = app_dir(dirs::config_dir());
    let soloist_exe = std::env::var_os("SOLOIST_EXE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            app_dir(dirs::data_local_dir())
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
        device_name: "Music Engine".into(),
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
                title: Some("Music Engine".into()),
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
