//! Between arriving and being seen: what relatives keep for the whole family
//! waits here until the organiser has let it through, or Claude has in the
//! collections the organiser put on automatic (`claude.rs`). It is as safe as
//! everything else meanwhile, and whoever added it can get it back. Nothing
//! that shows one relative something of another's may leave out
//! `level='family' AND shown=1`.

use crate::config::Config;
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

fn on_automatic() -> String {
    format!("{WAITING} AND folder IN (SELECT id FROM folders WHERE automatic=1)")
}

/// What a batch is, in the column `doubt`.
mod is {
    pub const HARMLESS: i64 = 0;
    pub const DOUBTFUL: i64 = 1;
    pub const KEPT: i64 = 2;
    /// Decided, and remembered so that the same number can take it back.
    pub const DONE: i64 = 3;
    /// Claude looks at it before anybody has to.
    pub const CLAUDE: i64 = 4;
}

/// Why this may not have been meant for everyone, as far as its name tells.
/// What is in a picture, only looking can tell.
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
    hash: String,
    /// In a collection that Claude looks over.
    auto: bool,
    /// Claude's answer has come, and it was "fine".
    fine: bool,
    doubt: Option<String>,
}
fn rows(c: &Connection, which: &str) -> Result<Vec<Row>> {
    Ok(c.prepare(&format!(
        "SELECT s.id,s.person,s.folder,(SELECT name FROM folders WHERE id=s.folder),s.path,s.size,s.mtime,
                EXISTS(SELECT 1 FROM sightings t WHERE t.hash=s.hash AND t.person=s.person AND t.removed IS NULL AND (t.level='personal' OR t.shown=0)),
                s.hash,COALESCE((SELECT automatic FROM folders WHERE id=s.folder),0),v.fine,v.why,
                EXISTS(SELECT 1 FROM sightings t WHERE t.hash=s.hash AND t.alone=1)
         FROM sightings s LEFT JOIN verdicts v ON v.hash=s.hash WHERE {which} ORDER BY s.path,s.id"
    ))?
    .query_map([], |r| {
        let (name, path) = (r.get::<_, Option<String>>(3)?.unwrap_or_default(), r.get::<_, String>(4)?);
        let (auto, fine, why): (bool, Option<bool>, Option<String>) = (r.get(9)?, r.get(10)?, r.get(11)?);
        // whoever asked for it, and wherever else the same picture is: it is not shown to Claude
        let doubt = if auto && r.get(12)? {
            Some("its owner asked that only you look at it".into())
        } else if r.get(7)? {
            Some("the same is kept between them and you elsewhere".into())
        } else if let Some(d) = doubt(&name, &path) {
            Some(d.into())
        } else if fine == Some(false) {
            why
        } else if auto && Kind::of(&path) != Kind::Picture {
            Some("a video or sound, which Claude does not look at".into())
        } else {
            None
        };
        Ok(Row { id: r.get(0)?, person: r.get(1)?, folder: r.get(2)?, name, path, size: r.get(5)?, mtime: r.get(6)?, hash: r.get(8)?, auto, fine: fine == Some(true), doubt })
    })?
    .collect::<Result<_, _>>()?)
}

/// How much waits for the organiser, how much of that with a remark, and how
/// much is Claude's turn first.
#[derive(Default)]
pub struct Waits {
    pub you: u64,
    pub doubt: u64,
    pub claude: u64,
}
pub fn waiting(c: &Connection) -> Result<Waits> {
    let mut w = Waits::default();
    for r in rows(c, WAITING)? {
        if r.doubt.is_none() && r.auto {
            w.claude += 1;
        } else {
            w.you += 1;
            w.doubt += r.doubt.is_some() as u64;
        }
    }
    Ok(w)
}
pub fn of_which(doubt: u64) -> String {
    if doubt == 0 { String::new() } else { format!(", {} of them with a remark", commas(doubt)) }
}
/// For `reliquary status`.
pub fn in_short(c: &Connection) -> Result<String> {
    let w = waiting(c)?;
    let verb = |n| if n == 1 { "waits" } else { "wait" };
    let mut s = String::new();
    if w.you > 0 {
        let _ = writeln!(s, "{} kept for the whole family {} to be looked over{}. See: reliquary review", items(w.you), verb(w.you), of_which(w.doubt));
    }
    if w.claude > 0 {
        let _ = writeln!(s, "{} {} for Claude to look at.", items(w.claude), verb(w.claude));
        if let Some(e) = crate::claude::trouble(c)? {
            let _ = writeln!(s, "CLAUDE COULD NOT BE ASKED: {e}");
        }
    }
    Ok(s)
}

/// Pictures to show to Claude: a sighting, its content and its name, each
/// content once. Nothing with a remark, which includes what its owner wants
/// only the organiser to look at, and nothing outside what the organiser
/// put on automatic.
pub fn for_claude(c: &Connection, most: u64) -> Result<Vec<(i64, String, String)>> {
    let mut seen = HashSet::new();
    Ok(rows(c, &on_automatic())?
        .into_iter()
        .filter(|r| r.auto && !r.fine && r.doubt.is_none())
        .filter(|r| seen.insert(r.hash.clone()))
        .take(most as usize)
        .map(|r| (r.id, r.hash, r.path))
        .collect())
}

/// Let through what Claude found fine, where it is still Claude's to say.
pub fn by_itself(c: &mut Connection) -> Result<u64> {
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let mut n = 0;
    for r in rows(&tx, &on_automatic())? {
        if r.auto && r.fine && r.doubt.is_none() {
            n += tx.prepare_cached("UPDATE sightings SET shown=1 WHERE id=?1")?.execute([r.id])? as u64;
        }
    }
    tx.commit()?;
    Ok(n)
}

/// Which collections are on automatic.
fn automatic(c: &Connection) -> Result<String> {
    let v: Vec<String> = c
        .prepare("SELECT p.name||', '||f.name FROM folders f JOIN persons p ON p.id=f.person WHERE f.automatic=1 AND f.level='family' ORDER BY 1")?
        .query_map([], |r| r.get::<_, String>(0))?
        .map(|r| r.map(|s| plain(&s)))
        .collect::<Result<_, _>>()?;
    Ok(if v.is_empty() { String::new() } else { format!("\nOn automatic, looked over by Claude: {}\n", v.join("; ")) })
}

/// Hand one collection over to Claude, or take it back.
pub fn redirect(data: &Path, name: &str, folder: &str, auto: bool) -> Result<String> {
    let cfg = Config::load(data)?;
    let mut c = db::open(data)?;
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let (person, name) = crate::admin::person(&tx, name)?;
    let n = tx.execute("UPDATE folders SET automatic=?3 WHERE person=?1 AND name=?2 COLLATE NOCASE AND level='family'", params![person, folder.trim(), auto])?;
    if n == 0 {
        let all: Vec<String> = tx.prepare("SELECT DISTINCT name FROM folders WHERE person=?1 AND level='family' ORDER BY name")?.query_map([person], |r| r.get(0))?.collect::<Result<_, _>>()?;
        bail!("{name} keeps nothing called \"{folder}\" for the whole family. {}", if all.is_empty() { "There is nothing yet".into() } else { format!("There is: {}", all.join(", ")) });
    }
    let alone: i64 = tx.query_row(
        &format!("SELECT COUNT(*) FROM sightings WHERE {WAITING} AND alone=1 AND folder IN (SELECT id FROM folders WHERE person=?1 AND name=?2 COLLATE NOCASE)"),
        params![person, folder.trim()], |r| r.get(0))?;
    tx.commit()?;
    if !auto {
        return Ok(format!("You look over {name}'s {folder} yourself from now on. What the family may already see stays so.\n"));
    }
    let mut s = format!(
        "Claude looks over the pictures in {name}'s {folder} from now on, those waiting now included.\n\
         A small copy of each goes to Anthropic, without its name or whose it is. {name}'s app says so; it is kinder to tell them yourself first.\n\
         What Claude doubts, and everything that is not a picture, still waits for you. To undo: reliquary review by-hand \"{name}\" \"{folder}\"\n"
    );
    if alone > 0 {
        let _ = writeln!(s, "{name} asked that only you look at {} waiting here. {} not sent.", items(alone as u64), if alone == 1 { "It is" } else { "They are" });
    }
    if crate::claude::client(&cfg)?.is_none() {
        let _ = writeln!(s, "\nThere is no key for Claude here yet, so for now these only wait. Put one in {} under [claude], then restart the server.", Config::path(data).display());
    }
    Ok(s)
}

pub fn plain(s: &str) -> String {
    s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect()
}

/// What there is to decide, in numbered batches. A number stands for exactly
/// what was listed under it: what arrives later gets another.
pub fn list(data: &Path, kept: bool) -> Result<String> {
    let mut c = db::open(data)?;
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let all = rows(&tx, if kept { "level='family' AND removed IS NULL AND shown=0" } else { WAITING })?;
    // doubtful ones first
    let mut groups: BTreeMap<(u8, i64, String, String), Vec<Row>> = BTreeMap::new();
    for r in all {
        let part = if kept || r.doubt.is_some() { 0 } else if r.auto { 2 } else { 1 };
        let sub = r.path.split_once('/').map(|x| x.0).unwrap_or(".").to_string();
        groups.entry((part, r.person, r.folder.clone(), sub)).or_default().push(r);
    }
    let (mut s, mut numbers, mut part) = (String::new(), vec![], None);
    for ((rank, person, folder, sub), v) in &groups {
        let kind = if kept { is::KEPT } else { [is::DOUBTFUL, is::HARMLESS, is::CLAUDE][*rank as usize] };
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
                is::HARMLESS => "\nNothing about their names looks private:\n",
                _ => "\nClaude looks at these first. You need do nothing:\n",
            });
        }
        let who: String = tx.query_row("SELECT name FROM persons WHERE id=?1", [person], |r| r.get(0))?;
        let place = if sub == "." { v[0].name.clone() } else { format!("{}/{sub}", v[0].name) };
        let (from, to) = (v.iter().map(|r| r.mtime).min().unwrap_or(0), v.iter().map(|r| r.mtime).max().unwrap_or(0));
        let dates = if when(from) == when(to) { when(from) } else { format!("{} to {}", when(from), when(to)) };
        let _ = writeln!(s, "{n:>4}  {who}, {}: {}, {}, {dates}", plain(&place), items(v.len() as u64), human_size(v.iter().map(|r| r.size).sum::<i64>() as u64));
        if kind != is::HARMLESS && kind != is::CLAUDE {
            for r in v.iter().take(5) {
                let _ = writeln!(s, "          {}{}", plain(&r.path), r.doubt.as_ref().filter(|_| !kept).map(|d| format!("  ({d})")).unwrap_or_default());
            }
            if v.len() > 5 {
                let _ = writeln!(s, "          and {} more", commas(v.len() as u64 - 5));
            }
        }
    }
    // numbers of what is no longer so
    let old: Vec<i64> = tx
        .prepare(if kept { "SELECT id FROM reviews WHERE doubt=2" } else { "SELECT id FROM reviews WHERE doubt IN (0,1,4)" })?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let now: HashSet<i64> = numbers.into_iter().collect();
    for n in old.iter().filter(|n| !now.contains(n)) {
        tx.execute("DELETE FROM reviews WHERE id=?1", [n])?;
    }
    tx.commit()?;
    let autos = if kept { String::new() } else { automatic(&c)? };
    let mut s = s.trim_start().to_string(); // always begins with a heading
    if s.is_empty() {
        return Ok(if kept { "You have kept nothing back.\n".into() } else { format!("Nothing is waiting to be looked over.\n{autos}") });
    }
    s.push_str(if kept {
        "\nTo let the family see one after all: reliquary review show <number>\n"
    } else {
        "\nLook at a batch:             reliquary review look <number> --to <new folder>\nLet the family see it:       reliquary review show <number>   (or: show harmless)\nKeep it between them and you: reliquary review keep <number>\nLet Claude look over one collection: reliquary review auto \"<name>\" \"<folder>\"\nThe remarks go by names and kinds, and by what Claude said. Without Claude, only looking can tell what a picture shows.\n"
    });
    s.push_str(&autos);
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
