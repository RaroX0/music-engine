//! The HTTP client GPUI uses to load images from a URL (album covers and
//! artist portraits). GPUI ships without one, so remote images never loaded.
//!
//! Only Spotify's image servers are allowed: covers are all the app fetches
//! this way, and nothing else should be reachable through `img(url)`.

use std::sync::Arc;
use std::time::Duration;

use futures::FutureExt;
use futures::channel::oneshot;
use futures::future::BoxFuture;
use gpui::http_client::{AsyncBody, HttpClient, Request, Response, Url, http};

/// How long one image may take to download.
const TIMEOUT: Duration = Duration::from_secs(20);

/// Hosts images may come from.
fn allowed(host: &str) -> bool {
    host == "i.scdn.co" || host.ends_with(".scdn.co") || host.ends_with(".spotifycdn.com")
}

/// Fetches images with a blocking client on a short-lived thread per request.
pub struct ImageClient {
    client: reqwest::blocking::Client,
}

impl ImageClient {
    /// Builds the client; `None` if TLS setup fails (images then stay blank).
    pub fn new() -> Option<Arc<Self>> {
        let client = reqwest::blocking::Client::builder()
            .timeout(TIMEOUT)
            .build()
            .ok()?;
        Some(Arc::new(Self { client }))
    }
}

impl HttpClient for ImageClient {
    fn user_agent(&self) -> Option<&http::HeaderValue> {
        None
    }

    fn proxy(&self) -> Option<&Url> {
        None
    }

    fn send(
        &self,
        req: Request<AsyncBody>,
    ) -> BoxFuture<'static, anyhow::Result<Response<AsyncBody>>> {
        let uri = req.uri().to_string();
        let client = self.client.clone();
        let (tx, rx) = oneshot::channel();
        std::thread::spawn(move || {
            let _ = tx.send(fetch(&client, &uri));
        });
        rx.map(|result| result.unwrap_or_else(|_| Err(anyhow::anyhow!("image download stopped"))))
            .boxed()
    }
}

fn fetch(client: &reqwest::blocking::Client, uri: &str) -> anyhow::Result<Response<AsyncBody>> {
    let url = Url::parse(uri)?;
    let host = url.host_str().unwrap_or_default();
    if url.scheme() != "https" || !allowed(host) {
        anyhow::bail!("not loading images from {host}");
    }
    let response = client.get(uri).send()?;
    let status = response.status().as_u16();
    let bytes = response.bytes()?;
    Ok(Response::builder()
        .status(status)
        .body(AsyncBody::from(bytes.to_vec()))?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_spotify_image_hosts_are_allowed() {
        assert!(allowed("i.scdn.co"));
        assert!(allowed("mosaic.scdn.co"));
        assert!(allowed("image-cdn-ak.spotifycdn.com"));
        assert!(!allowed("example.com"));
        assert!(!allowed("scdn.co.evil.com"));
    }
}
