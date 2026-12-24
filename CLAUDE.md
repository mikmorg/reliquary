# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

**Read `docs/BRIEF.md` first** (what the owner asked for, in the owner's terms), then `docs/CLIENT.md` (how the app behaves and why). Where anything else conflicts with the brief, the brief wins. `docs/OPERATING.md` is for whoever runs it.

## Commands

```bash
cargo test                                      # common, server and client; about 40 s
cargo test -p reliquary-client --test family holding_back      # one end-to-end scenario by name
cargo test -p reliquary-server --test crash     # kill -9 while computers send
cargo clippy --all-targets

cargo build && node app/tests/ui.mjs wide       # the real window, engine and server in a browser (also: narrow)
cargo build -p reliquary-app && xvfb-run -a dbus-run-session node app/tests/app.mjs     # the desktop app itself
xvfb-run -a bash app/tests/installer.sh         # Windows installer under Wine; build it first
xvfb-run -a dbus-run-session bash app/tests/update.sh          # self-update, genuine and forged; slow

cargo check -p reliquary-client --target x86_64-pc-windows-gnu # most relatives use Windows: check it after touching platform code
RELIQUARY_WINE=1 xvfb-run -a node app/tests/ui.mjs wide        # the Windows engine through the whole window test
xvfb-run -a dbus-run-session bash app/tests/movein.sh          # the released AppImage, from invitation to menu entry
scripts/release.sh 0.2.0                        # signed installers for both systems, into dist/app
```

To try it by hand: `cargo run --bin reliquary -- --data /tmp/r init --url http://127.0.0.1:8460 --organiser Me`, then `serve` and `invite`; and `cargo run -p reliquary-devbridge -- /tmp/app /tmp/home app/ui 8470`, where `/tmp/home` stands in for a home directory.

`cargo test` and `cargo build` leave out the desktop shell (`app/src-tauri`), which needs WebKitGTK; name it with `-p reliquary-app`.

## How it fits together

- **`crates/client` is the app; `app/` is a thin shell.** The window calls one function, `Engine::call(what, args)`, and draws the answer. Decisions belong in the engine, where the `family` tests can reach them. The same window runs in the desktop app and in `devbridge`.
- **A file's life** is the `state` column in the client's index (`index::st`): skipped, unreadable, cloud, settling, check, new, known, queued, safe. Whether it is held back is a separate column, because it must survive changes of state. `scan` moves files up to new/known, `send::accept` to queued, and only the server's answer to safe.
- **Threads:** one looks, one sends, one fetches, one keeps house. Each has its own database connection; `Live` holds what is not stored. Never take the database lock while holding `live`.
- **The server stores each content once** (`store.rs`), and records in `sightings` who has it, under what name, and who may see it. Content is confirmed only after file, directory and catalogue are flushed.
- **The organiser's command works on the data directory directly**, not over HTTP.

## Rules that must keep holding

Each has a test; do not weaken one to make a change fit.

- Nothing but hashes leaves a computer before the person has agreed to that folder, and nothing newer than the report they saw goes with it.
- The app never changes, moves or deletes a person's files. Getting back never overwrites.
- "Safe" is said only after the server has confirmed it. Computers can add, never remove or rewrite.
- A folder that cannot be reached is "not connected", never "everything was deleted".
- Held-back names never reach the server.
- A computer that joins as someone who already has things gets nothing until the organiser confirms it.
- Updates are installed only if signed with the key the app was built with.

Words shown to relatives are plain and kind, say whether anything is lost, and promise no more than is true. The two sharing levels are not encryption, and the app must never suggest that they are.

## Not built, on purpose

Phone apps (store fees), Google's photo chooser (needs the owner's own Google project), browsing what others shared, encryption against the organiser. Windows code signing is undecided.

## History

`docs/adr`, `docs/research`, `docs/spec`, `docs/design`, `docs/security` and `spikes` belong to an earlier design (cloud staging, client-side encryption) that the owner set aside on 2026-12-22. Keep them, but do not follow them.
