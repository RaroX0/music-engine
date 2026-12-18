//! Painted stand-in covers for the sample music, so the demo isn't a wall
//! of blank tiles: soft blobs of colour picked from the album's name.

use image::{DynamicImage, Rgba, RgbaImage};

/// Paints a `size` x `size` cover whose colours depend only on `seed`.
pub fn paint(seed: &str, size: u32) -> DynamicImage {
    let hash = seed.bytes().fold(2_166_136_261u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(16_777_619)
    });
    let hue = |shift: u32| f32::from(((hash >> shift) & 0xff) as u8) / 255.0;
    let blobs = [
        (0.30, 0.28, 0.55, hue_rgb(hue(0))),
        (0.72, 0.70, 0.60, hue_rgb(hue(8) * 0.6 + 0.2)),
        (0.80, 0.18, 0.40, hue_rgb(hue(16))),
    ];
    let mut picture = RgbaImage::new(size, size);
    for (x, y, pixel) in picture.enumerate_pixels_mut() {
        let u = x as f32 / size as f32;
        let v = y as f32 / size as f32;
        let mut rgb = [0.13f32, 0.09, 0.07];
        for (bx, by, radius, colour) in blobs {
            let d = ((u - bx).powi(2) + (v - by).powi(2)).sqrt() / radius;
            let weight = (1.0 - d).clamp(0.0, 1.0).powi(2);
            for (channel, target) in rgb.iter_mut().zip(colour) {
                *channel += (target - *channel) * weight * 0.85;
            }
        }
        // Each channel is clamped to 0..=1 first, so the cast can't truncate.
        let byte = |c: f32| (c.clamp(0.0, 1.0) * 255.0) as u8;
        *pixel = Rgba([byte(rgb[0]), byte(rgb[1]), byte(rgb[2]), 255]);
    }
    DynamicImage::ImageRgba8(picture)
}

/// A muted colour for a hue from 0 to 1.
fn hue_rgb(hue: f32) -> [f32; 3] {
    let channel = |offset: f32| {
        let t = ((hue + offset).fract() * 6.0 - 3.0).abs() - 1.0;
        0.25 + 0.6 * t.clamp(0.0, 1.0)
    };
    [channel(0.0), channel(2.0 / 3.0), channel(1.0 / 3.0)]
}
