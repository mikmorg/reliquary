# Running Reliquary

For the organiser. Three parts: the server, the app for relatives, and the few commands you will use afterwards.

## 1. The server

It needs a Linux machine or container with the archive's disk, and your existing reverse proxy in front. It makes no outgoing connections except for email.

**With Docker**

```bash
export RELIQUARY_DIR=/srv/reliquary            # on the archive's disk
sudo install -d -o 8460 -m 700 $RELIQUARY_DIR
docker compose -f deploy/compose.yaml build
docker compose -f deploy/compose.yaml run --rm reliquary reliquary init --url https://archive.example.org --organiser "Your name"
docker compose -f deploy/compose.yaml up -d
alias reliquary='docker exec -it reliquary reliquary'
```

**Without Docker:** `cargo build --release -p reliquary-server`, then follow the comments in `deploy/reliquary.service`.

Settings are in `reliquary.toml` in the data directory. The ones worth a look are `keep_free_gb` (uploads stop when less than this would be left; 50 by default) and `[mail]`. Try the mail settings with `reliquary test-mail`. Until mail is set up, messages to you collect in the `unsent` folder. Restart the server after changing settings.

**Reverse proxy.** Forward the public address to `127.0.0.1:8460` over HTTPS. For nginx:

```nginx
location / {
    proxy_pass http://127.0.0.1:8460;
    client_max_body_size 64m;          # pieces of 8 MB; the app copes with less, but slower
    proxy_request_buffering off;
    proxy_read_timeout 600s;
}
```

Do not put single sign-on in front of it. The computers sign in with their own keys and cannot fill in a login page.

**What is on the disk**

| In the data directory | What it is |
|---|---|
| `blobs/` | Every file once, unencrypted, named by its SHA-256. Never rewritten. |
| `catalogue.sqlite` | Who has which file, under what name, and who may see it |
| `catalogue-copies/` | A copy of the catalogue for each of the last 14 days |
| `rules.txt`, `reliquary.toml` | Skip rules and settings |
| `app/` | The installers and updates that relatives get |

**Off-site copy.** Copy `blobs/`, `catalogue-copies/`, `rules.txt` and `reliquary.toml`. Leave out `catalogue.sqlite` itself: a copy taken while it is in use may be broken, and that is what the daily copies are for. To restore, put everything back and copy the newest file from `catalogue-copies/` to `catalogue.sqlite`.

## 2. The app

Build it on a Linux machine with Rust, Node 22 and, for Debian or Ubuntu, these packages:

```bash
sudo apt install libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev build-essential patchelf file \
                 gcc-mingw-w64-x86-64 g++-mingw-w64-x86-64 nsis
rustup target add x86_64-pc-windows-gnu
scripts/release.sh 0.1.0
```

This makes the Windows installer and the Linux AppImage and prints the command that copies them to the server.

- **The signing key.** The first run makes a key in `~/.config/reliquary-release/`. Every installed app accepts updates signed with that key and nothing else. Keep a copy somewhere safe. If it is lost, no installed app can be updated again; if it is stolen, someone could put programs on your family's computers (they would also need your server).
- **Build the Linux version on the oldest system it has to run on.** It does not run on systems older than the one it was built on.
- **To update everyone:** run the script with a higher version number and copy the result. Apps look every six hours and install when their window is closed.

**The Windows warning.** The installer is not signed with a certificate Windows knows. Most computers show "Windows protected your PC"; the person clicks *More info*, then *Run anyway*. A Windows 11 computer with Smart App Control switched on refuses it outright. A code-signing certificate solves both. Without one, plan to be there, or on the phone, for the installation.

## 3. Everyday

| To do this | Run |
|---|---|
| Invite someone | `reliquary invite "Maria"`, then send them the link it prints |
| Replace or add a computer | `reliquary invite "Maria" --new-computer` |
| See what needs a decision | `reliquary todo` |
| Decide | `reliquary yes 3` or `reliquary no 3 "reason"` |
| Bring back a removal | `reliquary undo 3` (within 30 days) |
| See how everyone is doing | `reliquary status` |
| Shut a computer out | `reliquary disconnect "Maria" "Old laptop"` |
| Edit the family-wide skip rules | `reliquary rules` |
| Copy someone's files out | `reliquary get "Maria" --to /some/folder`, with `--as-of 2026-12-01` or `--folder Pictures` if wanted |
| Check every stored file | `reliquary verify` |

With Docker, `get` can only write inside the data directory: use `--to /var/lib/reliquary/out`, find the files in `$RELIQUARY_DIR/out`, and delete that folder afterwards.

- **Confirming a new computer matters.** Whoever opens that invitation gets everything the person ever added. Ask the person themselves, by voice, before you say yes.
- **A thirtieth of the archive is re-read every day** and compared with its fingerprint. If something is damaged you are told, and the computer it came from sends it again by itself if it still has it.
- **After ransomware or a mistake on someone's computer:** nothing that was sent before is touched, because computers can only add. Disconnect the computer, clean it, then either invite it back with `--new-computer` or use `reliquary get "Maria" --as-of <the day before>`.

## What it does not protect against

- **Files are not encrypted on the server.** Anyone who can read its disk can read them. If that matters, encrypt the disk.
- **You can see everything**, including what relatives share only with you. The app tells them so.
- **A relative whose computer already holds a file can learn whether the archive holds it too.** You decided this was acceptable. Someone with a connected computer who knows the exact fingerprint of a file could also claim it and fetch it.
