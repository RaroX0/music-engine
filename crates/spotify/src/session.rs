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

        // Spotify sends the account type right after connecting. Only
        // Premium accounts can stream here; stop with a clear error instead.
        if let Some(account_type) = runtime.block_on(account_type(&session))
            && account_type != "premium"
        {
            session.shutdown();
            return Err(SpotifyError::PremiumRequired { account_type });
        }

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

/// The account type Spotify reports ("premium", "free", ...), waiting a
/// few seconds for it to arrive. `None` if it never does.
async fn account_type(session: &Session) -> Option<String> {
    for _ in 0..100 {
        if let Some(kind) = session.get_user_attribute("type") {
            return Some(kind);
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    log::warn!("Spotify didn't report the account type; assuming Premium");
    None
}

/// Forgets the cached sign-in, so the next start asks to sign in again
/// (to switch to another account).
pub fn forget_sign_in(cache_dir: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(cache_dir.join("credentials.json")) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

async fn browser_sign_in(client_id: &str) -> Result<Credentials, SpotifyError> {
    let client = OAuthClientBuilder::new(client_id, REDIRECT_URI, SCOPES.to_vec())
        .open_in_browser()
        .with_custom_message("Signed in. You can close this tab and go back to Music Engine.")
        .build()
        .map_err(|e| SpotifyError::SignIn(e.to_string()))?;
    let token = client
        .get_access_token_async()
        .await
        .map_err(|e| SpotifyError::SignIn(e.to_string()))?;
    Ok(Credentials::with_access_token(token.access_token))
}
