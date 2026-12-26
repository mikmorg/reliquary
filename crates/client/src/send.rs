//! Agreeing, holding back, and sending.

use crate::engine::Inner;
use crate::index::{self, phase};
use crate::net::{Created, Net, Trouble};
use crate::now;
use anyhow::Result;
use reliquary_common::api::*;
use reliquary_common::{commas, hash_bytes, hash_reader, items};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};

/// How a held-back folder is told to the server: never by name.
pub fn dir_mark(dir: &str) -> String {
    hash_bytes(format!("held:{dir}").as_bytes())
}

/// The person said yes to what they were shown at `as_of`. Anything that
/// turned up after that waits for the next report.
pub fn accept(c: &mut Connection, id: &str, as_of: i64, automatic: bool) -> Result<u64> {
    let f = index::folder(c, id)?;
    let t = now();
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let count = |w: &str| -> rusqlite::Result<(i64, i64)> {
        tx.query_row(&format!("SELECT COUNT(*),COALESCE(SUM(size),0) FROM files WHERE folder=?1 AND gone IS NULL AND {w}"), [id], |r| Ok((r.get(0)?, r.get(1)?)))
    };
    let (already, _) = count("state IN (6,8) AND held=0")?;
    let (skipped, _) = count("state=0")?;
    let (held, _) = count("held>0")?;
    let (added, bytes): (i64, i64) = tx.query_row(
        "SELECT COUNT(*),COALESCE(SUM(size),0) FROM files WHERE folder=?1 AND state=5 AND held=0 AND since<=?2", params![id, as_of], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let n = tx.execute(
        "UPDATE files SET state=7,agreed=?3,auto=?4 WHERE folder=?1 AND state IN (5,6) AND held=0 AND since<=?2",
        params![id, as_of, t, automatic],
    )?;
    let first = f.phase == phase::REPORT;
    if n > 0 || first {
        let a = Accepted {
            folder: id.into(), already: already as u64, added: added as u64, added_bytes: bytes as u64, held_back: held as u64, skipped: skipped as u64, automatic,
        };
        tx.execute("INSERT INTO outbox(kind,body) VALUES('report',?1)", [serde_json::to_string(&a)?])?;
        let key = format!("batch-{id}");
        let mut b: Value = index::get(&tx, &key)?.unwrap_or(json!({"n": 0, "new": 0, "auto": true}));
        b["n"] = json!(b["n"].as_i64().unwrap_or(0) + n as i64);
        b["new"] = json!(b["new"].as_i64().unwrap_or(0) + added);
        b["auto"] = json!(b["auto"].as_bool().unwrap_or(true) && automatic);
        index::put(&tx, &key, &b)?;
        tx.execute("UPDATE folders SET phase=2 WHERE id=?1", [id])?;
        tx.execute("DELETE FROM notices WHERE kind=?1 AND shown IS NULL", [format!("waiting-{id}")])?;
    }
    tx.commit()?;
    Ok(n as u64)
}

/// "Stop, that was a mistake." What has not gone yet waits for a new yes. A
/// folder that adds by itself asks first from now on, or it would start again.
pub fn stop(c: &mut Connection, id: &str) -> Result<u64> {
    let tx = c.transaction()?;
    let n = tx.execute("UPDATE files SET state=5,agreed=0,since=?2 WHERE folder=?1 AND state=7", params![id, now()])?;
    tx.execute("UPDATE folders SET auto=0,dirty=1 WHERE id=?1", [id])?;
    index::unset(&tx, &format!("batch-{id}"))?;
    tx.commit()?;
    Ok(n as u64)
}

// ---------------------------------------------------------------- holding back

/// Enough to take the last hold or put-back back again.
#[derive(Clone, Debug, Default)]
pub struct Undo {
    pub folder: String,
    pub text: String,
    dirs: Vec<String>,
    added: Vec<String>,
    taken: Vec<String>,
}

fn set_dirs(c: &Connection, folder: &str, dirs: &[String]) -> Result<()> {
    c.execute("DELETE FROM held_dirs WHERE folder=?1", [folder])?;
    for d in dirs {
        c.execute("INSERT OR IGNORE INTO held_dirs VALUES(?1,?2,?3)", params![folder, d, now()])?;
    }
    Ok(())
}

fn after_hold(c: &Connection) -> Result<()> {
    for f in index::folders(c)? {
        index::refresh_held(c, &f.id)?;
        c.execute("UPDATE folders SET dirty=1 WHERE id=?1", [&f.id])?;
    }
    Ok(())
}

/// Hold back a whole folder and whatever appears in it later.
pub fn hold_dir(c: &mut Connection, folder: &str, dir: &str) -> Result<Undo> {
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let dirs = index::held_dirs(&tx, folder)?;
    tx.execute("INSERT OR IGNORE INTO held_dirs VALUES(?1,?2,?3)", params![folder, dir, now()])?;
    after_hold(&tx)?;
    tx.commit()?;
    let name = dir.rsplit('/').next().unwrap_or(dir);
    Ok(Undo { folder: folder.into(), text: format!("Held back the folder \"{name}\"."), dirs, ..Default::default() })
}

/// Hold back particular files, known by their content as well as their place.
pub fn hold_files(c: &mut Connection, folder: &str, ids: &[i64]) -> Result<Undo> {
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let mut u = Undo { folder: folder.into(), dirs: index::held_dirs(&tx, folder)?, ..Default::default() };
    let mut name = String::new();
    let mut n = 0u64;
    for id in ids {
        // only what has not been sent can be held back
        let row: Option<(String, String)> = tx
            .query_row("SELECT hash,name FROM files WHERE id=?1 AND folder=?2 AND state IN (5,7) AND held=0 AND hash IS NOT NULL", params![id, folder], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        let Some((h, nm)) = row else { continue };
        if tx.execute("INSERT OR IGNORE INTO held_hashes VALUES(?1,?2)", params![h, now()])? > 0 {
            u.added.push(h);
        }
        name = nm;
        n += 1;
    }
    after_hold(&tx)?;
    tx.commit()?;
    u.text = if n == 1 { format!("Held back {name}.") } else { format!("Held back {}.", items(n)) };
    Ok(u)
}

/// Put files back. When they lie in a held-back folder, the rest of that
/// folder stays held back, now file by file.
pub fn put_back(c: &mut Connection, folder: &str, ids: &[i64], dirs_back: &[String]) -> Result<Undo> {
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let before = index::held_dirs(&tx, folder)?;
    let mut u = Undo { folder: folder.into(), dirs: before.clone(), ..Default::default() };
    let mut dirs: Vec<String> = before.into_iter().filter(|d| !dirs_back.contains(d)).collect();
    let wanted: HashSet<i64> = ids.iter().copied().collect();
    let mut name = String::new();
    let mut n = 0u64;
    if !dirs_back.is_empty() {
        for d in dirs_back {
            n += tx.query_row(
                "SELECT COUNT(*) FROM files WHERE folder=?1 AND held=2 AND (dir=?2 OR substr(dir,1,length(?2)+1)=?2||'/')", params![folder, d], |r| r.get::<_, i64>(0))? as u64;
            name = format!("the folder \"{}\"", d.rsplit('/').next().unwrap_or(d));
        }
    }
    for id in ids {
        let row: Option<(String, String, String)> = tx
            .query_row("SELECT hash,name,dir FROM files WHERE id=?1 AND folder=?2 AND held>0 AND hash IS NOT NULL", params![id, folder], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .optional()?;
        let Some((h, nm, dir)) = row else { continue };
        n += 1;
        name = nm;
        if tx.execute("DELETE FROM held_hashes WHERE hash=?1", [&h])? > 0 {
            u.taken.push(h);
        }
        for d in dirs.clone() {
            if !index::dir_is_held(std::slice::from_ref(&d), &dir) {
                continue;
            }
            dirs.retain(|x| x != &d);
            let rest: Vec<(i64, String)> = tx
                .prepare_cached("SELECT id,hash FROM files WHERE folder=?1 AND held=2 AND hash IS NOT NULL AND (dir=?2 OR substr(dir,1,length(?2)+1)=?2||'/')")?
                .query_map(params![folder, d], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<Result<_, _>>()?;
            for (i, h) in rest {
                if !wanted.contains(&i) && tx.execute("INSERT OR IGNORE INTO held_hashes VALUES(?1,?2)", params![h, now()])? > 0 {
                    u.added.push(h);
                }
            }
        }
    }
    // the same content held and wanted at once: wanted wins
    for id in ids {
        tx.execute("DELETE FROM held_hashes WHERE hash=(SELECT hash FROM files WHERE id=?1)", [id])?;
    }
    set_dirs(&tx, folder, &dirs)?;
    after_hold(&tx)?;
    tx.commit()?;
    u.text = if n == 1 || !dirs_back.is_empty() { format!("Put back {name}.") } else { format!("Put back {}.", items(n)) };
    Ok(u)
}

pub fn undo(c: &mut Connection, u: &Undo) -> Result<()> {
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    for h in &u.added {
        tx.execute("DELETE FROM held_hashes WHERE hash=?1", [h])?;
    }
    for h in &u.taken {
        tx.execute("INSERT OR IGNORE INTO held_hashes VALUES(?1,?2)", params![h, now()])?;
    }
    set_dirs(&tx, &u.folder, &u.dirs)?;
    after_hold(&tx)?;
    tx.commit()?;
    Ok(())
}

// ---------------------------------------------------------------- sending

/// Do one round of work. Returns false when there was nothing to do.
pub fn round(e: &Inner, c: &mut Connection) -> Result<bool, Trouble> {
    let db = |x: anyhow::Error| Trouble::Other(format!("{x:#}"));
    let Some(net) = e.net() else { return Ok(false) };
    push_small(e, &net, c)?;
    if !e.may_tell() {
        return Ok(false);
    }
    let full = e.is_full();
    let folder: Option<String> = c
        .query_row("SELECT q.folder FROM files q JOIN folders f ON f.id=q.folder WHERE q.state=7 AND q.gone IS NULL AND f.stopped=0 AND f.connected=1 AND (?1=0 OR q.by IS NOT NULL) ORDER BY f.created,q.id LIMIT 1", [full], |r| r.get(0))
        .optional()
        .map_err(|x| db(x.into()))?;
    let Some(id) = folder else { return Ok(false) };
    send_some(e, &net, c, &id, full)?;
    finished(e, c, &id).map_err(db)?;
    Ok(true)
}

/// Folder descriptions, accepted reports and requests, in order.
fn push_small(e: &Inner, net: &Net, c: &mut Connection) -> Result<(), Trouble> {
    let db = |x: rusqlite::Error| Trouble::Other(x.to_string());
    let dirty: Vec<String> = c
        .prepare_cached("SELECT id FROM folders WHERE dirty=1 AND phase=2")
        .and_then(|mut s| s.query_map([], |r| r.get(0))?.collect())
        .map_err(db)?;
    for id in dirty {
        let f = describe(e, c, &id).map_err(|x| Trouble::Other(x.to_string()))?;
        // cleared first, so a change made meanwhile is sent again
        c.execute("UPDATE folders SET dirty=0 WHERE id=?1", [&id]).map_err(db)?;
        if let Err(t) = net.folder(&f) {
            c.execute("UPDATE folders SET dirty=1 WHERE id=?1", [&id]).map_err(db)?;
            return Err(t);
        }
    }
    loop {
        let row: Option<(i64, String, String)> =
            c.query_row("SELECT id,kind,body FROM outbox ORDER BY id LIMIT 1", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional().map_err(db)?;
        let Some((id, kind, body)) = row else { return Ok(()) };
        let done = match kind.as_str() {
            "report" => serde_json::from_str::<Accepted>(&body).ok().map(|a| net.report(&a)),
            _ => serde_json::from_str::<NewRequest>(&body).ok().map(|q| net.request(&q).map(|_| ())),
        };
        match done {
            // something the server will never take must not block the rest
            None | Some(Err(Trouble::Missing | Trouble::Other(_))) => {
                if let Ok(NewRequest::Remove { ids }) = serde_json::from_str(&body) {
                    for sid in ids {
                        c.execute("DELETE FROM asked_here WHERE sid=?1", [sid]).map_err(db)?;
                    }
                }
            }
            Some(Ok(())) => {}
            Some(Err(t)) => return Err(t),
        }
        c.execute("DELETE FROM outbox WHERE id=?1", [id]).map_err(db)?;
    }
}

/// What the server keeps about a folder, for the day there is a new computer.
fn describe(e: &Inner, c: &Connection, id: &str) -> Result<Folder> {
    let f = index::folder(c, id)?;
    let hashes: Vec<String> = c
        .prepare("SELECT DISTINCT hash FROM files WHERE folder=?1 AND held=1 AND hash IS NOT NULL")?
        .query_map([id], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let mut dirs: Vec<String> = index::held_dirs(c, id)?.iter().map(|d| dir_mark(d)).collect();
    dirs.extend(c.prepare("SELECT mark FROM held_dir_marks WHERE folder=?1")?.query_map([id], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?);
    Ok(Folder {
        id: f.id.clone(),
        name: f.name.clone(),
        path: f.path.to_string_lossy().into_owned(),
        level: f.level,
        stopped: f.stopped,
        computer: String::new(),
        settings: json!({
            "auto": f.auto, "screens": f.sw.screenshots, "small": f.sw.small, "kind": f.kind,
            "place": crate::discover::place_in(&e.places(), &f.path), "held": hashes, "held_dirs": dirs,
        }),
    })
}

struct Item {
    id: i64,
    rel: String,
    hash: String,
    size: i64,
    mtime: i64,
}

/// With `full`, only what the archive is known to hold already is settled.
fn send_some(e: &Inner, net: &Net, c: &mut Connection, folder: &str, full: bool) -> Result<(), Trouble> {
    let db = |x: rusqlite::Error| Trouble::Other(x.to_string());
    let f = index::folder(c, folder).map_err(|x| Trouble::Other(x.to_string()))?;
    let q: Vec<Item> = c
        .prepare_cached("SELECT id,rel,hash,size,mtime FROM files WHERE folder=?1 AND state=7 AND held=0 AND gone IS NULL AND hash IS NOT NULL AND (?2=0 OR by IS NOT NULL) ORDER BY id LIMIT 400")
        .and_then(|mut s| s.query_map(params![folder, full], |r| Ok(Item { id: r.get(0)?, rel: r.get(1)?, hash: r.get(2)?, size: r.get(3)?, mtime: r.get(4)? }))?.collect())
        .map_err(db)?;
    let seen = |i: &Item| Seen { path: i.rel.clone(), hash: i.hash.clone(), size: i.size as u64, mtime: i.mtime };
    // first settle everything the archive already holds, in one go
    let a = net.sightings(&Sightings { folder: folder.into(), items: q.iter().map(seen).collect() })?;
    e.reached();
    let safe: HashSet<&String> = a.safe.iter().collect();
    mark_safe(c, q.iter().filter(|i| safe.contains(&i.hash)).map(|i| i.id)).map_err(db)?;
    e.changed();
    if full {
        // lost at home since it was asked about: that waits for room like anything new
        for i in q.iter().filter(|i| !safe.contains(&i.hash)) {
            c.execute("UPDATE files SET by=NULL WHERE id=?1", [i.id]).map_err(db)?;
        }
        return Ok(());
    }
    let mut once = HashSet::new();
    let todo: Vec<&Item> = q.iter().filter(|i| !safe.contains(&i.hash) && once.insert(&i.hash)).collect();

    // then send what is new, two files at a time
    let next = AtomicUsize::new(0);
    let stop: Mutex<Option<Trouble>> = Mutex::new(None);
    let out: Mutex<Vec<(i64, bool)>> = Mutex::new(vec![]);
    std::thread::scope(|s| {
        for _ in 0..2 {
            s.spawn(|| {
                loop {
                    if stop.lock().unwrap().is_some() || !e.may_send() {
                        return;
                    }
                    let Some(i) = todo.get(next.fetch_add(1, Relaxed)) else { return };
                    if !e.still_queued(i.id) {
                        continue;
                    }
                    let r = send_one(e, net, &f.path.join(&i.rel), i)
                        .and_then(|_| net.sightings(&Sightings { folder: folder.into(), items: vec![seen(i)] }))
                        .and_then(|a| if a.safe.is_empty() { Err(Trouble::Offline) } else { Ok(()) });
                    match r {
                        Ok(()) => {
                            out.lock().unwrap().push((i.id, true));
                            e.progress(|l| l.sent_now += 1);
                        }
                        // changed, or refused for its own reasons: look at the file afresh
                        Err(t @ (Trouble::Mismatch | Trouble::Other(_))) => {
                            crate::log(&format!("send: item {} is looked at again: {t}", i.id));
                            out.lock().unwrap().push((i.id, false));
                        }
                        // the upload is gone because the server was just then
                        // filing it, or has tidied it away: ask again shortly
                        Err(Trouble::Missing) => {
                            stop.lock().unwrap().get_or_insert(Trouble::Offline);
                        }
                        Err(t) => {
                            stop.lock().unwrap().get_or_insert(t);
                        }
                    }
                }
            });
        }
    });
    let out = out.into_inner().unwrap();
    mark_safe(c, out.iter().filter(|x| x.1).map(|x| x.0)).map_err(db)?;
    let mut again = false;
    for (id, _) in out.iter().filter(|x| !x.1) {
        c.execute("UPDATE files SET state=4,hash=NULL WHERE id=?1", [id]).map_err(db)?;
        again = true;
    }
    if again {
        e.scan_later(folder, e.tune.settle.min(30));
    }
    e.progress(|l| l.sent_now = 0);
    e.changed();
    match stop.into_inner().unwrap() {
        Some(t) => Err(t),
        None => Ok(()),
    }
}

fn mark_safe(c: &mut Connection, ids: impl Iterator<Item = i64>) -> rusqlite::Result<()> {
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    {
        let day = now() / 86400;
        let mut up = tx.prepare("UPDATE files SET state=8,by='you' WHERE id=?1")?;
        let mut log = tx.prepare(
            "INSERT INTO sent_log(folder,day,n,auto) SELECT folder,?2,1,auto FROM files WHERE id=?1 AND agreed>0 ON CONFLICT(folder,day,auto) DO UPDATE SET n=n+1")?;
        for id in ids {
            up.execute([id])?;
            log.execute(params![id, day])?;
        }
    }
    tx.commit()
}

static SPEED_BYTES: AtomicU64 = AtomicU64::new(0);
static SPEED_MS: AtomicU64 = AtomicU64::new(0);

/// Measured upload speed in bytes per second, once enough has been sent.
pub fn speed() -> Option<u64> {
    let (b, ms) = (SPEED_BYTES.load(Relaxed), SPEED_MS.load(Relaxed));
    (b > 2_000_000 && ms > 500).then(|| b * 1000 / ms)
}

fn send_one(e: &Inner, net: &Net, path: &std::path::Path, i: &Item) -> Result<(), Trouble> {
    let mut f = File::open(path).map_err(|_| Trouble::Mismatch)?;
    let size = i.size as u64;
    if f.metadata().map(|m| m.len()).ok() != Some(size) {
        return Err(Trouble::Mismatch);
    }
    let (loc, mut off) = match net.create(&i.hash, size)? {
        Created::Held => return Ok(()),
        Created::At(l, o) => (l, o),
    };
    // At least one piece, even an empty one: when everything had arrived but was
    // never filed, that is what makes the server file it.
    loop {
        if !e.may_send() {
            return Err(Trouble::Offline);
        }
        let piece = e.piece().min(size - off);
        let t = std::time::Instant::now();
        match net.patch(&loc, &mut f, off, piece) {
            Ok(n) => {
                SPEED_BYTES.fetch_add(n - off, Relaxed);
                SPEED_MS.fetch_add(t.elapsed().as_millis() as u64, Relaxed);
                e.progress(|l| l.sent_bytes += n - off);
                off = n;
                if off >= size {
                    return Ok(());
                }
            }
            // a proxy in between allows less at a time
            Err(Trouble::TooLarge) if e.piece() > 128 * 1024 => e.smaller_piece(),
            // Damaged on the way, and the server has thrown it away. If the file
            // is still the one that was agreed to, it simply goes again.
            Err(Trouble::Mismatch) if hash_reader(File::open(path).map_err(|_| Trouble::Mismatch)?).is_ok_and(|(h, _)| h == i.hash) => return Err(Trouble::Offline),
            Err(t) => return Err(t),
        }
    }
}

fn finished(e: &Inner, c: &mut Connection, id: &str) -> Result<()> {
    let left: i64 = c.query_row("SELECT COUNT(*) FROM files WHERE folder=?1 AND state=7 AND gone IS NULL", [id], |r| r.get(0))?;
    if left > 0 {
        return Ok(());
    }
    let key = format!("batch-{id}");
    if let Some(b) = index::get::<Value>(c, &key)? {
        index::unset(c, &key)?;
        let n = b["n"].as_i64().unwrap_or(0) as u64;
        if n > 0 && b["auto"] == json!(false) {
            let f = index::folder(c, id)?;
            index::notice(c, &format!("finished-{id}"), &format!("{} from {} {} safe in the family archive.", items(n), f.name, if n == 1 { "is" } else { "are" }))?;
            index::put(c, "last_done", &json!({"folder": id, "n": n, "at": now()}))?;
        }
    }
    e.checkin_soon();
    e.changed();
    Ok(())
}

/// What went by itself in the last seven days, per folder.
pub fn weekly(c: &Connection) -> Result<Option<String>> {
    let day = now() / 86400;
    let rows: HashMap<String, i64> = c
        .prepare("SELECT f.name,SUM(n) FROM sent_log l JOIN folders f ON f.id=l.folder WHERE l.auto=1 AND l.day>?1 GROUP BY f.id")?
        .query_map([day - 7], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let total: i64 = rows.values().sum();
    Ok((total > 0).then(|| {
        let mut names: Vec<&String> = rows.keys().collect();
        names.sort();
        let from = if names.len() == 1 { names[0].clone() } else { format!("{} folders", names.len()) };
        format!("This week, {} new {} from {from} {} added.", commas(total as u64), if total == 1 { "item" } else { "items" }, if total == 1 { "was" } else { "were" })
    }))
}
