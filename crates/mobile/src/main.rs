//! Desktop entry point. Android and other platforms that load the app as a
//! library use `lib.rs` directly; cargo needs this stub for the rest.

fn main() {
    music_engine_mobile::app::app_main()
}
