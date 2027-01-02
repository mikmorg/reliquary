//! Between arriving and being seen: what relatives keep for the whole family
//! waits here until the organiser has let it through, or Claude has in the
//! collections the organiser put on automatic (`claude.rs`). It is as safe as
//! everything else meanwhile, and whoever added it can get it back. Nothing
//! that shows one relative something of another's may leave out
//! `level='family' AND shown=1`.

use crate::config::Config;
use crate::store::Store;
use crate::{db, page, pictures, when};
use anyhow::{Context, Result, bail};
use reliquary_common::kinds::{Kind, ext};
use reliquary_common::{commas, human_size, is_safe_rel, items, names};
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

const WAITING: &str = "level='family' AND removed IS NULL AND shown IS NULL";
const KEPT: &str = "level='family' AND removed IS NULL AND shown=0";
const PASSED: &str = "level='family' AND removed IS NULL AND shown=1 AND decided=0";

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
    /// Let through by Claude, and not looked at by the organiser since.
    pub const PASSED: i64 = 5;
    /// Some of it was decided one by one, and the rest has another number now.
    pub const PART: i64 = 6;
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
    /// What Claude said, also when that was "fine".
    why: Option<String>,
    shown: Option<bool>,
}
fn rows(c: &Connection, which: &str) -> Result<Vec<Row>> {
    Ok(c.prepare(&format!(
        "SELECT s.id,s.person,s.folder,(SELECT name FROM folders WHERE id=s.folder),s.path,s.size,s.mtime,
                s.shown IS NULL AND EXISTS(SELECT 1 FROM sightings t WHERE t.hash=s.hash AND t.person=s.person AND (t.shown=0 OR (t.level='personal' AND t.removed IS NULL))),
                s.hash,COALESCE((SELECT automatic FROM folders WHERE id=s.folder),0),v.fine,v.why,
                EXISTS(SELECT 1 FROM sightings t WHERE t.hash=s.hash AND t.alone=1),s.shown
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
            why.clone()
        } else if auto && Kind::of(&path) != Kind::Picture {
            Some("a video or sound, which Claude does not look at".into())
        } else {
            None
        };
        Ok(Row { id: r.get(0)?, person: r.get(1)?, folder: r.get(2)?, name, path, size: r.get(5)?, mtime: r.get(6)?, hash: r.get(8)?, auto, fine: fine == Some(true), doubt, why, shown: r.get(13)? })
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
    let n: i64 = c.query_row(&format!("SELECT COUNT(*) FROM sightings WHERE {PASSED}"), [], |r| r.get(0))?;
    if n > 0 {
        let _ = writeln!(s, "{} let through by Claude that you have not looked at. See: reliquary review by-claude", items(n as u64));
    }
    Ok(s)
}

/// Pictures to show to Claude: a sighting and its content, each content
/// once. Nothing with a remark, which includes what its owner wants
/// only the organiser to look at, and nothing outside what the organiser
/// put on automatic.
pub fn for_claude(c: &Connection, most: u64) -> Result<Vec<(i64, String)>> {
    let mut seen = HashSet::new();
    Ok(rows(c, &on_automatic())?
        .into_iter()
        .filter(|r| r.auto && !r.fine && r.doubt.is_none())
        .filter(|r| seen.insert(r.hash.clone()))
        .take(most as usize)
        .map(|r| (r.id, r.hash))
        .collect())
}

/// Let through what Claude found fine, where it is still Claude's to say.
pub fn by_itself(c: &mut Connection) -> Result<u64> {
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let mut n = 0;
    for r in rows(&tx, &on_automatic())? {
        if r.auto && r.fine && r.doubt.is_none() {
            n += tx.prepare_cached("UPDATE sightings SET shown=1,decided=0 WHERE id=?1")?.execute([r.id])? as u64;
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

/// Which things to list.
#[derive(Clone, Copy, PartialEq)]
enum Which {
    Waiting,
    Kept,
    /// What Claude let through and the organiser has not looked at.
    Passed,
}
impl Which {
    fn rows(self) -> &'static str {
        match self {
            Which::Waiting => WAITING,
            Which::Kept => KEPT,
            Which::Passed => PASSED,
        }
    }
    fn unsettled(self) -> &'static str {
        match self {
            Which::Waiting => "s.shown IS NULL",
            Which::Kept => "s.shown=0",
            Which::Passed => "s.shown=1 AND s.decided=0",
        }
    }
    fn kinds(self) -> &'static str {
        match self {
            Which::Waiting => "0,1,4",
            Which::Kept => "2",
            Which::Passed => "5",
        }
    }
}

/// What there is to decide, in numbered batches. A number stands for exactly
/// what was listed under it, and each thing in it keeps its place: what
/// arrives later gets another number, and deciding about one thing in a batch
/// leaves the others where they were.
pub fn list(data: &Path, kept: bool) -> Result<String> {
    listing(data, if kept { Which::Kept } else { Which::Waiting })
}
/// What Claude let through, for the organiser to look at all the same.
pub fn by_claude(data: &Path) -> Result<String> {
    listing(data, Which::Passed)
}

struct Old {
    n: i64,
    kind: i64,
    key: (i64, String, String),
    ids: Vec<i64>,
}

fn listing(data: &Path, which: Which) -> Result<String> {
    let mut c = db::open(data)?;
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let all = rows(&tx, which.rows())?;
    let mut old: Vec<Old> = vec![];
    for row in tx
        .prepare(&format!("SELECT id,doubt,person,folder,sub,ids FROM reviews WHERE doubt IN ({}) ORDER BY id", which.kinds()))?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, (r.get(2)?, r.get(3)?, r.get(4)?), r.get::<_, String>(5)?)))?
    {
        let (n, kind, key, ids) = row?;
        old.push(Old { n, kind, key, ids: serde_json::from_str(&ids)? });
    }
    // Of those, what is not settled, here or not: what was removed could come
    // back, and nobody has seen it on this list.
    let open: HashSet<i64> = tx
        .prepare(&format!("SELECT s.id FROM reviews r,json_each(r.ids) j JOIN sightings s ON s.id=j.value WHERE r.doubt IN ({}) AND {}", which.kinds(), which.unsettled()))?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    // doubtful ones first
    let mut groups: BTreeMap<(u8, i64, String, String), Vec<Row>> = BTreeMap::new();
    for r in all {
        let part = if which != Which::Waiting || r.doubt.is_some() { 0 } else if r.auto { 2 } else { 1 };
        let sub = r.path.split_once('/').map(|x| x.0).unwrap_or(".").to_string();
        groups.entry((part, r.person, r.folder.clone(), sub)).or_default().push(r);
    }
    let (mut s, mut numbers, mut part) = (String::new(), HashSet::new(), None);
    for ((rank, person, folder, sub), v) in &groups {
        let kind = match which {
            Which::Waiting => [is::DOUBTFUL, is::HARMLESS, is::CLAUDE][*rank as usize],
            Which::Kept => is::KEPT,
            Which::Passed => is::PASSED,
        };
        let now: HashSet<i64> = v.iter().map(|r| r.id).collect();
        let key = (*person, folder.clone(), sub.clone());
        // the same batch still, if nothing came and whatever is missing was settled
        let same = old.iter().find(|o| o.kind == kind && o.key == key && o.ids.iter().filter(|i| open.contains(i)).count() == now.len() && o.ids.iter().filter(|i| now.contains(i)).count() == now.len());
        let (n, ids) = match same {
            Some(o) => (o.n, o.ids.clone()),
            None => {
                let ids: Vec<i64> = v.iter().map(|r| r.id).collect();
                tx.execute("INSERT INTO reviews(person,folder,sub,doubt,ids) VALUES(?1,?2,?3,?4,?5)", params![person, folder, sub, kind, serde_json::to_string(&ids)?])?;
                (tx.last_insert_rowid(), ids)
            }
        };
        numbers.insert(n);
        if part != Some(kind) {
            part = Some(kind);
            s.push_str(match kind {
                is::KEPT => "Kept between the person and you:\n",
                is::PASSED => "Let through by Claude. The family may see these already:\n",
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
        if matches!(kind, is::DOUBTFUL | is::KEPT) {
            for r in v.iter().take(5) {
                let place = ids.iter().position(|i| *i == r.id).unwrap_or(0) + 1;
                let _ = writeln!(s, "          {place}. {}{}", plain(&r.path), r.doubt.as_ref().filter(|_| kind == is::DOUBTFUL).map(|d| format!("  ({d})")).unwrap_or_default());
            }
            if v.len() > 5 {
                let _ = writeln!(s, "          and {} more", commas(v.len() as u64 - 5));
            }
        }
    }
    // numbers of what is no longer so; one that settled single things still can for those
    for o in old.iter().filter(|o| !numbers.contains(&o.n)) {
        let single: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM sightings s, json_each((SELECT ids FROM reviews WHERE id=?1)) j WHERE s.id=j.value AND s.decided=-?1)", [o.n], |r| r.get(0))?;
        if single {
            tx.execute("UPDATE reviews SET doubt=?2 WHERE id=?1", params![o.n, is::PART])?;
        } else {
            tx.execute("DELETE FROM reviews WHERE id=?1", [o.n])?;
        }
    }
    tx.commit()?;
    let autos = if which == Which::Kept { String::new() } else { automatic(&c)? };
    let mut s = s.trim_start().to_string(); // always begins with a heading
    if s.is_empty() {
        return Ok(match which {
            Which::Waiting => format!("Nothing is waiting to be looked over.\n{autos}"),
            Which::Kept => "You have kept nothing back.\n".into(),
            Which::Passed => format!("Claude has let nothing through that you have not looked at.\n{autos}"),
        });
    }
    s.push_str(match which {
        Which::Waiting => "\nLook at a batch:             reliquary review look <number> --to <new folder>\nLet the family see it:       reliquary review show <number>   (or: show harmless)\nKeep it between them and you: reliquary review keep <number>\nOnly some of it:             reliquary review keep <number> --only 3,7-9   (the places of the things in it)\nLet Claude look over one collection: reliquary review auto \"<name>\" \"<folder>\"\nThe remarks go by names and kinds, and by what Claude said. Without Claude, only looking can tell what a picture shows.\n",
        Which::Kept => "\nTo let the family see one after all: reliquary review show <number>   (only some of it: --only 3,7-9)\n",
        Which::Passed => "\nLook at a batch:             reliquary review look <number> --to <new folder>\nTake some of it back:        reliquary review keep <number> --only 3,7-9\nTake all of it back:         reliquary review keep <number>\nIt is fine, do not list it:  reliquary review show <number>\n",
    });
    s.push_str(&autos);
    Ok(s)
}

struct Batch {
    kind: i64,
    who: String,
    folder: String,
    /// In the order in which they were listed. Their places count from 1.
    ids: Vec<i64>,
}
fn batch(c: &Connection, n: i64) -> Result<Batch> {
    let (kind, who, folder, ids): (i64, String, Option<String>, String) = c
        .query_row(
            "SELECT r.doubt,p.name,(SELECT name FROM folders WHERE id=r.folder),r.ids FROM reviews r JOIN persons p ON p.id=r.person WHERE r.id=?1",
            [n],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?
        .with_context(|| format!("There is no number {n}, or something in it has changed since. See: reliquary review"))?;
    Ok(Batch { kind, who, folder: plain(&folder.unwrap_or_default()), ids: serde_json::from_str(&ids)? })
}

/// "3,7-9": places in a batch of `of` things, in order and each once.
fn places(text: &str, of: usize) -> Result<Vec<usize>> {
    let mut v = BTreeSet::new();
    for part in text.split(',').map(str::trim) {
        let (a, b) = part.split_once('-').unwrap_or((part, part));
        let number = |s: &str| s.trim().parse::<usize>().ok().filter(|n| (1..=of).contains(n));
        match (number(a), number(b)) {
            (Some(a), Some(b)) if a <= b => v.extend(a..=b),
            _ => bail!("\"{part}\" is no place in that batch. It has {}: write them like 3,7-9. Nothing was changed", items(of as u64)),
        }
    }
    Ok(v.into_iter().collect())
}

/// Places, as they are written on the command line.
fn written(v: &[usize]) -> String {
    let mut s = String::new();
    let mut i = 0;
    while i < v.len() {
        let mut j = i;
        while j + 1 < v.len() && v[j + 1] == v[j] + 1 {
            j += 1;
        }
        let _ = write!(s, "{}{}", if i == 0 { "" } else { "," }, v[i]);
        if j > i {
            let _ = write!(s, "-{}", v[j]);
        }
        i = j + 1;
    }
    s
}

/// What a word about a whole batch is about. Not what was settled one by one
/// or under another number: a "show" for the rest must never bring out what
/// was kept.
fn open_to(n: i64, kind: i64) -> String {
    match kind {
        is::KEPT => format!("shown=0 AND decided IS NOT -{n}"),
        is::PASSED => "decided=0".into(),
        is::DONE => format!("decided={n}"),
        _ => "shown IS NULL OR decided=0".into(),
    }
}

/// The things in a batch that a decision is about.
#[derive(Default)]
struct About {
    ids: Vec<i64>,
    /// How many of those are there now, for the family or for it to see.
    live: u64,
    gone: u64,
    /// Left as they are, and whether the family may see them.
    apart: Vec<(i64, Option<bool>)>,
}
/// What is removed, or personal by now, is kept with the others: it may come
/// back. It is not shown with them, but a copy of it that number `n` kept is.
fn about(c: &Connection, n: i64, ids: &[i64], open: &str, show: bool) -> Result<About> {
    let mut a = About::default();
    let mut q = c.prepare(&format!(
        "SELECT COALESCE({open},0),level='family' AND removed IS NULL,shown,
                shown=0 AND abs(decided)=?2 AND EXISTS(SELECT 1 FROM sightings t WHERE t.hash=s.hash AND t.person=s.person AND t.level='family' AND t.removed IS NULL AND t.shown=0)
         FROM sightings s WHERE id=?1"
    ))?;
    for i in ids {
        let found = q.query_row([*i, n], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, Option<bool>>(2)?, r.get::<_, Option<bool>>(3)? == Some(true)))).optional()?;
        let Some((open, live, shown, copy)) = found else { continue };
        match (open, live) {
            (true, true) => a.live += 1,
            (false, false) if shown.is_some() => a.apart.push((*i, shown)),
            (_, false) => a.gone += 1,
            (false, true) => a.apart.push((*i, shown)),
        }
        if open && (live || !show || copy) {
            a.ids.push(*i);
        }
    }
    Ok(a)
}

/// Writes it down, for the same content of that person wherever it is. `by` is
/// the number of the batch, below zero for what was named by itself. Returns how
/// much else the family sees differently now, and words about the rest.
fn settle(c: &Connection, a: &About, show: bool, by: i64) -> Result<(u64, String)> {
    const SAME: &str = "(person,hash)=(SELECT person,hash FROM sightings WHERE id=?1)";
    let ids: HashSet<i64> = a.ids.iter().copied().collect();
    let mut copies = 0;
    {
        let mut q = c.prepare(&format!("SELECT id FROM sightings WHERE {SAME} AND level='family' AND removed IS NULL AND shown IS NOT ?2"))?;
        let mut u = c.prepare(&if show {
            // what is personal by now is looked over if it is ever opened again
            format!("UPDATE sightings SET shown=CASE level WHEN 'family' THEN 1 END,decided=CASE level WHEN 'family' THEN ?2 END WHERE {SAME}")
        } else {
            format!("UPDATE sightings SET shown=0,decided=?2 WHERE {SAME}")
        })?;
        for i in &a.ids {
            for other in q.query_map(params![i, show], |r| r.get::<_, i64>(0))? {
                copies += !ids.contains(&other?) as u64;
            }
            u.execute(params![i, by])?;
        }
    }
    if !show && !a.ids.is_empty() {
        // a list of what is kept does not stand for what was kept after it
        c.execute(
            "UPDATE reviews SET doubt=?2 WHERE doubt=?3 AND id<>abs(?1) AND EXISTS(SELECT 1 FROM json_each(ids) j JOIN sightings s ON s.id=j.value WHERE s.decided=?1)",
            params![by, is::PART, is::KEPT],
        )?;
    }
    let mut s = String::new();
    if copies > 0 && a.live > 0 {
        let (are, k) = (if copies == 1 { "is" } else { "are" }, commas(copies));
        let _ = writeln!(s, "{k} more of the same from them, under another name or in another place, {are} {} too.", if show { "shown" } else { "kept" });
    }
    let (mut same, mut waits) = (0, 0);
    for (i, shown) in &a.apart {
        if shown.is_none() {
            waits += 1;
            continue;
        }
        same += (c.query_row("SELECT shown FROM sightings WHERE id=?1", [i], |r| r.get::<_, Option<bool>>(0))? == *shown) as u64;
    }
    if same > 0 {
        let _ = writeln!(s, "{} in it {} as decided before. To change one, name it with --only.", items(same), if same == 1 { "stays" } else { "stay" });
    }
    if waits > 0 {
        let _ = writeln!(s, "{} in it still {} to be looked over. See: reliquary review", items(waits), if waits == 1 { "waits" } else { "wait" });
    }
    if !show {
        s.push_str(&others(c, &a.ids)?);
    }
    Ok((copies, s))
}
/// When only copies of what is in a batch are left.
fn elsewhere(copies: u64, n: &str, who: &str, show: bool) -> String {
    let (k, same) = (items(copies), "the same is there under another name or in another place");
    if show {
        format!("What was meant in number {n} is gone, but {same}: the family may see {k} with it. To take that back: reliquary review keep {n}\n")
    } else {
        format!("What was meant in number {n} is gone, but {same}: only {who} and you can see {k} with it now. {who} is not told: please do so yourself. To change it: reliquary review show {n}\n")
    }
}
fn gone(n: u64, who: &str, show: bool) -> String {
    match n {
        0 => String::new(),
        n => format!("{} {} no longer there, or no longer for the family.{}\n", items(n), if n == 1 { "is" } else { "are" }, if show { String::new() } else { format!(" If that changes, only {who} and you can see what you keep now.") }),
    }
}

pub fn decide(data: &Path, which: &[String], show: bool) -> Result<String> {
    let mut c = db::open(data)?;
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let mut numbers: Vec<(i64, bool)> = vec![];
    for w in which {
        if show && w == "harmless" {
            let all: Vec<i64> = tx.prepare("SELECT id FROM reviews WHERE doubt=?1 ORDER BY id")?.query_map([is::HARMLESS], |r| r.get(0))?.collect::<Result<_, _>>()?;
            numbers.extend(all.into_iter().map(|n| (n, false)));
        } else {
            numbers.push((w.parse().ok().with_context(|| format!("\"{w}\" is not a number from the list. See: reliquary review"))?, true));
        }
    }
    if which.is_empty() {
        bail!("Which? See the numbers with: reliquary review");
    }
    let mut s = String::new();
    for (n, named) in numbers {
        let b = batch(&tx, n)?;
        if b.kind == is::PART {
            bail!(
                "Number {n} no longer stands for all that is in it: some of that was decided by itself or under another number. Nothing was changed.\nTo change single things in it: reliquary review {} {n} --only <places>\nWhat is still to be decided: reliquary review\nWhat you kept: reliquary review kept\nWhat Claude let through: reliquary review by-claude",
                if show { "show" } else { "keep" }
            );
        }
        // what was listed under this number and waits again may be kept by it, never shown
        let open = if show { open_to(n, b.kind) } else { format!("({}) OR shown IS NULL", open_to(n, b.kind)) };
        let a = about(&tx, n, &b.ids, &open, show)?;
        let (copies, more) = settle(&tx, &a, show, n)?;
        if !a.ids.is_empty() {
            tx.execute("UPDATE reviews SET doubt=?2 WHERE id=?1", params![n, is::DONE])?;
        }
        let (who, folder, k) = (&b.who, &b.folder, items(a.live));
        let _ = match (a.live, show) {
            (0, _) if copies > 0 => write!(s, "{}", elsewhere(copies, &n.to_string(), who, show)),
            (0, _) if !named => continue,
            (0, _) => writeln!(s, "Nothing that the family can see has changed by number {n}."),
            (_, true) => writeln!(s, "The family may see {k} from {who}'s {folder}. To take that back: reliquary review keep {n}"),
            (_, false) => writeln!(s, "Only {who} and you can see {k} from {folder}. {who} is not told: please do so yourself. To change it: reliquary review show {n}"),
        };
        s.push_str(&more);
        s.push_str(&gone(a.gone, who, show));
    }
    if s.is_empty() {
        s.push_str("Nothing is waiting that could be shown this way. See: reliquary review\n");
    }
    tx.commit()?;
    Ok(s)
}

/// The same for some things in one batch. The others stay as they are.
/// `undecided` leaves alone whatever was settled already: the page asks for
/// that, which may have been written before something was kept.
pub fn decide_only(data: &Path, n: &str, only: &str, undecided: bool, show: bool) -> Result<String> {
    let n: i64 = n.parse().ok().with_context(|| format!("\"{n}\" is not a number from the list. See: reliquary review"))?;
    let mut c = db::open(data)?;
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let b = batch(&tx, n)?;
    let picked = places(only, b.ids.len())?;
    let ids: Vec<i64> = picked.iter().map(|i| b.ids[i - 1]).collect();
    let a = about(&tx, n, &ids, if undecided { "shown IS NULL OR decided=0" } else { "1" }, show)?;
    let (copies, more) = settle(&tx, &a, show, -n)?;
    let settled: Vec<usize> = picked.iter().zip(&ids).filter(|x| a.ids.contains(x.1)).map(|x| *x.0).collect();
    let these = format!("{n} --only {}", written(&settled));
    let (who, k) = (&b.who, items(a.live));
    let mut s = match (a.live, show) {
        (0, _) if copies > 0 => elsewhere(copies, &these, who, show),
        (0, _) => "Nothing that the family can see has changed.\n".to_string(),
        (_, true) => format!("The family may see {k} from {who}'s {}:\n", b.folder),
        (_, false) => format!("Only {who} and you can see {k} from {}:\n", b.folder),
    };
    let mut named = 0;
    for place in &settled {
        let id = b.ids[place - 1];
        let (path, live): (String, bool) = tx.query_row("SELECT path,level='family' AND removed IS NULL FROM sightings WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        if live {
            let _ = writeln!(s, "          {place}. {}", plain(&path));
            named += 1;
        }
        if named == 10 {
            break;
        }
    }
    if a.live > named {
        let _ = writeln!(s, "          and {} more", commas(a.live - named));
    }
    s.push_str(&more);
    s.push_str(&gone(a.gone, who, show));
    if a.live > 0 {
        if !show {
            let _ = writeln!(s, "{who} is not told: please do so yourself.");
        }
        let _ = writeln!(s, "To change it: reliquary review {} {these}", if show { "keep" } else { "show" });
    }
    let left = match b.kind {
        is::HARMLESS | is::DOUBTFUL | is::CLAUDE => WAITING,
        is::PASSED => PASSED,
        _ => "0",
    };
    let left: i64 = tx.query_row(&format!("SELECT COUNT(*) FROM sightings WHERE {left} AND id IN (SELECT value FROM json_each((SELECT ids FROM reviews WHERE id=?1)))"), [n], |r| r.get(0))?;
    if left > 0 {
        let _ = writeln!(s, "The other {} in number {n} {}: reliquary review show {n}", items(left as u64), if b.kind == is::PASSED { "can still be seen. If you have looked at them" } else { "still wait. To let the family see them" });
    }
    tx.commit()?;
    Ok(s)
}

/// What was kept may have come from somebody else as well, who shares it.
fn others(c: &Connection, ids: &[i64]) -> Result<String> {
    let mut q = c.prepare("SELECT DISTINCT p.name FROM sightings s JOIN sightings t ON t.hash=s.hash AND t.person<>s.person JOIN persons p ON p.id=t.person WHERE s.id=?1 AND t.level='family' AND t.shown=1 AND t.removed IS NULL")?;
    let (mut who, mut n) = (BTreeSet::new(), 0);
    for i in ids {
        let v: Vec<String> = q.query_map([i], |r| r.get(0))?.collect::<Result<_, _>>()?;
        n += !v.is_empty() as u64;
        who.extend(v);
    }
    Ok(if n == 0 { String::new() } else { format!("The family can still see {} of these from {}, who added the same.\n", commas(n), who.into_iter().collect::<Vec<_>>().join(" and ")) })
}

/// A page to look a batch over on, `index.html`, with a small picture of each
/// thing in its place, and copies of the things themselves unless `small`.
/// They are ordinary files: delete the folder afterwards.
pub fn look(data: &Path, n: i64, to: &Path, only: Option<&str>, small: bool) -> Result<String> {
    let c = db::open(data)?;
    let store = Store::open(data)?;
    let b = batch(&c, n)?;
    let picked = match only {
        Some(o) => places(o, b.ids.len())?,
        None => (1..=b.ids.len()).collect(),
    };
    if to.exists() && std::fs::read_dir(to).map(|mut d| d.next().is_some()).unwrap_or(true) {
        bail!("{} is not an empty folder. Name a new one", to.display());
    }
    std::fs::create_dir_all(to)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(to, std::fs::Permissions::from_mode(0o700))?;
    }
    let mut all: HashMap<i64, Row> = rows(&c, &format!("s.level='family' AND s.removed IS NULL AND s.id IN (SELECT value FROM json_each((SELECT ids FROM reviews WHERE id={n})))"))?.into_iter().map(|r| (r.id, r)).collect();
    let (mut things, mut lost) = (vec![], vec![]);
    for place in picked {
        let id = b.ids[place - 1];
        let Some(r) = all.remove(&id) else { continue };
        if !is_safe_rel(&r.path) {
            continue;
        }
        let mut file = None;
        if !small {
            let copy = |rel: String| -> Result<String> {
                let dest = to.join(&rel);
                if dest.symlink_metadata().is_ok() {
                    bail!("there is one of that name already");
                }
                std::fs::create_dir_all(dest.parent().context("a file without a folder")?)?;
                std::fs::copy(store.blob(&r.hash), &dest)?;
                Ok(rel)
            };
            // By its place where the name will not do: an earlier version of the
            // same file, or a name this disk cannot hold.
            let ext = Some(ext(&r.path)).filter(|e| e.len() < 9 && e.bytes().all(|b| b.is_ascii_alphanumeric())).unwrap_or_default();
            match copy(format!("files/{}", r.path)).or_else(|_| copy(format!("others/{place}.{ext}"))) {
                Ok(rel) => file = Some(rel),
                Err(e) => lost.push(format!("          {place}. {} ({e})\n", plain(&r.path))),
            }
        }
        things.push((r.hash.clone(), page::Thing {
            place,
            day: when(r.mtime).split(',').next().unwrap_or("").to_string(),
            remark: r.doubt.or_else(|| r.why.map(|w| format!("Claude: {w}"))),
            settled: r.shown.filter(|s| match b.kind {
                is::KEPT => *s,
                is::PASSED => !*s,
                _ => true,
            }),
            path: plain(&r.path),
            file,
            small: None,
        }));
    }
    draw(&store, &mut things, &to.join("small"))?;
    let things: Vec<page::Thing> = things.into_iter().map(|x| x.1).collect();
    // something that is missing here could be back when the command is given
    let whole = things.len() == b.ids.len();
    let act = match b.kind {
        is::KEPT => page::Act::Show,
        is::DONE | is::PART => page::Act::Either,
        _ => page::Act::Keep,
    };
    std::fs::write(to.join("index.html"), page::html(n, &b.who, &b.folder, &things, act, whole))?;
    let mut s = format!("Open index.html in {}. It shows {} with their places, and writes the command for you.\nDelete that folder when you have looked.\n", to.display(), items(things.len() as u64));
    if !lost.is_empty() {
        let _ = writeln!(s, "{} could not be copied there:", items(lost.len() as u64));
        s.extend(lost);
    }
    s.push_str(&match whole {
        true if b.kind != is::PART => format!("Then: reliquary review show {n}   or   reliquary review keep {n}   (only some of it: --only 3,7-9)\n"),
        _ if things.is_empty() => "Nothing of it is there now, or for the family. See: reliquary review\n".into(),
        _ => {
            let these = written(&things.iter().map(|t| t.place).collect::<Vec<_>>());
            // what was kept already is not brought out by a command we wrote
            let rest = if b.kind == is::KEPT { "" } else { " --undecided" };
            format!("Then: reliquary review show {n} --only {these}{rest}   or   reliquary review keep {n} --only {these}   (or only some of these)\n")
        }
    });
    Ok(s)
}

/// Small pictures of whatever is one, a few at a time.
fn draw(store: &Store, things: &mut [(String, page::Thing)], to: &Path) -> Result<()> {
    std::fs::create_dir_all(to)?;
    let next = AtomicUsize::new(0);
    // Most pictures need little. The few huge ones take their turn, so that a
    // small computer does not run out of memory.
    let (little, huge) = (256 << 20, Mutex::new(()));
    let make = |hash: &str| {
        let blob = store.blob(hash);
        pictures::small(&blob, 640, 75, little).or_else(|e| {
            if !pictures::too_big(&e) {
                return Err(e);
            }
            let _one = huge.lock().unwrap();
            pictures::small(&blob, 640, 75, pictures::MOST)
        })
    };
    let done: Mutex<Vec<(usize, String)>> = Mutex::new(vec![]);
    let all = &*things;
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(1, |n| n.get()).min(4) {
            s.spawn(|| {
                while let Some((hash, t)) = all.get(next.fetch_add(1, Relaxed)) {
                    let i = t.place;
                    let name = format!("{i}.jpg");
                    if Kind::of(&t.path) == Kind::Picture && make(hash).and_then(|j| Ok(std::fs::write(to.join(&name), j)?)).is_ok() {
                        done.lock().unwrap().push((i, format!("small/{name}")));
                    }
                }
            });
        }
    });
    let mut done: HashMap<usize, String> = done.into_inner().unwrap().into_iter().collect();
    for (_, t) in things {
        t.small = done.remove(&t.place);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn places_in_a_batch() {
        let p = |t| super::places(t, 9).ok();
        assert_eq!(p("3, 7-9,8"), Some(vec![3, 7, 8, 9]));
        assert_eq!(super::written(&p("3, 7-9,1-2,5").unwrap()), "1-3,5,7-9");
        for bad in ["", "0", "10", "3,", "9-7", "3-", "-3", "x", "1-99999999999"] {
            assert_eq!(p(bad), None, "{bad}");
        }
    }
}
