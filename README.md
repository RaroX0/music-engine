# Spotify Rusty

A personal Spotify client for Windows, written in Rust with [GPUI](https://github.com/zed-industries/gpui).
Audio playback will come from [librespot](https://github.com/librespot-org/librespot) (Spotify Premium required).

**Status:** early. Signs in to Spotify, lists your playlists and plays them through librespot.
No search, Liked Songs or album art yet.

![Wireframe](docs/wireframe.png)

## Run it

```powershell
rustup update stable   # GPUI 0.3 needs Rust 1.100+
cargo run -p rusty-app            # sign in to Spotify (Premium required)
cargo run -p rusty-app -- --demo  # sample data, no sign-in, no audio
```

The first run opens Spotify's sign-in page in your browser. After you log in,
reusable credentials are cached in `%APPDATA%\spotify-rusty\credentials.json`,
so later runs connect without the browser. Delete that file to sign out.

## Layout

| Crate | Role |
|---|---|
| `crates/models` | Core models (plain data) |
| `crates/repositories` | Raw data access traits + implementations |
| `crates/services` | Business logic on top of repository traits |
| `crates/spotify` | librespot adapters: sign-in, catalog, audio engine |
| `crates/api` | Internal API used by every front end |
| `crates/app` | GPUI desktop app |

Project rules for people and coding agents are in [AGENTS.md](AGENTS.md).
