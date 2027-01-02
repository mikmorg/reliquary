# Running Reliquary

For the organiser. Three parts: the server, the app for relatives, and the few commands you will use afterwards. Doing it for the first time? `docs/DEPLOY.md` is the checklist, in order.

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

Settings are in `reliquary.toml` in the data directory. The ones worth a look are `keep_free_gb` (uploads stop when less than this would be left; 50 by default), `review` (who looks over what is for the family) and `[mail]`. Try the mail settings with `reliquary test-mail`. Until mail is set up, messages to you collect in the `unsent` folder. `reliquary status` lists them until you delete the files. Run it every day until then: a request for help from a relative appears nowhere else. Restart the server after changing settings.

**`contact`: how relatives reach you when they are stuck.** One line, for example:

```toml
contact = "Call Mike on 01632 960123"
```

It is shown, after the word "Stuck?", on each relative's invitation page and in the app: in Help, on the steps for phone photos, while a new computer waits for your confirmation, and when the app can no longer connect. It is never shown on the front page or to anyone without an invitation, so a phone number there is seen only by people you invited. Leave it empty and none of this appears. It reaches the pages when the server is restarted, and each app the next time it is in touch.

**Reverse proxy.** Forward the public address to `127.0.0.1:8460` over HTTPS. For nginx:

```nginx
location / {
    proxy_pass http://127.0.0.1:8460;
    client_max_body_size 64m;          # pieces of 8 MB; the app copes with less, but slower
    proxy_request_buffering off;
    proxy_read_timeout 600s;
}
```

For **Nginx Proxy Manager**, which usually runs in a container and cannot reach `127.0.0.1` of the machine, use `deploy/compose.npm.yaml` as well; the settings to click are in `docs/DEPLOY.md`.

Do not put single sign-on in front of it. The computers sign in with their own keys and cannot fill in a login page.

**Is it still running?** The server cannot email you that it is down. Point whatever watches your other services at `https://archive.example.org/health`, which answers `ok`. It answers with an error (503) instead when the server runs but has not done its own work: part of the daily work (checking files, copying the catalogue, looking for silent computers, the summary) has missed a whole day, or an urgent message to you has waited a quarter of an hour for its email. Without `[mail]` it also does so for as long as anything but a daily summary lies unread in `unsent`, so a relative asking for help sets off your alarm; delete the message to clear it, and soon, because a second problem would not show meanwhile. `reliquary status` says what and why. To try the alarm: `reliquary test-mail` without mail settings, then delete the message. After the server itself was off for days this can last until the daily work has caught up.

**What is on the disk**

| In the data directory | What it is |
|---|---|
| `blobs/` | Every file once, unencrypted, named by its SHA-256. Never rewritten. |
| `catalogue.sqlite` | Who has which file, under what name, and who may see it |
| `catalogue-copies/` | A copy of the catalogue for each of the last 14 days |
| `rules.txt`, `reliquary.toml` | Skip rules and settings |
| `app/` | The installers and updates that relatives get |

**Off-site copy.** Copy `blobs/`, `catalogue-copies/`, `rules.txt` and `reliquary.toml`. Leave out `catalogue.sqlite` itself: a copy taken while it is in use may be broken, and that is what the daily copies are for. To restore, put everything back and copy the newest file from `catalogue-copies/` to `catalogue.sqlite`. Keep `scripts/rescue.py` beside the copy: with it, anyone can get the files out with Python alone.

**If you no longer can.** Print `docs/SUCCESSION.md`, fill it in by hand and give it to two people you trust.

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

**The Windows warning.** The installer is not signed with a certificate Windows knows. The browser may warn about the download, and most computers then show "Windows protected your PC"; the person clicks *More info*, then *Run anyway*. The invitation page shows pictures of both. A Windows 11 computer with Smart App Control switched on refuses the program outright, and offers no way round.

*What a certificate would change.* By Microsoft's own description (read on 2026-12-27), a code-signing certificate ends the refusal by Smart App Control and makes Windows name you as the publisher. It does not end "Windows protected your PC" or the browser's warning: those stay until many people have installed the same program, which a family never is. So with or without a certificate, plan to be there, or on the phone, for the installation. The invitation page says the same things either way.

*How to sign.* No certificate has been bought, and nothing here has been tried with a real one. What is built and tested is the part around it: the release script signs every Windows file when it is given a command to sign with.

```bash
RELIQUARY_SIGN_COMMAND="$HOME/.config/reliquary-release/sign-windows %1" scripts/release.sh 0.2.0
```

- Start from `scripts/sign-windows.example.sh`: copy it out of the repository, fill in what your certificate needs, and keep any PIN or password in that copy, never in the variable. The command is run nine times for each build (the program, its helpers, the uninstaller, the installer) and must sign the file it is given in place.
- Every signature needs a timestamp. Without one, the installer stops counting as signed on the day the certificate runs out.
- Never change a signed file afterwards, and do not sign the installer again by hand: installed apps accept an update only if it is exactly the file the release script made.
- To check: `osslsigncode verify -in dist/app/Reliquary-setup.exe`, or on Windows the file's Properties, "Digital Signatures". The release script checks too when `osslsigncode` is installed, and stops if the installer came out unsigned.
- `bash app/tests/signing.sh` tries all of this with a certificate it makes itself and throws away. That proves the script, not what Windows will say.

*What one person can get*, as read on the sellers' pages on 2026-12-27. Prices and conditions change; check before buying. Sellers no longer hand out a certificate as a file: the key stays on a token they send you, or with them.

- Microsoft Artifact Signing: for individuals only in the United States and Canada. A monthly fee, and no hardware.
- A certificate for an individual from a certificate authority, with the key on a token or in their cloud (SSL.com and Certum offer these).
- The more expensive "EV" kind buys nothing extra for this.

## 3. Everyday

| To do this | Run |
|---|---|
| Invite someone | `reliquary invite "Maria"`, then send them the message it prints. It has your address, four words, and the same as a link. The words can also be read out on the phone. |
| Replace or add a computer | `reliquary invite "Maria" --new-computer` |
| See what needs a decision | `reliquary todo` |
| Look over what is new for the family | `reliquary review`; see "Looking over" below |
| Decide | `reliquary yes 3` or `reliquary no 3 "reason"` |
| Someone else shares that computer | `reliquary invite "José"` as usual. They open it on the shared computer, and the app asks. |
| Bring back a removal | `reliquary undo 3` (within 30 days) |
| See how everyone is doing | `reliquary status`. For each computer: when it was last in touch, how many items are safe, and how many are waiting for their OK, held back or unreadable. Where items are waiting it also says since when: `40 waiting for their OK, the oldest since 12 December`. Until mail is set up, it also names the messages waiting for you in `unsent`. `OVERDUE` marks a computer that has been quiet for longer than is usual for it: twice its usual gap, at least three days, or a week while too little is known. `NEEDS ATTENTION` lists work the server could not do. |
| Shut a computer out | `reliquary disconnect "Maria" "Old laptop"` |
| Edit the family-wide skip rules | `reliquary rules` |
| Copy someone's files out | `reliquary get "Maria" --to /some/folder`, with `--as-of 2026-12-01` or `--folder Pictures` if wanted. A second folder of the same name on one computer goes in `Pictures (2)`. |
| Check every stored file | `reliquary verify` |

With Docker, `get` can only write inside the data directory: use `--to /var/lib/reliquary/out`, find the files in `$RELIQUARY_DIR/out`, and delete that folder afterwards.

### Looking over what is for the family

What relatives keep "for the whole family" waits for you before any other relative is shown that it exists. It is stored and safe from the first moment, and whoever added it can get it back. What is "only me and you" has nothing to wait for and is not listed.

```
reliquary review                          # numbered batches, those with a telling name or kind first
reliquary review look 4 --to /tmp/look    # a page to look batch 4 over on, and copies; delete the folder afterwards
reliquary review show 4                   # the family may see it ("show harmless": every batch without a remark)
reliquary review keep 5                   # it stays between that person and you
reliquary review keep 4 --only 3,7-9      # only these things in batch 4 do; the others still wait
reliquary review kept                     # what you kept, to change your mind
```

**Looking:** open `index.html` in that folder with a browser. It shows a small picture of each thing with its place in the batch. Tick what should not be for everyone, and the page writes the commands for you at the bottom: first `keep … --only …`, then `show …` for the rest. The page decides nothing by itself and asks nobody on the internet for anything. Press a picture to see it in full; films open the same way. For a large batch, or to carry the folder to another computer, `--small` leaves the full copies out, and `--only 1-200` takes a part at a time.

With Docker, use `--to /var/lib/reliquary/look`. Only the archive itself may read what it writes there, so take the folder out to look at it:

```
sudo cp -r "$RELIQUARY_DIR/look" ~/look && sudo chown -R "$USER" ~/look    # then open ~/look/index.html
sudo rm -r "$RELIQUARY_DIR/look" ~/look                                     # when you have looked
```

- **What gets a remark:** a name with a word like "private", "bank" or "passport", anything that is not a picture, video or sound, scans and screenshots, and a file the same person keeps to themselves elsewhere. This goes by names. What a picture shows, only looking can tell: yours, or Claude's.
- **A number stands for exactly what was listed,** and each thing in it keeps its place. When something new arrives, the batch gets a new number, so nothing you have not seen goes along. A file that was only renamed keeps your decision. Where a page shows only part of a batch, its `show` for the rest ends in `--undecided`: it leaves alone what you have decided since. What you ticked is named by you, and changes whatever was decided before; so make a new page rather than use an old one.
- **What you decided about a single thing stays** when you decide about the rest of its batch, and when you take that back. Only naming it again changes it: `reliquary review show 4 --only 3`. You can also show it from the list of `reliquary review kept`.
- **Keeping something keeps it everywhere that person added it:** under another name, in another folder, on another computer, and also if it turns up there later or comes back after a removal. Taking a `keep` back, or showing one of them, goes for all of them too. If somebody else added the same and the family may see theirs, `keep` says so.
- **Keeping is not deleting, and the person is not told.** Tell them yourself. If they want it gone altogether, they ask for its removal in the app.
- The daily email mentions what waits, at most once a week; `reliquary status` always does.
- There is no place yet where the family can look at each other's things. Until there is, all that depends on this is whether a report says "some were added by Maria".
- After an update from a version without this, everything already kept for the family waits once.

### Letting Claude look over a collection

Everything is looked over by hand unless you say otherwise, one collection at a time:

```
reliquary review auto "Maria" "Pictures"      # Claude looks over the pictures, those waiting now included
reliquary review by-hand "Maria" "Pictures"   # you do it again; what the family may already see stays so
```

A collection is one folder a relative looks after. If they have a folder of that name on two computers, both are meant. `reliquary review` lists at its end what is on automatic.

- **What you need:** a key from https://platform.claude.com, in `reliquary.toml` under `[claude]` as `key = "…"`, or in the environment as `ANTHROPIC_API_KEY`. Restart the server afterwards. Without a key these pictures only wait. An installation from before this has no `[claude]` in its file: add the line `[claude]` with the key under it, at the end.
- **What happens:** a picture Claude finds fine is let through. One it is unsure of waits for you with its reason, such as "(Claude: a bank card)". So does everything when Claude gives no clear answer, declines, or cannot be reached; `reliquary status` and the daily email say when it cannot. An answer usually comes within the hour, at most within a day.
- **What stays with you, also on automatic:** everything with a remark by its name (it is not sent), videos and sound, and pictures in a format Claude cannot be shown, such as a camera's raw files. iPhone pictures (HEIC) need the package `libheif-examples`; the Docker image has it.
- **What leaves your house:** a copy of each picture, at most 1,024 pixels wide or high, without its name, without the date and place the camera wrote into it, and without saying whose it is. It goes to Anthropic, the company behind Claude. The server deletes the request there as soon as it has the answers, but Anthropic can keep what it was sent for longer: with the model set here, 30 days. Read their terms before you switch this on. Nothing from a collection you look over by hand goes there, and nothing that is only between a person and you.
- **The relative is told.** Their app says once that Claude looks over that folder, and says so on the folder, in its report and under "Who can see my things?". It cannot ask them first, so tell them yourself before you switch it on.
- **The relative can say no.** In their app they can choose that only you look over a folder, a folder inside it or a single file. Those are never sent, wherever else the same picture is, and wait for you with the remark "its owner asked that only you look at it". You cannot override it; only they can take it back.
- **What it costs:** by an estimate, not a measurement, about half a US cent for a picture, so some 50 dollars for the first 10,000. `most_a_day` (500) limits how many go out in a day; the rest follow on the next days. The same picture is never paid for twice. `model` names the model; a smaller one costs much less and judges less well. Set a spending limit at Anthropic as well.
- **It makes mistakes.** Nobody has yet measured how many with a family's pictures. `reliquary review by-claude` lists what it let through and you have not looked at, in numbered batches like the others. Look at them in the beginning, take back what should not be there (`keep 9 --only 3`), and say `show 9` when a batch is fine: then it is not listed any more. What you took back is not let through again. `reliquary status` says how many there are.

### Good to know

- **Guessing the four words** is not practical: there are ten million million combinations, the server takes at most ten tries a second, and it emails you when somebody makes many wrong ones.
- **When someone presses "Tell … something is wrong"**, an email arrives within a minute with what they wrote and how their app is doing. It names folders, never files.
- **The daily email also says who seems stuck**, each at most once in 30 days while it stays true:
  - `Maria has 40 items waiting for their OK on the computer "Laptop", the oldest for two weeks. They are not in the archive until Maria says yes in the app. A call from you may help.` This comes when someone who has added things before has left new ones waiting for two weeks or more.
  - `Ana joined 5 days ago and has added nothing yet. A call from you may help.` Where her computer has said so, it adds how many items are waiting there for her OK.
  - Either line adds when the computer was last in touch, if that is more than two days ago. The app reminds the person too, on their computer, after one week and after three. It knows no email address of theirs, so nobody but you can reach them any other way.
  - You are told how many items wait and for how long, never their names.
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

**The other tests**, for whoever changes the code (the commands are in `CLAUDE.md`):

| Test | What it tries |
|---|---|
| `cargo test` | The server, the app's engine and whole scenarios between them |
| `app/tests/ui.mjs` | The window, in a browser, at two widths |
| `app/tests/app.mjs` | The desktop app itself on Linux |
| `app/tests/installer.sh` | The Windows installer under Wine, including the "Family archive" picture it leaves on the desktop |
| `app/tests/update.sh` | That an app updates itself, and refuses an update signed with another key |
| `app/tests/movein.sh` | The released Linux app, from invitation to menu entry |
| `app/tests/signing.sh` | That the release script signs the Windows installer when given a command, with a throwaway certificate. Needs `osslsigncode`. |

## What it does not protect against

- **Files are not encrypted on the server.** Anyone who can read its disk can read them. If that matters, encrypt the disk.
- **You can see everything**, including what relatives share only with you. The app tells them so.
- **A relative whose computer already holds a file can learn whether the archive holds it too.** You decided this was acceptable. Someone with a connected computer who knows the exact fingerprint of a file could also claim it and fetch it.
