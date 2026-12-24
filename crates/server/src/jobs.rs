//! What the server does by itself: urgent mail within a minute, and once a day
//! purging, checking, a copy of the catalogue, and at most one summary email.

use crate::api::App;
use crate::{db, mail, now};
use anyhow::Result;
use reliquary_common::human_size;
use rusqlite::params;

const DAY: i64 = 86400;

pub async fn run(app: App) {
    let mut tick = tokio::time::interval(std::time::Duration::from_secs(60));
    loop {
        tick.tick().await;
        let a = app.clone();
        let r = tokio::task::spawn_blocking(move || -> Result<()> {
            minute(&a)?;
            let c = db::open(&a.data)?;
            let last: i64 = db::mark(&c, "daily")?.and_then(|v| v.parse().ok()).unwrap_or(0);
            if now() - last >= DAY - 300 {
                db::set_mark(&c, "daily", &now().to_string())?;
                daily(&a)?;
            }
            Ok(())
        })
        .await;
        if let Ok(Err(e)) = r {
            eprintln!("background work: {e:#}");
        }
    }
}

pub fn minute(app: &App) -> Result<()> {
    let c = db::open(&app.data)?;
    check_space(app, &c)?;
    let rows: Vec<(i64, String)> = c
        .prepare("SELECT id,text FROM news WHERE urgent=1 AND mailed IS NULL ORDER BY id")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    for (id, text) in rows {
        let subject = text.lines().next().unwrap_or("Reliquary").to_string();
        mail::send(&app.data, &app.cfg, &format!("Reliquary: {subject}"), &text)?;
        c.execute("UPDATE news SET mailed=?2 WHERE id=?1", params![id, now()])?;
    }
    Ok(())
}

pub fn check_space(app: &App, c: &rusqlite::Connection) -> Result<()> {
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

pub fn daily(app: &App) -> Result<()> {
    let mut c = db::open(&app.data)?;
    let t = now();
    {
        let _g = app.commit_lock.lock().unwrap();
        app.store.purge(&mut c)?;
    }
    // uploads nobody came back for
    let old: Vec<String> =
        c.prepare("SELECT id FROM uploads WHERE created<?1")?.query_map([t - 14 * DAY], |r| r.get(0))?.collect::<Result<_, _>>()?;
    for id in old {
        let _ = std::fs::remove_file(app.store.upload(&id));
        c.execute("DELETE FROM uploads WHERE id=?1", [&id])?;
    }
    // re-read about a thirtieth of the archive each day, so all of it monthly
    let total: i64 = c.query_row("SELECT COALESCE(SUM(size),0) FROM blobs", [], |r| r.get(0))?;
    let (_, bad) = app.store.verify(&c, (total as u64 / 28).max(1_000_000_000), t - 28 * DAY)?;
    if !bad.is_empty() {
        db::news(&c, &format!("bad-{t}"), false, 0, &format!(
            "{} stored safely before and now {} missing or damaged on the server. The computers they came from will be asked for them again. Check the disks. Details: reliquary verify --list",
            if bad.len() == 1 { "1 file was".into() } else { format!("{} files were", bad.len()) }, if bad.len() == 1 { "is" } else { "are" }))?;
    }
    silent(app, &c, t)?;
    failing_updates(&c, t)?;
    backup(app, &c)?;
    digest(app, &c)
}

fn silent(app: &App, c: &rusqlite::Connection, t: i64) -> Result<()> {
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

fn failing_updates(c: &rusqlite::Connection, t: i64) -> Result<()> {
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

/// Fourteen daily copies of the catalogue. The content itself is plain files;
/// this is what says whose they are.
fn backup(app: &App, c: &rusqlite::Connection) -> Result<()> {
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

fn digest(app: &App, c: &rusqlite::Connection) -> Result<()> {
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
