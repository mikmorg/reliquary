# Trial: one shared "Family" album in Immich

- **Status:** Proposed, 2026-12-22. Awaiting the owner's go-ahead.
- **Why:** the brief (`docs/BRIEF.md`) asks for one cohesive way for relatives to add shared photos, videos and files. The owner already runs Immich. This trial finds out, in a few weeks and with no code, whether relatives will use it and which of its gaps matter, before deciding whether to build a purpose-built web app.
- **Assumption made:** the owner did not pick a direction when asked, so this plan assumes "try Immich first, decide about building afterwards". Nothing here prevents building later.

## How it works for a relative

1. Install Immich from the app store (or open the web address on a computer) and sign in with the family login.
2. Open the **Family** album.
3. Tap **Add**, choose photos or videos, confirm.

That is the whole procedure. Camera-roll backup stays switched off. Whatever is in the Family album is what the whole family sees. There is no folder to copy things into.

## What has been checked, and how

| Fact | Basis |
|---|---|
| A shared album can have members as editors who add their own photos and videos | Immich docs, `features/sharing.md` (read 2026-12-22) |
| Adding photos that exist only on the phone to an album uploads them first, then links them | Mobile app source, `action.provider.dart` (`localAssetsToUpload` → upload → `linkUploadedAssetToAlbum`), main branch 2026-12-22. Read, not run. |
| Sign-in through an OIDC provider, with accounts created at first sign-in and an optional per-user quota | Immich docs, `administration/oauth.md` |
| Deleted items go to a bin for 30 days by default; the administrator can change the period | Immich docs, `administration/system-settings.md` |
| Only images and videos are accepted | Immich docs, `features/supported-formats.md`; earlier source check |
| Duplicate checking is per user, not across the family | `docs/research/outbox-candidates-2026-12.md` |

## Setup (owner, an evening or two)

1. Bring Immich to a current release and take a backup of its database and library first.
2. Turn on sign-in through the existing single sign-on, with automatic account creation.
3. Create the **Family** album from the owner's account and add each trial participant as an editor.
4. Lengthen the bin period (for example to a year) so that a mistaken deletion is easy to undo.
5. Make sure the Immich library and database are included in the off-site copy, with versions kept, so that nothing a relative deletes is ever gone for good.
6. Write a one-page guide with screenshots for the three steps above.

## Who

The owner's household first, then one or two relatives in another home: one on Android, one on iPhone, at least one who is not technical.

## Checks

| # | Check | Pass |
|---|---|---|
| 1 | Phone, Android and iPhone: add 20 photos and one large video to Family | All appear for another member; the upload survives the screen locking |
| 2 | Computer, Windows and Linux, in a browser: drag in about 500 photos | All arrive; a dropped connection can be retried without starting over |
| 3 | A member deletes one of their own items | It is in the bin, the owner can restore it, and after the bin is emptied it can still be recovered from the backup |
| 4 | A member tries to remove someone else's item | Not possible, or the result is recorded if it is |
| 5 | Someone tries to add a PDF or other document | Refused; note each time a relative actually wanted this |
| 6 | Two members add the same photo | Record what the family sees (one item or two) |
| 7 | A non-technical relative follows the one-page guide alone | Installed, signed in and five photos added in about ten minutes, without phoning the owner |
| 8 | The owner loads one relative's old photo folder from a disk into their account and the Family album | Completes; dates and order are sensible |

## After three to four weeks, decide

Stay with Immich if relatives add things without help and the gaps below are tolerable. Build the purpose-built web app if any of these proved to matter:

- relatives repeatedly wanted to add documents or other non-media files;
- a deletion caused real trouble, or the owner wants removal strictly by request;
- duplicates across members cluttered the album or wasted noticeable space;
- adding from computers through the browser was too clumsy.

Whatever is decided, the photos collected during the trial stay in Immich as ordinary files and can be carried into anything built later.
