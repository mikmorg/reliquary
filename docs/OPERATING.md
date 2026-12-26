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

**Is it still running?** The server cannot email you that it is down. Point whatever watches your other services at `https://archive.example.org/health`, which answers `ok`.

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
scripts/release.sh 0.2.0
```

This makes the Windows installer and the Linux AppImage and prints the command that copies them to the server.

- **The signing key.** The first run makes a key in `~/.config/reliquary-release/`. Every installed app accepts updates signed with that key and nothing else. Keep a copy somewhere safe. If it is lost, no installed app can be updated again; if it is stolen, someone could put programs on your family's computers (they would also need your server).
- **Build the Linux version on the oldest system it has to run on.** It does not run on systems older than the one it was built on.
- **What a relative's Linux needs:** an ordinary desktop. It was tested on Debian 13 and Ubuntu 24.04. A very bare system may lack `libgpg-error0` or `libgles2`. The app shows itself by the clock where the desktop has such a place; it can always be opened from the menu.
- **To update everyone:** run the script with a higher version number and copy the result. Apps look every six hours and install when their window is closed.

**The Windows warning.** The installer is not signed with a certificate Windows knows. Most computers show "Windows protected your PC"; the person clicks *More info*, then *Run anyway*. A Windows 11 computer with Smart App Control switched on refuses it outright. A code-signing certificate solves both. Without one, plan to be there, or on the phone, for the installation.

## 3. Everyday

| To do this | Run |
|---|---|
| Invite someone | `reliquary invite "Maria"`, then send them the message it prints. It has your address, four words, and the same as a link. The words can also be read out on the phone. |
| Replace or add a computer | `reliquary invite "Maria" --new-computer` |
| See what needs a decision | `reliquary todo` |
| Decide | `reliquary yes 3` or `reliquary no 3 "reason"` |
| Someone else shares that computer | `reliquary invite "José"` as usual. They open it on the shared computer, and the app asks. |
| Bring back a removal | `reliquary undo 3` (within 30 days) |
| See how everyone is doing | `reliquary status` |
| Shut a computer out | `reliquary disconnect "Maria" "Old laptop"` |
| Edit the family-wide skip rules | `reliquary rules` |
| Copy someone's files out | `reliquary get "Maria" --to /some/folder`, with `--as-of 2026-12-01` or `--folder Pictures` if wanted |
| Check every stored file | `reliquary verify` |

With Docker, `get` can only write inside the data directory: use `--to /var/lib/reliquary/out`, find the files in `$RELIQUARY_DIR/out`, and delete that folder afterwards.

- **Guessing the four words** is not practical: there are ten million million combinations, the server takes at most ten tries a second, and it emails you when somebody makes many wrong ones.
- **When someone presses "Tell … something is wrong"**, an email arrives within a minute with what they wrote and how their app is doing. It names folders, never files.
- **A removal** covers the same folder on all of that person's computers. Copies in their other folders stay, and so does what someone else added.
- **Confirming a new computer matters.** Whoever opens that invitation gets everything the person ever added. Ask the person themselves, by voice, before you say yes.
- **A thirtieth of the archive is re-read every day** and compared with its fingerprint. If something is damaged you are told, and the computer it came from sends it again by itself if it still has it.
- **After ransomware or a mistake on someone's computer:** nothing that was sent before is touched, because computers can only add. Disconnect the computer, clean it, then either invite it back with `--new-computer` or use `reliquary get "Maria" --as-of <the day before>`.

## Trying the whole thing first

`e2e/run.py` plays a family through the system on one machine: the server, a proxy with HTTPS, a mail server and two Linux desktops, each in a container. A program at the mouse and keyboard uses the released app the way a relative would. It needs Docker, Python 3, OpenSSL and 4 GB of free disk, takes about ten minutes (more the first time, when it builds the containers), and leaves nothing behind but its container images.

```bash
scripts/release.sh 0.2.0 linux
sudo e2e/run.py              # --keep leaves it standing, to look around in
```

Among other things it does what "Off-site copy" above says: it throws the server's data away, rebuilds it from the copy, and checks that everyone still has everything.

## What it does not protect against

- **Files are not encrypted on the server.** Anyone who can read its disk can read them. If that matters, encrypt the disk.
- **You can see everything**, including what relatives share only with you. The app tells them so.
- **A relative whose computer already holds a file can learn whether the archive holds it too.** You decided this was acceptable. Someone with a connected computer who knows the exact fingerprint of a file could also claim it and fetch it.
