//! Looking through a watched folder and sorting every file into its place.
//! Only reads. Nothing is sent from here except hashes, to ask which the
//! archive already holds.

use crate::engine::Inner;
use crate::index::{self, Folder, dir_is_held, phase, st};
use crate::net::Trouble;
use crate::{meta, now, platform};
use anyhow::Result;
use reliquary_common::api::MAX_HELD;
use reliquary_common::kinds::Kind;
use reliquary_common::{hash_reader, rules::Layer};
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::UNIX_EPOCH;

struct Old {
    id: i64,
    size: i64,
    ns: i64,
    state: i64,
    gone: bool,
    tiny: Option<bool>,
    hashed: bool,
    since: i64,
}

/// Why a large file that changes all the time is not looked at just now.
pub const OFTEN: &str = "Changes often";

pub fn parent(rel: &str) -> &str {
    rel.rsplit_once('/').map(|x| x.0).unwrap_or("")
}
fn layer(l: Layer) -> &'static str {
    match l {
        Layer::Builtin => "builtin",
        Layer::Organiser => "organiser",
        Layer::Person => "person",
    }
}

pub fn run(e: &Inner, c: &mut Connection, id: &str) -> Result<()> {
    let f = index::folder(c, id)?;
    if f.stopped || e.is_busy(&f.path) {
        return Ok(());
    }
    if !connected(c, &f)? {
        return Ok(());
    }
    walk(e, c, &f)?;
    hash(e, c, &f)?;
    ask(e, c, &f)?;
    finish(e, c, &f.id)
}

/// A folder that is not there is "not connected". It is never read as
/// "everything was deleted".
fn connected(c: &Connection, f: &Folder) -> Result<bool> {
    let here = f.path.is_dir() && (f.dev == 0 || platform::device(&f.path) == f.dev);
    if here != f.connected {
        c.execute("UPDATE folders SET connected=?2 WHERE id=?1", params![f.id, here])?;
    }
    Ok(here)
}

fn walk(e: &Inner, c: &mut Connection, f: &Folder) -> Result<()> {
    let rules = e.rules();
    let mut old: HashMap<String, Old> = HashMap::new();
    for row in c.prepare("SELECT rel,id,size,mtime_ns,state,gone IS NOT NULL,tiny,hash IS NOT NULL,since FROM files WHERE folder=?1")?.query_map([&f.id], |r| {
        Ok((r.get::<_, String>(0)?, Old { id: r.get(1)?, size: r.get(2)?, ns: r.get(3)?, state: r.get(4)?, gone: r.get(5)?, tiny: r.get(6)?, hashed: r.get(7)?, since: r.get(8)? }))
    })? {
        let (k, v) = row?;
        old.insert(k, v);
    }
    // a folder watched in its own right is not also part of the one around
    // it, also when it is no longer watched, and nor is a folder of someone else
    // who uses this computer: they chose who sees it, and may have chosen fewer
    let nested: HashSet<_> = index::all_folders(c)?.into_iter().filter(|o| o.id != f.id).map(|o| o.path).chain(e.others().into_iter().map(|o| o.path)).filter(|p| *p != f.path && p.starts_with(&f.path)).collect();
    let t = now();
    let first = f.phase == phase::LOOKING;
    let put = e.put_here(&f.path);
    let mut seen = 0u64;
    let mut settling = false;
    let mut skipped_dirs: Vec<(String, String, &'static str)> = vec![];
    let mut found: Vec<(String, std::fs::Metadata)> = vec![];
    let mut errors: Vec<(String, String)> = vec![];
    let rel_of = |p: &Path| p.strip_prefix(&f.path).ok().and_then(|r| r.to_str().map(|s| s.replace('\\', "/")));

    let mut it = walkdir::WalkDir::new(&f.path).follow_links(false).into_iter();
    while let Some(entry) = it.next() {
        if e.stopping() {
            return Ok(());
        }
        let entry = match entry {
            Ok(x) => x,
            Err(err) => {
                if let Some(rel) = err.path().and_then(rel_of).filter(|r| !r.is_empty()) {
                    errors.push((rel, "No permission to look inside".into()));
                }
                continue;
            }
        };
        let Some(rel) = rel_of(entry.path()) else {
            errors.push((entry.path().to_string_lossy().replace('\\', "/"), "Its name can't be read".into()));
            continue;
        };
        if rel.is_empty() {
            continue;
        }
        let ty = entry.file_type();
        if ty.is_dir() {
            if nested.contains(entry.path()) || entry.path() == e.dir {
                it.skip_current_dir();
            } else if let Some(s) = rules.skip_dir(&rel) {
                skipped_dirs.push((format!("{rel}/"), s.reason, layer(s.layer)));
                it.skip_current_dir();
            } else if entry.metadata().is_ok_and(|m| platform::is_hidden(&m)) {
                skipped_dirs.push((format!("{rel}/"), reliquary_common::rules::SYSTEM.into(), "builtin"));
                it.skip_current_dir();
            }
            continue;
        }
        if !ty.is_file() {
            continue; // links and devices
        }
        match entry.metadata() {
            Ok(m) => found.push((rel, m)),
            Err(_) => errors.push((rel, "Can't be read".into())),
        }
        seen += 1;
        if seen.is_multiple_of(500) {
            e.progress(|l| l.scanning = Some((f.id.clone(), 0, seen)));
        }
    }

    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    {
        let mut skip = tx.prepare(
            "INSERT INTO files(folder,rel,dir,name,size,mtime,mtime_ns,state,reason,layer,tiny) VALUES(?1,?2,?3,?4,?5,?6,?7,0,?8,?9,?10)
             ON CONFLICT(folder,rel) DO UPDATE SET size=?5,mtime=?6,mtime_ns=?7,state=0,held=0,hash=NULL,reason=?8,layer=?9,tiny=?10,gone=NULL",
        )?;
        let mut take = tx.prepare(
            "INSERT INTO files(folder,rel,dir,name,size,mtime,mtime_ns,state,tiny,reason) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)
             ON CONFLICT(folder,rel) DO UPDATE SET size=?5,mtime=?6,mtime_ns=?7,state=?8,tiny=?9,hash=NULL,held=0,reason=?10,layer=NULL,gone=NULL,by=NULL",
        )?;
        // when each large file last went home, for those that keep changing
        let mut sent = tx.prepare("SELECT MAX(seen_at) FROM own WHERE folder=?1 AND path=?2")?;
        let mut lately = |rel: &str, o: &Old| -> rusqlite::Result<bool> {
            let there: i64 = sent.query_row(params![f.id, rel], |r| r.get::<_, Option<i64>>(0))?.unwrap_or(0);
            Ok(now() - there.max(if o.state == st::SAFE { o.since } else { 0 }) < e.tune.often)
        };
        let mut back = tx.prepare("UPDATE files SET gone=NULL WHERE id=?1")?;
        let mut unread = tx.prepare(
            "INSERT INTO files(folder,rel,dir,name,size,mtime,mtime_ns,state,reason) VALUES(?1,?2,?3,?4,0,0,0,1,?5)
             ON CONFLICT(folder,rel) DO UPDATE SET state=1,hash=NULL,reason=?5,gone=NULL",
        )?;
        for (rel, why, l) in &skipped_dirs {
            skip.execute(params![f.id, rel, parent(rel.trim_end_matches('/')), rel, 0, 0, 0, why, l, None::<bool>])?;
            old.remove(rel);
        }
        for (rel, why) in &errors {
            let name = rel.rsplit('/').next().unwrap_or(rel);
            unread.execute(params![f.id, rel, parent(rel), name, why])?;
            old.remove(rel);
        }
        for (rel, m) in &found {
            let name = rel.rsplit('/').next().unwrap_or(rel);
            let (size, ns) = (m.len() as i64, m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_nanos() as i64).unwrap_or(0));
            let mtime = ns / 1_000_000_000;
            let was = old.remove(rel);
            let same = was.as_ref().filter(|o| o.size == size && o.ns == ns);
            // once safe, a file stays safe whatever the rules say now
            if let Some(o) = same.filter(|o| o.state == st::SAFE) {
                if o.gone {
                    back.execute([o.id])?;
                }
                continue;
            }
            let stand_in = platform::is_stand_in(m);
            let mut why = if platform::is_hidden(m) && !stand_in {
                Some(reliquary_common::rules::Skip { reason: reliquary_common::rules::SYSTEM.into(), layer: Layer::Builtin })
            } else {
                rules.skip_file(rel, m.len(), f.level, f.sw)
            };
            // Tiny pictures: the size in pixels is in the first few bytes. Real
            // photos are larger than this, so most files need no look at all.
            let mut tiny = same.and_then(|o| o.tiny);
            if why.is_none() && !stand_in && Kind::of(name) == Kind::Picture && m.len() < 150_000 {
                let t = *tiny.get_or_insert_with(|| {
                    meta::dimensions(&f.path.join(rel)).is_some_and(|(w, h)| rules.skip_small(w, h, Default::default()).is_some())
                });
                if t {
                    why = rules.skip_small(1, 1, f.sw);
                }
            }
            if let Some(s) = why {
                skip.execute(params![f.id, rel, parent(rel), name, size, mtime, ns, s.reason, layer(s.layer), tiny])?;
                continue;
            }
            let often = size >= e.tune.large && !stand_in && same.is_none_or(|o| o.state == st::SETTLING) && was.as_ref().map(|o| lately(rel, o)).transpose()?.unwrap_or(false);
            let state = if often {
                st::SETTLING
            } else if stand_in {
                st::CLOUD
            } else if !put.contains(&f.path.join(rel)) && t - (if first { mtime } else { platform::arrived(m) }) < e.tune.settle && mtime <= t && same.is_none_or(|o| !o.hashed) {
                settling = true;
                st::SETTLING
            } else {
                st::CHECK
            };
            if let Some(o) = same.filter(|o| matches!(o.state, st::NEW | st::KNOWN | st::QUEUED) || (o.state == st::CHECK && o.hashed)) {
                if o.gone {
                    back.execute([o.id])?;
                }
                continue;
            }
            take.execute(params![f.id, rel, parent(rel), name, size, mtime, ns, state, tiny, often.then_some(OFTEN)])?;
        }
        // what is left in `old` is no longer there
        let mut lost = tx.prepare("UPDATE files SET gone=?2 WHERE id=?1 AND gone IS NULL")?;
        let mut drop = tx.prepare("DELETE FROM files WHERE id=?1")?;
        for (rel, o) in &old {
            // what belongs to a folder of its own now has not gone anywhere
            let moved = !nested.is_empty() && f.path.join(rel).ancestors().any(|p| nested.contains(p));
            if o.state == st::SAFE && !moved {
                lost.execute(params![o.id, t])?;
            } else {
                drop.execute([o.id])?;
            }
        }
        tx.execute("UPDATE folders SET scanned=?2 WHERE id=?1", params![f.id, t])?;
    }
    tx.commit()?;
    if !put.is_empty() {
        e.progress(|l| l.put.retain(|p| !put.contains(p)));
        e.changed();
    }
    if settling {
        e.scan_later(&f.id, e.tune.settle + 1);
    }
    Ok(())
}

fn hash(e: &Inner, c: &mut Connection, f: &Folder) -> Result<()> {
    let todo: Vec<(i64, String, i64, i64)> = c
        .prepare("SELECT id,rel,size,mtime_ns FROM files WHERE folder=?1 AND state=4 AND hash IS NULL ORDER BY rel")?
        .query_map([&f.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<Result<_, _>>()?;
    let total: u64 = c.query_row("SELECT COUNT(*) FROM files WHERE folder=?1 AND state NOT IN (0) AND gone IS NULL", [&f.id], |r| r.get::<_, i64>(0))? as u64;
    let before = total - (todo.len() as u64).min(total);
    let held: HashSet<String> = c.prepare("SELECT hash FROM held_hashes")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    let dirs = index::held_dirs(c, &f.id)?;
    let marks: HashSet<String> =
        c.prepare("SELECT mark FROM held_dir_marks WHERE folder=?1")?.query_map([&f.id], |r| r.get(0))?.collect::<Result<_, _>>()?;
    for (i, chunk) in todo.chunks(64).enumerate() {
        let mut rows = vec![];
        for (j, (id, rel, size, ns)) in chunk.iter().enumerate() {
            if e.stopping() || !e.still_watched(&f.id) {
                return Ok(());
            }
            e.progress(|l| l.scanning = Some((f.id.clone(), before + (i * 64 + j) as u64, total)));
            let p = f.path.join(rel);
            let r = std::fs::File::open(&p).and_then(|h| {
                let (hash, n) = hash_reader(&h)?;
                let m = h.metadata()?;
                let now_ns = m.modified()?.duration_since(UNIX_EPOCH).map(|d| d.as_nanos() as i64).unwrap_or(0);
                Ok((hash, n as i64 == *size && now_ns == *ns))
            });
            rows.push(match r {
                Ok((h, true)) => (*id, rel, Some(h), None, meta::taken(&p, rel).unwrap_or(0), meta::saved(&p, rel)),
                Ok((_, false)) => (*id, rel, None, None, 0, false),
                Err(err) => {
                    let why = plain(&err, rel);
                    if why.starts_with(BUSY) {
                        e.scan_later(&f.id, e.tune.busy);
                    }
                    (*id, rel, None, Some(why), 0, false)
                }
            });
        }
        let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        for (id, rel, h, err, taken, saved) in rows {
            match (h, err) {
                (Some(h), _) => {
                    let d = parent(rel);
                    // folders held back on the old computer are known here only by their marks
                    if !marks.is_empty() {
                        let mut up = d;
                        while !up.is_empty() {
                            if marks.contains(&crate::send::dir_mark(up)) {
                                tx.execute("INSERT OR IGNORE INTO held_dirs VALUES(?1,?2,?3)", params![f.id, up, now()])?;
                                tx.execute("DELETE FROM held_dir_marks WHERE folder=?1 AND mark=?2", params![f.id, crate::send::dir_mark(up)])?;
                            }
                            up = parent(up);
                        }
                    }
                    let hb = if dir_is_held(&dirs, d) { 2 } else { held.contains(&h) as i64 };
                    tx.execute("UPDATE files SET hash=?2,held=?3,taken=?4,saved=?5 WHERE id=?1", params![id, h, hb, taken, saved])?;
                }
                (None, Some(why)) => {
                    tx.execute("UPDATE files SET state=1,reason=?2 WHERE id=?1", params![id, why])?;
                }
                // it changed while being read
                (None, None) => {
                    tx.execute("UPDATE files SET state=3 WHERE id=?1", [id])?;
                    e.scan_later(&f.id, e.tune.settle + 1);
                }
            }
        }
        tx.commit()?;
    }
    if !marks.is_empty() {
        index::refresh_held(c, &f.id)?;
    }
    Ok(())
}

const BUSY: &str = "Open in";
/// Some programs let nobody else read a file while they have it open.
fn plain(e: &std::io::Error, name: &str) -> String {
    if cfg!(windows) && matches!(e.raw_os_error(), Some(32 | 33)) {
        let ext = reliquary_common::kinds::ext(name);
        let who = match ext.as_str() {
            "pst" | "ost" => "Outlook",
            "doc" | "docx" | "docm" | "rtf" => "Word",
            "xls" | "xlsx" | "xlsm" => "Excel",
            "ppt" | "pptx" => "PowerPoint",
            "mdb" | "accdb" => "Access",
            "qbw" => "QuickBooks",
            _ => "another program",
        };
        return format!("{BUSY} {who}. It goes in soon after that is closed");
    }
    match e.kind() {
        std::io::ErrorKind::PermissionDenied => "No permission to read it".into(),
        std::io::ErrorKind::NotFound => "It has just been moved".into(),
        _ => "Can't be read".into(),
    }
}

/// Ask the archive which of the checked files it already holds.
pub fn ask(e: &Inner, c: &mut Connection, f: &Folder) -> Result<()> {
    loop {
        let hashes: Vec<String> = c
            .prepare_cached("SELECT DISTINCT hash FROM files WHERE folder=?1 AND state=4 AND hash IS NOT NULL LIMIT ?2")?
            .query_map(params![f.id, MAX_HELD as i64], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        if hashes.is_empty() {
            return Ok(());
        }
        let Some(net) = e.net() else { return Ok(()) };
        let held = match net.held(hashes.clone()) {
            Ok(h) => {
                e.reached();
                h
            }
            Err(t) => {
                e.trouble(&t);
                return if t == Trouble::Offline { Ok(()) } else { Err(t.into()) };
            }
        };
        let by: HashMap<_, _> = held.into_iter().map(|h| (h.hash, h.by)).collect();
        let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        // not before its turn has come: a report made meanwhile is older than this
        let t = now();
        {
            let mut up = tx.prepare("UPDATE files SET state=?3,by=?4,since=?5 WHERE folder=?1 AND hash=?2 AND state=4")?;
            for h in &hashes {
                let k = by.get(h);
                up.execute(params![f.id, h, if k.is_some() { st::KNOWN } else { st::NEW }, k.cloned().flatten(), t])?;
            }
        }
        tx.commit()?;
        e.changed();
    }
}

/// Everything has been looked at: decide what happens next.
pub fn finish(e: &Inner, c: &mut Connection, id: &str) -> Result<()> {
    let f = index::folder(c, id)?;
    let unasked: bool = c.query_row("SELECT EXISTS(SELECT 1 FROM files WHERE folder=?1 AND state=4)", [id], |r| r.get(0))?;
    if unasked {
        // the archive could not be reached; try again when it can
        e.scan_later(id, 60);
        return Ok(());
    }
    if f.phase == phase::LOOKING {
        if f.auto {
            // from looking to looked after in one step, so that it is never asked about
            crate::send::accept(c, id, i64::MAX, true, None, None)?;
        } else {
            c.execute("UPDATE folders SET phase=1 WHERE id=?1", [id])?;
            index::put(c, &format!("ready-{id}"), &now())?;
            crate::waiting::note(c, id)?;
        }
    } else if f.phase == phase::WATCHING {
        if f.auto {
            crate::send::accept(c, id, i64::MAX, true, None, None)?;
        } else {
            // renamed or moved, or put back: nothing new leaves, only where it is now
            c.execute("UPDATE files SET state=7 WHERE folder=?1 AND state=6 AND held=0 AND by='you'", [id])?;
            let n: i64 = c.query_row("SELECT COUNT(*) FROM files WHERE folder=?1 AND state=5 AND held=0 AND since>?2", params![id, f.scanned - 120], |r| r.get(0))?;
            if n > 0 {
                crate::waiting::note(c, id)?;
            }
        }
        vanished(c, &f)?;
    }
    e.changed();
    e.wake_sender();
    Ok(())
}

pub fn new_items(n: u64) -> String {
    if n == 1 { "1 new item".into() } else { format!("{} new items", reliquary_common::commas(n)) }
}

/// Has a whole sub-folder gone, that was safe before and is not elsewhere in a
/// watched folder either? Said once per folder.
fn vanished(c: &Connection, f: &Folder) -> Result<()> {
    let rows: Vec<(String, i64)> = c
        .prepare(
            "SELECT dir,COUNT(*) FROM files g WHERE folder=?1 AND gone IS NOT NULL AND state=8
             AND NOT EXISTS(SELECT 1 FROM files h WHERE h.hash=g.hash AND h.gone IS NULL) GROUP BY dir",
        )?
        .query_map([&f.id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let mut tops: HashMap<String, i64> = HashMap::new();
    for (dir, n) in rows {
        // the highest folder on the way that no longer exists
        let mut top = None;
        let mut d = dir.as_str();
        while !d.is_empty() {
            if f.path.join(d).exists() {
                break;
            }
            top = Some(d.to_string());
            d = parent(d);
        }
        if let Some(t) = top {
            *tops.entry(t).or_default() += n;
        }
    }
    // came back: forget about it, so that it can be said again another time
    for dir in c.prepare("SELECT dir FROM vanished WHERE folder=?1")?.query_map([&f.id], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()? {
        if !tops.contains_key(&dir) {
            c.execute("DELETE FROM vanished WHERE folder=?1 AND dir=?2", params![f.id, dir])?;
        }
    }
    for (dir, n) in tops {
        if n < 5 {
            continue;
        }
        let known = c.query_row("SELECT 1 FROM vanished WHERE folder=?1 AND dir=?2", params![f.id, dir], |_| Ok(())).optional()?.is_some();
        if !known {
            c.execute("INSERT INTO vanished(folder,dir,n,at) VALUES(?1,?2,?3,?4)", params![f.id, dir, n, now()])?;
            let name = dir.rsplit('/').next().unwrap_or(&dir);
            index::notice(c, &format!("vanished-{dir}"), &format!("The whole folder \"{name}\" is no longer on this computer. All {n} items are safe in the family archive."))?;
        }
    }
    Ok(())
}

#[cfg(all(test, windows))]
mod tests {
    /// Outlook lets nobody else read its mailbox while it runs.
    #[test]
    fn a_file_in_use_is_named_as_such() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("archive.pst");
        std::fs::write(&p, "mail").unwrap();
        let _open = std::fs::OpenOptions::new().read(true).write(true).share_mode(0).open(&p).unwrap();
        let e = std::fs::File::open(&p).unwrap_err();
        assert_eq!(super::plain(&e, "archive.pst"), "Open in Outlook. It goes in soon after that is closed");
    }
}
