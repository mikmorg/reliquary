//! Getting something back: finding it, saying what would happen, fetching it.
//! Nothing that is on the computer is ever overwritten.

use crate::engine::Inner;
use crate::index;
use crate::net::Trouble;
use crate::views::{self, Entry, Tick};
use crate::{now, platform};
use anyhow::{Result, bail};
use reliquary_common::api::Level;
use reliquary_common::{hash_reader, is_safe_rel};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

#[derive(Clone, Debug)]
pub struct Own {
    pub sid: i64,
    pub folder: String,
    pub path: String,
    pub hash: String,
    pub size: u64,
    pub mtime: i64,
    pub seen_at: i64,
}

#[derive(Clone, Debug)]
pub struct OwnFolder {
    pub id: String,
    pub name: String,
    pub path: String,
    pub level: Level,
    pub stopped: bool,
    pub computer: String,
    pub settings: Value,
}

pub fn own_folders(c: &Connection) -> Result<Vec<OwnFolder>> {
    Ok(c.prepare("SELECT id,COALESCE((SELECT name FROM folders f WHERE f.id=own_folders.id AND f.stopped=0),name),path,level,stopped,computer,settings FROM own_folders ORDER BY name")?
        .query_map([], |r| {
            Ok(OwnFolder {
                id: r.get(0)?, name: r.get(1)?, path: r.get(2)?, level: Level::parse(&r.get::<_, String>(3)?), stopped: r.get(4)?, computer: r.get(5)?,
                settings: serde_json::from_str(&r.get::<_, String>(6)?).unwrap_or_default(),
            })
        })?
        .collect::<Result<_, _>>()?)
}

const OCOLS: &str = "o.sid,o.folder,o.path,o.hash,o.size,o.mtime,o.seen_at";
fn own_row(r: &rusqlite::Row) -> rusqlite::Result<Own> {
    Ok(Own { sid: r.get(0)?, folder: r.get(1)?, path: r.get(2)?, hash: r.get(3)?, size: r.get::<_, i64>(4)? as u64, mtime: r.get(5)?, seen_at: r.get(6)? })
}
pub fn own(c: &Connection, sid: i64) -> Result<Own> {
    c.query_row(&format!("SELECT {OCOLS} FROM own o WHERE sid=?1"), [sid], own_row).optional()?.ok_or_else(|| anyhow::anyhow!("That is no longer in the archive."))
}

/// What is on this computer now, so that "missing" can be told from "still here".
pub struct Here {
    hashes: HashSet<String>,
    watched: HashMap<String, PathBuf>,
}

impl Here {
    pub fn now(c: &Connection) -> Result<Here> {
        let hashes = c.prepare("SELECT DISTINCT hash FROM files WHERE hash IS NOT NULL AND gone IS NULL")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
        let watched = index::folders(c)?.into_iter().map(|f| (f.id, f.path)).collect();
        Ok(Here { hashes, watched })
    }
    fn has(&self, o: &Own, root: Option<&Path>) -> bool {
        if self.hashes.contains(&o.hash) {
            return true;
        }
        if self.watched.contains_key(&o.folder) {
            return false;
        }
        // a folder no longer watched: look at the file itself
        root.is_some_and(|r| platform::join_rel(r, &o.path).metadata().is_ok_and(|m| m.len() == o.size))
    }
}

/// Where a folder lies on this computer, if it does.
fn root(c: &Connection, here: &Here, f: &OwnFolder) -> Option<PathBuf> {
    if let Some(p) = here.watched.get(&f.id) {
        return Some(p.clone());
    }
    let mine: bool = c.query_row("SELECT EXISTS(SELECT 1 FROM folders WHERE id=?1)", [&f.id], |r| r.get(0)).unwrap_or(false);
    (mine && Path::new(&f.path).is_absolute()).then(|| PathBuf::from(&f.path))
}

fn entries(c: &Connection, here: &Here, f: &OwnFolder) -> Result<Vec<Entry>> {
    let r = root(c, here, f);
    let rows: Vec<Own> = c.prepare_cached(&format!("SELECT {OCOLS} FROM own o WHERE folder=?1 AND latest=1"))?.query_map([&f.id], own_row)?.collect::<Result<_, _>>()?;
    Ok(rows
        .into_iter()
        .map(|o| Entry { id: o.sid, missing: !here.has(&o, r.as_deref()), rel: o.path, size: o.size, when: o.mtime, saved: false, tick: Tick::Safe, changed: false, alone: None })
        .collect())
}

fn find_folder(c: &Connection, id: &str) -> Result<OwnFolder> {
    own_folders(c)?.into_iter().find(|f| f.id == id).ok_or_else(|| anyhow::anyhow!("That folder is not in the archive."))
}

pub fn home(c: &Connection) -> Result<Value> {
    let counts: HashMap<String, (i64, i64)> = c
        .prepare("SELECT folder,COUNT(*),SUM(size) FROM own WHERE latest=1 GROUP BY folder")?
        .query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?
        .collect::<Result<_, _>>()?;
    let local: HashSet<String> = index::folders(c)?.into_iter().map(|f| f.id).collect();
    let me = platform::computer_name();
    let folders: Vec<Value> = own_folders(c)?
        .into_iter()
        .filter_map(|f| {
            let (n, bytes) = *counts.get(&f.id)?;
            let place = if local.contains(&f.id) { "here" } else if f.computer == me || f.stopped { "stopped" } else { "elsewhere" };
            Some(json!({"id": f.id, "name": f.name, "n": n, "bytes": bytes, "level": f.level, "place": place, "computer": f.computer}))
        })
        .collect();
    let m = missing(c)?;
    Ok(json!({"folders": folders, "missing": m.iter().map(|x| x["n"].as_u64().unwrap_or(0)).sum::<u64>()}))
}

/// Safe at home but gone from a folder that is watched and connected now.
/// A folder that went completely is one line.
pub fn missing(c: &Connection) -> Result<Vec<Value>> {
    let mut out = vec![];
    for f in index::folders(c)?.into_iter().filter(|f| f.connected && f.phase == index::phase::WATCHING && f.path.is_dir()) {
        let rows: Vec<Own> = c
            .prepare_cached(&format!(
                "SELECT {OCOLS} FROM own o WHERE folder=?1 AND latest=1 AND NOT EXISTS(SELECT 1 FROM files h WHERE h.hash=o.hash AND h.gone IS NULL)"
            ))?
            .query_map([&f.id], own_row)?
            .collect::<Result<_, _>>()?;
        // rows this computer knows nothing about belong to an earlier computer
        let known: HashSet<String> = c.prepare_cached("SELECT rel FROM files WHERE folder=?1")?.query_map([&f.id], |r| r.get(0))?.collect::<Result<_, _>>()?;
        let mut dirs: HashMap<String, Vec<Own>> = HashMap::new();
        let mut single = vec![];
        for o in rows {
            // a changed file is not missing: a newer version is there or on its way
            if known.contains(&o.path) && f.path.join(&o.path).exists() {
                continue;
            }
            let mut top = None;
            let mut d = crate::scan::parent(&o.path);
            while !d.is_empty() && !f.path.join(d).exists() {
                top = Some(d.to_string());
                d = crate::scan::parent(d);
            }
            match top {
                Some(t) => dirs.entry(t).or_default().push(o),
                None => single.push(o),
            }
        }
        for (d, v) in dirs {
            if v.len() == 1 {
                single.extend(v);
                continue;
            }
            let name = d.rsplit('/').next().unwrap_or(&d);
            out.push(json!({"label": format!("The whole folder \"{name}\""), "whole": true, "n": v.len(), "where": place(&f.name, crate::scan::parent(&d)),
                "pick": {"folder": f.id, "dir": d, "label": format!("The folder \"{name}\"")}}));
        }
        for o in single {
            let name = o.path.rsplit('/').next().unwrap_or(&o.path).to_string();
            out.push(json!({"label": name, "whole": false, "n": 1, "badge": reliquary_common::kinds::ext(&name).to_uppercase(), "where": place(&f.name, crate::scan::parent(&o.path)),
                "pick": {"sid": o.sid}}));
        }
    }
    out.sort_by_key(|x| (std::cmp::Reverse(x["n"].as_u64()), x["label"].as_str().unwrap_or("").to_string()));
    Ok(out)
}

fn place(folder: &str, dir: &str) -> String {
    if dir.is_empty() { folder.into() } else { format!("{folder} › {}", dir.replace('/', " › ")) }
}

/// Every word must appear somewhere in the name, the folder or the date.
pub fn search(c: &Connection, q: &str) -> Result<Value> {
    let words: Vec<String> = q.to_lowercase().split_whitespace().map(String::from).collect();
    if words.is_empty() || q.trim().chars().count() < 2 {
        return Ok(json!({"total": 0, "items": []}));
    }
    let hit = |hay: String| {
        let h = hay.to_lowercase();
        words.iter().all(|w| h.contains(w.as_str()))
    };
    let here = Here::now(c)?;
    let mut v: Vec<(u8, Value)> = vec![];
    for f in own_folders(c)? {
        for e in entries(c, &here, &f)? {
            if hit(format!("{} {} {} {}", f.name, e.rel, views::day(e.when), reliquary_common::kinds::heading(e.name()))) {
                let mut x = views::item(&e);
                x["where"] = json!(place(&f.name, crate::scan::parent(&e.rel)));
                x["status"] = json!(if e.missing { "gone" } else { "here" });
                x["versions"] = json!(versions(c, e.id)?.len());
                v.push((if e.missing { 0 } else { 1 }, x));
            }
        }
    }
    // what never left says so
    for f in index::folders(c)? {
        for row in c
            .prepare_cached("SELECT rel,size,mtime,held,state FROM files WHERE folder=?1 AND gone IS NULL AND (held>0 OR state IN (5,7)) AND state IN (4,5,6,7)")?
            .query_map([&f.id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?, r.get::<_, i64>(4)?)))?
        {
            let (rel, size, mtime, held, state) = row?;
            if hit(format!("{} {rel} {}", f.name, views::day(mtime))) {
                let e = Entry { id: 0, rel, size: size as u64, when: mtime, saved: false, tick: Tick::Go, missing: false, changed: false, alone: None };
                let mut x = views::item(&e);
                x["where"] = json!(place(&f.name, crate::scan::parent(&e.rel)));
                x["status"] = json!(if held > 0 { "held" } else if state == 7 { "sending" } else { "unsent" });
                v.push((2, x));
            }
        }
    }
    v.sort_by_key(|x| x.0);
    let total = v.len();
    let gone_first = v.first().is_some_and(|x| x.0 == 0);
    Ok(json!({"total": total, "gone_first": gone_first, "items": v.into_iter().take(8).map(|x| x.1).collect::<Vec<_>>()}))
}

/// Older versions of the same file, newest first.
fn versions(c: &Connection, sid: i64) -> Result<Vec<Own>> {
    Ok(c.prepare_cached(&format!(
        "SELECT {OCOLS} FROM own o JOIN own l ON l.folder=o.folder AND l.path=o.path WHERE l.sid=?1 AND l.latest=1 AND o.latest=0 AND o.hash<>l.hash ORDER BY o.seen_at DESC,o.sid DESC"
    ))?
    .query_map([sid], own_row)?
    .collect::<Result<_, _>>()?)
}

pub fn folder(c: &Connection, id: &str) -> Result<Value> {
    let f = find_folder(c, id)?;
    let es = entries(c, &Here::now(c)?, &f)?;
    let mut subs: HashMap<&str, Vec<&Entry>> = HashMap::new();
    for e in &es {
        subs.entry(e.sub()).or_default().push(e);
    }
    let mut k: Vec<&str> = subs.keys().copied().collect();
    k.sort_by_key(|s| (*s == ".", s.to_lowercase()));
    let cards: Vec<Value> = k.iter().map(|s| views::card(if *s == "." { "Not in a folder of its own" } else { s }, json!({"sub": s}), &subs[s])).collect();
    Ok(json!({"id": f.id, "name": f.name, "level": f.level, "n": es.len(), "subs": cards}))
}
pub fn inside(c: &Connection, id: &str, sub: &str, view: Option<&str>) -> Result<Value> {
    let f = find_folder(c, id)?;
    Ok(views::inside(&entries(c, &Here::now(c)?, &f)?, sub, view, false))
}
pub fn page(c: &Connection, id: &str, sel: &views::Sel, title: &str, upto: usize) -> Result<Value> {
    let f = find_folder(c, id)?;
    Ok(views::page(&entries(c, &Here::now(c)?, &f)?, sel, title, upto))
}
pub fn item(c: &Connection, sid: i64) -> Result<Value> {
    let o = own(c, sid)?;
    let f = find_folder(c, &o.folder)?;
    let here = Here::now(c)?;
    let missing = !here.has(&o, root(c, &here, &f).as_deref());
    let asked = index::get::<Vec<i64>>(c, "asked")?.unwrap_or_default().contains(&sid)
        || c.query_row("SELECT EXISTS(SELECT 1 FROM asked_here WHERE sid=?1)", [sid], |r| r.get(0))?;
    let mut x = views::item(&Entry { id: o.sid, rel: o.path.clone(), size: o.size, when: o.mtime, saved: false, tick: Tick::Safe, missing, changed: false, alone: None });
    x["where"] = json!(place(&f.name, crate::scan::parent(&o.path)));
    x["asked"] = json!(asked);
    x["versions"] = versions(c, sid)?.iter().map(|v| json!({"sid": v.sid, "day": views::day(v.mtime)})).collect();
    Ok(x)
}

// ---------------------------------------------------------------- choosing and planning

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Pick {
    pub sid: Option<i64>,
    /// `sid` is an earlier version, to be put beside the newer one.
    pub version: bool,
    pub folder: Option<String>,
    pub sel: Option<views::Sel>,
    pub dir: Option<String>,
    pub label: Option<String>,
}

struct Wanted {
    own: Own,
    version: bool,
    /// Its own place, when it has one on this computer.
    root: Option<PathBuf>,
    there: bool,
}

struct Plan {
    items: Vec<Wanted>,
    labels: Vec<Value>,
    cloud: bool,
    drive: bool,
    elsewhere: bool,
}

fn is_cloud(kind: &str) -> bool {
    kind == "icloud"
}

fn resolve(c: &Connection, picks: &[Pick]) -> Result<Plan> {
    let here = Here::now(c)?;
    let folders: HashMap<String, OwnFolder> = own_folders(c)?.into_iter().map(|f| (f.id.clone(), f)).collect();
    let mut p = Plan { items: vec![], labels: vec![], cloud: false, drive: false, elsewhere: false };
    let mut seen = HashSet::new();
    for k in picks {
        let list: Vec<Own> = if let Some(sid) = k.sid {
            vec![own(c, sid)?]
        } else {
            let f = folders.get(k.folder.as_deref().unwrap_or("")).ok_or_else(|| anyhow::anyhow!("That folder is not in the archive."))?;
            let es = entries(c, &here, f)?;
            let ids: Vec<i64> = match (&k.dir, &k.sel) {
                (Some(d), _) => es.iter().filter(|e| e.missing && index::dir_is_held(std::slice::from_ref(d), crate::scan::parent(&e.rel))).map(|e| e.id).collect(),
                (_, Some(s)) => views::select(&es, s).iter().map(|e| e.id).collect(),
                _ => es.iter().map(|e| e.id).collect(),
            };
            ids.into_iter().map(|i| own(c, i)).collect::<Result<_>>()?
        };
        let label = k.label.clone().unwrap_or_else(|| {
            list.first().map(|o| {
                let n = o.path.rsplit('/').next().unwrap_or("").to_string();
                if k.version { format!("{n} (as of {})", views::day(o.mtime)) } else { n }
            }).unwrap_or_default()
        });
        p.labels.push(json!({"label": label, "n": list.len(), "version": k.version}));
        for o in list {
            if !seen.insert(o.sid) {
                continue;
            }
            let f = folders.get(&o.folder);
            let kind = f.and_then(|f| f.settings["kind"].as_str()).unwrap_or("");
            let mut r = f.and_then(|f| root(c, &here, f));
            if is_cloud(kind) {
                p.cloud = true;
                r = None;
            } else if r.is_none() {
                p.elsewhere = true;
            } else if !r.as_ref().unwrap().is_dir() {
                p.drive = true;
                r = None;
            }
            let there = !k.version && r.is_some() && here.has(&o, r.as_deref());
            p.items.push(Wanted { own: o, version: k.version, root: r, there });
        }
    }
    Ok(p)
}

pub fn plan(e: &Inner, c: &Connection, picks: &[Pick]) -> Result<Value> {
    let p = resolve(c, picks)?;
    let bytes = |f: &dyn Fn(&Wanted) -> bool| p.items.iter().filter(|w| f(w)).map(|w| w.own.size).sum::<u64>();
    let n = |f: &dyn Fn(&Wanted) -> bool| p.items.iter().filter(|w| f(w)).count();
    let free = platform::free_space(&e.places().desktop);
    let roots: HashSet<&PathBuf> = p.items.iter().filter_map(|w| w.root.as_ref()).collect();
    let free_there = roots.iter().map(|r| platform::free_space(r)).min().unwrap_or(free);
    let need_back = bytes(&|w| !w.there);
    let need_desk = bytes(&|_| true);
    Ok(json!({
        "labels": p.labels, "n": p.items.len(), "miss": n(&|w| w.root.is_some() && !w.there && !w.version), "there": n(&|w| w.there),
        "versions": n(&|w| w.version && w.root.is_some()), "no_place": n(&|w| w.root.is_none()),
        "cloud": p.cloud, "drive": p.drive, "elsewhere": p.elsewhere, "bytes": need_desk, "bytes_back": need_back, "free": free.min(free_there),
        "room_back": need_back + SPARE < free.min(free_there), "room_desk": need_desk + SPARE < free, "desk": desk_name(),
    }))
}

/// Never fill a disk to the last byte.
const SPARE: u64 = 500_000_000;

pub fn desk_name() -> String {
    format!("Back from the family archive, {}", chrono::Local::now().format("%-d %B"))
}

fn beside(p: &Path, what: &str) -> PathBuf {
    let stem = p.file_stem().unwrap_or_default().to_string_lossy();
    let ext = p.extension().map(|x| format!(".{}", x.to_string_lossy())).unwrap_or_default();
    p.with_file_name(format!("{stem} ({what}){ext}"))
}

/// Note down what is to come back. The fetching goes on by itself, also after
/// a restart or once the archive can be reached again.
pub fn start(e: &Inner, c: &mut Connection, picks: &[Pick], orig: bool) -> Result<u64> {
    let p = resolve(c, picks)?;
    let names: HashMap<String, String> = own_folders(c)?.into_iter().map(|f| (f.id, f.name)).collect();
    let desk = e.places().desktop.join(platform::clean_name(&desk_name()));
    let one = p.items.len() == 1;
    let mut rows = vec![];
    let (mut back, mut versions, mut on_desk) = (0, 0, 0);
    for w in &p.items {
        if !is_safe_rel(&w.own.path) || (orig && w.there) {
            continue;
        }
        let dest = match (&w.root, orig) {
            (Some(r), true) => {
                if w.version { versions += 1 } else { back += 1 }
                platform::join_rel(r, &w.own.path)
            }
            _ => {
                on_desk += 1;
                let name = platform::clean_name(w.own.path.rsplit('/').next().unwrap_or(""));
                if one { desk.join(name) } else { platform::join_rel(&desk.join(platform::clean_name(names.get(&w.own.folder).map(String::as_str).unwrap_or("Files"))), &w.own.path) }
            }
        };
        let dest = if w.version { beside(&dest, &format!("as of {}", views::day(w.own.mtime))) } else { dest };
        rows.push((w.own.clone(), dest));
    }
    let need: u64 = rows.iter().map(|r| r.0.size).sum();
    let at = rows.first().map(|r| r.1.clone()).unwrap_or_else(|| desk.clone());
    let free = platform::free_space(&at);
    if need + SPARE > free {
        bail!("There is not enough room on this computer. {} more is needed.", reliquary_common::human_size(need + SPARE - free));
    }
    let open = if on_desk > 0 && back + versions == 0 { desk } else { at.parent().map(Path::to_path_buf).unwrap_or(at) };
    let n = rows.len() as u64;
    let tx = c.transaction()?;
    let batch: i64 = tx.query_row("SELECT COALESCE(MAX(batch),0)+1 FROM getting", [], |r| r.get(0))?;
    for (o, d) in rows {
        tx.execute("INSERT INTO getting(batch,hash,size,mtime,dest) VALUES(?1,?2,?3,?4,?5)", params![batch, o.hash, o.size as i64, o.mtime, d.to_string_lossy()])?;
    }
    index::put(&tx, "got", &json!({"n": n, "back": back, "versions": versions, "desk": on_desk, "open": open.to_string_lossy(), "name": desk_name(), "done": false, "failed": 0}))?;
    tx.commit()?;
    e.changed();
    e.wake_getter();
    Ok(n)
}

// ---------------------------------------------------------------- fetching

pub fn round(e: &Inner, c: &mut Connection) -> Result<bool, Trouble> {
    let db = |x: rusqlite::Error| Trouble::Other(x.to_string());
    let next: Option<(i64, String, i64, i64, String)> = c
        .query_row("SELECT id,hash,size,mtime,dest FROM getting WHERE state=0 ORDER BY id LIMIT 1", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
        .optional()
        .map_err(db)?;
    let Some((id, hash, size, mtime, dest)) = next else { return Ok(false) };
    let Some(net) = e.net() else { return Ok(false) };
    match fetch(e, &net, &hash, size as u64, mtime, Path::new(&dest)) {
        Ok(p) => {
            e.progress(|l| {
                l.put.insert(p.clone());
            });
            c.execute("UPDATE getting SET state=1,put=?2 WHERE id=?1", params![id, p.to_string_lossy()]).map_err(db)?
        }
        Err(Fetch::Net(t)) => return Err(t),
        Err(Fetch::Bad(why)) => c.execute("UPDATE getting SET state=2,error=?2 WHERE id=?1", params![id, why]).map_err(db)?,
    };
    e.changed();
    let left: i64 = c.query_row("SELECT COUNT(*) FROM getting WHERE state=0", [], |r| r.get(0)).map_err(db)?;
    if left == 0 {
        done(e, c).map_err(|x| Trouble::Other(x.to_string()))?;
    }
    Ok(true)
}

fn done(e: &Inner, c: &Connection) -> Result<()> {
    let failed: Vec<(String, String)> =
        c.prepare("SELECT dest,error FROM getting WHERE state=2")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
    let ok: i64 = c.query_row("SELECT COUNT(*) FROM getting WHERE state=1", [], |r| r.get(0))?;
    let dests: Vec<String> = c.prepare("SELECT put FROM getting WHERE state=1")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    c.execute("DELETE FROM getting", [])?;
    let mut g: Value = index::get(c, "got")?.unwrap_or(json!({}));
    g["done"] = json!(true);
    g["n"] = json!(ok);
    g["failed"] = json!(failed.len());
    g["names"] = json!(failed.iter().take(5).map(|f| Path::new(&f.0).file_name().unwrap_or_default().to_string_lossy().into_owned()).collect::<Vec<_>>());
    index::put(c, "got", &g)?;
    index::notice(c, "back", &format!("{} {} back on this computer.", reliquary_common::items(ok as u64), if ok == 1 { "is" } else { "are" }))?;
    let folders = index::folders(c)?;
    e.progress(|l| l.put.retain(|p| folders.iter().any(|f| !f.stopped && p.starts_with(&f.path))));
    for f in folders {
        if dests.iter().any(|d| Path::new(d).starts_with(&f.path)) {
            e.scan_later(&f.id, 0);
        }
    }
    e.changed();
    Ok(())
}

enum Fetch {
    Net(Trouble),
    Bad(String),
}
impl From<std::io::Error> for Fetch {
    fn from(e: std::io::Error) -> Self {
        Fetch::Bad(match e.kind() {
            std::io::ErrorKind::StorageFull => "The disk is full".into(),
            std::io::ErrorKind::PermissionDenied => "Not allowed to write there".into(),
            _ => "Could not be written".into(),
        })
    }
}

fn fetch(e: &Inner, net: &crate::net::Net, hash: &str, size: u64, mtime: i64, dest: &Path) -> Result<PathBuf, Fetch> {
    let same = |p: &Path| p.metadata().is_ok_and(|m| m.len() == size) && std::fs::File::open(p).and_then(hash_reader).is_ok_and(|h| h.0 == hash);
    if same(dest) {
        return Ok(dest.into());
    }
    let dir = dest.parent().ok_or_else(|| Fetch::Bad("Could not be written".into()))?;
    std::fs::create_dir_all(dir)?;
    // named by content, so an interrupted fetch is carried on and never confused
    let part = dir.join(format!("{}.reliquary-part", &hash[..24]));
    let mut damaged = false;
    loop {
        let mut h = Sha256::new();
        let mut at = 0u64;
        let mut f = std::fs::OpenOptions::new().read(true).create(true).truncate(false).append(true).open(&part)?;
        let mut buf = vec![0u8; 256 * 1024];
        loop {
            let k = f.read(&mut buf)?;
            if k == 0 {
                break;
            }
            h.update(&buf[..k]);
            at += k as u64;
        }
        if at < size {
            let mut r = match net.content(hash, at) {
                Ok(r) => r,
                Err(Trouble::Missing | Trouble::Other(_)) => return Err(Fetch::Bad("The archive does not have it any more".into())),
                Err(t) => return Err(Fetch::Net(t)),
            };
            if at > 0 && r.status().as_u16() != 206 {
                drop(f);
                std::fs::remove_file(&part)?;
                continue;
            }
            loop {
                if e.stopping() {
                    return Err(Fetch::Net(Trouble::Offline));
                }
                let k = r.read(&mut buf).map_err(|_| Fetch::Net(Trouble::Offline))?;
                if k == 0 {
                    break;
                }
                f.write_all(&buf[..k])?;
                h.update(&buf[..k]);
                at += k as u64;
                e.progress(|l| l.got_bytes += k as u64);
            }
            e.reached();
        }
        f.sync_all()?;
        drop(f);
        if at == size && hex::encode(h.finalize()) == hash {
            break;
        }
        if at < size {
            return Err(Fetch::Net(Trouble::Offline)); // cut off; carry on later
        }
        std::fs::remove_file(&part)?;
        if damaged {
            return Err(Fetch::Bad("It arrived damaged twice".into()));
        }
        damaged = true;
    }
    if let Ok(f) = std::fs::File::options().write(true).open(&part) {
        let _ = f.set_modified(UNIX_EPOCH + Duration::from_secs(mtime.max(0) as u64));
    }
    let mut to = dest.to_path_buf();
    let mut k = 1;
    while !platform::rename_new(&part, &to)? {
        if same(&to) {
            std::fs::remove_file(&part)?;
            return Ok(to);
        }
        to = beside(dest, &if k == 1 { "from the archive".to_string() } else { format!("from the archive {k}") });
        k += 1;
    }
    Ok(to)
}

// ---------------------------------------------------------------- a new computer

/// Where an old folder goes on this computer.
fn new_place(e: &Inner, f: &OwnFolder) -> (PathBuf, bool) {
    let places = e.places();
    let (p, same) = match f.settings["place"].as_str().and_then(|s| crate::discover::find_place(&places, s)) {
        Some(p) => (p, true),
        None => {
            let base = if f.level == Level::Personal { &places.documents } else { &places.pictures };
            (base.join(platform::clean_name(&f.name)), false)
        }
    };
    // someone else on this computer has that folder already
    if e.whose(&p).is_some() { (places.home.join(platform::clean_name(&format!("{} from the archive", f.name))), false) } else { (p, same) }
}

pub fn new_computer(e: &Inner, c: &Connection) -> Result<Value> {
    let counts: HashMap<String, i64> =
        c.prepare("SELECT folder,COUNT(*) FROM own WHERE latest=1 GROUP BY folder")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
    let mut total = 0;
    let v: Vec<Value> = own_folders(c)?
        .into_iter()
        .filter_map(|f| {
            let n = *counts.get(&f.id)?;
            let cloud = is_cloud(f.settings["kind"].as_str().unwrap_or(""));
            let (p, same) = new_place(e, &f);
            if !cloud {
                total += n;
            }
            let places = e.places();
            let into = if p.starts_with(&places.documents) { "Documents" } else if p.starts_with(&places.pictures) { "Pictures" } else { "a folder of its own" };
            Some(json!({"name": f.name, "n": n, "cloud": cloud, "same": same, "old": f.path, "into": into, "path": p.to_string_lossy()}))
        })
        .collect();
    Ok(json!({"folders": v, "total": total}))
}

/// Watch the old folders here from now on, and fetch everything in them.
pub fn put_all_back(e: &Inner, c: &mut Connection) -> Result<u64> {
    // begun once and cut off: what was set up then is fetched all the same
    let again = index::get::<bool>(c, "putting_back")?.unwrap_or(false);
    let here: HashSet<String> = index::folders(c)?.into_iter().map(|f| f.id).collect();
    index::put(c, "putting_back", &true)?;
    let mut picks = vec![];
    for f in own_folders(c)? {
        if is_cloud(f.settings["kind"].as_str().unwrap_or("")) {
            continue;
        }
        if here.contains(&f.id) {
            if again && !f.stopped {
                picks.push(Pick { folder: Some(f.id.clone()), label: Some(f.name.clone()), ..Default::default() });
            }
            continue;
        }
        let (p, _) = new_place(e, &f);
        std::fs::create_dir_all(&p)?;
        let s = &f.settings;
        let on = |k: &str, d: bool| s[k].as_bool().unwrap_or(d);
        let tx = c.transaction()?;
        tx.execute(
            "INSERT OR REPLACE INTO folders(id,name,path,level,auto,phase,kind,screens,small,dev,created,dirty,stopped) VALUES(?1,?2,?3,?4,?5,2,?6,?7,?8,?9,?10,1,?11)",
            params![f.id, f.name, p.to_string_lossy(), f.level.as_str(), on("auto", false), s["kind"].as_str().unwrap_or("plain"), on("screens", true), on("small", true), platform::device(&p), now(), f.stopped],
        )?;
        for h in s["held"].as_array().into_iter().flatten().filter_map(|h| h.as_str()) {
            tx.execute("INSERT OR IGNORE INTO held_hashes VALUES(?1,?2)", params![h, now()])?;
        }
        for m in s["held_dirs"].as_array().into_iter().flatten().filter_map(|h| h.as_str()) {
            tx.execute("INSERT OR IGNORE INTO held_dir_marks VALUES(?1,?2)", params![f.id, m])?;
        }
        index::put_alone(&tx, &f.id, &reliquary_common::alone::Alone::read(&s["alone"]))?;
        tx.commit()?;
        if !f.stopped {
            picks.push(Pick { folder: Some(f.id.clone()), label: Some(f.name.clone()), ..Default::default() });
            e.scan_later(&f.id, 0);
        }
    }
    let n = if picks.is_empty() { 0 } else { start(e, c, &picks, true)? };
    index::put(c, "met", &true)?;
    index::put(c, "started", &true)?;
    index::unset(c, "putting_back")?;
    Ok(n)
}

/// Everything of a folder that a selection means, as the numbers the server
/// knows them by. Earlier versions go with the latest one.
pub fn chosen(c: &Connection, id: &str, s: &views::Sel) -> Result<Vec<i64>> {
    let f = find_folder(c, id)?;
    let here = Here::now(c)?;
    let all = entries(c, &here, &f)?;
    let mut v: Vec<i64> = views::select(&all, s).iter().map(|e| e.id).collect();
    for sid in v.clone() {
        v.extend(versions(c, sid)?.iter().map(|o| o.sid));
    }
    Ok(v)
}
