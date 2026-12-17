//! Signing in and holding the librespot session.

use std::path::Path;
use std::sync::Arc;

use librespot::core::{
    authentication::Credentials, cache::Cache, config::SessionConfig, session::Session,
};
use librespot::oauth::OAuthClientBuilder;
use tokio::runtime::Runtime;

use crate::SpotifyError;

/// Local redirect for the browser sign-in. Must be a loopback `/login` URL,
/// which is what librespot's default client id allows.
const REDIRECT_URI: &str = "http://127.0.0.1:8898/login";

/// Scopes requested during browser sign-in.
const SCOPES: &[&str] = &[
    "streaming",
    "user-read-private",
    "user-library-read",
    "playlist-read-private",
    "playlist-read-collaborative",
];

/// A connected Spotify session plus the async runtime it lives on.
#[derive(Clone)]
pub struct SpotifySession {
    pub(crate) runtime: Arc<Runtime>,
    pub(crate) session: Session,
}

impl SpotifySession {
    /// Connects using credentials cached in `cache_dir`, or opens the browser
    /// for Spotify's sign-in page if there are none. Blocks until connected,
    /// so call it off the UI thread.
    pub fn connect(cache_dir: &Path) -> Result<Self, SpotifyError> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .thread_name("spotify")
            .build()
            .map_err(|e| SpotifyError::Setup(e.to_string()))?;

        let cache = Cache::new(Some(cache_dir), None, None, None)
            .map_err(|e| SpotifyError::Setup(e.to_string()))?;
        let config = SessionConfig::default();

        let cached = cache.credentials();
        let session = runtime.block_on(async {
            if let Some(credentials) = cached {
                let session = Session::new(config.clone(), Some(cache.clone()));
                match session.connect(credentials, true).await {
                    Ok(()) => return Ok(session),
                    // Stale cached credentials: fall through to a fresh sign-in.
                    Err(e) => log::warn!("cached Spotify credentials rejected: {e}"),
                }
            }
            let credentials = browser_sign_in(&config.client_id).await?;
            let session = Session::new(config, Some(cache));
            session
                .connect(credentials, true)
                .await
                .map_err(|e| SpotifyError::Connect(e.to_string()))?;
            Ok::<_, SpotifyError>(session)
        })?;

        Ok(Self {
            runtime: Arc::new(runtime),
            session,
        })
    }

    /// The signed-in Spotify username.
    pub fn username(&self) -> String {
        self.session.username()
    }
}

async fn browser_sign_in(client_id: &str) -> Result<Credentials, SpotifyError> {
    let client = OAuthClientBuilder::new(client_id, REDIRECT_URI, SCOPES.to_vec())
        .open_in_browser()
        .with_custom_message("Signed in. You can close this tab and go back to Spotify Rusty.")
        .build()
        .map_err(|e| SpotifyError::SignIn(e.to_string()))?;
    let token = client
        .get_access_token_async()
        .await
        .map_err(|e| SpotifyError::SignIn(e.to_string()))?;
    Ok(Credentials::with_access_token(token.access_token))
}
