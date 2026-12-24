//! Content on disk: one plain file per unique content, named by its SHA-256.
//!
//!   blobs/<aa>/<bb>/<sha256>     finished content, never rewritten
//!   uploads/<id>                 content still arriving
//!
//! The order of writes follows the crash tests in spikes/A6-S3: data is
//! flushed, then renamed into place, then the directory is flushed, and only
//! then does the catalogue say that it is held.

use anyhow::{Context, Result, bail};
use reliquary_common::hash_reader;
use rusqlite::{Connection, OptionalExtension, params};
use std::fs::{self, File};
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub struct Store {
    pub root: PathBuf,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Commit {
    Stored,
    /// What arrived is not what was promised. Nothing was kept.
    Mismatch,
}

fn sync_dir(p: &Path) -> Result<()> {
    File::open(p)?.sync_all().with_context(|| format!("flushing {}", p.display()))
}

/// Create each missing directory and flush its parent.
fn make_dirs(p: &Path) -> Result<()> {
    if p.is_dir() {
        return Ok(());
    }
    let parent = p.parent().context("no parent")?;
    make_dirs(parent)?;
    match fs::create_dir(p) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e.into()),
    }
    sync_dir(parent)
}

impl Store {
    pub fn open(data: &Path) -> Result<Store> {
        for d in ["blobs", "uploads"] {
            make_dirs(&data.join(d))?;
        }
        Ok(Store { root: data.to_path_buf() })
    }

    pub fn blob(&self, hash: &str) -> PathBuf {
        self.root.join("blobs").join(&hash[0..2]).join(&hash[2..4]).join(hash)
    }
    pub fn upload(&self, id: &str) -> PathBuf {
        self.root.join("uploads").join(id)
    }

    /// Move a finished upload into the archive. Returns only once it would
    /// survive the power going out.
    ///
    /// The caller must hold the store lock (see `api::App::commit_lock`) so
    /// that a purge of the same content cannot run in between.
    pub fn commit(&self, c: &Connection, id: &str, hash: &str, size: u64) -> Result<Commit> {
        let from = self.upload(id);
        let f = File::open(&from)?;
        let (got, n) = hash_reader(&f)?;
        if got != hash || n != size {
            drop(f);
            fs::remove_file(&from)?;
            c.execute("DELETE FROM uploads WHERE id=?1", [id])?;
            return Ok(Commit::Mismatch);
        }
        f.sync_all()?;
        drop(f);
        let to = self.blob(hash);
        let dir = to.parent().unwrap();
        make_dirs(dir)?;
        fs::rename(&from, &to)?;
        sync_dir(dir)?;
        let now = crate::now();
        c.execute(
            "INSERT INTO blobs(hash,size,created,state,checked) VALUES(?1,?2,?3,'ok',?3)
             ON CONFLICT(hash) DO UPDATE SET state='ok', checked=?3",
            params![hash, size as i64, now],
        )?;
        c.execute("DELETE FROM uploads WHERE id=?1", [id])?;
        Ok(Commit::Stored)
    }

    pub fn held(&self, c: &Connection, hash: &str) -> Result<bool> {
        Ok(c.query_row("SELECT 1 FROM blobs WHERE hash=?1 AND state='ok'", [hash], |_| Ok(())).optional()?.is_some())
    }

    /// Delete content whose time to undo has passed and which nobody else has.
    /// The caller must hold the store lock.
    pub fn purge(&self, c: &mut Connection) -> Result<u64> {
        let now = crate::now();
        let due: Vec<String> =
            c.prepare("SELECT hash FROM purges WHERE after<=?1")?.query_map([now], |r| r.get(0))?.collect::<Result<_, _>>()?;
        let mut n = 0;
        for h in due {
            let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let wanted: bool =
                tx.query_row("SELECT EXISTS(SELECT 1 FROM sightings WHERE hash=?1 AND removed IS NULL)", [&h], |r| r.get(0))?;
            tx.execute("DELETE FROM purges WHERE hash=?1", [&h])?;
            if !wanted {
                tx.execute("DELETE FROM blobs WHERE hash=?1", [&h])?;
            }
            tx.commit()?;
            if !wanted {
                match fs::remove_file(self.blob(&h)) {
                    Ok(()) => n += 1,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => return Err(e.into()),
                }
            }
        }
        Ok(n)
    }

    /// Re-read content and compare it with its name, oldest check first.
    /// Returns the hashes that turned out missing or damaged.
    pub fn verify(&self, c: &Connection, max_bytes: u64, older_than: i64) -> Result<(u64, Vec<(String, &'static str)>)> {
        let rows: Vec<(String, i64)> = c
            .prepare("SELECT hash,size FROM blobs WHERE checked<=?1 AND state='ok' ORDER BY checked LIMIT 200000")?
            .query_map([older_than], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        let (mut done, mut bytes, mut bad) = (0u64, 0u64, vec![]);
        for (h, size) in rows {
            if bytes >= max_bytes {
                break;
            }
            let state = match File::open(self.blob(&h)) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => "missing",
                Err(e) => bail!("reading {h}: {e}"),
                Ok(f) => match hash_reader(f) {
                    Ok((got, _)) if got == h => "ok",
                    _ => "damaged",
                },
            };
            c.execute("UPDATE blobs SET state=?2, checked=?3 WHERE hash=?1", params![h, state, crate::now()])?;
            if state != "ok" {
                bad.push((h, state));
            }
            done += 1;
            bytes += size as u64;
        }
        Ok((done, bad))
    }

    pub fn free_bytes(&self) -> Result<u64> {
        let s = rustix::fs::statvfs(&self.root)?;
        Ok(s.f_bavail * s.f_frsize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use reliquary_common::hash_bytes;

    fn setup() -> (tempfile::TempDir, Store, Connection) {
        let d = tempfile::tempdir().unwrap();
        let s = Store::open(d.path()).unwrap();
        let c = crate::db::open(d.path()).unwrap();
        (d, s, c)
    }
    fn put(s: &Store, c: &Connection, body: &[u8]) -> String {
        let h = hash_bytes(body);
        fs::write(s.upload("u1"), body).unwrap();
        assert_eq!(s.commit(c, "u1", &h, body.len() as u64).unwrap(), Commit::Stored);
        h
    }

    #[test]
    fn commit_checks_content() {
        let (_d, s, c) = setup();
        let h = put(&s, &c, b"hello");
        assert!(s.held(&c, &h).unwrap());
        assert_eq!(fs::read(s.blob(&h)).unwrap(), b"hello");
        assert!(!s.upload("u1").exists());
        // wrong content under a promised name is refused and leaves nothing
        let want = hash_bytes(b"promised");
        fs::write(s.upload("u2"), b"delivered").unwrap();
        assert_eq!(s.commit(&c, "u2", &want, 9).unwrap(), Commit::Mismatch);
        assert!(!s.held(&c, &want).unwrap() && !s.blob(&want).exists() && !s.upload("u2").exists());
    }

    #[test]
    fn verify_finds_damage_and_loss() {
        let (_d, s, c) = setup();
        let a = put(&s, &c, b"aaa");
        let b = put(&s, &c, b"bbb");
        let ok = put(&s, &c, b"ccc");
        fs::write(s.blob(&a), b"aax").unwrap();
        fs::remove_file(s.blob(&b)).unwrap();
        let (n, mut bad) = s.verify(&c, u64::MAX, i64::MAX).unwrap();
        bad.sort();
        let mut want = vec![(a.clone(), "damaged"), (b.clone(), "missing")];
        want.sort();
        assert_eq!((n, bad), (3, want));
        assert!(s.held(&c, &ok).unwrap() && !s.held(&c, &a).unwrap() && !s.held(&c, &b).unwrap());
        // sending it again heals it
        put(&s, &c, b"aaa");
        assert!(s.held(&c, &a).unwrap());
    }

    #[test]
    fn purge_spares_what_someone_else_added() {
        let (_d, s, mut c) = setup();
        let mine = put(&s, &c, b"mine");
        let shared = put(&s, &c, b"shared");
        let later = put(&s, &c, b"later");
        let ins = "INSERT INTO sightings(person,computer,folder,path,hash,size,mtime,seen_at,level,removed) VALUES(?1,?1,'f',?2,?2,1,1,1,'family',?3)";
        for (p, h, r) in [(1, &mine, Some(1)), (1, &shared, Some(1)), (2, &shared, None), (1, &later, Some(1))] {
            c.execute(ins, params![p, h, r]).unwrap();
        }
        for (h, after) in [(&mine, 0), (&shared, 0), (&later, i64::MAX)] {
            c.execute("INSERT INTO purges VALUES(?1,?2)", params![h, after]).unwrap();
        }
        assert_eq!(s.purge(&mut c).unwrap(), 1);
        assert!(!s.blob(&mine).exists() && s.blob(&shared).exists() && s.blob(&later).exists());
        assert!(s.held(&c, &shared).unwrap() && s.held(&c, &later).unwrap() && !s.held(&c, &mine).unwrap());
    }
}
