# Reliquary

Keeps a family's photos, videos and papers safe at home. Relatives install a small app; it finds or is given folders, shows what it would add, and sends only what they agree to. The organiser runs one program on a home server.

- **What it is for, in the owner's words:** `docs/BRIEF.md`
- **How the app behaves, and why:** `docs/CLIENT.md`
- **Setting it up and running it:** `docs/OPERATING.md`
- **If the organiser no longer can:** `docs/SUCCESSION.md`, to print and fill in, and `scripts/rescue.py`, which gets every file out without this program

| Part | Where |
|---|---|
| What client and server agree on: protocol, kinds of file, skip rules | `crates/common` |
| The server and the organiser's command (`reliquary`) | `crates/server` |
| Everything the app does, without a window | `crates/client` |
| The desktop app: window, tray, updates | `app` |
| The same window in a browser, for development | `crates/devbridge` |
| The whole system in containers, used by mouse and keyboard | `e2e` |

`docs/adr`, `docs/research`, `docs/spec`, `docs/design` and `spikes` belong to an earlier, set-aside design and are kept for history.
