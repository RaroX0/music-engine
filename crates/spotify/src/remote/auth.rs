//! Authorization Code with PKCE against the user's own developer app.
//!
//! No client secret is involved. The browser returns to a loopback address
//! this module listens on, and the refresh token is kept in the app's private
//! data folder so the browser is only needed once.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::client::{Client, Token};
use crate::SpotifyError;
use crate::webmodel::REDIRECT_URI;

const AUTHORIZE: &str = "https://accounts.spotify.com/authorize";
const TOKEN: &str = "https://accounts.spotify.com/api/token";
const TOKEN_FILE: &str = "remote-token.json";
/// How long the sign-in page may stay open before giving up.
const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(300);
/// Reading the library, editing it and playlists, and steering playback.
pub(crate) const SCOPES: &[&str] = &[
    "user-library-read",
    "user-library-modify",
    "playlist-read-private",
    "playlist-read-collaborative",
    "playlist-modify-private",
    "playlist-modify-public",
    "user-read-playback-state",
    "user-modify-playback-state",
];

#[derive(Serialize, Deserialize)]
struct SavedToken {
    refresh_token: String,
    #[serde(default)]
    scopes: Vec<String>,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    #[serde(default)]
    refresh_token: Option<String>,
    expires_in: u64,
}

/// A signed-in Web API connection, ready to build a catalog and a player on.
pub struct RemoteSignIn {
    pub(crate) client: Arc<Client>,
}

impl RemoteSignIn {
    /// Whether a saved sign-in exists, so [`RemoteSignIn::connect`] is
    /// unlikely to need the browser.
    pub fn has_saved(data_dir: &Path) -> bool {
        data_dir.join(TOKEN_FILE).is_file()
    }

    /// Forgets the saved sign-in.
    pub fn forget(data_dir: &Path) {
        let _ = std::fs::remove_file(data_dir.join(TOKEN_FILE));
    }

    /// Signs in with the saved refresh token, or hands Spotify's sign-in page
    /// to `open_url` (the front end opens the browser) and waits for the
    /// browser to come back. Blocks, so call it off the UI thread.
    pub fn connect(
        client_id: &str,
        data_dir: &Path,
        open_url: &dyn Fn(&str),
    ) -> Result<Self, SpotifyError> {
        let client_id = client_id.trim();
        if client_id.is_empty() {
            return Err(SpotifyError::SignIn("the Client ID is empty".into()));
        }
        let http = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(20))
            .build()
            .map_err(|e| SpotifyError::Setup(e.to_string()))?;
        let token_file = data_dir.join(TOKEN_FILE);

        let saved = std::fs::read(&token_file)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<SavedToken>(&bytes).ok())
            .filter(|saved| SCOPES.iter().all(|w| saved.scopes.iter().any(|s| s == w)));
        let refreshed = saved.and_then(|saved| {
            refresh(&http, client_id, &saved.refresh_token)
                .map_err(|e| log::warn!("saved sign-in rejected: {e}"))
                .ok()
        });
        let token = match refreshed {
            Some(token) => token,
            None => browser_sign_in(&http, client_id, open_url)?,
        };
        save(&token_file, &token.refresh);
        Ok(Self {
            client: Arc::new(Client::new(http, client_id.to_owned(), token, token_file)),
        })
    }
}

/// Trades a refresh token for a fresh access token. Spotify doesn't always
/// send a new refresh token; the old one stays valid then.
pub(crate) fn refresh(
    http: &reqwest::blocking::Client,
    client_id: &str,
    refresh_token: &str,
) -> Result<Token, SpotifyError> {
    let response = request_token(
        http,
        &[
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
            ("client_id", client_id),
        ],
    )?;
    Ok(Token {
        access: response.access_token,
        refresh: response
            .refresh_token
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| refresh_token.to_owned()),
        expires_at: Instant::now() + Duration::from_secs(response.expires_in),
    })
}

/// Writes the refresh token to the app's private data folder.
pub(crate) fn save(token_file: &PathBuf, refresh_token: &str) {
    if refresh_token.is_empty() {
        return;
    }
    let saved = SavedToken {
        refresh_token: refresh_token.to_owned(),
        scopes: SCOPES.iter().map(|s| (*s).to_owned()).collect(),
    };
    let written = serde_json::to_vec(&saved)
        .map_err(|e| e.to_string())
        .and_then(|bytes| std::fs::write(token_file, bytes).map_err(|e| e.to_string()));
    if let Err(e) = written {
        log::warn!("couldn't save the sign-in: {e}");
    }
}

fn request_token(
    http: &reqwest::blocking::Client,
    form: &[(&str, &str)],
) -> Result<TokenResponse, SpotifyError> {
    let response = http
        .post(TOKEN)
        .form(form)
        .send()
        .map_err(|e| SpotifyError::SignIn(e.to_string()))?;
    let status = response.status();
    let text = response.text().unwrap_or_default();
    if !status.is_success() {
        #[derive(Deserialize)]
        struct OAuthError {
            #[serde(default)]
            error_description: String,
        }
        let detail = serde_json::from_str::<OAuthError>(&text)
            .map(|e| e.error_description)
            .unwrap_or_default();
        return Err(SpotifyError::SignIn(format!(
            "Spotify refused the sign-in ({status}) {detail}"
        )));
    }
    serde_json::from_str(&text).map_err(|e| SpotifyError::SignIn(e.to_string()))
}

fn browser_sign_in(
    http: &reqwest::blocking::Client,
    client_id: &str,
    open_url: &dyn Fn(&str),
) -> Result<Token, SpotifyError> {
    let verifier = random_string(64)?;
    let state = random_string(24)?;
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));

    // Listen before the browser opens so the redirect can't be missed.
    let address = REDIRECT_URI
        .trim_start_matches("http://")
        .split('/')
        .next()
        .unwrap_or_default();
    let listener = TcpListener::bind(address).map_err(|e| {
        SpotifyError::SignIn(format!("couldn't listen on {address} for the sign-in: {e}"))
    })?;

    let url = reqwest::Url::parse_with_params(
        AUTHORIZE,
        &[
            ("client_id", client_id),
            ("response_type", "code"),
            ("redirect_uri", REDIRECT_URI),
            ("code_challenge_method", "S256"),
            ("code_challenge", &challenge),
            ("state", &state),
            ("scope", &SCOPES.join(" ")),
        ],
    )
    .map_err(|e| SpotifyError::SignIn(e.to_string()))?;
    open_url(url.as_str());

    let code = wait_for_code(&listener, &state)?;
    let response = request_token(
        http,
        &[
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("redirect_uri", REDIRECT_URI),
            ("client_id", client_id),
            ("code_verifier", &verifier),
        ],
    )?;
    Ok(Token {
        access: response.access_token,
        refresh: response.refresh_token.unwrap_or_default(),
        expires_at: Instant::now() + Duration::from_secs(response.expires_in),
    })
}

/// Accepts browser requests until one carries the authorization code.
fn wait_for_code(listener: &TcpListener, state: &str) -> Result<String, SpotifyError> {
    let failed = |e: std::io::Error| SpotifyError::SignIn(e.to_string());
    listener.set_nonblocking(true).map_err(failed)?;
    let deadline = Instant::now() + SIGN_IN_TIMEOUT;
    loop {
        match listener.accept() {
            Ok((stream, _)) => {
                if let Some(outcome) = answer(stream, state) {
                    return outcome;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                if Instant::now() > deadline {
                    return Err(SpotifyError::SignIn(
                        "nobody finished the Spotify sign-in page in time".into(),
                    ));
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(e) => return Err(failed(e)),
        }
    }
}

/// Reads one browser request. `None` means it wasn't the redirect (a favicon
/// request, say), so keep waiting.
fn answer(mut stream: TcpStream, state: &str) -> Option<Result<String, SpotifyError>> {
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    let mut buffer = [0u8; 4096];
    let read = stream.read(&mut buffer).ok()?;
    let request = String::from_utf8_lossy(&buffer[..read]);
    let target = request.lines().next()?.split_whitespace().nth(1)?;
    let outcome = parse_redirect(target, state);
    let (title, body) = match &outcome {
        Some(Ok(_)) => (
            "Signed in",
            "You can close this tab and go back to Music Engine.",
        ),
        Some(Err(_)) => ("Sign-in failed", "Go back to Music Engine and try again."),
        None => ("Music Engine", ""),
    };
    let page = format!(
        "<!doctype html><meta charset=utf-8><meta name=viewport content=\"width=device-width\">\
         <title>{title}</title><body style=\"background:#14100d;color:#f0e6d8;\
         font-family:sans-serif;padding:2em\"><h2>{title}</h2><p>{body}</p>"
    );
    let _ = write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{page}",
        page.len()
    );
    outcome
}

/// Pulls the code out of `/login?code=…&state=…`.
fn parse_redirect(target: &str, state: &str) -> Option<Result<String, SpotifyError>> {
    let url = reqwest::Url::parse(&format!("http://127.0.0.1{target}")).ok()?;
    if url.path() != "/login" {
        return None;
    }
    let param = |name: &str| {
        url.query_pairs()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.into_owned())
    };
    if let Some(error) = param("error") {
        return Some(Err(SpotifyError::SignIn(format!(
            "Spotify sign-in was cancelled ({error})"
        ))));
    }
    if param("state").as_deref() != Some(state) {
        return Some(Err(SpotifyError::SignIn(
            "the sign-in answer didn't match this request".into(),
        )));
    }
    param("code").map(Ok)
}

/// `length` random characters from the PKCE "unreserved" alphabet.
fn random_string(length: usize) -> Result<String, SpotifyError> {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut bytes = vec![0u8; length];
    getrandom::fill(&mut bytes).map_err(|e| SpotifyError::Setup(e.to_string()))?;
    Ok(bytes
        .iter()
        // 64 symbols: masking six bits keeps the choice uniform.
        .map(|b| char::from(ALPHABET[usize::from(b & 63)]))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_code_from_the_redirect() {
        let ok = parse_redirect("/login?code=abc&state=s1", "s1");
        assert!(matches!(ok, Some(Ok(code)) if code == "abc"));
        assert!(parse_redirect("/favicon.ico", "s1").is_none());
        assert!(matches!(
            parse_redirect("/login?code=abc&state=other", "s1"),
            Some(Err(_))
        ));
        assert!(matches!(
            parse_redirect("/login?error=access_denied&state=s1", "s1"),
            Some(Err(_))
        ));
    }

    #[test]
    fn random_strings_use_the_pkce_alphabet() -> Result<(), SpotifyError> {
        let text = random_string(64)?;
        assert_eq!(text.len(), 64);
        assert!(
            text.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        );
        Ok(())
    }
}
