# The Reliquary client: what a relative installs

- **Status:** Draft design, revised 2026-12-22 after the owner asked for a sync daemon on the desktop. For the owner's review. Follows `docs/BRIEF.md`.
- **Mock-up:** a clickable prototype exists as a private artifact (link in the session of this date). Example names, folders and numbers only.

## Aim

One app that lets a family member put photos, videos and occasional files into the shared family archive, with nothing to learn.

- **On a computer** it is a background program that watches the folders the person names, shows a report of what it would send, and sends only after they agree.
- **On a phone** it is a simple chooser: open, tick, add.

## Rules

1. **Nothing leaves without a yes.** Every watched folder gets a report first. Nothing is sent until the person accepts it.
2. **One way only.** The client reads watched folders and never changes, moves or deletes anything in them. Deleting or moving a file on the computer never removes it from the archive.
3. **Left out is explained.** Every ignored file has a plain reason, and the person can see and change what is left out.
4. **No password.** The invitation link signs the device in once and it stays signed in.
5. **It says what happened.** "Safe at home" is shown only once the home server confirms it holds the file.
6. **Nothing is lost by accident.** People ask for removal; they cannot delete.
7. **One sentence of warning.** Everything added can be seen by the whole family. The report repeats it at the moment of agreeing.
8. **It looks after itself.** It starts with the computer, updates itself, and resumes after a restart or a lost connection.

## Desktop: watched folders

### The flow

| Step | What the person sees |
|---|---|
| Invitation | A message from the organiser with one link. It downloads the app, which opens already signed in. |
| Welcome | "Hello, [name]. You're in." and the sharing sentence. |
| Home | The watched folders (none yet) and one button: Choose a folder to add. |
| Which folder | Pictures, Documents, Desktop by name, or "Another folder…". |
| Looking | "Looking through Pictures: 920 of 1,840 files checked. Nothing has been sent." |
| Report | Three groups (below) and one button: "Add N items to the family archive". |
| Sending | Progress. The window can be closed; it carries on. |
| Done | "N items are safe at home". The folder now shows as Watching. |

### The report

Every file in the folder lands in exactly one group:

| Group | Meaning | What the person can do |
|---|---|---|
| **Already safe at home** | The archive already holds a file with identical content, from this person or anyone in the family. It will not be sent again. | Nothing needed. |
| **Will be added** | Not in the archive and not ignored. Shown with count, total size and a rough time. | Open the list by sub-folder and untick any; open a sub-folder to see files. |
| **Left out** | Matched an ignore rule. Shown with count per reason. | "See why, or change it" opens the rules. |

A fourth line appears only when needed: **Could not be read** (locked, no permission, or a cloud placeholder that is not on the disk), with the file names, so nothing is skipped silently.

The report is the consent step. It is also saved, so the person (and the organiser) can later see what was agreed and when.

### Ignore rules

Three layers, applied in this order. The first match decides.

1. **Built in, always on.** Hidden and system files, temporary and partial files, operating-system clutter (`Thumbs.db`, `desktop.ini`, `.DS_Store`, `~$*`, `*.tmp`, `*.part`, `*.crdownload`), programs and installers, the app's own files.
2. **Set by the organiser for the whole family.** Which kinds of file are accepted at all (default: photos, videos, documents, scans), a largest file size, and any family-wide exclusions. Relatives see these as locked lines with "set by the family organiser".
3. **Chosen by the person, per watched folder.**
   - Plain switches, on by default: leave out screenshots; leave out pictures too small to be photos.
   - Leave out a sub-folder (unticking it in the report creates the rule).
   - Leave out one file or folder from its right-click menu.

Underneath, every rule is one line in a pattern list in the familiar `.gitignore` style, so the organiser can write or read them directly; relatives only ever see the switches and names. Each rule carries a plain-language reason, which is what the report shows.

Changing a rule re-runs the report for that folder. Rules decide only what is sent from now on: adding a rule never removes something already in the archive (that is a removal request).

### After the first agreement

- **New files** in a watched folder are noticed, left alone until they have stopped changing for a few minutes, classified the same way, and then **wait for the person's OK**: a single notice ("6 new items appeared in Pictures") with a short report and one button. Notices are gathered, at most one a day per folder.
- **Changed files** (same name, new content) are treated as new items. The earlier version stays in the archive.
- **Renamed or moved files** have the same content, so they count as already safe. Nothing is sent.
- **Deleted files**: nothing happens in the archive.
- **A folder that is not there** (unplugged drive, unreachable network share) shows "not connected". It is never read as "everything was deleted".
- **Very large or unsuitable choices** (a whole drive, the whole user folder, the Windows folder) are refused with a suggestion to pick the folder that holds the photos.

Open point for the owner: whether new files should always wait for an OK (as drawn), or whether a folder may be switched to "send new files without asking" once its first report has been accepted.

### How it works underneath

- A small background service starts at sign-in, with an icon in the system tray. Windows and Linux.
- **Finding changes:** the operating system's file-change notices, plus a full re-scan on a schedule, because notices can be missed (network drives, the computer being asleep, limits on the number of watched folders on Linux).
- **Classifying:** the client computes a content hash for each candidate file and keeps a local cache (path, size, modified time, hash), so later scans only hash what changed. It then asks the server which hashes it already holds. This is the step that produces "Already safe at home" before anything is uploaded.
- **Sending:** resumable uploads in the background, a few at a time, slowed or paused on battery or a metered connection. A file is marked safe only on the server's confirmation.
- **State per file:** left out · already safe · waiting for OK · queued · sending · safe at home · could not be read.

## Phone: choose and add

Unchanged from the first draft. One button, the device's own photo and file chooser, "Add N items", progress, done. No watching, no access to the whole library. Five taps plus one per item from invitation to the first photo safe.

## Screens both share

**Shared by the family** (newest first, by person; open and download). **Things I added** (get back, or ask to remove, with one confirmation).

Reminders: "N new items are waiting for your OK", "N items are still waiting to finish sending", and an occasional "any other folders worth adding?". Nothing else.

## What the client needs from a server

1. Sign a device in from an invitation link.
2. Answer "which of these content hashes do you already hold?" **across the whole family**, in batches of thousands. The desktop report depends on this; it is no longer only a saving of upload time.
3. Accept an upload that can resume after an interruption, and confirm when it is safely stored.
4. List what the family has shared and what this person added, with thumbnails and downloads.
5. Record a removal request for the organiser.
6. Hand out the organiser's family-wide ignore rules, and keep each accepted report.

## What this changes about build versus reuse

- **The desktop client is now purpose-built.** In the December survey, the existing background sync programs (Syncthing, UrBackup, the Nextcloud and Seafile desktop clients) send as soon as a folder is added; none has a relative-facing "here is what would happen, do you agree?" step with the three groups. Command-line tools with a dry-run mode exist but are not something a relative can use. This was not re-surveyed for this specific feature.
- **Immich alone does not fit item 2.** Its "do you already have this?" check answers per account, not across the family, and it accepts photos and videos only. A single shared family account might get round the first limit; that has not been checked.
- **Parts that can still be reused rather than written:** the resumable upload protocol (tus, with official client libraries); a server that already answers "which of these do you hold?" (copyparty's upload handshake does); the self-update mechanism and packaging facts from the earlier research; the crash-safe store prototype in `spikes/A6-S3` and `spikes/A6-S4` if a small server of our own is chosen.

## Open

- **New files:** always ask, or allow "send without asking" per folder (above).
- **Server:** Immich, a small purpose-built one, or copyparty behind a thin layer. Item 2 is the deciding requirement.
- **How the phone app is delivered:** a web app opened from the invitation link (no app stores, weaker on iPhone: no share-menu entry, and sending needs the app open), or app-store apps from one codebase (needs developer accounts: Apple about $99 a year; Google Play $25 once, with a 14-day test by 12 testers for new personal accounts).
- **Unsigned desktop app on Windows 11:** Smart App Control blocks unsigned programs, so a background service that installs from a link will need code signing or a workaround. Not yet decided.
