use thiserror::Error;

/// Errors from signing in or talking to Spotify.
#[derive(Debug, Error)]
pub enum SpotifyError {
    /// Browser sign-in failed or was cancelled.
    #[error("Spotify sign-in failed: {0}")]
    SignIn(String),
    /// The account isn't Premium. Spotify only lets Premium accounts stream
    /// through third-party players; `account_type` is what Spotify reports
    /// (for example "free").
    #[error("this account is Spotify {account_type}; Music Engine needs Premium")]
    PremiumRequired {
        /// Spotify's name for the account type.
        account_type: String,
    },
    /// Connecting the session failed.
    #[error("couldn't connect to Spotify: {0}")]
    Connect(String),
    /// The audio output couldn't be opened.
    #[error("no audio output available: {0}")]
    Audio(String),
    /// A Web API request failed.
    #[error("Spotify Web API error: {0}")]
    Web(String),
    /// Local setup failed (cache dir, runtime).
    #[error("local setup failed: {0}")]
    Setup(String),
}
