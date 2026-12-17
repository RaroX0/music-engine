//! GPUI views. The root view owns UI state; the region modules only render.

mod now_playing;
mod root;
mod sidebar;
mod track_list;

pub use root::RootView;
