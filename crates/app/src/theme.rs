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
    /// Sidebar width.
    pub sidebar_width: Pixels,
    /// Now-playing bar height.
    pub player_height: Pixels,
}

impl Global for Theme {}

impl Theme {
    /// Default dark theme.
    pub fn dark() -> Self {
        Self {
            background: rgb(0x121212).into(),
            surface: rgb(0x181818).into(),
            hover: rgb(0x262626).into(),
            selected: rgb(0x2f2f2f).into(),
            text: rgb(0xf2f2f2).into(),
            text_muted: rgb(0x9a9a9a).into(),
            accent: rgb(0xe8743b).into(),
            border: rgb(0x2a2a2a).into(),
            sidebar_width: px(240.),
            player_height: px(88.),
        }
    }
}
