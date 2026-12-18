//! Remote-control client: everything over the Spotify Web API.
//!
//! Used where librespot and Spotify Soloist can't run (Android). The library
//! comes from the Web API, and playback is steered on a Spotify Connect
//! device, normally the Spotify app on the same phone, through the
//! `/me/player` endpoints. Only endpoints in the Personal-tier OpenAPI spec
//! are used. See AGENTS.md, "Spotify Web API".

mod auth;
mod catalog;
mod client;
mod player;

pub use auth::RemoteSignIn;
pub use catalog::RemoteCatalog;
pub use player::ConnectPlayer;

pub(crate) const API: &str = "https://api.spotify.com/v1";
