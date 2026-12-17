# Project rules for Spotify Rusty

These rules apply to anyone working on this repository: people and coding agents
alike. Read this file before making changes. If a rule here conflicts with a
direct request from the project owner, follow the owner and update this file.

## What we are building

A personal Spotify client for **Windows**, written in **Rust** with **GPUI**
for the interface and **librespot** for audio playback (Spotify Premium
required). Priorities, in order:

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

## UI rules

- Build with plain `gpui` elements for now. Adopt `gpui-component` once its
  release pairs cleanly with the `gpui` version we pin.
- Views read state from `api` and send intents back. No view mutates shared state directly.
- Colors, spacing and fonts come from the theme, never hardcoded in views.

## Workflow

- Work on a feature branch and open a pull request. Do not push to `main`.
- One logical change per PR. Describe what changed and how it was tested.
- Before opening a PR run: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.
- Update this file when an architectural rule changes.
