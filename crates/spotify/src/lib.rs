//! Spotify adapters for Spotify Rusty.
//!
//! This crate is infrastructure. librespot provides sign-in and catalog
//! metadata (repository traits); Spotify Soloist plays the audio
//! ([`Player`](rusty_services::Player) trait), because Spotify refuses
//! librespot's audio keys for many newer accounts. Only the `api`
//! crate depends on it. Nothing here makes business decisions.

mod catalog;
mod error;
mod session;
mod soloist;

pub use catalog::SpotifyCatalog;
pub use error::SpotifyError;
pub use session::SpotifySession;
pub use soloist::{SoloistConfig, SoloistPlayer};
