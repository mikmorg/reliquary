#!/usr/bin/env python3
"""Get everyone's files out of a Reliquary archive, or a copy of one, without Reliquary.

    python3 rescue.py /path/to/copy /path/to/empty/folder

Needs Python 3.8 or later on Linux and nothing else. It only reads the archive.
Each file goes to <person>/<computer>/<folder>/, under its own name and with its
own date, in its newest version. What was removed at someone's request is left out.
"""
import hashlib, os, shutil, sqlite3, sys
from pathlib import Path
from urllib.parse import quote

if len(sys.argv) != 3:
    sys.exit(__doc__)
archive, out = Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve()
# the daily copies: the live catalogue.sqlite may be incomplete if it was copied while in use
copies = sorted((archive / "catalogue-copies").glob("*.sqlite"))
if not copies:
    sys.exit(f"There is no catalogue in {archive / 'catalogue-copies'}. Without one, the names of the files are not known.")
if out.exists() and any(out.iterdir()):
    sys.exit(f"{out} is not empty.")
print(f"Using the catalogue {copies[-1].name}")
c = sqlite3.connect(f"file:{quote(str(copies[-1]))}?mode=ro&immutable=1", uri=True)
rows = c.execute("""
    SELECT p.name, k.id, k.name, f.name, f.path, s.path, s.hash, s.mtime
    FROM sightings s JOIN persons p ON p.id=s.person JOIN computers k ON k.id=s.computer JOIN folders f ON f.id=s.folder
    WHERE s.removed IS NULL ORDER BY p.name, k.id, f.name, f.path, s.path, s.seen_at DESC, s.id DESC""")

def clean(name):
    return name.replace("/", "_").replace("\\", "_").replace("\0", "_").strip(".") or "_"

def own(taken, key, name):
    """The same name for the same thing, and "name (2)" for another thing of that name."""
    where, _ = key
    names = taken.setdefault(where, {})
    if key not in names:
        n, tries = clean(name), 1
        while n in names.values():
            tries += 1
            n = f"{clean(name)} ({tries})"
        names[key] = n
    return names[key]

done, wrong, seen, taken = 0, [], set(), {}
for person, computer_id, computer, folder, where, path, digest, mtime in rows:
    parts = path.split("/")
    pc = out / clean(person) / own(taken, (person, computer_id), computer)
    to = pc.joinpath(own(taken, (pc, (folder, where)), folder), *parts)
    if any(x in ("", ".", "..") for x in parts) or "\0" in path:
        wrong.append(f"{person}: {path!r} (not a usable name)")
        continue
    if to in seen:  # an earlier version
        continue
    seen.add(to)
    try:
        if to.exists():  # a disk that takes "A.jpg" and "a.jpg" for the same
            wrong.append(f"{person}: {path} (another file is in its place)")
            continue
        to.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(archive / "blobs" / digest[:2] / digest[2:4] / digest, to)
        h = hashlib.sha256()
        with open(to, "rb") as f:
            for block in iter(lambda: f.read(1 << 20), b""):
                h.update(block)
        if h.hexdigest() != digest:
            damaged = to.with_name(to.name + ".damaged")
            to.rename(damaged)
            wrong.append(f"{person}: {path} (damaged; kept as {damaged.name})")
            continue
        os.utime(to, (max(mtime, 0), max(mtime, 0)))
        done += 1
    except OSError as e:
        wrong.append(f"{person}: {path} ({e.strerror})")
print(f"{done} files copied to {out}.")
if wrong:
    print(f"{len(wrong)} could not be copied whole:", *wrong, sep="\n    ")
    sys.exit(1)
