//! Four threads and one door. The threads look, send, fetch and keep house;
//! the window comes in through [`Engine::call`].

use crate::discover::{self, Finding, Places};
use crate::index::{self, phase};
use crate::net::{self, Identity, Net, Trouble};
use crate::send::{self, Undo};
use crate::views::{self, Entry, Sel, Tick};
use crate::{getback, now, platform, scan, takeout, thumbs, waiting};
use anyhow::{Result, anyhow, bail};
use notify::{RecursiveMode, Watcher};
use reliquary_common::alone::{self, Alone};
use reliquary_common::api::{CheckIn, Level, NewRequest};
use reliquary_common::rules::{DEFAULT_RULES, Rules};
use reliquary_common::{commas, items};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

const DAY: i64 = 86400;
/// So few new items are shown themselves, not as a report.
pub const FEW: u64 = 12;
/// An offer to add without asking lapses this long after it was first seen.
pub const OFFER_DAYS: i64 = 30;
/// What was made safe is shown for this long at most.
pub const DONE_DAYS: i64 = 7;

/// How patient the engine is. Tests are less so.
#[derive(Clone, Debug)]
pub struct Tuning {
    /// A new file is left alone until it has not changed for this long.
    pub settle: i64,
    pub checkin: i64,
    /// Look through a folder again even if nothing was noticed.
    pub rescan: i64,
    /// Ask again about things already marked safe.
    pub recheck: i64,
    /// Look for new collections.
    pub research: i64,
    /// Whether it looks for things by itself at all. Of two people on one
    /// computer, only the first one's does; the answers say whose each thing is.
    pub looks: bool,
    /// Not reaching the server is only mentioned after this long.
    pub offline_quiet: i64,
    /// At most one notice per this long, and only in the daytime.
    pub notice_gap: i64,
    /// A file another program has open is tried again after this long.
    pub busy: i64,
    /// A file this large is sent again at most this often when it keeps
    /// changing, such as a mailbox: every version is kept, whole.
    pub large: i64,
    pub often: i64,
    pub retry: Duration,
    pub mind_power: bool,
    /// Notices about what waits for a yes are held back for this long after
    /// the window was last open: the person has just seen it.
    pub nudge: i64,
    /// What has waited this long is mentioned once more, and once again at
    /// three times as long.
    pub remind: i64,
    /// After this many yeses in a row, adding without asking is offered.
    pub earn: u64,
    /// A yes counts towards that only this long after the last one that did.
    pub earn_gap: i64,
}

impl Default for Tuning {
    fn default() -> Self {
        Tuning { settle: 180, checkin: 900, rescan: 6 * 3600, recheck: 7 * DAY, research: 75 * DAY, looks: true, offline_quiet: DAY, notice_gap: DAY, busy: 900, large: 50_000_000, often: 7 * DAY, retry: Duration::from_secs(30), mind_power: true, nudge: 3600, remind: 7 * DAY, earn: 5, earn_gap: 20 * 3600 }
    }
}

#[derive(Default)]
pub struct Live {
    net: Option<Net>,
    disconnected: bool,
    waiting: bool,
    full: bool,
    offline: bool,
    offline_since: Option<i64>,
    pub scanning: Option<(String, u64, u64)>,
    scans: HashMap<String, i64>,
    pub sent_now: u64,
    pub sent_bytes: u64,
    pub got_bytes: u64,
    finding: bool,
    pub looked: u64,
    importing: Option<String>,
    trouble_text: Option<String>,
    power: platform::Power,
    paused_until: i64,
    piece: u64,
    checkin_at: i64,
    undo: Option<Undo>,
    rules: Option<Arc<Rules>>,
    /// The latest kinds of trouble: when last, which, how often in a row.
    troubles: Vec<(i64, String, u32)>,
    /// Folders of someone else on this computer. Kept in the index as well, so
    /// that the first look after a start knows of them already.
    others: Vec<Other>,
    /// What is being copied here right now, from where and to where. It is looked
    /// at when it is complete, and not offered again meanwhile.
    pub busy: HashSet<PathBuf>,
    /// Exports that someone else on this computer has dealt with.
    pub dealt: Dealt,
    /// What this app has just put back. It is whole, so there is no waiting to
    /// see whether somebody is still writing it.
    pub put: HashSet<PathBuf>,
    /// When to think about reminders next.
    remind_at: i64,
    /// When the window was last open in front of the person.
    front_at: i64,
}

/// What became of exports from Google: unpacked or being so, and tried in vain.
#[derive(Clone, Default)]
pub struct Dealt {
    pub done: Vec<String>,
    pub failed: Vec<String>,
}

/// A folder that belongs to someone else on this computer.
#[derive(Clone, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub struct Other {
    pub path: PathBuf,
    pub person: String,
    /// They no longer have it watched. It is still not swept up with a folder
    /// around it, but it may be chosen by name.
    pub stopped: bool,
}

pub struct Inner {
    pub dir: PathBuf,
    pub tune: Tuning,
    places: Mutex<Places>,
    live: Mutex<Live>,
    db: Mutex<Connection>,
    stop: AtomicBool,
    rev: AtomicU64,
    bell: (Mutex<u64>, Condvar),
    counts: Mutex<(u64, HashMap<String, Counts>)>,
    /// Two things only the disk knows: when it was last asked, the iCloud
    /// folder if there is one, and whether the app's icon is on the desktop.
    seen_files: Mutex<(i64, Option<PathBuf>, bool)>,
    /// Held while the server is told about the folders.
    pub telling: Mutex<()>,
}

#[derive(Default, Clone)]
struct Counts {
    already: u64,
    add: u64,
    add_bytes: u64,
    held: u64,
    skipped: u64,
    unreadable: u64,
    cloud: u64,
    checking: u64,
    /// Of those, the ones that are looked at in a few minutes. Large files that
    /// change every day wait their turn for days, and the report says so.
    fresh: u64,
    queued: u64,
    queued_bytes: u64,
    /// In the archive already, from someone else, and not listed here yet.
    known: u64,
    /// Since when the oldest new item has waited; 0 if none does.
    oldest: i64,
    /// Safe in the archive, and no longer anywhere on this computer.
    gone: u64,
}

impl Inner {
    pub fn stopping(&self) -> bool {
        self.stop.load(Relaxed)
    }
    pub fn progress(&self, f: impl FnOnce(&mut Live)) {
        f(&mut self.live.lock().unwrap())
    }
    /// What was put back into this folder and has not been looked at since.
    pub fn put_here(&self, folder: &Path) -> HashSet<PathBuf> {
        self.live.lock().unwrap().put.iter().filter(|p| p.starts_with(folder)).cloned().collect()
    }
    pub fn changed(&self) {
        self.rev.fetch_add(1, Relaxed);
    }
    fn ring(&self) {
        *self.bell.0.lock().unwrap() += 1;
        self.bell.1.notify_all();
    }
    pub fn wake_sender(&self) {
        self.ring()
    }
    pub fn wake_getter(&self) {
        self.ring()
    }
    /// Wait for the bell, but no longer than this.
    fn nap(&self, d: Duration) {
        let g = self.bell.0.lock().unwrap();
        if !self.stopping() {
            let _ = self.bell.1.wait_timeout(g, d);
        }
    }
    pub fn net(&self) -> Option<Net> {
        let l = self.live.lock().unwrap();
        if l.disconnected || l.waiting { None } else { l.net.clone() }
    }
    pub fn rules(&self) -> Arc<Rules> {
        let mut l = self.live.lock().unwrap();
        l.rules.get_or_insert_with(|| Arc::new(Rules::parse(DEFAULT_RULES).expect("default rules"))).clone()
    }
    pub fn places(&self) -> Places {
        self.places.lock().unwrap().clone()
    }
    /// Whose watched folder `p` lies in, when it is someone else's.
    pub fn whose(&self, p: &Path) -> Option<String> {
        self.live.lock().unwrap().others.iter().find(|o| !o.stopped && p.starts_with(&o.path)).map(|o| o.person.clone())
    }
    pub fn is_busy(&self, p: &Path) -> bool {
        self.live.lock().unwrap().busy.contains(p)
    }
    pub fn others(&self) -> Vec<Other> {
        self.live.lock().unwrap().others.clone()
    }
    /// The iCloud folder if there is one, and whether the app's icon is on the
    /// desktop. Asked of the disk every ten seconds at most, and never while
    /// `live` is held.
    fn seen_files(&self) -> (Option<PathBuf>, bool) {
        let mut g = self.seen_files.lock().unwrap();
        let t = now();
        if t - g.0 >= 10 {
            let p = self.places();
            *g = (t, p.icloud(), p.desktop.join("Family archive.lnk").is_file());
        }
        (g.1.clone(), g.2)
    }
    /// Ask the disk again the next time, whatever the clock says.
    pub fn look_again(&self) {
        self.seen_files.lock().unwrap().0 = 0;
    }
    /// Is this item still meant to go, or has the person stopped it meanwhile?
    pub fn still_queued(&self, id: i64) -> bool {
        self.db.lock().unwrap().query_row("SELECT 1 FROM files WHERE id=?1 AND state=7", [id], |_| Ok(())).optional().ok().flatten().is_some()
    }
    pub fn piece(&self) -> u64 {
        self.live.lock().unwrap().piece
    }
    pub fn smaller_piece(&self) {
        let mut l = self.live.lock().unwrap();
        l.piece = (l.piece / 2).max(128 * 1024);
    }
    pub fn may_send(&self) -> bool {
        self.may_tell() && !self.is_full()
    }
    pub fn is_full(&self) -> bool {
        self.live.lock().unwrap().full
    }
    /// Saying "I have this too" takes no room, so it goes on when the archive is full.
    pub fn may_tell(&self) -> bool {
        let l = self.live.lock().unwrap();
        !self.stopping() && !l.disconnected && !l.waiting && l.paused_until <= now() && !(self.tune.mind_power && (l.power.low_battery || l.power.metered))
    }
    pub fn scan_later(&self, id: &str, secs: i64) {
        let at = now() + secs;
        let mut l = self.live.lock().unwrap();
        let e = l.scans.entry(id.to_string()).or_insert(at);
        *e = (*e).min(at);
        drop(l);
        if secs <= 0 {
            self.ring();
        }
    }
    pub fn still_watched(&self, id: &str) -> bool {
        self.db.lock().unwrap().query_row("SELECT 1 FROM folders WHERE id=?1 AND stopped=0", [id], |_| Ok(())).optional().ok().flatten().is_some()
    }
    pub fn checkin_soon(&self) {
        self.live.lock().unwrap().checkin_at = 0;
        self.ring();
    }

    pub fn reached(&self) {
        let mut l = self.live.lock().unwrap();
        if l.offline || l.offline_since.is_some() {
            l.offline = false;
            l.offline_since = None;
            drop(l);
            let _ = index::unset(&self.db.lock().unwrap(), "offline_since");
            self.changed();
        }
    }
    pub fn trouble(&self, t: &Trouble) {
        let mut l = self.live.lock().unwrap();
        let kind = format!("{t:?}").split('(').next().unwrap_or("").to_string();
        match l.troubles.last_mut().filter(|x| x.1 == kind) {
            Some(x) => (x.0, x.2) = (now(), x.2 + 1),
            None => l.troubles.push((now(), kind, 1)),
        }
        let old = l.troubles.len().saturating_sub(12);
        l.troubles.drain(..old);
        match t {
            Trouble::Offline => {
                l.offline = true;
                if l.offline_since.is_none() {
                    l.offline_since = Some(now());
                    drop(l);
                    let _ = index::put(&self.db.lock().unwrap(), "offline_since", &now());
                }
            }
            Trouble::Disconnected => l.disconnected = true,
            Trouble::Waiting => l.waiting = true,
            Trouble::Full => l.full = true,
            // for whoever looks at the log; there is nothing the person can do about it
            Trouble::Other(s) => crate::log(&format!("trouble: {s}")),
            _ => {}
        }
        self.changed();
    }

    fn counts(&self, c: &Connection) -> Result<HashMap<String, Counts>> {
        let rev = self.rev.load(Relaxed);
        {
            let g = self.counts.lock().unwrap();
            if g.0 == rev + 1 {
                return Ok(g.1.clone());
            }
        }
        let mut m: HashMap<String, Counts> = HashMap::new();
        for row in c.prepare_cached("SELECT folder,state,held>0,COUNT(*),SUM(size),SUM(reason IS ?1),MIN(since) FROM files WHERE gone IS NULL GROUP BY 1,2,3")?.query_map([crate::scan::OFTEN], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, bool>(2)?, r.get::<_, i64>(3)? as u64, r.get::<_, i64>(4)? as u64, r.get::<_, i64>(5)? as u64, r.get::<_, i64>(6)?))
        })? {
            let (f, state, held, n, b, often, since) = row?;
            let x = m.entry(f).or_default();
            match (state, held) {
                (0, _) => x.skipped += n,
                (1, _) => x.unreadable += n,
                (2, _) => x.cloud += n,
                (3 | 4, _) => {
                    x.checking += n;
                    x.fresh += n - often;
                }
                (8, _) => x.already += n,
                (_, true) => x.held += n,
                (6, _) => {
                    x.already += n;
                    x.known += n;
                }
                (s, _) => {
                    x.add += n;
                    x.add_bytes += b;
                    if s == 5 {
                        x.oldest = since;
                    }
                    if s == 7 {
                        x.queued += n;
                        x.queued_bytes += b;
                    }
                }
            }
        }
        for row in c
            .prepare_cached("SELECT folder,COUNT(DISTINCT hash) FROM files g WHERE gone IS NOT NULL AND state=8 AND NOT EXISTS(SELECT 1 FROM files h WHERE h.hash=g.hash AND h.gone IS NULL) GROUP BY folder")?
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as u64)))?
        {
            let (f, n) = row?;
            m.entry(f).or_default().gone = n;
        }
        *self.counts.lock().unwrap() = (rev + 1, m.clone());
        Ok(m)
    }
}

pub struct Engine {
    pub inner: Arc<Inner>,
    threads: Mutex<Vec<std::thread::JoinHandle<()>>>,
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.shut_down();
    }
}

fn identity_path(dir: &Path) -> PathBuf {
    dir.join("identity.json")
}

fn save_identity(dir: &Path, id: &Identity) -> Result<()> {
    let p = identity_path(dir);
    let tmp = p.with_extension("new");
    std::fs::write(&tmp, serde_json::to_vec(id)?)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
    }
    std::fs::rename(&tmp, &p)?;
    Ok(())
}

impl Engine {
    pub fn start(dir: &Path, places: Places, tune: Tuning) -> Result<Engine> {
        let c = index::open(dir)?;
        let net = std::fs::read(identity_path(dir)).ok().and_then(|b| serde_json::from_slice::<Identity>(&b).ok()).map(Net::new);
        let live = Live {
            net,
            waiting: index::get(&c, "waiting")?.unwrap_or(false),
            disconnected: index::get(&c, "disconnected")?.unwrap_or(false),
            offline_since: index::get(&c, "offline_since")?,
            paused_until: index::get(&c, "paused_until")?.unwrap_or(0),
            piece: 8 * 1024 * 1024,
            others: index::get(&c, "others")?.unwrap_or_default(),
            rules: index::get::<String>(&c, "rules")?.and_then(|t| Rules::parse(&t).ok()).map(Arc::new),
            ..Default::default()
        };
        let inner = Arc::new(Inner {
            dir: dir.into(), tune, places: Mutex::new(places), live: Mutex::new(live), db: Mutex::new(c), stop: AtomicBool::new(false), rev: AtomicU64::new(1),
            bell: Default::default(), counts: Default::default(), seen_files: Default::default(), telling: Default::default(),
        });
        for f in index::folders(&inner.db.lock().unwrap())? {
            inner.scan_later(&f.id, 0);
        }
        let mut threads = vec![];
        for (name, f) in [("look", looker as fn(&Inner) -> Result<()>), ("send", sender), ("fetch", fetcher), ("house", housekeeper)] {
            let i = inner.clone();
            threads.push(std::thread::Builder::new().name(name.into()).spawn(move || {
                while !i.stopping() {
                    if let Err(e) = f(&i) {
                        crate::log(&format!("{name}: {e:#}"));
                        i.nap(Duration::from_secs(5));
                    }
                }
            })?);
        }
        Ok(Engine { inner, threads: Mutex::new(threads) })
    }

    pub fn shut_down(&self) {
        self.inner.stop.store(true, Relaxed);
        self.inner.ring();
        for t in self.threads.lock().unwrap().drain(..) {
            let _ = t.join();
        }
    }

    /// The one door for the window: a word and its details in, an answer out.
    /// Errors are sentences meant for the person.
    pub fn call(&self, what: &str, a: Value) -> Result<Value, String> {
        if what == "peek" {
            return Ok(self.peek(&a));
        }
        call(&self.inner, what, a).map_err(|e| {
            let s = format!("{e}");
            if e.downcast_ref::<rusqlite::Error>().is_some() || e.downcast_ref::<serde_json::Error>().is_some() {
                crate::log(&format!("{what}: {e:#}"));
                return "Something went wrong. Nothing was sent or changed.".into();
            }
            s
        })
    }

    /// Where the content of an item can be read: `f` for a file here, `o` for
    /// one in the archive, which may have to be fetched first.
    fn source(&self, kind: &str, id: i64) -> Option<Source> {
        let c = self.inner.db.lock().unwrap();
        if kind == "f" {
            return c.query_row("SELECT f.hash,d.path,f.rel,f.size FROM files f JOIN folders d ON d.id=f.folder WHERE f.id=?1", [id], |r| {
                let rel: String = r.get(2)?;
                Ok(r.get::<_, Option<String>>(0)?.map(|hash| (hash, PathBuf::from(r.get::<_, String>(1).unwrap_or_default()).join(&rel), rel, r.get::<_, i64>(3).unwrap_or(0))))
            }).ok()?.map(|(hash, p, name, size)| Source { hash, here: Some(p), name, size });
        }
        let o = getback::own(&c, id).ok()?;
        let here: Option<(String, String)> = c
            .query_row("SELECT d.path,f.rel FROM files f JOIN folders d ON d.id=f.folder WHERE f.hash=?1 AND f.gone IS NULL LIMIT 1", [&o.hash], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional().ok()?;
        Some(Source { hash: o.hash, here: here.map(|(a, b)| PathBuf::from(a).join(b)), name: o.path, size: o.size as i64 })
    }

    /// A small preview, as a picture.
    pub fn thumb(&self, kind: &str, id: i64, side: u32) -> Option<Vec<u8>> {
        let s = self.source(kind, id)?;
        thumbs::cached(&self.inner.dir.join("previews"), &s.hash[..32], side.clamp(64, 1600), || {
            use reliquary_common::kinds::{Kind, ext};
            if Kind::of(&s.name) != Kind::Picture && ext(&s.name) != "pdf" && !s.is_here() {
                bail!("no preview");
            }
            s.get(&self.inner)
        })
        .ok()
    }

    /// The beginning of a letter, a table or a list of contents. Not under the
    /// database lock, as it may have to come from the archive.
    fn peek(&self, a: &Value) -> Value {
        let (kind, id) = match a["file"].as_i64() {
            Some(f) => ("f", f),
            None => ("o", a["sid"].as_i64().unwrap_or(0)),
        };
        let none = json!({"form": "none"});
        let Some(s) = self.source(kind, id) else { return none };
        match s.get(&self.inner) {
            Ok(p) => crate::peek::at(&p, &s.name),
            Err(_) => none,
        }
    }

    /// Something to tell the person, if now is a good moment. At most one a
    /// day and only in the daytime, except the answer they are waiting for.
    pub fn take_notice(&self) -> Option<String> {
        self.take_notice_about().map(|x| x.1)
    }
    /// The same, with what it is about: `waiting-<folder>`, `found` and so on.
    pub fn take_notice_about(&self) -> Option<(String, String)> {
        self.take_notice_when(false, 0)
    }
    /// The same, for whoever knows more: `front` when the window is open in
    /// front of the person, and when a notice was last shown for someone else
    /// on this computer, as the day's one notice is the computer's.
    pub fn take_notice_when(&self, front: bool, last_elsewhere: i64) -> Option<(String, String)> {
        let c = self.inner.db.lock().unwrap();
        take_notice(&self.inner, &c, front, last_elsewhere).ok().flatten()
    }
    /// When a notice of this person's was last shown; 0 if never.
    pub fn last_noticed(&self) -> i64 {
        self.inner.db.lock().unwrap().query_row("SELECT COALESCE(MAX(shown),0) FROM notices", [], |r| r.get(0)).unwrap_or(0)
    }
    /// The folders watched here, now or before, so that they do not become
    /// part of what someone else on this computer adds.
    pub fn theirs(&self) -> Vec<Other> {
        let Some(person) = self.person() else { return vec![] };
        index::all_folders(&self.inner.db.lock().unwrap()).unwrap_or_default().into_iter().map(|f| Other { path: f.path, person: person.clone(), stopped: f.stopped }).collect()
    }
    /// Which exports from Google have been dealt with here.
    pub fn dealt(&self) -> Dealt {
        let c = self.inner.db.lock().unwrap();
        let get = |k: &str| index::get::<Vec<String>>(&c, k).ok().flatten().unwrap_or_default();
        let mut d = Dealt { done: get("google_done"), failed: get("google_failed") };
        self.inner.progress(|l| d.done.extend(l.busy.iter().map(|p| p.to_string_lossy().into_owned())));
        d
    }
    pub fn set_dealt(&self, d: Dealt) {
        self.inner.progress(|l| l.dealt = d);
    }
    pub fn set_others(&self, v: Vec<Other>) {
        let e = &self.inner;
        if e.others() == v {
            return;
        }
        let c = e.db.lock().unwrap();
        if let Err(x) = index::put(&c, "others", &v) {
            crate::log(&format!("others: {x:#}"));
        }
        e.live.lock().unwrap().others = v.clone();
        for f in index::folders(&c).unwrap_or_default().iter().filter(|f| v.iter().any(|o| o.path.starts_with(&f.path))) {
            e.scan_later(&f.id, 0);
        }
    }
    /// Whose this is, once joined.
    pub fn person(&self) -> Option<String> {
        self.inner.live.lock().unwrap().net.as_ref()?;
        index::get(&self.inner.db.lock().unwrap(), "person").ok().flatten()
    }
    pub fn is_connected(&self) -> bool {
        let l = self.inner.live.lock().unwrap();
        l.net.is_some() && !l.disconnected
    }
    pub fn note_update_failing(&self, failing: bool) {
        let c = self.inner.db.lock().unwrap();
        let since: Option<i64> = index::get(&c, "update_failing").ok().flatten();
        let _ = match (failing, since) {
            (true, None) => index::put(&c, "update_failing", &now()),
            (false, Some(_)) => index::unset(&c, "update_failing"),
            _ => Ok(()),
        };
    }
    pub fn server(&self) -> Option<String> {
        self.inner.live.lock().unwrap().net.as_ref().map(|n| n.id.url.clone())
    }
}

struct Source {
    hash: String,
    here: Option<PathBuf>,
    name: String,
    size: i64,
}
impl Source {
    fn is_here(&self) -> bool {
        self.here.as_ref().is_some_and(|p| p.exists())
    }
    fn get(&self, e: &Inner) -> Result<PathBuf> {
        if let Some(p) = self.here.as_ref().filter(|p| p.exists()) {
            return Ok(p.clone());
        }
        if self.size > 30_000_000 {
            bail!("too large to fetch for a look");
        }
        let cache = e.dir.join("previews");
        std::fs::create_dir_all(&cache)?;
        let to = cache.join(format!("{}.{}", &self.hash[..32], reliquary_common::kinds::ext(&self.name)));
        if !to.exists() {
            let net = e.net().ok_or_else(|| anyhow!("offline"))?;
            let tmp = cache.join(format!("{}.part", uuid::Uuid::new_v4()));
            std::io::copy(&mut net.content(&self.hash, 0)?, &mut std::fs::File::create(&tmp)?)?;
            std::fs::rename(&tmp, &to)?;
        }
        Ok(to)
    }
}

fn take_notice(e: &Inner, c: &Connection, front: bool, last_elsewhere: i64) -> Result<Option<(String, String)>> {
    use chrono::Timelike;
    let t = now();
    // what waits is not mentioned to someone who is looking at it, or just was
    let held = {
        let mut l = e.live.lock().unwrap();
        if front {
            l.front_at = t;
        }
        front || t - l.front_at < e.tune.nudge
    };
    c.execute("DELETE FROM notices WHERE shown IS NULL AND at<?1", [t - 3 * DAY])?;
    let rank = |k: &str| match k.split('-').next().unwrap_or("") {
        "confirmed" => 0,
        "vanished" => 1,
        "problem" => 2,
        "answer" => 3,
        "waiting" => 4,
        "back" => 5,
        "finished" => 6,
        "found" => 7,
        _ => 8,
    };
    let (mut best, waits) = loop {
        let rows: Vec<(i64, String, String)> =
            c.prepare("SELECT id,kind,text FROM notices WHERE shown IS NULL ORDER BY id")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?;
        let Some(best) = rows.into_iter().filter(|r| !(held && r.1.starts_with("waiting-"))).min_by_key(|r| rank(&r.1)) else { return Ok(None) };
        if !best.1.starts_with("waiting-") {
            break (best, None);
        }
        match waiting::waits(c)? {
            Some(w) => break (best, Some(w)),
            // agreed to, held back or gone meanwhile: there is nothing to say
            None => c.execute("DELETE FROM notices WHERE shown IS NULL AND kind LIKE 'waiting-%'", [])?,
        };
    };
    if rank(&best.1) > 0 && e.tune.notice_gap > 0 {
        let hour = chrono::Local::now().hour();
        let last: i64 = c.query_row("SELECT COALESCE(MAX(shown),0) FROM notices", [], |r| r.get(0))?;
        if !(9..21).contains(&hour) || t - last.max(last_elsewhere) < e.tune.notice_gap {
            return Ok(None);
        }
    }
    if let Some(w) = waits {
        // one notice speaks for all of this person's folders, in today's words
        best.1 = format!("waiting-{}", w.first);
        best.2 = waiting::words(&w, t, e.tune.remind);
        c.execute("DELETE FROM notices WHERE shown IS NULL AND kind LIKE 'waiting-%' AND id<>?1", [best.0])?;
        c.execute("UPDATE notices SET kind=?2,text=?3 WHERE id=?1", params![best.0, best.1, best.2])?;
    }
    c.execute("UPDATE notices SET shown=?2 WHERE id=?1", params![best.0, t])?;
    c.execute("DELETE FROM notices WHERE shown IS NOT NULL AND shown<?1", [t - 30 * DAY])?;
    Ok(Some((best.1, best.2)))
}

// ---------------------------------------------------------------- the threads

fn looker(e: &Inner) -> Result<()> {
    let mut c = index::open(&e.dir)?;
    while !e.stopping() {
        // folders nobody has seen a report of come first, the smallest of them
        // first: its report is there in seconds, and the largest is read meanwhile
        // Read while no call is under way: several folders are added in one
        // call, and the first of them must not be taken for the only one.
        let (sizes, all) = {
            let _door = e.db.lock().unwrap();
            (waiting::sizes(&c)?, index::all_folders(&c)?)
        };
        let fresh: Vec<(u64, usize, &String)> =
            all.iter().enumerate().filter(|(_, f)| f.phase == phase::LOOKING && !f.stopped).map(|(n, f)| (sizes.get(&f.id).copied().unwrap_or(0), n, &f.id)).collect();
        let due = {
            let mut l = e.live.lock().unwrap();
            let t = now();
            let first = fresh.iter().filter(|f| l.scans.get(f.2).is_some_and(|at| *at <= t)).min().map(|f| f.2.clone());
            let id = first.or_else(|| l.scans.iter().filter(|x| *x.1 <= t).min_by_key(|x| *x.1).map(|x| x.0.clone()));
            id.inspect(|id| {
                l.scans.remove(id);
            })
        };
        let Some(id) = due else {
            e.nap(Duration::from_millis(500));
            continue;
        };
        if !e.still_watched(&id) {
            continue;
        }
        if !all.iter().any(|f| f.id == id) {
            // added this instant, perhaps with others: choose among all of them
            e.scan_later(&id, 0);
            continue;
        }
        let r = scan::run(e, &mut c, &id);
        e.live.lock().unwrap().scanning = None;
        e.changed();
        if let Err(err) = r {
            if err.downcast_ref::<Trouble>().is_none() {
                crate::log(&format!("look: {err:#}"));
            }
            e.scan_later(&id, 300);
        }
    }
    Ok(())
}

fn sender(e: &Inner) -> Result<()> {
    let mut c = index::open(&e.dir)?;
    while !e.stopping() {
        match send::round(e, &mut c) {
            Ok(true) => {}
            Ok(false) => e.nap(Duration::from_secs(2)),
            Err(t) => {
                e.trouble(&t);
                e.nap(e.tune.retry);
            }
        }
    }
    Ok(())
}

fn fetcher(e: &Inner) -> Result<()> {
    let mut c = index::open(&e.dir)?;
    while !e.stopping() {
        match getback::round(e, &mut c) {
            Ok(true) => {}
            Ok(false) => e.nap(Duration::from_secs(2)),
            Err(t) => {
                e.trouble(&t);
                e.nap(e.tune.retry);
            }
        }
    }
    Ok(())
}

fn housekeeper(e: &Inner) -> Result<()> {
    let mut c = index::open(&e.dir)?;
    let (tx, rx) = std::sync::mpsc::channel::<PathBuf>();
    let mut watcher = notify::recommended_watcher(move |r: notify::Result<notify::Event>| {
        if let Ok(ev) = r
            && !matches!(ev.kind, notify::EventKind::Access(_)) {
                for p in ev.paths {
                    let _ = tx.send(p);
                }
            }
    })
    .ok();
    let mut watching: HashMap<String, PathBuf> = HashMap::new();
    let mut slow = 0;
    while !e.stopping() {
        e.nap(Duration::from_secs(1));
        // the file-change notices, gathered
        let mut touched = HashSet::new();
        while let Ok(p) = rx.try_recv() {
            if p.to_string_lossy().ends_with(".reliquary-part") {
                continue;
            }
            touched.extend(watching.iter().filter(|w| p.starts_with(w.1)).map(|w| w.0.clone()));
        }
        for id in touched {
            e.scan_later(&id, e.tune.settle.min(20));
        }
        let folders = index::folders(&c)?;
        if let Some(w) = watcher.as_mut() {
            let want: HashMap<String, PathBuf> = folders.iter().filter(|f| f.path.is_dir()).map(|f| (f.id.clone(), f.path.clone())).collect();
            for (id, p) in &watching {
                if want.get(id) != Some(p) {
                    let _ = w.unwatch(p);
                }
            }
            for (id, p) in &want {
                if watching.get(id) != Some(p) {
                    // too many folders for the system to watch: the regular look still happens
                    let _ = w.watch(p, RecursiveMode::Recursive);
                }
            }
            watching = want;
        }
        let t = now();
        for f in &folders {
            if t - f.scanned > e.tune.rescan || (!f.connected && f.path.is_dir()) {
                e.scan_later(&f.id, 0);
            }
            if f.connected && !f.path.is_dir() {
                e.scan_later(&f.id, 0);
            }
        }
        if slow % 30 == 0 && e.tune.mind_power {
            let p = platform::power();
            let was = std::mem::replace(&mut e.live.lock().unwrap().power, p);
            if was != p {
                e.changed();
            }
        }
        slow += 1;
        checkin(e, &mut c)?;
        recheck(e, &mut c, &folders)?;
        now_and_then(e, &c, t)?;
    }
    Ok(())
}

/// Tell the server how things are, and hear what changed there.
fn checkin(e: &Inner, c: &mut Connection) -> Result<()> {
    let (net, waiting) = {
        let l = e.live.lock().unwrap();
        if l.checkin_at > now() || l.disconnected {
            return Ok(());
        }
        (l.net.clone(), l.waiting)
    };
    let Some(net) = net else { return Ok(()) };
    let n = e.counts(c)?;
    let sum = |f: fn(&Counts) -> u64| n.values().map(f).sum::<u64>();
    let failing: Option<i64> = index::get(c, "update_failing")?;
    let s = CheckIn {
        version: reliquary_common::VERSION.into(),
        safe: sum(|x| x.already),
        waiting: sum(|x| x.add - x.queued),
        failing: sum(|x| x.unreadable),
        held_back: sum(|x| x.held),
        update_failing_secs: failing.map(|t| (now() - t).max(0) as u64),
        // an age, as the two clocks are never compared
        waiting_secs: waiting::waits(c)?.map(|w| (now() - w.oldest()).max(0) as u64),
    };
    let next = if waiting { e.tune.checkin.min(30) } else { e.tune.checkin };
    let a = match net.checkin(&s) {
        Ok(a) => a,
        Err(t) => {
            e.live.lock().unwrap().checkin_at = now() + next.min(e.tune.retry.as_secs() as i64 * 2).max(1);
            e.trouble(&t);
            if t == Trouble::Disconnected {
                index::put(c, "disconnected", &true)?;
                index::notice(c, "problem", "This computer is no longer connected to the family archive. Ask for a new invitation.")?;
            }
            return Ok(());
        }
    };
    e.reached();
    {
        let mut l = e.live.lock().unwrap();
        l.checkin_at = now() + next;
        l.waiting = a.waiting;
        l.full = a.archive_full;
    }
    index::put(c, "person", &a.person)?;
    index::put(c, "organiser", &a.organiser)?;
    // also for a computer that is not confirmed yet: that is when it is needed most
    index::put(c, "contact", &a.contact)?;
    index::put(c, "waiting", &a.waiting)?;
    index::put(c, "reached_at", &now())?;
    if a.waiting {
        return Ok(());
    }
    if waiting {
        index::notice(c, "confirmed", "This computer has been confirmed. Your things are ready to come back.")?;
    }
    if index::get::<String>(c, "rules")?.as_ref() != Some(&a.rules)
        && let Ok(r) = Rules::parse(&a.rules) {
            e.live.lock().unwrap().rules = Some(Arc::new(r));
            index::put(c, "rules", &a.rules)?;
            for f in index::folders(c)? {
                e.scan_later(&f.id, 0);
            }
        }
    if index::get::<String>(c, "mine_rev")?.as_ref() != Some(&a.mine_rev) {
        refresh_mine(e, &net, c)?;
    }
    // a person is told before the next report when a service on the internet looks at their pictures
    let known: Vec<String> = index::get(c, "claude")?.unwrap_or_default();
    if known != a.claude {
        let mut new: Vec<String> = vec![];
        for f in index::folders(c)?.into_iter().filter(|f| a.claude.contains(&f.id) && !known.contains(&f.id)) {
            if !index::alone(c, &f.id)?.whole() {
                new.push(f.name);
            }
        }
        if !new.is_empty() {
            index::notice(c, "claude", &format!(
                "{} now lets Claude, a service on the internet, look over the pictures in {} before the family can see them. It gets small copies, without your name. If you would rather not: open the app and choose \"More\" beside the folder.",
                a.organiser, new.join(" and ")))?;
        }
        index::put(c, "claude", &a.claude)?;
    }
    // what became of requests
    let mut handled: Vec<i64> = index::get(c, "handled")?.unwrap_or_default();
    let mut asked: Vec<i64> = vec![];
    // this answer may have been made up before a request of a moment ago arrived
    let mut heard: Vec<i64> = vec![];
    for r in &a.requests {
        if r.state == "open" {
            asked.extend(&r.ids);
            heard.extend(&r.ids);
            continue;
        }
        if handled.contains(&r.id) {
            continue;
        }
        handled.push(r.id);
        heard.extend(&r.ids);
        if let Some(f) = &r.folder {
            c.execute("UPDATE folders SET asked_personal=0 WHERE id=?1", [f])?;
            if r.state == "yes" {
                c.execute("UPDATE folders SET level='personal' WHERE id=?1", [f])?;
            }
        }
        let what = if r.kind == "personal" { "make a folder personal again" } else { "remove something" };
        let because = r.reason.as_ref().map(|x| format!(" \"{x}\"")).unwrap_or_default();
        match r.state.as_str() {
            "yes" => index::notice(c, "answer", &format!("{} has agreed to {what}.", a.organiser))?,
            "no" => index::notice(c, "answer", &format!("{} has decided not to {what}.{because}", a.organiser))?,
            _ => {}
        }
    }
    index::put(c, "handled", &handled)?;
    index::put(c, "asked", &asked)?;
    for sid in heard {
        c.execute("DELETE FROM asked_here WHERE sid=?1", [sid])?;
    }
    e.changed();
    Ok(())
}

/// Bring the local copy of "what I have at home" up to date.
fn refresh_mine(e: &Inner, net: &Net, c: &mut Connection) -> Result<()> {
    let removals = |r: &str| r.split_once('-').map(|x| x.1.to_string()).unwrap_or_default();
    let old: Option<String> = index::get(c, "mine_rev")?;
    let mut after: i64 = c.query_row("SELECT COALESCE(MAX(sid),0) FROM own", [], |r| r.get(0))?;
    let mut first = true;
    loop {
        let a = match net.mine(after) {
            Ok(a) => a,
            Err(t) => {
                e.trouble(&t);
                return Ok(());
            }
        };
        if first && old.as_deref().map(removals) != Some(removals(&a.rev)) && after > 0 {
            // something was taken out or brought back: start afresh
            c.execute("DELETE FROM own", [])?;
            after = 0;
            first = false;
            continue;
        }
        first = false;
        let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        for m in &a.items {
            tx.execute("INSERT OR REPLACE INTO own(sid,folder,path,hash,size,mtime,seen_at) VALUES(?1,?2,?3,?4,?5,?6,?7)", params![m.id, m.folder, m.path, m.hash, m.size as i64, m.mtime, m.seen_at])?;
            after = after.max(m.id);
        }
        if a.more {
            tx.commit()?;
            continue;
        }
        tx.execute_batch("UPDATE own SET latest=NOT EXISTS(SELECT 1 FROM own n WHERE n.folder=own.folder AND n.path=own.path AND (n.seen_at>own.seen_at OR (n.seen_at=own.seen_at AND n.sid>own.sid)))")?;
        tx.execute("DELETE FROM own_folders", [])?;
        for f in &a.folders {
            tx.execute("INSERT INTO own_folders VALUES(?1,?2,?3,?4,?5,?6,?7)", params![f.id, f.name, f.path, f.level.as_str(), f.stopped, f.computer, f.settings.to_string()])?;
        }
        // Taken out at this person's request: hold it back here, or the next
        // look would quietly put it in again.
        let was: HashSet<String> = index::get(&tx, "removed")?.unwrap_or_default();
        let is: HashSet<String> = a.removed.iter().cloned().collect();
        for h in is.difference(&was) {
            tx.execute("INSERT OR IGNORE INTO held_hashes VALUES(?1,?2)", params![h, now()])?;
            tx.execute("UPDATE files SET state=5,held=1,by=NULL WHERE hash=?1 AND state IN (6,7,8) AND gone IS NULL", [h])?;
            tx.execute("DELETE FROM files WHERE hash=?1 AND gone IS NOT NULL", [h])?;
        }
        for h in was.difference(&is) {
            tx.execute("DELETE FROM held_hashes WHERE hash=?1", [h])?;
            tx.execute("UPDATE files SET state=4,held=0 WHERE hash=?1 AND state<>8", [h])?;
        }
        index::put(&tx, "removed", &is)?;
        index::put(&tx, "mine_rev", &a.rev)?;
        tx.commit()?;
        if is != was {
            for f in index::folders(c)? {
                index::refresh_held(c, &f.id)?;
                e.scan_later(&f.id, 0);
            }
        }
        e.changed();
        return Ok(());
    }
}

/// Now and then ask again about things marked safe, so that a loss at home is
/// noticed and made good without anyone doing anything.
fn recheck(e: &Inner, c: &mut Connection, folders: &[index::Folder]) -> Result<()> {
    for f in folders.iter().filter(|f| f.phase == phase::WATCHING && now() - f.checked.max(0) > e.tune.recheck) {
        if f.checked == 0 {
            // just added; the first look asked about everything
            c.execute("UPDATE folders SET checked=?2 WHERE id=?1", params![f.id, now()])?;
            continue;
        }
        let Some(net) = e.net() else { return Ok(()) };
        let hashes: Vec<String> =
            c.prepare("SELECT DISTINCT hash FROM files WHERE folder=?1 AND state=8 AND gone IS NULL")?.query_map([&f.id], |r| r.get(0))?.collect::<Result<_, _>>()?;
        for part in hashes.chunks(reliquary_common::api::MAX_HELD) {
            let held: HashSet<String> = match net.held(part.to_vec()) {
                Ok(h) => h.into_iter().map(|h| h.hash).collect(),
                Err(t) => {
                    e.trouble(&t);
                    return Ok(());
                }
            };
            for h in part.iter().filter(|h| !held.contains(*h)) {
                // agreed once already, so it goes again without asking
                c.execute("UPDATE files SET state=7 WHERE folder=?1 AND hash=?2 AND state=8 AND gone IS NULL", params![f.id, h])?;
            }
        }
        c.execute("UPDATE folders SET checked=?2 WHERE id=?1", params![f.id, now()])?;
        e.changed();
    }
    Ok(())
}

/// One more word about what has waited long: once after `remind`, once after
/// three times that, never two within `remind`, and then no more for the
/// same wait. A computer that was off for a month gets one, with the true age.
fn remind(e: &Inner, c: &Connection, t: i64) -> Result<()> {
    {
        let l = e.live.lock().unwrap();
        if l.disconnected || l.waiting || l.full {
            return Ok(());
        }
    }
    let Some(w) = waiting::waits(c)? else { return index::unset(c, "reminded") };
    let oldest = w.oldest();
    let mut r: Value = index::get(c, "reminded")?.unwrap_or(json!({"since": oldest, "stage": 0, "at": 0}));
    if r["since"] != json!(oldest) {
        r["since"] = json!(oldest);
        r["stage"] = json!(0);
    }
    let age = t - oldest;
    let due = if age >= 3 * e.tune.remind { 2 } else if age >= e.tune.remind { 1 } else { 0 };
    if due > r["stage"].as_i64().unwrap_or(0) && t - r["at"].as_i64().unwrap_or(0) >= e.tune.remind {
        waiting::note(c, &w.first)?;
        r["stage"] = json!(due);
        r["at"] = json!(t);
    }
    index::put(c, "reminded", &r)
}

/// The count of yeses in a row for a folder, and what became of the offer:
/// `{"n","last","state","seen"}`, state "" (not made), "open" or "closed".
fn yes_of(c: &Connection, id: &str) -> Result<Value> {
    Ok(index::get(c, &format!("yes-{id}"))?.unwrap_or(json!({"n": 0, "last": 0, "state": "", "seen": 0})))
}
/// Holding back, stopping and asking for removal are all a no of a kind: the
/// count starts again, and an offer that was seen is not made a second time.
fn yes_reset(c: &Connection, id: &str) -> Result<()> {
    let key = format!("yes-{id}");
    let Some(mut y) = index::get::<Value>(c, &key)? else { return Ok(()) };
    y["n"] = json!(0);
    y["last"] = json!(0);
    if y["state"] == "open" {
        y["state"] = json!(if y["seen"].as_i64().unwrap_or(0) > 0 { "closed" } else { "" });
    }
    index::put(c, &key, &y)
}
fn yes_close(c: &Connection, id: &str) -> Result<()> {
    let mut y = yes_of(c, id)?;
    y["state"] = json!("closed");
    index::put(c, &format!("yes-{id}"), &y)
}
/// Adding without asking is never suggested for a folder a phone feeds, or
/// one where things land that nobody chose: Desktop and Downloads.
fn may_be_offered(e: &Inner, f: &index::Folder) -> bool {
    let p = e.places();
    f.kind == "plain" && ![&p.desktop, &p.downloads].iter().any(|d| f.path.starts_with(d) || d.starts_with(&f.path))
}

fn now_and_then(e: &Inner, c: &Connection, t: i64) -> Result<()> {
    if t >= e.live.lock().unwrap().remind_at {
        remind(e, c, t)?;
        // an offer nobody answered lapses
        for f in index::folders(c)? {
            let y = yes_of(c, &f.id)?;
            let seen = y["seen"].as_i64().unwrap_or(0);
            if y["state"] == "open" && seen > 0 && t - seen >= OFFER_DAYS * DAY {
                yes_close(c, &f.id)?;
                e.changed();
            }
        }
        e.live.lock().unwrap().remind_at = t + e.tune.remind.clamp(1, 60);
    }
    if index::get::<bool>(c, "started")?.unwrap_or(false) {
        let last: i64 = index::get(c, "searched_at")?.unwrap_or(0);
        if e.tune.looks && last > 0 && t - last > e.tune.research && !e.live.lock().unwrap().finding {
            index::put(c, "searched_at", &t)?;
            find(e, c, true)?;
        }
    }
    // a copy from Google that has just been downloaded
    let looked: i64 = index::get(c, "downloads_at")?.unwrap_or(0);
    if e.tune.looks && t - looked >= e.tune.busy && index::get::<bool>(c, "started")?.unwrap_or(false) && !e.live.lock().unwrap().finding {
        index::put(c, "downloads_at", &t)?;
        // one that could not be unpacked is offered again only when asked for
        let mut declined = discover::not_offered(e, c)?;
        declined.extend(index::get::<Vec<String>>(c, "google_failed")?.unwrap_or_default());
        declined.extend(e.live.lock().unwrap().dealt.failed.iter().cloned());
        let mut known: Vec<Finding> = index::get(c, "findings")?.unwrap_or_default();
        for f in takeout::find(&e.places(), &declined) {
            if !known.iter().any(|k| k.path == f.path) {
                known.retain(|k| k.kind != "google");
                known.push(f);
                index::put(c, "findings", &known)?;
                index::put(c, "findings_new", &true)?;
                index::notice(c, "found", "Your photos from Google have arrived on this computer. Open to choose who should see them.")?;
                e.changed();
            }
        }
        // iCloud was set up because the app showed how: its photos are offered once they are here
        if let Some(wanted) = index::get::<i64>(c, "icloud_wanted")? {
            let icloud = e.places().icloud().map(|p| p.to_string_lossy().into_owned());
            let here = icloud.as_ref().is_some_and(|i| index::folders(c).is_ok_and(|v| v.iter().any(|f| f.path.to_string_lossy() == *i)) || e.others().iter().any(|o| !o.stopped && o.path.to_string_lossy() == *i));
            let no: bool = match &icloud {
                Some(i) => c.query_row("SELECT EXISTS(SELECT 1 FROM declined WHERE path=?1)", [i], |r| r.get(0))?,
                None => false,
            };
            if t - wanted > 30 * DAY || here || no {
                index::unset(c, "icloud_wanted")?;
            } else if let Some(f) = discover::icloud_finding(e, c)? {
                let mut known: Vec<Finding> = index::get(c, "findings")?.unwrap_or_default();
                if !known.iter().any(|k| k.path == f.path) {
                    known.push(f);
                    index::put(c, "findings", &known)?;
                    index::put(c, "findings_new", &true)?;
                    index::notice(c, "found", "Your iPhone photos have arrived on this computer. Open to choose who should see them.")?;
                    e.changed();
                }
                index::unset(c, "icloud_wanted")?;
            }
        }
    }
    let google: i64 = index::get(c, "google_set")?.unwrap_or(0);
    if google > 0 && t - google > 355 * DAY {
        index::unset(c, "google_set")?;
        index::notice(c, "google", "Google stops sending copies of your photos after a year. Open to set it up for another year.")?;
    }
    let week: i64 = index::get(c, "weekly_at")?.unwrap_or(0);
    if t - week > 7 * DAY {
        index::put(c, "weekly_at", &t)?;
        if week > 0
            && let Some(s) = send::weekly(c)? {
                index::notice(c, "weekly", &s)?;
            }
        thumbs::tidy(&e.dir.join("previews"));
    }
    let off = e.live.lock().unwrap().offline_since;
    if let Some(s) = off.filter(|s| t - s > 3 * e.tune.offline_quiet) {
        let said: i64 = index::get(c, "offline_said")?.unwrap_or(0);
        if said < s {
            index::put(c, "offline_said", &t)?;
            index::notice(c, "problem", &format!("The family archive has not been reached since {}. Nothing is lost. It keeps trying.", weekday(s)))?;
        }
    }
    Ok(())
}

fn weekday(t: i64) -> String {
    use chrono::TimeZone;
    let d = chrono::Local.timestamp_opt(t, 0).single().unwrap_or_default();
    if now() - t < 6 * DAY { d.format("%A").to_string() } else { d.format("%-d %B").to_string() }
}

/// Search in this thread. `quiet` when nobody asked: then only news is told.
fn find(e: &Inner, c: &Connection, quiet: bool) -> Result<()> {
    e.progress(|l| {
        l.finding = true;
        l.looked = 0;
    });
    let r = discover::search(e, c);
    e.progress(|l| l.finding = false);
    let v = r?;
    index::put(c, "searched_at", &now())?;
    index::put(c, "findings", &v)?;
    index::put(c, "findings_new", &!v.is_empty())?;
    if quiet {
        let held: u64 = e.counts(c)?.values().map(|x| x.held).sum();
        let hb = if held > 0 { format!(" You are holding back {}.", items(held)) } else { String::new() };
        if !v.is_empty() {
            index::notice(c, "found", &format!("Found {} on this computer that could be kept safe.{hb}", if v.len() == 1 { "1 more collection".into() } else { format!("{} more collections", v.len()) }))?;
        } else if held > 0 {
            index::notice(c, "found", &format!("Nothing new to add.{hb} You can put them back at any time."))?;
        }
    }
    e.changed();
    Ok(())
}

// ---------------------------------------------------------------- the door

fn s<'a>(a: &'a Value, k: &str) -> Result<&'a str> {
    a[k].as_str().ok_or_else(|| anyhow!("Something is missing ({k})."))
}
fn i(a: &Value, k: &str) -> Result<i64> {
    a[k].as_i64().ok_or_else(|| anyhow!("Something is missing ({k})."))
}
fn sel(a: &Value) -> Result<Sel> {
    Ok(serde_json::from_value(a["sel"].clone())?)
}
fn on_thread(e: &Arc<Inner>, f: impl FnOnce(&Inner, &mut Connection) -> Result<()> + Send + 'static) {
    let e = e.clone();
    std::thread::spawn(move || {
        let r = index::open(&e.dir).and_then(|mut c| f(&e, &mut c));
        if let Err(x) = r {
            crate::log(&format!("in the background: {x:#}"));
            let technical = x.chain().any(|c| c.is::<std::io::Error>() || c.is::<rusqlite::Error>() || c.is::<zip::result::ZipError>());
            let text = if technical { "That did not work, and nothing was sent. The file may be damaged or incomplete, or the disk may be full.".to_string() } else { x.to_string() };
            e.progress(|l| {
                l.trouble_text = Some(text);
                l.importing = None;
                l.finding = false;
            });
            e.changed();
        }
    });
}

/// Files of a folder as the review shows them.
fn entries(c: &Connection, id: &str) -> Result<Vec<Entry>> {
    let (alone, top) = (index::alone(c, id)?, index::folder(c, id)?.name);
    Ok(c.prepare_cached("SELECT id,rel,size,CASE WHEN taken>0 THEN taken ELSE mtime END,saved,state,held,
             state=5 AND EXISTS(SELECT 1 FROM own o WHERE o.folder=files.folder AND o.path=files.rel),hash FROM files WHERE folder=?1 AND gone IS NULL AND state>=5")?
        .query_map([id], |r| {
            let (st, held): (i64, i64) = (r.get(5)?, r.get(6)?);
            let tick = if st == 8 { Tick::Safe } else if held > 0 { Tick::Held } else if st == 6 { Tick::Safe } else { Tick::Go };
            let rel: String = r.get(1)?;
            let alone = (!alone.is_empty()).then(|| alone_of(&alone, &top, &rel, r.get::<_, Option<String>>(8).ok().flatten().as_deref())).flatten();
            Ok(Entry { id: r.get(0)?, rel, alone, size: r.get::<_, i64>(2)? as u64, when: r.get(3)?, saved: r.get(4)?, tick, missing: false, changed: r.get(7)? })
        })?
        .collect::<Result<_, _>>()?)
}

/// Who asked for the organiser alone: "" for this very thing, else the name of
/// the folder around it.
fn alone_of(a: &Alone, top: &str, rel: &str, hash: Option<&str>) -> Option<String> {
    match a.above(rel) {
        Some("") => Some(top.into()),
        Some(d) => Some(d.rsplit('/').next().unwrap_or(d).into()),
        None => a.itself(rel, hash).then(String::new),
    }
}

/// The folder a selection stands for, when it is one: held back as a folder,
/// it also covers what appears in it later.
fn sel_dir(s: &Sel) -> Option<String> {
    if s.special.is_some() || s.day.is_some() || s.held || s.dir.is_some() || s.find.is_some() {
        return None;
    }
    let sub = s.sub.as_deref().filter(|x| *x != ".")?;
    match (&s.key, s.view.as_deref()) {
        (None, _) => Some(sub.into()),
        (Some(k), Some("folder") | None) if !k.is_empty() => Some(format!("{sub}/{k}")),
        _ => None,
    }
}

pub fn add_folder(e: &Inner, c: &Connection, path: &Path, name: Option<&str>, level: Level, kind: &str, auto: bool) -> Result<String> {
    let places = e.places();
    if let Some(why) = discover::refuse(&places, path) {
        bail!("{why}");
    }
    if path.starts_with(&e.dir) || e.dir.starts_with(path) && !places.usual().iter().any(|u| u.1 == path) {
        bail!("That folder belongs to this app.");
    }
    let old: Option<String> = c.query_row("SELECT id FROM folders WHERE path=?1 AND stopped=1", [path.to_string_lossy()], |r| r.get(0)).optional()?;
    for f in index::folders(c)? {
        if f.path == path {
            bail!("\"{}\" has been added already.", f.name);
        }
        // one that had been watched by itself is not covered by the folder around it
        if path.starts_with(&f.path) && old.is_none() && kind != "icloud" {
            bail!("That folder is part of \"{}\", which has been added already.", f.name);
        }
    }
    if let Some(who) = e.whose(path).filter(|_| old.is_none()) {
        bail!("That folder is {who}'s already. A folder belongs to one of you.");
    }
    let shown = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string_lossy().into_owned());
    let name = name.map(String::from).unwrap_or(shown);
    watch(e, c, path, &name, level, kind, auto, old)
}

#[allow(clippy::too_many_arguments)]
fn watch(e: &Inner, c: &Connection, path: &Path, name: &str, level: Level, kind: &str, auto: bool, old: Option<String>) -> Result<String> {
    let id = old.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    c.execute(
        "INSERT INTO folders(id,name,path,level,auto,kind,dev,created) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)
         ON CONFLICT(id) DO UPDATE SET name=?2,level=CASE WHEN level='family' AND phase=2 THEN 'family' ELSE ?4 END,auto=?5,kind=?6,dev=?7,phase=0,stopped=0,connected=1,dirty=1,created=?8",
        params![id, name, path.to_string_lossy(), level.as_str(), auto, kind, platform::device(path), now()],
    )?;
    c.execute("DELETE FROM declined WHERE path=?1", [path.to_string_lossy()])?;
    // the folder around it no longer covers it
    for f in index::folders(c)?.iter().filter(|f| f.id != id && path.starts_with(&f.path)) {
        e.scan_later(&f.id, 0);
    }
    index::put(c, "started", &true)?;
    e.scan_later(&id, 0);
    e.changed();
    Ok(id)
}

/// Where copies from a phone or from Google go: always a folder of their own,
/// for exactly the people chosen. A folder around it, or one that is kept for
/// others, never decides who sees them. Also says what is known about it.
fn import_place(e: &Inner, c: &Connection, name: &str, level: Level) -> Result<(PathBuf, String, Option<index::Folder>)> {
    let p = e.places();
    // not into a folder that someone else on this computer has watched
    let base = if e.whose(&p.pictures.join(name)).is_some() { &p.home } else { &p.pictures };
    let all = index::all_folders(c)?;
    let apart = if level == Level::Personal { "not shared" } else { "for the family" };
    for n in 0.. {
        let name = match n {
            0 => name.to_string(),
            1 => format!("{name} ({apart})"),
            _ => format!("{name} ({apart} {n})"),
        };
        let to = base.join(&name);
        let was = all.iter().find(|f| f.path == to).cloned();
        if was.as_ref().is_none_or(|f| f.level == level) && e.whose(&to).is_none() {
            return Ok((to, name, was));
        }
    }
    unreachable!()
}
/// "Pictures › From Maria's iPhone"
fn shown_place(e: &Inner, to: &Path, name: &str) -> String {
    if to.starts_with(&e.places().pictures) { format!("Pictures › {name}") } else { format!("your own folder › {name}") }
}

/// Copy from a phone or unpack an export, and watch the result. It is watched
/// before the first file arrives, so that it never counts as part of a folder
/// around it, and looked at once it is complete.
fn import(e: &Arc<Inner>, c: &Connection, f: Finding, level: Level, auto: bool) -> Result<String> {
    let google = f.kind == "google";
    let (name, word) = if google { (takeout::FOLDER.to_string(), "Unpacking the Google Photos export") } else { (crate::phone::folder_name(f.name.trim_start_matches("Photos on ")), "Copying photos from the phone") };
    let (to, name, was) = import_place(e, c, &name, level)?;
    let from: Vec<PathBuf> = f.path.lines().map(PathBuf::from).collect();
    if e.is_busy(&to) || from.iter().any(|p| e.is_busy(p)) {
        bail!("That is being copied already.");
    }
    std::fs::create_dir_all(&to)?;
    e.progress(|l| {
        l.importing = Some(word.into());
        l.looked = 0;
        l.busy.insert(to.clone());
        l.busy.extend(from.iter().cloned());
    });
    let shown = shown_place(e, &to, &name);
    let fresh = was.as_ref().is_none_or(|w| w.stopped);
    let id = match was {
        Some(w) if !w.stopped => w.id,
        w => match watch(e, c, &to, &name, level, &f.kind, auto, w.map(|w| w.id)) {
            Ok(id) => id,
            Err(x) => {
                e.progress(|l| {
                    l.importing = None;
                    l.busy.retain(|p| *p != to && !from.contains(p));
                });
                return Err(x);
            }
        },
    };
    e.changed();
    on_thread(e, move |e, c| {
        let r = if google { takeout::unpack(e, &from, &to) } else { crate::phone::copy(e, &f.path, &to) };
        if google {
            // done with these, or given up on them; newer ones are offered again
            let k = if r.is_ok() { "google_done" } else { "google_failed" };
            let mut v: Vec<String> = index::get(c, k)?.unwrap_or_default();
            v.extend(from.iter().map(|p| p.to_string_lossy().into_owned()));
            index::put(c, k, &v)?;
        }
        e.progress(|l| {
            l.importing = None;
            l.busy.retain(|p| *p != to && !from.contains(p));
        });
        let empty = !walkdir::WalkDir::new(&to).into_iter().flatten().any(|x| x.file_type().is_file());
        if r.is_err() && fresh && empty {
            c.execute("DELETE FROM folders WHERE id=?1 AND phase=0", [&id])?;
        } else {
            e.scan_later(&id, 0);
        }
        e.changed();
        r.map(|_| ())
    });
    Ok(shown)
}

fn call(e: &Arc<Inner>, what: &str, a: Value) -> Result<Value> {
    match what {
        // slow or networked things do not hold the door open for others
        "join" => return join(e, s(&a, "link")?),
        // is there a phone, and are its photos coming in by iCloud?
        "phone" => return Ok(phone_state(e)),
        "tell" => return tell(e, a["words"].as_str().unwrap_or("")),
        "suggest" => return Ok(json!(discover::suggest(e, Path::new(s(&a, "path")?)))),
        "find" => {
            if !e.live.lock().unwrap().finding {
                e.progress(|l| {
                    l.finding = true;
                    l.looked = 0;
                });
                on_thread(e, |e, c| find(e, c, false));
            }
            return Ok(Value::Null);
        }
        _ => {}
    }
    let mut g = e.db.lock().unwrap();
    let c = &mut *g;
    Ok(match what {
        "status" => status(e, c)?,
        "findings" => {
            index::put(c, "findings_new", &false)?;
            json!(index::get::<Vec<Finding>>(c, "findings")?.unwrap_or_default())
        }
        "answer" => {
            // [{path, choice: family | personal | no}]
            // with two people here, one searched and the other may be given a part
            let v: Vec<Finding> = match serde_json::from_value(a["findings"].clone()) {
                Ok(v) => v,
                Err(_) => index::get(c, "findings")?.unwrap_or_default(),
            };
            let ask: Option<bool> = a["ask_first"].as_bool();
            if let Some(x) = ask {
                index::put(c, "ask_first", &x)?;
            }
            let auto = !index::get::<bool>(c, "ask_first")?.unwrap_or(true);
            let mut imports = vec![];
            for x in a["answers"].as_array().into_iter().flatten() {
                let Some(f) = v.iter().find(|f| x["path"] == json!(f.path)) else { continue };
                match x["choice"].as_str() {
                    Some("no") => {
                        for p in f.path.lines() {
                            c.execute("INSERT OR IGNORE INTO declined VALUES(?1)", [p])?;
                        }
                    }
                    Some(l @ ("family" | "personal")) => {
                        let level = Level::parse(l);
                        if f.kind == "google" || f.kind == "phone" {
                            imports.push((f.clone(), level));
                        } else {
                            let id = add_folder(e, c, Path::new(&f.path), Some(&f.name), level, &f.kind, auto)?;
                            // the smallest is looked through first
                            index::put(c, &format!("size-{id}"), &f.count)?;
                        }
                    }
                    _ => {}
                }
            }
            index::put(c, "findings", &Vec::<Finding>::new())?;
            index::put(c, "started", &true)?;
            for (f, l) in imports {
                import(e, c, f, l, auto)?;
            }
            Value::Null
        }
        "usual_places" => {
            let w: Vec<PathBuf> = index::folders(c)?.into_iter().map(|f| f.path).collect();
            let p = e.places();
            let mut v: Vec<Value> = p.usual().iter().filter(|x| x.1.is_dir() && !w.contains(x.1) && e.whose(x.1).is_none()).map(|x| json!({"name": x.0, "path": x.1})).collect();
            if let Some(i) = p.icloud().filter(|i| !w.contains(i) && e.whose(i).is_none()) {
                v.insert(0, json!({"name": "iPhone photos (iCloud)", "path": i, "kind": "icloud"}));
            }
            json!(v)
        }
        "copy_phone" => {
            let f: Finding = serde_json::from_value(a["phone"].clone())?;
            index::put(c, "started", &true)?;
            json!(import(e, c, f, Level::parse(s(&a, "level")?), false)?)
        }
        "stop_sending" => {
            let id = s(&a, "id")?;
            let n = send::stop(c, id)?;
            yes_reset(c, id)?;
            e.changed();
            json!(n)
        }
        "relocate" => relocate(e, c, s(&a, "id")?, Path::new(s(&a, "path")?))?,
        "google_set" => {
            // Google sends copies for a year; then it has to be asked again
            index::put(c, "google_set", &now())?;
            index::put(c, "started", &true)?; // or the download would never be looked for
            Value::Null
        }
        "set_large" => {
            index::put(c, "large", &a["on"].as_bool().unwrap_or(false))?;
            Value::Null
        }
        "add_folder" => {
            let p = PathBuf::from(s(&a, "path")?);
            let auto = !index::get::<bool>(c, "ask_first")?.unwrap_or(true) && !a["by_hand"].as_bool().unwrap_or(false);
            let icloud = e.places().icloud().is_some_and(|i| i == p);
            let id = add_folder(e, c, &p, icloud.then_some("iPhone photos (iCloud)"), Level::parse(s(&a, "level")?), if icloud { "icloud" } else { "plain" }, auto)?;
            index::put(c, &format!("size-{id}"), &0u64)?;
            json!(id)
        }
        "check_folder" => match discover::refuse(&e.places(), Path::new(s(&a, "path")?)) {
            Some(w) => bail!("{w}"),
            None => Value::Null,
        },
        "started" => {
            index::put(c, "started", &true)?;
            index::put(c, "met", &true)?;
            Value::Null
        }
        "report" => report(e, c, s(&a, "id")?)?,
        "accept" => {
            // a yes is for what was shown: when, how many, and for a few items which
            let (id, as_of, expect) = (s(&a, "id")?, i(&a, "as_of")?, a["expect"].as_u64().ok_or_else(|| anyhow!("Something is missing (expect)."))?);
            let only: Option<Vec<i64>> = match &a["only"] {
                Value::Null => None,
                v => Some(v.as_array().and_then(|v| v.iter().map(Value::as_i64).collect()).ok_or_else(|| anyhow!("Something is missing (only)."))?),
            };
            let f = index::folder(c, id)?;
            // a few items are shown one by one; of many, those with telling names are asked about first
            if only.is_none() && !a["asked"].as_bool().unwrap_or(false) && !doubtful(&f, &entries(c, id)?).is_empty() {
                return Ok(json!({"ask": true}));
            }
            let r = match send::accept(c, id, as_of, false, Some(expect), only.as_deref()) {
                Ok(r) => r,
                Err(x) => {
                    if x.is::<send::Stale>() {
                        // so that whatever is drawn next counts what is there now
                        e.changed();
                    }
                    return Err(x);
                }
            };
            if f.phase == phase::WATCHING && r.added > 0 {
                // a yes to everything new, given by hand: one more in a row
                let t = now();
                let mut y = yes_of(c, id)?;
                if t - y["last"].as_i64().unwrap_or(0) >= e.tune.earn_gap {
                    y["n"] = json!(y["n"].as_u64().unwrap_or(0) + 1);
                    y["last"] = json!(t);
                }
                if y["n"].as_u64().unwrap_or(0) >= e.tune.earn && y["state"] == "" && may_be_offered(e, &f) {
                    y["state"] = json!("open");
                }
                index::put(c, &format!("yes-{id}"), &y)?;
            }
            e.changed();
            e.ring();
            json!({"n": r.n, "added": r.added})
        }
        "few" => few(e, c, s(&a, "id")?, &a["keep"])?,
        "auto_answer" => {
            let id = s(&a, "id")?;
            let f = index::folder(c, id)?;
            let waits = e.counts(c)?.get(id).is_some_and(|x| x.add > x.queued);
            if yes_of(c, id)?["state"] != "open" || f.phase != phase::WATCHING || !f.connected || f.auto || waits {
                bail!("That offer is no longer open.");
            }
            yes_close(c, id)?;
            if a["yes"].as_bool().unwrap_or(false) {
                c.execute("UPDATE folders SET auto=1,dirty=1 WHERE id=?1", [id])?;
            }
            e.changed();
            e.ring();
            Value::Null
        }
        "offer_seen" => {
            let id = s(&a, "id")?;
            let mut y = yes_of(c, id)?;
            if y["state"] == "open" && y["seen"].as_i64().unwrap_or(0) == 0 {
                y["seen"] = json!(now());
                index::put(c, &format!("yes-{id}"), &y)?;
            }
            Value::Null
        }
        "phone_answer" => {
            index::put(c, "phone_asked", &true)?;
            e.changed();
            Value::Null
        }
        "icloud_wanted" => {
            if a["on"].as_bool().unwrap_or(false) {
                index::put(c, "icloud_wanted", &now())?;
                // some set up the phone before anything else: that is a start too,
                // and without it nobody would look for the photos they wait for
                index::put(c, "started", &true)?;
            } else {
                index::unset(c, "icloud_wanted")?;
            }
            Value::Null
        }
        "not_now" => {
            // not mentioned again for a week, and not at all by a notice made already
            c.execute("DELETE FROM notices WHERE shown IS NULL AND kind LIKE 'waiting-%'", [])?;
            if let Some(w) = waiting::waits(c)? {
                let mut r: Value = index::get(c, "reminded")?.unwrap_or(json!({"since": w.oldest(), "stage": 0}));
                r["at"] = json!(now());
                index::put(c, "reminded", &r)?;
            }
            Value::Null
        }
        "inside" => {
            let id = s(&a, "id")?;
            let sub = s(&a, "sub")?;
            let mut x = views::inside(&entries(c, id)?, sub, a["view"].as_str(), true);
            let f = index::folder(c, id)?;
            x["name"] = json!(f.name);
            x["alone"] = if sub == "." { json!(null) } else { json!(alone_of(&index::alone(c, id)?, &f.name, sub, None)) };
            x
        }
        "group" => {
            let (id, q) = (s(&a, "id")?, sel(&a)?);
            let mut x = views::page(&entries(c, id)?, &q, a["title"].as_str().unwrap_or(""), a["upto"].as_u64().unwrap_or(24) as usize);
            if let Some(d) = sel_dir(&q) {
                x["dir"] = json!(d);
                x["alone"] = json!(alone_of(&index::alone(c, id)?, &index::folder(c, id)?.name, &d, None));
            }
            x
        }
        // a folder (`dir`, "" for all of it) or a file to be looked over by the organiser alone, or no longer
        "alone" => {
            let (id, on) = (s(&a, "id")?, a["on"].as_bool().unwrap_or(true));
            let f = index::folder(c, id)?;
            let (rel, hash): (String, Option<String>) = match a["file"].as_i64() {
                Some(x) => c
                    .query_row("SELECT rel,hash FROM files WHERE id=?1 AND folder=?2", params![x, id], |r| Ok((r.get(0)?, r.get(1)?)))
                    .optional()?
                    .ok_or_else(|| anyhow!("That file is no longer there."))?,
                None => (s(&a, "dir")?.into(), None),
            };
            let seen = by_claude(c, id)?;
            let one = Alone { marks: [alone::mark(&rel)].into(), hashes: hash.into_iter().collect() };
            let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            if on {
                index::put_alone(&tx, id, &one)?;
            } else {
                // moved since it was chosen: what it was called before counts no longer
                let mut v: Vec<String> = one.marks.iter().chain(&one.hashes).cloned().collect();
                for h in &one.hashes {
                    v.extend(tx.prepare("SELECT path FROM own WHERE folder=?1 AND hash=?2")?.query_map([id, h], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?.iter().map(|p| alone::mark(p)));
                }
                for v in v {
                    tx.execute("DELETE FROM alone WHERE folder=?1 AND v=?2", params![id, v])?;
                }
            }
            tx.execute("UPDATE folders SET dirty=1 WHERE id=?1", [id])?;
            tx.commit()?;
            e.changed();
            e.ring();
            on_thread(e, |e, c| {
                if let Some(net) = e.net() {
                    // when it cannot be reached now, the sender tells it later
                    let _ = crate::send::tell_folders(e, &net, c);
                }
                Ok(())
            });
            let name = if rel.is_empty() { f.name } else { rel.rsplit('/').next().unwrap_or(&rel).to_string() };
            let org = index::get::<String>(c, "organiser")?.unwrap_or_else(|| "the organiser".into());
            json!(if on { format!("From now on only {org} looks over {name}, never Claude.{}", if seen { " What Claude has seen already cannot be taken back." } else { "" }) } else { format!("Claude may help to look over {name} again.") })
        }
        "item" => {
            let id = i(&a, "file")?;
            let f: String = c.query_row("SELECT folder FROM files WHERE id=?1", [id], |r| r.get(0)).optional()?.ok_or_else(|| anyhow!("That file is no longer there."))?;
            let v = entries(c, &f)?;
            let x = v.iter().find(|x| x.id == id).ok_or_else(|| anyhow!("That file is no longer there."))?;
            let mut o = views::item(x);
            o["folder"] = json!(index::folder(c, &f)?.name);
            o
        }
        "hold" | "put_back" => {
            let id = s(&a, "id")?;
            let v = entries(c, id)?;
            let u = if let Some(f) = a["file"].as_i64() {
                if what == "hold" { send::hold_files(c, id, &[f])? } else { send::put_back(c, id, &[f], &[])? }
            } else {
                let q = sel(&a)?;
                let ids: Vec<i64> = views::select(&v, &q).iter().map(|x| x.id).collect();
                match (what, sel_dir(&q)) {
                    ("hold", Some(d)) => send::hold_dir(c, id, &d)?,
                    ("hold", None) => send::hold_files(c, id, &ids)?,
                    (_, d) => {
                        // a held folder that lies wholly inside comes back as a folder
                        let dirs: Vec<String> = match d {
                            Some(d) => index::held_dirs(c, id)?.into_iter().filter(|h| index::dir_is_held(std::slice::from_ref(&d), h)).collect(),
                            None => vec![],
                        };
                        send::put_back(c, id, &ids, &dirs)?
                    }
                }
            };
            let text = u.text.clone();
            e.progress(|l| l.undo = Some(u));
            if what == "hold" {
                yes_reset(c, id)?;
            }
            // in a folder that adds by itself, putting back is the yes
            if what == "put_back" && index::folder(c, id)?.auto {
                send::accept(c, id, i64::MAX, true, None, None)?;
            }
            e.changed();
            e.ring();
            json!(text)
        }
        // those with telling names, held back together: a folder for good, with what comes into it
        "hold_doubtful" => {
            let id = s(&a, "id")?;
            let f = index::folder(c, id)?;
            let before = entries(c, id)?;
            for (dir, name, ids) in doubtful(&f, &before) {
                if dir { send::hold_dir(c, id, &name)? } else { send::hold_files(c, id, &ids)? };
            }
            yes_reset(c, id)?;
            e.changed();
            e.ring();
            let left = entries(c, id)?.iter().filter(|x| x.tick == Tick::Go).count();
            json!(before.iter().filter(|x| x.tick == Tick::Go).count() - left)
        }
        "undo" => {
            let u = e.live.lock().unwrap().undo.take();
            if let Some(u) = u {
                send::undo(c, &u)?;
                e.changed();
            }
            Value::Null
        }
        "rules" => {
            let f = index::folder(c, s(&a, "id")?)?;
            let mut v: Vec<Value> = c
                .prepare("SELECT reason,layer,COUNT(*) FROM files WHERE folder=?1 AND state=0 AND gone IS NULL GROUP BY 1,2 ORDER BY 2 DESC,3 DESC")?
                .query_map([&f.id], |r| Ok(json!({"reason": r.get::<_, String>(0)?, "layer": r.get::<_, String>(1)?, "n": r.get::<_, i64>(2)?})))?
                .collect::<Result<_, _>>()?;
            use reliquary_common::rules::{SCREENSHOTS, SMALL};
            for (r, key, on) in [(SMALL, "small", f.sw.small), (SCREENSHOTS, "screens", f.sw.screenshots)] {
                let n = v.iter().find(|x| x["reason"] == json!(r)).map(|x| x["n"].clone()).unwrap_or(json!(0));
                v.retain(|x| x["reason"] != json!(r));
                v.insert(0, json!({"reason": r, "layer": "person", "n": n, "switch": key, "on": on}));
            }
            json!({"name": f.name, "list": v})
        }
        "set_switch" => {
            let id = s(&a, "id")?;
            let col = match s(&a, "switch")? {
                "small" => "small",
                "screens" => "screens",
                _ => bail!("No such switch."),
            };
            c.execute(&format!("UPDATE folders SET {col}=?2,dirty=1 WHERE id=?1"), params![id, a["on"].as_bool().unwrap_or(true)])?;
            e.scan_later(id, 0);
            e.changed();
            Value::Null
        }
        "set_auto" => {
            let (id, on) = (s(&a, "id")?, a["on"].as_bool().unwrap_or(false));
            c.execute("UPDATE folders SET auto=?2,dirty=1 WHERE id=?1", params![id, on])?;
            // chosen by hand: there is nothing left to offer
            yes_close(c, id)?;
            e.changed();
            Value::Null
        }
        "open_up" => {
            let id = s(&a, "id")?;
            c.execute("UPDATE folders SET level='family',dirty=1 WHERE id=?1", [id])?;
            e.scan_later(id, 0);
            e.changed();
            e.ring();
            Value::Null
        }
        "ask_personal" => {
            let id = s(&a, "id")?;
            if index::folder(c, id)?.phase < phase::WATCHING {
                // nothing has been shared yet, so there is nobody to ask
                c.execute("UPDATE folders SET level='personal' WHERE id=?1", [id])?;
                e.scan_later(id, 0);
            } else {
                c.execute("UPDATE folders SET asked_personal=1 WHERE id=?1", [id])?;
                c.execute("INSERT INTO outbox(kind,body) VALUES('request',?1)", [serde_json::to_string(&NewRequest::Personal { folder: id.into() })?])?;
            }
            e.changed();
            e.ring();
            Value::Null
        }
        "stop" => {
            let f = index::folder(c, s(&a, "id")?)?;
            let tx = c.transaction()?;
            tx.execute("DELETE FROM files WHERE folder=?1", [&f.id])?;
            tx.execute("DELETE FROM vanished WHERE folder=?1", [&f.id])?;
            if f.phase == phase::WATCHING {
                tx.execute("UPDATE folders SET stopped=1,dirty=1 WHERE id=?1", [&f.id])?;
            } else {
                // Never agreed to, so the archive has nothing to hear of. It is
                // remembered all the same: a folder around it, added now or
                // later, by anyone here, would take it in after all.
                tx.execute("UPDATE folders SET stopped=1 WHERE id=?1", [&f.id])?;
            }
            // not offered again by the next search
            tx.execute("INSERT OR IGNORE INTO declined VALUES(?1)", [f.path.to_string_lossy()])?;
            for k in ["batch", "yes", "ready", "size"] {
                index::unset(&tx, &format!("{k}-{}", f.id))?;
            }
            tx.execute("DELETE FROM notices WHERE shown IS NULL AND kind IN (?1,?2)", [format!("waiting-{}", f.id), format!("finished-{}", f.id)])?;
            tx.commit()?;
            e.changed();
            e.ring();
            Value::Null
        }
        "pause" => {
            use chrono::{Duration as D, Local, TimeZone};
            let until = if a["until"] == json!("tomorrow") {
                let d = (Local::now() + D::days(1)).date_naive().and_hms_opt(6, 0, 0).unwrap();
                Local.from_local_datetime(&d).earliest().map(|d| d.timestamp()).unwrap_or(now() + DAY)
            } else {
                now() + 3600
            };
            index::put(c, "paused_until", &until)?;
            index::put(c, "paused_word", &if a["until"] == json!("tomorrow") { "until tomorrow" } else { "for an hour" })?;
            e.progress(|l| l.paused_until = until);
            e.changed();
            Value::Null
        }
        "resume" => {
            index::unset(c, "paused_until")?;
            e.progress(|l| l.paused_until = 0);
            e.changed();
            e.ring();
            Value::Null
        }
        "vanished_ok" => {
            c.execute("UPDATE vanished SET done=1 WHERE folder=?1 AND dir=?2", params![s(&a, "folder")?, s(&a, "dir")?])?;
            e.changed();
            Value::Null
        }
        "forget_trouble" => {
            e.progress(|l| l.trouble_text = None);
            e.changed();
            Value::Null
        }
        "seen_done" => {
            // only what the person has had in front of them, and its notices
            let upto = i(&a, "upto")?;
            let done: Vec<Value> = index::get(c, "done")?.unwrap_or_default();
            let (seen, rest): (Vec<Value>, Vec<Value>) = done.into_iter().partition(|d| d["at"].as_i64().unwrap_or(0) <= upto);
            for d in &seen {
                c.execute("DELETE FROM notices WHERE shown IS NULL AND kind=?1", [format!("finished-{}", d["folder"].as_str().unwrap_or(""))])?;
            }
            if !seen.is_empty() {
                index::put(c, "done", &rest)?;
                e.changed();
            }
            Value::Null
        }
        "back_home" => getback::home(c)?,
        "back_search" => getback::search(c, s(&a, "q")?)?,
        "back_missing" => json!(getback::missing(c)?),
        "back_folder" => getback::folder(c, s(&a, "id")?)?,
        "back_inside" => getback::inside(c, s(&a, "id")?, s(&a, "sub")?, a["view"].as_str())?,
        "back_group" => getback::page(c, s(&a, "id")?, &sel(&a)?, a["title"].as_str().unwrap_or(""), a["upto"].as_u64().unwrap_or(24) as usize)?,
        "back_item" => getback::item(c, i(&a, "sid")?)?,
        "back_plan" => getback::plan(e, c, &serde_json::from_value::<Vec<getback::Pick>>(a["picks"].clone())?)?,
        "back_start" => json!(getback::start(e, c, &serde_json::from_value::<Vec<getback::Pick>>(a["picks"].clone())?, a["orig"].as_bool().unwrap_or(false))?),
        "ask_remove" => {
            // one item, a group of a folder, or the whole of it
            let ids = match a["sid"].as_i64() {
                Some(sid) => vec![getback::own(c, sid)?.sid],
                None => getback::chosen(c, s(&a, "id")?, &serde_json::from_value(a["sel"].clone()).unwrap_or_default())?,
            };
            if ids.is_empty() {
                bail!("There is nothing here to remove.");
            }
            // wanting something out again is not a yes to everything
            match a["sid"].as_i64() {
                Some(sid) => yes_reset(c, &getback::own(c, sid)?.folder)?,
                None => yes_reset(c, s(&a, "id")?)?,
            }
            let tx = c.transaction()?;
            for sid in &ids {
                tx.execute("INSERT OR IGNORE INTO asked_here VALUES(?1)", [sid])?;
            }
            for q in removals(&ids) {
                tx.execute("INSERT INTO outbox(kind,body) VALUES('request',?1)", [serde_json::to_string(&q)?])?;
            }
            tx.commit()?;
            e.ring();
            json!(ids.len())
        }
        "new_computer" => getback::new_computer(e, c)?,
        "put_all_back" => json!(getback::put_all_back(e, c)?),
        "open" => {
            let p = if let Some(f) = a["file"].as_i64() {
                let (d, r): (String, String) = c.query_row("SELECT d.path,f.rel FROM files f JOIN folders d ON d.id=f.folder WHERE f.id=?1", [f], |r| Ok((r.get(0)?, r.get(1)?)))?;
                PathBuf::from(d).join(r)
            } else if let Some(id) = a["folder"].as_str() {
                index::folder(c, id)?.path
            } else if let Some(p) = a["found"].as_str() {
                // only what the search itself has found
                let v: Vec<Finding> = index::get(c, "findings")?.unwrap_or_default();
                v.into_iter().find(|f| f.path == p && !matches!(f.kind.as_str(), "google" | "phone")).map(|f| PathBuf::from(f.path)).ok_or_else(|| anyhow!("Nothing to open."))?
            } else {
                // only the place where things were just put
                PathBuf::from(index::get::<Value>(c, "got")?.and_then(|g| g["open"].as_str().map(String::from)).ok_or_else(|| anyhow!("Nothing to open."))?)
            };
            json!(p)
        }
        _ => bail!("I do not know \"{what}\"."),
    })
}

/// The server takes only so many at once. More than that are several requests.
fn removals(ids: &[i64]) -> Vec<NewRequest> {
    ids.chunks(reliquary_common::api::MAX_REMOVE).map(|v| NewRequest::Remove { ids: v.to_vec() }).collect()
}

fn join(e: &Arc<Inner>, link: &str) -> Result<Value> {
    let (url, code) = net::parse_invite(link).ok_or_else(|| anyhow!("That does not look like an invitation. Paste the link from your message, or type the address and then the four words."))?;
    let (id, j) = net::join(&url, &code)?;
    save_identity(&e.dir, &id)?;
    let c = e.db.lock().unwrap();
    index::put(&c, "person", &j.person)?;
    index::put(&c, "organiser", &j.organiser)?;
    index::put(&c, "contact", &j.contact)?;
    index::put(&c, "waiting", &j.waiting)?;
    index::unset(&c, "disconnected")?;
    // a different computer as far as the server knows: tell it about the folders again
    c.execute("UPDATE folders SET dirty=1", [])?;
    c.execute("UPDATE files SET state=7 WHERE state=8 AND gone IS NULL", [])?;
    index::unset(&c, "mine_rev")?;
    drop(c);
    e.progress(|l| {
        l.net = Some(Net::new(id));
        l.waiting = j.waiting;
        l.disconnected = false;
        l.checkin_at = 0;
    });
    e.changed();
    e.ring();
    Ok(json!({"person": j.person, "waiting": j.waiting}))
}

/// What is known about phones right now: iCloud's folder if it holds
/// something, and whatever is plugged in.
fn phone_state(e: &Inner) -> Value {
    let watched: Vec<PathBuf> = index::folders(&e.db.lock().unwrap()).unwrap_or_default().into_iter().map(|f| f.path).collect();
    let icloud = e.places().icloud().filter(|p| walkdir::WalkDir::new(p).max_depth(4).into_iter().flatten().any(|x| x.file_type().is_file() && reliquary_common::kinds::Kind::of(&x.file_name().to_string_lossy()).is_visual()));
    json!({
        "windows": cfg!(windows),
        "icloud": icloud.as_ref().map(|p| p.to_string_lossy().into_owned()),
        "icloud_watched": icloud.is_some_and(|p| watched.contains(&p)),
        "phones": crate::phone::find(&[]).into_iter().filter(|f| !e.is_busy(Path::new(&f.path))).map(|f| phone_offer(e, f)).collect::<Vec<_>>(),
    })
}

fn phone_offer(e: &Inner, f: Finding) -> Value {
    let n = f.name.trim_start_matches("Photos on ").to_string();
    let folder = crate::phone::folder_name(&n);
    let c = e.db.lock().unwrap();
    // for either choice: where it goes, and whether that folder adds without asking
    let to = |l| import_place(e, &c, &folder, l).map(|(p, name, was)| json!({"into": shown_place(e, &p, &name), "auto": was.is_some_and(|w| !w.stopped && w.auto)})).unwrap_or_default();
    json!({"name": n, "phone": f, "family": to(Level::Family), "personal": to(Level::Personal)})
}

/// Ask the organiser for help. The report says how the app is doing and names
/// folders, never files.
fn tell(e: &Inner, words: &str) -> Result<Value> {
    use std::fmt::Write as _;
    let st = status(e, &e.db.lock().unwrap())?;
    let mut r = format!("Version {} on {}. {}\n", reliquary_common::VERSION, platform::os_name(), st["tray"]["text"].as_str().unwrap_or(""));
    for b in st["banners"].as_array().into_iter().flatten() {
        let _ = writeln!(r, "Shown to them: {}", b["title"].as_str().unwrap_or(""));
    }
    for f in st["folders"].as_array().into_iter().flatten() {
        let n = |k: &str| f[k].as_u64().unwrap_or(0);
        let _ = writeln!(
            r, "Folder \"{}\": {} safe, {} waiting for their OK, {} held back, {} skipped, {} unreadable, {} still in the cloud{}{}",
            f["name"].as_str().unwrap_or(""), n("already"), n("pending"), n("held"), n("skipped"), n("unreadable"), n("cloud"),
            if f["connected"] == true { "" } else { ", cannot be found" }, if f["auto"] == true { ", adds without asking" } else { "" }
        );
    }
    let (net, troubles) = {
        let l = e.live.lock().unwrap();
        (l.net.clone(), l.troubles.clone())
    };
    let _ = writeln!(r, "Free space: {}", reliquary_common::human_size(platform::free_space(&e.dir)));
    for (at, kind, n) in troubles {
        let _ = writeln!(r, "Trouble: {kind}, {n} time(s), last at {}", chrono::DateTime::from_timestamp(at, 0).unwrap_or_default().format("%Y-%m-%d %H:%M UTC"));
    }
    net.ok_or_else(|| anyhow!("This computer is not connected to the family archive."))?.help(&reliquary_common::api::Help { words: words.into(), report: r })?;
    Ok(Value::Null)
}

/// A watched folder has been moved or renamed, and the person says where it
/// is now. Everything known about its files stays as it is.
fn relocate(e: &Inner, c: &mut Connection, id: &str, to: &Path) -> Result<Value> {
    let f = index::folder(c, id)?;
    if let Some(why) = discover::refuse(&e.places(), to) {
        bail!("{why}");
    }
    if let Some(o) = index::folders(c)?.into_iter().find(|o| o.id != f.id && (to.starts_with(&o.path) || o.path.starts_with(to))) {
        bail!("That folder has been added already, as \"{}\".", o.name);
    }
    if let Some(o) = e.others().into_iter().find(|o| !o.stopped && (to.starts_with(&o.path) || o.path.starts_with(to))) {
        bail!("{}'s things are in that folder. A folder belongs to one of you.", o.person);
    }
    let known: Vec<(String, i64)> = c.prepare("SELECT rel,size FROM files WHERE folder=?1 AND state>=5 ORDER BY id LIMIT 300")?.query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
    let same = known.iter().filter(|(rel, size)| platform::join_rel(to, rel).metadata().is_ok_and(|m| m.len() as i64 == *size)).count();
    if !known.is_empty() && same == 0 {
        bail!("That folder does not hold the files of \"{}\". Nothing was changed.", f.name);
    }
    let base = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let name = if f.name == base(&f.path) { base(to) } else { f.name };
    c.execute("UPDATE folders SET path=?2,name=?3,dev=?4,connected=1,dirty=1 WHERE id=?1", params![id, to.to_string_lossy(), name, platform::device(to)])?;
    e.scan_later(id, 0);
    e.changed();
    e.ring();
    Ok(json!(name))
}

fn by_claude(c: &Connection, id: &str) -> Result<bool> {
    Ok(index::get::<Vec<String>>(c, "claude")?.unwrap_or_default().iter().any(|f| f == id) && !index::alone(c, id)?.whole())
}

fn report(e: &Inner, c: &Connection, id: &str) -> Result<Value> {
    let f = index::folder(c, id)?;
    let n = e.counts(c)?.remove(id).unwrap_or_default();
    let es = entries(c, id)?;
    let mut subs: HashMap<&str, Vec<&Entry>> = HashMap::new();
    for x in &es {
        subs.entry(x.sub()).or_default().push(x);
    }
    let mut names: Vec<&str> = subs.keys().copied().collect();
    names.sort_by_key(|s| (*s == ".", s.to_lowercase()));
    let title = |s: &str| if s == "." { "Not in a folder of its own".to_string() } else { s.to_string() };
    let held_dirs = index::held_dirs(c, id)?;
    let (mut go, mut held) = (vec![], vec![]);
    for s in names {
        let v = &subs[s];
        let card = views::card(&title(s), json!({"sub": s}), v);
        if v.iter().any(|x| x.tick == Tick::Go) {
            go.push(card.clone());
        }
        let h: Vec<&&Entry> = v.iter().filter(|x| x.tick == Tick::Held).collect();
        if !h.is_empty() {
            let few: Vec<Value> = if h.len() <= 2 && !held_dirs.iter().any(|d| d == s) { h.iter().map(|x| views::item(x)).collect() } else { vec![] };
            held.push(json!({"title": title(s), "sub": s, "n": h.len(), "whole": held_dirs.iter().any(|d| d == s), "items": few}));
        }
    }
    let skipped: Vec<String> = c
        .prepare("SELECT reason FROM files WHERE folder=?1 AND state=0 AND gone IS NULL GROUP BY reason ORDER BY COUNT(*) DESC")?
        .query_map([id], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let often: Vec<String> = c
        .prepare("SELECT name FROM files WHERE folder=?1 AND state=3 AND reason=?2 AND gone IS NULL ORDER BY rel")?
        .query_map(params![id, crate::scan::OFTEN], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let unread: Vec<Value> = c
        .prepare("SELECT rel,reason FROM files WHERE folder=?1 AND state=1 AND gone IS NULL ORDER BY rel LIMIT 20")?
        .query_map([id], |r| Ok(json!({"name": r.get::<_, String>(0)?, "why": r.get::<_, Option<String>>(1)?})))?
        .collect::<Result<_, _>>()?;
    let by: Option<String> = c
        .query_row("SELECT by FROM files WHERE folder=?1 AND state=6 AND held=0 AND by IS NOT NULL AND by<>'you' GROUP BY by ORDER BY COUNT(*) DESC LIMIT 1", [id], |r| r.get(0))
        .optional()?;
    let secs = send::speed().map(|s| n.add_bytes / s.max(1));
    Ok(json!({
        "id": f.id, "name": f.name, "level": f.level, "claude": by_claude(c, &f.id)?, "alone": index::alone(c, &f.id)?.whole(), "phase": f.phase, "auto": f.auto, "already": n.already, "by": by, "add": n.add - n.queued, "queued": n.queued,
        "add_bytes": n.add_bytes, "secs": secs.unwrap_or(n.add_bytes / 1_250_000), "measured": secs.is_some(), "held": n.held, "skipped": n.skipped,
        "changed": es.iter().filter(|x| x.changed && x.tick == Tick::Go).count(), "often": often,
        "unreadable": n.unreadable, "cloud": n.cloud, "checking": n.checking.saturating_sub(often.len() as u64), "subs": go, "held_list": held, "skipped_why": skipped, "unread_list": unread, "as_of": now(),
        "ask": doubtful(&f, &es).iter().map(|d| json!({"dir": d.0, "name": d.1, "n": d.2.len()})).collect::<Vec<_>>(),
    }))
}

/// What would go, although its name suggests that its owner may not want that:
/// whole folders by their own name, other files one by one. For the whole
/// family anything personal is asked about; for the organiser alone, only what
/// is likely meant for nobody.
fn doubtful(f: &index::Folder, es: &[Entry]) -> Vec<(bool, String, Vec<i64>)> {
    let odd = |s: &str| if f.level == Level::Family { crate::meta::personal(s) } else { crate::meta::private(s) };
    let mut v: Vec<(bool, String, Vec<i64>)> = vec![];
    for x in es.iter().filter(|x| x.tick == Tick::Go && odd(&x.rel)) {
        let ends = x.rel.match_indices('/').map(|(i, _)| &x.rel[..i]);
        let (dir, name) = match ends.into_iter().find(|d| odd(d)) {
            Some(d) => (true, d),
            None => (false, x.rel.as_str()),
        };
        match v.iter_mut().find(|y| y.0 == dir && y.1 == name) {
            Some(y) => y.2.push(x.id),
            None => v.push((dir, name.to_string(), vec![x.id])),
        }
    }
    v.sort_by_key(|x| (!x.0, x.1.to_lowercase()));
    v
}

/// A few new items, to be shown themselves: those that wait, those the
/// archive already holds from someone else, and whatever of `keep` has been
/// held back on that screen, so that it stays where it was.
fn few(e: &Inner, c: &Connection, id: &str, keep: &Value) -> Result<Value> {
    let f = index::folder(c, id)?;
    let keep: Vec<i64> = keep.as_array().map(|v| v.iter().filter_map(Value::as_i64).collect()).unwrap_or_default();
    let rows: Vec<(i64, i64, bool, u64, Option<String>)> = c
        .prepare_cached("SELECT id,state,held>0,size,by FROM files WHERE folder=?1 AND gone IS NULL AND state IN (5,6)")?
        .query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, i64>(3)? as u64, r.get(4)?)))?
        .collect::<Result<_, _>>()?;
    let shown: Vec<&(i64, i64, bool, u64, Option<String>)> = rows.iter().filter(|r| !r.2 || (r.1 == 5 && keep.contains(&r.0))).collect();
    let new: Vec<_> = shown.iter().filter(|r| r.1 == 5 && !r.2).collect();
    let known = shown.iter().filter(|r| r.1 == 6).count();
    let too_many = f.phase != phase::WATCHING || f.auto || !shown.iter().any(|r| r.1 == 5) || shown.len() as u64 > FEW;
    let ids: Vec<i64> = shown.iter().map(|r| r.0).collect();
    let es = entries(c, id)?;
    let page = views::page(&es, &Sel { ids: Some(ids.clone()), ..Default::default() }, "", FEW as usize);
    let items: Vec<Value> = page["items"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|x| {
            let mut x = x.clone();
            let r = shown.iter().find(|r| x["id"] == json!(r.0));
            x["known"] = json!(r.is_some_and(|r| r.1 == 6));
            x["by"] = json!(r.and_then(|r| r.4.as_deref()).filter(|b| *b != "you"));
            x
        })
        .collect();
    let bytes: u64 = new.iter().map(|r| r.3).sum();
    let secs = send::speed().map(|s| bytes / s.max(1));
    Ok(json!({
        "id": f.id, "name": f.name, "level": f.level, "as_of": now(), "items": items, "grid": page["grid"], "n": new.len(), "known": known, "bytes": bytes,
        "secs": secs.unwrap_or(bytes / 1_250_000), "measured": secs.is_some(), "changed": es.iter().filter(|x| x.changed && x.tick == Tick::Go && ids.contains(&x.id)).count(),
        "checking": e.counts(c)?.get(id).map(|x| x.fresh).unwrap_or(0), "too_many": too_many,
    }))
}

pub(crate) fn looking_at(n: u64) -> String {
    if n == 1 { "Looking at 1 new item. The rest is safe.".into() } else { format!("Looking at {} new items. The rest is safe.", commas(n)) }
}

fn status(e: &Inner, c: &Connection) -> Result<Value> {
    let n = e.counts(c)?;
    let folders = index::folders(c)?;
    // What the disk and the index know is asked before `live` is taken:
    // nothing below may ask for it a second time.
    let (icloud, desktop_icon) = e.seen_files();
    let sizes = waiting::sizes(c)?;
    let size = |f: &index::Folder| sizes.get(&f.id).copied().unwrap_or(0);
    let phone_folder = index::all_folders(c)?.iter().any(|f| matches!(f.kind.as_str(), "icloud" | "phone" | "google"));
    let icloud_declined: bool = match &icloud {
        Some(p) => c.query_row("SELECT EXISTS(SELECT 1 FROM declined WHERE path=?1)", [p.to_string_lossy()], |r| r.get(0))?,
        None => false,
    };
    let l = e.live.lock().unwrap();
    let t = now();
    let org = index::get::<String>(c, "organiser")?.unwrap_or_else(|| "the family organiser".into());
    let state = if l.disconnected { "disconnected" } else if l.net.is_none() { "new" } else if l.waiting { "waiting" } else { "ok" };
    let paused = l.paused_until > t;
    let (mut safe_all, mut bytes_left) = (0u64, 0u64);
    let mut waiting_n = 0;
    let mut reports = 0;
    let mut sending = (0u64, 0u64);
    let mut lost_drive = None;
    let (mut cloud, mut fresh) = (0, 0);
    let getting: (i64, i64) = c.query_row("SELECT COALESCE(SUM(state<>0),0),COUNT(*) FROM getting", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
    // per folder, in the same order: how many wait, whether they are few, how many are on their way
    let mut each: Vec<(u64, bool, u64)> = vec![];
    let claude: Vec<String> = index::get(c, "claude")?.unwrap_or_default();
    let mut alone: Vec<String> = vec![];
    for f in &folders {
        if index::alone(c, &f.id)?.whole() {
            alone.push(f.id.clone());
        }
    }
    let fs: Vec<Value> = folders
        .iter()
        .map(|f| {
            let x = n.get(&f.id).cloned().unwrap_or_default();
            let batch: u64 = index::get::<Value>(c, &format!("batch-{}", f.id)).ok().flatten().and_then(|b| b["n"].as_u64()).unwrap_or(0).max(x.queued);
            let pending = x.add - x.queued;
            if f.phase == phase::REPORT {
                reports += 1;
            } else if f.phase == phase::WATCHING && !f.auto {
                waiting_n += pending;
            }
            let done = batch.saturating_sub(x.queued) + if x.queued > 0 { l.sent_now.min(x.queued) } else { 0 };
            if x.queued > 0 {
                sending.0 += done;
                sending.1 += batch;
            }
            if !f.connected {
                lost_drive.get_or_insert(f.name.clone());
            }
            cloud += x.cloud;
            // just put back, and about to be looked at
            let put = if getting.1 == 0 { l.put.iter().filter(|p| p.starts_with(&f.path)).count() as u64 } else { 0 };
            fresh += x.fresh + put;
            safe_all += x.already;
            bytes_left += x.queued_bytes;
            let look = l.scanning.as_ref().filter(|s| s.0 == f.id).map(|s| json!({"done": s.1, "total": s.2}));
            let asks = f.phase == phase::WATCHING && !f.auto;
            let few = asks && f.connected && (1..=FEW).contains(&pending) && pending + x.known <= FEW;
            let waiting_since: Option<i64> = if f.phase == phase::REPORT {
                index::get(c, &format!("ready-{}", f.id)).ok().flatten()
            } else {
                (asks && pending > 0).then_some(x.oldest)
            };
            each.push((pending, few, x.queued));
            json!({
                "few": few, "waiting_since": waiting_since,
                "id": f.id, "name": f.name, "path": f.path, "level": f.level, "claude": claude.contains(&f.id) && !alone.contains(&f.id), "alone": alone.contains(&f.id), "auto": f.auto, "phase": f.phase, "kind": f.kind, "connected": f.connected,
                "already": x.already, "gone": x.gone, "pending": pending, "held": x.held, "skipped": x.skipped, "unreadable": x.unreadable, "cloud": x.cloud, "checking": x.checking, "fresh": x.fresh + put,
                "sending": (x.queued > 0).then(|| json!({"done": done, "total": batch})), "looking": look, "asked_personal": f.asked_personal,
            })
        })
        .collect();
    let vanished: Vec<Value> = c
        .prepare_cached("SELECT v.folder,v.dir,v.n,f.name FROM vanished v JOIN folders f ON f.id=v.folder WHERE done=0 AND f.connected=1 ORDER BY v.at DESC LIMIT 3")?
        .query_map([], |r| {
            let d: String = r.get(1)?;
            Ok(json!({"folder": r.get::<_, String>(0)?, "dir": d, "n": r.get::<_, i64>(2)?, "name": d.rsplit('/').next().unwrap_or(&d), "in": r.get::<_, String>(3)?}))
        })?
        .collect::<Result<_, _>>()?;
    let long_off = l.offline_since.filter(|s| t - s >= e.tune.offline_quiet);
    let power_pause = e.tune.mind_power && (l.power.low_battery || l.power.metered);
    let word = |k: &str| index::get::<String>(c, k).ok().flatten().unwrap_or_default();
    let have_own: bool = c.query_row("SELECT EXISTS(SELECT 1 FROM own)", [], |r| r.get(0))?;
    let met = index::get::<bool>(c, "met")?.unwrap_or(false);
    let looking = l.scanning.is_some() || folders.iter().any(|f| f.phase == phase::LOOKING);

    let mut banners = vec![];
    let mut say = |k: &str, id: &str, title: String, text: String| banners.push(json!({"k": k, "id": id, "title": title, "text": text}));
    if l.disconnected {
        say("warn", "disconnected", "This computer is no longer connected to the family archive.".into(), format!("Everything that was safe stays safe. Ask {org} for a new invitation."));
    }
    if let Some(s) = long_off {
        say("warn", "offline", format!("Can't reach the family archive since {}.", weekday(s)), "Nothing is lost. It keeps trying, and there is nothing you need to do.".into());
    }
    if l.full {
        say("warn", "full", "The family archive is full.".into(), format!("{org} has been told. Nothing is lost, and nothing on this computer changes."));
    }
    if let Some(x) = &l.trouble_text {
        say("warn", "trouble", x.clone(), String::new());
    }
    if paused {
        say("note", "paused", format!("Paused {}.", word("paused_word")), String::new());
    } else if power_pause && sending.1 > 0 {
        if l.power.low_battery {
            say("note", "battery", "Paused to save the battery.".into(), "It carries on when the computer is plugged in.".into());
        } else {
            say("note", "metered", "Paused because this connection may cost money.".into(), "It carries on when you are back on an ordinary connection.".into());
        }
    }
    if cloud > 0 {
        say("note", "cloud", format!("{} {} not on this computer yet.", items(cloud), if cloud == 1 { "is" } else { "are" }), "They are still in iCloud or OneDrive. To keep them safe too, right-click the folder in File Explorer and choose \"Always keep on this device\".".into());
    }

    let many = |n: u64, one: &str, more: &str| if n == 1 { one.to_string() } else { more.replace("{}", &commas(n)) };
    let tray = if state == "disconnected" {
        ("warning", "This computer is no longer connected to the family archive.".to_string())
    } else if state == "waiting" {
        ("wait", format!("Waiting for {org} to confirm this computer."))
    } else if long_off.is_some() {
        ("warning", "Can't reach the family archive. Nothing is lost.".into())
    } else if l.full {
        ("warning", format!("The family archive is full. {org} has been told."))
    } else if getting.1 > 0 {
        ("moving", format!("Getting back {} of {}.", commas((getting.0 + 1).min(getting.1) as u64), commas(getting.1 as u64)))
    } else if let Some(d) = &lost_drive {
        ("warning", format!("{d} is not connected."))
    } else if paused {
        ("paused", format!("Paused {}.", word("paused_word")))
    } else if power_pause && sending.1 > 0 {
        ("paused", if l.power.low_battery { "Paused to save the battery." } else { "Paused on this connection." }.into())
    } else if sending.1 > 0 {
        ("moving", format!("Sending {} of {}.", commas((sending.0 + 1).min(sending.1)), commas(sending.1)))
    } else if waiting_n > 0 {
        ("wait", many(waiting_n, "1 new item is waiting for your OK.", "{} new items are waiting for your OK."))
    } else if reports > 0 {
        ("wait", many(reports, "A report is waiting for your OK.", "{} reports are waiting for your OK."))
    } else if looking {
        ("moving", "Looking through your folders.".into())
    } else if folders.is_empty() {
        ("calm", "No folder has been added yet.".into())
    } else if fresh > 0 {
        ("calm", looking_at(fresh))
    } else {
        // what was left out, held back or skipped is not meant, and the words say so
        ("calm", "Everything you added is safe.".into())
    };
    let auto = folders.iter().any(|f| f.auto);

    // everything that needs a yes, in the order to show it
    let mut todo: Vec<Value> = vec![];
    if state == "ok" {
        let here: Vec<(&index::Folder, &(u64, bool, u64))> = folders.iter().zip(&each).filter(|x| x.0.connected).collect();
        let mut ready: Vec<_> = here.iter().filter(|x| x.0.phase == phase::REPORT).collect();
        ready.sort_by_key(|x| size(x.0));
        todo.extend(ready.iter().map(|(f, x)| json!({"id": f.id, "screen": "report", "first": true, "n": x.0})));
        todo.extend(here.iter().filter(|(f, x)| f.phase == phase::WATCHING && !f.auto && x.0 > 0).map(|(f, x)| json!({"id": f.id, "screen": if x.1 { "few" } else { "report" }, "first": false, "n": x.0})));
        // a look that cannot end while the archive is out of reach is not waited for
        if !l.offline {
            let mut looks: Vec<_> = here.iter().filter(|x| x.0.phase == phase::LOOKING && !x.0.auto && !l.busy.contains(&x.0.path)).collect();
            looks.sort_by_key(|x| (l.scanning.as_ref().is_none_or(|s| s.0 != x.0.id), size(x.0)));
            todo.extend(looks.iter().map(|(f, x)| json!({"id": f.id, "screen": "scan", "first": true, "n": x.0})));
        }
    }
    // why something agreed to would not go right now
    let held_up = if l.disconnected {
        Some("disconnected")
    } else if l.waiting {
        Some("unconfirmed")
    } else if l.full {
        Some("full")
    } else if paused {
        Some("paused")
    } else if power_pause {
        Some(if l.power.low_battery { "battery" } else { "metered" })
    } else if l.offline {
        Some("offline")
    } else {
        None
    };
    // what the server confirmed and the person has not seen yet, newest first
    let done: Vec<Value> = index::get::<Vec<Value>>(c, "done")?
        .unwrap_or_default()
        .into_iter()
        .filter(|d| t - d["at"].as_i64().unwrap_or(0) < DONE_DAYS * DAY)
        .filter_map(|d| {
            let f = folders.iter().find(|f| d["folder"] == json!(f.id))?;
            Some(json!({"folder": f.id, "name": f.name, "level": f.level, "n": d["n"], "short": d["short"], "at": d["at"], "ids": d["ids"], "names": d["names"], "more_names": d["more_names"]}))
        })
        .collect();
    // the one offer to add without asking: only when nothing else is going on
    let mut offer = Value::Null;
    if state == "ok" && todo.is_empty() && lost_drive.is_none() && !l.full {
        for (f, _) in folders.iter().zip(&each).filter(|(f, x)| f.phase == phase::WATCHING && f.connected && !f.auto && x.0 == 0 && x.2 == 0) {
            let y = yes_of(c, &f.id)?;
            let seen = y["seen"].as_i64().unwrap_or(0);
            if y["state"] == "open" && (seen == 0 || t - seen < OFFER_DAYS * DAY) {
                offer = json!({"id": f.id, "name": f.name, "level": f.level, "times": y["n"]});
                break;
            }
        }
    }
    let started = index::get::<bool>(c, "started")?.unwrap_or(false);
    let found = if index::get::<bool>(c, "findings_new")?.unwrap_or(false) { index::get::<Vec<Finding>>(c, "findings")?.map(|v| v.len()).unwrap_or(0) } else { 0 };
    // The phone is the next step once the computer's own folders are in hand
    // and nothing else wants attention. It claims nothing about safety, so
    // sending and a pause do not hold it back.
    let phone_next = state == "ok"
        && started
        && folders.iter().any(|f| f.phase == phase::WATCHING)
        && reports == 0
        && waiting_n == 0
        && !folders.iter().any(|f| f.phase == phase::LOOKING)
        && getting.1 == 0
        && !l.finding
        && l.importing.is_none()
        && !l.full
        && long_off.is_none()
        && lost_drive.is_none()
        && vanished.is_empty()
        && found == 0
        && l.trouble_text.is_none()
        && !phone_folder
        && index::get::<i64>(c, "google_set")?.is_none()
        && !icloud_declined
        && !index::get::<bool>(c, "phone_asked")?.unwrap_or(false)
        && offer.is_null();
    Ok(json!({
        "todo": todo, "held_up": held_up, "done": done, "offer": offer, "phone_next": phone_next, "contact": word("contact"), "desktop_icon": desktop_icon, "phone": phone_folder,
        "rev": e.rev.load(Relaxed), "state": state, "person": word("person"), "organiser": org, "tray": {"k": tray.0, "text": tray.1}, "banners": banners, "folders": fs,
        "safe": safe_all, "fresh": fresh, "large": index::get::<bool>(c, "large")?.unwrap_or(false), "checked_at": index::get::<i64>(c, "reached_at")?,
        "sending": (sending.1 > 0).then(|| json!({"done": sending.0, "total": sending.1, "bytes": l.sent_bytes, "secs": bytes_left / send::speed().unwrap_or(1_250_000).max(1), "measured": send::speed().is_some(), "stuck": l.offline || l.full || paused || power_pause, "offline": l.offline && !(l.full || paused || power_pause)})),
        "getting": (getting.1 > 0).then(|| json!({"done": getting.0, "total": getting.1, "stuck": l.offline})),
        "got": index::get::<Value>(c, "got")?,
        "finding": l.finding.then_some(l.looked), "importing": l.importing.clone().map(|w| json!({"what": w, "n": l.looked})),
        "found": found,
        "vanished": vanished, "paused": paused, "started": started, "ask_first": index::get::<bool>(c, "ask_first")?,
        "returning": have_own && !met && (folders.is_empty() || index::get::<bool>(c, "putting_back")?.unwrap_or(false)), "searched": index::get::<i64>(c, "searched_at")?.is_some(),
        "summary": if auto { send::weekly(c)? } else { None }, "version": reliquary_common::VERSION,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The server refuses a request for more than it takes at once, and then
    /// nobody would ever hear of it.
    #[test]
    fn a_very_large_removal_is_asked_for_in_parts() {
        let ids: Vec<i64> = (0..450_001).collect();
        let v = removals(&ids);
        let parts: Vec<Vec<i64>> = v.into_iter().map(|q| if let NewRequest::Remove { ids } = q { ids } else { panic!() }).collect();
        assert_eq!(parts.iter().map(Vec::len).collect::<Vec<_>>(), [200_000, 200_000, 50_001]);
        assert_eq!(parts.concat(), ids);
    }
}
