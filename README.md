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

Not affiliated with or endorsed by Spotify. Needs Spotify Premium: Spotify only lets
Premium accounts play through apps like this one. A free account gets a screen saying so,
with a link to upgrade, a way to switch accounts, and the demo.

![Home, with a song playing: cover, controls and the queue](docs/home.png)

![A playlist](docs/playlist.png)

*Screenshots use the built-in sample library (`--demo`).*

## Features

- **Home while playing:** the cover in a brass frame, the song's details,
  the controls (valve wheel and volume dial), more by the artist, and the
  queue in sections (your queue, the rest of the playlist, autoplay picks).
- **Your library:** playlists, Liked Songs, albums and artists. Make, rename,
  delete and pin playlists; like and unlike songs.
- **Search** for songs, then open their album or artist. On Home, just start typing.
- **Queue:** see what's next, jump to any song, remove or clear songs, and
  turn Spotify's autoplay on or off.
- **Playback:** scrub the progress bar; shuffle; repeat (off, all, one); a volume
  dial (drag or scroll); a mini player.
- **Keyboard shortcuts** for nearly everything (F1 lists them).
- **The Foundry look:**
  - Steam covers the window while the next song loads, so the switch is
    never seen. The beat is simulated at 112 bpm; no audio is analysed.
  - Pages ride in on a shaky, steam-driven conveyor belt that lurches with
    each piston stroke. A playlist's old page rides off at once and the belt
    runs empty while the songs load.
  - The machine trembles while music plays.
  - A pressure gauge shows what's happening.
  - It resizes cleanly down to 720 × 500.
- **Playback engine:** library data comes from
  [librespot](https://github.com/librespot-org/librespot), and audio is played by
  [Spotify Soloist](https://developer.spotify.com/documentation/soloist/concepts/overview),
  Spotify's official headless player.

## Download

Grab the zip from [Releases](https://github.com/RaroX0/music-engine/releases),
unzip it, and run `music-engine.exe --demo` to look around with no setup. To play your own
library you need Spotify Premium and the setup below; put your keys in a `.env` next to
`music-engine.exe` (start from the included `.env.example`). The zip's README walks
through it.

To publish a new release: push a version tag (`git tag v0.2.0`, then
`git push origin v0.2.0`). GitHub builds the app and attaches the zip
([workflow](.github/workflows/release.yml)). No keys go into the build.

## One-time setup (audio)

1. Create a Soloist API key on [developer.spotify.com](https://developer.spotify.com/documentation/soloist) (needs Premium).
2. Download [`soloist_release_windows_x86_64.zip`](https://soloist-builds.spotifycdn.com/soloist_release_windows_x86_64.zip)
   and extract it so `soloist.exe` is at `%LOCALAPPDATA%\music-engine\soloist\soloist.exe`
   (or set `SOLOIST_EXE` to its path). Soloist builds expire after 90 days; download a fresh one when it stops starting.
3. Put the key in `.env` in the repo folder or next to the exe (git ignores it; see `.env.example`): `SOLOIST_API_KEY=...`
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
cargo run -p rusty-app -- --preview-free  # the screen a non-Premium account sees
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

## Layout

| Crate | Role |
|---|---|
| `crates/models` | Core models (plain data) |
| `crates/repositories` | Raw data access traits + implementations |
| `crates/services` | Business logic on top of repository traits |
| `crates/spotify` | Spotify adapters: librespot sign-in + catalog, Soloist audio |
| `crates/api` | Internal API used by every front end |
| `crates/app` | GPUI desktop app (`music-engine.exe`) |
| `vendor/librespot-core` | librespot-core 0.8.0 patched not to quit on free accounts ([why](vendor/librespot-core/PATCHED.md)) |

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

## License

[MIT](LICENSE). `vendor/librespot-core` is librespot's own code, also MIT, by the
librespot contributors. Spotify, Soloist and the Spotify logo belong to Spotify and
aren't covered by this license.
