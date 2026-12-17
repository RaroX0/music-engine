# Spotify Rusty

A personal Spotify client for Windows, written in Rust with [GPUI](https://github.com/zed-industries/gpui).
Audio playback will come from [librespot](https://github.com/librespot-org/librespot) (Spotify Premium required).

**Status:** wireframe. The UI runs on sample data with a silent player; no Spotify sign-in yet.

![Wireframe](docs/wireframe.png)

## Run it

```powershell
rustup update stable   # GPUI 0.3 needs Rust 1.100+
cargo run -p rusty-app
```

## Layout

| Crate | Role |
|---|---|
| `crates/models` | Core models (plain data) |
| `crates/repositories` | Raw data access traits + implementations |
| `crates/services` | Business logic on top of repository traits |
| `crates/api` | Internal API used by every front end |
| `crates/app` | GPUI desktop app |

Project rules for people and coding agents are in [AGENTS.md](AGENTS.md).
