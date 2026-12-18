//! Spotify attribution. Spotify's Design Guidelines require the full logo
//! (icon + wordmark) next to Spotify content, at least 70 px wide, unaltered,
//! with clear space of half the icon's height around it.
//! https://developer.spotify.com/documentation/design

use std::sync::{Arc, Mutex};

use gpui::{IntoElement, ObjectFit, RenderImage, div, img, prelude::*, px};
use image::{Frame, imageops::FilterType};

/// Official white full logo from Spotify's design page, for dark backgrounds.
const FULL_LOGO_WHITE: &[u8] = include_bytes!("../../assets/spotify-full-logo-white.png");
/// The logo file's aspect ratio (3432 × 940).
const LOGO_ASPECT: f32 = 3432. / 940.;
/// Rendered width; comfortably above the 70 px minimum.
const LOGO_WIDTH: f32 = 96.;

/// The logo scaled once, with a high-quality filter, to exactly the number of
/// screen pixels it covers, so it stays sharp. (Letting the GPU shrink the
/// 3432 px original by 30x or more each frame made it blurry and jagged.)
/// Only the size changes; the logo itself is untouched, as Spotify requires.
fn full_logo(scale: f32) -> Option<Arc<RenderImage>> {
    static CACHE: Mutex<Option<(u32, Arc<RenderImage>)>> = Mutex::new(None);
    let width = (LOGO_WIDTH * scale).round().max(1.0) as u32;
    let mut cache = CACHE.lock().ok()?;
    if let Some((w, logo)) = cache.as_ref()
        && *w == width
    {
        return Some(logo.clone());
    }
    let height = (width as f32 / LOGO_ASPECT).round().max(1.0) as u32;
    let source = image::load_from_memory(FULL_LOGO_WHITE).ok()?.into_rgba8();
    let mut sized = image::imageops::resize(&source, width, height, FilterType::Lanczos3);
    // GPUI wants BGRA.
    for pixel in sized.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    let logo = Arc::new(RenderImage::new(vec![Frame::new(sized)]));
    *cache = Some((width, logo.clone()));
    Some(logo)
}

/// The Spotify full logo with its required clear space, drawn sharp at the
/// window's `scale` (screen pixels per layout pixel).
pub(super) fn spotify_logo(scale: f32) -> impl IntoElement {
    let height = LOGO_WIDTH / LOGO_ASPECT;
    div()
        // Clear space: half the icon's height (the icon is the logo's height).
        .p(px(height / 2.))
        .when_some(full_logo(scale), |d, logo| {
            d.child(
                img(logo)
                    .w(px(LOGO_WIDTH))
                    .h(px(height))
                    .object_fit(ObjectFit::Contain),
            )
        })
}
