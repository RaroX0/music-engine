//! GPUI views. The root view owns UI state; the region modules only render.

mod attribution;
mod belt;
mod browse;
mod foundry;
mod home;
mod library;
mod mini;
mod now_playing;
mod queue;
mod root;
mod search;
mod shortcuts;
mod sidebar;
mod status;
mod steam;
mod text_input;
mod titlebar;
mod track_list;

pub use root::{Backend, RootView};
use root::{MainPanel, Page, SearchResults, Slider};
