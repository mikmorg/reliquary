#!/usr/bin/env python3
"""Plays a family through the whole of Reliquary, each part in a container.

    scripts/release.sh 0.2.0 linux      the app as relatives get it
    e2e/run.py                          about ten minutes; needs Docker and 4 GB of disk
    e2e/run.py --keep                   leaves everything running afterwards
    e2e/run.py --built                  uses the container images as they are

The images are built first, from the code as it is now. The first time that
takes some minutes more.

The Linux app is the released one, downloaded by invitation from the server
through nginx over HTTPS, and used with the mouse and keyboard only. What it
did is then checked on the server and on the disks, file by file.
"""
import hashlib, json, os, pathlib, re, shutil, subprocess, sys, tempfile, time, urllib.request

ROOT = pathlib.Path(__file__).resolve().parent.parent
E2E = pathlib.Path(os.environ.get("E2E") or tempfile.mkdtemp(prefix="reliquary-e2e-"))
SHOTS = pathlib.Path(os.environ.get("SHOTS") or E2E / "shots")
os.environ["E2E"] = str(E2E)
T0 = time.time()

def sh(*a, ok=True, **k):
    r = subprocess.run([str(x) for x in a], capture_output=True, text=True, **k)
    if ok and r.returncode: raise SystemExit(f"FAILED: {' '.join(map(str, a))}\n{r.stdout[-3000:]}{r.stderr[-3000:]}")
    return r.stdout
def dc(*a, **k): return sh("docker", "compose", "-f", ROOT / "e2e/compose.yaml", *a, **k)
def reliquary(*a): return dc("exec", "-T", "server", "reliquary", *a)
def say(t): print(f"[{time.time() - T0:4.0f} s] {t}", flush=True)
def until(what, f, secs=60):
    end = time.time() + secs
    while True:
        r = f()
        if r: return r
        if time.time() > end: raise SystemExit(f"FAILED: waited {secs} s for {what}")
        time.sleep(1)
def check(ok, what):
    if not ok: raise SystemExit(f"FAILED: {what}")

class Desk:
    """A computer with somebody at it."""
    def __init__(self, name): self.name, self.home, self.n = name, E2E / name, 0
    def run(self, *a, ok=True): return dc("exec", "-T", "-u", "person", "-e", "HOME=/home/person", self.name, *a, ok=ok)
    def desk(self, *a, ok=True):
        r = subprocess.run(["docker", "compose", "-f", str(ROOT / "e2e/compose.yaml"), "exec", "-T", "-u", "person", "-e", "HOME=/home/person", self.name, "desk.py", *map(str, a)], capture_output=True, text=True)
        if ok and r.returncode:
            self.shot("failed")
            raise SystemExit(f"FAILED on {self.name}: {' '.join(map(str, a))}\n{r.stderr[-4000:]}{r.stdout[-500:]}")
        return r.stdout.strip()
    def click(self, name, near=None, secs=20): self.desk("click", name, "--secs", secs, *(["--near", near] if near else []))
    def see(self, t, secs=20): self.desk("see", t, secs)
    def gone(self, t, secs=20): self.desk("gone", t, secs)
    def write(self, t): self.desk("write", t)
    def key(self, *k): self.desk("key", *k)
    def text(self): return self.desk("text")
    def shot(self, name):
        self.n += 1
        SHOTS.mkdir(parents=True, exist_ok=True)
        p = SHOTS / f"{self.name}-{self.n:02d}-{name}.png"
        subprocess.run(["docker", "compose", "-f", str(ROOT / "e2e/compose.yaml"), "exec", "-T", "-u", "person", self.name, "import", "-display", ":0", "-window", "root", "png:-"], stdout=open(p, "wb"), stderr=subprocess.DEVNULL)
    def start(self, *a):
        """Start a program as a click on it would."""
        subprocess.run(["docker", "compose", "-f", str(ROOT / "e2e/compose.yaml"), "exec", "-d", "-u", "person", "-e", "HOME=/home/person", self.name, "bash", "-c", '. /tmp/session-env; cd ~; exec "$@" >>/tmp/app.log 2>&1', "x", *a], check=True)
    def choose_folder(self, name):
        """In the system's own window for choosing a folder, starting from home."""
        self.see("Choose a folder"); time.sleep(1.5)
        self.desk("click", name, "--in", "Choose a folder"); time.sleep(.5)
        self.desk("click", "Open", "--in", "Choose a folder")
        until("the folder window to close", lambda: "Choose a folder" not in self.desk("windows"), 10)
    def ready(self): until(f"{self.name} to be switched on", lambda: self.run("test", "-e", "/tmp/ready", ok=False) == "" and subprocess.run(["docker", "compose", "-f", str(ROOT / "e2e/compose.yaml"), "exec", "-T", self.name, "test", "-e", "/tmp/ready"]).returncode == 0)

def digest(p): return hashlib.sha256(pathlib.Path(p).read_bytes()).hexdigest()
def tree(d): return {str(p.relative_to(d)): digest(p) for p in sorted(pathlib.Path(d).rglob("*")) if p.is_file()}
def put(p, data, day="2019-07-14"):
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_bytes(data)
    t = time.mktime(time.strptime(day, "%Y-%m-%d")) + 43200
    os.utime(p, (t, t))
def own(p, uid):
    for r, d, f in os.walk(p):
        for x in [r, *(os.path.join(r, y) for y in d + f)]: os.lchown(x, uid, uid)
def mails():
    out = dc("exec", "-T", "mail", "wget", "-qO-", "http://127.0.0.1:8025/api/v1/messages?limit=200")
    return [(m["Subject"], dc("exec", "-T", "mail", "wget", "-qO-", f"http://127.0.0.1:8025/view/{m['ID']}.txt")) for m in json.loads(out)["messages"]]
def words(text): return re.search(r"\n\n +([a-z]+ [a-z]+ [a-z]+ [a-z]+)\n", text).group(1)
def safe(who): m = re.search(rf"{who}: ([\d,]+) items? safe", reliquary("status")); return int(m.group(1).replace(",", "")) if m else -1

# ---------------------------------------------------------------- the stage

def set_up():
    for p in SHOTS.glob("maria*.png"): p.unlink()
    subprocess.run(["docker", "compose", "-f", str(ROOT / "e2e/compose.yaml"), "--profile", "later", "down", "-t", "2"], capture_output=True)
    E2E.mkdir(parents=True, exist_ok=True)
    check(shutil.disk_usage(E2E).free > 4e9, f"4 GB must be free at {E2E}: the archive calls itself full below 1 GB")
    check((ROOT / "dist/app/Reliquary.AppImage").exists(), "build the app first: scripts/release.sh 0.2.0 linux")
    # always from the code as it is, never from what an earlier run left
    if "--built" not in sys.argv: say("Building the server and the two desktops"); dc("--profile", "later", "build")
    for d in ("ca", "server", "maria", "maria2"): shutil.rmtree(E2E / d, ignore_errors=True); (E2E / d).mkdir(parents=True)
    sh(ROOT / "e2e/ca.sh", E2E / "ca")
    own(E2E / "server", 8460)
    # as docs/OPERATING.md says
    dc("run", "--rm", "--no-deps", "server", "reliquary", "init", "--url", "https://archive.family.test", "--organiser", "Mike")
    t = E2E / "server/reliquary.toml"
    conf = re.sub(r"(?m)^keep_free_gb.*", "keep_free_gb = 1", t.read_text())
    check(re.search(r"(?m)^contact = ", conf), "the settings have a line for how to reach the organiser")
    conf = re.sub(r"(?m)^contact = .*", 'contact = "Call Mike on 555 0142"', conf)
    t.write_text(conf + '\n[mail]\nto = "mike@family.test"\nfrom = "reliquary@family.test"\nhost = "mail"\nport = 1025\nsecurity = "none"\n')
    for f in (ROOT / "dist/app").iterdir(): shutil.copy2(f, E2E / "server/app")
    own(E2E / "server", 8460)
    # what Maria has: photos, a large film, letters, and things that should be left alone
    m = E2E / "maria"
    sh("docker", "run", "--rm", "-v", f"{m}:/h", "--entrypoint", "bash", "reliquary-desktop", "-c",
       'mkdir -p "/h/Pictures/2019 Beach" "/h/Pictures/Christmas/Eve"; for i in $(seq -w 14); do convert -size 1600x1200 plasma:fractal -quality 88 "/h/Pictures/2019 Beach/IMG_20$i.jpg"; done; for i in 1 2 3 4 5 6; do convert -size 1200x900 plasma:tomato-steelblue "/h/Pictures/Christmas/Eve/eve $i.jpg"; done')
    for p in m.rglob("*.jpg"): put(p, p.read_bytes())
    put(m / "Pictures/Thumbs.db", b"x")
    put(m / "Pictures/Screenshot 2020.png", (ROOT / "app/src-tauri/icons/icon.png").read_bytes())
    put(m / "Videos/first steps.mp4", os.urandom(300_000_000))
    samples = ROOT / "crates/client/tests/samples"
    for n in ("letter.docx", "letter.pdf", "people.xlsx", "locked.pdf"): put(m / "Documents/Family" / n, (samples / n).read_bytes(), "2021-03-01")
    for i in range(6): put(m / f"Documents/Tax/Tax return {2015 + i}.pdf", (samples / "letter.pdf").read_bytes() + b"%d" % i, "2021-04-01")
    for i in range(5): put(m / f"Genealogy/Branch {i}.ged", b"0 HEAD\n1 NOTE branch %d\n" % i, "2015-01-01")
    own(m, 1000); own(E2E / "maria2", 1000)
    dc("up", "-d")
    until("the server", lambda: "healthy" in dc("ps", "server", "--format", "{{.Status}}"), 60)
    reliquary("test-mail")
    until("the test email", lambda: any("test" in s.lower() for s, _ in mails()))

# ---------------------------------------------------------------- the play

def joining(maria):
    say("Mike invites Maria. She types the four words into her web browser and opens what it downloads")
    w = words(reliquary("invite", "Maria"))
    maria.ready()
    maria.start("firefox-esr", "https://archive.family.test/")
    maria.see("Were you invited?", 60)
    maria.write(w.title()); maria.shot("front-page"); maria.key("Return")
    maria.see("Hello, Maria.")
    maria.see("Call Mike on 555 0142")
    maria.shot("invitation")
    maria.click("Get the app for Linux")
    d = maria.home / "Downloads"
    until("the download", lambda: [f for f in d.glob("*.AppImage") if f.stat().st_size > 50_000_000] and not list(d.glob("*.part")), 90)
    f = next(d.glob("*.AppImage"))
    check(w.replace(" ", "-") in f.name and digest(f) == digest(ROOT / "dist/app/Reliquary.AppImage"), "the download is the app, under a name with the words")
    maria.run("pkill", "firefox", ok=False)
    maria.run("chmod", "+x", f"/home/person/Downloads/{f.name}")
    maria.start(f"/home/person/Downloads/{f.name}")
    maria.see("Hello, Maria. You're in.", 60)
    maria.see("You choose who sees each folder")
    maria.shot("welcome")
    f.unlink()  # people tidy up

def first_run(maria):
    say("The app looks for her things, she decides who sees what, and reviews before sending")
    maria.click("Continue"); maria.click("Look for my photos")
    maria.see("We found these on your computer", 60)
    t = maria.text(); maria.shot("found")
    for x in ("Pictures", "Documents", "Genealogy", "Photos on your phone"): check(x in t, f"{x} is among what was found:\n{t}")
    maria.click("Show me Genealogy")
    until("the file manager to show it", lambda: "Genealogy" in maria.desk("windows"), 30)
    their = maria.run("bash", "-c", "tr '\\0' '\\n' < /proc/$(pgrep -o pcmanfm)/environ")
    check(not re.search(r"^(LD_LIBRARY_PATH|PYTHONHOME|GTK_PATH|GIO_MODULE_DIR|APPDIR)=", their, re.M), f"programs it opens are not given the app's own libraries:\n{their}")
    maria.run("pkill", "pcmanfm", ok=False)
    maria.click("Add 3 collections")
    maria.click("Yes, ask me first")
    # no main screen in between: one report after another, the smallest folder first
    maria.see("5 items from Genealogy will be added", 60)
    maria.see("2 more folders after this one")
    check(safe("Maria") in (-1, 0), "nothing is sent before she has said yes")
    maria.shot("first-report")
    maria.click("Add 5 items")

    say("Papers: found by name, looked into, and held back with one tick")
    maria.see("10 items from Documents will be added, for only you and Mike", 60)
    maria.see("1 more folder after this one")
    maria.click("Show the folders inside"); maria.click("Find by name"); maria.write("tax"); maria.key("Return")
    maria.see('Names with "tax"'); maria.click("Everything here"); maria.see("Held back 6 items")
    maria.click("‹ Back"); maria.see("4 items from Documents will be added")
    maria.click("Look inside", "Family"); maria.click("By kind of file"); maria.see("Word documents · 1 item"); maria.click("Open", "Word documents · 1 item")
    maria.click("letter.docx"); maria.see("Dear Grandma,"); maria.shot("letter")
    maria.click("‹ Word documents"); maria.click("‹ Back"); maria.click("Back to the report")
    maria.click("Add 4 items")

    say("Photos: looked at as pictures, and one of them held back")
    maria.see("20 items from Pictures will be added, for the whole family", 60)
    maria.click("Show the folders inside")
    maria.click("Look inside", "2019 Beach"); maria.see("You do not have to look through them")
    maria.click("By kind of file"); maria.click("Open", "14 items")
    maria.see("Showing 14 of 14"); time.sleep(2); maria.shot("photos")
    maria.click("Look at IMG_2003.jpg"); maria.see("Hold this one back"); time.sleep(1.5); maria.shot("one-photo")
    maria.click("Hold this one back"); maria.see("Put this one back")
    maria.click("‹ Pictures"); maria.click("‹ Back"); maria.click("Back to the report")
    maria.see("19 items from Pictures will be added"); maria.see('IMG_2003.jpg in "2019 Beach"')
    maria.shot("report")
    maria.click("Add 19 items")

    # after the last yes the main screen, which shows what was made safe; nothing to press
    maria.see("19 items from Pictures are safe in the family archive", 60)
    maria.see("4 items from Documents are safe in the family archive")
    maria.see("Only you and Mike can see them")
    until("the server to have 28", lambda: safe("Maria") == 28, 60)
    maria.shot("made-safe")
    maria.see("Next: the photos on your phone", 30); maria.shot("phone-next"); maria.click("Not now")
    maria.see("Everything you added is safe."); maria.see("28 items from your folders are in the family archive"); maria.shot("everything-safe")

def interrupted(maria):
    say("A large film goes while the server is restarted and the proxy fails")
    maria.click("Add another folder"); maria.click("Videos"); maria.click("The whole family")
    maria.see("1 item from Videos will be added", 60)
    maria.click("Add 1 item"); maria.see("Sending 1 of 1"); maria.see("switch it off at night")
    up = E2E / "server/uploads"
    until("some of it to have arrived", lambda: any(f.stat().st_size > 20_000_000 for f in up.iterdir()), 60)
    maria.shot("sending")
    dc("kill", "-s", "KILL", "server"); part = max((f.stat().st_size for f in up.iterdir()), default=0)
    check(0 < part < 300_000_000, "it was cut off in the middle"); time.sleep(3)
    dc("up", "-d", "server"); time.sleep(2); dc("restart", "-t", "0", "proxy")
    maria.see("1 item from Videos is safe in the family archive", 200)
    check(safe("Maria") == 29, "29 safe")

def closing(maria):
    say("She closes the window, is told that it keeps working, and opens it again from the menu and the clock")
    maria.desk("close", "Family archive"); maria.see("It keeps working in the background"); maria.shot("closing"); maria.click("All right")
    until("the window to go", lambda: "Family archive" not in maria.desk("windows"))
    maria.run("bash", "-c", ". /tmp/session-env; gtk-launch app.reliquary.family")
    maria.see("Everything you added is safe.")
    maria.desk("close", "Family archive")
    until("the window to go at once this time", lambda: "Family archive" not in maria.desk("windows"))
    check("Everything you added is safe." in maria.desk("tray"), "the menu by the clock says how things are")
    maria.desk("tray", "Pause for an hour"); until("the pause", lambda: "Paused for an hour" in maria.desk("tray"))
    maria.desk("tray", "Resume"); until("the end of the pause", lambda: "Everything you added is safe" in maria.desk("tray"))
    maria.desk("tray", "Open"); maria.see("Everything you added is safe.")

def moved_and_new(maria):
    say("She renames a folder, shows the app where it is, and adds a letter")
    (maria.home / "Genealogy").rename(maria.home / "Family history")
    maria.see("Can't find the folder \"Genealogy\"", 60); maria.shot("lost-folder")
    maria.click("Show me where it is now"); maria.choose_folder("Family history")
    maria.see("Found it. Family history is being looked after again"); maria.see("Everything you added is safe.", 40)
    check(safe("Maria") == 29, "nothing was sent again")
    put(maria.home / "Documents/Family/new letter.txt", "Dear all, a new letter.\n".encode(), time.strftime("%Y-%m-%d", time.localtime(time.time() - 86400))); own(maria.home / "Documents", 1000)

def second_person(maria):
    say("José shares this computer and is added with his own invitation")
    w = words(reliquary("invite", "José"))
    maria.click("Help"); maria.see("Call Mike on 555 0142"); maria.click("Someone else uses this computer too"); maria.shot("help"); maria.click("Use their invitation")
    maria.click("Invitation"); maria.write(f"archive.family.test {w}"); maria.key("Return")
    maria.see("This computer already keeps Maria's things"); maria.shot("second-person"); maria.click("Yes, add José")
    maria.see("Hello, José. You're in."); maria.click("Continue")
    put(maria.home / "Music/José sings.mp3", b"la la la", "2018-02-02"); own(maria.home / "Music", 1000)
    maria.click("Add another folder"); maria.click("José's"); maria.click("Another folder"); maria.choose_folder("Music")
    maria.see("Who should see what is in Music?"); maria.click("Only José and Mike")
    maria.see("1 item from Music will be added, for only José and Mike", 60); maria.click("Add 1 item"); maria.see("1 item from Music is safe in the family archive", 60)
    maria.shot("two-people")
    check(safe("José") == 1 and safe("Maria") == 29, "each has their own")

def help_and_loss(maria):
    say("Maria asks for help, and gets a deleted folder back")
    maria.click("Help"); maria.click("Tell Mike something is wrong"); maria.see("Who is asking?"); maria.click("Maria"); maria.click("What happened?"); maria.write("The green line is gone"); maria.click("Send to Mike"); maria.see("Mike has been told"); maria.click("Done")
    was = tree(maria.home / "Pictures/Christmas")
    shutil.rmtree(maria.home / "Pictures/Christmas")
    maria.see('The whole folder "Christmas" is no longer on this computer', 90); maria.shot("vanished")
    maria.click("Get it back"); maria.see("Where should they go?"); maria.click("Put them back where they were"); maria.see("6 items are back", 60); maria.click("Done")
    check(tree(maria.home / "Pictures/Christmas") == was, "every file is as it was")
    m = until("Maria's call for help by email", lambda: next((b for s, b in mails() if "Maria says something is wrong" in s), None), 90)
    check("The green line is gone" in m and "letter.docx" not in m, "the email says what she wrote and names no file")

def new_items(maria):
    say("The new letter waits for her OK; clicking the notice leads to it")
    maria.see("waiting for your OK", 260); maria.shot("waiting")
    maria.click("Look at it"); maria.see("1 new item in Documents"); maria.see("new letter.txt"); maria.shot("one-new-item")
    maria.click("Add this one"); maria.see("1 item from Documents is safe in the family archive", 60)
    check(safe("Maria") == 30, "30 safe")

def switched_off(maria):
    say("The computer is switched off and on. The app is there again, without a window")
    dc("restart", "-t", "3", "maria"); maria.ready()
    until("the app by the clock", lambda: "Everything you added is safe" in maria.desk("tray", ok=False), 60)
    check("Family archive" not in maria.desk("windows"), "no window opens by itself")
    maria.desk("tray", "Open"); maria.see("Everything you added is safe."); maria.see("José")

def disaster():
    say("Mike's disk dies. The archive is rebuilt from the off-site copy, as the guide says")
    reliquary("daily")
    off = E2E / "offsite"; shutil.rmtree(off, ignore_errors=True); off.mkdir()
    s = E2E / "server"
    for n in ("blobs", "catalogue-copies"): shutil.copytree(s / n, off / n)
    for n in ("rules.txt", "reliquary.toml"): shutil.copy2(s / n, off / n)
    before = {n: safe(n) for n in ("Maria", "José")}
    dc("stop", "-t", "3", "server"); shutil.rmtree(s); shutil.copytree(off, s); (s / "app").mkdir()
    newest = max((s / "catalogue-copies").iterdir(), key=lambda p: p.name)
    shutil.copy2(newest, s / "catalogue.sqlite"); own(s, 8460)
    dc("up", "-d", "server"); until("the server", lambda: "healthy" in dc("ps", "server", "--format", "{{.Status}}"), 60)
    check({n: safe(n) for n in before} == before, "everyone has what they had")
    check("0 wrong" in reliquary("verify"), "every stored file is whole")

def new_computer(maria):
    say("Maria gets a new computer. Mike confirms it, and all her things come back")
    w = words(reliquary("invite", "Maria", "--new-computer"))
    dc("--profile", "later", "up", "-d", "maria2"); new = Desk("maria2"); new.ready()
    shutil.copy2(ROOT / "dist/app/Reliquary.AppImage", new.home / "Downloads/app.AppImage"); own(new.home / "Downloads", 1000)
    new.start("/home/person/Downloads/app.AppImage")
    new.see("To begin, use your invitation", 60)
    # she closes it to look for the message, and finds it as it was
    new.desk("close", "Family archive"); until("the window to go", lambda: "Family archive" not in new.desk("windows"))
    new.desk("tray", "Open"); new.see("To begin, use your invitation"); new.click("Invitation"); new.write(f"https://archive.family.test {w}"); new.key("Return")
    new.see("Hello, Maria. Nearly there."); new.shot("waiting")
    new.desk("close", "Family archive"); new.see("It keeps working in the background"); new.click("All right")
    until("the window to go", lambda: "Family archive" not in new.desk("windows"))
    new.desk("tray", "Open"); new.see("Hello, Maria. Nearly there.")
    until("the email about it", lambda: any("new computer" in b and "reliquary yes" in b for _, b in mails()), 90)
    check(not any((new.home / d).iterdir().__next__() if any((new.home / d).iterdir()) else False for d in ("Pictures", "Documents")), "it gets nothing yet")
    reliquary("yes", re.search(r"(\d+)\s+Maria has a new computer", reliquary("todo")).group(1))
    new.see("Welcome back, Maria.", 60); new.shot("welcome-back"); new.click("Put my things on this computer")
    new.see("are back", 180); new.click("Done"); new.see("30 items from your folders are in the family archive", 60); new.shot("all-back")
    for d in ("Documents", "Videos"):
        a, b = tree(maria.home / d), tree(new.home / d)
        check(b and all(a.get(k) == v for k, v in b.items()), f"{d}: every file that came back is the same")
    a, b = tree(maria.home / "Pictures"), tree(new.home / "Pictures")
    check(len(b) == 19 and all(a.get(k) == v for k, v in b.items()), f"Pictures: 19 the same, have {len(b)}")
    check("2019 Beach/IMG_2003.jpg" not in b and not any("Tax" in k for k in tree(new.home / "Documents")), "what she held back never left")

def removal(maria):
    say("She asks for a folder to be removed. Mike says yes, and later changes his mind")
    maria.click("Get something back"); maria.click("Maria's"); maria.click("Open", "Family history")
    maria.click("Ask for all of these to be removed"); maria.click("Ask to remove them"); maria.see("Asked Mike to remove 5 items")
    n = until("the request", lambda: re.search(r"(\d+)\s+Maria asks for 5 items", reliquary("todo")), 30).group(1)
    reliquary("yes", n); check(safe("Maria") == 25, "five fewer"); reliquary("undo", n); check(safe("Maria") == 30, "and back")
    check((maria.home / "Family history/Branch 0.ged").exists(), "her own files were never touched")

def on_the_server(maria):
    say("What the server holds is what she has, byte for byte")
    reliquary("get", "Maria", "--to", "/var/lib/reliquary/out")
    got = set(tree(E2E / "server/out").values()); have = set(tree(maria.home / "Pictures").values()) | set(tree(maria.home / "Videos").values())
    check(got and digest(maria.home / "Videos/first steps.mp4") in got, "the film is whole after both interruptions")
    held = {digest(maria.home / "Pictures/2019 Beach/IMG_2003.jpg")} | {digest(p) for p in (maria.home / "Documents/Tax").iterdir()}
    check(not held & got and len(have & got) == 20, "all photos but the one held back")
    log = dc("logs", "server"); check("IMG_2003" not in log and "Tax return" not in log, "names of what was held back are nowhere on the server")
    check(b"IMG_2003" not in (E2E / "server/catalogue.sqlite").read_bytes(), "nor in its catalogue")

def main():
    maria = Desk("maria")
    acts = [joining, first_run, interrupted, closing, moved_and_new, second_person, help_and_loss, new_items, switched_off, disaster, new_computer, removal, on_the_server]
    if "--from" in sys.argv:
        # carry on with what an earlier run left standing (--keep, and the same E2E)
        first = sys.argv[sys.argv.index("--from") + 1]
        acts = acts[[a.__name__ for a in acts].index(first):]
    else: set_up()
    for act in acts: act() if act is disaster else act(maria)
    say(f"All of it works. Pictures of every step: {SHOTS}")

if __name__ == "__main__":
    try: main()
    except SystemExit: raise
    except BaseException as e: raise SystemExit(f"FAILED: {type(e).__name__}: {e}")
    finally:
        if "--keep" not in sys.argv: subprocess.run(["docker", "compose", "-f", str(ROOT / "e2e/compose.yaml"), "--profile", "later", "down", "-t", "2"], capture_output=True)
