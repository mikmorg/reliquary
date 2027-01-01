//! What the server does by itself: urgent mail within a minute, and once a day
//! purging, checking, a copy of the catalogue, and at most one summary email.

use crate::api::App;
use crate::{db, mail, now, when};
use anyhow::{Result, anyhow};
use reliquary_common::{how_long, human_size, items};
use rusqlite::{Connection, params};

const DAY: i64 = 86400;

const HOUR: i64 = 3600;
/// An urgent message that has waited this long for its email counts as stuck.
const STUCK_MAIL: i64 = HOUR / 4;

pub async fn run(app: App) {
    let mut every = tokio::time::interval(std::time::Duration::from_secs(60));
    loop {
        every.tick().await;
        let a = app.clone();
        match tokio::task::spawn_blocking(move || tick(&a)).await {
            Ok(Ok(())) => {}
            Ok(Err(e)) => eprintln!("background work: {e:#}"),
            Err(e) => eprintln!("background work stopped short: {e}"),
        }
    }
}

/// What happens every minute. Mail that cannot be sent must not keep the
/// daily work from being done, nor the other way round.
pub fn tick(app: &App) -> Result<()> {
    let sent = minute(app);
    let done = daily_if_due(app);
    match (sent, done) {
        (Err(a), Err(b)) => Err(anyhow!("{a:#}; {b:#}")),
        (a, b) => a.and(b),
    }
}

pub fn minute(app: &App) -> Result<()> {
    let c = db::open(&app.data)?;
    let space = check_space(app, &c);
    let rows: Vec<(i64, String)> = c
        .prepare("SELECT id,text FROM news WHERE urgent=1 AND mailed IS NULL ORDER BY id")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    for (id, text) in rows {
        let subject = text.lines().next().unwrap_or("Reliquary").to_string();
        if let Err(e) = mail::send(&app.data, &app.cfg, &format!("Reliquary: {subject}"), &text) {
            db::set_mark(&c, "mail-error", &format!("{e:#}"))?;
            return Err(e.context("an email could not be sent"));
        }
        c.execute("UPDATE news SET mailed=?2 WHERE id=?1", params![id, now()])?;
    }
    space
}

pub fn check_space(app: &App, c: &Connection) -> Result<()> {
    let free = app.store.free_bytes()?;
    let keep = app.cfg.keep_free_gb * 1_000_000_000;
    if free < keep {
        db::news(c, "full", true, DAY, &format!(
            "The archive is full\n\nOnly {} is free, and {} is kept in reserve. New files are being refused. Relatives see \"The family archive is full\" and nothing is lost.\n\nMake room, or lower keep_free_gb in {}.",
            human_size(free), human_size(keep), crate::config::Config::path(&app.data).display()))?;
    } else if free < keep * 2 {
        db::news(c, "nearly-full", true, 7 * DAY, &format!(
            "The archive is nearly full\n\n{} is free. New files are refused below {}.", human_size(free), human_size(keep)))?;
    }
    Ok(())
}

/// One part of the daily work: its name in the catalogue, what the organiser
/// reads when it fails, and the work.
type Step = (&'static str, &'static str, fn(&App, &mut Connection) -> Result<()>);

/// The summary comes last, so that it can tell what the others found.
const STEPS: [Step; 6] = [
    ("purge", "Clearing out what is no longer needed", purge),
    ("verify", "Checking the stored files", verify),
    ("look", "Looking for computers that need attention", look),
    ("review", "Looking over what is new for the family", review),
    ("backup", "Copying the catalogue", backup),
    ("digest", "Sending the daily summary", digest),
];

fn number(c: &Connection, key: &str) -> Result<i64> {
    Ok(db::mark(c, key)?.and_then(|v| v.parse().ok()).unwrap_or(0))
}

/// A round starts once a day. A part that failed is tried again every hour.
fn daily_if_due(app: &App) -> Result<()> {
    let c = db::open(&app.data)?;
    let t = now();
    // a time in the future means that the clock was wrong
    let passed = |since: i64, wait: i64| since > t || t - since >= wait;
    if passed(number(&c, "daily")?, DAY - 300) {
        return daily(app);
    }
    if passed(number(&c, "daily-tried")?, HOUR) { round(app, false) } else { Ok(()) }
}

/// All of the daily work, now.
pub fn daily(app: &App) -> Result<()> {
    round(app, true)
}

/// Each part is done whatever became of the others.
fn round(app: &App, new: bool) -> Result<()> {
    let mut c = db::open(&app.data)?;
    let t = now();
    if new {
        db::set_mark(&c, "daily", &t.to_string())?;
    }
    if db::mark(&c, "daily-first")?.is_none() {
        db::set_mark(&c, "daily-first", &t.to_string())?;
    }
    db::set_mark(&c, "daily-tried", &t.to_string())?;
    let this = number(&c, "daily")?;
    let mut failed = vec![];
    for (name, what, work) in STEPS {
        let key = format!("daily-{name}");
        if !new && number(&c, &key)? == this {
            continue;
        }
        match work(app, &mut c) {
            Ok(()) => db::set_mark(&c, &key, &this.to_string())?,
            Err(e) => {
                let e = format!("{e:#}");
                db::set_mark(&c, &format!("{key}-error"), &e)?;
                if name != "digest" {
                    db::news(&c, &format!("failing-{name}"), false, 7 * DAY, &format!(
                        "{what} did not work: {e}. It is tried again every hour. To see whether it has worked since: reliquary status"))?;
                }
                failed.push(format!("{what}: {e}"));
            }
        }
    }
    if failed.is_empty() { Ok(()) } else { Err(anyhow!("daily work: {}", failed.join("; "))) }
}

/// What the server should have done by itself and has not: a part of the
/// daily work that missed a whole day, or an urgent message that does not get
/// out. For the organiser only; `/health` says no more than that there is some.
pub fn troubles(c: &Connection) -> Result<Vec<String>> {
    let t = now();
    let mut all = vec![];
    let first = number(c, "daily-first")?;
    for (name, what, _) in STEPS {
        let last = number(c, &format!("daily-{name}"))?;
        if first == 0 || t - last.max(first) < 2 * DAY {
            continue;
        }
        let since = if last == 0 { "has never worked".into() } else { format!("last worked on {}", when(last)) };
        let why = db::mark(c, &format!("daily-{name}-error"))?.map(|e| format!(" The last error: {e}")).unwrap_or_default();
        all.push(format!("{what} {since}.{why}"));
    }
    let rows: Vec<(i64, String)> = c
        .prepare("SELECT created,text FROM news WHERE urgent=1 AND mailed IS NULL AND created<=?1 ORDER BY id")?
        .query_map([t - STUCK_MAIL], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    for (at, text) in &rows {
        all.push(format!("Not emailed to you: \"{}\", {}.", text.lines().next().unwrap_or(""), when(*at)));
    }
    if !rows.is_empty() && let Some(e) = db::mark(c, "mail-error")? {
        all.push(format!("The last error when sending email: {e}. To try it: reliquary test-mail"));
    }
    Ok(all)
}

fn purge(app: &App, c: &mut Connection) -> Result<()> {
    let t = now();
    {
        let _g = app.commit_lock.lock().unwrap();
        app.store.purge(c)?;
    }
    // uploads nobody came back for
    let old: Vec<String> =
        c.prepare("SELECT id FROM uploads WHERE created<?1")?.query_map([t - 14 * DAY], |r| r.get(0))?.collect::<Result<_, _>>()?;
    for id in old {
        let _ = std::fs::remove_file(app.store.upload(&id));
        c.execute("DELETE FROM uploads WHERE id=?1", [&id])?;
    }
    c.execute("DELETE FROM contacts WHERE day<?1", [t / DAY - CONTACT_DAYS])?;
    Ok(())
}

/// Re-read about a thirtieth of the archive each day, so all of it monthly.
fn verify(app: &App, c: &mut Connection) -> Result<()> {
    let t = now();
    let total: i64 = c.query_row("SELECT COALESCE(SUM(size),0) FROM blobs", [], |r| r.get(0))?;
    let (_, bad) = app.store.verify(c, (total as u64 / 28).max(1_000_000_000), t - 28 * DAY)?;
    if !bad.is_empty() {
        db::news(c, &format!("bad-{t}"), false, 0, &format!(
            "{} stored safely before and now {} missing or damaged on the server. The computers they came from will be asked for them again. Check the disks. Details: reliquary verify --list",
            if bad.len() == 1 { "1 file was".into() } else { format!("{} files were", bad.len()) }, if bad.len() == 1 { "is" } else { "are" }))?;
    }
    Ok(())
}

fn look(app: &App, c: &mut Connection) -> Result<()> {
    let t = now();
    silent(app, c, t)?;
    failing_updates(c, t)?;
    stuck(app, c, t)
}

/// Let through what may be, and say what waits for the organiser.
fn review(app: &App, c: &mut Connection) -> Result<()> {
    if app.cfg.review == crate::config::Review::Automatic {
        crate::review::by_itself(c, now() - app.cfg.review_days * DAY)?;
    }
    let (n, doubt) = crate::review::waiting(c)?;
    let ask = if app.cfg.review == crate::config::Review::Automatic { doubt } else { n };
    if ask > 0 {
        db::news(c, "review", false, 7 * DAY, &format!(
            "{} kept for the whole family {} for you to look over{}. Until then only you and whoever added them can see them. To begin: reliquary review",
            items(n), if n == 1 { "waits" } else { "wait" }, crate::review::of_which(doubt)))?;
    }
    Ok(())
}

/// How far back the days on which a computer was in touch are remembered.
const CONTACT_DAYS: i64 = 90;

/// Whether a computer has been quiet for longer than is usual for it, and what
/// is usual, in days. The longest gap of the last three months is left out, so
/// that one holiday does not excuse the next silence. Without enough to go by,
/// a week is long.
pub fn overdue(c: &Connection, computer: i64, last_seen: i64, silent_days: i64) -> Result<Option<Option<i64>>> {
    let days: Vec<i64> =
        c.prepare("SELECT day FROM contacts WHERE computer=?1 ORDER BY day")?.query_map([computer], |r| r.get(0))?.collect::<Result<_, _>>()?;
    let mut gaps: Vec<i64> = days.windows(2).map(|d| d[1] - d[0]).collect();
    gaps.sort();
    let usual = gaps.len().checked_sub(2).map(|i| gaps[i]);
    let limit = usual.map_or(7, |g| (2 * g).max(3)).min(silent_days);
    Ok(((now() - last_seen) / DAY >= limit).then_some(usual))
}

fn silent(app: &App, c: &Connection, t: i64) -> Result<()> {
    let days = app.cfg.silent_days;
    let rows: Vec<(i64, String, String, i64)> = c
        .prepare("SELECT k.id,p.name,k.name,k.last_seen FROM computers k JOIN persons p ON p.id=k.person WHERE k.state='active' AND k.last_seen<?1")?
        .query_map([t - days * DAY], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<Result<_, _>>()?;
    for (id, person, name, seen) in rows {
        db::news(c, &format!("silent-{id}"), false, days * DAY, &format!(
            "{person}'s computer \"{name}\" has not been in touch for {} days. If it is gone for good: reliquary disconnect \"{person}\" \"{name}\"", (t - seen) / DAY))?;
    }
    Ok(())
}

fn failing_updates(c: &Connection, t: i64) -> Result<()> {
    let rows: Vec<(i64, String, String, String)> = c
        .prepare("SELECT k.id,p.name,k.name,k.status FROM computers k JOIN persons p ON p.id=k.person WHERE k.state='active' AND k.last_seen>?1")?
        .query_map([t - 7 * DAY], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<Result<_, _>>()?;
    for (id, person, name, status) in rows {
        let secs = serde_json::from_str::<serde_json::Value>(&status).ok().and_then(|v| v["update_failing_secs"].as_i64()).unwrap_or(0);
        if secs > 7 * DAY {
            db::news(c, &format!("update-{id}"), false, 14 * DAY, &format!(
                "{person}'s computer \"{name}\" has been failing to update for {} days. It keeps working on its old version.", secs / DAY))?;
        }
    }
    Ok(())
}

/// People who may need a call: someone who joined and has added nothing, and
/// someone whose new things have waited a long time for their yes. Each is
/// said at most every thirty days.
fn stuck(app: &App, c: &Connection, t: i64) -> Result<()> {
    let touch = |seen: i64| if t - seen > 2 * DAY { format!(" The computer was last in touch {} days ago.", (t - seen) / DAY) } else { String::new() };
    let waiting = |status: &str| {
        let v = serde_json::from_str::<serde_json::Value>(status).unwrap_or_default();
        (v["waiting"].as_u64().unwrap_or(0), v["waiting_secs"].as_i64())
    };
    // joined, and nothing has arrived since
    let new: Vec<(i64, String, i64)> = c
        .prepare(
            "SELECT p.id,p.name,MIN(k.created) FROM persons p JOIN computers k ON k.person=p.id AND k.state='active'
             WHERE NOT EXISTS(SELECT 1 FROM sightings s WHERE s.person=p.id) GROUP BY p.id HAVING MIN(k.created)<=?1 ORDER BY p.id",
        )?
        .query_map([t - 5 * DAY], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    for (id, person, joined) in new {
        let (name, seen, status): (String, i64, String) = c.query_row(
            "SELECT name,last_seen,status FROM computers WHERE person=?1 AND state='active' ORDER BY last_seen DESC, id DESC LIMIT 1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let mut text = format!("{person} joined {} days ago and has added nothing yet.", (t - joined) / DAY);
        let n = waiting(&status).0;
        if n > 0 {
            text.push_str(&format!(" {} {} waiting for their OK on the computer \"{name}\".", items(n), if n == 1 { "is" } else { "are" }));
        }
        text.push_str(&touch(seen));
        text.push_str(" A call from you may help.");
        db::news(c, &format!("nothing-{id}"), false, 30 * DAY, &text)?;
    }
    // added before, and now things wait and wait
    let rows: Vec<(i64, String, String, i64, String)> = c
        .prepare(
            "SELECT k.id,p.name,k.name,k.last_seen,k.status FROM computers k JOIN persons p ON p.id=k.person
             WHERE k.state='active' AND k.last_seen>?1 AND EXISTS(SELECT 1 FROM sightings s WHERE s.person=k.person) ORDER BY k.id",
        )?
        .query_map([t - app.cfg.silent_days * DAY], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?
        .collect::<Result<_, _>>()?;
    for (id, person, name, seen, status) in rows {
        let (n, Some(secs)) = waiting(&status) else { continue };
        // the computer's own count of the wait, and the time since it said so
        let age = secs.max(0) + (t - seen).max(0);
        if n == 0 || age < 14 * DAY {
            continue;
        }
        let long = how_long(age as u64);
        let said = if n == 1 {
            format!("{person} has 1 item waiting for their OK on the computer \"{name}\", for {long}. It is not in the archive until {person} says yes in the app.")
        } else {
            format!("{person} has {} waiting for their OK on the computer \"{name}\", the oldest for {long}. They are not in the archive until {person} says yes in the app.", items(n))
        };
        db::news(c, &format!("waiting-{id}"), false, 30 * DAY, &format!("{said}{} A call from you may help.", touch(seen)))?;
    }
    Ok(())
}

/// Fourteen daily copies of the catalogue. The content itself is plain files;
/// this is what says whose they are.
fn backup(app: &App, c: &mut Connection) -> Result<()> {
    let dir = app.data.join("catalogue-copies");
    std::fs::create_dir_all(&dir)?;
    let to = dir.join(format!("{}.sqlite", chrono::Local::now().format("%Y-%m-%d")));
    let tmp = dir.join("copying.tmp");
    let _ = std::fs::remove_file(&tmp);
    c.execute("VACUUM INTO ?1", [tmp.to_string_lossy()])?;
    std::fs::File::open(&tmp)?.sync_all()?;
    std::fs::rename(&tmp, &to)?;
    let mut all: Vec<_> = std::fs::read_dir(&dir)?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "sqlite")).collect();
    all.sort();
    for p in all.iter().rev().skip(14) {
        std::fs::remove_file(p)?;
    }
    Ok(())
}

/// Whether this is the subject of a daily summary, as `digest` writes it.
pub fn is_summary(subject: &str) -> bool {
    subject.split_once(' ').is_some_and(|(n, rest)| n.parse::<u32>().is_ok() && matches!(rest, "thing to know" | "things to know"))
}

fn digest(app: &App, c: &mut Connection) -> Result<()> {
    let rows: Vec<(i64, String)> = c
        .prepare("SELECT id,text FROM news WHERE urgent=0 AND mailed IS NULL ORDER BY id")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    if rows.is_empty() {
        return Ok(());
    }
    let mut body = String::new();
    for (_, t) in &rows {
        body.push_str("- ");
        body.push_str(t);
        body.push_str("\n\n");
    }
    let open: i64 = c.query_row("SELECT COUNT(*) FROM requests WHERE state='open'", [], |r| r.get(0))?;
    if open > 0 {
        body.push_str(&format!("{open} waiting for your decision. To see them: reliquary todo\n"));
    }
    let subject = if rows.len() == 1 { "Reliquary: 1 thing to know".into() } else { format!("Reliquary: {} things to know", rows.len()) };
    mail::send(&app.data, &app.cfg, &subject, &body)?;
    for (id, _) in rows {
        c.execute("UPDATE news SET mailed=?2 WHERE id=?1", params![id, now()])?;
    }
    Ok(())
}
