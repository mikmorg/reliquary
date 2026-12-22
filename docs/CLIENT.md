# The Reliquary client: what a relative installs

- **Status:** Draft design, revised twice on 2026-12-22 on the owner's direction. For the owner's review. Follows `docs/BRIEF.md`.
- **Scope for now:** collection (getting files from a relative's devices) and reconciliation (working out what the archive already holds, what is new and what is left out). Browsing what the family has shared, and any use of Immich, are set aside until this part is right.
- **Mock-up:** a clickable prototype exists as a private artifact (link in the session of this date). Example names, folders and numbers only.

## Aim

One app that lets a family member put photos, videos and occasional files into the shared family archive, with nothing to learn.

- **On a computer** it is a background program that watches the folders the person names.
- **On a phone** the person sends whole albums, a folder, or a large selection when they choose to.
- **In both**, a report comes first and nothing is sent until the person agrees.

## Rules

1. **Nothing leaves without a yes.** Every folder or album gets a report first. Asking is the default; a watched folder can be switched to add new items by itself.
2. **One way only.** The client reads and never changes, moves or deletes anything on the device. Deleting or moving a file on the device never removes it from the archive.
3. **Left out is explained.** Every ignored file has a plain reason, and the person can see and change what is left out.
4. **No password.** The invitation link signs the device in once and it stays signed in.
5. **It says what happened.** "Safe at home" is shown only once the home server confirms it holds the file.
6. **Nothing is lost by accident.** People ask for removal; they cannot delete.
7. **One sentence of warning.** Everything added can be seen by the whole family. The report repeats it at the moment of agreeing.
8. **It looks after itself.** It updates itself and resumes after a restart or a lost connection.

## The report

The same on every device. Every file in the chosen folder or album lands in exactly one group:

| Group | Meaning | What the person can do |
|---|---|---|
| **Already safe at home** | The archive already holds a file with identical content, from this person or anyone in the family. It will not be sent again. | Nothing needed. |
| **Will be added** | Not in the archive and not ignored. Shown with count, total size and a rough time. | Open the list by sub-folder or album and untick any. |
| **Left out** | Matched an ignore rule. Shown with the reasons. | "See why, or change it" opens the rules. |

A fourth line appears only when needed: **Could not be read** (locked, no permission, or not actually on the device), with the names, so nothing is skipped silently.

The report is the consent step. Each accepted report is kept, so the person and the organiser can later see what was agreed and when.

## Reconciliation: how the groups are worked out

Three records:

- **Local index**, on the device. One line per file in a watched folder or chosen album: where it is, size, modified time, content hash, which rule (if any) left it out, and its state.
- **Holdings**, on the server. The set of content hashes the archive holds, for the whole family.
- **Sightings**, on the server. For every file in an accepted report, including those already held: which person and device, the folder and file name, the modified time, and the hash. This is what later answers "where did this come from?" and "what did I put in?", even for a file someone else sent first.

The steps:

1. Apply the ignore rules. Matching files are **left out** and are not hashed.
2. Hash the rest (SHA-256 of the whole file). The local index remembers hashes, so only new or changed files are hashed on later passes.
3. Ask the server, in batches, which of those hashes it holds. Held → **already safe**. Not held → **will be added**.
4. On acceptance: upload what is to be added; record sightings for both groups; mark each file safe only when the server confirms it.

When it runs: when a folder or album is added; when the device reports a change; after a rule is changed; and on a schedule (a full pass, weekly by default). The scheduled pass also re-asks the server about files already marked safe. If the server no longer holds one, the file goes back to "will be added" and the organiser is told, so drift in either direction is caught.

File states: left out · already safe · waiting for OK · queued · sending · safe at home · could not be read.

Known limit: matching is by identical content. The same picture saved twice in different forms (sent through a messaging app, exported in another format, edited) counts as two different files.

## Ignore rules

Three layers. The first match decides.

1. **Built in, always on.** Hidden and system files, temporary and partial files, operating-system clutter (`Thumbs.db`, `desktop.ini`, `.DS_Store`, `~$*`, `*.tmp`, `*.part`, `*.crdownload`), programs and installers, the app's own files.
2. **Set by the organiser for the whole family.** Which kinds of file are accepted at all (default: photos, videos, documents, scans), a largest file size, and any family-wide exclusions. Relatives see these as locked lines marked "set by the family organiser".
3. **Chosen by the person, per folder or album.**
   - Plain switches, on by default: leave out screenshots; leave out pictures too small to be photos.
   - Leave out a sub-folder or album (unticking it in the report creates the rule).
   - On a computer, leave out one file or folder from its right-click menu.

Underneath, every rule is one line in a pattern list in the familiar `.gitignore` style, so the organiser can read and write them directly. Relatives only see switches and names. Each rule carries a plain reason, which is what the report shows.

Changing a rule re-runs the report. Rules decide only what is sent from now on; adding one never removes something already in the archive.

## Computer: watched folders

| Step | What the person sees |
|---|---|
| Invitation | A message from the organiser with one link. It downloads the app, which opens already signed in. |
| Welcome | "Hello, [name]. You're in." and the sharing sentence. |
| Home | The watched folders (none yet) and one button: Choose a folder to add. |
| Which folder | Pictures, Documents, Desktop by name, or "Another folder…". |
| Looking | "Looking through Pictures: 920 of 1,840 files checked. Nothing has been sent." |
| Report | The three groups and one button: "Add N items to the family archive". |
| Sending | Progress. The window can be closed; it carries on. |
| Done | "N items are safe at home". The folder now shows as Watching. |

After the first agreement:

- **New files** are noticed, left alone until they have stopped changing for a few minutes, and classified the same way.
  - **Default: they wait for an OK.** One notice ("6 new items appeared in Pictures"), a short report, one button. At most one notice a day per folder.
  - **Option, per folder: "Add new items without asking me".** Offered on the notice and on the folder's line on the Home screen; off until the person ticks it; can be unticked at any time. The ignore rules still apply, and the app still records what it sent, shown as a summary ("12 items were added from Pictures this week").
- **Changed files** (same name, new content) are treated as new items. The earlier version stays in the archive.
- **Renamed or moved files** have the same content, so they count as already safe. Only a new sighting is recorded.
- **Deleted files**: nothing happens in the archive.
- **A folder that is not there** (unplugged drive, unreachable network share) shows "not connected". It is never read as "everything was deleted".
- **Unsuitable choices** (a whole drive, the whole user folder, the Windows folder) are refused, with a suggestion to pick the folder that holds the photos.

Underneath: a small background service that starts at sign-in, with a tray icon, on Windows and Linux. It uses the operating system's file-change notices plus the scheduled full pass, because notices can be missed (network drives, sleep, limits on Linux). Uploads are resumable, a few at a time, and slow down or pause on battery or a metered connection.

## Phone: albums, folders and large selections

The owner's requirement: a phone must be able to send in bulk, not one photo at a time.

### Ways in

| Way in | What the person does | What it needs from the phone |
|---|---|---|
| **Whole albums** | Ticks albums in a list that shows each album's size (Camera 2,314 · WhatsApp Images 1,120 · …). One tick can cover thousands of items. | Access to the photo library: one system question, asked the first time this is used, not at install. |
| **A folder of files** | Picks a folder in the phone's own folder chooser. | Nothing beyond the chooser. |
| **Many single items** | Uses the phone's own photo chooser and ticks items. | Nothing. On Android the chooser caps how many can be ticked at once (Android's help page says up to 100). |
| **From another app** | Selects in the photos app, taps Share, picks Reliquary. | Nothing. |

Each of these ends in the same report, the same agreement and the same sending. A phone album is checked when the person asks; it is not watched. (The same machinery could watch an album later if that is wanted.)

### What the phone platforms allow (checked 2026-12-22 unless marked)

- **Android, whole albums.** Reading albums needs the broad photo and video permission. Google Play allows it only where that access is the app's main purpose, and requires a declaration saying why the system chooser is not enough. An app whose purpose is collecting a family's photos is that kind of app, but approval is Google's decision.
- **Android, long uploads.** Android 14 and later have a job type made for long transfers the person started ("user-initiated data transfer"), which keeps running after the app is left.
- **iPhone, whole albums.** Needs full access to Photos (one system question). *From memory, not re-checked today:* the system chooser allows an unlimited number of ticks without any permission, but has no "whole album" tick.
- **iPhone, long uploads.** *From memory:* uploads handed to the system continue after the app is left, at times the system chooses. iOS 26.1 added a dedicated background upload route for photo apps; Apple has already replaced it in iOS 27, and developers report it does not always start. The design must not depend on it: the app shows "N items still waiting, open to finish" whenever a batch is incomplete.
- **iPhone, checking before sending.** *From memory:* when a phone keeps only small versions of photos and the originals in iCloud, the originals must be fetched before they can be hashed. Checking a large album can therefore take a long time and use data, so it runs on Wi-Fi by default and says so.

### What this means for delivery

A web page opened in the phone's browser cannot do this: on an iPhone it cannot read albums, cannot pick a folder, and cannot keep sending once it is closed. Bulk sending from phones therefore means real apps from the app stores, built from one codebase:

- Apple: developer membership, about $99 a year.
- Google Play: $25 once; a new personal account must first run a closed test with 12 testers for 14 days.

## Things I added

A plain list of what this person has put in, from the sightings: get any of it back, or ask for one to be removed (one confirmation). Nothing else is planned on the viewing side for now.

Reminders: "N new items are waiting for your OK", "N items are still waiting to finish sending", and an occasional "any other folders or albums worth adding?".

## What the client needs from a server

1. Sign a device in from an invitation link.
2. Answer "which of these content hashes do you hold?" across the whole family, in batches of thousands.
3. Accept an upload that can resume after an interruption, check it against its hash, and confirm when it is safely stored.
4. Record sightings and accepted reports.
5. Hand out the organiser's family-wide ignore rules.
6. List a person's own sightings and return the files; record a removal request.

No existing sync program found in the December survey has the report-and-agree step, so the client is purpose-built. Parts that can be reused rather than written: a resumable upload protocol (tus, with official client libraries for Android, iOS and the web); the packaging and self-update findings from the earlier research; and the crash-safe store prototype in `spikes/A6-S3` and `spikes/A6-S4` for the server's storage.

## Open

- **Phone delivery:** confirm app-store apps, with the two developer accounts above.
- **Unsigned desktop app on Windows 11:** Smart App Control blocks unsigned programs, so the desktop service needs code signing or a workaround.
- **The server:** what provides the six operations above. Deferred with the rest of the server side until the client behaviour is agreed.
- **Hashing iPhone photos kept in iCloud:** confirm the behaviour on a real device before promising the report on iPhone.
