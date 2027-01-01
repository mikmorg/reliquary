# Putting it into use: the checklist

For the first real installation, behind Nginx Proxy Manager, with email and the off-site copy still to come. `docs/OPERATING.md` has the reasons and everything else. The proxy settings and the commands below were tried on 2026-12-29 with Nginx Proxy Manager 2.17.1: a 200 MB film and 30 photos sent and brought back unchanged, over HTTPS with HTTP/2.

Replace `archive.example.org`, `/srv/reliquary` and `/mnt/second` with your own.

## 1. The update key and the app

On a Linux machine you will still have in a few years (packages: `docs/OPERATING.md`, "The app"):

- [ ] `scripts/release.sh 0.2.0`. The first run makes the key in `~/.config/reliquary-release/`.
- [ ] **Copy that folder to two safe places now**, such as a password manager and a USB stick. Without the key, no installed app can ever be updated.
- [ ] Use only installers made this way. Ones built anywhere else trust another key and would refuse all your updates.

## 2. The server

- [ ] `docker network ls` shows which network Nginx Proxy Manager is on, often `npm_default` or similar.
- [ ] In the repository, write `deploy/.env` (git ignores it):

  ```
  COMPOSE_FILE=compose.yaml:compose.npm.yaml
  RELIQUARY_DIR=/srv/reliquary
  NPM_NETWORK=npm_default
  TZ=Europe/London
  ```

- [ ] Then:

  ```bash
  cd deploy
  sudo install -d -o 8460 -m 700 /srv/reliquary      # on the archive's disk
  docker compose build
  docker compose run --rm reliquary reliquary init --url https://archive.example.org --organiser "Mike"
  sudo nano /srv/reliquary/reliquary.toml            # set contact = "Call Mike on …"
  sudo cp ../dist/app/* /srv/reliquary/app/ && sudo chown -R 8460:8460 /srv/reliquary/app
  docker compose up -d
  alias reliquary='docker exec -it reliquary reliquary'     # and into ~/.bashrc
  ```

**If the proxy runs on another machine,** leave `COMPOSE_FILE` and `NPM_NETWORK` out, and in `compose.yaml` change `127.0.0.1:8460:8460` to `<this machine's address at home>:8460:8460`. That stretch is not encrypted, so only do it on a network you trust.

## 3. Nginx Proxy Manager

*Hosts → Proxy Hosts → Add Proxy Host*:

| Tab | Setting |
|---|---|
| Details | Domain `archive.example.org`; scheme `http`; forward to `reliquary`, port `8460` (or the other machine's address) |
| Details | Access List: **Publicly Accessible**. A password here locks every relative's computer out. |
| Details | Cache Assets: off. Block Common Exploits: on is fine. Websockets: not needed. |
| SSL | Your certificate; Force SSL and HTTP/2 on |
| Custom configuration (Advanced) | the three lines below |

```nginx
client_max_body_size 64m;
proxy_request_buffering off;
proxy_read_timeout 600s;
```

It works without the three lines too. With them, uploads go straight to the archive instead of being written to the proxy's disk first.

- [ ] From a phone with its wifi off: `https://archive.example.org/health` answers `ok`.
- [ ] Your usual monitoring watches that address, and alarms on anything but a 200 answer. This is the only alarm that reaches you without email. Try it: `reliquary test-mail`, wait for the alarm, then delete the message from `unsent/`.

## 4. Until email is set up: look every day

**Nothing reaches you by itself, except through the monitoring of step 3.** Everything the server would have emailed is put in a folder instead. While anything urgent lies there unread, `/health` answers with an error. A relative who asks for help is told "Mike has been told", which is only true if that alarm reaches you or you look.

```bash
reliquary status                             # names every unread message: help requests, new computers, warnings
sudo sh -c 'cat /srv/reliquary/unsent/*'     # the messages in full
reliquary todo                               # what needs a yes or no; help requests are NOT in here
```

- [ ] Delete what you have read from `unsent/`. Until you do, `reliquary status` keeps listing it. It is not sent again later.
- [ ] Set up `[mail]` before inviting anyone you do not talk to most days.

## 5. A second copy, until the off-site one is decided

People's own files stay where they are, so during a trial the archive is itself the second copy. It stops being only that as soon as somebody's computer dies. Until there is an off-site copy, use another disk (with a Linux file system: ext4, xfs or the like). It does not help against fire or theft.

Every night, as root (cron), after the server's own daily work:

```bash
rsync -a /srv/reliquary/{blobs,catalogue-copies,rules.txt,reliquary.toml} /mnt/second/reliquary/
```

Needs bash because of the `{…}`. There is deliberately no `--delete`: a mistake in the archive then does not empty the copy. Whatever was removed at someone's request therefore stays in the copy until you clear it.

**The rehearsal.** This starts the archive from the copy, without a network and without touching either the copy or the real one:

```bash
reliquary daily                              # a fresh copy of the catalogue; then run the rsync above
copy=/mnt/second/reliquary; try=$copy-try
sudo cp -al $copy $try                       # links, so it takes no room
sudo install -o 8460 -m 600 "$(sudo ls -d $copy/catalogue-copies/* | sort | tail -1)" $try/catalogue.sqlite
sudo chown 8460 $try
docker run --rm --network none -v $try:/var/lib/reliquary reliquary reliquary verify
docker run --rm --network none -v $try:/var/lib/reliquary reliquary reliquary status
sudo rm -rf $try
```

- [ ] `verify` says "0 wrong", and `status` shows the same people and numbers as the real one.
- [ ] Do it again after the first relative has joined.

## 6. The trial

- [ ] `reliquary invite "Mike"`, and use it yourself for a week, on a real Windows computer. Note what the browser and Windows say about the installer.
- [ ] Try photos from an iPhone through iCloud for Windows. This has never been tried with a real library.
- [ ] Then one relative. Watch, and do not help unless asked.

**Before inviting everyone:** email works (`reliquary test-mail`), the off-site copy runs, the rehearsal was done from it, and `docs/SUCCESSION.md` is printed, filled in and with two people.
