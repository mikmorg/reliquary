# The Reliquary client: what a relative installs

- **Status:** Draft design, 2026-12-22, for the owner's review. Follows `docs/BRIEF.md`.
- **Mock-up:** a clickable prototype exists as a private artifact (link in the session of this date). Example names and photos only.

## Aim

One small app that does one job: let a family member add photos, videos and occasional files to the shared family archive, with nothing to learn and nothing to configure.

## Rules

1. **One job.** The first screen has one large button. There are no settings.
2. **No password.** The invitation link signs the device in once and it stays signed in.
3. **No permission prompts.** The app uses the device's own photo and file chooser, so it never asks for access to the whole library and never looks at anything the person did not pick.
4. **Nothing to manage.** No folders, no sync, no storage choices. (The owner judged an empty folder to copy into more confusing than choosing.)
5. **It says what happened.** "Safe at home" is shown only once the home server confirms it holds the file.
6. **Nothing is lost by accident.** People ask for removal; they cannot delete.
7. **One sentence of warning.** Before the first add: everything added can be seen by the whole family.

## The flow

| Step | What the person sees | Taps |
|---|---|---|
| Invitation | A message from the organiser with one link | 1 |
| Welcome | "Hello, [name]. You're in." and the sharing sentence | 1 |
| Home | One button: Add photos and videos. Two links: what the family has shared; things I added | 1 |
| Choose | The device's chooser; tick items | 1 per item |
| Add | "Add N items" | 1 |
| Sending | Progress; "You can close this" | 0 |
| Done | "N items are safe at home" | — |

From invitation to the first photo safe: five taps plus one per item.

Other screens: **Shared by the family** (newest first, by person; open and download); **Things I added** (get back, or ask to remove, with one confirmation).

On a computer the Home screen also accepts files dragged onto it.

Reminders: an occasional "anything new to add?" message, and "N items are still waiting, open to finish" if sending was interrupted. Nothing else.

## What the client needs from a server

1. Sign a device in from an invitation link.
2. Answer "which of these files do you already hold?" (so they are not sent again).
3. Accept an upload that can resume after an interruption, and confirm when it is safely stored.
4. List what the family has shared and what this person added, with thumbnails and downloads.
5. Record a removal request for the organiser.

Whether that server is Immich, which the owner already runs (photos and videos only), or a small purpose-built one is still open; the client design is the same either way.

## Open: how the client is delivered

- **Web app opened from the invitation link**, installable to the home screen. One codebase for every device, no app stores, updates itself. Weaker on iPhone: no entry in the share menu, adding to the home screen takes several steps, and sending needs the app open.
- **App-store apps** built from one codebase. A share-menu entry and sending in the background on phones. Needs developer accounts (Apple, about $99 a year; Google Play, $25 once, and new personal accounts must run a 14-day test with 12 testers before release) and more build time.
- A web app can be wrapped for the stores later without changing the design.
