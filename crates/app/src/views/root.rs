//! Top-level window layout: sidebar | track list, with the player bar below.

use gpui::{Context, IntoElement, Render, Window, div, prelude::*};
use rusty_api::{Api, ApiResult, PlaylistView};
use rusty_models::{PlaybackState, Playlist, PlaylistId};

use super::{now_playing, sidebar, track_list};
use crate::theme::Theme;

/// Owns UI state and is the only view that talks to [`Api`].
pub struct RootView {
    pub(super) api: Api,
    pub(super) playlists: Vec<Playlist>,
    pub(super) selected: Option<PlaylistView>,
    pub(super) playback: PlaybackState,
    pub(super) error: Option<String>,
}

impl RootView {
    /// Loads the library and selects the first playlist.
    pub fn new(api: Api, _window: &mut Window, _cx: &mut Context<Self>) -> Self {
        let mut view = Self {
            api,
            playlists: Vec::new(),
            selected: None,
            playback: PlaybackState::default(),
            error: None,
        };
        match view.api.playlists() {
            Ok(playlists) => {
                let first = playlists.first().map(|p| p.id.clone());
                view.playlists = playlists;
                if let Some(id) = first {
                    view.load_playlist(&id);
                }
            }
            Err(err) => view.error = Some(err.to_string()),
        }
        view.refresh_playback();
        view
    }

    fn load_playlist(&mut self, id: &PlaylistId) {
        match self.api.playlist(id) {
            Ok(view) => self.selected = Some(view),
            Err(err) => self.error = Some(err.to_string()),
        }
    }

    fn refresh_playback(&mut self) {
        match self.api.playback_state() {
            Ok(state) => self.playback = state,
            Err(err) => self.error = Some(err.to_string()),
        }
    }

    /// Shows a playlist in the main panel.
    pub(super) fn select_playlist(&mut self, id: PlaylistId, cx: &mut Context<Self>) {
        self.load_playlist(&id);
        cx.notify();
    }

    /// Runs a playback command, then refreshes the player bar.
    pub(super) fn command(
        &mut self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&Api) -> ApiResult<()>,
    ) {
        self.error = f(&self.api).err().map(|e| e.to_string());
        self.refresh_playback();
        cx.notify();
    }
}

impl Render for RootView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.text)
            .text_sm()
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(sidebar::render(self, &theme, cx))
                    .child(track_list::render(self, &theme, cx)),
            )
            .child(now_playing::render(self, &theme, cx))
    }
}
