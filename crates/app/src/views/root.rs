//! Top-level window layout: sidebar | track list, with the player bar below.

use std::path::PathBuf;
use std::time::Duration;

use gpui::{Context, FocusHandle, IntoElement, Render, Window, div, prelude::*};
use rusty_api::{Api, ApiResult, PlaylistView, SoloistConfig};
use rusty_models::{PlaybackState, Playlist, PlaylistId, Track};

use super::library::{Rename, SongMenu};

use super::{library, now_playing, queue, search, sidebar, status, track_list};
use crate::theme::Theme;

/// How often the player bar refreshes its position.
const TICK: Duration = Duration::from_millis(500);

/// Where the app gets its data and audio from.
#[derive(Debug, Clone)]
pub enum Backend {
    /// Sample library and a silent player.
    Demo,
    /// Real Spotify; credentials are cached in `cache_dir`.
    Spotify {
        /// Folder for cached credentials.
        cache_dir: PathBuf,
        /// How to start the Soloist audio engine.
        soloist: Box<SoloistConfig>,
        /// The user's developer app id, for search and Liked Songs.
        web_client_id: Option<String>,
    },
}

/// What the window is showing.
pub(super) enum Phase {
    /// Waiting for sign-in to finish.
    Connecting,
    /// Sign-in failed; the message explains why.
    Failed(String),
    /// Signed in (or demo) and showing the library.
    Ready(Api),
}

/// Search results shown in the main panel.
pub(super) struct SearchResults {
    /// The query these results are for.
    pub(super) query: String,
    /// Matching tracks, most relevant first.
    pub(super) tracks: Vec<Track>,
    /// Whether a search for `query` is still running.
    pub(super) loading: bool,
    /// Why the search failed, if it did.
    pub(super) error: Option<String>,
}

/// What the main panel shows.
pub(super) enum MainPanel {
    /// A playlist (or nothing picked yet).
    Playlist,
    /// Search results.
    Search(SearchResults),
    /// What plays next.
    Queue,
}

/// The draggable sliders in the player bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Slider {
    /// Position in the current track; seeks on release.
    Progress,
    /// Output volume; applies while dragging.
    Volume,
}

/// Owns UI state and is the only view that talks to [`Api`].
pub struct RootView {
    pub(super) phase: Phase,
    pub(super) playlists: Vec<Playlist>,
    pub(super) selected: Option<PlaylistView>,
    pub(super) loading: bool,
    pub(super) playback: PlaybackState,
    pub(super) error: Option<String>,
    pub(super) panel: MainPanel,
    /// Text in the search box.
    pub(super) query: String,
    /// Bumped on every edit so stale searches are dropped.
    pub(super) search_generation: u64,
    pub(super) search_focus: FocusHandle,
    /// Name shown under "Signed in as".
    pub(super) account: Option<String>,
    /// A slider being dragged and its value (0.0 to 1.0), if any.
    pub(super) drag: Option<(Slider, f32)>,
    /// Pinned playlist ids, first pinned first.
    pub(super) pinned: Vec<PlaylistId>,
    /// A playlist name being edited.
    pub(super) rename: Option<Rename>,
    pub(super) rename_focus: FocusHandle,
    /// Playlist whose remove button was clicked once (awaiting a second).
    pub(super) confirm_remove: Option<PlaylistId>,
    /// The open song menu, if any.
    pub(super) song_menu: Option<SongMenu>,
    /// A short-lived message shown above the player bar.
    pub(super) message: Option<String>,
}

impl RootView {
    /// Starts connecting and shows the library once ready.
    pub fn new(backend: Backend, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut view = Self {
            phase: Phase::Connecting,
            playlists: Vec::new(),
            selected: None,
            loading: false,
            playback: PlaybackState::default(),
            error: None,
            panel: MainPanel::Playlist,
            query: String::new(),
            search_generation: 0,
            search_focus: cx.focus_handle(),
            drag: None,
            account: None,
            pinned: Vec::new(),
            rename: None,
            rename_focus: cx.focus_handle(),
            confirm_remove: None,
            song_menu: None,
            message: None,
        };

        match backend {
            Backend::Demo => view.on_connected(Ok(Api::wireframe()), cx),
            Backend::Spotify {
                cache_dir,
                soloist,
                web_client_id,
            } => {
                let task = cx.background_executor().spawn(async move {
                    Api::connect_spotify(&cache_dir, &soloist, web_client_id)
                });
                cx.spawn(async move |this, cx| {
                    let result = task.await;
                    let _ = this.update(cx, |view, cx| view.on_connected(result, cx));
                })
                .detach();
            }
        }

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                let still_open = this.update(cx, |view, cx| {
                    // Engine events (position, pairing notices) arrive on
                    // another thread; poll the cheap snapshot to pick them up.
                    let before = view.playback.clone();
                    let account_before = view.account.clone();
                    view.refresh_playback();
                    // The display name arrives after the Web API sign-in.
                    view.account = view.api().and_then(|api| api.account());
                    if view.playback != before || view.account != account_before {
                        cx.notify();
                    }
                });
                if still_open.is_err() {
                    break;
                }
            }
        })
        .detach();

        view
    }

    pub(super) fn api(&self) -> Option<&Api> {
        match &self.phase {
            Phase::Ready(api) => Some(api),
            _ => None,
        }
    }

    fn on_connected(&mut self, result: ApiResult<Api>, cx: &mut Context<Self>) {
        let api = match result {
            Ok(api) => api,
            Err(err) => {
                self.phase = Phase::Failed(err.to_string());
                cx.notify();
                return;
            }
        };
        self.phase = Phase::Ready(api.clone());
        self.loading = true;
        cx.notify();

        let task = cx
            .background_executor()
            .spawn(async move { Ok::<_, rusty_api::ApiError>((api.playlists()?, api.pinned()?)) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |view, cx| {
                view.loading = false;
                match result {
                    Ok((playlists, pinned)) => {
                        let first = playlists.first().map(|p| p.id.clone());
                        view.playlists = playlists;
                        view.pinned = pinned;
                        if let Some(id) = first {
                            view.select_playlist(id, cx);
                        }
                    }
                    Err(err) => view.error = Some(err.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn refresh_playback(&mut self) {
        let Some(api) = self.api() else { return };
        match api.playback_state() {
            Ok(state) => self.playback = state,
            Err(err) => self.error = Some(err.to_string()),
        }
    }

    /// Shows a playlist in the main panel, loading its tracks in the background.
    pub(super) fn select_playlist(&mut self, id: PlaylistId, cx: &mut Context<Self>) {
        let Some(api) = self.api().cloned() else {
            return;
        };
        self.loading = true;
        self.panel = MainPanel::Playlist;
        if let Some(playlist) = self.playlists.iter().find(|p| p.id == id) {
            // Show the header right away; tracks fill in when loaded.
            self.selected = Some(PlaylistView {
                playlist: playlist.clone(),
                tracks: Vec::new(),
            });
        }
        cx.notify();

        let task = cx
            .background_executor()
            .spawn(async move { api.playlist(&id) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |view, cx| {
                view.loading = false;
                match result {
                    Ok(loaded) => {
                        // Ignore results for a playlist the user already left.
                        let still_selected = view
                            .selected
                            .as_ref()
                            .is_none_or(|s| s.playlist.id == loaded.playlist.id);
                        if still_selected {
                            view.selected = Some(loaded);
                        }
                    }
                    Err(err) => view.error = Some(err.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Runs a playback command, then refreshes the player bar.
    pub(super) fn command(
        &mut self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&Api) -> ApiResult<()>,
    ) {
        let Some(api) = self.api() else { return };
        self.error = f(api).err().map(|e| e.to_string());
        self.refresh_playback();
        cx.notify();
    }
}

impl Render for RootView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let root = div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.text)
            .text_sm();

        match &self.phase {
            Phase::Connecting => root.child(status::connecting(&theme)),
            Phase::Failed(message) => root.child(status::failed(message, &theme)),
            Phase::Ready(_) => root
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .min_h_0()
                        .child(sidebar::render(self, &theme, window, cx))
                        .child(match &self.panel {
                            MainPanel::Playlist => {
                                track_list::render(self, &theme, window, cx).into_any_element()
                            }
                            MainPanel::Search(results) => {
                                search::results(self, results, &theme, cx).into_any_element()
                            }
                            MainPanel::Queue => queue::render(self, &theme, cx).into_any_element(),
                        }),
                )
                .child(now_playing::render(self, &theme, cx))
                .children(library::song_menu(self, &theme, cx)),
        }
    }
}
