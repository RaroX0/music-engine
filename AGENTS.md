# Project rules for Spotify Rusty

These rules apply to anyone working on this repository: people and coding agents
alike. Read this file before making changes. If a rule here conflicts with a
direct request from the project owner, follow the owner and update this file.

## What we are building

A personal Spotify client for **Windows**, written in **Rust** with **GPUI**
for the interface, **librespot** for sign-in and catalog metadata, and
**Spotify Soloist** for audio playback (Spotify Premium required). Priorities, in order:

1. A daily driver that is nicer to use than the official app.
2. Customizability (themes, layout, shortcuts) without code changes.
3. Reusable playback so a self-hosted Discord bot can share the core later.

## Workspace layout

```
crates/
  models/        Core models. Plain data types, no I/O, no async.
  repositories/  Raw data access. One trait per aggregate + implementations.
  services/      Business logic. Uses repository traits, never concrete storage.
  spotify/       Spotify adapters: librespot for sign-in and catalog metadata,
                 Spotify Soloist (child process + local WebSocket) for audio.
                 Implements traits from repositories/services.
  api/           Internal API. The single entry point for every front end.
  app/           GPUI desktop app (binary). Presentation only.
```

### Dependency direction

Dependencies only point downward. Never add an upward or sideways edge.

```
app ──▶ api ──▶ services ──▶ repositories ──▶ models
         └───────(wiring only)──▶ repositories, spotify
```

- `models` depends on nothing in the workspace.
- `repositories` depends only on `models`.
- `services` depends on `models` and `repositories` (traits only).
- `api` depends on `services` and `models`, plus `repositories` only to wire
  concrete implementations into services (it is the composition root). It
  exposes queries and commands; business rules stay in `services`.
- `spotify` depends on `models`, `repositories` and `services` (to implement
  their traits). Only `api` may depend on it; no librespot type may appear in
  `api`'s public interface.
- `app` depends on `api` and `models`. It must not import `services` or
  `repositories` directly.
- Future front ends (Discord bot, CLI) depend on `api` exactly like `app` does.

### What goes where

| Layer | Contains | Must not contain |
|---|---|---|
| models | structs, enums, ids, value objects, `Duration` helpers | I/O, async, business rules, UI types |
| repositories | traits like `PlaylistRepository`, in-memory/SQLite/Web API impls, row ↔ model mapping | decisions, validation, caching policy |
| services | use cases: play, queue, search, library; validation; orchestration across repositories; the `Player` trait | SQL, HTTP, GPUI types |
| api | `Api` facade, request/response types, event stream, construction of the object graph | business rules, rendering |
| app | views, layout, theming, keybindings, calling `api` | storage access, business rules |

## Coding rules

- Rust stable (pinned in `rust-toolchain.toml`; GPUI 0.3 needs 1.100 or newer), edition 2024. Format with `cargo fmt`. `cargo clippy --workspace --all-targets -- -D warnings` must pass.
- Library crates return typed errors (`thiserror`). Only `app` may use `anyhow`.
- No `unwrap()` or `expect()` outside tests and `main`, unless the invariant is
  documented in a comment on that line.
- Repository and player abstractions are traits so services can be tested with
  in-memory fakes. Every service gets unit tests against fakes.
- Keep secrets out of the repo: no tokens, client secrets or credentials files.
  Credentials live in the OS credential store or a user config dir, never in git.
- Public items in `models`, `services` and `api` get a one-line doc comment.
- Prefer small, focused crates and modules over large files (aim under ~400 lines).
- `Cargo.lock` pins `vergen` to 9.0.x: newer releases break librespot-core's
  build script. Don't `cargo update` it without checking.
- Don't use librespot for audio: Spotify refuses its audio keys for many
  accounts (librespot #1649), including the owner's. Audio goes through Soloist.
- Blocking calls (anything touching Spotify) run on the GPUI background
  executor, never on the UI thread.
- New dependencies need a reason in the PR description. Prefer well-maintained crates.

## Spotify Web API rules

When building with the Spotify Web API on a Personal app:
- Use the app's confirmed tier. If the tier is unknown, start with Personal.
  If the tier affects what you can build, ask the developer to select the app
  and check its Web API tier at https://developer.spotify.com/dashboard.
  A Client ID alone doesn't identify the tier. Find the matching guide and
  spec at https://developer.spotify.com/llms.txt.
- Use the OpenAPI spec as the source of truth for paths, parameters and schemas:
  https://developer.spotify.com/reference/web-api/open-api-schema-personal.yaml
  Use only the endpoints in this spec. Others aren't available to Personal
  apps. Don't guess.
- Personal apps are for personal, non-commercial use. Only the app owner and
  up to 5 users added on the app's User Management page can use the app.
  Anyone else gets a 403, even after signing in successfully.
- Personal apps share request quotas across the developer account and also
  have rate limits. If the developer needs commercial use or a wider audience,
  point them to https://developer.spotify.com/business/apply and keep using
  the app's current tier while the application is pending.
- The app owner needs Spotify Premium, or every request returns 403. Users
  who sign in don't need Premium, except to control playback.
- For user data, use Authorization Code with PKCE, or Authorization Code if
  there's a secure backend. Use Client Credentials only for public data.
- Redirect URIs must use HTTPS, except loopback addresses like
  http://127.0.0.1:PORT/callback. Never use localhost or wildcards. Register
  loopback URIs with a port; with PKCE, any port works if the path matches.
  Tell the user the exact redirect URI to add, and how: open
  https://developer.spotify.com/dashboard, select their app, and add it under
  Redirect URIs in the app's settings.
- Request only the scopes the app needs.
- If the app needs the Client Secret, create a .env file with a placeholder and
  ask the user to add the secret there. Never ask the user to paste the secret
  into the chat, and never expose it client-side.
- Store tokens securely, refresh them, and re-authorize when the refresh fails.
- On a 429, check the reason field in the response body. If it's
  QUOTA_EXCEEDED, stop calling the affected endpoints and don't retry
  automatically. Otherwise, wait for the time in the Retry-After header and
  retry a few times at most. Cache responses to stay within the quota.
- On a 403, tell the user the likely cause: the user isn't on the allowlist,
  the app owner isn't Premium, a scope is missing, or (for playback) the
  user isn't Premium.
- Handle every documented HTTP error and show a clear message to the user.
- Follow the Developer Terms (https://developer.spotify.com/terms): store or
  cache Spotify content only as strictly necessary, and never use it to train
  or feed a machine learning or AI model.
- Attribute Spotify content with the Spotify logo, as described in the Design
  Guidelines (https://developer.spotify.com/documentation/design).

## UI rules

- Build with plain `gpui` elements for now. Adopt `gpui-component` once its
  release pairs cleanly with the `gpui` version we pin.
- Views read state from `api` and send intents back. No view mutates shared state directly.
- Colors, spacing and fonts come from the theme, never hardcoded in views.

## Spotify Web API

Search and Liked Songs call the Spotify Web API through the developer's own
app (`CLIENT_ID` in `.env`), treated as a **Personal** app. Code lives in
`crates/spotify/src/web.rs`. Today it uses only `GET /search` (limit 10, the
Personal maximum) and `GET /me/tracks` (scope `user-library-read`).

When building with the Spotify Web API on a Personal app:
- Use the app's confirmed tier. If the tier is unknown, start with Personal.
  If the tier affects what you can build, ask the developer to select the app
  and check its Web API tier at https://developer.spotify.com/dashboard.
  A Client ID alone doesn't identify the tier. Find the matching guide and
  spec at https://developer.spotify.com/llms.txt.
- Use the OpenAPI spec as the source of truth for paths, parameters and schemas:
  https://developer.spotify.com/reference/web-api/open-api-schema-personal.yaml
  Use only the endpoints in this spec. Others aren't available to Personal
  apps. Don't guess.
- Personal apps are for personal, non-commercial use. Only the app owner and
  up to 5 users added on the app's User Management page can use the app.
  Anyone else gets a 403, even after signing in successfully.
- Personal apps share request quotas across the developer account and also
  have rate limits. If the developer needs commercial use or a wider audience,
  point them to https://developer.spotify.com/business/apply and keep using
  the app's current tier while the application is pending.
- The app owner needs Spotify Premium, or every request returns 403. Users
  who sign in don't need Premium, except to control playback.
- For user data, use Authorization Code with PKCE, or Authorization Code if
  there's a secure backend. Use Client Credentials only for public data.
- Redirect URIs must use HTTPS, except loopback addresses like
  http://127.0.0.1:PORT/callback. Never use localhost or wildcards. Register
  loopback URIs with a port; with PKCE, any port works if the path matches.
  Tell the user the exact redirect URI to add, and how: open
  https://developer.spotify.com/dashboard, select their app, and add it under
  Redirect URIs in the app's settings.
- Request only the scopes the app needs.
- If the app needs the Client Secret, create a .env file with a placeholder and
  ask the user to add the secret there. Never ask the user to paste the secret
  into the chat, and never expose it client-side.
- Store tokens securely, refresh them, and re-authorize when the refresh fails.
- On a 429, check the reason field in the response body. If it's
  QUOTA_EXCEEDED, stop calling the affected endpoints and don't retry
  automatically. Otherwise, wait for the time in the Retry-After header and
  retry a few times at most. Cache responses to stay within the quota.
- On a 403, tell the user the likely cause: the user isn't on the allowlist,
  the app owner isn't Premium, a scope is missing, or (for playback) the
  user isn't Premium.
- Handle every documented HTTP error and show a clear message to the user.
- Follow the Developer Terms (https://developer.spotify.com/terms): store or
  cache Spotify content only as strictly necessary, and never use it to train
  or feed a machine learning or AI model.
- Attribute Spotify content with the Spotify logo, as described in the Design
  Guidelines (https://developer.spotify.com/documentation/design).

## Workflow

- Work on a feature branch and open a pull request. Do not push to `main`.
- One logical change per PR. Describe what changed and how it was tested.
- Before opening a PR run: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.
- Update this file when an architectural rule changes.
