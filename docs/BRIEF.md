# Reliquary brief (from the owner interview, 2026-12-22)

- **Status:** Draft, being confirmed with the owner. Where this conflicts with `CLAUDE.md`, the ADRs or anything under `docs/research/`, this brief wins; those documents describe an earlier, much larger design that the owner has set aside.
- **Rule for this file:** it records what the owner said, in the owner's terms. Design choices do not belong here.

## What it is for

Make sure the family's photos, videos and keepsakes are protected, on hardware the owner controls, as a lasting family archive.

Reasons given: fear of loss; wanting the family's data off vendor clouds; wanting one family archive. Building software is not a goal in itself.

## Scope (narrowed by the owner on 2026-12-22)

- **Shared files only.** A relative puts things into Reliquary, and everything put in is assumed shared with the entire family.
- A **Dropbox-like client** on computers and phones. On computers it is a sync daemon over folders the person adds as watched; on phones the person sends bulk selections, albums or folders.
- **Not in scope:** backing up whole camera rolls; encrypted tiers; whole-computer backup. (Private tiers were discussed and dropped as "getting out of hand".)
- **Changed later the same day:** the owner asked for one further choice per thing added. In the owner's words: "You should also add a way to say share it with the whole family versus only share it with me. From my dad, because I want to use this for his other more personal backups." So there are now two levels: shared with the whole family, or shared only with the owner. Nothing was said about encryption, and none is assumed. The owner then agreed two details: photo and video collections start as shared with the whole family and folders of documents start as shared only with the owner, changeable before agreeing; and a person can open a personal item to the family at once, while making a shared item personal again goes to the owner as a request.

## People and devices

- 6–12 people in several homes.
- Phones are mixed Android and iPhone; most are iPhones. Computers are Windows and Linux; no Macs. Nobody has an iPhone together with only a Linux computer.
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
- **How things get in, on a computer** (owner, later the same day, replacing the earlier "open the app and choose" answer for desktops): "It needs to be more of consistent sync daemon on the desktop at least; allow adding folders as watched, and have it build a report of files already available vs will be uploaded vs ignored (need ignore rules as well) before they accept the action of pushing data." So: the person adds existing folders to be watched; before anything is pushed they see a report in three groups (already available, will be uploaded, ignored); ignore rules are required; nothing is pushed until they accept.
- **New files in a watched folder** (owner): "Should default require consent but allow option to automatically accept."
- **How things get in, on a phone** (owner): "Phone app is a concern; need ability to send bulk selections/folders." Choosing photos one at a time is not enough.
- **Phone apps deferred** (owner, later): "I will defer paid dev memberships indefinitely and focus on desktops." The owner asked whether the desktop app can pull from Google Photos and Apple iCloud instead; the findings are in `docs/CLIENT.md`.
- **First-run modes on the desktop** (owner, by voice, 2026-12-22; taken from a machine transcript of the call, so the wording is approximate):
  - There should be different modes of first run.
  - One mode is "I just installed it and everything started working on its own", for someone like the owner's dad. It automatically finds collections of photographs and videos, presents them as a list of findings, and he says yes or no to adding each to synchronisation. Then it sits in the tray and synchronises consistently, every day from start-up.
  - It searches again for new collections every two or three months.
  - It asks him whether he wants a report of what is about to be uploaded shown before it happens, or to have it done without asking.
  - The other mode (owner, typed later): it is for "my more technically adept relatives who are going to want to select their own folders" and whether each goes to the owner or to the whole family. The owner then concluded: "There's not a whole lot of difference. I think the only difference is adding or enabling the ability to do the auto search function. So maybe we just have that as an optional execution that they do when they start it up."
  - For those relatives (owner): "by default for them, they're going to want to review the outgoing files before sending them. So don't automatically do it."
- **Review** (owner): "The review process should also include the ability to deselect or withhold certain files indefinitely", with "the ability to undo that withholding in case it was accidentally done on a file they do want to share with the family, that kind of workflow needs good design." The owner later confirmed that the app should periodically remind a person how many items they are holding back.
- **Tools** (owner, after a brief review of options): "Tauri is fine, let's focus on the UI/ux design first." The desktop app is to be built with Tauri; the interface design comes before building.
- **Interface decisions** (owner, 2026-12-22): the tray menu has no "Quit", only pauses; the report group is called "Skipped by the app" rather than "Left out"; and in the list of found collections the owner's dad is to be shown all three choices (whole family, only him and the owner, don't add), not a simplified yes or no.
- **Not only pictures** (owner, on the first design for looking inside large folders): "This feels a bit too specific to pictures and videos." The app is to treat documents and other files as fully as photos. Asked whether files with personal-sounding names should be held back by default in family-wide folders, the owner chose "only pointer as drawn": the app points them out and unticks nothing.
- **Getting things back** (owner agreed, 2026-12-24): the app points out, once, when a whole folder has vanished from the computer; and a replacement computer gets nothing back until the owner has confirmed it, using an invitation that works once and expires within a day.
- **The organiser's side** (owner): "whatever is easiest just get it done it doesn't matter I don't really need a UI." It is a command on the server plus emails.
- **What to work on now** (owner): "Don't worry about immich/presentation yet, just collection and reconciliation."
- The owner judged that an empty folder to copy things into would confuse users more than the alternatives. Large old collections can be loaded by the owner.
- **Skipping uploads of files the server already has:** the owner called this nice to have, before asking for the report above. The report's "already available" group needs the same check, so it is now needed on computers.
- **Cohesion:** the owner does not want several tools joined together; relatives should deal with one thing.
- **Nextcloud:** not set up, and judged too difficult for non-technical relatives.

- **Files that are not photos or videos** (owner, 2026-12-24): "Do what you can to improve the workflow for those types of files." What was done is in `docs/CLIENT.md`, mainly under "Looking inside a very large folder".

- **Usability review** (owner, 2026-12-25): asked for a review "from the perspective of a non-technical user", focused on usability and gaps, with "don't worry about implementation yet". The findings are in `docs/REVIEW-usability.md`. The owner's answers to its four questions:
  - Two people on one Windows account: "allow having two reliquary users per windows account, if it can be done without complicating the default workflow of 1-to-1."
  - A language other than English: "no".
  - Who helps when the owner is unavailable: "nobody for now, keep this as an open question to address later."
  - "The whole family can see them now", while there is nowhere to look: "change the words for now".

## Built

- On 2026-12-24 the owner said "build everything". The app and its server were built purpose-made, in this repository, on that instruction. This settled the earlier question of Immich or a purpose-built app for collection; Immich and presentation stay set aside.
- What is built, what is not yet proven and what the owner still has to decide are at the end of `docs/CLIENT.md`.

- On 2026-12-26 the owner agreed to the redrawn screens and asked for it to be "complete end to end with docker instances on our vm and well tested with a linux client, including GUI automation". The changes from the usability review were built, and `e2e/` plays the whole system through in containers.

- On 2026-12-27 the owner said "make all of your recommended improvements"; the eleven are listed in `docs/CLIENT.md`, under "After the first relative tried it".

- On 2027-01-01 the owner agreed to four changes that came out of the simulated relatives (`docs/SIMULATION.md`), and asked: "I think we should have all of their uploads go to a staging area at first before they are published so I can either personally or automatically review and moderate, and ensure they didn't accidentally upload private information". Built as `reliquary review`.

- On 2027-01-02 the owner decided how: "Manual by default but I should be able to redirect collections to automatic", and "Automatic should use Claude api". Built as `reliquary review auto`, for one folder of one person at a time. It sends small copies of pictures to Anthropic, and the relative's app says so.
- The same day: "let's include an option to have the family member tag source directories or files and manual review only, do not allow Anthropic." Built: a relative can choose this for a folder, a folder inside it or one file, and it wins over what the organiser switched on.
- After a review of the whole on 2027-01-02 the owner agreed to: keeping single things out of a batch, seeing and taking back what Claude let through, and a page of pictures to look a batch over on.

## Still open

- **A second organiser.** Today only the owner can confirm computers and answer requests. The owner wants this kept open and addressed later.
