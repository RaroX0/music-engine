# Music Engine

A steampunk music player for Spotify, for Windows. Not affiliated with or
endorsed by Spotify.

## Try it first

Run the demo; it needs no setup and no account:

```
music-engine.exe --demo
```

(Or make a shortcut to `music-engine.exe` and add ` --demo` after it.)

## Play your own library

You need **Spotify Premium**: Spotify only lets Premium accounts play through
apps like this one. The setup is once only.

1. **Make a developer app.** Sign in at
   https://developer.spotify.com/dashboard, create an app, tick **Web API**,
   and add `http://127.0.0.1:8898/login` under **Redirect URIs**.
2. **Get a Soloist API key** (Spotify's official player for apps):
   https://developer.spotify.com/documentation/soloist
3. **Download Soloist**:
   https://soloist-builds.spotifycdn.com/soloist_release_windows_x86_64.zip
   and extract it so the file is at
   `%LOCALAPPDATA%\music-engine\soloist\soloist.exe`.
   Soloist builds expire after 90 days; download a fresh one when it stops
   starting.
4. **Add your keys.** Rename `.env.example` (next to `music-engine.exe`) to
   `.env` and fill in `SOLOIST_API_KEY` and `CLIENT_ID`.
5. **Start `music-engine.exe`.** Your browser opens to sign in to Spotify
   (twice the first time). Then open Spotify on your phone or PC, tap the
   devices icon and pick **Music Engine** once; after that it connects on its
   own.

Windows may warn that the app is from an unknown publisher (it isn't
code-signed). Choose **More info → Run anyway** if you trust the download.

More: https://github.com/RaroX0/music-engine
