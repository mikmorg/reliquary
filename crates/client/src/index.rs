//! The local index: what is in the watched folders and where each file stands.

use anyhow::Result;
use reliquary_common::alone::Alone;
use reliquary_common::api::Level;
use reliquary_common::rules::Switches;
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Serialize, de::DeserializeOwned};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Where a file stands. Whether it is held back is kept apart, in `held`.
pub mod st {
    pub const SKIPPED: i64 = 0;
    pub const UNREADABLE: i64 = 1;
    /// A stand-in: the real file is still in iCloud or OneDrive.
    pub const CLOUD: i64 = 2;
    /// Still changing; looked at again soon.
    pub const SETTLING: i64 = 3;
    /// Not yet hashed, or hashed but the server has not been asked.
    pub const CHECK: i64 = 4;
    /// Not in the archive.
    pub const NEW: i64 = 5;
    /// In the archive already, but this person has not agreed to list it.
    pub const KNOWN: i64 = 6;
    /// Agreed, on its way.
    pub const QUEUED: i64 = 7;
    /// The server confirmed it.
    pub const SAFE: i64 = 8;
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS settings(k TEXT PRIMARY KEY, v TEXT NOT NULL) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS folders(
  id TEXT PRIMARY KEY, name TEXT NOT NULL, path TEXT NOT NULL, level TEXT NOT NULL, auto INTEGER NOT NULL DEFAULT 0,
  phase INTEGER NOT NULL DEFAULT 0, kind TEXT NOT NULL DEFAULT 'plain', screens INTEGER NOT NULL DEFAULT 1,
  small INTEGER NOT NULL DEFAULT 1, dev INTEGER NOT NULL DEFAULT 0, connected INTEGER NOT NULL DEFAULT 1,
  created INTEGER NOT NULL, scanned INTEGER NOT NULL DEFAULT 0, checked INTEGER NOT NULL DEFAULT 0,
  dirty INTEGER NOT NULL DEFAULT 1, asked_personal INTEGER NOT NULL DEFAULT 0, stopped INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS files(
  id INTEGER PRIMARY KEY, folder TEXT NOT NULL, rel TEXT NOT NULL, dir TEXT NOT NULL, name TEXT NOT NULL,
  size INTEGER NOT NULL, mtime INTEGER NOT NULL, mtime_ns INTEGER NOT NULL, hash TEXT, state INTEGER NOT NULL,
  held INTEGER NOT NULL DEFAULT 0, reason TEXT, layer TEXT, taken INTEGER NOT NULL DEFAULT 0, saved INTEGER NOT NULL DEFAULT 0,
  tiny INTEGER, by TEXT, since INTEGER NOT NULL DEFAULT 0, gone INTEGER, agreed INTEGER NOT NULL DEFAULT 0, auto INTEGER NOT NULL DEFAULT 0,
  UNIQUE(folder, rel));
CREATE INDEX IF NOT EXISTS files_hash ON files(hash, folder, state);
CREATE INDEX IF NOT EXISTS files_state ON files(folder, state, held);
CREATE INDEX IF NOT EXISTS files_queue ON files(state) WHERE state=7;
CREATE TABLE IF NOT EXISTS held_hashes(hash TEXT PRIMARY KEY, at INTEGER NOT NULL) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS held_dirs(folder TEXT NOT NULL, dir TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY(folder,dir)) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS held_dir_marks(folder TEXT NOT NULL, mark TEXT NOT NULL, PRIMARY KEY(folder,mark)) WITHOUT ROWID;
-- to be looked over by the organiser alone: the mark of a folder or file, and a file's content
CREATE TABLE IF NOT EXISTS alone(folder TEXT NOT NULL, kind TEXT NOT NULL, v TEXT NOT NULL, PRIMARY KEY(folder,kind,v)) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS own(
  sid INTEGER PRIMARY KEY, folder TEXT NOT NULL, path TEXT NOT NULL, hash TEXT NOT NULL, size INTEGER NOT NULL,
  mtime INTEGER NOT NULL, seen_at INTEGER NOT NULL, latest INTEGER NOT NULL DEFAULT 1);
CREATE INDEX IF NOT EXISTS own_path ON own(folder, path);
CREATE INDEX IF NOT EXISTS own_hash ON own(hash);
CREATE TABLE IF NOT EXISTS own_folders(
  id TEXT PRIMARY KEY, name TEXT NOT NULL, path TEXT NOT NULL, level TEXT NOT NULL, stopped INTEGER NOT NULL,
  computer TEXT NOT NULL, settings TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS getting(
  id INTEGER PRIMARY KEY, batch INTEGER NOT NULL, hash TEXT NOT NULL, size INTEGER NOT NULL, mtime INTEGER NOT NULL,
  dest TEXT NOT NULL, state INTEGER NOT NULL DEFAULT 0, put TEXT, error TEXT);
-- asked to be removed, until the server's own list says so too
CREATE TABLE IF NOT EXISTS asked_here(sid INTEGER PRIMARY KEY);
CREATE TABLE IF NOT EXISTS outbox(id INTEGER PRIMARY KEY, kind TEXT NOT NULL, body TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS declined(path TEXT PRIMARY KEY) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS vanished(folder TEXT NOT NULL, dir TEXT NOT NULL, n INTEGER NOT NULL, at INTEGER NOT NULL, done INTEGER NOT NULL DEFAULT 0, PRIMARY KEY(folder,dir));
CREATE TABLE IF NOT EXISTS notices(id INTEGER PRIMARY KEY, kind TEXT NOT NULL, text TEXT NOT NULL, at INTEGER NOT NULL, shown INTEGER);
CREATE TABLE IF NOT EXISTS sent_log(folder TEXT NOT NULL, day INTEGER NOT NULL, n INTEGER NOT NULL, auto INTEGER NOT NULL, PRIMARY KEY(folder,day,auto));
";

pub fn open(dir: &Path) -> Result<Connection> {
    std::fs::create_dir_all(dir)?;
    let mut c = Connection::open(dir.join("index.sqlite"))?;
    c.busy_timeout(Duration::from_secs(60))?;
    // A transaction that reads first and writes later is refused outright when
    // another thread has written in between. So each takes its turn at the start.
    c.set_transaction_behavior(rusqlite::TransactionBehavior::Immediate);
    c.pragma_update(None, "journal_mode", "WAL")?;
    c.pragma_update(None, "synchronous", "NORMAL")?;
    c.execute_batch(SCHEMA)?;
    Ok(c)
}

pub fn get<T: DeserializeOwned>(c: &Connection, k: &str) -> Result<Option<T>> {
    let v: Option<String> = c.query_row("SELECT v FROM settings WHERE k=?1", [k], |r| r.get(0)).optional()?;
    Ok(v.and_then(|v| serde_json::from_str(&v).ok()))
}
pub fn put<T: Serialize>(c: &Connection, k: &str, v: &T) -> Result<()> {
    c.execute("INSERT INTO settings VALUES(?1,?2) ON CONFLICT(k) DO UPDATE SET v=?2", params![k, serde_json::to_string(v)?])?;
    Ok(())
}
pub fn unset(c: &Connection, k: &str) -> Result<()> {
    c.execute("DELETE FROM settings WHERE k=?1", [k])?;
    Ok(())
}

/// How far a watched folder has come.
pub mod phase {
    /// Looking through it for the first time.
    pub const LOOKING: i64 = 0;
    /// The first report is ready and has not been agreed to.
    pub const REPORT: i64 = 1;
    pub const WATCHING: i64 = 2;
}

#[derive(Clone, Debug)]
pub struct Folder {
    pub id: String,
    pub name: String,
    pub path: PathBuf,
    pub level: Level,
    pub auto: bool,
    pub phase: i64,
    pub kind: String,
    pub sw: Switches,
    pub dev: i64,
    pub connected: bool,
    pub scanned: i64,
    pub checked: i64,
    pub asked_personal: bool,
    pub stopped: bool,
}

const FCOLS: &str = "id,name,path,level,auto,phase,kind,screens,small,dev,connected,scanned,checked,asked_personal,stopped";

fn folder_row(r: &Row) -> rusqlite::Result<Folder> {
    Ok(Folder {
        id: r.get(0)?,
        name: r.get(1)?,
        path: PathBuf::from(r.get::<_, String>(2)?),
        level: Level::parse(&r.get::<_, String>(3)?),
        auto: r.get(4)?,
        phase: r.get(5)?,
        kind: r.get(6)?,
        sw: Switches { screenshots: r.get(7)?, small: r.get(8)? },
        dev: r.get(9)?,
        connected: r.get(10)?,
        scanned: r.get(11)?,
        checked: r.get(12)?,
        asked_personal: r.get(13)?,
        stopped: r.get(14)?,
    })
}

/// Folders being watched, oldest first.
pub fn folders(c: &Connection) -> Result<Vec<Folder>> {
    Ok(c.prepare_cached(&format!("SELECT {FCOLS} FROM folders WHERE stopped=0 ORDER BY rowid"))?.query_map([], folder_row)?.collect::<Result<_, _>>()?)
}
/// The same with those that are no longer watched.
pub fn all_folders(c: &Connection) -> Result<Vec<Folder>> {
    Ok(c.prepare_cached(&format!("SELECT {FCOLS} FROM folders ORDER BY rowid"))?.query_map([], folder_row)?.collect::<Result<_, _>>()?)
}
pub fn folder(c: &Connection, id: &str) -> Result<Folder> {
    c.query_row(&format!("SELECT {FCOLS} FROM folders WHERE id=?1"), [id], folder_row)
        .optional()?
        .ok_or_else(|| anyhow::anyhow!("That folder is no longer looked after."))
}

/// Does `dir` lie in one of the held-back folders?
pub fn dir_is_held(held: &[String], dir: &str) -> bool {
    held.iter().any(|h| dir == h || (dir.starts_with(h.as_str()) && dir.as_bytes().get(h.len()) == Some(&b'/')))
}
pub fn held_dirs(c: &Connection, folder: &str) -> Result<Vec<String>> {
    Ok(c.prepare_cached("SELECT dir FROM held_dirs WHERE folder=?1")?.query_map([folder], |r| r.get(0))?.collect::<Result<_, _>>()?)
}

pub fn alone(c: &Connection, folder: &str) -> Result<Alone> {
    let mut a = Alone::default();
    for row in c.prepare_cached("SELECT kind,v FROM alone WHERE folder=?1")?.query_map([folder], |r| Ok((r.get::<_, String>(0)?, r.get(1)?)))? {
        let (kind, v) = row?;
        if kind == "mark" { a.marks.insert(v) } else { a.hashes.insert(v) };
    }
    Ok(a)
}
pub fn put_alone(c: &Connection, folder: &str, a: &Alone) -> Result<()> {
    for (kind, set) in [("mark", &a.marks), ("hash", &a.hashes)] {
        for v in set {
            c.execute("INSERT OR IGNORE INTO alone VALUES(?1,?2,?3)", params![folder, kind, v])?;
        }
    }
    Ok(())
}

/// Work out `held` afresh for a folder: 1 for a single item, 2 for a whole folder.
pub fn refresh_held(c: &Connection, folder: &str) -> Result<()> {
    let was: Vec<i64> = c.prepare_cached("SELECT id FROM files WHERE folder=?1 AND state=5 AND held>0")?.query_map([folder], |r| r.get(0))?.collect::<Result<_, _>>()?;
    c.execute(
        "UPDATE files SET held = hash IS NOT NULL AND EXISTS(SELECT 1 FROM held_hashes h WHERE h.hash=files.hash) WHERE folder=?1 AND state<>8",
        [folder],
    )?;
    for d in held_dirs(c, folder)? {
        c.execute(
            "UPDATE files SET held=2 WHERE folder=?1 AND state<>8 AND (dir=?2 OR substr(dir,1,length(?2)+1)=?2||'/')",
            params![folder, d],
        )?;
    }
    // something on its way that is held back now does not go
    c.execute("UPDATE files SET state=5 WHERE folder=?1 AND state=7 AND held>0", [folder])?;
    // put back: it has waited since now, not since it was first seen
    let mut back = c.prepare_cached("UPDATE files SET since=?2 WHERE id=?1 AND state=5 AND held=0")?;
    for id in was {
        back.execute(params![id, crate::now()])?;
    }
    Ok(())
}

/// Leave a word for the person. The app shows these, sparingly.
pub fn notice(c: &Connection, kind: &str, text: &str) -> Result<()> {
    // a newer word of the same kind replaces one not shown yet
    c.execute("DELETE FROM notices WHERE kind=?1 AND shown IS NULL", [kind])?;
    c.execute("INSERT INTO notices(kind,text,at) VALUES(?1,?2,?3)", params![kind, text, crate::now()])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn held_folders_do_not_catch_their_neighbours() {
        let h = vec!["Phone".to_string()];
        assert!(dir_is_held(&h, "Phone") && dir_is_held(&h, "Phone/2019"));
        assert!(!dir_is_held(&h, "Phones") && !dir_is_held(&h, "") && !dir_is_held(&h, "x/Phone"));
    }
}
