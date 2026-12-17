//! Spotify attribution. Spotify's Design Guidelines require the full logo
//! (icon + wordmark) next to Spotify content, at least 70 px wide, unaltered,
//! with clear space of half the icon's height around it.
//! https://developer.spotify.com/documentation/design

use std::sync::{Arc, OnceLock};

use gpui::{Image, ImageFormat, IntoElement, ObjectFit, div, img, prelude::*, px};

/// Official white full logo from Spotify's design page, for dark backgrounds.
const FULL_LOGO_WHITE: &[u8] = include_bytes!("../../assets/spotify-full-logo-white.png");
/// The logo file's aspect ratio (3432 × 940).
const LOGO_ASPECT: f32 = 3432. / 940.;
/// Rendered width; comfortably above the 70 px minimum.
const LOGO_WIDTH: f32 = 96.;

fn full_logo() -> Arc<Image> {
    static LOGO: OnceLock<Arc<Image>> = OnceLock::new();
    LOGO.get_or_init(|| {
        Arc::new(Image::from_bytes(
            ImageFormat::Png,
            FULL_LOGO_WHITE.to_vec(),
        ))
    })
    .clone()
}

/// The Spotify full logo with its required clear space.
pub(super) fn spotify_logo() -> impl IntoElement {
    let height = LOGO_WIDTH / LOGO_ASPECT;
    div()
        // Clear space: half the icon's height (the icon is the logo's height).
        .p(px(height / 2.))
        .child(
            img(full_logo())
                .w(px(LOGO_WIDTH))
                .h(px(height))
                .object_fit(ObjectFit::Contain),
        )
}
