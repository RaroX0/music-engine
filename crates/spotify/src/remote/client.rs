//! Authorised HTTP for the remote-control client, with the rate-limit, quota
//! and sign-in handling from AGENTS.md ("Spotify Web API").

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use reqwest::Method;
use reqwest::blocking::Client as Http;
use serde::de::DeserializeOwned;

use super::auth;
use crate::SpotifyError;
use crate::webmodel::{ErrorBody, QUOTA_MESSAGE, explain};

/// Refresh the access token when it has less than this left.
const EXPIRY_MARGIN: Duration = Duration::from_secs(60);
/// Longest wait honoured when the Web API rate-limits us.
const MAX_RETRY_AFTER: Duration = Duration::from_secs(10);
/// Retries after a rate limit (429 without `QUOTA_EXCEEDED`).
const MAX_RATE_LIMIT_RETRIES: u32 = 3;

pub(crate) struct Token {
    pub(crate) access: String,
    pub(crate) refresh: String,
    pub(crate) expires_at: Instant,
}

/// A failed request: what to tell the user, plus Spotify's machine reason.
pub(crate) struct Failure {
    pub(crate) status: u16,
    pub(crate) reason: Option<String>,
    pub(crate) message: String,
}

impl From<Failure> for SpotifyError {
    fn from(failure: Failure) -> Self {
        SpotifyError::Web(failure.message)
    }
}

fn failure(message: impl Into<String>) -> Failure {
    Failure {
        status: 0,
        reason: None,
        message: message.into(),
    }
}

/// An authorised Web API connection.
pub(crate) struct Client {
    http: Http,
    client_id: String,
    token: Mutex<Token>,
    token_file: PathBuf,
    /// Set once Spotify says the quota is used up: no more calls this run.
    quota_exceeded: AtomicBool,
}

impl Client {
    pub(crate) fn new(http: Http, client_id: String, token: Token, token_file: PathBuf) -> Self {
        Self {
            http,
            client_id,
            token: Mutex::new(token),
            token_file,
            quota_exceeded: AtomicBool::new(false),
        }
    }

    /// `GET`s and parses a JSON body.
    pub(crate) fn get<T: DeserializeOwned>(
        &self,
        url: &str,
        query: &[(&str, &str)],
    ) -> Result<T, SpotifyError> {
        let text = self.send(Method::GET, url, query, None)?;
        serde_json::from_str(&text).map_err(|e| SpotifyError::Web(e.to_string()))
    }

    /// Sends one request and returns the response body (empty for 204).
    pub(crate) fn send(
        &self,
        method: Method,
        url: &str,
        query: &[(&str, &str)],
        body: Option<serde_json::Value>,
    ) -> Result<String, SpotifyError> {
        Ok(self.try_send(method, url, query, body)?)
    }

    /// Like [`Client::send`], keeping the status and reason of a failure.
    pub(crate) fn try_send(
        &self,
        method: Method,
        url: &str,
        query: &[(&str, &str)],
        body: Option<serde_json::Value>,
    ) -> Result<String, Failure> {
        if self.quota_exceeded.load(Ordering::Relaxed) {
            return Err(failure(QUOTA_MESSAGE));
        }
        let mut refreshed = false;
        let mut rate_limit_retries = 0;
        loop {
            let access = self.access_token()?;
            let mut request = self
                .http
                .request(method.clone(), url)
                .query(query)
                .bearer_auth(access);
            if let Some(body) = &body {
                request = request.json(body);
            } else if method == Method::PUT || method == Method::POST {
                // Spotify rejects a bodiless PUT/POST without a length.
                request = request.header(reqwest::header::CONTENT_LENGTH, "0");
            }
            let response = request
                .send()
                .map_err(|e| failure(format!("couldn't reach Spotify: {}", describe(&e))))?;
            let status = response.status();
            if status.is_success() {
                return response.text().map_err(|e| failure(e.to_string()));
            }
            if status == reqwest::StatusCode::UNAUTHORIZED && !refreshed {
                refreshed = true;
                self.refresh()?;
                continue;
            }
            let retry_after = response
                .headers()
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse::<u64>().ok())
                .map(Duration::from_secs);
            let text = response.text().unwrap_or_default();
            let error = serde_json::from_str::<ErrorBody>(&text)
                .map(|b| b.error)
                .unwrap_or_default();

            if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
                if error.reason.as_deref() == Some("QUOTA_EXCEEDED") {
                    // Never retry a spent quota automatically.
                    self.quota_exceeded.store(true, Ordering::Relaxed);
                    return Err(failure(QUOTA_MESSAGE));
                }
                let wait = retry_after.unwrap_or(Duration::from_secs(1));
                if rate_limit_retries < MAX_RATE_LIMIT_RETRIES && wait <= MAX_RETRY_AFTER {
                    rate_limit_retries += 1;
                    std::thread::sleep(wait);
                    continue;
                }
            }
            return Err(Failure {
                status: status.as_u16(),
                message: explain(status, &error),
                reason: error.reason,
            });
        }
    }

    fn access_token(&self) -> Result<String, Failure> {
        let fresh = {
            let token = self.lock()?;
            (token.expires_at > Instant::now() + EXPIRY_MARGIN).then(|| token.access.clone())
        };
        match fresh {
            Some(access) => Ok(access),
            None => self.refresh(),
        }
    }

    fn refresh(&self) -> Result<String, Failure> {
        let old = self.lock()?.refresh.clone();
        let new = auth::refresh(&self.http, &self.client_id, &old).map_err(|e| {
            failure(format!(
                "{e}. Sign out and sign in again from the Library tab."
            ))
        })?;
        let access = new.access.clone();
        auth::save(&self.token_file, &new.refresh);
        *self.lock()? = new;
        Ok(access)
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, Token>, Failure> {
        self.token
            .lock()
            .map_err(|_| failure("token lock poisoned"))
    }
}

/// A short reason for a transport error (no network, timeout).
fn describe(e: &reqwest::Error) -> &'static str {
    if e.is_timeout() {
        "the request timed out"
    } else if e.is_connect() {
        "no connection"
    } else {
        "the request failed"
    }
}
