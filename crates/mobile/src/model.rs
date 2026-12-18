//! What the app knows and how it turns into list rows. No widgets here, so
//! it can be tested without a window.

use std::collections::HashSet;
use std::time::Duration;

use rusty_api::{PlaylistView, QueueSnapshot};
use rusty_models::{
    Album, AlbumDetails, AlbumId, ArtistDetails, ArtistId, PlaybackContext, PlaybackState,
    Playlist, PlaylistId, Track, TrackId,
};

use crate::feed::Row;

/// A screen in the navigation stack.
#[derive(Clone, Debug, PartialEq)]
pub enum Screen {
    Home,
    Search,
    Library,
    List,
    Queue,
}

/// What the list screen shows.
#[derive(Clone, Debug)]
pub enum ListData {
    Loading,
    Failed(String),
    Playlist(PlaylistView),
    Album(AlbumDetails),
    Artist(ArtistDetails),
}

/// What a tap on a list row means.
#[derive(Clone, Debug)]
pub enum Target {
    Nothing,
    /// A song at `index` of the list it is shown in.
    Track(Track, usize),
    Playlist(Playlist),
    Album(Album),
    /// A song the user queued by hand, by queue position.
    Queued(Track, usize),
    /// A later song of the playing list, by its position in that list.
    Upcoming(Track, usize),
    /// The song playing now, or one Spotify's autoplay lined up.
    Passive(Track),
}

/// Everything loaded from the API.
#[derive(Default)]
pub struct Model {
    pub demo: bool,
    pub account: String,
    pub playlists: Vec<Playlist>,
    pub pinned: Vec<PlaylistId>,
    pub liked: HashSet<TrackId>,
    pub playback: PlaybackState,
    pub queue: QueueSnapshot,
    pub list: Option<ListData>,
    pub query: String,
    pub results: Vec<Track>,
    /// Shown under the search field instead of results.
    pub search_note: Option<String>,
    /// The artist whose releases fill the "more by" strip.
    pub more_by: Option<ArtistDetails>,
}

impl Model {
    /// The cover to draw for an album: its art, or a painted one in the demo.
    pub fn cover(&self, album: &Album) -> Option<String> {
        match &album.cover {
            Some(url) => Some(url.clone()),
            None if self.demo => Some(format!("demo:{}", album.id)),
            None => None,
        }
    }

    fn playing_id(&self) -> Option<&TrackId> {
        self.playback.current.as_ref().map(|t| &t.id)
    }

    fn track_row(&self, track: &Track, num: Option<usize>) -> Row {
        Row::Track {
            num: num.map(|n| n.to_string()).unwrap_or_default(),
            title: track.name.clone(),
            sub: track.artist_line(),
            duration: track.duration_label(),
            cover: self.cover(&track.album),
            playing: self.playing_id() == Some(&track.id),
        }
    }

    /// Rows of the library screen: Liked Songs, pinned, then the rest.
    pub fn library_rows(&self) -> (Vec<Row>, Vec<Target>) {
        let mut rows = Vec::new();
        let mut targets = Vec::new();
        if self.playlists.is_empty() {
            rows.push(Row::Note("Stoking the boiler…".into()));
            targets.push(Target::Nothing);
        }
        for playlist in &self.playlists {
            let liked = playlist.id.is_liked_songs();
            let sub = if liked {
                match self.liked.len() {
                    0 => "Your saved songs".to_owned(),
                    n => format!("{n} songs"),
                }
            } else {
                format!("Playlist · {}", playlist.owner)
            };
            rows.push(Row::Item {
                title: playlist.name.clone(),
                sub,
                cover: self.demo.then(|| format!("demo:{}", playlist.id)),
                pin: (!liked).then(|| self.pinned.contains(&playlist.id)),
                more: !liked,
            });
            targets.push(Target::Playlist(playlist.clone()));
        }
        rows.push(Row::Space);
        targets.push(Target::Nothing);
        (rows, targets)
    }

    /// Rows under the search field.
    pub fn search_rows(&self) -> (Vec<Row>, Vec<Target>) {
        if let Some(note) = &self.search_note {
            return (vec![Row::Note(note.clone())], vec![Target::Nothing]);
        }
        let mut rows = Vec::new();
        let mut targets = Vec::new();
        for (index, track) in self.results.iter().enumerate() {
            rows.push(self.track_row(track, None));
            targets.push(Target::Track(track.clone(), index));
        }
        rows.push(Row::Space);
        targets.push(Target::Nothing);
        (rows, targets)
    }

    /// Rows of the list screen (a playlist, an album or an artist).
    pub fn list_rows(&self) -> (Vec<Row>, Vec<Target>) {
        let mut rows = Vec::new();
        let mut targets = Vec::new();
        let note = |text: &str, rows: &mut Vec<Row>, targets: &mut Vec<Target>| {
            rows.push(Row::Note(text.to_owned()));
            targets.push(Target::Nothing);
        };
        match &self.list {
            None | Some(ListData::Loading) => {
                note("Stoking the boiler…", &mut rows, &mut targets);
            }
            Some(ListData::Failed(message)) => note(message, &mut rows, &mut targets),
            Some(ListData::Playlist(view)) => {
                if view.tracks.is_empty() {
                    note(
                        "No songs here yet. Add some from Search with the ⋮ button.",
                        &mut rows,
                        &mut targets,
                    );
                }
                for (index, track) in view.tracks.iter().enumerate() {
                    rows.push(self.track_row(track, None));
                    targets.push(Target::Track(track.clone(), index));
                }
            }
            Some(ListData::Album(details)) => {
                for (index, track) in details.tracks.iter().enumerate() {
                    rows.push(self.track_row(track, Some(index + 1)));
                    targets.push(Target::Track(track.clone(), index));
                }
            }
            Some(ListData::Artist(details)) => {
                if !details.top_tracks.is_empty() {
                    rows.push(section("SONGS", details.top_tracks.len()));
                    targets.push(Target::Nothing);
                }
                for (index, track) in details.top_tracks.iter().enumerate() {
                    rows.push(self.track_row(track, None));
                    targets.push(Target::Track(track.clone(), index));
                }
                for (title, kind, albums) in [
                    ("ALBUMS", "Album", &details.albums),
                    ("SINGLES AND EPS", "Single or EP", &details.singles),
                ] {
                    if albums.is_empty() {
                        continue;
                    }
                    rows.push(section(title, albums.len()));
                    targets.push(Target::Nothing);
                    for album in albums {
                        rows.push(Row::Item {
                            title: album.name.clone(),
                            sub: release_sub(kind, album),
                            cover: self.cover(album),
                            pin: None,
                            more: false,
                        });
                        targets.push(Target::Album(album.clone()));
                    }
                }
                if rows.is_empty() {
                    note("Nothing to show for this artist.", &mut rows, &mut targets);
                }
            }
        }
        rows.push(Row::Space);
        targets.push(Target::Nothing);
        (rows, targets)
    }

    /// Rows of the queue screen.
    pub fn queue_rows(&self) -> (Vec<Row>, Vec<Target>) {
        let mut rows = Vec::new();
        let mut targets = Vec::new();
        let mut number = 0usize;
        if let Some(track) = &self.playback.current {
            rows.push(Row::Section {
                title: "NOW PLAYING".into(),
                right: String::new(),
            });
            targets.push(Target::Nothing);
            rows.push(self.track_row(track, None));
            targets.push(Target::Passive(track.clone()));
        }
        if !self.queue.up_next.is_empty() {
            rows.push(section("YOUR QUEUE", self.queue.up_next.len()));
            targets.push(Target::Nothing);
            for (index, track) in self.queue.up_next.iter().enumerate() {
                number += 1;
                rows.push(self.track_row(track, Some(number)));
                targets.push(Target::Queued(track.clone(), index));
            }
        }
        if !self.queue.upcoming.is_empty() {
            rows.push(section(
                &format!("NEXT FROM {}", self.context_name().to_uppercase()),
                self.queue.upcoming.len(),
            ));
            targets.push(Target::Nothing);
            for (position, track) in &self.queue.upcoming {
                number += 1;
                rows.push(self.track_row(track, Some(number)));
                targets.push(Target::Upcoming(track.clone(), *position));
            }
        }
        if !self.queue.autoplay.is_empty() {
            rows.push(Row::Section {
                title: "AUTOPLAY".into(),
                right: "SPOTIFY PICKS".into(),
            });
            targets.push(Target::Nothing);
            for track in &self.queue.autoplay {
                number += 1;
                rows.push(self.track_row(track, Some(number)));
                targets.push(Target::Passive(track.clone()));
            }
        }
        if rows.is_empty() {
            rows.push(Row::Note(
                "The queue is empty. Play something, or add songs with the ⋮ button.".into(),
            ));
            targets.push(Target::Nothing);
        } else if number == 0 {
            rows.push(Row::Note(if self.playback.autoplay {
                "Nothing queued after this. Spotify's autoplay takes over when it ends.".into()
            } else {
                "Nothing queued after this.".into()
            }));
            targets.push(Target::Nothing);
        }
        rows.push(Row::Space);
        targets.push(Target::Nothing);
        (rows, targets)
    }

    /// The first songs that play next, for the home screen preview.
    pub fn coming_up(&self, most: usize) -> Vec<Track> {
        self.queue
            .up_next
            .iter()
            .chain(self.queue.upcoming.iter().map(|(_, t)| t))
            .chain(self.queue.autoplay.iter())
            .take(most)
            .cloned()
            .collect()
    }

    /// How many songs are lined up after the current one.
    pub fn coming_up_count(&self) -> usize {
        self.queue.up_next.len() + self.queue.upcoming.len() + self.queue.autoplay.len()
    }

    /// Where the playing list comes from, in words.
    pub fn context_name(&self) -> String {
        match &self.playback.context {
            Some(PlaybackContext::Playlist(id)) => self
                .playlists
                .iter()
                .find(|p| &p.id == id)
                .map(|p| p.name.clone())
                .unwrap_or_else(|| "a playlist".into()),
            Some(PlaybackContext::Album(_)) => self
                .playback
                .current
                .as_ref()
                .map(|t| t.album.name.clone())
                .unwrap_or_else(|| "the album".into()),
            Some(PlaybackContext::Artist(_)) => self
                .playback
                .current
                .as_ref()
                .and_then(|t| t.artists.first())
                .map(|a| a.name.clone())
                .unwrap_or_else(|| "the artist".into()),
            Some(PlaybackContext::Adhoc) | None => "your picks".into(),
        }
    }

    /// The line over the song title on the home screen.
    pub fn kicker(&self) -> String {
        if self.playback.current.is_none() {
            return "NOTHING PLAYING".into();
        }
        if self.playback.autoplaying {
            return "NOW PLAYING · SPOTIFY AUTOPLAY".into();
        }
        format!("NOW PLAYING · FROM {}", self.context_name().to_uppercase())
    }

    /// Title, kicker and summary line of the list screen.
    pub fn list_heading(&self) -> (String, String, String) {
        match &self.list {
            None | Some(ListData::Loading) | Some(ListData::Failed(_)) => {
                (String::new(), String::new(), String::new())
            }
            Some(ListData::Playlist(view)) => (
                if view.playlist.id.is_liked_songs() {
                    "YOUR LIBRARY".into()
                } else {
                    format!("PLAYLIST · {}", view.playlist.owner.to_uppercase())
                },
                view.playlist.name.clone(),
                summary(&view.tracks),
            ),
            Some(ListData::Album(details)) => (
                details.kind.to_uppercase(),
                details.album.name.clone(),
                format!(
                    "{} · {}",
                    album_artists(&details.album),
                    summary(&details.tracks)
                ),
            ),
            Some(ListData::Artist(details)) => (
                "ARTIST".into(),
                details.artist.name.clone(),
                format!(
                    "{} albums · {} singles and EPs",
                    details.albums.len(),
                    details.singles.len()
                ),
            ),
        }
    }

    /// The songs of the list screen, in order, with where they come from.
    pub fn list_tracks(&self) -> Option<(Vec<Track>, PlaybackContext)> {
        match self.list.as_ref()? {
            ListData::Playlist(view) => Some((
                view.tracks.clone(),
                PlaybackContext::Playlist(view.playlist.id.clone()),
            )),
            ListData::Album(details) => Some((
                details.tracks.clone(),
                PlaybackContext::Album(details.album.id.clone()),
            )),
            ListData::Artist(details) => Some((
                details.top_tracks.clone(),
                PlaybackContext::Artist(details.artist.id.clone()),
            )),
            ListData::Loading | ListData::Failed(_) => None,
        }
    }

    /// The playlist on the list screen, if that is what it shows.
    pub fn open_playlist(&self) -> Option<&Playlist> {
        match self.list.as_ref()? {
            ListData::Playlist(view) => Some(&view.playlist),
            _ => None,
        }
    }
}

/// What to open from a song: its first artist and its album.
pub fn links(track: &Track) -> (Option<ArtistId>, Option<AlbumId>) {
    let artist = track
        .artists
        .first()
        .map(|a| a.id.clone())
        .filter(|id| !id.as_str().is_empty());
    let album = Some(track.album.id.clone()).filter(|id| !id.as_str().is_empty());
    (artist, album)
}

fn section(title: &str, count: usize) -> Row {
    Row::Section {
        title: title.to_owned(),
        right: count.to_string(),
    }
}

fn album_artists(album: &Album) -> String {
    album
        .artists
        .iter()
        .map(|a| a.name.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// "Album · 2021": the line under a release.
pub fn release_sub(kind: &str, album: &Album) -> String {
    match album.year {
        Some(year) => format!("{kind} · {year}"),
        None => kind.to_owned(),
    }
}

/// "12 songs · 48 min".
fn summary(tracks: &[Track]) -> String {
    let total: Duration = tracks.iter().map(|t| t.duration).sum();
    let minutes = total.as_secs() / 60;
    let songs = if tracks.len() == 1 { "song" } else { "songs" };
    let length = if minutes >= 60 {
        format!("{} h {} min", minutes / 60, minutes % 60)
    } else {
        format!("{minutes} min")
    };
    format!("{} {songs} · {length}", tracks.len())
}

#[cfg(test)]
mod tests {
    use rusty_api::Api;

    use super::*;

    fn demo() -> Result<Model, rusty_api::ApiError> {
        let api = Api::wireframe();
        let playlists = api.playlists()?;
        api.play_playlist(&playlists[1].id, 0)?;
        api.add_to_queue(&[TrackId::new("track-11")])?;
        Ok(Model {
            demo: true,
            liked: api.liked_ids()?,
            playback: api.playback_state()?,
            queue: api.queue()?,
            list: Some(ListData::Playlist(api.playlist(&playlists[1].id)?)),
            playlists,
            ..Model::default()
        })
    }

    #[test]
    fn rows_and_targets_stay_in_step() -> Result<(), rusty_api::ApiError> {
        let model = demo()?;
        for (rows, targets) in [
            model.library_rows(),
            model.list_rows(),
            model.queue_rows(),
            model.search_rows(),
        ] {
            assert_eq!(rows.len(), targets.len());
        }
        Ok(())
    }

    #[test]
    fn the_queue_lists_hand_picked_songs_before_the_playlist() -> Result<(), rusty_api::ApiError> {
        let model = demo()?;
        let (rows, targets) = model.queue_rows();
        assert!(matches!(&rows[0], Row::Section { title, .. } if title == "NOW PLAYING"));
        assert!(matches!(&rows[1], Row::Track { playing: true, .. }));
        assert!(matches!(&targets[3], Target::Queued(_, 0)));
        assert!(matches!(&targets[5], Target::Upcoming(_, 1)));
        assert!(model.kicker().starts_with("NOW PLAYING · FROM "));
        assert_eq!(model.coming_up(4).len(), 4);
        Ok(())
    }

    #[test]
    fn summaries_count_songs_and_time() {
        let track = Track {
            duration: Duration::from_secs(1900),
            ..Track::default()
        };
        assert_eq!(summary(std::slice::from_ref(&track)), "1 song · 31 min");
        assert_eq!(summary(&[track.clone(), track]), "2 songs · 1 h 3 min");
    }
}
