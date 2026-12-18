//! Background threads. Every call into the API (and so to Spotify) runs
//! here, never on the UI thread, and answers by posting a [`Reply`] action.
//!
//! Three lanes so nothing waits behind something slow: playback commands,
//! library loading, and cover art.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use makepad_widgets::Cx;
use rusty_api::{Api, ApiResult, PlaylistView, QueueSnapshot};
use rusty_models::{
    AlbumDetails, AlbumId, ArtistDetails, ArtistId, PlaybackContext, PlaybackState, Playlist,
    PlaylistId, Track, TrackId,
};

/// How often the playback lane reports the state while idle.
const TICK: Duration = Duration::from_millis(1000);
/// Edge of a list thumbnail, in pixels.
const THUMB: u32 = 112;
/// Longest edge kept for the big cover.
const COVER: u32 = 480;
/// Downloaded covers remembered by the art lane.
const ART_CACHE: usize = 120;

/// A playback command.
#[derive(Debug)]
pub enum Play {
    Toggle,
    Next,
    Previous,
    Seek(f32),
    Volume(f32),
    Shuffle,
    Repeat,
    Autoplay,
    /// Plays a playlist from `index`, or from the top when `None`.
    Playlist(PlaylistId, Option<usize>),
    /// Plays a list from `index`, remembering where it came from.
    Tracks(Vec<Track>, usize, PlaybackContext),
    QueueFirst(Vec<TrackId>),
    AddToQueue(Vec<TrackId>),
    RemoveQueued(usize),
    ClearQueue,
    SkipQueued(usize),
    SkipUpcoming(usize),
    Like(TrackId),
}

/// A library request.
#[derive(Debug)]
pub enum Load {
    /// Signs in. The browser is asked for through [`Reply::OpenUrl`].
    Connect {
        client_id: String,
        data_dir: PathBuf,
    },
    /// Starts with made-up music instead of an account.
    Demo,
    Playlist(PlaylistId),
    Album(AlbumId),
    Artist(ArtistId),
    Search(String),
    TogglePin(PlaylistId),
    Create(String),
    Rename(PlaylistId, String),
    Delete(PlaylistId),
    AddTo(PlaylistId, Vec<TrackId>),
    RemoveFrom(PlaylistId, Vec<TrackId>),
    /// Re-reads playlists and Liked Songs from Spotify.
    Refresh,
    /// Forgets the account on this device.
    SignOut(PathBuf),
}

/// What a lane reports back to the UI thread.
#[derive(Debug, Clone)]
pub enum Reply {
    /// Open this address in the browser (Spotify's sign-in page).
    OpenUrl(String),
    Connected {
        account: String,
        demo: bool,
    },
    ConnectFailed(String),
    SignedOut,
    Library {
        playlists: Vec<Playlist>,
        pinned: Vec<PlaylistId>,
        liked: HashSet<TrackId>,
    },
    Playlist(PlaylistView),
    Album(AlbumDetails),
    Artist(ArtistDetails),
    /// Opening a list failed; the list screen shows the message.
    ListFailed(String),
    Search {
        query: String,
        tracks: Vec<Track>,
    },
    SearchFailed {
        query: String,
        message: String,
    },
    Playback {
        state: Box<PlaybackState>,
        queue: QueueSnapshot,
    },
    Liked(HashSet<TrackId>),
    /// A playlist was removed; leave its screen.
    Deleted(PlaylistId),
    Error(String),
    Info(String),
    /// Decoded cover art, RGBA.
    Art {
        url: String,
        big: bool,
        width: usize,
        height: usize,
        rgba: Arc<Vec<u8>>,
    },
}

type SharedApi = Arc<RwLock<Option<Api>>>;

/// Handles to the three lanes.
pub struct Workers {
    play: Sender<Play>,
    load: Sender<Load>,
    art: Sender<(String, bool)>,
}

impl Workers {
    /// Starts the lanes. They stop when this is dropped.
    pub fn start() -> Self {
        let api: SharedApi = Arc::new(RwLock::new(None));
        let (play, play_rx) = channel();
        let (load, load_rx) = channel();
        let (art, art_rx) = channel::<(String, bool)>();
        let art_rx = Arc::new(Mutex::new(art_rx));

        spawn("me-play", {
            let api = api.clone();
            move || play_lane(&api, &play_rx)
        });
        spawn("me-load", move || load_lane(&api, &load_rx));
        for name in ["me-art-1", "me-art-2"] {
            let art_rx = art_rx.clone();
            spawn(name, move || art_lane(&art_rx));
        }
        Self { play, load, art }
    }

    /// Queues a playback command.
    pub fn play(&self, job: Play) {
        let _ = self.play.send(job);
    }

    /// Queues a library request.
    pub fn load(&self, job: Load) {
        let _ = self.load.send(job);
    }

    /// Asks for a cover: a list thumbnail, or the big one when `big`.
    pub fn art(&self, url: String, big: bool) {
        let _ = self.art.send((url, big));
    }
}

fn spawn(name: &str, work: impl FnOnce() + Send + 'static) {
    if let Err(e) = std::thread::Builder::new().name(name.into()).spawn(work) {
        log::error!("couldn't start {name}: {e}");
    }
}

fn current(api: &SharedApi) -> Option<Api> {
    api.read().ok().and_then(|slot| slot.clone())
}

fn post_playback(api: &Api) {
    if let (Ok(state), Ok(queue)) = (api.playback_state(), api.queue()) {
        Cx::post_action(Reply::Playback {
            state: Box::new(state),
            queue,
        });
    }
}

fn play_lane(api: &SharedApi, jobs: &Receiver<Play>) {
    loop {
        let job = match jobs.recv_timeout(TICK) {
            Ok(job) => Some(job),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let Some(api) = current(api) else { continue };
        if let Some(job) = job {
            let liking = matches!(job, Play::Like(_));
            if let Err(e) = run_play(&api, job) {
                Cx::post_action(Reply::Error(e.to_string()));
            }
            if liking && let Ok(liked) = api.liked_ids() {
                Cx::post_action(Reply::Liked(liked));
            }
        }
        post_playback(&api);
    }
}

fn run_play(api: &Api, job: Play) -> ApiResult<()> {
    match job {
        Play::Toggle => api.toggle_play(),
        Play::Next => api.next(),
        Play::Previous => api.previous(),
        Play::Seek(fraction) => api.seek(fraction),
        Play::Volume(volume) => api.set_volume(volume),
        Play::Shuffle => api.toggle_shuffle(),
        Play::Repeat => api.cycle_repeat(),
        Play::Autoplay => api.toggle_autoplay(),
        Play::Playlist(id, Some(index)) => api.play_playlist(&id, index),
        Play::Playlist(id, None) => api.play_playlist_from_start(&id),
        Play::Tracks(tracks, index, context) => api.play_in_context(tracks, index, context),
        Play::QueueFirst(ids) => api.play_next(&ids),
        Play::AddToQueue(ids) => api.add_to_queue(&ids),
        Play::RemoveQueued(index) => api.remove_from_queue(index),
        Play::ClearQueue => api.clear_queue(),
        Play::SkipQueued(index) => api.skip_to_queued(index),
        Play::SkipUpcoming(index) => api.skip_to_upcoming(index),
        Play::Like(id) => api.toggle_like(&id).map(|_| ()),
    }
}

fn load_lane(shared: &SharedApi, jobs: &Receiver<Load>) {
    while let Ok(job) = jobs.recv() {
        match job {
            Load::Connect {
                client_id,
                data_dir,
            } => {
                let open = |url: &str| Cx::post_action(Reply::OpenUrl(url.to_owned()));
                match Api::connect_remote(&client_id, &data_dir, &open) {
                    Ok(api) => adopt(shared, api, false),
                    Err(e) => Cx::post_action(Reply::ConnectFailed(e.to_string())),
                }
            }
            Load::Demo => adopt(shared, Api::wireframe(), true),
            Load::SignOut(data_dir) => {
                if let Some(api) = current(shared) {
                    // Stop the music that this app started.
                    if api.playback_state().is_ok_and(|s| s.is_playing) {
                        let _ = api.toggle_play();
                    }
                }
                if let Ok(mut slot) = shared.write() {
                    *slot = None;
                }
                Api::forget_remote_sign_in(&data_dir);
                Cx::post_action(Reply::SignedOut);
            }
            job => {
                let Some(api) = current(shared) else { continue };
                run_load(&api, job);
            }
        }
    }
}

fn adopt(shared: &SharedApi, api: Api, demo: bool) {
    let account = api.account().unwrap_or_default();
    if let Ok(mut slot) = shared.write() {
        *slot = Some(api.clone());
    }
    Cx::post_action(Reply::Connected { account, demo });
    post_library(&api);
    post_playback(&api);
}

fn post_library(api: &Api) {
    let library = api.playlists().and_then(|playlists| {
        Ok(Reply::Library {
            playlists,
            pinned: api.pinned()?,
            // Liked Songs failing shouldn't hide the playlists.
            liked: api.liked_ids().unwrap_or_default(),
        })
    });
    Cx::post_action(library.unwrap_or_else(|e| Reply::Error(e.to_string())));
}

fn run_load(api: &Api, job: Load) {
    let failed = |e: rusty_api::ApiError| Cx::post_action(Reply::Error(e.to_string()));
    match job {
        Load::Connect { .. } | Load::Demo | Load::SignOut(_) => {}
        Load::Refresh => {
            api.refresh_library();
            post_library(api);
        }
        Load::Playlist(id) => Cx::post_action(match api.playlist(&id) {
            Ok(view) => Reply::Playlist(view),
            Err(e) => Reply::ListFailed(e.to_string()),
        }),
        Load::Album(id) => Cx::post_action(match api.album(&id) {
            Ok(album) => Reply::Album(album),
            Err(e) => Reply::ListFailed(e.to_string()),
        }),
        Load::Artist(id) => Cx::post_action(match api.artist(&id) {
            Ok(artist) => Reply::Artist(artist),
            Err(e) => Reply::ListFailed(e.to_string()),
        }),
        Load::Search(query) => Cx::post_action(match api.search(&query) {
            Ok(tracks) => Reply::Search { query, tracks },
            Err(e) => Reply::SearchFailed {
                query,
                message: e.to_string(),
            },
        }),
        Load::TogglePin(id) => match api.toggle_pin(&id) {
            Ok(()) => post_library(api),
            Err(e) => failed(e),
        },
        Load::Create(name) => match api.create_playlist(&name) {
            Ok(playlist) => {
                Cx::post_action(Reply::Info(format!("Created “{}”", playlist.name)));
                post_library(api);
            }
            Err(e) => failed(e),
        },
        Load::Rename(id, name) => match api.rename_playlist(&id, &name) {
            Ok(()) => {
                post_library(api);
                if let Ok(view) = api.playlist(&id) {
                    Cx::post_action(Reply::Playlist(view));
                }
            }
            Err(e) => failed(e),
        },
        Load::Delete(id) => match api.remove_playlist(&id) {
            Ok(()) => {
                Cx::post_action(Reply::Deleted(id));
                post_library(api);
            }
            Err(e) => failed(e),
        },
        Load::AddTo(id, tracks) => match api.add_to_playlist(&id, &tracks) {
            Ok(0) => Cx::post_action(Reply::Info("Already in that playlist".into())),
            Ok(added) => {
                let songs = if added == 1 { "song" } else { "songs" };
                Cx::post_action(Reply::Info(format!("Added {added} {songs}")));
            }
            Err(e) => failed(e),
        },
        Load::RemoveFrom(id, tracks) => match api.remove_from_playlist(&id, &tracks) {
            Ok(()) => {
                if let Ok(view) = api.playlist(&id) {
                    Cx::post_action(Reply::Playlist(view));
                }
            }
            Err(e) => failed(e),
        },
    }
}

fn art_lane(jobs: &Arc<Mutex<Receiver<(String, bool)>>>) {
    let http = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .ok();
    // Downloaded files, so the thumbnail and the big cover share one fetch.
    let mut files: HashMap<String, Arc<Vec<u8>>> = HashMap::new();
    loop {
        // Hold the lock only while waiting, so both art threads take turns.
        let job = match jobs.lock() {
            Ok(jobs) => jobs.recv(),
            Err(_) => return,
        };
        let Ok((url, big)) = job else { return };
        let edge = if big { COVER } else { THUMB };
        let picture = match url.strip_prefix("demo:") {
            Some(seed) => Some(crate::demo_art::paint(seed, if big { 300 } else { THUMB })),
            None => {
                let bytes = match files.get(&url) {
                    Some(bytes) => Some(bytes.clone()),
                    None => http.as_ref().and_then(|http| download(http, &url)),
                };
                bytes.and_then(|bytes| {
                    if files.len() >= ART_CACHE {
                        files.clear();
                    }
                    files.insert(url.clone(), bytes.clone());
                    image::load_from_memory(&bytes).ok()
                })
            }
        };
        let Some(picture) = picture else { continue };
        let picture = if picture.width() > edge || picture.height() > edge {
            picture.thumbnail(edge, edge)
        } else {
            picture
        };
        let rgba = picture.to_rgba8();
        Cx::post_action(Reply::Art {
            url,
            big,
            width: rgba.width() as usize,
            height: rgba.height() as usize,
            rgba: Arc::new(rgba.into_raw()),
        });
    }
}

fn download(http: &reqwest::blocking::Client, url: &str) -> Option<Arc<Vec<u8>>> {
    let response = http.get(url).send().ok()?.error_for_status().ok()?;
    Some(Arc::new(response.bytes().ok()?.to_vec()))
}
