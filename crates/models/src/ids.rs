//! Strongly typed identifiers so ids of different kinds can't be mixed up.

use std::fmt;

macro_rules! id_type {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(String);

        impl $name {
            /// Wraps a raw Spotify id.
            pub fn new(id: impl Into<String>) -> Self {
                Self(id.into())
            }

            /// Returns the raw id string.
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl From<&str> for $name {
            fn from(value: &str) -> Self {
                Self::new(value)
            }
        }
    };
}

id_type!(
    /// Identifies a track.
    TrackId
);
id_type!(
    /// Identifies an album.
    AlbumId
);
id_type!(
    /// Identifies an artist.
    ArtistId
);
id_type!(
    /// Identifies a playlist.
    PlaylistId
);

/// Raw id of the virtual playlist holding the user's saved ("liked") tracks.
const LIKED_SONGS: &str = "liked-songs";

impl PlaylistId {
    /// The virtual "Liked Songs" playlist (the user's saved tracks).
    pub fn liked_songs() -> Self {
        Self::new(LIKED_SONGS)
    }

    /// Whether this is the virtual "Liked Songs" playlist.
    pub fn is_liked_songs(&self) -> bool {
        self.0 == LIKED_SONGS
    }
}
