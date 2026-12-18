//! Browsing and organising the user's library, and searching the catalog.

use std::collections::HashSet;
use std::sync::Arc;

use rusty_models::{
    AlbumDetails, AlbumId, ArtistDetails, ArtistId, Playlist, PlaylistId, Track, TrackId,
};
use rusty_repositories::{
    BrowseRepository, PinRepository, PlaylistRepository, SavedTrackRepository, TrackRepository,
};

use crate::{ServiceError, ServiceResult};

/// Most search results shown for one query.
const MAX_SEARCH_RESULTS: usize = 50;
/// Longest playlist name accepted (Spotify's own limit).
const MAX_NAME_CHARS: usize = 100;

/// Library and search use cases.
pub struct LibraryService {
    tracks: Arc<dyn TrackRepository>,
    playlists: Arc<dyn PlaylistRepository>,
    saved: Arc<dyn SavedTrackRepository>,
    pins: Arc<dyn PinRepository>,
    browse: Arc<dyn BrowseRepository>,
}

impl LibraryService {
    /// Creates the service on top of the given repositories.
    pub fn new(
        tracks: Arc<dyn TrackRepository>,
        playlists: Arc<dyn PlaylistRepository>,
        saved: Arc<dyn SavedTrackRepository>,
        pins: Arc<dyn PinRepository>,
        browse: Arc<dyn BrowseRepository>,
    ) -> Self {
        Self {
            tracks,
            playlists,
            saved,
            pins,
            browse,
        }
    }

    /// An album and its songs.
    pub fn album(&self, id: &AlbumId) -> ServiceResult<AlbumDetails> {
        Ok(self.browse.album(id)?)
    }

    /// An artist with their popular songs and releases.
    pub fn artist(&self, id: &ArtistId) -> ServiceResult<ArtistDetails> {
        Ok(self.browse.artist(id)?)
    }

    /// Ids of every liked song.
    pub fn liked_ids(&self) -> ServiceResult<HashSet<TrackId>> {
        Ok(self
            .saved
            .saved_tracks()?
            .into_iter()
            .map(|t| t.id)
            .collect())
    }

    /// Likes or unlikes a song. Returns whether it is liked now.
    pub fn toggle_like(&self, id: &TrackId) -> ServiceResult<bool> {
        let liked = self.liked_ids()?.contains(id);
        if liked {
            self.saved.unsave(id)?;
        } else {
            self.saved.save(&self.tracks.get(id)?)?;
        }
        Ok(!liked)
    }

    /// The library in display order: "Liked Songs", then pinned playlists in
    /// the order they were pinned, then the rest in library order.
    pub fn playlists(&self) -> ServiceResult<Vec<Playlist>> {
        let mut rest: Vec<Playlist> = self
            .playlists
            .list()?
            .into_iter()
            .filter(|p| !p.id.is_liked_songs())
            .collect();
        let mut list = vec![liked_songs(Vec::new())];
        for id in self.pins.pinned()? {
            if let Some(i) = rest.iter().position(|p| p.id == id) {
                list.push(rest.remove(i));
            }
        }
        list.extend(rest);
        Ok(list)
    }

    /// Pinned playlist ids, first pinned first.
    pub fn pinned(&self) -> ServiceResult<Vec<PlaylistId>> {
        Ok(self.pins.pinned()?)
    }

    /// Pins a playlist to the top of the library, or unpins it.
    pub fn toggle_pin(&self, id: &PlaylistId) -> ServiceResult<()> {
        if id.is_liked_songs() {
            return Err(invalid("Liked Songs is always at the top"));
        }
        let mut pinned = self.pins.pinned()?;
        if let Some(i) = pinned.iter().position(|p| p == id) {
            pinned.remove(i);
        } else {
            self.playlists.get(id)?; // must be in the library
            pinned.push(id.clone());
        }
        Ok(self.pins.set_pinned(&pinned)?)
    }

    /// A playlist together with its tracks in playlist order. "Liked Songs"
    /// is built from the user's saved tracks.
    pub fn playlist_with_tracks(&self, id: &PlaylistId) -> ServiceResult<(Playlist, Vec<Track>)> {
        if id.is_liked_songs() {
            let tracks = self.saved.saved_tracks()?;
            let playlist = liked_songs(tracks.iter().map(|t| t.id.clone()).collect());
            return Ok((playlist, tracks));
        }
        let playlist = self.playlists.get(id)?;
        let tracks = self.tracks.get_many(&playlist.track_ids)?;
        Ok((playlist, tracks))
    }

    /// Creates a playlist. A blank name becomes "My Playlist #n", numbered
    /// after the playlists the user already owns.
    pub fn create_playlist(&self, name: &str) -> ServiceResult<Playlist> {
        let name = match name.trim() {
            "" => {
                let owned = self.playlists.list()?.iter().filter(|p| p.owned).count();
                format!("My Playlist #{}", owned + 1)
            }
            name => valid_name(name)?.to_owned(),
        };
        Ok(self.playlists.create(&name)?)
    }

    /// Renames a playlist the user owns.
    pub fn rename_playlist(&self, id: &PlaylistId, name: &str) -> ServiceResult<()> {
        let name = valid_name(name)?;
        let playlist = self.owned(id, "rename")?;
        if playlist.name == name {
            return Ok(());
        }
        Ok(self.playlists.rename(id, name)?)
    }

    /// Removes a playlist from the library (deleting it if the user owns it)
    /// and unpins it.
    pub fn remove_playlist(&self, id: &PlaylistId) -> ServiceResult<()> {
        if id.is_liked_songs() {
            return Err(invalid("Liked Songs can't be removed"));
        }
        self.playlists.remove_from_library(id)?;
        let mut pinned = self.pins.pinned()?;
        if pinned.iter().any(|p| p == id) {
            pinned.retain(|p| p != id);
            self.pins.set_pinned(&pinned)?;
        }
        Ok(())
    }

    /// Adds tracks to a playlist the user owns, skipping ones already in it.
    /// Returns how many were added.
    pub fn add_to_playlist(&self, id: &PlaylistId, tracks: &[TrackId]) -> ServiceResult<usize> {
        let playlist = self.owned(id, "add songs to")?;
        let mut new: Vec<TrackId> = Vec::new();
        for track in tracks {
            if !playlist.track_ids.contains(track) && !new.contains(track) {
                new.push(track.clone());
            }
        }
        if !new.is_empty() {
            self.playlists.add_tracks(id, &new)?;
        }
        Ok(new.len())
    }

    /// Removes tracks from a playlist the user owns.
    pub fn remove_from_playlist(&self, id: &PlaylistId, tracks: &[TrackId]) -> ServiceResult<()> {
        self.owned(id, "remove songs from")?;
        Ok(self.playlists.remove_tracks(id, tracks)?)
    }

    /// Loads songs by id, in the order given (unknown ids are skipped).
    pub fn tracks(&self, ids: &[TrackId]) -> ServiceResult<Vec<Track>> {
        Ok(self.tracks.get_many(ids)?)
    }

    /// Playlists the user can add songs to, in library order.
    pub fn editable_playlists(&self) -> ServiceResult<Vec<Playlist>> {
        Ok(self.playlists()?.into_iter().filter(|p| p.owned).collect())
    }

    /// Searches tracks. Blank queries return nothing without asking the
    /// catalog; results keep the catalog's relevance order, capped at
    /// [`MAX_SEARCH_RESULTS`].
    pub fn search(&self, query: &str) -> ServiceResult<Vec<Track>> {
        let query = query.trim();
        if query.is_empty() {
            return Ok(Vec::new());
        }
        let mut hits = self.tracks.find_by_text(query)?;
        hits.truncate(MAX_SEARCH_RESULTS);
        Ok(hits)
    }

    fn owned(&self, id: &PlaylistId, action: &str) -> ServiceResult<Playlist> {
        if id.is_liked_songs() {
            return Err(invalid(&format!("you can't {action} Liked Songs here")));
        }
        let playlist = self.playlists.get(id)?;
        if !playlist.owned {
            return Err(invalid(&format!(
                "you can only {action} playlists you own; \"{}\" belongs to {}",
                playlist.name,
                if playlist.owner.is_empty() {
                    "someone else"
                } else {
                    &playlist.owner
                }
            )));
        }
        Ok(playlist)
    }
}

fn valid_name(name: &str) -> ServiceResult<&str> {
    let name = name.trim();
    if name.is_empty() {
        return Err(invalid("a playlist needs a name"));
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Err(invalid("playlist names can be at most 100 characters"));
    }
    Ok(name)
}

fn invalid(message: &str) -> ServiceError {
    ServiceError::Invalid(message.to_owned())
}

/// The virtual "Liked Songs" playlist.
fn liked_songs(track_ids: Vec<TrackId>) -> Playlist {
    Playlist {
        id: PlaylistId::liked_songs(),
        name: "Liked Songs".into(),
        owner: String::new(),
        owned: false,
        track_ids,
    }
}

#[cfg(test)]
mod tests {
    use rusty_repositories::memory::sample_catalog;

    use super::*;

    fn service() -> LibraryService {
        let catalog = Arc::new(sample_catalog());
        LibraryService::new(
            catalog.clone(),
            catalog.clone(),
            catalog.clone(),
            catalog.clone(),
            catalog,
        )
    }

    #[test]
    fn liking_toggles_and_shows_in_liked_songs() -> ServiceResult<()> {
        let svc = service();
        let song = svc.search("pattern")?.remove(0);
        assert!(!svc.liked_ids()?.contains(&song.id));
        assert!(svc.toggle_like(&song.id)?);
        let (_, liked) = svc.playlist_with_tracks(&PlaylistId::liked_songs())?;
        assert_eq!(liked.first().map(|t| &t.id), Some(&song.id));
        assert!(!svc.toggle_like(&song.id)?);
        assert!(!svc.liked_ids()?.contains(&song.id));
        Ok(())
    }

    #[test]
    fn albums_and_artists_list_their_songs() -> ServiceResult<()> {
        let svc = service();
        let song = svc.search("pattern")?.remove(0);
        let album = svc.album(&song.album.id)?;
        assert_eq!(album.album.name, "Impl Display");
        assert_eq!(album.tracks.len(), 2);
        let artist = svc.artist(&song.artists[0].id)?;
        assert_eq!(artist.artist.name, "The Traits");
        assert_eq!(artist.albums.len(), 1);
        Ok(())
    }

    #[test]
    fn blank_search_returns_nothing() -> ServiceResult<()> {
        assert!(service().search("   ")?.is_empty());
        Ok(())
    }

    #[test]
    fn search_keeps_catalog_order() -> ServiceResult<()> {
        let hits = service().search("pin")?;
        assert_eq!(hits.first().map(|t| t.name.as_str()), Some("Pinned"));
        Ok(())
    }

    #[test]
    fn liked_songs_comes_first_and_lists_saved_tracks() -> ServiceResult<()> {
        let svc = service();
        let first = svc.playlists()?.remove(0);
        assert!(first.id.is_liked_songs());
        let (playlist, tracks) = svc.playlist_with_tracks(&first.id)?;
        assert_eq!(playlist.name, "Liked Songs");
        assert_eq!(
            tracks.first().map(|t| t.name.as_str()),
            Some("Clippy Says Hi")
        );
        Ok(())
    }

    #[test]
    fn pinned_playlists_follow_liked_songs_in_pin_order() -> ServiceResult<()> {
        let svc = service();
        let list = svc.playlists()?;
        let (third, second) = (list[3].id.clone(), list[2].id.clone());
        svc.toggle_pin(&third)?;
        svc.toggle_pin(&second)?;
        let order = svc.playlists()?;
        assert!(order[0].id.is_liked_songs());
        assert_eq!(order[1].id, third);
        assert_eq!(order[2].id, second);
        svc.toggle_pin(&third)?; // unpin
        assert_eq!(svc.pinned()?, vec![second]);
        Ok(())
    }

    #[test]
    fn liked_songs_cannot_be_pinned_or_removed() {
        let svc = service();
        assert!(svc.toggle_pin(&PlaylistId::liked_songs()).is_err());
        assert!(svc.remove_playlist(&PlaylistId::liked_songs()).is_err());
    }

    #[test]
    fn blank_name_gets_a_numbered_default() -> ServiceResult<()> {
        let svc = service();
        let created = svc.create_playlist("  ")?;
        assert_eq!(created.name, "My Playlist #3"); // 2 owned sample playlists
        assert!(created.owned);
        Ok(())
    }

    #[test]
    fn rename_checks_the_name() -> ServiceResult<()> {
        let svc = service();
        let id = svc.playlists()?[1].id.clone();
        assert!(svc.rename_playlist(&id, "   ").is_err());
        assert!(svc.rename_playlist(&id, &"x".repeat(101)).is_err());
        svc.rename_playlist(&id, "  Focus  ")?;
        assert_eq!(svc.playlist_with_tracks(&id)?.0.name, "Focus");
        Ok(())
    }

    #[test]
    fn adding_skips_songs_already_there() -> ServiceResult<()> {
        let svc = service();
        let (playlist, tracks) = svc.playlist_with_tracks(&svc.playlists()?[1].id)?;
        let already = tracks[0].id.clone();
        let other = TrackId::new("track-11");
        let added = svc.add_to_playlist(&playlist.id, &[already, other.clone(), other])?;
        assert_eq!(added, 1);
        Ok(())
    }

    #[test]
    fn playlists_owned_by_others_are_read_only() -> ServiceResult<()> {
        let svc = service();
        let mix = svc
            .playlists()?
            .into_iter()
            .find(|p| !p.owned && !p.id.is_liked_songs());
        let Some(mix) = mix else {
            panic!("sample data has a Spotify-owned mix");
        };
        assert!(svc.rename_playlist(&mix.id, "Mine").is_err());
        assert!(
            svc.add_to_playlist(&mix.id, &[TrackId::new("track-00")])
                .is_err()
        );
        assert!(!svc.editable_playlists()?.iter().any(|p| p.id == mix.id));
        Ok(())
    }

    #[test]
    fn removing_a_playlist_unpins_it() -> ServiceResult<()> {
        let svc = service();
        let id = svc.playlists()?[2].id.clone();
        svc.toggle_pin(&id)?;
        svc.remove_playlist(&id)?;
        assert!(svc.pinned()?.is_empty());
        assert!(!svc.playlists()?.iter().any(|p| p.id == id));
        Ok(())
    }

    #[test]
    fn playlist_tracks_keep_order() -> ServiceResult<()> {
        let svc = service();
        let regular = svc.playlists()?.remove(1);
        let (playlist, tracks) = svc.playlist_with_tracks(&regular.id)?;
        let ids: Vec<_> = tracks.into_iter().map(|t| t.id).collect();
        assert_eq!(ids, playlist.track_ids);
        Ok(())
    }
}
