# librespot-core 0.8.0, patched for Music Engine

This is the published `librespot-core` 0.8.0 crate
(https://github.com/librespot-org/librespot, MIT licence), unchanged except
for one thing in `src/session.rs`, `Session::check_catalogue`:

- **Upstream:** when a non-Premium account signs in, it logs an error and
  calls `std::process::exit(1)`, so the whole app closes without a word.
- **Here:** it only logs the error. The account type is still stored in the
  session's user attributes; Music Engine reads it after connecting and shows
  a screen explaining that Premium is needed.

When upgrading librespot, re-apply this change (or drop this folder and the
`[patch.crates-io]` entry if upstream stops exiting).

Also, so builds stay quiet: the now-unused `process::exit` import is removed,
and `src/lib.rs` allows two upstream warnings (`deprecated`,
`unfulfilled_lint_expectations`) that crates.io dependencies would have hidden
automatically.
