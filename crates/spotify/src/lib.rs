//! Spotify adapters for Spotify Rusty.
//!
//! This crate is infrastructure: it implements the repository traits and the
//! [`Player`](rusty_services::Player) trait on top of librespot. Only the `api`
//! crate depends on it. Nothing here makes business decisions.

mod catalog;
mod error;
mod player;
mod session;

pub use catalog::SpotifyCatalog;
pub use error::SpotifyError;
pub use player::LibrespotPlayer;
pub use session::SpotifySession;
