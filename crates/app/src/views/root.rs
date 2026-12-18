//! Top-level window layout: sidebar | track list, with the player bar below.

use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Duration;

use gpui::{
    App, Context, FocusHandle, IntoElement, KeyDownEvent, MouseButton, Render, Window,
    WindowHandle, div, prelude::*, px,
};
use rusty_api::{Api, ApiError, ApiResult, PlaylistView, SoloistConfig, SpotifyError};
use rusty_models::{
    Album, AlbumDetails, AlbumId, ArtistDetails, ArtistId, PlaybackState, Playlist, PlaylistId,
    Track, TrackId,
};

use super::library::{Rename, SongMenu};

use super::foundry::{self, Motion};
use super::mini::MiniPlayer;
use super::steam::{self, Steam};
use super::{
    belt, browse, home, library, now_playing, queue, search, shortcuts, sidebar, status, titlebar,
    track_list,
};
use crate::theme::Theme;

/// How often the decorations redraw while music plays.
const DECOR_FRAME: Duration = Duration::from_millis(33);

/// Longest the belt runs empty waiting for a playlist's songs, in seconds;
/// after that the page rides in and the songs fill in.
const PLAYLIST_WAIT: f32 = 1.5;

/// How often the player bar refreshes its position.
const TICK: Duration = Duration::from_millis(500);

/// Where the app gets its data and audio from.
#[derive(Debug, Clone)]
pub enum Backend {
    /// Sample library and a silent player.
    Demo,
    /// Shows the screen a free (non-Premium) account gets, without signing
    /// in (`--preview-free`, for checking that screen).
    PreviewFree,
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
    /// Signed in, but the account isn't Premium (Spotify's name for the
    /// account type, e.g. "free").
    NeedsPremium(String),
    /// Signed in (or demo) and showing the library.
    Ready(Api),
}

/// Search results shown in the main panel.
#[derive(Clone)]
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

/// An album or artist page: loading, loaded or failed.
#[derive(Clone)]
pub(super) struct Page<Id, Details> {
    /// What the page is for.
    pub(super) id: Id,
    /// The loaded page, once it is.
    pub(super) details: Option<Details>,
    /// Why loading failed, if it did.
    pub(super) error: Option<String>,
}

/// What the main panel shows.
#[derive(Clone)]
pub(super) enum MainPanel {
    /// Welcome and search, or what's playing and what's next.
    Home,
    /// A playlist (or nothing picked yet).
    Playlist,
    /// Search results.
    Search(SearchResults),
    /// What plays next.
    Queue,
    /// An album and its songs.
    Album(Page<AlbumId, AlbumDetails>),
    /// An artist's popular songs and releases.
    Artist(Page<ArtistId, ArtistDetails>),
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
    /// Panels to return to with "Back", most recent last.
    pub(super) history: Vec<MainPanel>,
    /// Ids of the songs the user has liked.
    pub(super) liked: HashSet<TrackId>,
    /// Holds keyboard focus when no text field does, so shortcuts work.
    pub(super) root_focus: FocusHandle,
    /// Whether the keyboard shortcut list is showing.
    pub(super) show_shortcuts: bool,
    /// The mini player window, while open.
    pub(super) mini: Option<WindowHandle<MiniPlayer>>,
    /// The steam that hides song and playlist changes.
    pub(super) steam: Steam,
    /// Gears, tremble, valve and gauge.
    pub(super) motion: Motion,
    /// A new song's state, shown once the steam covers the window.
    pending_playback: Option<PlaybackState>,
    /// A playlist to open once the steam covers the window.
    pending_playlist: Option<(PlaylistId, Option<ApiResult<PlaylistView>>)>,
    /// Play/pause commands still waiting on the audio engine.
    busy: usize,
    /// What plays next, refreshed with the playback state rather than on
    /// every drawn frame.
    pub(super) queue: Option<rusty_api::ApiResult<rusty_api::QueueSnapshot>>,
    /// Whether a decoration frame is already scheduled.
    decor_tick: bool,
    /// Carries a new page into the main plate.
    belt: belt::Belt,
    /// The last page change was "Back": the belt runs downwards.
    pub(super) going_back: bool,
    /// Whether the window is narrow (smaller sidebar, fewer buttons).
    pub(super) compact: bool,
    /// Screen pixels per layout pixel (1.0, 1.25, 1.5, 2.0, ...).
    pub(super) scale: f32,
    /// The current artist's albums and singles, for "More by" on Home.
    pub(super) artist_releases: Option<(ArtistId, Vec<(Album, &'static str)>)>,
    /// The artist whose releases are being fetched.
    artist_loading: Option<ArtistId>,
    /// How the app connects; kept to sign in again or switch to the demo.
    backend: Backend,
    /// Where a volume dial drag started (pointer y) and the volume then.
    pub(super) dial_anchor: Option<(gpui::Pixels, f32)>,
}

impl RootView {
    /// Starts connecting and shows the library once ready.
    pub fn new(backend: Backend, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut view = Self {
            backend: backend.clone(),
            phase: Phase::Connecting,
            playlists: Vec::new(),
            selected: None,
            loading: false,
            playback: PlaybackState::default(),
            error: None,
            panel: MainPanel::Home,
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
            history: Vec::new(),
            liked: HashSet::new(),
            root_focus: cx.focus_handle(),
            show_shortcuts: false,
            mini: None,
            steam: Steam::default(),
            motion: Motion::default(),
            pending_playback: None,
            pending_playlist: None,
            busy: 0,
            dial_anchor: None,
            artist_releases: None,
            artist_loading: None,
            compact: false,
            scale: 1.0,
            queue: None,
            decor_tick: false,
            belt: belt::Belt::default(),
            going_back: false,
        };
        view.root_focus.focus(window, cx);
        // The mini player closes with the main window.
        cx.on_release(|view, cx| view.close_mini_player(cx))
            .detach();

        // Render the steam frames once, off the UI thread.
        let seed = steam::seed();
        let frames = cx
            .background_executor()
            .spawn(async move { steam::render_frames(seed) });
        cx.spawn(async move |this, cx| {
            let frames = frames.await;
            let _ = this.update(cx, |view, _| view.steam.set_frames(frames));
        })
        .detach();

        view.connect(cx);

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                let still_open = this.update(cx, |view, cx| {
                    // Engine events (position, pairing notices) arrive on
                    // another thread; poll the cheap snapshot to pick them up.
                    let before = view.playback.clone();
                    let account_before = view.account.clone();
                    view.refresh_playback(cx);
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

    /// Signs in (or loads the demo) with the current backend.
    fn connect(&mut self, cx: &mut Context<Self>) {
        match self.backend.clone() {
            Backend::Demo => self.on_connected(Ok(Api::wireframe()), cx),
            Backend::PreviewFree => self.on_connected(
                Err(SpotifyError::PremiumRequired {
                    account_type: "free".into(),
                }
                .into()),
                cx,
            ),
            Backend::Spotify {
                cache_dir,
                soloist,
                web_client_id,
            } => {
                self.phase = Phase::Connecting;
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
        cx.notify();
    }

    /// From the Premium screen: forget this sign-in and sign in again.
    pub(super) fn use_another_account(&mut self, cx: &mut Context<Self>) {
        if let Backend::Spotify { cache_dir, .. } = &self.backend
            && let Err(err) = Api::forget_spotify_sign_in(cache_dir)
        {
            self.phase = Phase::Failed(err.to_string());
            cx.notify();
            return;
        }
        self.connect(cx);
    }

    /// From the Premium screen: look around with the sample library.
    pub(super) fn try_demo(&mut self, cx: &mut Context<Self>) {
        self.backend = Backend::Demo;
        self.connect(cx);
    }

    fn on_connected(&mut self, result: ApiResult<Api>, cx: &mut Context<Self>) {
        let api = match result {
            Ok(api) => api,
            Err(ApiError::Spotify(SpotifyError::PremiumRequired { account_type })) => {
                self.phase = Phase::NeedsPremium(account_type);
                cx.notify();
                return;
            }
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
                        view.playlists = playlists;
                        view.pinned = pinned;
                        view.load_liked(cx);
                    }
                    Err(err) => view.error = Some(err.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn refresh_playback(&mut self, cx: &App) {
        let Some(api) = self.api() else { return };
        let queue = api.queue();
        match api.playback_state() {
            Ok(state) => self.apply_playback(state, cx.reduce_motion()),
            Err(err) => self.error = Some(err.to_string()),
        }
        self.queue = Some(queue);
    }

    /// Shows the new playback state, or, when the song changed, holds it
    /// back until the steam has covered the window.
    fn apply_playback(&mut self, state: PlaybackState, reduce_motion: bool) {
        let old = self.playback.current.as_ref().map(|t| t.id.clone());
        let new = state.current.as_ref().map(|t| t.id.clone());
        let changed = old.is_some() && old != new;
        if self.steam.before_swap() {
            // Rising or covering (for example after Next): hold the new
            // state back, and if it is the new song the steam was waiting
            // for, let it clear.
            self.pending_playback = Some(state);
            if changed {
                self.steam.done_waiting();
            }
            return;
        }
        if changed && self.steam.ready() && !reduce_motion {
            self.steam.start();
            self.pending_playback = Some(state);
            return;
        }
        self.playback = state;
    }

    /// Opens a playlist behind a burst of steam.
    ///
    /// The current page rides off on the belt at once and the belt runs
    /// empty while the playlist loads; the whole page then rides in, instead
    /// of an empty one filling in.
    pub(super) fn open_playlist(&mut self, id: PlaylistId, cx: &mut Context<Self>) {
        let Some(api) = self.api().cloned() else {
            return;
        };
        if cx.reduce_motion() {
            self.select_playlist(id, cx);
            return;
        }
        self.belt.leave(false, false);
        self.pending_playlist = Some((id.clone(), None));
        let task = cx
            .background_executor()
            .spawn(async move { api.playlist(&id) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |view, cx| {
                if let Some((id, loaded)) = &mut view.pending_playlist {
                    let same = match &result {
                        Ok(v) => v.playlist.id == *id,
                        Err(_) => true,
                    };
                    if same {
                        *loaded = Some(result);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Changes the song behind a burst of steam: it rises at once and holds
    /// while the audio engine works, so the wait is hidden, and clears onto
    /// the new song.
    pub(super) fn change_track(
        &mut self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&Api) -> ApiResult<()> + Send + 'static,
    ) {
        if self.steam.ready() && !cx.reduce_motion() {
            self.steam.start();
            self.steam.wait();
        }
        self.command_in_background(cx, f);
    }

    /// Opens what [`Self::open_playlist`] loaded behind the steam.
    fn show_pending_playlist(&mut self, cx: &mut Context<Self>) {
        let Some((id, loaded)) = self.pending_playlist.take() else {
            return;
        };
        match loaded {
            Some(Ok(view)) => {
                self.history.clear();
                self.panel = MainPanel::Playlist;
                self.loading = false;
                self.selected = Some(view);
            }
            Some(Err(err)) => self.error = Some(err.to_string()),
            // Still loading after the longest wait: show it filling in.
            None => self.select_playlist(id, cx),
        }
    }

    /// Advances the steam and decorations; applies held-back changes once
    /// the steam covers the window.
    /// Fetches the current artist's releases for Home's "More by" row
    /// when the artist changes.
    fn load_artist_releases(&mut self, cx: &mut Context<Self>) {
        let Some(artist) = self
            .playback
            .current
            .as_ref()
            .and_then(|t| t.artists.first())
            .map(|a| a.id.clone())
            .filter(|id| !id.as_str().is_empty())
        else {
            return;
        };
        let known = self.artist_releases.as_ref().map(|(id, _)| id);
        if known == Some(&artist) || self.artist_loading.as_ref() == Some(&artist) {
            return;
        }
        let Some(api) = self.api().cloned() else {
            return;
        };
        self.artist_loading = Some(artist.clone());
        let id = artist.clone();
        let task = cx
            .background_executor()
            .spawn(async move { api.artist(&id) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |view, cx| {
                if view.artist_loading.as_ref() != Some(&artist) {
                    return;
                }
                view.artist_loading = None;
                let releases = result
                    .map(|details| {
                        details
                            .albums
                            .into_iter()
                            .map(|a| (a, "Album"))
                            .chain(details.singles.into_iter().map(|a| (a, "Single")))
                            .collect()
                    })
                    .unwrap_or_default();
                view.artist_releases = Some((artist, releases));
                cx.notify();
            });
        })
        .detach();
    }

    fn animate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.load_artist_releases(cx);
        let tick = self.steam.tick();
        if tick.swap
            && let Some(state) = self.pending_playback.take()
        {
            self.playback = state;
        }
        // Went somewhere else while a playlist was loading: forget it.
        if self.pending_playlist.is_some() && !self.belt.leaving() {
            self.pending_playlist = None;
        }
        // A playlist loading behind the belt: bring it in once it's loaded
        // (or, after a while, bring in its header and let the songs fill in).
        if let Some((_, loaded)) = &self.pending_playlist
            && let Some(empty) = self.belt.empty_for()
            && (loaded.is_some() || empty > PLAYLIST_WAIT)
        {
            self.show_pending_playlist(cx);
            self.belt.arrive(self.playback.is_playing);
        }
        let reduce = cx.reduce_motion();
        let playing = self.playback.is_playing;
        let rising = self.steam.before_swap().then(|| self.steam.cover());
        self.motion.advance(playing, rising, self.busy > 0, reduce);
        let page = self.panel_key();
        self.belt.show(page, self.going_back, playing, reduce);
        // "Back" only steers the change it caused.
        self.going_back = false;
        if tick.running || self.belt.moving() || (self.motion.valve_spinning() && !reduce) {
            // Steam and the turning valve play at full frame rate.
            window.request_animation_frame();
        } else if playing && !reduce && !self.decor_tick {
            // Gears, tremble, gauge and glow are slow: 30 frames a second
            // looks the same and halves the work of redrawing the window.
            self.decor_tick = true;
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(DECOR_FRAME).await;
                let _ = this.update(cx, |view, cx| {
                    view.decor_tick = false;
                    cx.notify();
                });
            })
            .detach();
        }
    }

    /// Which page the main plate shows; a change starts the belt. Typing a
    /// new search stays on the same page.
    fn panel_key(&self) -> String {
        match &self.panel {
            MainPanel::Home => "home".into(),
            MainPanel::Playlist => format!(
                "playlist {:?}",
                self.selected.as_ref().map(|view| &view.playlist.id)
            ),
            MainPanel::Search(_) => "search".into(),
            MainPanel::Queue => "queue".into(),
            MainPanel::Album(page) => format!("album {:?}", page.id),
            MainPanel::Artist(page) => format!("artist {:?}", page.id),
        }
    }

    /// Shows a playlist in the main panel, loading its tracks in the background.
    pub(super) fn select_playlist(&mut self, id: PlaylistId, cx: &mut Context<Self>) {
        let Some(api) = self.api().cloned() else {
            return;
        };
        self.loading = true;
        self.history.clear();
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

    /// Runs a playback command off the UI thread (starting playback can
    /// take a moment), then refreshes the player bar.
    pub(super) fn command_in_background(
        &mut self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&Api) -> ApiResult<()> + Send + 'static,
    ) {
        let Some(api) = self.api().cloned() else {
            return;
        };
        self.busy += 1;
        let task = cx.background_executor().spawn(async move { f(&api) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |view, cx| {
                view.busy = view.busy.saturating_sub(1);
                if result.is_err() {
                    // Nothing will change: let any steam clear now.
                    view.steam.done_waiting();
                } else {
                    // The engine may report the new song a moment later;
                    // hold the steam a little longer for it.
                    view.steam.wait_at_most(1.5);
                }
                view.error = result.err().map(|e| e.to_string());
                view.refresh_playback(cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Runs a playback command, then refreshes the player bar.
    pub(super) fn command(
        &mut self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&Api) -> ApiResult<()>,
    ) {
        let Some(api) = self.api() else { return };
        self.error = f(api).err().map(|e| e.to_string());
        self.refresh_playback(cx);
        cx.notify();
    }
}

impl Render for RootView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        self.animate(window, cx);
        self.compact = window.viewport_size().width < px(980.);
        self.scale = window.scale_factor();
        let root = div()
            .id("root")
            .track_focus(&self.root_focus)
            .key_context("Player")
            .on_key_down(cx.listener(|view, event: &KeyDownEvent, window, cx| {
                view.on_shortcut(event, window, cx);
            }))
            // Clicking outside a text field takes focus back for shortcuts
            // (text fields take it again on click).
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|view, _, window, cx| view.root_focus.focus(window, cx)),
            )
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.text)
            .text_sm()
            .child(foundry::backdrop(&theme, &self.motion))
            .child(titlebar::render(&theme, window, cx));

        match &self.phase {
            Phase::Connecting => root.child(status::connecting(&theme)),
            Phase::Failed(message) => root.child(status::failed(message, &theme)),
            Phase::NeedsPremium(account_type) => {
                let account_type = account_type.clone();
                root.child(status::needs_premium(
                    &account_type,
                    &theme,
                    &self.motion,
                    cx,
                ))
            }
            Phase::Ready(_) => {
                let (dx, dy) = self.motion.offset;
                let ride = self.belt.frame();
                let main = div()
                    .flex_1()
                    .min_w_0()
                    .relative()
                    .flex()
                    .p_1()
                    .overflow_hidden()
                    .child(foundry::plate(
                        &theme,
                        self.motion.parts[foundry::part::MAIN],
                    ))
                    .child(belt::treads(ride, &theme))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .flex()
                            .relative()
                            .left(px(ride.dx))
                            .top(px(ride.dy))
                            .opacity(ride.opacity)
                            .child(match &self.panel {
                                MainPanel::Home => {
                                    home::render(self, &theme, window, cx).into_any_element()
                                }
                                MainPanel::Playlist => {
                                    track_list::render(self, &theme, window, cx).into_any_element()
                                }
                                MainPanel::Search(results) => {
                                    search::results(self, results, &theme, window, cx)
                                        .into_any_element()
                                }
                                MainPanel::Queue => {
                                    queue::render(self, &theme, cx).into_any_element()
                                }
                                MainPanel::Album(page) => {
                                    browse::album(self, page, &theme, cx).into_any_element()
                                }
                                MainPanel::Artist(page) => {
                                    browse::artist(self, page, &theme, cx).into_any_element()
                                }
                            }),
                    );
                // Gutters leave room for the pipes on the right and bottom.
                let content = div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .left(px(dx))
                    .top(px(dy))
                    .flex()
                    .flex_col()
                    .gap_2()
                    .pt_2()
                    .pl_2()
                    .pr(px(18.))
                    .pb(px(18.))
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_h_0()
                            .gap_2()
                            .child(sidebar::render(self, &theme, cx))
                            .child(main),
                    )
                    .child(now_playing::render(
                        self,
                        !(matches!(self.panel, MainPanel::Home) && self.playback.current.is_some()),
                        &theme,
                        cx,
                    ));
                root.child(content)
                    .children(library::song_menu(self, &theme, cx))
                    .children(shortcuts::overlay(self, &theme, cx))
                    .children(self.steam.overlay())
            }
        }
    }
}
