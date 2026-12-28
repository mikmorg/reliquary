#!/usr/bin/python3
"""Somebody at this computer. Finds what is on the screen by its name, the way a
screen reader does, and then uses the real mouse and keyboard.

  desk.py click "Continue"        desk.py click "Look inside" --near "2019 Beach"
  desk.py see "You're in" [secs]  desk.py gone "Sending" [secs]
  desk.py write "some text"       desk.py key Return
  desk.py text | windows | shot file.png | notices | click-notice "waiting"
  desk.py tray | tray "Pause for an hour"
"""
import json, os, re, subprocess, sys, time

env = dict(re.match(r'(?:declare -x |export )(\w+)="?(.*?)"?$', l).groups() for l in open("/tmp/session-env") if re.match(r"(declare -x|export) \w+=", l))
os.environ.update(env)
import gi
gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, Gio, GLib
Atspi.init()
SHOWING, VISIBLE, ENABLED = Atspi.StateType.SHOWING, Atspi.StateType.VISIBLE, Atspi.StateType.SENSITIVE
X = lambda *a: subprocess.run(["xdotool", *map(str, a)], check=True, capture_output=True, text=True).stdout.strip()
norm = lambda s: re.sub(r"\s+", " ", (s or "").replace("\ufffc", " ").replace("\u200b", "")).strip()

def walk(o, depth=0):
    if o is None or depth > 60: return
    yield o
    try: k = o.get_child_count()
    except GLib.Error: return
    for i in range(min(k, 3000)):
        try: c = o.get_child_at_index(i)
        except GLib.Error: continue
        yield from walk(c, depth + 1)

def words(o):
    try:
        t = o.get_text_iface()
        return norm(Atspi.Text.get_text(o, 0, Atspi.Text.get_character_count(o))) if t else ""
    except GLib.Error: return ""

ONLY = None  # one window among several
def everything():
    root = Atspi.get_desktop(0)
    root.clear_cache()
    for i in range(root.get_child_count()):
        a = root.get_child_at_index(i)
        if a is None or a.get_name() in ("openbox", "at-spi2-registryd"): continue
        a.clear_cache()
        for w in range(a.get_child_count()):
            f = a.get_child_at_index(w)
            try:
                if f and f.get_state_set().contains(SHOWING) and (ONLY is None or ONLY in (f.get_name() or "")): yield from walk(f)
            except GLib.Error: continue

def on_screen():
    out = []
    for o in everything():
        try:
            r = o.get_role_name()
            name, own = norm(o.get_name()), words(o)
            if r in ("document web", "frame", "application", "filler", "scroll pane"): own = ""
            out.append((o, r, name, own, o.get_state_set()))
        except GLib.Error: continue
    return out

def text():
    seen, last = [], None
    for _, r, name, own, _ in on_screen():
        for t in (name, own):
            if t and t != last: seen.append(t); last = t
    return "\n".join(seen)

def box(o):
    e = o.get_extents(Atspi.CoordType.SCREEN)
    return e.x, e.y, e.width, e.height

CLICKABLE = {"push button", "button", "check box", "link", "toggle button", "entry", "text", "menu item", "label", "table cell", "list item", "radio button", "icon", "page tab", "summary", "disclosure triangle", "section", "static", "toggle", "password text", "search box", "image"}
def find(name, near=None, role=None):
    want = name.lower()
    got = []
    around = None
    waiting = False
    for o, r, n, own, st in on_screen():
        t = n or own
        if near and near.lower() in (n + " " + own).lower() and r not in ("frame", "document web", "section", "panel", "filler", "form"): around = box(o)
        if role and r != role: continue
        low = t.lower()
        # a new screen takes no press for a moment. The thing is there but not yet to be pressed:
        # wait for it, as a person would, and do not take something else of the same name for it
        if r in ("push button", "button", "toggle button", "check box") and not st.contains(ENABLED) and st.contains(SHOWING) and (low == want or low.startswith(want)): waiting = True
        if r not in CLICKABLE or not st.contains(ENABLED) and r not in ("label", "static", "section", "icon", "table cell", "list item", "image"): continue
        if low == want or low.startswith(want) or want in low:
            bx = box(o)
            if bx[2] <= 0 or bx[0] < -5000: continue  # there in name only
            button = r in ("push button", "button", "check box", "link", "toggle button", "menu item", "entry", "text", "summary", "disclosure triangle", "toggle", "search box")
            got.append(((not button, low != want, not low.startswith(want), len(t)), o, near and around))
    if waiting: return None
    if near:
        # the one on the same line as, or the first after, what it is near
        spot = next((box(o) for o, r, n, own, _ in on_screen() if near.lower() in (n + " " + own).lower() and r not in ("frame", "document web", "section", "panel", "filler", "form")), None)
        if spot is None: return None
        mid = lambda b: b[1] + b[3] / 2
        got = [g for g in got if mid(box(g[1])) > spot[1] - 14]
        got.sort(key=lambda g: (g[0][0], g[0][1] and g[0][2], abs(mid(box(g[1])) - mid(spot))))
    else: got.sort(key=lambda g: g[0])
    return got[0][1] if got else None

def until(secs, f, what):
    end = time.time() + secs
    while True:
        try: r = f()
        except GLib.Error: r = None
        if r: return r
        if time.time() > end:
            sys.exit(f"desk: {what} did not happen in {secs} s. On the screen:\n{text()[:3000]}")
        time.sleep(0.25)

def click(name, near=None, role=None, secs=20, button=1, times=1):
    # the page may redraw itself between finding a thing and pointing at it
    for _ in range(5):
        try: spot = point(name, near, role, secs)
        except GLib.Error: time.sleep(0.4); continue
        X("mousemove", *spot); time.sleep(0.08)
        X("click", "--repeat", times, "--delay", 90, button)
        return
    sys.exit(f'desk: "{name}" would not keep still')

def point(name, near, role, secs):
    o = until(secs, lambda: find(name, near, role), f'"{name}" to click')
    # what lies below the window's edge has to be scrolled to first
    view = o
    while view is not None and view.get_role_name() not in ("scroll pane", "frame", "dialog", "file chooser"): view = view.get_parent()
    vx, vy, vw, vh = box(view) if view is not None else (0, 0, 1280, 1000)
    if vw <= 0 or vh <= 0: vx, vy, vw, vh = 0, 0, 1280, 1000
    for _ in range(60):
        x, y, w, h = box(o)
        if h > 0 and vy + 30 < y + h / 2 < vy + vh - 30: break  # well inside: the frame is a little larger than what shows
        X("mousemove", int(vx + vw / 2), int(vy + vh / 2)); X("click", 5 if y > vy else 4); time.sleep(0.12)
    # let the screen come to rest, or the click lands where the thing was
    for _ in range(20):
        b = box(o); time.sleep(0.12)
        if b == box(o): break
    x, y, w, h = box(o)
    if w <= 0: sys.exit(f'desk: "{name}" has no place on the screen')
    dx = min(w / 2, 60) if o.get_role_name() in ("check box", "summary", "section", "label") else w / 2
    return int(x + dx), int(y + h / 2)

def tray(which=None):
    bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
    dest, path = json.load(open("/tmp/tray.json"))[-1].split("/", 1)
    get = lambda p, i, k: bus.call_sync(dest, p, "org.freedesktop.DBus.Properties", "Get", GLib.Variant("(ss)", (i, k)), None, 0, 5000, None).unpack()[0]
    menu = get("/" + path, "org.kde.StatusNotifierItem", "Menu")
    _, (_, _, kids) = bus.call_sync(dest, menu, "com.canonical.dbusmenu", "GetLayout", GLib.Variant("(iias)", (0, -1, [])), None, 0, 5000, None).unpack()
    rows = [(k[0], k[1].get("label", "---"), k[1].get("enabled", True)) for k in kids]
    if which is None: return "\n".join(f"{l}{'' if e else ' (grey)'}" for _, l, e in rows)
    i = next(i for i, l, e in rows if which in l and e)
    bus.call_sync(dest, menu, "com.canonical.dbusmenu", "Event", GLib.Variant("(isvu)", (i, "clicked", GLib.Variant("i", 0), int(time.time()))), None, 0, 5000, None)

def notices():
    try: return [json.loads(l) for l in open("/tmp/notices.jsonl")]
    except FileNotFoundError: return []

def main(a):
    opt = lambda k, d=None: a[a.index(k) + 1] if k in a else d
    global ONLY
    what, ONLY = a[0], opt("--in")
    if what in ("click", "double", "right"): click(a[1], opt("--near"), opt("--role"), float(opt("--secs", 20)), 3 if what == "right" else 1, 2 if what == "double" else 1)
    elif what == "see": until(float(a[2]) if len(a) > 2 else 20, lambda: a[1].lower() in text().lower(), f'"{a[1]}"')
    elif what == "gone": until(float(a[2]) if len(a) > 2 else 20, lambda: a[1].lower() not in text().lower(), f'"{a[1]}" to go')
    elif what == "write": X("type", "--delay", 25, a[1])
    elif what == "key": X("key", *a[1:])
    elif what == "text": print(text())
    elif what == "tree": print("\n".join(f"{r} | {n} | {own[:60]} | {box(o)}" for o, r, n, own, _ in on_screen()))
    elif what == "windows": print("\n".join(X("getwindowname", w) for w in X("search", "--onlyvisible", "--name", ".").split()) if subprocess.run(["xdotool", "search", "--onlyvisible", "--name", "."], capture_output=True).stdout else "")
    elif what == "close":
        # the × at the corner of the window
        f = until(10, lambda: next((o for o, r, n, _, _ in on_screen() if r == "frame" and a[1] in n), None), f'the window "{a[1]}"')
        x, y, w, h = box(f)
        X("mousemove", x + w - 11, y + 10); time.sleep(0.1); X("click", 1)
    elif what == "shot": subprocess.run(["import", "-window", "root", a[1]], check=True)
    elif what == "notices": print("\n".join(f"{n['title']}: {n['text']}" for n in notices()))
    elif what == "click-notice":
        n = until(float(opt("--secs", 20)), lambda: next((n for n in reversed(notices()) if a[1].lower() in n["text"].lower()), None), f'a notice with "{a[1]}"')
        Gio.bus_get_sync(Gio.BusType.SESSION, None).call_sync("org.freedesktop.Notifications", "/org/freedesktop/Notifications", "org.freedesktop.Notifications", "Click", GLib.Variant("(u)", (n["id"],)), None, 0, 5000, None)
    elif what == "tray": print(tray(a[1]) or "") if len(a) > 1 else print(tray())
    else: sys.exit(__doc__)

main(sys.argv[1:])
