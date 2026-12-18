//! Spotify adapters for Music Engine.
//!
//! This crate is infrastructure. librespot provides sign-in and catalog
//! metadata (repository traits); Spotify Soloist plays the audio
//! ([`Player`](rusty_services::Player) trait), because Spotify refuses
//! librespot's audio keys for many newer accounts. Only the `api`
//! crate depends on it. Nothing here makes business decisions.

#[cfg(feature = "desktop")]
mod catalog;
mod error;
mod remote;
#[cfg(feature = "desktop")]
mod session;
#[cfg(feature = "desktop")]
mod soloist;
#[cfg(feature = "desktop")]
mod web;
mod webmodel;

#[cfg(feature = "desktop")]
pub use catalog::{SpotifyCatalog, WebState};
pub use error::SpotifyError;
pub use remote::{ConnectPlayer, RemoteCatalog, RemoteSignIn};
#[cfg(feature = "desktop")]
pub use session::SpotifySession;
#[cfg(feature = "desktop")]
pub use soloist::{SoloistConfig, SoloistPlayer};
#[cfg(feature = "desktop")]
pub use web::WebApi;
pub use webmodel::REDIRECT_URI as WEB_API_REDIRECT_URI;
