# Existing software Reliquary could leverage: survey, December 2026

No files were modified. Everything marked "verified" was read on 2026-12-22 from the cited source; anything I could not read from a primary source is marked **unverified**. All hour figures are my uncalibrated estimates.

## Bottom line

A composed stack of existing parts can protect the family within weeks for roughly 90–170 hours of glue, against the 1,260–2,520 hours of the custom design. Five goals are met by no existing part and are the only code worth writing:

- A per-person "all backed up as of X" status and nudges across engines.
- An enrollment kit generator (printed one-time code).
- Discovery and the "anything new?" audit.
- Cross-user transfer dedup for phone photos.
- A single family-facing app.

## Surprises that change the picture

1. **UrBackup already does cross-client hash pre-check.** Its manual says of client-side hashing: "The file then does not have to be transferred if another client already transferred the same file." This is the Class S dedup behaviour, but for desktops only.
2. **Immich is now v4** (v4.0.0 on 2026-12-17; v4.0.1 tagged). It adds:
   - resumable uploads (the server speaks the IETF resumable-upload draft, with `104 Upload Resumption Supported`);
   - native passkeys;
   - Apprise notifications;
   - nightly integrity checks, including checksum mismatches;
   - "FUTO Backups", a restic-based end-to-end encrypted off-site backup: FUTO cloud only today, $3/month including 500 GB then $6.50/TB, with arbitrary S3 and "buddy backups" planned.
3. **Immich still has no cross-user dedup and no admin delete lock.** The v4 FAQ says "There are no requirements for assets to be unique across users", and `asset.repository.ts` still filters checksum lookups by `ownerId`. A search of the v4 docs and server source found no delete lock. Trash is 30 days and Ctrl+Del deletes permanently. The app's "read-only mode (kid mode)" is a client-side toggle.
4. **Immich's mTLS and custom headers are a dead end.** The FAQ calls them experimental, says they "often do not work with … asset upload", and says they are not actively developed. Do not plan on client certificates for phones.
5. **MinIO community edition is unmaintained** (last tag 2025-10-15; secondary sources report the repo says "no longer maintained"). Garage has no versioning, object lock or bucket policies. SeaweedFS claims object lock (**unverified**, mirror docs only).
6. **Tailscale Personal is free for 6 users, unlimited user devices and 50 tagged resources** (verified on tailscale.com/pricing). The Android app has "Use an auth key" (verified in source, commit of 2026-12-18). On iOS I found an auth key only as an MDM policy; a manual entry screen is **unverified**.
7. **Tailscale Funnel terminates TLS on your own node** and is on all plans, so phones need no VPN app. Bandwidth limits are "non-configurable" and unpublished.
8. **Ente has pieces that answer the escrow problem.** "Legacy" trusted contacts can recover an account after a 7–30 day wait, Legacy Kits are 2-of-3 recovery sheets, and the CLI exports several family accounts to plain files.
9. **Duplicati's free console shrank** in April 2026 to 2 machines with no remote management; Pro is $2 per machine per month.
10. **Syncthing untrusted devices are still "beta / testing only"** in the current docs (v2.2.0).

## Slot-by-slot findings

### 1. Phone photo and video backup

| Candidate | State | Fit | Gap |
|---|---|---|---|
| **Immich** | v4.0.1; two majors in 2026 (v3.0 on 2026-06-30) | Android and iOS apps, per-user hash pre-check, resumable upload, OAuth with auto-register, passkeys, integrity report | Per-user dedup only; users can delete; no QR or invite onboarding in the docs (welcome email only); background upload is OS-scheduled (the docs still point to dontkillmyapp and Background App Refresh); Cloudflare Tunnel's 100 MB cap is in the FAQ; high upgrade cadence (v4 needs a PostgreSQL 19 migration) |
| **Ente (self-hosted)** | Tags to v2.0.34; one-command quickstart | Android, iOS and desktop (watch folders), end-to-end encrypted, family plans, Locker for documents | Per-user dedup; users can delete; admin cannot read without escrow; the server endpoint is set through a hidden 7-tap setting (per F1-S1); self-hosted Locker support is **unverified** |
| **PhotoSync** (commercial) | Active | iOS and Android autotransfer to SFTP, SMB, WebDAV, S3 and PhotoPrism | No Immich target listed; no server-side dedup; Premium needed; no fleet administration |
| **immich-go / Immich CLI** | v0.32.0; CLI has `--watch` | Desktop photo folders and Takeout into Immich | Needs wrapping as a service |
| Nextcloud + Memories, FolderSync, Syncthing-Fork (v2.2.0.2), Parachute (iOS, about $4–5 one-time, iCloud Photos to NAS or S3) | Active | Plain file drops | No dedup, no status, Android-only or niche; Parachute notes a re-upload bug on iOS 26.5+ |

### 2. Desktop file backup with central administration

| Candidate | Client-side encryption | Server immutability | GUI for relatives | Fleet admin and silent update |
|---|---|---|---|---|
| **UrBackup** (server 2.5.39; Windows 2.5.32, Linux 2.5.31, macOS 2.5.30) | No: transfer is AES-GCM in internet mode, nothing at rest | Server controls retention; no client delete permission is listed | Tray icon | **Best fit.** Server-set backup paths, optional lock on client settings, per-client preconfigured installer, signed silent auto-update (off by default), cross-client hash skip |
| **restic 0.20.0 + rest-server 0.15.0** (both November 2026) | Yes | `--append-only --private-repos`, with the gaps F1-S1 measured | None on its own | None |
| **Backrest 1.15.1** (restic UI) | Yes | As restic | Web UI; Windows tray; Linux tray experimental | README shows no multi-host management and no self-update of Backrest itself; has a Healthchecks hook |
| **Kopia 0.23.1** | Server sees plaintext (F1-S1) | APPEND ACL after a restart | KopiaUI | None |
| **Duplicati 2.4.1.2** (2026-11-30) | Yes | None of its own | Web UI | Console is paid for remote management |
| **Minarca 3.9.0** | Not mentioned | Not mentioned | Agent plus web | Central server with quotas; Windows, macOS and Linux agents |
| **Synology Active Backup** | No | Server-side | Agent | License-free; Windows and Mac agents (verified on the DSM 7.3 spec page) |

- UrBackup caveats: internet mode needs port 55415 forwarded or a tailnet; the manual does not mention macOS although a client is offered; upstream had 12 commits in 12 months (F1-S1), so it is effectively one maintainer.
- Proxmox Backup Server 4.1 (2025-11-26) is useful as a second copy; Windows and macOS clients are **unverified**.
- FUTO Backups has a Mac app with Windows "coming soon" (secondary sources); watch it, do not depend on it.
- Not checked this pass: Borg/Vorta (v0.12.2), Veeam Agent, Arq.

### 3. Drop-folder and sync ingestion

- Syncthing send-only to receive-only works. Delete-proofing has to come from ZFS snapshots at the server: `ignoreDelete` is "not recommended" by its own docs.
- Android needs Syncthing-Fork, and there is no official iOS client.
- Nextcloud, Seafile, ownCloud Infinite Scale and Resilio were not re-verified. All are two-way sync tools that need server-side snapshots to be delete-proof.

### 4. Resumable-upload building blocks

- **tus:** tusd v2.10.4. Official clients exist for Android, Java, JavaScript and iOS (TUSKit); Kotlin (Ktus) and Dart clients are community projects. No Rust client is listed, only Rust servers.
- **Immich v4** already contains a resumable ingest server, so a thin custom uploader could target Immich's upload API instead of a new service.
- **rclone:** v1.76.1; librclone is labelled "experimental".
- **Object lock:** only SeaweedFS among the open options, and that is unverified. ZFS holds are the simpler immutability layer.

### 5. Reaching the homelab

| Option | Relative-side burden | Notes |
|---|---|---|
| **Tailscale** (v1.106.7) | Second app, occupies the phone's VPN slot | Android auth key from a card or QR works; iOS unverified; relatives' devices fit in the 50 tagged-device allowance without using user seats |
| **Tailscale Funnel** | None | Public HTTPS name with TLS ending at home; unpublished bandwidth cap; exposes Immich's login to the internet |
| **Public HTTPS reverse proxy** | None | This is the owner's original wording ("public endpoint, not VPN-only"). Immich's docs accept it; the risk is an Immich zero-day |
| **Cloudflare Tunnel** | None | 100 MB cap, and Cloudflare sees plaintext; suitable only for end-to-end encrypted payloads such as Ente (whether Ente's upload parts stay under 100 MB is **unverified**) |
| Headscale 0.29.9 (released 2026-12-22), NetBird 0.85.2, Pangolin 1.28.3 | As Tailscale, or none for Pangolin | Self-hosted exits; Pangolin needs a VPS that terminates TLS (secondary source) |

In-app tunnel embedding: libtailscale's README still gives no platform list or maturity statement, so Android embedding remains unproven.

### 6. Keep-forever and tamper resistance

- ZFS snapshots with holds (sanoid 2.3.0, zrepl 0.7.0), with a pull-based replica via syncoid or zrepl. This is the real "device cannot destroy history" control for every stack.
- Proxmox Backup Server as a second copy; FUTO Backups as a possible off-site for the Immich library.
- restic append-only is partial (F1-S1).

### 7. Monitoring and nudges

- Healthchecks (v5.1) gives a dead-man switch per device; its Matrix integration is from memory, **unverified** this pass.
- Also available: Uptime Kuma 2.5.13, ntfy 2.38.4, Backrest's Healthchecks hook.
- Immich's Apprise channel covers Immich events, not backup staleness.
- **Nothing found gives a per-person view across Immich and a backup engine** (one search, negative). This must be built.

### 8. Identity and enrollment

- Immich: native passkeys, OAuth with auto-register and auto-launch.
- Pocket ID v3.3.0: admin "login code" links and signup-token links with expiry and use limits (from a docs mirror), which can be printed as a QR code.
- Tailscale auth keys; UrBackup per-client preconfigured installers.
- No tool issues one code that configures everything.

### 9. Viewing and sharing

- Immich external libraries mounted `:ro` cannot be deleted from the UI. Dedup is per library, and the v4 scanner was rewritten for speed. A separate store can therefore remain the archive of record.
- PhotoPrism (build 261029) and Memories (v11.1.5) are alternatives, not re-verified.

### 10. Whole-product baselines

| Product | What the family gets | Cost |
|---|---|---|
| **Synology** (Photos + Drive + Active Backup) | Phone photo backup, desktop agents with central administration; relay access and immutable snapshots are **unverified** this pass | DS225+ about $340–365, DS425+ about $580, diskless, mid-2026 retail |
| **Ente cloud** | One app family, end-to-end encrypted, up to 5 family members | 1 TB $119.88/year; 2 TB $239.88/year |
| **Backblaze Personal** | Desktop only, vendor-readable | $99 per computer per year |
| CrashPlan, QNAP, Ugreen, Umbrel/CasaOS bundles | Not checked | — |

Synology is the baseline to beat: about 10–30 hours of setup and no code, but it is proprietary, is not Proxmox-native, and has no private-class client encryption.

## Composed stacks

### Stack A: Immich + UrBackup + Tailscale/Funnel + ZFS + Healthchecks + Matrix (recommended starting point)

- **Out of the box:**
  - phones including iPhones;
  - desktop photo folders (Immich CLI `--watch`);
  - desktop documents with server-pushed configuration, silent signed updates and cross-client hash skip;
  - central administration;
  - keep-forever by held snapshots;
  - a family photo viewer.
- **Not met:**
  - Class P is not client-encrypted (encrypted in transit and by ZFS at rest; the admin can read it);
  - no cross-user transfer dedup for phones;
  - Immich users can delete (recoverable from snapshots);
  - two phone apps if Tailscale is used.
- **Glue:**
  1. Status aggregator reading the Immich admin API, UrBackup status and Healthchecks, posting to Matrix and email: 30–60 h.
  2. Enrollment kit generator (creates the Immich user, the UrBackup client and installer, the Tailscale key, and a printable card with QR): 20–40 h.
  3. Nightly archive-of-record job (hash-indexed hard-link copy of Immich originals plus a provenance dump into a held dataset; this also recovers storage dedup): 15–30 h.
- **Effort:** 20–40 h setup plus 65–130 h glue.
- **First protection:** owner's household in 1–2 weekends; relatives at the next visit.
- **Upkeep:** 1–3 h/month.
- **Risks:** Immich upgrade churn; UrBackup's single maintainer; phone background upload on aggressive OEM builds.

### Stack B: Stack A with restic + rest-server (append-only) and Backrest for Class P

- **Adds:** true client-side encryption for private files, and a public format with two implementations.
- **Loses:** central fleet control and silent updates, so more glue: a per-device config and installer generator plus an updater (40–80 h), and a homelab-side `restic check` feeding the status.
- **Effort:** about 125–250 h in total.
- **Upkeep:** 2–4 h/month.
- **Risks:** Backrest is a single-maintainer project and its UI is not built for relatives; custody of the repository keys.

### Stack C: Ente self-hosted for everything (the "one app" option)

- **Out of the box:**
  - one app family on Android, iOS and desktop;
  - everything end-to-end encrypted, so the endpoint can be public with no VPN on phones;
  - escrow through Legacy contacts or kits;
  - a plaintext archive of record on ZFS through a scheduled CLI export per account, which an Immich `:ro` library can then display.
- **Not met:** cross-user dedup; a delete lock (whether the export mirrors deletions is **unverified**); admin-readable data without the export step.
- **Other costs:** hidden endpoint setup on each phone; an object store is needed after MinIO; self-hosting is community-supported.
- **Glue:** export scheduling, aggregator and kit: 60–120 h.
- **Risks:** self-hosting is second-class for Ente; 33 client releases a year.

### Stack D: Synology appliance replicated to Proxmox

- **Out of the box:** phone photos, desktop agents, central administration; the vendor relay and snapshot immutability are unverified.
- **Glue:** replication to ZFS plus the same aggregator: 30–60 h.
- **Risks:** vendor lock-in and drive policy; hardware cost; weakest fit with the owner's existing homelab.

## Goals no existing part meets

| Goal | Closest existing help | Code worth writing |
|---|---|---|
| Per-person "all backed up as of X" and nudges across engines | Healthchecks, Immich API, UrBackup status | Status aggregator and Matrix/email nudger |
| One printed code enrolls a person | Pocket ID signup links, Tailscale auth keys, UrBackup preconfigured installers | Kit generator |
| Discovery and the quarterly "anything new?" audit | None (UrBackup only pushes fixed paths) | Small desktop scanner reporting to the aggregator |
| Cross-user transfer dedup for phone photos | Immich per-user check; UrBackup for desktops | Hash pre-check shim in front of Immich's upload API, or an upstream contribution. Untested zero-code alternatives: one shared uploader account, or accept storage-level dedup only |
| App-layer delete lock for photos | None in Immich or Ente | None needed: ZFS holds plus the archive-of-record job |
| One app for the family member | Ente comes closest | Defer; write only if the status tool grows into it |

## Sources (all accessed 2026-12-22)

- Immich v4.0.0 release notes: https://immich.app/blog/v4.0.0-release
- Immich v4.0.1 source and docs (git tag, sparse clone of https://github.com/immich-app/immich): `docs/docs/FAQ.mdx`, `features/mobile-backup.md`, `features/mobile-app.mdx`, `features/libraries.md`, `features/command-line-interface.md`, `administration/system-settings.md`, `administration/oauth.md`, `administration/system-integrity.md`, `guides/remote-access.md`, `server/src/repositories/asset.repository.ts`, `server/src/services/asset-upload.service.ts`, `server/src/services/futo-backups.service.ts`
- FUTO Backups (secondary): https://www.blogspan.net/immich-futo-backups-cloud-beta/ and https://zeli.app/story/50957839
- UrBackup manual: https://www.urbackup.org/administration_manual.html
- UrBackup downloads: https://www.urbackup.org/download.html
- UrBackup changelog (search extract): https://wwwold.urbackup.org/server_changelog.html
- Tailscale pricing: https://tailscale.com/pricing
- Tailscale Funnel: https://tailscale.com/kb/1223/funnel
- Tailscale Android strings and MDM settings: https://github.com/tailscale/tailscale-android (commit e2465cc, 2026-12-18)
- Tailscale system policies (search extract): https://tailscale.com/docs/features/tailscale-system-policies.md
- libtailscale README: https://raw.githubusercontent.com/tailscale/libtailscale/main/README.md
- Headscale changelog: https://raw.githubusercontent.com/juanfont/headscale/main/CHANGELOG.md
- restic blog index: https://restic.net/blog/
- Backrest README: https://raw.githubusercontent.com/garethgeorge/backrest/main/README.md
- Duplicati pricing (search extract): https://duplicati.com/pricing
- Minarca features: https://minarca.org/en_CA/features
- Proxmox Backup Server roadmap (search extract): https://pbs.proxmox.com/wiki/Roadmap
- Syncthing untrusted devices: https://docs.syncthing.net/users/untrusted.html
- Syncthing ignoreDelete: https://docs.syncthing.net/advanced/folder-ignoredelete.html
- Syncthing-Fork README: https://raw.githubusercontent.com/researchxxl/syncthing-android/main/README.md
- tus implementations: https://tus.io/implementations
- Garage S3 compatibility: https://garagehq.deuxfleurs.fr/documentation/reference-manual/s3-compatibility/
- SeaweedFS object lock (unofficial mirror): https://deepwiki.com/seaweedfs/seaweedfs/7.1-object-locking-and-worm
- MinIO status (secondary): https://linuxiac.com/minio-ends-active-development/
- librclone README: https://raw.githubusercontent.com/rclone/rclone/master/librclone/README.md
- Healthchecks changelog: https://raw.githubusercontent.com/healthchecks/healthchecks/master/CHANGELOG.md
- Pocket ID user management (staging mirror, search extract): https://49c81817.pocket-id-website.pages.dev/docs/setup/user-management
- Ente self-hosting: https://ente.com/help/self-hosting/
- Ente pricing: https://ente.com/pricing
- Ente Legacy (search extract): https://ente.com/help/photos/features/account/legacy/
- Ente CLI README: https://raw.githubusercontent.com/ente-io/ente/main/cli/README.md
- Ente watch folders (search extract): https://help.ente.io/photos/features/watch-folders
- PhotoSync: https://www.photosync-app.com/home
- Parachute (search extract): https://apps.apple.com/app/id6749824842
- Synology Active Backup spec (search extract): https://www.synology.com/en-us/dsm/7.3/software_spec/abb
- Synology prices (secondary): https://computingforgeeks.com/nas-prices/
- Backblaze pricing (search extract): https://www.backblaze.com/cloud-backup/personal/pricing
- Pangolin comparison (secondary): https://www.bitdoze.com/pangolin-cloudflare-tunnels-alternative/
- Version tags for all projects: `git ls-remote --tags` against github.com
- Repo context: `/home/user/reliquary/docs/research/design-review-2026-10.md` (sections 5–7), `/home/user/reliquary/docs/research/f1-build-adopt-fork-compose.md`, `/home/user/reliquary/spikes/F1-S1/README.md`

**Access limits:** the GitHub web UI and API were unavailable, so issue trackers were not read. Release dates are known only where a project site gave them; elsewhere only the tag is known.
