# The Reliquary client: what a relative installs

- **Status:** Built. The owner's own words are in `docs/BRIEF.md`; details marked "proposed design" were not each confirmed by the owner and can still change. See "Where this stands" at the end.
- **Phones:** phone apps are deferred indefinitely (they need paid developer accounts). The desktop app also collects phone photos by way of the phone's cloud.
- **Scope for now:** collection (getting files from a relative's devices) and reconciliation (working out what the archive already holds, what is new and what is skipped). Browsing what the family has shared, and any use of Immich, are set aside until this part is right.
- **Words:** since the usability review the app is called "Family archive" everywhere, and says "in the family archive" where this text once said "at home", because a relative's home is their own. What else changed is under "After the usability review".
- **Mock-up:** a clickable prototype of the desktop app exists as a private artifact (link in the session of this date). It shows the first run, the sharing choice, the report and holding back. Example names, folders and numbers only.

## Aim

One app that lets a family member put photos, videos and occasional files into the shared family archive, with nothing to learn.

- **On a computer** it is a background program that watches the folders the person names.
- **Phone photos** reach it through the computer: from iCloud Photos, from a Google Photos export, or from a phone plugged in by cable. A phone app is deferred.
- **Always**, a report comes first and nothing is sent until the person agrees.

## Rules

1. **Nothing leaves without a yes.** The person says yes to each folder, and by default reviews a report before anything is sent. Sending without the report is something a person switches on, never the starting state.
2. **One way only.** The client reads, and never changes, moves or deletes anything on the device. It writes files only when the person asks for something back, and then never over a file that is there. Deleting or moving a file on the device never removes it from the archive.
3. **What the app skips is explained.** Every file the app skips by itself has a plain reason, and the person can see and change it.
4. **Holding back is never final.** Anything the person chooses not to send stays on the computer, is not sent, and can be put back at any time.
5. **No password.** The invitation link signs the device in once and it stays signed in.
6. **It says what happened.** "Safe" is said only once the home server confirms it holds the file.
7. **Nothing is lost by accident.** People ask for removal; they cannot delete.
8. **It is a second copy.** The app says so, and never suggests that originals can now be deleted.
9. **It always says who will see it.** Each folder is either for the whole family or only for the person and the organiser. The report repeats which, at the moment of agreeing.
10. **It looks after itself.** It updates itself and resumes after a restart or a lost connection.

## Who can see it

The owner asked for a choice between sharing with the whole family and sharing only with the owner, so the app can also hold a relative's more personal files. The rest of this section is proposed design.

- **Two levels**, chosen per watched folder:
  - **The whole family** can see it.
  - **Only me and [organiser's name]** can see it.
- **Not hidden from the organiser, and not encrypted.** The second level keeps things from the rest of the family. The organiser, and anyone who can get into the home server, can read them. The app's wording must never suggest otherwise.
- **Where the choice is made:** on each line of the guided-mode findings list, and when a folder is added by hand. It is shown on the folder's line on the Home screen and at the top of every report.
- **Starting choice (agreed by the owner):** the whole family for collections of photos and videos; only me and the organiser for folders of documents. The person can change it before agreeing.
- **Changing it later (agreed by the owner):** the person can open something up to the whole family at any time. Taking something back from the family goes to the organiser as a request, like removal, because others may already have seen it.
- **Looked over before the family sees it (the owner asked for this on 2027-01-01):** what is kept for the whole family is stored and confirmed at once, like everything else, but waits until the organiser has let it through, or the server has on the organiser's behalf. Until then it counts as seen by nobody but the person and the organiser. The organiser may let it through or keep it between the two of them; the app does not tell the person which, so the organiser is reminded to. How: `docs/OPERATING.md`, "Looking over".
- **The same file from two people:** the level belongs to each person's own record of the file (the sighting), not to the file. If one person keeps a file personal and another shares an identical file with the family, the family sees it through the second person only.
- **"Already safe" stays discreet:** the report says a file is already held, but names who added it only when that person shared it with the whole family and it has been looked over.
- **When Claude looks it over:** the organiser can have the pictures in a folder looked over by Claude, a service on the internet (`docs/OPERATING.md`). The app then says so, because something leaves the archive's house: once as a notice, and from then on beside the folder, at the top of its report and under "Who can see my things?" in the help.
- **Or not (the owner asked for this on 2027-01-02):** the person can choose that only the organiser looks something over, never Claude: a whole folder ("More" beside it), a folder inside it, or one file (when looking at it). It can be chosen at any time, also before Claude looks at anything, and covers what comes into that folder later. The server is told at once, by hashes and never by names, and keeps to it whatever the organiser switches on, also where somebody else has the same picture. It cannot take back what Claude has seen already, and the app says so. A folder that is renamed has to be chosen again for what comes into it later; what was in it stays covered. It is not secrecy from the organiser, and the words must not suggest it.
- **Kinds of file:** personal folders will hold more than photos. The organiser's list of accepted kinds is therefore set separately for each level, with the personal level accepting most ordinary files.

## The report

The same wherever it appears. It opens with who will see the files, then puts every file in the folder in exactly one group:

| Group | Meaning | What the person can do |
|---|---|---|
| **Already safe** | The archive already holds a file with identical content, from this person or anyone in the family. It will not be sent again. | Nothing needed. |
| **Will be added** | Not in the archive, not skipped, not held back. Shown with count, total size and a rough time. | Open the list of folders inside; untick a folder, or look inside one and click single items, to hold them back. |
| **Held back by you** | The person chose not to send these. | "Put back" on any line. |
| **Skipped by the app** | The app skipped these by a rule. Shown with the reasons. | "See why, or change it" opens the rules. |

A further line appears only when needed: **Could not be read** (locked, no permission, or not actually on the device), with the names, so nothing is skipped silently.

The report is the consent step. Each accepted report is kept, so the person and the organiser can later see what was agreed and when.

## Holding back, and putting back

The owner asked that the review let a person withhold particular files indefinitely, and undo that if it was done by mistake. The rest of this section is proposed design.

**Holding back**

- In the report, under "Will be added", the person can untick a whole folder, or choose "Look inside" and click single photos or files. Photos are shown as pictures, not file names.
- A held-back item is not sent now and is not offered again in later reports. It is held back **indefinitely**, until the person puts it back.
- Holding back a folder also holds back anything that appears in it later.
- Nothing on the computer is touched.

**Three ways to undo**, from quickest to slowest:

1. **Straight away.** Each time something is held back, a bar appears: "Held back IMG_2048. Undo". Inside a folder, clicking the picture a second time does the same.
2. **In any report.** "Held back by you" is always one of the four groups, with its count, even when the count is zero. Every held-back item is listed there with a "Put back" button. The Home screen shows the count on the folder's line ("541 held back") and its button opens the report.
3. **By reminder (kept by the owner).** When the app next asks "anything new to add?", it also says how many items are held back in each folder, with a link to the list. This is for the mistake nobody noticed.

**Putting back**

- A put-back item joins "Will be added". It is sent when the person next presses the button on that folder's report; the Home screen shows it as "N waiting for your OK".
- In a folder set to add new items without asking, putting back is itself the yes, and the item is sent.

**What holding back is not**

- It is not removal. Holding back applies only to things not yet sent. Something already in the archive is taken out by "Ask to remove", which goes to the organiser.
- It is not an ignore rule. Rules are the app's own judgement about kinds of file (screenshots, system files) and live on a separate screen. Held-back items are the person's own choices about particular things, and are kept apart so they are easy to find again.

**Underneath**

- A held-back item is recorded by its content as well as its place, so renaming or moving the file does not release it.
- The local index gives each held-back item its own state and the date it was held back.

## Looking inside a very large folder

Proposed design, shown in the mock-up. Revised after the owner found the first version "a bit too specific to pictures and videos": it now treats every kind of file the same way, and pictures are one case among several.

The problem: a folder can hold thousands of files, nobody will look at them all, and yet the person must be able to find and hold back the few they would not want sent.

**Principles**

1. **Looking is optional.** The report's button works without opening anything. The first line inside a folder says so: "You do not have to look through them."
2. **Never one long list.** A folder is always shown as groups first.
3. **Any kind of file.** Nothing in the view assumes photos. Documents, spreadsheets, scans, videos and pictures all appear, each shown in the way that suits it.
4. **The app points at what is worth checking**, so the person need not hunt.
5. **A tick always means "will be added".** The same rule at every level. A dash in the tick means part of that group is held back.
6. **Every hold-back can be undone on the spot**, and all of them are listed in the report.

**Three levels**

| Level | What the person sees | What they can do |
|---|---|---|
| **Folder** | "Worth a look", then everything arranged in groups. Each group is one line: a tick, its name, how many items, and what kinds of file it mostly holds. | Change how it is arranged. Untick a whole group. Open one. |
| **Group** | A screenful at a time (24 items, then "Show 24 more"), with one tick for "Everything here" and one per item. | Untick single items, a day, or everything. Click an item to look at it. |
| **One item** | The item large enough to decide about, with its name, where it is, date and size, Previous and Next, and one button: "Hold this one back" or "Put this one back". | Decide about one item at a time. |

**Three ways to arrange a folder**, chosen with one control:

- **By folder:** the sub-folders the person already made. The default, because it is how they think of their own files.
- **By date:** by year, then month, then day. The default when a folder has no structure of its own, such as a camera or phone folder.
- **By kind of file:** pictures, videos, PDF documents, Word documents, spreadsheets, and so on.

The three are views of the same files. Something held back in one view is held back in the others.

**How a group is shown** depends on what is in it:

- **Mostly pictures or videos:** as pictures, under a heading for each day, each day with its own tick.
- **Anything else:** as a plain list, in order of folder and name, under a heading for each folder with its own tick. Each row has a tick, a small label for the kind of file, the name, its date and its size. "Newer version" marks a file of which an earlier version is at home already.

**Find by name** stands above the folders in the report and inside each folder. It looks in the names of files and folders, and one tick holds back everything it finds.

**How one item is shown:** a picture as a picture, and otherwise as much of the beginning as is needed to recognise it:

| Kind of file | What is shown |
|---|---|
| PDF | The first page |
| Word, LibreOffice, text, web page, presentation | The opening text |
| Excel, LibreOffice, CSV | The first rows of the first sheet |
| Saved email; mailbox in the common text format | Who, when, subject, text and names of attachments; a list of the first messages |
| Zip and similar | What is inside: names and sizes |
| Outlook mailbox, database, older Word file, drawing and so on | One sentence on what it is |
| Anything locked with its own password | That it is locked, and that the archive does not keep the password |

This is made on the person's own computer, only for the one item they opened, and is neither sent anywhere nor used to decide anything. (First pages of PDFs, and files fetched from the archive for a look, are kept for a while in the app's own folder, like the previews of pictures.) A button opens the file in its usual program, for a proper look.

**"Worth a look"** is worked out on the computer from file names, sizes and other plain facts. The contents of files are not analysed.

- **Newer versions of files that are in the archive already**, so that edits stand apart from new files.
- **The largest files**, as a list with sizes. These decide how long sending takes.
- **Names that suggest something personal**: tax, bank, payslip, passport, medical, insurance, passwords. Most useful for a folder the whole family will see.
- **Saved from the internet or from messages**: things the person did not make themselves.

A group appears only when it has something in it. These groups only point (agreed by the owner): the app never unticks anything because of its name, size or origin, even in a folder the whole family will see.

**How it stays quick with thousands of files**

- Groups and counts come from the local index, which already exists for the report, so the folder level appears at once.
- Previews are made only for what is on screen.

**After something has been sent**, items already safe are shown with their tick locked and the word "Safe". Holding back applies only to what has not been sent.

**In the report**, held-back things are summed up when there are many: one line per folder ("81 items in Scans and letters") with "Show them" and "Put all back".

**Not in the design:** reading or analysing the contents of files, recognising faces, and selecting a range by dragging or Shift-clicking.

## Reconciliation: how the groups are worked out

Three records:

- **Local index**, on the device. One line per file in a watched folder or chosen album: where it is, size, modified time, content hash, which rule (if any) left it out, and its state.
- **Holdings**, on the server. The set of content hashes the archive holds, for the whole family.
- **Sightings**, on the server. For every file in an accepted report, including those already held: which person and device, the folder and file name, the modified time, the hash, and who may see it (the whole family, or only the person and the organiser). This is what later answers "where did this come from?" and "what did I put in?", even for a file someone else sent first.

The steps:

1. Apply the ignore rules. Matching files are **skipped** and are not hashed.
2. Hash the rest (SHA-256 of the whole file). The local index remembers hashes, so only new or changed files are hashed on later passes.
3. Ask the server, in batches, which of those hashes it holds. Held → **already safe**. Not held → **will be added**.
4. On acceptance: upload what is to be added; record sightings for both groups; mark each file safe only when the server confirms it.

When it runs: when a folder or album is added; when the device reports a change; after a rule is changed; and on a schedule (a full pass, weekly by default). The scheduled pass also re-asks the server about files already marked safe. If the server no longer holds one, the file goes back to "will be added" and the organiser is told, so drift in either direction is caught.

File states: skipped · held back · already safe · waiting for OK · queued · sending · safe · could not be read.

Known limit: matching is by identical content. The same picture saved twice in different forms (sent through a messaging app, exported in another format, edited) counts as two different files.

## Ignore rules

Three layers. The first match decides.

1. **Built in, always on.** Hidden and system files, temporary and partial files, operating-system clutter (`Thumbs.db`, `desktop.ini`, `.DS_Store`, `~$*`, `*.tmp`, `*.part`, `*.crdownload`), programs and installers, parts of programs that can be downloaded again (`node_modules`), the app's own files.
2. **Set by the organiser for the whole family.** Which kinds of file are accepted at all (default: photos, videos, documents, scans), a largest file size, and any family-wide exclusions. Relatives see these as locked lines marked "set by the family organiser".
3. **Chosen by the person, per folder or album.**
   - Plain switches, on by default: skip screenshots; skip pictures too small to be photos.
   - Particular folders and files the person does not want sent are not rules. They are held back (see above), and are listed in the report rather than here.

Underneath, every rule is one line in a pattern list in the familiar `.gitignore` style, so the organiser can read and write them directly. Relatives only see switches and names. Each rule carries a plain reason, which is what the report shows.

Changing a rule re-runs the report. Rules decide only what is sent from now on; adding one never removes something already in the archive.

## First run

The owner first described two modes, one for a relative with little feel for technology (the example given was the owner's dad) and one for technically adept relatives, then concluded that they differ only in whether the app searches for collections by itself. So there is one first run with one fork. The owner's own points are recorded in `docs/BRIEF.md`; the detail below is proposed design.

| Step | What the person sees |
|---|---|
| Install | The invitation link installs the app and signs the person in. |
| Welcome | "Hello, [name]. You're in." and that they will choose who sees each folder. |
| How to start | Two choices: **Look for my photos, videos and documents** (the large one), or **I'll choose the folders myself**. |

**If the app looks:**

| Step | What the person sees |
|---|---|
| Finding | "Looking for photos, videos and documents on this computer." Nothing is sent. |
| Findings | "We found these on your computer": one line per collection, with its name, where it is in plain words, roughly how many items of what kind, and the years they span. Each line has three choices: the whole family · only me and [organiser's name] · don't add. The owner confirmed that even the least technical relative is shown all three. |
| One question | "Before anything is sent, should I show you what it is?" Two large choices; "Yes, ask me first" is the usual one and the larger. |
| The reports, one after another | After "Yes, ask me first" there is no main screen in between: the first report comes as soon as it is ready, each yes leads straight to the next report, and the main screen comes after the last. The smallest collection is looked through first, so the first report is there in seconds while the largest is still being read. Each report says how many more follow. (After "just add them" the main screen comes at once, already sending.) |

**If the person chooses by hand:** they go straight to Home, add folders one at a time, and say for each who should see it. They are not asked the question above: they always review the report before sending, and can switch a single folder to "add new items without asking" later. They can also run the search at any time from Home.

After either path the app sits in the tray and everything else is the same.

- **Where it looks:** Pictures, Videos, Desktop, Documents, Downloads, the iCloud Photos folder if present, other folders beside those (such as Genealogy or Dropbox), and other drives in the computer. It skips system folders, program folders and code.
- **What counts as a collection:** a folder, with its sub-folders, that holds a dozen photos, videos, documents or recordings after the ignore rules are applied. In Documents, on the Desktop and in the person's own folders, four papers are enough: letters and accounts are fewer than photos, and weigh more. "Papers" means PDFs, Word files, spreadsheets, family trees and the like, not the text and web pages that come with programs.
- **Yes** makes the collection a watched folder. **No** is remembered, and that collection is not offered again.
- **"Ask me first"** means each collection's report is shown for agreement before sending, and so are later batches of new files. **"Just add them"** means the app sends without showing the report first, and gives a short summary afterwards ("This week, 42 photos were added"). The answer becomes the starting setting for every folder, and can be changed later from the tray menu or per folder.
- **Every day:** the app starts with the computer and brings the watched folders up to date at start-up and through the day.
- **Every two to three months:** it quietly looks again for new collections. If it finds none, the person hears nothing. If it finds some, they get one notice with the same list of choices.

## Computer: watched folders

This is what a watched folder does once it exists, whether the search found it or the person added it by hand.

| Step | What the person sees |
|---|---|
| Invitation | A message from the organiser with one link. It downloads the app, which opens already signed in. |
| Welcome | "Hello, [name]. You're in." and the sharing sentence. |
| Home | The watched folders (none yet) and one button: Choose a folder to add. |
| Which folder | Pictures, Documents, Desktop by name, or "Another folder…". |
| Looking | "Looking through Pictures: 920 of 1,840 files checked. Nothing has been sent." |
| Report | The three groups and one button: "Add N items to the family archive". |
| After the yes | No screen of its own since 2026-12-27. The window goes on to the next thing that needs a yes, or to the main screen, and a small note says "You said yes to N items from Pictures. They are being sent in the background.", with "Stop sending Pictures". |
| Safe | On the main screen, once the archive has confirmed it: "N items from Pictures are safe in the family archive", who can see them, and some of the pictures themselves. Nothing to press. |

After the first agreement:

- **New files** are noticed, left alone until they have stopped changing for a few minutes, and classified the same way.
  - **Default: they wait for an OK.** One notice ("6 new items in Pictures are waiting for your OK."). Up to twelve are shown as the items themselves, each with a tick, and one button; more than that, the report. At most one notice a day for the whole computer.
  - **Option, per folder: "Add new items without asking me".** Under "More" on the folder's line; off until the person switches it on, and confirmed in one sentence; can be switched off at any time. The app offers it once by itself, after five yeses in a row to everything new in a folder (see "After the first relative tried it"). The ignore rules still apply, and the app still records what it sent, shown as a summary ("12 items were added from Pictures this week").
- **Changed files** (same name, new content) are treated as new items. The earlier version stays in the archive.
  - **Large files that keep changing**, such as mailboxes and databases (50 MB or more), are looked at again at most once a week, because every version is kept whole. The report lists them under "Changing all the time".
- **A file that another program keeps to itself** (Outlook and its mailbox) is listed as "Open in Outlook. It goes in soon after that is closed", and is tried again every quarter of an hour.
- **Renamed or moved files** have the same content, so they count as already safe. Only a new sighting is recorded.
- **Deleted files**: nothing happens in the archive.
- **A folder that is not there** (unplugged drive, unreachable network share) shows "not connected". It is never read as "everything was deleted".
- **Unsuitable choices** (a whole drive, the whole user folder, the Windows folder) are refused, with a suggestion to pick the folder that holds the photos.

Underneath: a small background service that starts at sign-in, with a tray icon, on Windows and Linux. It uses the operating system's file-change notices plus the scheduled full pass, because notices can be missed (network drives, sleep, limits on Linux). Uploads are resumable, a few at a time, and slow down or pause on battery or a metered connection.

## Everyday: tray, notices and problems

Proposed design. The owner has agreed that the tray menu has no "Quit". It is shown in the mock-up, including a "Show a situation" control for the problem cases.

### The tray icon

Closing the window does not stop the app. The first time, the window says so before it goes: "It keeps working in the background", and how to open it again. On Windows, where the installer leaves a "Family archive" picture on the desktop, it names that first ("double-click Family archive on your desktop"), because the picture near the clock is often hidden behind the small arrow. Where there is no such picture it names the one near the clock, as before.

While the app starts, the window's title reads "Family archive · Starting…" and the window itself says "Starting…", so that a slow computer does not look as if nothing happened.

The icon has four states and no more:

| State | Meaning | What hovering shows |
|---|---|---|
| Plain | Everything is safe | "Everything you added is safe." or, for a few minutes after something new appears, "Looking at 1 new item. The rest is safe." Before any folder was added: "No folder has been added yet." |
| Moving | Sending | "Sending 120 of 559" |
| Dot | Waiting for the person | "6 new items are waiting for your OK" |
| Warning | Something has been wrong for a while | "Can't reach the family archive. Nothing is lost." |

A click opens the window. The menu is short:

- Open
- One status line, the same words as above
- Pause for an hour · Pause until tomorrow (or Resume)
- Look for new things to add now

There is no "Quit" (agreed by the owner). A relative who quits would silently stop being protected; pausing ends by itself.

### Notices

Windows notifications, never more than one a day for the whole computer (also when two people share it), never at night. Seven kinds:

1. **Waiting:** "6 new items in Pictures are waiting for your OK." One notice speaks for all of a person's folders ("5 new items in 2 folders are waiting for your OK."). Its words are made at the moment it is shown, from what is true then; if nothing waits any more, it is not shown. It is held back while the window is open and for an hour after, because what waits is on the screen. Clicking it opens the first thing that waits.
   - **A first report is ready:** "Pictures is ready to add to the family archive. Nothing is sent until you say yes. Open Family archive to look."
   - **Reminders:** once when the oldest wait is a week old and once at three weeks, with the true age ("…, the oldest for a week. They are not in the family archive yet. Open Family archive to look at them."). Never a third for the same wait. "Not now" on a report puts the next one a week off.
2. **Finished:** "559 items from Pictures are safe in the family archive." Once per accepted batch, with the number the archive confirmed. It is not shown if the person has already seen the same sentence in the window.
3. **Weekly summary**, only for folders set to add without asking: "This week, 42 photos were added."
4. **Every two to three months:** new collections found, and how many items are held back.
5. **A problem that has lasted** (see below).
6. **A whole folder has gone** from the computer (see "Getting something back").
7. **iPhone photos have arrived**, for someone who set up iCloud from the app's steps: "Your iPhone photos have arrived on this computer. Open to choose who should see them."

With two people on the computer, a notice about one person's things begins with their name ("José: …").

Email is kept for one case the app cannot report itself: the computer has not been in touch for a long time.

### Problems

Every problem message says three things: what happened, whether anything is lost, and what to do (usually nothing). A problem the person cannot fix goes to the organiser, not to the person.

| Situation | What the person sees | What they must do |
|---|---|---|
| Cannot reach the home server | Nothing for the first day. Then: "Can't reach the family archive since Tuesday. Nothing is lost. It keeps trying." | Nothing |
| A watched folder is missing (drive unplugged) | On the folder's line: "Not connected. Plug in drive D: and it carries on." | Plug it in, or choose "Stop looking after this folder" |
| Some files could not be read | In the report: "Could not be read: 3", with names and the reason ("open in another program") | Usually nothing; it tries again |
| iCloud has not downloaded some photos yet | "Waiting for iCloud to download 240 photos." | Nothing |
| On battery or a metered connection | "Paused while on battery." | Nothing |
| The home archive is full | "The family archive is full. [Organiser] has been told." | Nothing |
| The computer was disconnected by the organiser | "This computer is no longer connected to the family archive. Ask [organiser] for a new invitation." | Ask the organiser |
| An update failed | Nothing. It retries; after a week the organiser is told. | Nothing |

### On each folder's line

Behind one "More" button: see the report · open up to the whole family (or ask to make it personal again) · add new files without asking · stop looking after this folder. The last says plainly that new files will no longer be added and that everything already in the archive stays there.

## Phone photos, collected by the computer

Most relatives' phones already copy their photos to iCloud or Google Photos. The desktop app can collect from there. Every route below feeds the same report and agreement as a watched folder, and none needs a developer account or a fee. Facts were checked on 2026-12-22 unless marked.

| Route | Computers | How automatic | Main limit |
|---|---|---|---|
| **iCloud Photos**, through Apple's own iCloud for Windows | Windows | Continuous once set up | The relative installs Apple's app and signs in. Nothing official for Linux. |
| **Google Photos**, through a scheduled export (Takeout) | Windows, Linux | Every two months; renewed once a year | Not live. The relative sets the export up yearly. |
| **Google Photos**, through Google's chooser | Windows, Linux | Only when the person does it | 2,000 items at a time, ticked by hand. |
| **Phone plugged in by cable** | Windows; Linux with more work | Only when plugged in | Sees only what is physically on the phone. |
| **A folder another product fills** (OneDrive or Dropbox camera upload) | Wherever that product runs | Continuous | Only for relatives who already use one. |

### iCloud Photos on Windows

- Apple's iCloud for Windows (free, from the Microsoft Store) shows iCloud Photos as a folder under Pictures. A photo, or the whole folder, can be set to "Always keep on this device".
- The desktop app recognises that folder and offers it by name ("Your iPhone photos"). From then on it is a watched folder like any other.
- Photos there can be stand-ins that are fetched when opened. The app must read the real file, and list any it cannot fetch under "Could not be read".
- Apple states that a photo deleted on another device is deleted from the PC too, even when kept on the device. That does not matter here: the archive never deletes.
- Some people report that keeping a large library downloaded is unreliable, or that smaller versions arrive instead of originals. This needs a test with a real library before it is relied on.
- This route covers only relatives who have iCloud Photos turned on. An iPhone whose photos are not in iCloud (for example because the free 5 GB is full) is reached by cable instead.

Most of the family's phones are iPhones and every iPhone owner has a Windows computer, so this is the main route for phone photos.

**Test before relying on it** (the owner, on one Windows PC, with a real iCloud library):

1. Install iCloud for Windows from the Microsoft Store, sign in, turn on Photos.
2. Set the iCloud Photos folder to "Always keep on this device" and leave it for a day.
3. Compare the number of items shown at icloud.com with the number of files in the folder.
4. Open 20 photos and 5 videos. Are they full size? Which formats? Is the moving part of a Live Photo there? Is an edited photo the edited or the original version?
5. Take a new photo on the phone. How long until it appears on the PC?
6. Note how much disk space the folder takes.
7. Before the download finishes, copy a not-yet-downloaded photo elsewhere with File Explorer. Does it download on demand or fail?
8. Copy a test picture from the PC into the iCloud Photos folder. Does it appear on the phone? (The design assumes so, and therefore never puts returned files there.)

Pass: the counts agree to within a handful, the files are full size, and a new photo arrives within an hour.

### iCloud Photos on Linux

Not needed: nobody in the family has an iPhone with only a Linux computer. For the record, Apple provides nothing, and the unofficial downloader (icloudpd) needs the person's Apple password, a fresh sign-in about every two months, and does not work when the account has Advanced Data Protection on.

### Google Photos

Since 31 March 2025 Google no longer lets any program read a person's whole library; a program can see only what it uploaded itself. Two official routes remain.

- **Scheduled export (Takeout).** The person asks Google once for an export of Google Photos only, repeated every two months for a year. Since June 2026 the later exports contain only what is new or edited. Google can deliver each export as a download link or straight into Drive, Dropbox, OneDrive or Box. The desktop app recognises an export archive (in Downloads, or in a cloud folder that syncs to the computer), unpacks it and runs the report. Delivered to OneDrive on a Windows PC, the archive should arrive without the person doing anything between yearly renewals; that chain is untested. Accounts in Google's Advanced Protection Programme cannot schedule exports. *From memory, not re-checked:* the archive holds the files as Google stores them, with a small data file beside each giving its date, place and description.
- **Google's chooser (Picker).** The app opens a Google window; the person ticks up to 2,000 items; the app downloads them. It needs a free Google developer project, and Google shows an "unverified app" warning unless the app passes Google's review. Whether videos come down in original quality is not confirmed.

*From memory:* photos Google stored in its reduced "Storage saver" quality are not identical to the originals, so they will not match a copy that came from a computer.

### Phone by cable

A plugged-in phone appears to the computer as a camera or storage device, and the app can import from it. Apple states that with iCloud Photos on, originals must be downloaded to the iPhone before they can be imported; photos held only in iCloud are not seen over the cable.

### Order to build

1. Watched folders (the core).
2. Recognise the iCloud Photos folder on Windows. Covers most of the family's phones for little extra work: it is a watched folder plus handling of stand-in files.
3. Import of Google export archives, for the Android phones.
4. Cable import, for phones whose photos are in neither cloud.
5. Google's chooser last, if at all.

## Deferred: phone apps

Kept for when phone apps are taken up again. The requirement recorded then: a phone must be able to send in bulk, not one photo at a time.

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

## Getting something back

The owner's requirement: a person can get their own things back without the owner's help. The rest is proposed design, shown in the mock-up. It replaces the plain "Things I added" list.

This is the moment the archive exists for, and the person may be upset. So: one button on the Home screen, "Get something back", and one question at the end, "Where should it go?".

### Finding it

One screen, three routes, in the order people are likely to need them:

1. **Type a word** from the name, the folder or the year. Results appear while typing, with those missing from this computer first.
2. **Missing from this computer.** Things in the archive that are no longer where the app found them. A folder that has gone completely is one line. Most of these will have been deleted on purpose, and the screen says what follows: "If you deleted them on purpose: the archive may now hold the only copy."
3. **Open a folder**, arranged by folder, date or kind of file, exactly as in the review. "Get all back" is offered at every level. Folders that are no longer watched are still listed.

There are no ticks here. A tick means "will be added" everywhere else in the app, so this part uses buttons that say "Get back".

**It says when something was never sent.** A search also finds what the person held back or has not yet agreed to send, marked "never sent. It is only on this computer". Finding nothing is explained too: what the app skipped, and folders it never watched, are not in the archive.

### Where it goes

Several things can be chosen before this step. It says what will happen before it happens:

| Situation | What is offered |
|---|---|
| Missing from the computer | "Put it back where it was" (the large button), or a new folder on the desktop |
| Some are missing, some still there | The missing ones are put back; those still there are not touched, with both numbers stated |
| All still on the computer | Says so, and offers a separate copy on the desktop |
| Came from the iCloud folder | New folder on the desktop only. *From memory, to be confirmed in the iCloud test:* files put into the iCloud folder are sent on to the phone |
| Came from a drive that is not connected | New folder on the desktop only |

- **Nothing is ever overwritten.** If a different file with the same name is there, the returned one is saved beside it with "(from the archive)" in its name.
- The desktop folder is named with the date: "Back from the family archive, 24 December".
- The space needed and the space free are shown first. If there is not enough, the button is not offered and the screen says how much is missing.
- Each file is checked against its content hash on arrival. It resumes after a restart, and it is not held up by a pause or by battery saving, because the person asked for it.
- Returned files land in watched folders without being sent again: their content is already held.
- If the archive cannot be reached, the choice is kept and starts by itself later.

### Earlier versions

A changed file is kept as a new item and the old one stays (see "Computer: watched folders"), so an item that changed lists its earlier versions by date. An earlier version is always put beside the newer one, with its date in the name.

### A folder that has vanished

Agreed by the owner. If a whole folder disappears while the drive it was on is still connected, the app says so once: "The whole folder 'Christmas Eve' is no longer on this computer. All 68 items are safe in the family archive. If you deleted it on purpose: the archive may now hold the only copy." Two buttons: "Get it back", "I meant to do that". Single files are never pointed out this way.

### A new computer

The old one has died, been stolen or been replaced. There is no password, so the organiser sends a new invitation for the **same person**. Once the organiser has confirmed the computer (below), the app opens with "Welcome back, Maria" and offers:

- **Put my things on this computer**, in the same folders as before. Things from a drive this computer does not have go in Pictures or Documents, and the screen says so. iCloud photos are left to iCloud, which brings them by itself.
- **Let me choose**, which opens the screen above.
- **Not now.** They stay safe in the archive.

The folders are then watched again, with the same sharing choice, held-back items and settings.

**Confirming it is really them (agreed by the owner).** Whoever opens that invitation could otherwise fetch everything the person ever added, including what only they and the organiser may see. So the invitation works once and expires within a day, and nothing is listed or returned until the organiser has confirmed the computer. Meanwhile the app says: "This computer is new to the family archive, so the family organiser has been asked to confirm that it is yours. Your things are safe at home." A notice says when it is done. The organiser is asked at the same time whether to disconnect the old computer.

### Asking for something to be removed

On an item's own screen, on a whole folder, or on part of one, with one confirmation. It goes to the organiser as a request, and the item says "You have asked for this to be removed" until it is done. The file on the computer is not touched, and if someone else added the same file, theirs stays. When the person has that same folder on two computers, it goes from both. A copy in a *different* folder of theirs stays, so that clearing out an old duplicate never takes the original with it.

### Not in the design

- Getting back things other relatives shared. That belongs to viewing, which is set aside for now.
- Returning a whole folder to how it was on a chosen date. Useful after ransomware or a mistaken bulk change. The records needed for it (earlier versions with their dates) are kept from the start, so it can be added later; until then the organiser can do it.

## Reminders

On the computer, as notices (see "Notices"): when new items or a first report wait for a yes, again after one week and after three weeks, and an occasional "any other folders worth adding?". The first line of the main screen says the same whenever the window is opened, and from a week on since when ("The oldest has been waiting since 14 December.").

To the organiser, in the daily email: who has had items waiting for two weeks or more, and who joined five days ago or more and has added nothing. Counts and ages only, never names of files. The app's Help tells relatives that the organiser can see this.

**Not by email to relatives.** The brief asks for reminders "by email and on the device". The server knows no relative's email address, so they are reminded on the device only, and the organiser is told when that has not worked. See "For the owner to decide".

## The organiser's side: one command and some emails

The owner does not need an interface for this ("whatever is easiest"). So there is none: a command run on the server, and emails when something needs attention. Nothing is added to the public web address, and whoever can log in to the server is the organiser. 

| To do this | Run |
|---|---|
| Invite someone | `reliquary invite "Maria"` prints a link to paste into a message |
| Replace someone's computer | `reliquary invite "Maria" --new-computer` (works once, expires in a day) |
| See what is waiting for a decision | `reliquary todo` prints a numbered list |
| Decide | `reliquary yes 3` or `reliquary no 3 "reason shown to the person"` |
| See how everyone is doing | `reliquary status`: per computer, last contact, items safe, waiting and failing; free space; messages that could not be emailed; computers quiet for longer than usual; work the server could not do |
| Disconnect a computer | `reliquary disconnect "Maria" "Old laptop"` |
| Change the family-wide skip rules | `reliquary rules` opens the pattern list in a text editor; computers pick it up at their next contact |
| Fetch files for someone | `reliquary get "Maria" --as-of 2026-12-01 --to /some/folder` |

**What lands in `todo`:** a new computer to confirm; a request to remove something; a request to make something personal again. Each line says who, what, how many items and how large.

**What saying yes does**

- *New computer:* the person can see and get back their things. The command then asks whether to disconnect the old computer.
- *Make personal again:* the family can no longer see it.
- *Remove:* it disappears from the archive at once, and the content is deleted after 30 days, unless someone else added the same file. `reliquary undo 3` reverses it within that time. The off-site copy follows its own schedule.

**Emails to the organiser**

- **At once:** a new computer is waiting to be confirmed; the archive is nearly full or full.
- **Once a day, only if there is something:** new requests; a computer not heard from in 30 days; updates failing for a week; files that were safe and are now missing or damaged on the server.
- Each email contains the exact command to run. It contains no link that decides anything, so a forwarded or intercepted email cannot approve a computer.

## What the client needs from a server

1. Sign a device in from an invitation link.
2. Answer "which of these content hashes do you hold?" across the whole family, in batches of thousands.
3. Accept an upload that can resume after an interruption, check it against its hash, and confirm when it is safely stored.
4. Record sightings and accepted reports.
5. Hand out the organiser's family-wide ignore rules.
6. List a person's own sightings, including earlier versions of a file and sightings from their other or former computers, and return the files; record a removal request.
7. Recognise a new computer as belonging to a person who already has things in the archive.

`crates/server` does all seven. No existing sync program found in the December survey has the report-and-agree step, so both halves are purpose-built. Uploads use an open protocol (tus).

## After the usability review

`docs/REVIEW-usability.md` has the reasons. Built on 2026-12-26:

| Where | What a person meets now |
|---|---|
| **Getting in** | An invitation is an address and four ordinary words ("river apple seven moon"). They can be read out or typed by hand, on the web page or in the app. The page shows pictures of the warnings that will come. The downloaded file carries the words in its name, so usually nothing is typed at all. |
| **The first line of the main screen** | One sentence that says how things are, and one button when something is needed. |
| **Photos from your phone** | In the first run and on the main screen: iPhone through iCloud or by cable, other phones by cable or a Google export, one step at a time. What is copied always gets a folder of its own, for exactly the people chosen, even when Pictures around it is kept for the whole family and adds without asking. |
| **Sending** | How long it will take, that the computer may be switched off, and "Stop, that was a mistake". |
| **A folder that is gone** | "Can't find the folder. Is it on a drive that is unplugged, or has it been moved or renamed?", with "Show me where it is now". Nothing is sent again. |
| **Adding without asking** | Moved under "More", and confirmed in one sentence. |
| **Installing on Windows** | After the warnings nothing more has to be pressed: no pages about folders or shortcuts, and the app opens in front, never under the taskbar. |
| **Closing the window** | Says once that it keeps working, and how to open it again. |
| **Help** | Six plain questions, "Tell Mike something is wrong" (what they write, and a report without file names, by email), and larger text. |
| **Notices** | Clicking one opens what it speaks of. |
| **Screen readers** | Every sentence on the screen is read out. |

**Two people on one computer.** A person who is alone never sees any of this. When an invitation for someone else is opened, the app asks "Does José use this computer too?". From then on each folder stands under a name, and the app asks whose it is when that matters: adding a folder, getting something back, asking for help. There is no password between the two, and the app says why. A folder of one that lies inside a folder of the other stays apart: it is left out of the outer one, also after its owner stops watching it.

**Telling names are asked about first.** The report names the folders inside, and the yes to many items at once is followed by one question if some have names that suggest something private: "Should these go too?", with the names. For a folder kept for the whole family that means tax, bank, medical and the like as well as "private" and "passwords"; for one only the organiser sees, the latter alone. "Leave these out" holds a whole folder back for good, with what comes into it later. Only names are looked at, so this catches forgetfulness, not everything. In a folder that adds without asking nothing is asked.

**"Everything you added is safe" is said only when it is so.** It used to read "Everything is safe", and simulated relatives took it for all they own. So it speaks of what was added, and the line below names what is not in it: held back, skipped, the phone, other folders. What was deleted here but is in the archive still counts, with a note that it is no longer on this computer. A file that has just appeared is left alone for three minutes, in case it is still being written. Until then the app says that it is looking at something new. What the app has itself put back is checked at once.

**When the archive is full**, nothing new goes, and the app says so. Files the archive already holds are still recorded, because that takes no room.

## After the first relative tried it (2026-12-27)

Eleven improvements were recommended after that, and the owner said "make all of your recommended improvements". As built:

| What | What a person meets now |
|---|---|
| **Starting** | The title bar says "Family archive · Starting…" and the window says "Starting…" at once, before anything else is ready. After eight seconds: "Still starting. This can take a minute on a slower computer. Your files are not touched." The app's log now records how long each part of starting took. Whether the slow start itself is shorter has not been tried on that computer again. |
| **One report after another** | After the first-run question, the reports come one after another, smallest folder first, from yes to yes, and then the main screen. Each says how many more follow. "‹ Not now" leaves one for later; "Leave this folder out after all" drops it. A yes covers exactly what the report showed: if something it showed is gone or changed by then, nothing is sent and the report is shown again. |
| **A few new items** | Up to twelve new items are shown as the items themselves, with a tick each, instead of a report: "3 new items in Pictures", "Add these 3". Unticking holds an item back. A single item is shown large, with "Add this one" and "Hold this one back". "See the full report" is always there. |
| **What was just made safe** | No "Done" screen. On the main screen, once the archive has confirmed it: "19 items from Pictures are safe in the family archive. They are kept for the whole family." with a strip of the pictures, or some of the names. It stays until the person has seen it. |
| **The phone as the next step** | Once, after the first folders are agreed: "Next: the photos on your phone", with "Set it up" and "Not now". If the person sets up iCloud and the photos arrive later, the app says so and asks who should see them. |
| **Reminders** | What waits for a yes is mentioned again after a week and after three weeks, and the organiser's daily email names who has been stuck for two weeks, or has added nothing five days after joining. |
| **Adding without asking, offered once** | After five yeses in a row to everything new in a folder, each at least 20 hours after the one before: "You have said yes to everything new in Pictures 5 times in a row. Should the app add new files there by itself from now on, without asking you first? Asking first is just as good: choose what suits you." "No, keep asking me" comes first. Never for Desktop, Downloads or folders fed by a phone, and never a second time for the same folder. |
| **Who to call** | The organiser sets one line (`contact` in the server's settings), such as "Call Mike on 01632 960123". It appears after "Stuck?" on the invitation page and in the app: Help, the phone steps, while waiting to be confirmed, and when the computer is no longer connected. Never on the public front page. |
| **The browser's own warning** | The invitation page shows the steps for the browser it is opened in (Edge, Chrome, Firefox, or any other), with a picture of that browser's warning, then the Windows one. A link switches to another browser's steps. The sentences say "may": what each browser really shows for this installer was not checked on each of them. |
| **Words** | Relatives read "add" and "look after", never "watch": "Add another folder", "Stop looking after this folder", "No folder has been added yet." (This text, and what the organiser reads, still says "watched folder".) The closing message names the picture on the desktop where there is one. |
| **Signing for Windows** | Nothing a relative meets. The release script can now sign the installer when the owner gives it a command; no certificate has been bought. See `docs/OPERATING.md`, "The Windows warning". |

Also since then: every button is held for one second after a screen changes and a pressed button cannot be pressed twice, so a double click never agrees to two things; and when something stands in the way of sending (a pause, the battery, no connection, a full archive, a computer not yet confirmed), the report says so above its button, and when the yes will take effect.

**Tried again on Windows 11 (2026-12-28, the same emulator, without internet).** Seen there: the invitation page in Edge with Edge's own steps, the blue box's "Run" without "More info" as the page allows for, and "Stuck? Call Mike on …"; an install with nothing to answer; "Starting…" in the title bar and the window at once; the first report straight after the first-run question; a yes refused and the report shown again after a picture was deleted meanwhile; "13 items from Pictures are safe in the family archive" with its strip of pictures; the phone card; the contact line in Help; and the closing message naming the picture on the desktop, from which the app was then opened. One fault was found and mended: an entry left in Windows' list of programs by an earlier install made the installer put nothing on the desktop or in the menu. Not seen there: the few-items screen, the reminders, the offer to add without asking, two people.

**Left out on purpose:** one button for several folders; agreeing from the main screen or from a notice; a third reminder; emails to relatives; offering "add without asking" a second time, or switching it on by itself; any wording that depends on whether the installer is signed.

## Where this stands (2026-12-28)

Built and tested by program: everything above except the phone apps and Google's chooser. The whole system has been played through in containers by a program at the mouse and keyboard, on Debian and Ubuntu desktops, from invitation to disaster recovery (`e2e/`). How to run it is in `docs/OPERATING.md`.

**Where the app differs from the text above**

- A file that is only a stand-in (iCloud, OneDrive) is listed under "Not on this computer yet". The app does not download it by itself, because that could fill the disk.
- On battery it pauses only below half charge. On a connection that is marked as metered it always pauses.
- Two details found only by building: a report for a folder with files written in the last three minutes says "Still being looked at" and leaves them for the next report; and an AppImage on Linux copies itself out of Downloads on first start, so clearing Downloads does not remove the app.

**Not yet proven, because it needs real equipment**

- iCloud for Windows with a real library (the test above).
- Microsoft's own verdict on the installer. A real Windows 11 was used from the invitation page in Edge to removing the app (2026-12-27, in an emulator without internet). There SmartScreen said that it could not be reached. With internet it says "Windows protected your PC", and Smart App Control, where it is switched on, refuses the program. By Microsoft's description, a code-signing certificate would end that refusal and put the owner's name in the warning; the warning itself most likely stays for a program that only a family installs. Nothing was tried with a real certificate.
- The slow start seen on a slow Windows computer. The app now says "Starting…" at once (seen on Windows 11 on 2026-12-28) and logs where the time goes; whether the start itself is shorter was not measured.
- What Chrome and Firefox say about this installer, and what Edge says with internet. The invitation page's pictures follow what those browsers are described as showing. Edge without internet kept the file without a warning, and the page's steps still fitted.
- That the "Family archive" picture is on the desktop, under that name, when the desktop is kept in OneDrive. Under Wine and on a plain Windows 11 it is.
- Copying from a phone by cable. The copying itself is tested; talking to a real phone is not.
- Previews of papers were tested with files made by LibreOffice, not by Microsoft Office. A file held open was tested under Wine, not with a real Outlook.
- Google exports as Google makes them today. Tested with archives built to the same pattern.
- Sending email through a real mail provider. It was tested against a real mail server program, without sign-in or encryption.
- A Linux desktop with GNOME or KDE. The tests use a plain window manager, with their own stand-ins for the notices and the picture by the clock.
- Following the app with an actual screen reader. The tests read the same information a screen reader does.

**For the owner to decide**

- Whether to buy a code-signing certificate. Without one, Windows warns on every installation and refuses where Smart App Control is on. With one, the refusal goes and the warning most likely stays, with the owner's name in it. What one person can get is in `docs/OPERATING.md`.
- Reminders reach relatives on the device only. The brief asks for email too; the server knows no relative's address, and collecting one would be a new question in the first run. Until then the organiser's daily email says who is stuck.
- Which mail account the server sends from.
- Whether Google's chooser is wanted at all. It needs a Google project in the owner's name.
