//! Internal API for Music Engine.
//!
//! [`Api`] is the only thing front ends (the GPUI app now, a Discord bot
//! later) talk to. It builds the object graph (repositories → services) and
//! exposes queries and commands in front-end friendly shapes.

mod error;

use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

use rusty_models::{
    AlbumDetails, AlbumId, ArtistDetails, ArtistId, PlaybackContext, PlaybackState, Playlist,
    PlaylistId, Track, TrackId,
};
use rusty_repositories::file::FilePins;
use rusty_repositories::memory::sample_catalog;
use rusty_services::{LibraryService, PlaybackService, Player, SilentPlayer};

pub use rusty_services::QueueSnapshot;
use rusty_spotify::{ConnectPlayer, RemoteCatalog, RemoteSignIn};
#[cfg(feature = "desktop")]
use rusty_spotify::{SoloistPlayer, SpotifyCatalog, SpotifySession, WebApi, WebState};

#[cfg(feature = "desktop")]
pub use rusty_spotify::SoloistConfig;
pub use rusty_spotify::WEB_API_REDIRECT_URI;

pub use error::{ApiError, ApiResult};

/// A playlist and its tracks, ready to display.
#[derive(Debug, Clone)]
pub struct PlaylistView {
    /// The playlist itself.
    pub playlist: Playlist,
    /// Its tracks in order.
    pub tracks: Vec<Track>,
}

/// Facade over every service. Cheap to clone and safe to share across threads.
#[derive(Clone)]
pub struct Api {
    library: Arc<LibraryService>,
    playback: Arc<PlaybackService>,
    account: Option<String>,
    #[cfg(feature = "desktop")]
    catalog: Option<Arc<SpotifyCatalog>>,
    remote: Option<Arc<RemoteCatalog>>,
}

impl Api {
    /// Builds an API backed by sample data and a silent player. Used by the
    /// wireframe until Spotify sign-in and librespot are wired in.
    pub fn wireframe() -> Self {
        let catalog = Arc::new(sample_catalog());
        Self::from_parts(
            catalog.clone(),
            catalog.clone(),
            catalog.clone(),
            catalog.clone(),
            catalog,
            Arc::new(SilentPlayer),
        )
    }

    /// Signs in over the Spotify Web API alone (saved sign-in, else `open_url`
    /// is handed Spotify's sign-in page to show in a browser) and builds an
    /// API where a Spotify Connect device, normally the Spotify app on the
    /// same phone, plays the audio. For platforms where librespot and Soloist
    /// don't run. Blocks until signed in, so call it off the UI thread.
    /// `data_dir` keeps the sign-in and the pins.
    pub fn connect_remote(
        client_id: &str,
        data_dir: &Path,
        open_url: &dyn Fn(&str),
    ) -> ApiResult<Self> {
        let sign_in = RemoteSignIn::connect(client_id, data_dir, open_url)?;
        let catalog = Arc::new(RemoteCatalog::new(&sign_in));
        let player = Arc::new(ConnectPlayer::start(&sign_in)?);
        let pins = Arc::new(FilePins::new(data_dir.join("pins.json")));
        let mut api = Self::from_parts(
            catalog.clone(),
            catalog.clone(),
            catalog.clone(),
            pins,
            catalog.clone(),
            player,
        );
        api.account = catalog.account();
        api.remote = Some(catalog);
        Ok(api)
    }

    /// Whether a remote sign-in is saved in `data_dir`, so
    /// [`Api::connect_remote`] won't need the browser.
    pub fn has_remote_sign_in(data_dir: &Path) -> bool {
        RemoteSignIn::has_saved(data_dir)
    }

    /// Forgets the remote sign-in saved in `data_dir` (signing out).
    pub fn forget_remote_sign_in(data_dir: &Path) {
        RemoteSignIn::forget(data_dir);
    }

    /// Re-reads playlists and Liked Songs from Spotify on their next use.
    /// Only the remote API remembers them; elsewhere this does nothing.
    pub fn refresh_library(&self) {
        if let Some(remote) = &self.remote {
            remote.forget_library();
        }
    }

    /// Signs in to Spotify (cached credentials, else the browser sign-in page)
    /// and builds an API backed by your real library, with Spotify Soloist
    /// playing the audio. Blocks until connected, so call it off the UI
    /// thread. Credentials are cached in `cache_dir`.
    ///
    /// Search and Liked Songs use the Spotify Web API through the user's own
    /// developer app (`web_client_id`). That sign-in runs in the background,
    /// so the library shows up without waiting for it.
    #[cfg(feature = "desktop")]
    pub fn connect_spotify(
        cache_dir: &Path,
        soloist: &SoloistConfig,
        web_client_id: Option<String>,
    ) -> ApiResult<Self> {
        let session = SpotifySession::connect(cache_dir)?;
        let player = Arc::new(SoloistPlayer::start(&session, soloist)?);
        let account = session.username();
        let catalog = Arc::new(SpotifyCatalog::new(session.clone()));
        if let Some(client_id) = web_client_id {
            catalog.set_web(WebState::Connecting);
            let catalog = catalog.clone();
            let cache_dir = cache_dir.to_owned();
            std::thread::Builder::new()
                .name("web-api-sign-in".into())
                .spawn(move || {
                    let state = match WebApi::connect(&session, &client_id, &cache_dir) {
                        Ok(web) => WebState::Ready(web),
                        Err(e) => {
                            log::warn!("Web API sign-in failed: {e}");
                            WebState::Failed(e.to_string())
                        }
                    };
                    catalog.set_web(state);
                })
                .map_err(|e| rusty_spotify::SpotifyError::Setup(e.to_string()))?;
        }
        // Pins are local: Spotify's Web API has no pinning.
        let pins = Arc::new(FilePins::new(cache_dir.join("pins.json")));
        let mut api = Self::from_parts(
            catalog.clone(),
            catalog.clone(),
            catalog.clone(),
            pins,
            catalog.clone(),
            player,
        );
        api.account = Some(account);
        api.catalog = Some(catalog);
        Ok(api)
    }

    /// Shows the Spotify display name once known (it needs the Web API
    /// sign-in), else the account id.
    pub fn account(&self) -> Option<String> {
        #[cfg(feature = "desktop")]
        if let Some(name) = self.catalog.as_ref().and_then(|c| c.display_name()) {
            return Some(name);
        }
        self.account.clone()
    }

    /// Builds an API from explicit storage and engine implementations.
    pub fn from_parts(
        tracks: Arc<dyn rusty_repositories::TrackRepository>,
        playlists: Arc<dyn rusty_repositories::PlaylistRepository>,
        saved: Arc<dyn rusty_repositories::SavedTrackRepository>,
        pins: Arc<dyn rusty_repositories::PinRepository>,
        browse: Arc<dyn rusty_repositories::BrowseRepository>,
        player: Arc<dyn Player>,
    ) -> Self {
        let playback = Arc::new(PlaybackService::new(player));
        playback.attach();
        Self {
            library: Arc::new(LibraryService::new(tracks, playlists, saved, pins, browse)),
            playback,
            account: None,
            #[cfg(feature = "desktop")]
            catalog: None,
            remote: None,
        }
    }

    // ---- Queries -------------------------------------------------------

    /// Playlists in the user's library.
    pub fn playlists(&self) -> ApiResult<Vec<Playlist>> {
        Ok(self.library.playlists()?)
    }

    /// A playlist with its tracks.
    pub fn playlist(&self, id: &PlaylistId) -> ApiResult<PlaylistView> {
        let (playlist, tracks) = self.library.playlist_with_tracks(id)?;
        Ok(PlaylistView { playlist, tracks })
    }

    /// Pinned playlist ids, first pinned first.
    pub fn pinned(&self) -> ApiResult<Vec<PlaylistId>> {
        Ok(self.library.pinned()?)
    }

    /// Playlists the user can add songs to.
    pub fn editable_playlists(&self) -> ApiResult<Vec<Playlist>> {
        Ok(self.library.editable_playlists()?)
    }

    /// Track search.
    pub fn search(&self, query: &str) -> ApiResult<Vec<Track>> {
        Ok(self.library.search(query)?)
    }

    /// What's playing right now.
    pub fn playback_state(&self) -> ApiResult<PlaybackState> {
        Ok(self.playback.state()?)
    }

    /// An album and its songs.
    pub fn album(&self, id: &AlbumId) -> ApiResult<AlbumDetails> {
        Ok(self.library.album(id)?)
    }

    /// An artist with their popular songs and releases.
    pub fn artist(&self, id: &ArtistId) -> ApiResult<ArtistDetails> {
        Ok(self.library.artist(id)?)
    }

    /// Ids of every liked song.
    pub fn liked_ids(&self) -> ApiResult<HashSet<TrackId>> {
        Ok(self.library.liked_ids()?)
    }

    /// Likes or unlikes a song. Returns whether it is liked now.
    pub fn toggle_like(&self, id: &TrackId) -> ApiResult<bool> {
        Ok(self.library.toggle_like(id)?)
    }

    /// What plays next: songs queued by hand, then the rest of the context.
    pub fn queue(&self) -> ApiResult<QueueSnapshot> {
        Ok(self.playback.queue()?)
    }

    // ---- Commands ------------------------------------------------------

    /// Plays a playlist starting at `index`.
    pub fn play_playlist(&self, id: &PlaylistId, index: usize) -> ApiResult<()> {
        let (playlist, tracks) = self.library.playlist_with_tracks(id)?;
        self.playback
            .play_queue(tracks, index, PlaybackContext::Playlist(playlist.id))?;
        Ok(())
    }

    /// Plays a playlist from the top (a random song when shuffle is on).
    pub fn play_playlist_from_start(&self, id: &PlaylistId) -> ApiResult<()> {
        let (playlist, tracks) = self.library.playlist_with_tracks(id)?;
        self.playback
            .play_from_start(tracks, PlaybackContext::Playlist(playlist.id))?;
        Ok(())
    }

    /// Queues songs to play right after the current one.
    pub fn play_next(&self, ids: &[TrackId]) -> ApiResult<()> {
        let tracks = self.library.tracks(ids)?;
        Ok(self.playback.play_next(tracks)?)
    }

    /// Queues songs after the ones already queued.
    pub fn add_to_queue(&self, ids: &[TrackId]) -> ApiResult<()> {
        let tracks = self.library.tracks(ids)?;
        Ok(self.playback.add_to_queue(tracks)?)
    }

    /// Turns Spotify's autoplay on or off for when the list runs out.
    pub fn toggle_autoplay(&self) -> ApiResult<()> {
        Ok(self.playback.toggle_autoplay()?)
    }

    /// Removes a song from the hand-made queue.
    pub fn remove_from_queue(&self, index: usize) -> ApiResult<()> {
        Ok(self.playback.remove_from_queue(index)?)
    }

    /// Empties the hand-made queue.
    pub fn clear_queue(&self) -> ApiResult<()> {
        Ok(self.playback.clear_queue()?)
    }

    /// Plays a queued song now.
    pub fn skip_to_queued(&self, index: usize) -> ApiResult<()> {
        Ok(self.playback.skip_to_queued(index)?)
    }

    /// Jumps to a later song in the current playlist or list.
    pub fn skip_to_upcoming(&self, index: usize) -> ApiResult<()> {
        Ok(self.playback.skip_to_upcoming(index)?)
    }

    /// Plays a list from `index`, remembering where it came from (an album
    /// or an artist's popular songs).
    pub fn play_in_context(
        &self,
        tracks: Vec<Track>,
        index: usize,
        context: PlaybackContext,
    ) -> ApiResult<()> {
        Ok(self.playback.play_queue(tracks, index, context)?)
    }

    /// Plays an arbitrary list of tracks (e.g. search results) from `index`.
    pub fn play_tracks(&self, tracks: Vec<Track>, index: usize) -> ApiResult<()> {
        self.playback
            .play_queue(tracks, index, PlaybackContext::Adhoc)?;
        Ok(())
    }

    /// Pins or unpins a playlist.
    pub fn toggle_pin(&self, id: &PlaylistId) -> ApiResult<()> {
        Ok(self.library.toggle_pin(id)?)
    }

    /// Creates a playlist (blank name: "My Playlist #n").
    pub fn create_playlist(&self, name: &str) -> ApiResult<Playlist> {
        Ok(self.library.create_playlist(name)?)
    }

    /// Renames a playlist you own.
    pub fn rename_playlist(&self, id: &PlaylistId, name: &str) -> ApiResult<()> {
        Ok(self.library.rename_playlist(id, name)?)
    }

    /// Removes a playlist from your library (deletes it if you own it).
    pub fn remove_playlist(&self, id: &PlaylistId) -> ApiResult<()> {
        Ok(self.library.remove_playlist(id)?)
    }

    /// Adds songs to a playlist you own; returns how many were new.
    pub fn add_to_playlist(&self, id: &PlaylistId, tracks: &[TrackId]) -> ApiResult<usize> {
        Ok(self.library.add_to_playlist(id, tracks)?)
    }

    /// Removes songs from a playlist you own.
    pub fn remove_from_playlist(&self, id: &PlaylistId, tracks: &[TrackId]) -> ApiResult<()> {
        Ok(self.library.remove_from_playlist(id, tracks)?)
    }

    /// Play/pause.
    pub fn toggle_play(&self) -> ApiResult<()> {
        Ok(self.playback.toggle_play()?)
    }

    /// Next track.
    pub fn next(&self) -> ApiResult<()> {
        Ok(self.playback.next()?)
    }

    /// Previous track or restart.
    pub fn previous(&self) -> ApiResult<()> {
        Ok(self.playback.previous()?)
    }

    /// Jumps to `fraction` (0.0 to 1.0) of the current track.
    pub fn seek(&self, fraction: f32) -> ApiResult<()> {
        Ok(self.playback.seek_fraction(fraction)?)
    }

    /// Sets volume from 0.0 to 1.0.
    pub fn set_volume(&self, volume: f32) -> ApiResult<()> {
        Ok(self.playback.set_volume(volume)?)
    }

    /// Toggles shuffle.
    pub fn toggle_shuffle(&self) -> ApiResult<()> {
        Ok(self.playback.toggle_shuffle()?)
    }

    /// Cycles repeat mode.
    pub fn cycle_repeat(&self) -> ApiResult<()> {
        Ok(self.playback.cycle_repeat()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playing_a_playlist_sets_context() -> ApiResult<()> {
        let api = Api::wireframe();
        let first = api.playlists()?.remove(0);
        api.play_playlist(&first.id, 0)?;
        let state = api.playback_state()?;
        assert!(state.is_playing);
        assert_eq!(state.context, Some(PlaybackContext::Playlist(first.id)));
        Ok(())
    }
}
