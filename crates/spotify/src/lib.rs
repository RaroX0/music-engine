//! Spotify adapters for Music Engine.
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
mod web;

pub use catalog::{SpotifyCatalog, WebState};
pub use error::SpotifyError;
pub use session::{SpotifySession, forget_sign_in};
pub use soloist::{SoloistConfig, SoloistPlayer};
pub use web::{REDIRECT_URI as WEB_API_REDIRECT_URI, WebApi};
