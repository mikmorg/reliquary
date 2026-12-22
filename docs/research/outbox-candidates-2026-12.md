# Fact-check: "family outbox" candidates (2026-12-22)

No project files were modified. Everything below was read from docs or source at the stated tag (git clone / raw.githubusercontent.com); nothing was run live. App-store pages and GitHub issues were not readable, so store facts come from search extracts and are marked.

## What changes the picture

- **No candidate A–E is a ready one-way outbox on all four platforms with cross-family hash skip.**
- **Syncthing is the only one that natively avoids re-sending data another relative already sent** (cross-folder block reuse, verified in source). But a device delete does reach a receive-only server.
- **Nextcloud cannot answer "do you have this hash?"**, and its desktop client has no upload-only mode.
- **Immich v4 has per-user workflows** that can add every upload to an album; its hash check is still per user.
- **copyparty** (not on your list) is the closest existing "outbox with hash skip".

## A. Nextcloud (server 35.0.4, desktop 35.0.6, Android 35.0.2, iOS 35.3.2)

1. **VERIFIED, name outdated.** Advanced permissions set Read/Write/Create/Delete/Share to allow or deny per user, group or team, so "create allowed, delete denied" is possible. In groupfolders 23.0.3 the app is called "Group folders" again; "Team folders" is now a separate folder bound 1:1 to a team. Deny Write as well, or files can be overwritten. https://github.com/nextcloud/groupfolders/blob/v23.0.3/README.md
2. **VERIFIED.**
   - Android: auto-upload per chosen folder, including custom folders; the original is kept, moved or deleted locally. A share-sheet uploader exists. https://github.com/nextcloud/android/blob/stable-35.0.2/app/src/main/res/values/strings.xml
   - iOS: "Upload from" camera roll, albums, smart albums or multiple albums, photos and videos only. `Share.appex` exists. https://github.com/nextcloud/ios (master, `Localizable.strings`)
   - Upload-only is implied by the "locally delete uploaded files" options, not stated outright.
3. **VERIFIED: two-way only.** The docs show no upload-only mode; forum threads (search extract) say the same. With delete denied, a local delete is undone: the client logs "Not allowed to remove, restoring" and downloads the file again. It also syncs everyone else's files down. https://github.com/nextcloud/desktop/blob/v35.0.6/src/libsync/discovery.cpp
4. **VERIFIED.** Clients use Login Flow v2: login happens in the browser and the client gets an app password, so OIDC via user_oidc 8.13.0 (supports NC 29–36) works. https://github.com/nextcloud/documentation/blob/master/developer_manual/client_apis/LoginFlow/index.rst
5. **WRONG: no pre-check.** `oc:checksums` is selectable but not searchable in WebDAV SEARCH, and `OC-Checksum` on PUT is stored without validation. I found no server-side dedup app, only duplicate finders (search extract). https://github.com/nextcloud/documentation/blob/master/developer_manual/client_apis/WebDAV/search.rst
6. **VERIFIED.** Windows updates silently at next launch but needs administrator rights. Linux is an official AppImage that only notifies. https://github.com/nextcloud/documentation/blob/master/user_manual/desktop/autoupdate.rst

## B. Syncthing (v2.2.0)

1. **WRONG as a safety assumption.** A receive-only folder applies all changes from the cluster, deletes included, so a device delete removes the server copy. Protection needs server-side versioning (trash can with `cleanoutDays=0`, which keeps one copy per name) or an archive job; `ignoreDelete` is "not recommended". https://docs.syncthing.net/users/foldertypes.html
2. **VERIFIED.** `copyBlock` looks in the current file, then the same folder, then every other folder with block indexing on. Docs: blocks are reused "even in different folders". Only files currently in a Syncthing folder on the server count, not `.stversions` or an archive. https://github.com/syncthing/syncthing/blob/v2.2.0/lib/model/folder_sendrecv.go
3. **Mostly VERIFIED.**
   - Auto-upgrade is on by default, checked every 12 hours; APT builds have it off. https://docs.syncthing.net/users/releases.html
   - Windows: SyncTrayzor v2.2.0 (installer, winget, auto-update) and Syncthing Tray v2.1.10 (bundled Syncthing, signed updater), both listed in the official docs.
   - Android: Syncthing-Fork v2.2.0.2 is on F-Droid and GitHub only, not Google Play. https://raw.githubusercontent.com/researchxxl/syncthing-android/main/README.md
   - iOS (search extracts): Möbius Sync is free up to 20 MB, then a $4.99 in-app purchase. Synctrain is free, and its listing says not to use it for backup. iOS decides when background sync runs.
4. **VERIFIED.** `GET /rest/stats/device` gives `lastSeen`; `GET /rest/db/completion?folder=&device=` gives `completion`, `needBytes`, `needItems`; `GET /rest/stats/folder` gives `lastScan` and `lastFile.at`. `lastSeen` means connected, not backed up. https://docs.syncthing.net/rest/stats-device-get.html
5. **VERIFIED.** Global discovery plus relays need no VPN or port forward. Relayed data stays end-to-end encrypted; the relay sees IP, device ID and traffic volume. https://docs.syncthing.net/users/relaying.html

## C. Seafile CE (server 14.0.12, desktop 9.0.22, Android 4.0.17, iOS 4.0.10)

1. **VERIFIED for the desktop sync client only.** `POST /repo/<id>/check-blocks` returns the blocks the server lacks, scoped to that library's store. The Android app uploads whole files through the web API with no block check. https://github.com/haiwen/seafile-server/blob/master/server/http-server.c
2. **VERIFIED.** History is kept in full unless `keep_days` is set. Only a library admin (owner or group admin) can clean trash or change history; a read-write member can delete but not purge. `ENABLE_USER_CLEAN_TRASH` and `ENABLE_REPO_HISTORY_SETTING` can switch both off. https://github.com/haiwen/seahub/blob/v14.0.12-server/seahub/api2/endpoints/repo_trash.py
3. **Mostly VERIFIED.**
   - OAuth is in CE. https://github.com/haiwen/seafile-admin-docs/blob/master/manual/config/single_sign_on.md
   - Android has SSO login, album backup with album selection, folder backup and a share target.
   - iOS has SSO, a share extension and photo auto-upload; I found no album selection.
   - Desktop is two-way; mobile backup is upload-only.
   - Windows/Linux packaging and auto-update: **UNVERIFIED**.
4. **VERIFIED.** Storage is Seafile's own block format. `seaf-fuse` gives a read-only plain view, and `seaf-fsck --export` works without the database. https://github.com/haiwen/seafile-admin-docs/blob/master/manual/extension/fuse.md
5. **VERIFIED.** Active (server commit 2026-12-21). Server core is AGPLv3, Seahub Apache-2.0, desktop GPLv2, Android GPLv3.

## D. Immich (v4.0.1)

1. **VERIFIED.** Backup album selection, with exclusions. https://github.com/immich-app/immich/blob/v4.0.1/docs/docs/features/mobile-backup.md
2. **Partly VERIFIED.** Workflows exist: trigger `AssetCreate`, step `assetAddToAlbums` with album IDs. They are per user (`ownerId`), so one per relative. Targeting an album shared with editor rights was not tested. https://github.com/immich-app/immich/blob/v4.0.1/packages/plugin-core/manifest.json
3. **VERIFIED.** Anything that is not image or video gets "Unsupported file type". `server/src/services/asset-media.service.ts`
4. **VERIFIED: nothing official** beyond the CLI (`--watch`) and immich-go v0.32.0. A third-party **Immich Folder Watch** v3.0.4 (AGPL; Windows MSI/winget with tray, Linux Flatpak) has upload-only modes with album placement. It uses an API key, and on Windows only notifies about updates. Maturity unknown. https://raw.githubusercontent.com/VoltKraft/immich-folder-watch/main/README.md
5. **VERIFIED.** Mobile redirect `app.immich:///oauth-callback`. `docs/docs/administration/oauth.md`

## E. ownCloud Infinite Scale (v9.0.0) and OpenCloud (server v9.3.0, desktop v5.0.0)

- **VERIFIED:** Spaces, tus resumable upload and external OIDC provider are in the OpenCloud docs. https://github.com/opencloud-eu/docs/blob/main/docs/admin/features.md
- **Clients:** desktop for Windows, macOS, Linux; Android on Play and F-Droid; iOS on the App Store (search extracts). iOS auto-upload works "only … while the app is running in the foreground".
- **Not found:** an upload-only member role (only anonymous "Secret File Drop" links) or a hash field in search.
- I read OpenCloud's docs only and assume oCIS behaves the same.

## F. Other existing outboxes

None found that meets everything with store apps on all four platforms. Closest:

- **copyparty v1.20.29** (MIT, single maintainer). "The client doesn't upload anything that already exists on the server"; `w` without `d` gives write-only users; "unpost" lets people undo their own uploads for 12 hours by default; one-way only by design. Clients: browser on any platform, `u2c.py` CLI, an Android share app on F-Droid, and an iOS Shortcut (no iPhone app). SSO is by reverse-proxy header. https://raw.githubusercontent.com/9001/copyparty/hovudstraum/README.md
- **UrBackup:** cross-client hash skip, desktops only (from the landscape file).
- **FolderSync Desktop v2.17.0:** one-way sync to WebDAV on Windows and Linux, Android app, no iOS, no hash check stated. https://foldersync.io/desktop

## G. Simplest API target for a thin desktop outbox

copyparty's up2k handshake is the only one built for this. The client posts chunk hashes; the server answers "already have it" or lists missing chunks, across all users of one volume (cross-volume `xlink` is "probably buggy"). `u2c.py` is already that client and needs only a watcher and service wrapper. The hash is chunked SHA-512, not a plain SHA-1/SHA-256.

The others fall short:
- **Immich** `POST /assets/bulk-upload-check` takes SHA-1 but filters by `ownerId`, so it is cross-family only with one shared account, and media only.
- **Nextcloud** has no checksum lookup; a sidecar index would be needed.
- **tusd v2.10.4** `pre-create` hooks can reject an upload from metadata, but you write the index yourself.
- **Seafile** `check-blocks` needs Seafile's own chunking and is per library.

## Comparison

| Need | A Nextcloud | B Syncthing | C Seafile CE | D Immich v4 | E OpenCloud / oCIS |
|---|---|---|---|---|---|
| One-way outbox, desktop | No (two-way; browser upload works) | Yes (send-only folder) | No (two-way; browser upload) | Partial (CLI or third-party watcher) | No (two-way) |
| One-way outbox, Android | Yes | Partial (F-Droid only) | Yes | Yes | Unverified |
| One-way outbox, iOS | Yes (albums) | Weak (third-party, iOS limits) | Partial (no album selection found) | Yes | Weak (foreground only) |
| No re-upload across family | No | Yes | Desktop sync only, one library | No (per user) | None found |
| Device delete never removes server copy | Yes with ACL | No without versioning or archive | Recoverable; member cannot purge | Yes; in-app delete goes to 30-day trash | Unverified |
| Whole family can browse | Yes | Needs a viewer | Yes | Shared album via per-user workflow | Yes |
| Files as well as media | Yes | Yes | Yes | No | Yes |
| OIDC | Yes | Not applicable (device pairing) | Yes | Yes | Yes |
| Self-updating clients | Windows yes (admin rights); Linux notify only | Yes, except APT builds | Unverified | Stores; desktop third-party | Unverified |
| Setup effort (uncalibrated) | 4–8 h, already running | 8–15 h, already running | 15–25 h, new service | 4–8 h, already running | 15–25 h, new service |

## Recommendation (hours uncalibrated)

**1. Start with Nextcloud as the outbox and Immich as the later gallery.**
- A "Family" group folder with Create allowed and Write/Delete denied for relatives.
- Phones: the Nextcloud store app with SSO, auto-upload of one chosen folder or album, plus the share sheet.
- Computers: browser drag-and-drop at first; do not install the sync client.
- Gallery later: mount the folder read-only as an Immich external library.
- Glue: stale-person reminder script to email and Matrix (8–15 h); a "please remove" tag or form (1–2 h).
- Not met: hash skip across the family, and a true desktop watch folder.

**2. If hash skip and a real desktop drop folder matter more, use Syncthing for computers.**
- A send-only "Family Outbox" per computer (SyncTrayzor on Windows) into receive-only server folders.
- Keep assembly 1 for phones, since Syncthing's phone apps fail the "install from a store" test.
- Glue: nightly hard-link archive so deletes never remove anything (4–8 h); reminders from the REST API (6–10 h); read-only mounts into Nextcloud and Immich (2–4 h).

**Worth a 4–6 h spike before committing:** copyparty behind your reverse proxy. It is the only tool that covers hash skip, write-without-delete, undo-own-upload and no-install browser clients in one piece. Unknowns: SSO for non-browser clients, large uploads from iPhone Safari, and single-maintainer risk.
