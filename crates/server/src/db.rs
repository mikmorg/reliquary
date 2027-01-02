use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};
use std::path::Path;
use std::time::Duration;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS persons(
  id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE COLLATE NOCASE, created INTEGER NOT NULL,
  removals INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS computers(
  id INTEGER PRIMARY KEY, person INTEGER NOT NULL REFERENCES persons(id), name TEXT NOT NULL, os TEXT NOT NULL,
  token_hash TEXT NOT NULL UNIQUE, state TEXT NOT NULL, created INTEGER NOT NULL, last_seen INTEGER NOT NULL,
  version TEXT NOT NULL DEFAULT '', status TEXT NOT NULL DEFAULT '{}');
CREATE TABLE IF NOT EXISTS invites(
  code_hash TEXT PRIMARY KEY, person INTEGER NOT NULL REFERENCES persons(id), expires INTEGER NOT NULL,
  created INTEGER NOT NULL, used INTEGER);
CREATE TABLE IF NOT EXISTS blobs(
  hash TEXT PRIMARY KEY, size INTEGER NOT NULL, created INTEGER NOT NULL, state TEXT NOT NULL DEFAULT 'ok',
  checked INTEGER NOT NULL) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS folders(
  id TEXT PRIMARY KEY, person INTEGER NOT NULL REFERENCES persons(id), computer INTEGER NOT NULL, name TEXT NOT NULL,
  path TEXT NOT NULL, level TEXT NOT NULL, stopped INTEGER NOT NULL DEFAULT 0, settings TEXT NOT NULL DEFAULT '{}',
  created INTEGER NOT NULL, automatic INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS sightings(
  id INTEGER PRIMARY KEY AUTOINCREMENT, person INTEGER NOT NULL, computer INTEGER NOT NULL, folder TEXT NOT NULL,
  path TEXT NOT NULL, hash TEXT NOT NULL, size INTEGER NOT NULL, mtime INTEGER NOT NULL, seen_at INTEGER NOT NULL,
  level TEXT NOT NULL, removed INTEGER, shown INTEGER, alone INTEGER NOT NULL DEFAULT 0,
  decided INTEGER, UNIQUE(computer, folder, path, hash));
CREATE INDEX IF NOT EXISTS sightings_hash ON sightings(hash, person, removed);
CREATE INDEX IF NOT EXISTS sightings_person ON sightings(person, id);
CREATE TABLE IF NOT EXISTS reports(
  id INTEGER PRIMARY KEY, person INTEGER NOT NULL, computer INTEGER NOT NULL, folder TEXT NOT NULL, at INTEGER NOT NULL,
  body TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS requests(
  id INTEGER PRIMARY KEY, kind TEXT NOT NULL, person INTEGER NOT NULL, computer INTEGER, folder TEXT, ids TEXT NOT NULL DEFAULT '[]',
  state TEXT NOT NULL DEFAULT 'open', reason TEXT, created INTEGER NOT NULL, decided INTEGER);
CREATE TABLE IF NOT EXISTS reviews(
  id INTEGER PRIMARY KEY AUTOINCREMENT, person INTEGER NOT NULL, folder TEXT NOT NULL, sub TEXT NOT NULL, doubt INTEGER NOT NULL,
  ids TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS verdicts(hash TEXT PRIMARY KEY, fine INTEGER NOT NULL, why TEXT NOT NULL, at INTEGER NOT NULL) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS purges(hash TEXT PRIMARY KEY, after INTEGER NOT NULL) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS uploads(
  id TEXT PRIMARY KEY, computer INTEGER NOT NULL, hash TEXT NOT NULL, size INTEGER NOT NULL, created INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS news(
  id INTEGER PRIMARY KEY, key TEXT NOT NULL, urgent INTEGER NOT NULL, text TEXT NOT NULL, created INTEGER NOT NULL, mailed INTEGER);
CREATE INDEX IF NOT EXISTS news_key ON news(key, created);
CREATE TABLE IF NOT EXISTS contacts(computer INTEGER NOT NULL, day INTEGER NOT NULL, PRIMARY KEY(computer, day)) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS marks(key TEXT PRIMARY KEY, value TEXT NOT NULL);
";

/// Open the catalogue. The service and the organiser's command use it at the
/// same time, hence WAL and the busy timeout. FULL makes a commit survive a
/// power cut, which is what allows the server to say "safe".
pub fn open(data: &Path) -> Result<Connection> {
    let mut c = Connection::open(data.join("catalogue.sqlite"))?;
    c.busy_timeout(Duration::from_secs(30))?;
    // A transaction that reads first and writes later is refused outright when
    // another thread has written in between. So each takes its turn at the start.
    c.set_transaction_behavior(rusqlite::TransactionBehavior::Immediate);
    c.pragma_update(None, "journal_mode", "WAL")?;
    c.pragma_update(None, "synchronous", "FULL")?;
    c.pragma_update(None, "foreign_keys", "ON")?;
    c.execute_batch(SCHEMA)?;
    // `alone`: its owner wants the organiser to look it over, and no service.
    // `shown` says whether the family may see what is kept for it: 1 yes, 0 no,
    // and nothing while it waits to be looked over. What an older version took
    // in waits too.
    // `decided` says who settled that: the number of the organiser's batch, the
    // same below zero when a picture was named by itself, and 0 for Claude.
    // The same content of one person is decided about once, wherever it is.
    for (table, column, kind) in [("sightings", "shown", "INTEGER"), ("folders", "automatic", "INTEGER NOT NULL DEFAULT 0"), ("sightings", "alone", "INTEGER NOT NULL DEFAULT 0"), ("sightings", "decided", "INTEGER")] {
        let new: bool = c.query_row("SELECT NOT EXISTS(SELECT 1 FROM pragma_table_info(?1) WHERE name=?2)", [table, column], |r| r.get(0))?;
        if !new {
            continue;
        }
        let tx = c.transaction()?;
        match tx.execute(&format!("ALTER TABLE {table} ADD COLUMN {column} {kind}"), []) {
            // What was decided before this was written down. Which word kept
            // something cannot be told any more: to show that, it has to be named.
            Ok(_) if column == "decided" => {
                tx.execute(
                    "UPDATE sightings SET decided=x.n FROM (SELECT max(r.id) n,j.value i FROM reviews r,json_each(r.ids) j WHERE r.doubt=3 GROUP BY j.value) x
                     WHERE sightings.id=x.i AND shown=1",
                    [],
                )?;
                one_decision(&tx)?;
            }
            // the service and the command may both have been first
            Err(e) if !e.to_string().contains("duplicate column") => return Err(e.into()),
            _ => {}
        }
        tx.commit()?;
    }
    c.execute_batch("CREATE INDEX IF NOT EXISTS sightings_waiting ON sightings(seen_at) WHERE level='family' AND removed IS NULL AND shown IS NULL")?;
    Ok(c)
}

/// Puts right what an older version wrote: it did not say what it let through
/// for Claude, and kept something in one folder only, while the family could
/// see the same in another.
pub fn one_decision(c: &Connection) -> Result<()> {
    c.execute("UPDATE sightings SET decided=0 WHERE decided IS NULL AND shown=1 AND hash IN (SELECT hash FROM verdicts WHERE fine=1)", [])?;
    c.execute(
        "UPDATE sightings SET shown=0,decided=(SELECT decided FROM sightings t WHERE t.hash=sightings.hash AND t.person=sightings.person AND t.shown=0 ORDER BY decided LIMIT 1)
         WHERE shown IS NOT 0 AND (person,hash) IN (SELECT person,hash FROM sightings WHERE shown=0)",
        [],
    )?;
    Ok(())
}

pub fn mark(c: &Connection, key: &str) -> Result<Option<String>> {
    Ok(c.query_row("SELECT value FROM marks WHERE key=?1", [key], |r| r.get(0)).optional()?)
}
pub fn set_mark(c: &Connection, key: &str, value: &str) -> Result<()> {
    c.execute("INSERT INTO marks VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2", params![key, value])?;
    Ok(())
}

/// Something the organiser should hear about. The key stops the same news from
/// being repeated within `quiet` seconds.
pub fn news(c: &Connection, key: &str, urgent: bool, quiet: i64, text: &str) -> Result<bool> {
    let now = crate::now();
    let recent: bool =
        c.query_row("SELECT EXISTS(SELECT 1 FROM news WHERE key=?1 AND created>?2)", params![key, now - quiet], |r| r.get(0))?;
    if recent {
        return Ok(false);
    }
    c.execute("INSERT INTO news(key,urgent,text,created) VALUES(?1,?2,?3,?4)", params![key, urgent, text, now])?;
    Ok(true)
}
