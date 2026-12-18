//! Colors and sizes. Views read these instead of hardcoding values so themes
//! can later be loaded from a user config file.

use gpui::{Global, Hsla, Pixels, px, rgb};

/// The active theme, stored as a GPUI global.
#[derive(Debug, Clone)]
pub struct Theme {
    /// Window background.
    pub background: Hsla,
    /// Sidebar and now-playing bar background.
    pub surface: Hsla,
    /// Hovered row background.
    pub hover: Hsla,
    /// Selected row background.
    pub selected: Hsla,
    /// Primary text.
    pub text: Hsla,
    /// Secondary text (artists, durations).
    pub text_muted: Hsla,
    /// Accent for active controls and the progress bar.
    pub accent: Hsla,
    /// Dividers between regions.
    pub border: Hsla,
    /// Brass: rims, rivets, gauges and the volume dial.
    pub brass: Hsla,
    /// Polished highlight of brass parts.
    pub brass_light: Hsla,
    /// Shadowed brass.
    pub brass_dark: Hsla,
    /// Dark iron: the title bar and pipes.
    pub iron: Hsla,
    /// Lit edge of iron parts.
    pub iron_light: Hsla,
    /// Sidebar width.
    pub sidebar_width: Pixels,
    /// Now-playing bar height.
    pub player_height: Pixels,
}

impl Global for Theme {}

impl Theme {
    /// "Foundry": warm iron browns, rust and brass (the steampunk design).
    pub fn dark() -> Self {
        Self {
            background: rgb(0x17120e).into(),
            surface: rgb(0x211913).into(),
            hover: rgb(0x2e241b).into(),
            selected: rgb(0x3a2c20).into(),
            text: rgb(0xede3d1).into(),
            text_muted: rgb(0xa8987f).into(),
            accent: rgb(0xc8552b).into(),
            border: rgb(0x3b2e22).into(),
            brass: rgb(0xb8924a).into(),
            brass_light: rgb(0xecd398).into(),
            brass_dark: rgb(0x6b4f22).into(),
            iron: rgb(0x120e0b).into(),
            iron_light: rgb(0x4a3d31).into(),
            sidebar_width: px(240.),
            player_height: px(92.),
        }
    }
}
