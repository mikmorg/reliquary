# Usability review: Reliquary as a relative meets it

- **Date:** 2026-12-25. **Status:** findings and proposals, nothing built yet. For the owner to choose from.
- **How it was done:** every screen of the built app was looked at as pictures (wide and narrow window), in the order a relative meets them, starting from the invitation message. Each finding below was checked against the app as built.
- **Who it was read as:** someone like the owner's dad: uses a Windows computer and an iPhone, reads messages on the phone, does not know what a tray icon or a folder path is.

## A. Things that can stop a person before they start

| # | What happens today | Proposal |
|---|---|---|
| A1 | The invitation is a link in a message. Most people read messages on their phone, and the phone page says "open this same message on your computer". Many relatives have no way to do that, and the code is 32 letters and digits, too long to type. | Give every invitation a short form: a plain address and three or four ordinary words. The phone page says: "On your computer, go to *address* and type *river apple seven moon*." |
| A2 | The download and the installer raise warnings the page never mentions: the browser may say the file "isn't commonly downloaded", then Windows says "Windows protected your PC". The file is called `Reliquary (a3f9…@address).exe`, which looks odd. | Best: a code-signing certificate, which removes the Windows warning. Otherwise the invitation page shows a picture of each warning and exactly what to click, before the person meets it. |
| A3 | Nothing in the app mentions phones unless Apple's iCloud for Windows is already installed. Most of the family's photos are on iPhones, so the main source of photos cannot be found from inside the app. | A "Photos from your phone" entry in the first run and on the main screen. It asks "iPhone or Android?" and walks through the set-up with pictures: iCloud for Windows, a Google export, or the cable. |

## B. Words that promise more, or something else, than is true

| # | What happens today | Proposal |
|---|---|---|
| B1 | After sending, the app says "The whole family can see them now". Nobody can: there is no place to look at what others shared. The first question a relative will ask is "so where do I see them?" | Either build a simple way to look (see the brief: it was part of the first win), or until then say "These are kept for the whole family" and nothing about seeing. |
| B2 | "Safe at home" is the central phrase. To a relative, "home" is their own house, so it reads as "safe on my computer". | Say whose home, or avoid the word: "safe in the family archive" or "safe at Mike's house". |
| B3 | The thing has three names: "Reliquary" (window, tray, notices, Start menu), "Family archive" (headings) and "home". A notice titled "Reliquary" may not be recognised. | One name everywhere. Let the organiser choose it at set-up, for example "The Morgan family archive", and use "Reliquary" only as small print. |
| B4 | That the organiser can always see "Only me and Mike" folders is said once, on a screen that people who use the search never visit. | Repeat one short line under the list of found collections. |

## C. The main screen

| # | What happens today | Proposal |
|---|---|---|
| C1 | There is no single answer to "is everything all right?". The state of each folder is one line of small grey text: "Watching · 9 safe at home · 1 waiting for your OK · 1 skipped · 1 held back". The largest button is "Watch another folder", which is rarely needed. | Start the screen with one large line and, when there is something to do, one large button: "Everything is safe." or "6 new photos are waiting for your OK. [Look at them]". Make "Watch another folder" a quiet button. |
| C2 | The picture beside each folder is a rounded rectangle that looks like an empty tick box. | A folder picture, or none. |
| C3 | "Add new items without asking me" is a tick box on every folder's line. One stray click changes what leaves the computer, without a question. | Move it under "More", and confirm in one sentence what it means. |
| C4 | Much of the important text is small (13 to 15 points on screen) and grey. | Nothing below 16, body text at 18, and a "Larger text" switch. Follow the computer's own text-size setting. |
| C5 | There is no help, no settings, and no way to tell the organiser that something looks wrong. | A "Help" entry with five plain questions answered, and a button "Tell Mike something is wrong" that prepares a message with the details he needs. |
| C6 | Closing the window hides the app without a word. Pausing is only in the menu of the tray icon, which Windows 11 hides by default. | The first time the window is closed, say once: "It keeps working in the background. To open it again, …". Put "Pause" in the window as well. |

## D. Reviewing and sending

| # | What happens today | Proposal |
|---|---|---|
| D1 | In the list of found collections a person must choose who sees "Documents · 14 documents" without being able to look at what is in it. | A "Show me" button on each line that opens a few examples, or the folder itself. |
| D2 | A first collection can take days to send. The sending screen shows "Sending 3 of 1,840" with no time left, and says nothing about switching the computer off. | "About 3 days left. It works whenever this computer is on. You can use it as usual and switch it off at night; it carries on by itself." |
| D3 | After pressing "Add 14 items" there is no "Stop, that was a mistake". Removal can only be asked for one item at a time. | A "Stop sending" button while sending, and "Ask to remove" for a whole folder or a ticked selection. |
| D4 | The report opens with four numbers and their explanations. It is correct, but a lot to read for someone who only wants to say yes. | Lead with one sentence above the numbers: "14 photos from Pictures will be added, for the whole family." The numbers stay below for those who want them. |
| D5 | The small message at the bottom ("Put back IMG_2044.png.") stays when the screen changes, and appears over screens it has nothing to do with. | Remove it when the person moves on. |
| D6 | For photos still in iCloud the app says: "right-click the folder in File Explorer and choose Always keep on this device". | A button that opens the right folder, and a picture of the menu. |

## E. When things change later

| # | What happens today | Proposal |
|---|---|---|
| E1 | If a watched folder is renamed or moved, the app says "Not connected. Plug the drive back in and it carries on." That advice is wrong, and there is no way to say where the folder is now. | "Can't find this folder. Was it on a drive that is unplugged, or has it moved? [Show me where it is now]" |
| E2 | Clicking a notice ("6 new items are waiting for your OK") does not lead anywhere in particular. | It opens the report it speaks of. |
| E3 | On a second computer the app says "the same folders as on your old computer". Someone with a desktop and a laptop has no old computer. | "…as on your other computer." |
| E4 | In "Get something back", the button that removes a thing from the list is called "Take off". | "Remove from this list". |
| E5 | Nothing says how to stop altogether, or what happens to a person's things if they remove the app. | A help entry: "If you want to stop". |

## F. Questions only the owner can answer

1. **Does any couple share one Windows account?** The app is one person per account, so both people's things would be filed under one name.
2. **Does anyone need a language other than English?** Every word is English today.
3. **Who helps when you are not available?** There is one organiser. A second person who can confirm computers and answer requests may be worth having.
4. **Would you rather have B1 solved by building a simple way to look, or by changing the words for now?**

## What already works well, and should be kept

- Nothing is sent before a yes, and every screen says so in plain words.
- Holding back and putting back are easy to find and to undo.
- The messages for trouble say whether anything is lost.
- Getting something back needs no help from the organiser.

## Suggested order

1. **A1 to A3 and B1 to B2.** Without them a relative may never get in, never add phone photos, or misunderstand what the app has done.
2. **C1 to C6.** The screen people see most.
3. **D and E.** Polishing of steps that already work.

The next step proposed is to draw the changed screens in the clickable mock-up for the owner to react to, before anything is built.
