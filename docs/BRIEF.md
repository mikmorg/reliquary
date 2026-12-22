# Reliquary brief (from the owner interview, 2026-12-22)

- **Status:** Draft, being confirmed with the owner. Where this conflicts with `CLAUDE.md`, the ADRs or anything under `docs/research/`, this brief wins; those documents describe an earlier, much larger design that the owner has set aside.
- **Rule for this file:** it records what the owner said, in the owner's terms. Design choices do not belong here.

## What it is for

Make sure the family's photos, videos and keepsakes are protected, on hardware the owner controls, as a lasting family archive.

Reasons given: fear of loss; wanting the family's data off vendor clouds; wanting one family archive. Building software is not a goal in itself.

## Scope (narrowed by the owner on 2026-12-22)

- **Shared files only.** A relative puts things into Reliquary, and everything put in is assumed shared with the entire family.
- A **Dropbox-like client** on computers and phones: the person chooses what goes in.
- **Not in scope:** backing up whole camera rolls; private or encrypted tiers; whole-computer backup. (Private tiers were discussed and dropped as "getting out of hand"; they may return later.)

## People and devices

- 6–12 people in several homes.
- Phones are mixed Android and iPhone. Computers are Windows and Linux; no Macs.
- The least technical person can install an app from an app store and sign in with clear steps. They must never need to know what a VPN is.

## Behaviour the owner asked for

- The homelab is a **second copy**; relatives keep using whatever cloud they already use.
- Files already on the server are **not uploaded again** (match file hashes against the server). Family members seeing that someone else already has a file is not a concern.
- **Deleting on a device never removes the server copy.** A person can request removal through the app.
- A person can **get their own things back without the owner's help**.
- **Reminders** by email and on the device.
- **Set and forget:** the app updates itself.
- A periodic **"anything new we should cover?"** check (new folders, new devices).
- The owner administers everything centrally.

## Priorities and approach

- First win: relatives have a way to back up shared assets from computers and phones and see what the family has shared.
- Computers before phones (photo folders and keepsake files on computers are the most urgent).
- **Outcome first:** use existing tools wherever they fit; write code only for gaps nothing else fills.
- About 8 hours a week.

## What the owner already runs

- A public reverse proxy with TLS (existing services are reached at public web addresses).
- Immich (set up, barely used), Nextcloud and/or Syncthing, single sign-on, a family Matrix server.
- LVM-based storage, redundant, with more than 4 TB free. Not ZFS.
- Off-site copy: cloud object storage, handled by the owner separately.
- The owner's own archival tools (tapectl, lcsas) are to stay separate from this project.

## Further answers (same interview)

- **Content:** mostly photos and videos, with some other files (scans, letters, family documents).
- **Viewing:** a photo gallery is wanted later; getting things safely in comes first, with simple browsing to start.
- **App identity:** relatives may install existing, differently named apps (for example Immich or Nextcloud). A Reliquary-branded app is not required.
- **How things get in:** by opening the app or page and choosing what to add. The owner judged that an empty folder to copy things into would confuse users more than the alternatives. Large old collections can be loaded by the owner.
- **Skipping uploads of files the server already has:** nice to have, not essential.
- **Cohesion:** the owner does not want several tools joined together; relatives should deal with one thing.
- **Nextcloud:** not set up, and judged too difficult for non-technical relatives.

## Still open

- **Direction.** Two candidates: (A) Immich, which the owner already runs, with one shared "Family" album as the place everyone adds to; (C) a small purpose-built web app. The owner has not chosen. The working assumption is to trial A first (`docs/TRIAL-immich-family-album.md`) and decide about C from what the trial shows.
