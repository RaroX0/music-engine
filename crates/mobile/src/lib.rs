//! Music Engine for Android, built with Makepad.
//!
//! Presentation only: every screen reads from and sends intents to
//! `rusty_api::Api`, off the UI thread.

pub use makepad_widgets;

pub mod app;
mod demo_art;
mod drag;
mod feed;
mod model;
mod ui;
mod worker;
