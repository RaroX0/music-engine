use rusty_models::{
    AlbumDetails, AlbumId, ArtistDetails, ArtistId, Playlist, PlaylistId, Track, TrackId,
};

use crate::RepositoryResult;

/// Loads tracks.
pub trait TrackRepository: Send + Sync {
    /// Fetches one track by id.
    fn get(&self, id: &TrackId) -> RepositoryResult<Track>;

    /// Fetches several tracks, preserving the order of `ids`.
    fn get_many(&self, ids: &[TrackId]) -> RepositoryResult<Vec<Track>> {
        ids.iter().map(|id| self.get(id)).collect()
    }

    /// Tracks matching free text (name, artist, album), most relevant first.
    fn find_by_text(&self, query: &str) -> RepositoryResult<Vec<Track>>;
}

/// Loads and changes the user's saved ("liked") tracks.
pub trait SavedTrackRepository: Send + Sync {
    /// Saved tracks, most recently saved first.
    fn saved_tracks(&self) -> RepositoryResult<Vec<Track>>;

    /// Saves (likes) a track; it goes to the top of the list.
    fn save(&self, track: &Track) -> RepositoryResult<()>;

    /// Removes a track from the saved list.
    fn unsave(&self, id: &TrackId) -> RepositoryResult<()>;
}

/// Loads albums and artists for browsing.
pub trait BrowseRepository: Send + Sync {
    /// An album and its songs.
    fn album(&self, id: &AlbumId) -> RepositoryResult<AlbumDetails>;

    /// An artist, their popular songs and their releases.
    fn artist(&self, id: &ArtistId) -> RepositoryResult<ArtistDetails>;
}

/// Loads and stores playlists.
pub trait PlaylistRepository: Send + Sync {
    /// All playlists in the user's library, in library order.
    fn list(&self) -> RepositoryResult<Vec<Playlist>>;

    /// Fetches one playlist by id.
    fn get(&self, id: &PlaylistId) -> RepositoryResult<Playlist>;

    /// Creates an empty private playlist owned by the user and adds it to the
    /// library.
    fn create(&self, name: &str) -> RepositoryResult<Playlist>;

    /// Renames a playlist.
    fn rename(&self, id: &PlaylistId, name: &str) -> RepositoryResult<()>;

    /// Removes a playlist from the user's library. For one they own, this is
    /// how Spotify deletes it.
    fn remove_from_library(&self, id: &PlaylistId) -> RepositoryResult<()>;

    /// Appends tracks to a playlist.
    fn add_tracks(&self, id: &PlaylistId, tracks: &[TrackId]) -> RepositoryResult<()>;

    /// Removes every occurrence of these tracks from a playlist.
    fn remove_tracks(&self, id: &PlaylistId, tracks: &[TrackId]) -> RepositoryResult<()>;
}

/// Remembers which playlists the user pinned, in pin order.
pub trait PinRepository: Send + Sync {
    /// Pinned playlist ids, first pinned first.
    fn pinned(&self) -> RepositoryResult<Vec<PlaylistId>>;

    /// Replaces the pinned list.
    fn set_pinned(&self, pinned: &[PlaylistId]) -> RepositoryResult<()>;
}
