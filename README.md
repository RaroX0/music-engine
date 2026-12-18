<img src="docs/icon.png" width="48" align="left" alt="">

# Music Engine

*A steampunk music player for Spotify, for Windows.*

> **Vibecoded.** Basically all of this app was written by an AI coding agent
> (Claude), with me pointing at things and saying "no, more steam". It works on
> my machine. Read the code with that in mind, and expect the odd rough edge. 🚂

Music Engine is a personal desktop client for Spotify, written in Rust with
[GPUI](https://github.com/zed-industries/gpui). It's a small foundry: riveted iron plates, brass
gauges, gears that turn while music plays, a valve wheel for a play button, and a
wall of steam that rolls across the window to hide every song change.

Not affiliated with or endorsed by Spotify. Needs Spotify Premium.

![Home, with a song playing](docs/home.png)

![A playlist](docs/playlist.png)

*Screenshots use the built-in sample library (`--demo`).*

## Features

- **Your library:** playlists, Liked Songs, albums and artists. Make, rename,
  delete and pin playlists; like and unlike songs.
- **Search** for songs, then open their album or artist. On Home, just start typing.
- **Queue:** see what's next, jump to any song, remove or clear songs, and
  turn Spotify's autoplay on or off.
- **Playback:** scrub the progress bar; shuffle; repeat (off, all, one); a volume
  dial (drag or scroll); a mini player.
- **Keyboard shortcuts** for nearly everything (F1 lists them).
- **The Foundry look:**
  - Steam covers the window while the next song or playlist loads, so the
    switch is never seen. The beat is simulated at 112 bpm; no audio is analysed.
  - The machine trembles while music plays.
  - A pressure gauge shows what's happening.
  - It resizes cleanly down to 720 × 500.
- **Playback engine:** library data comes from
  [librespot](https://github.com/librespot-org/librespot), and audio is played by
  [Spotify Soloist](https://developer.spotify.com/documentation/soloist/concepts/overview),
  Spotify's official headless player.

## One-time setup (audio)

1. Create a Soloist API key on [developer.spotify.com](https://developer.spotify.com/documentation/soloist) (needs Premium).
2. Download [`soloist_release_windows_x86_64.zip`](https://soloist-builds.spotifycdn.com/soloist_release_windows_x86_64.zip)
   and extract it so `soloist.exe` is at `%LOCALAPPDATA%\music-engine\soloist\soloist.exe`
   (or set `SOLOIST_EXE` to its path). Soloist builds expire after 90 days; download a fresh one when it stops starting.
3. Put the key in `.env` in the repo folder (git ignores it): `SOLOIST_API_KEY=...`
4. Start the app. The first time, open Spotify on your phone or PC, tap the devices icon and pick
   **Music Engine** once to link it. After that it connects on its own.

## One-time setup (search and Liked Songs)

Search and Liked Songs use the Spotify Web API through your own developer app.

1. In your app on [developer.spotify.com/dashboard](https://developer.spotify.com/dashboard), add
   `http://127.0.0.1:8898/login` under **Redirect URIs** and tick **Web API**.
2. Put its client ID in `.env`: `CLIENT_ID=...` (no client secret needed).
3. The first start opens a second Spotify sign-in tab to allow it. The token is kept in
   `%APPDATA%\music-engine\web-api-token.json`, so this happens once.

## Run it

```powershell
rustup update stable   # GPUI 0.3 needs Rust 1.100+
cargo run -p rusty-app            # sign in to Spotify (Premium required)
cargo run -p rusty-app -- --demo  # sample data, no sign-in, no audio
```

For the smooth, everyday version, build it in release mode and run it from the repo folder
(so it finds `.env`):

```powershell
cargo build --release -p rusty-app
.\target\release\music-engine.exe
```

The first run opens Spotify's sign-in page in your browser. After you log in,
reusable credentials are cached in `%APPDATA%\music-engine\credentials.json`,
so later runs connect without the browser. Delete that file to sign out.

## Android

`crates/mobile` is the same foundry for Android phones, written with
[Makepad](https://github.com/makepad/makepad) 1.0 on top of the same core crates.

![Android: home, up next, a playlist](docs/android.png)

It has the same features as the desktop app (library, search, Liked Songs, playlist
editing, pins, queue, shuffle, repeat, Spotify autoplay), with one difference in how
sound is made. Spotify publishes no Soloist build for Android, so the phone app is a
remote control: **the official Spotify app on the phone plays the audio**, and Music
Engine steers it through the Web API. Install Spotify, sign in to the same Premium
account and open it once so it shows up as a device. Phones usually don't let other
apps set their volume, so the dial may only show it.

Sign-in uses the same Spotify developer app as the desktop (its Client ID is typed in
on first start; Redirect URI `http://127.0.0.1:8898/login`).

```bash
# Try it on a desktop, with sample music:
cargo run --release -p music-engine-mobile -- --demo

# Build the APK (needs cargo-makepad 1.0, built from the Makepad `1.0.0` tag):
cargo makepad android install-toolchain
MAKEPAD_TOOLS=<makepad>/tools/cargo_makepad crates/mobile/android/build-apk.sh
# -> target/music-engine-apk/music-engine.apk (arm64)
```

The APK is signed with cargo-makepad's public debug key unless you pass your own
(`KEYSTORE`, `KEY_ALIAS`, `KEYSTORE_PASS`). It is for sideloading onto your own phone.

## Layout

| Crate | Role |
|---|---|
| `crates/models` | Core models (plain data) |
| `crates/repositories` | Raw data access traits + implementations |
| `crates/services` | Business logic on top of repository traits |
| `crates/spotify` | Spotify adapters: librespot sign-in + catalog, Soloist audio; Web API catalog and remote playback for Android |
| `crates/api` | Internal API used by every front end |
| `crates/app` | GPUI desktop app (`music-engine.exe`) |
| `crates/mobile` | Makepad Android app |

Project rules for people and coding agents are in [AGENTS.md](AGENTS.md).

## Keyboard shortcuts

Press F1 (or Ctrl+/) in the app for the full list. The main ones:

| Keys | Does |
|---|---|
| Space | Play / pause |
| Ctrl + ← / → | Previous / next song |
| Shift + ← / → | Back / forward 10 seconds |
| Ctrl + ↑ / ↓ | Volume |
| Ctrl + S / Ctrl + R | Shuffle / repeat |
| Alt + Shift + B | Like the current song |
| Alt + Shift + Q | Queue |
| Ctrl + F or Ctrl + K | Search |
| Ctrl + M | Mini player |
| Alt + ← or Backspace | Back |

They work whenever you're not typing in the search box.

## Credits

- Built with [GPUI](https://github.com/zed-industries/gpui),
  [librespot](https://github.com/librespot-org/librespot) and Spotify Soloist.
- Icons: Segoe Fluent Icons, which ship with Windows.
- Vibecoded with [Claude Code](https://claude.com/claude-code).
