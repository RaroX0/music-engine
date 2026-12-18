//! The app: window layout, state, and the event loop that ties taps, the
//! background lanes and the animation clock together.

mod home;
mod layers;
mod motion;
mod sync;
mod taps;

use std::path::PathBuf;
use std::time::Instant;

use makepad_widgets::*;
use rusty_models::{Playlist, Track, TrackId};

use crate::feed::Thumbs;
use crate::model::{ListData, Model, Screen, Target};
use crate::worker::{Load, Reply, Workers};

live_design! {
    use link::widgets::*;
    use link::theme::*;
    use link::shaders::*;
    use crate::ui::theme::*;
    use crate::ui::parts::*;
    use crate::ui::pages::*;
    use crate::ui::overlays::*;

    App = {{App}} {
        ui: <Root> {
            <Window> {
                window: {inner_size: vec2(412, 900), position: vec2(0, 0), title: "Music Engine"},
                pass: {clear_color: (BG)}
                show_bg: true,
                draw_bg: {color: (BG)}
                body = {
                    flow: Overlay,
                    backdrop = <Backdrop> {}
                    main = <View> {
                        width: Fill, height: Fill,
                        flow: Down,
                        <View> {
                            width: Fill, height: Fill,
                            flow: Overlay,
                            home = <HomePage> {}
                            search = <SearchPage> {visible: false}
                            library = <LibraryPage> {visible: false}
                            list = <ListPage> {visible: false}
                            queue = <QueuePage> {visible: false}
                        }
                        mini = <MiniPlayer> {visible: false}
                        pipe = <Pipe> {margin: {top: -24}}
                        nav = <NavBar> {}
                    }
                    sheet = <Sheet> {visible: false}
                    picker = <Picker> {visible: false}
                    dialog = <Dialog> {visible: false}
                    setup = <Setup> {}
                    toast = <Toast> {visible: false}
                    steam = <Steam> {}
                }
            }
        }
    }
}

app_main!(App);

/// A choice offered in the bottom sheet.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Choice {
    PlayNext,
    AddToQueue,
    Like,
    AddToPlaylist,
    RemoveFromPlaylist,
    RemoveFromQueue(usize),
    GoToAlbum,
    GoToArtist,
    Pin,
    Rename,
    Delete,
    NewPlaylist,
    Refresh,
    SignOut,
}

/// What the dialog is asking.
#[derive(Clone, Debug)]
pub(crate) enum Asking {
    NewPlaylist,
    Rename(Playlist),
    Delete(Playlist),
    SignOut,
}

/// The steam that covers the window while the song changes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum SteamPhase {
    #[default]
    Clear,
    Rising,
    Covering,
    Thinning,
}

/// Tap targets for the rows of each list, in row order.
#[derive(Default)]
pub(crate) struct Targets {
    library: Vec<Target>,
    list: Vec<Target>,
    queue: Vec<Target>,
    search: Vec<Target>,
    picker: Vec<Playlist>,
}

#[derive(Live, LiveHook)]
pub struct App {
    #[live]
    ui: WidgetRef,
    #[rust]
    workers: Option<Workers>,
    #[rust]
    model: Model,
    #[rust]
    nav: Vec<Screen>,
    #[rust]
    targets: Targets,
    #[rust]
    connected: bool,
    #[rust]
    data_dir: PathBuf,

    // Bottom sheet, dialog and playlist picker.
    #[rust]
    choices: Vec<Choice>,
    #[rust]
    sheet_track: Option<Track>,
    #[rust]
    sheet_playlist: Option<Playlist>,
    #[rust]
    asking: Option<Asking>,
    /// Fires once the dialog is drawn, to put the cursor in its field.
    #[rust]
    focus_timer: Timer,
    #[rust]
    picking: Vec<TrackId>,
    /// Which list the list screen is waiting for or showing, e.g.
    /// `playlist:<id>`. Replies for anything else are ignored.
    #[rust]
    list_key: String,

    // What the home screen shows. It trails `model.playback` while the steam
    // covers a song change.
    #[rust]
    shown: Option<Track>,
    #[rust]
    cover_shown: Option<String>,
    /// When the playback position was last reported, to extrapolate from.
    #[rust]
    synced: Option<Instant>,
    /// The play state shown right after a tap, until the engine confirms.
    #[rust]
    tapped_playing: Option<(bool, Instant)>,
    #[rust]
    scrubbing: Option<f32>,
    #[rust]
    dialing: Option<f32>,
    #[rust]
    last_second: u64,

    // Motion.
    #[rust]
    frame: NextFrame,
    #[rust]
    animating: bool,
    #[rust]
    last_frame: Option<f64>,
    #[rust]
    clock: f64,
    #[rust]
    spin: f64,
    #[rust]
    speed: f64,
    #[rust]
    valve: f64,
    #[rust]
    valve_kick: f64,
    #[rust]
    steam: SteamPhase,
    #[rust]
    steam_amount: f64,
    #[rust]
    steam_held: f64,
    /// A tap asked for another song; hold the steam until it arrives.
    #[rust]
    expecting: bool,

    #[rust]
    toast_timer: Timer,
    #[rust]
    search_timer: Timer,
    #[rust]
    width: f64,
}

impl LiveRegister for App {
    fn live_register(cx: &mut Cx) {
        makepad_widgets::live_design(cx);
        crate::ui::theme::live_design(cx);
        crate::ui::parts::live_design(cx);
        crate::ui::controls::live_design(cx);
        crate::drag::live_design(cx);
        crate::feed::live_design(cx);
        crate::ui::pages::live_design(cx);
        crate::ui::overlays::live_design(cx);
    }
}

impl App {
    fn send(&self, job: Load) {
        if let Some(workers) = &self.workers {
            workers.load(job);
        }
    }

    fn startup(&mut self, cx: &mut Cx) {
        cx.set_global(Thumbs::default());
        self.nav = vec![Screen::Home];
        self.width = 412.0;
        self.data_dir = data_dir(cx);
        if let Err(e) = std::fs::create_dir_all(&self.data_dir) {
            ::log::warn!("couldn't create {}: {e}", self.data_dir.display());
        }
        self.workers = Some(Workers::start());

        let client_id = std::fs::read_to_string(self.data_dir.join(CLIENT_ID_FILE))
            .ok()
            .map(|id| id.trim().to_owned())
            .filter(|id| !id.is_empty())
            .or_else(|| option_env!("MUSIC_ENGINE_CLIENT_ID").map(str::to_owned))
            .unwrap_or_default();
        self.ui
            .text_input(id!(setup.client_id))
            .set_text(cx, &client_id);

        if std::env::args().any(|arg| arg == "--demo") {
            self.send(Load::Demo);
        } else if !client_id.is_empty() && rusty_api::Api::has_remote_sign_in(&self.data_dir) {
            self.begin_sign_in(cx, client_id);
        }
        self.show_screen(cx);
    }

    /// Starts signing in with `client_id` and remembers it for next time.
    fn begin_sign_in(&mut self, cx: &mut Cx, client_id: String) {
        if let Err(e) = std::fs::write(self.data_dir.join(CLIENT_ID_FILE), &client_id) {
            ::log::warn!("couldn't save the Client ID: {e}");
        }
        self.ui.label(id!(setup.status)).set_text(cx, "Signing in…");
        self.send(Load::Connect {
            client_id,
            data_dir: self.data_dir.clone(),
        });
    }

    fn on_reply(&mut self, cx: &mut Cx, reply: &Reply) {
        match reply {
            Reply::OpenUrl(url) => {
                self.ui.label(id!(setup.status)).set_text(
                    cx,
                    "Finish signing in on Spotify's page in your browser, then come back here.",
                );
                if let Err(e) = robius_open::Uri::new(url).open() {
                    self.ui.label(id!(setup.status)).set_text(
                        cx,
                        &format!("Couldn't open the browser for Spotify's sign-in page ({e:?})."),
                    );
                }
            }
            Reply::Connected { account, demo } => {
                self.connected = true;
                self.model.demo = *demo;
                self.model.account = account.clone();
                self.ui.view(id!(setup)).set_visible(cx, false);
                self.ui.label(id!(setup.status)).set_text(cx, "");
                let who = if *demo {
                    "Sample music".to_owned()
                } else {
                    account.clone()
                };
                self.ui.label(id!(home.account)).set_text(cx, &who);
                self.ui.label(id!(library.account)).set_text(cx, &who);
                self.ui.redraw(cx);
            }
            Reply::ConnectFailed(message) => {
                self.ui.label(id!(setup.status)).set_text(cx, message);
            }
            Reply::SignedOut => {
                self.connected = false;
                self.model = Model::default();
                self.shown = None;
                self.cover_shown = None;
                self.nav = vec![Screen::Home];
                self.ui.view(id!(setup)).set_visible(cx, true);
                self.sync_everything(cx);
                self.show_screen(cx);
            }
            Reply::Library {
                playlists,
                pinned,
                liked,
            } => {
                self.model.playlists = playlists.clone();
                self.model.pinned = pinned.clone();
                self.model.liked = liked.clone();
                self.sync_library(cx);
                self.sync_playing(cx);
                self.sync_list_heading(cx);
            }
            Reply::Playlist(view) => {
                if self.list_key == format!("playlist:{}", view.playlist.id) {
                    self.model.list = Some(ListData::Playlist(view.clone()));
                    self.sync_list(cx, false);
                }
            }
            Reply::Album(details) => {
                if self.list_key == format!("album:{}", details.album.id) {
                    self.model.list = Some(ListData::Album(details.clone()));
                    self.sync_list(cx, false);
                }
            }
            Reply::Artist(details) => {
                // Also asked for quietly, to fill the "more by" strip.
                let for_strip = self
                    .shown
                    .as_ref()
                    .and_then(|t| t.artists.first())
                    .is_some_and(|a| a.id == details.artist.id);
                if for_strip {
                    self.model.more_by = Some(details.clone());
                    self.sync_more_by(cx);
                }
                if self.list_key == format!("artist:{}", details.artist.id) {
                    self.model.list = Some(ListData::Artist(details.clone()));
                    self.sync_list(cx, false);
                }
            }
            Reply::ListFailed(message) => {
                if matches!(self.model.list, Some(ListData::Loading)) {
                    self.model.list = Some(ListData::Failed(message.clone()));
                    self.sync_list(cx, false);
                }
            }
            Reply::Search { query, tracks } => {
                if *query == self.model.query {
                    self.model.results = tracks.clone();
                    self.model.search_note = tracks
                        .is_empty()
                        .then(|| format!("Nothing found for “{query}”."));
                    self.sync_search(cx, true);
                }
            }
            Reply::SearchFailed { query, message } => {
                if *query == self.model.query {
                    self.model.results.clear();
                    self.model.search_note = Some(message.clone());
                    self.sync_search(cx, true);
                }
            }
            Reply::Playback { state, queue } => {
                self.model.playback = (**state).clone();
                self.model.queue = queue.clone();
                self.synced = Some(Instant::now());
                self.on_playback(cx);
            }
            Reply::Liked(liked) => {
                self.model.liked = liked.clone();
                self.sync_playing(cx);
                self.sync_library(cx);
            }
            Reply::Deleted(id) => {
                if self.model.open_playlist().is_some_and(|p| &p.id == id) {
                    self.go_back(cx);
                }
            }
            Reply::Error(message) | Reply::Info(message) => self.toast(cx, message),
            Reply::Art {
                url,
                big,
                width,
                height,
                rgba,
            } => self.on_art(cx, url, *big, *width, *height, rgba),
        }
    }
}

const CLIENT_ID_FILE: &str = "client-id.txt";

/// Where the sign-in and pins are kept: the app's private files folder on
/// Android, the user's data folder elsewhere.
fn data_dir(cx: &Cx) -> PathBuf {
    if let Some(cache) = cx.os_type().get_cache_dir() {
        // Android only reports the cache folder; "files" sits beside it and,
        // unlike the cache, isn't cleared by the system.
        let cache = PathBuf::from(cache);
        return cache.parent().map(|app| app.join("files")).unwrap_or(cache);
    }
    dirs::data_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("music-engine-mobile")
}

impl AppMain for App {
    fn handle_event(&mut self, cx: &mut Cx, event: &Event) {
        match event {
            Event::Startup => self.startup(cx),
            Event::WindowGeomChange(change) => {
                self.width = change.new_geom.inner_size.x;
                self.sync_widths(cx);
            }
            Event::BackPressed { handled } if !handled.get() => {
                if self.go_back(cx) {
                    handled.set(true);
                }
            }
            Event::KeyDown(key) if key.key_code == KeyCode::Escape => {
                self.go_back(cx);
            }
            Event::Actions(actions) => {
                for action in actions {
                    if let Some(reply) = action.downcast_ref::<Reply>() {
                        self.on_reply(cx, reply);
                    }
                }
                self.on_taps(cx, actions);
            }
            _ => {}
        }
        if self.frame.is_event(event).is_some()
            && let Event::NextFrame(frame) = event
        {
            self.on_frame(cx, frame.time);
        }
        if self.toast_timer.is_event(event).is_some() {
            self.ui.view(id!(toast)).set_visible(cx, false);
            self.ui.redraw(cx);
        }
        if self.focus_timer.is_event(event).is_some() {
            let input = self.ui.text_input(id!(dialog.input));
            cx.set_key_focus(input.area());
            input.redraw(cx);
        }
        if self.search_timer.is_event(event).is_some() {
            self.run_search(cx);
        }
        self.ui.handle_event(cx, event, &mut Scope::empty());
        self.fetch_wanted_art(cx);
    }
}
