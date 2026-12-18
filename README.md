# Spotify Rusty

A personal Spotify client for Windows, written in Rust with [GPUI](https://github.com/zed-industries/gpui).
Library data comes from [librespot](https://github.com/librespot-org/librespot); audio is played by Spotify Soloist (Spotify Premium required).

**Status:** early. Signs in to Spotify, lists your playlists and plays them through
[Spotify Soloist](https://developer.spotify.com/documentation/soloist/concepts/overview),
Spotify's official headless player. No search, Liked Songs or album art yet.

![Wireframe](docs/wireframe.png)

## One-time setup (audio)

1. Create a Soloist API key on [developer.spotify.com](https://developer.spotify.com/documentation/soloist) (needs Premium).
2. Download [`soloist_release_windows_x86_64.zip`](https://soloist-builds.spotifycdn.com/soloist_release_windows_x86_64.zip)
   and extract it so `soloist.exe` is at `%LOCALAPPDATA%\spotify-rusty\soloist\soloist.exe`
   (or set `SOLOIST_EXE` to its path). Soloist builds expire after 90 days; download a fresh one when it stops starting.
3. Put the key in `.env` in the repo folder (git ignores it): `SOLOIST_API_KEY=...`
4. Start the app. The first time, open Spotify on your phone or PC, tap the devices icon and pick
   **Spotify Rusty** once to link it. After that it connects on its own.

## One-time setup (search and Liked Songs)

Search and Liked Songs use the Spotify Web API through your own developer app.

1. In your app on [developer.spotify.com/dashboard](https://developer.spotify.com/dashboard), add
   `http://127.0.0.1:8898/login` under **Redirect URIs** and tick **Web API**.
2. Put its client ID in `.env`: `CLIENT_ID=...` (no client secret needed).
3. The first start opens a second Spotify sign-in tab to allow it. The token is kept in
   `%APPDATA%\spotify-rusty\web-api-token.json`, so this happens once.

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
| `crates/spotify` | Spotify adapters: librespot sign-in + catalog, Soloist audio |
| `crates/api` | Internal API used by every front end |
| `crates/app` | GPUI desktop app |

Project rules for people and coding agents are in [AGENTS.md](AGENTS.md).

## Keyboard shortcuts

Press F1 (or Ctrl+/) in the app for the full list. The main ones: Space play/pause,
Ctrl+←/→ previous/next, Shift+←/→ seek 10 s, Ctrl+↑/↓ volume, Alt+Shift+B like,
Alt+Shift+Q queue, Ctrl+F search, Ctrl+M mini player, Alt+← or Backspace back.
They work whenever you're not typing in the search box.
