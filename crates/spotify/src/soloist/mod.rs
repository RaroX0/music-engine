//! Spotify Soloist (Spotify's official headless player) behind the
//! [`Player`] trait.
//!
//! We start `soloist.exe` as a child process with its local WebSocket API
//! enabled, send it JSON commands and translate its events into
//! [`PlayerEvent`]s. Soloist plays the audio; our services still own the queue.

mod lifetime;
mod protocol;

use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use futures_util::{SinkExt, StreamExt};
use rusty_models::Track;
use rusty_services::{Player, PlayerError, PlayerEvent, PlayerEventHandler};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;

use self::lifetime::Lifetime;
use self::protocol::{Command as WsCommand, Event, Item, Status};
use crate::{SpotifyError, SpotifySession};

/// Shown until Soloist has a linked Spotify account.
const PAIRING_NOTICE: &str = "Link the player once: open Spotify on your phone or PC, tap the \
     devices icon and pick \"Spotify Rusty\". After that it connects on its own.";

/// How to start Soloist.
#[derive(Debug, Clone)]
pub struct SoloistConfig {
    /// Path to `soloist.exe`.
    pub executable: PathBuf,
    /// Soloist API key from developer.spotify.com.
    pub api_key: String,
    /// Where Soloist keeps its device identity and linked session.
    pub data_dir: PathBuf,
    /// Name shown in Spotify's device picker.
    pub device_name: String,
    /// When set, Soloist runs verbose and writes its output here (for
    /// diagnosing playback). Off by default.
    pub log_file: Option<PathBuf>,
}

type SharedHandler = Arc<Mutex<Option<PlayerEventHandler>>>;

/// Tracks what we asked Soloist to play, to tell "track ended" apart from
/// transitions we caused ourselves.
#[derive(Default)]
struct Tracking {
    loaded_uri: Option<String>,
    started: bool,
}

/// Plays audio by remote-controlling a Soloist child process.
pub struct SoloistPlayer {
    commands: mpsc::UnboundedSender<WsCommand>,
    child: Mutex<Child>,
    /// Ends Soloist with the app even if `Drop` never runs.
    _lifetime: Option<Lifetime>,
    tracking: Arc<Mutex<Tracking>>,
    handler: SharedHandler,
}

impl SoloistPlayer {
    /// Starts Soloist and connects to its WebSocket API. Blocks briefly while
    /// Soloist starts, so call it off the UI thread.
    pub fn start(spotify: &SpotifySession, config: &SoloistConfig) -> Result<Self, SpotifyError> {
        if !config.executable.is_file() {
            return Err(SpotifyError::Audio(format!(
                "Spotify Soloist not found at {}",
                config.executable.display()
            )));
        }
        if config.api_key.trim().is_empty() {
            return Err(SpotifyError::Audio(
                "SOLOIST_API_KEY is not set (add it to .env)".into(),
            ));
        }
        std::fs::create_dir_all(&config.data_dir)
            .map_err(|e| SpotifyError::Setup(e.to_string()))?;
        lifetime::stop_leftover(&config.data_dir);

        let port = free_port()?;
        let mut command = Command::new(&config.executable);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NO_WINDOW: don't flash a console window.
            command.creation_flags(0x0800_0000);
        }
        command
            .arg("--device-name")
            .arg(&config.device_name)
            .arg("--data-dir")
            .arg(&config.data_dir)
            .arg("--ws")
            .arg(format!("127.0.0.1:{port}"))
            // Soloist only accepts the key as a flag.
            .arg("--api-key")
            .arg(&config.api_key)
            .stdin(Stdio::null());
        match &config.log_file {
            Some(path) => {
                let log = std::fs::File::create(path)
                    .map_err(|e| SpotifyError::Setup(format!("Soloist log file: {e}")))?;
                let log_err = log
                    .try_clone()
                    .map_err(|e| SpotifyError::Setup(e.to_string()))?;
                command.arg("--verbose").stdout(log).stderr(log_err);
            }
            None => {
                command.stdout(Stdio::null()).stderr(Stdio::null());
            }
        }
        let child = command
            .spawn()
            .map_err(|e| SpotifyError::Audio(format!("couldn't start Soloist: {e}")))?;
        let lifetime = Lifetime::bind(&child);

        let socket = spotify.runtime.block_on(connect_with_retry(port))?;
        let (commands, rx) = mpsc::unbounded_channel();
        let handler: SharedHandler = Arc::new(Mutex::new(None));
        let tracking = Arc::new(Mutex::new(Tracking::default()));
        spotify.runtime.spawn(pump(
            socket,
            rx,
            commands.clone(),
            handler.clone(),
            tracking.clone(),
        ));

        let player = Self {
            commands,
            child: Mutex::new(child),
            _lifetime: lifetime,
            tracking,
            handler,
        };
        player
            .send(WsCommand::GetState)
            .map_err(|e| SpotifyError::Audio(e.to_string()))?;
        Ok(player)
    }

    fn send(&self, command: WsCommand) -> Result<(), PlayerError> {
        self.commands
            .send(command)
            .map_err(|_| PlayerError("Soloist connection closed".into()))
    }
}

impl Drop for SoloistPlayer {
    fn drop(&mut self) {
        if let Ok(child) = self.child.get_mut() {
            let _ = child.kill();
        }
    }
}

impl Player for SoloistPlayer {
    fn load(&self, track: &Track) -> Result<(), PlayerError> {
        let uri = format!("spotify:track:{}", track.id);
        if let Ok(mut tracking) = self.tracking.lock() {
            tracking.loaded_uri = Some(uri.clone());
            tracking.started = false;
        }
        self.send(WsCommand::Activate)?;
        self.send(WsCommand::Play { uri: Some(uri) })
    }

    fn play(&self) -> Result<(), PlayerError> {
        self.send(WsCommand::Play { uri: None })
    }

    fn pause(&self) -> Result<(), PlayerError> {
        self.send(WsCommand::Pause)
    }

    fn skip_next(&self) -> Result<(), PlayerError> {
        self.send(WsCommand::SkipNext)
    }

    fn seek(&self, position: Duration) -> Result<(), PlayerError> {
        let position_ms = u64::try_from(position.as_millis()).unwrap_or(u64::MAX);
        self.send(WsCommand::Seek { position_ms })
    }

    fn set_volume(&self, volume: f32) -> Result<(), PlayerError> {
        let volume = (volume.clamp(0.0, 1.0) * 100.0).round() as u8;
        self.send(WsCommand::SetVolume { volume })
    }

    fn set_event_handler(&self, handler: PlayerEventHandler) {
        if let Ok(mut slot) = self.handler.lock() {
            *slot = Some(handler);
        }
        // Ask for a fresh snapshot so the new handler sees the current state.
        let _ = self.send(WsCommand::GetState);
        let _ = self.send(WsCommand::GetQueue);
    }
}

fn free_port() -> Result<u16, SpotifyError> {
    let listener =
        TcpListener::bind("127.0.0.1:0").map_err(|e| SpotifyError::Setup(e.to_string()))?;
    listener
        .local_addr()
        .map(|addr| addr.port())
        .map_err(|e| SpotifyError::Setup(e.to_string()))
}

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn connect_with_retry(port: u16) -> Result<Socket, SpotifyError> {
    let url = format!("ws://127.0.0.1:{port}");
    let mut last_error = String::new();
    for _ in 0..50 {
        match tokio_tungstenite::connect_async(&url).await {
            Ok((socket, _)) => return Ok(socket),
            Err(e) => last_error = e.to_string(),
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    Err(SpotifyError::Audio(format!(
        "Soloist didn't open its control port: {last_error}"
    )))
}

/// Moves commands out and events in until the socket closes.
async fn pump(
    socket: Socket,
    mut commands: mpsc::UnboundedReceiver<WsCommand>,
    resend: mpsc::UnboundedSender<WsCommand>,
    handler: SharedHandler,
    tracking: Arc<Mutex<Tracking>>,
) {
    let (mut sink, mut stream) = socket.split();
    let emit = |event: PlayerEvent| {
        if let Ok(guard) = handler.lock()
            && let Some(handler) = guard.as_ref()
        {
            handler(event);
        }
    };

    loop {
        tokio::select! {
            Some(command) = commands.recv() => {
                let text = command.to_json();
                if sink.send(Message::text(text)).await.is_err() {
                    break;
                }
            }
            frame = stream.next() => {
                let Some(Ok(Message::Text(text))) = frame else {
                    if matches!(frame, None | Some(Err(_))) { break; }
                    continue;
                };
                match serde_json::from_str::<Event>(&text) {
                    Ok(event) => {
                        for out in translate(event, &tracking, &resend) {
                            emit(out);
                        }
                    }
                    Err(e) => log::debug!("ignoring Soloist message ({e}): {text}"),
                }
            }
        }
    }
    emit(PlayerEvent::Notice(Some(
        "Lost connection to Spotify Soloist. Restart the app.".into(),
    )));
}

fn translate(
    event: Event,
    tracking: &Mutex<Tracking>,
    resend: &mpsc::UnboundedSender<WsCommand>,
) -> Vec<PlayerEvent> {
    let Ok(mut tracking) = tracking.lock() else {
        return Vec::new();
    };
    match event {
        Event::AuthState { logged_in } => {
            if logged_in {
                let _ = resend.send(WsCommand::Activate);
                vec![PlayerEvent::Notice(None)]
            } else {
                vec![PlayerEvent::Notice(Some(PAIRING_NOTICE.into()))]
            }
        }
        Event::PlaybackState {
            status,
            position,
            item,
            volume,
        } => {
            let mut out = status_events(status, &mut tracking, position.map(|p| p.now()));
            out.extend(volume.map(volume_event));
            if let Some(item) = item {
                out.extend(track_change(&item, &mut tracking));
            }
            out
        }
        Event::PlaybackChanged { status } => status_events(status, &mut tracking, None),
        Event::VolumeChanged { volume } => vec![volume_event(volume)],
        Event::PositionSync { position } => {
            if position.speed > 0.0 {
                vec![PlayerEvent::Playing {
                    position: position.now(),
                }]
            } else {
                vec![PlayerEvent::Paused {
                    position: position.now(),
                }]
            }
        }
        Event::TrackChanged { item } => item
            .map(|item| track_change(&item, &mut tracking))
            .unwrap_or_default(),
        Event::QueueChanged { upcoming } => vec![PlayerEvent::Autoplay(
            upcoming
                .iter()
                .filter(|entry| entry.source == "autoplay")
                .filter_map(|entry| entry.item.as_ref()?.to_track())
                .collect(),
        )],
        Event::Error { message } => {
            if message.contains("authentication") {
                vec![PlayerEvent::Notice(Some(PAIRING_NOTICE.into()))]
            } else {
                log::warn!("Soloist error: {message}");
                Vec::new()
            }
        }
        Event::Other => Vec::new(),
    }
}

fn status_events(
    status: Status,
    tracking: &mut Tracking,
    position: Option<Duration>,
) -> Vec<PlayerEvent> {
    match status {
        Status::Playing => {
            tracking.started = tracking.loaded_uri.is_some();
            position
                .map(|position| vec![PlayerEvent::Playing { position }])
                .unwrap_or_default()
        }
        Status::Paused => position
            .map(|position| vec![PlayerEvent::Paused { position }])
            .unwrap_or_default(),
        Status::Idle if tracking.started => {
            // Our track ran out and Soloist has nothing else queued.
            tracking.started = false;
            vec![PlayerEvent::EndOfTrack]
        }
        Status::Idle | Status::Buffering | Status::Unknown => Vec::new(),
    }
}

fn track_change(item: &Item, tracking: &mut Tracking) -> Vec<PlayerEvent> {
    let Some(uri) = item.uri.as_deref() else {
        return Vec::new();
    };
    match &tracking.loaded_uri {
        // Soloist moved past the track we loaded on its own (Spotify's
        // autoplay, or a skip from the phone). Follow it; the queue decides
        // whether to play its own next song instead.
        Some(loaded) if loaded != uri && tracking.started => {
            tracking.loaded_uri = Some(uri.to_owned());
            match item.to_track() {
                Some(track) => vec![PlayerEvent::Moved(track)],
                None => {
                    tracking.started = false;
                    vec![PlayerEvent::EndOfTrack]
                }
            }
        }
        _ => Vec::new(),
    }
}

/// Converts a Soloist position anchor to "now".
pub(crate) fn extrapolate(position_ms: u64, timestamp_ms: u64, speed: f64) -> Duration {
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(timestamp_ms);
    let elapsed = now_ms.saturating_sub(timestamp_ms) as f64 * speed.max(0.0);
    Duration::from_millis(position_ms + elapsed as u64)
}

/// Soloist reports volume as a percentage.
fn volume_event(percent: f64) -> PlayerEvent {
    PlayerEvent::Volume(percent.round().clamp(0.0, 100.0) as u8)
}
