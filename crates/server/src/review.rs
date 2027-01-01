//! Between arriving and being seen: what relatives keep for the whole family
//! waits here until the organiser, or the server on the organiser's behalf,
//! has let it through. It is as safe as everything else meanwhile, and whoever
//! added it can get it back. Nothing that shows one relative something of
//! another's may leave out `level='family' AND shown=1`.

use crate::store::Store;
use crate::{db, when};
use anyhow::{Context, Result, bail};
use reliquary_common::kinds::Kind;
use reliquary_common::{commas, human_size, is_safe_rel, items, names};
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::{BTreeMap, HashSet};
use std::fmt::Write as _;
use std::path::Path;

const WAITING: &str = "level='family' AND removed IS NULL AND shown IS NULL";

/// What a batch is, in the column `doubt`.
mod is {
    pub const HARMLESS: i64 = 0;
    pub const DOUBTFUL: i64 = 1;
    pub const KEPT: i64 = 2;
    /// Decided, and remembered so that the same number can take it back.
    pub const DONE: i64 = 3;
}

/// Why this may not have been meant for everyone, as far as its name tells.
/// What is in a picture, nobody here can tell.
pub fn doubt(folder: &str, path: &str) -> Option<&'static str> {
    let whole = format!("{folder}/{path}");
    if names::personal(&whole) {
        Some("a name that suggests something private")
    } else if !matches!(Kind::of(path), Kind::Picture | Kind::Video | Kind::Sound) {
        Some("not a picture, video or sound")
    } else if whole.to_lowercase().split(|c: char| !c.is_alphabetic()).any(|w| matches!(w, "scan" | "scans" | "scanned" | "screenshot" | "screenshots")) {
        Some("a scan or a picture of a screen")
    } else {
        None
    }
}

struct Row {
    id: i64,
    person: i64,
    folder: String,
    name: String,
    path: String,
    size: i64,
    mtime: i64,
    doubt: Option<&'static str>,
}
fn rows(c: &Connection, which: &str, until: i64) -> Result<Vec<Row>> {
    Ok(c.prepare(&format!(
        "SELECT s.id,s.person,s.folder,(SELECT name FROM folders WHERE id=s.folder),s.path,s.size,s.mtime,
                EXISTS(SELECT 1 FROM sightings t WHERE t.hash=s.hash AND t.person=s.person AND t.removed IS NULL AND (t.level='personal' OR t.shown=0))
         FROM sightings s WHERE {which} AND s.seen_at<=?1 ORDER BY s.path,s.id"
    ))?
    .query_map([until], |r| {
        let (name, path) = (r.get::<_, Option<String>>(3)?.unwrap_or_default(), r.get::<_, String>(4)?);
        let doubt = if r.get(7)? { Some("the same is kept between them and you elsewhere") } else { doubt(&name, &path) };
        Ok(Row { id: r.get(0)?, person: r.get(1)?, folder: r.get(2)?, name, path, size: r.get(5)?, mtime: r.get(6)?, doubt })
    })?
    .collect::<Result<_, _>>()?)
}

/// How much waits, and how much of it with a remark.
pub fn waiting(c: &Connection) -> Result<(u64, u64)> {
    let v = rows(c, WAITING, i64::MAX)?;
    Ok((v.len() as u64, v.iter().filter(|r| r.doubt.is_some()).count() as u64))
}
pub fn of_which(doubt: u64) -> String {
    if doubt == 0 { String::new() } else { format!(", {} of them possibly private", commas(doubt)) }
}

/// Let through what has waited since `until` and looks harmless.
pub fn by_itself(c: &mut Connection, until: i64) -> Result<u64> {
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let mut n = 0;
    for r in rows(&tx, WAITING, until)? {
        if r.doubt.is_none() {
            n += tx.prepare_cached("UPDATE sightings SET shown=1 WHERE id=?1")?.execute([r.id])? as u64;
        }
    }
    tx.commit()?;
    Ok(n)
}

fn plain(s: &str) -> String {
    s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect()
}

/// What there is to decide, in numbered batches. A number stands for exactly
/// what was listed under it: what arrives later gets another.
pub fn list(data: &Path, kept: bool) -> Result<String> {
    let mut c = db::open(data)?;
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let all = rows(&tx, if kept { "level='family' AND removed IS NULL AND shown=0" } else { WAITING }, i64::MAX)?;
    // doubtful ones first
    let mut groups: BTreeMap<(bool, i64, String, String), Vec<Row>> = BTreeMap::new();
    for r in all {
        let fine = !kept && r.doubt.is_none();
        let sub = r.path.split_once('/').map(|x| x.0).unwrap_or(".").to_string();
        groups.entry((fine, r.person, r.folder.clone(), sub)).or_default().push(r);
    }
    let (mut s, mut numbers, mut part) = (String::new(), vec![], None);
    for ((fine, person, folder, sub), v) in &groups {
        let kind = if kept { is::KEPT } else if *fine { is::HARMLESS } else { is::DOUBTFUL };
        let ids = serde_json::to_string(&v.iter().map(|r| r.id).collect::<Vec<_>>())?;
        let old: Option<i64> = tx
            .query_row("SELECT id FROM reviews WHERE person=?1 AND folder=?2 AND sub=?3 AND doubt=?4 AND ids=?5", params![person, folder, sub, kind, ids], |r| r.get(0))
            .optional()?;
        let n = match old {
            Some(n) => n,
            None => {
                tx.execute("INSERT INTO reviews(person,folder,sub,doubt,ids) VALUES(?1,?2,?3,?4,?5)", params![person, folder, sub, kind, ids])?;
                tx.last_insert_rowid()
            }
        };
        numbers.push(n);
        if part != Some(kind) {
            part = Some(kind);
            s.push_str(match kind {
                is::KEPT => "Kept between the person and you:\n",
                is::DOUBTFUL => "Look at these. They may not have been meant for everyone:\n",
                _ if s.is_empty() => "Nothing about these looks private:\n",
                _ => "\nNothing about these looks private:\n",
            });
        }
        let who: String = tx.query_row("SELECT name FROM persons WHERE id=?1", [person], |r| r.get(0))?;
        let place = if sub == "." { v[0].name.clone() } else { format!("{}/{sub}", v[0].name) };
        let (from, to) = (v.iter().map(|r| r.mtime).min().unwrap_or(0), v.iter().map(|r| r.mtime).max().unwrap_or(0));
        let dates = if when(from) == when(to) { when(from) } else { format!("{} to {}", when(from), when(to)) };
        let _ = writeln!(s, "{n:>4}  {who}, {}: {}, {}, {dates}", plain(&place), items(v.len() as u64), human_size(v.iter().map(|r| r.size).sum::<i64>() as u64));
        if !fine {
            for r in v.iter().take(5) {
                let _ = writeln!(s, "          {}{}", plain(&r.path), r.doubt.filter(|_| !kept).map(|d| format!("  ({d})")).unwrap_or_default());
            }
            if v.len() > 5 {
                let _ = writeln!(s, "          and {} more", commas(v.len() as u64 - 5));
            }
        }
    }
    // numbers of what is no longer so
    let old: Vec<i64> = tx
        .prepare(if kept { "SELECT id FROM reviews WHERE doubt=2" } else { "SELECT id FROM reviews WHERE doubt IN (0,1)" })?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let now: HashSet<i64> = numbers.into_iter().collect();
    for n in old.iter().filter(|n| !now.contains(n)) {
        tx.execute("DELETE FROM reviews WHERE id=?1", [n])?;
    }
    tx.commit()?;
    if s.is_empty() {
        return Ok(if kept { "You have kept nothing back.\n" } else { "Nothing is waiting to be looked over.\n" }.into());
    }
    s.push_str(if kept {
        "\nTo let the family see one after all: reliquary review show <number>\n"
    } else {
        "\nLook at a batch:             reliquary review look <number> --to <new folder>\nLet the family see it:       reliquary review show <number>   (or: show harmless)\nKeep it between them and you: reliquary review keep <number>\nOnly names and kinds are judged here. What a picture shows, only looking can tell.\n"
    });
    Ok(s)
}

fn batch(c: &Connection, n: i64) -> Result<(i64, String, String, Vec<i64>)> {
    let (kind, who, folder, ids): (i64, String, Option<String>, String) = c
        .query_row(
            "SELECT r.doubt,p.name,(SELECT name FROM folders WHERE id=r.folder),r.ids FROM reviews r JOIN persons p ON p.id=r.person WHERE r.id=?1",
            [n],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?
        .with_context(|| format!("There is no number {n}, or something in it has changed since. See: reliquary review"))?;
    Ok((kind, who, folder.unwrap_or_default(), serde_json::from_str(&ids)?))
}

pub fn decide(data: &Path, which: &[String], show: bool) -> Result<String> {
    let mut c = db::open(data)?;
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let mut numbers: Vec<i64> = vec![];
    for w in which {
        if show && w == "harmless" {
            let all: Vec<i64> = tx.prepare("SELECT id FROM reviews WHERE doubt=?1 ORDER BY id")?.query_map([is::HARMLESS], |r| r.get(0))?.collect::<Result<_, _>>()?;
            numbers.extend(all);
        } else {
            numbers.push(w.parse().ok().with_context(|| format!("\"{w}\" is not a number from the list. See: reliquary review"))?);
        }
    }
    if numbers.is_empty() {
        bail!("Which? See the numbers with: reliquary review");
    }
    let mut s = String::new();
    for n in numbers {
        let (_, who, folder, ids) = batch(&tx, n)?;
        let mut k = 0;
        for i in ids {
            k += tx.prepare_cached("UPDATE sightings SET shown=?2 WHERE id=?1 AND level='family' AND removed IS NULL")?.execute(params![i, show])? as u64;
            if !show {
                // the same file under another name, or on another computer of theirs, may not stay visible
                tx.prepare_cached("UPDATE sightings SET shown=0 WHERE level='family' AND (person,folder,hash)=(SELECT person,folder,hash FROM sightings WHERE id=?1)")?.execute([i])?;
            }
        }
        tx.execute("UPDATE reviews SET doubt=?2 WHERE id=?1", params![n, is::DONE])?;
        let folder = plain(&folder);
        let _ = if show {
            writeln!(s, "The family may see {} from {who}'s {folder}. To take that back: reliquary review keep {n}", items(k))
        } else {
            writeln!(s, "Only {who} and you can see {} from {folder}. {who} is not told: please do so yourself. To change it: reliquary review show {n}", items(k))
        };
    }
    tx.commit()?;
    Ok(s)
}

/// Copies to look at. They are ordinary files: delete the folder afterwards.
pub fn look(data: &Path, n: i64, to: &Path) -> Result<String> {
    let c = db::open(data)?;
    let store = Store::open(data)?;
    let (_, _, _, ids) = batch(&c, n)?;
    if to.exists() && std::fs::read_dir(to).map(|mut d| d.next().is_some()).unwrap_or(true) {
        bail!("{} is not an empty folder. Name a new one", to.display());
    }
    std::fs::create_dir_all(to)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(to, std::fs::Permissions::from_mode(0o700))?;
    }
    let (mut done, mut lost) = (0u64, vec![]);
    for i in ids {
        let Some((path, hash)) = c.query_row("SELECT path,hash FROM sightings WHERE id=?1 AND removed IS NULL", [i], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).optional()? else { continue };
        if !is_safe_rel(&path) {
            continue;
        }
        let mut dest = to.join(&path);
        if dest.exists() {
            // an earlier version of the same file
            dest.set_file_name(format!("{i} {}", dest.file_name().unwrap_or_default().to_string_lossy()));
        }
        std::fs::create_dir_all(dest.parent().context("a file without a folder")?)?;
        if std::fs::copy(store.blob(&hash), &dest).is_ok() { done += 1 } else { lost.push(plain(&path)) }
    }
    let mut s = format!("Copied {} to {}. Delete that folder when you have looked.\n", items(done), to.display());
    if !lost.is_empty() {
        let _ = writeln!(s, "{} could not be read from the archive: {}", items(lost.len() as u64), lost.join(", "));
    }
    let _ = writeln!(s, "Then: reliquary review show {n}   or   reliquary review keep {n}");
    Ok(s)
}
