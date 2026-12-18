//! Made-up catalog used by the wireframe until real Spotify data is wired in.

use std::time::Duration;

use rusty_models::{Album, Artist, Playlist, PlaylistId, Track, TrackId};

use super::InMemoryCatalog;

/// (track name, artist, album, seconds)
const TRACKS: &[(&str, &str, &str, u64)] = &[
    ("Midnight Compiler", "Neon Borrow", "Zero Cost", 214),
    ("Lifetime of Us", "Neon Borrow", "Zero Cost", 187),
    ("Unsafe Block Party", "Neon Borrow", "Zero Cost", 241),
    ("Cargo Cult", "The Traits", "Impl Display", 198),
    ("Pattern Match", "The Traits", "Impl Display", 225),
    ("Async Afternoon", "Tokio Drift", "Futures", 263),
    ("Pinned", "Tokio Drift", "Futures", 176),
    ("Send + Sync", "Tokio Drift", "Futures", 209),
    ("Rainy Arc", "Mutex Garden", "Interior", 232),
    ("RefCell Blues", "Mutex Garden", "Interior", 251),
    ("Monsoon Release", "Mutex Garden", "Interior", 194),
    ("Clippy Says Hi", "Warn Lints", "Pedantic", 158),
];

/// Track indexes into `TRACKS` that the sample user has saved ("liked").
const SAVED: &[usize] = &[11, 8, 5, 3, 0];

/// (playlist name, track indexes into `TRACKS`)
const PLAYLISTS: &[(&str, &[usize])] = &[
    ("Late Night Coding", &[0, 1, 2, 5, 6, 7]),
    ("Chill Monsoon", &[8, 9, 10, 4]),
    ("Daily Mix 1", &[3, 4, 11, 1, 9]),
];

fn slug(text: &str) -> String {
    text.to_lowercase()
        .replace(|c: char| !c.is_alphanumeric(), "-")
}

/// Builds an [`InMemoryCatalog`] filled with sample tracks and playlists.
pub fn sample_catalog() -> InMemoryCatalog {
    let tracks: Vec<Track> = TRACKS
        .iter()
        .enumerate()
        .map(|(i, (name, artist, album, secs))| {
            let artist = Artist {
                id: slug(artist).as_str().into(),
                name: (*artist).to_owned(),
            };
            Track {
                id: TrackId::new(format!("track-{i:02}")),
                name: (*name).to_owned(),
                album: Album {
                    id: slug(album).as_str().into(),
                    name: (*album).to_owned(),
                    artists: vec![artist.clone()],
                    ..Album::default()
                },
                artists: vec![artist],
                duration: Duration::from_secs(*secs),
            }
        })
        .collect();

    let playlists = PLAYLISTS
        .iter()
        .map(|(name, indexes)| Playlist {
            id: PlaylistId::new(slug(name)),
            name: (*name).to_owned(),
            // Mixes are made by Spotify, so the sample user can't edit them.
            owner: if name.starts_with("Daily Mix") {
                "Spotify"
            } else {
                "you"
            }
            .to_owned(),
            owned: !name.starts_with("Daily Mix"),
            track_ids: indexes.iter().map(|&i| tracks[i].id.clone()).collect(),
        })
        .collect();

    let saved = SAVED.iter().map(|&i| tracks[i].id.clone()).collect();
    InMemoryCatalog::new(tracks, playlists).with_saved(saved)
}
