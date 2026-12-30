# If I can no longer look after the family archive

*Print this page and fill in the blanks by hand. Never save a filled-in copy in this repository: it is public. Do not write passwords on it; write where they are kept. Give it to two people and keep one with your important papers.*

Filled in by ____________________ on ____________________

## For whoever is reading this

This archive is a **second copy** of the family's photos, videos and papers. It runs on a computer at my home.

**Nothing is urgent.** Everybody's own files are still on their own computers, unless a computer has died or been replaced since. If the archive stops, the app on their computers says that it can't reach the archive and that nothing is lost. The archive itself changes nothing on anybody's computer.

**Please do these things, in this order:**

1. **Do not switch off, wipe, sell or give away** the computer and disks named below until step 4 is finished. For some files they may hold the only copy left.
2. **Keep paying** for what is listed under "What costs money". The copy elsewhere may be deleted when payment stops.
3. **Ask the helper named below,** or anyone who is comfortable with Linux, and give them this page. The second half is for them.
4. **Decide together:** keep the archive running, or give everyone their files and end it. Both are fine.

**Please respect this.** Some things were added for the whole family, others only for the person who added them and me. Whoever opens the archive can see all of it. Give each person their own things, and do not look through or pass on what they kept to themselves. If that person has died too, let those closest to them decide.

| | |
|---|---|
| Someone technical who has agreed to help | |
| Their phone and email | |
| The computer the archive runs on: what it looks like, where it stands | |
| The disk or disks with the archive | |
| The second copy: where it is, or which company keeps it | |
| Where my passwords are kept, and who can open that | |

**What costs money**

| What | Company | Paid from | Renews |
|---|---|---|---|
| The web address (domain) | | | |
| The copy elsewhere | | | |
| | | | |

**Who is in the archive**

| Name | Phone |
|---|---|
| | |
| | |
| | |
| | |
| | |

---

## For the helper

The program is called Reliquary: `https://github.com/mikmorg/reliquary`. `docs/OPERATING.md` there explains everything; this is the short version.

| | |
|---|---|
| Address the relatives' apps use | https:// |
| Server: name or address at home, and login name | |
| Is its disk encrypted? Where is the key? | |
| Folder with the archive (`/srv/reliquary` unless changed) | |
| Copy elsewhere: how to open it. Is it encrypted? Where is the key? | |
| Where the domain, certificate and reverse proxy are managed | |
| Where the app's signing key is kept (`~/.config/reliquary-release/`) | |

### First

Look, and change nothing:

```bash
alias reliquary='docker exec -it reliquary reliquary'
reliquary status          # who is in it, and whether anything needs attention
```

If the server still runs, it can go on by itself for a while: apps keep sending what people agreed to. New computers, requests and calls for help wait for an organiser.

### To give everyone their files and end it

This needs the archive or its copy, a Linux computer with Python 3, and an empty disk with a Linux file system and enough room. It does not need this program, the server or a network.

```bash
sudo python3 rescue.py /srv/reliquary /mnt/empty/family
sudo chown -R "$USER" /mnt/empty/family
```

`rescue.py` is in `scripts/` of the repository; a copy should be kept beside the second copy. It makes a folder for each person, with a folder inside for each of their computers. It only reads the archive, and lists anything it could not copy. It takes the newest version of each file; earlier versions stay in the archive.

It uses the newest catalogue in `catalogue-copies/`, which is made once a day. If the server still runs, use `reliquary daily` first so that today's files are included.

Windows cannot read a disk with a Linux file system. For someone with Windows, copy their folder on to a disk or stick formatted as exFAT.

Give each person their folder, have them check it, and only then clear the disks. The disks are readable by anyone who finds them. On each computer the app can be removed like any other program; that deletes no files.

### To keep it running

- **You become the organiser.** In `reliquary.toml`, change `organiser`, `contact` and, if there is one, the address under `[mail]`, then restart the server.
- **Keep the web address.** The apps know only that one. If the domain is lost, everyone needs a new invitation.
- **On another machine:** put back `blobs/`, `catalogue-copies/`, `rules.txt` and `reliquary.toml`, copy the newest file in `catalogue-copies/` to `catalogue.sqlite`, and start the server as in `docs/DEPLOY.md`. Try it first with "The rehearsal" there.
- **Without the signing key** everything keeps working, but the installed apps can never be updated.

### If only the disk is left

Every file is in `blobs/`, complete and unencrypted, but named by its fingerprint. The names, dates and owners are in the catalogue. Without any catalogue the contents can still be opened, but nobody can tell whose they were. So always keep the two together.

---

## For me, once a year

- [ ] The names, phone numbers, companies and places above are still right.
- [ ] The helper still agrees, and knows where this page is.
- [ ] They can really open the place where my passwords are kept, without me.
- [ ] `rescue.py` is beside the second copy, and was tried on it: it says that every file was copied.
- [ ] The bills are paid from an account that will not be closed at once.

Checked on: ____________  ____________  ____________  ____________
