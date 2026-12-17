//! GPUI views. The root view owns UI state; the region modules only render.

mod attribution;
mod library;
mod now_playing;
mod queue;
mod root;
mod search;
mod sidebar;
mod status;
mod text_input;
mod track_list;

pub use root::{Backend, RootView};
use root::{MainPanel, SearchResults, Slider};
