//! The organiser's command. It works on the data directory itself, so whoever
//! can log in to the server is the organiser, and nothing is added to the web.

use crate::config::Config;
use crate::store::Store;
use crate::{ago, db, now, when};
use anyhow::{Context, Result, bail};
use reliquary_common::rules::{DEFAULT_RULES, Rules};
use reliquary_common::{commas, hash_bytes, human_size, is_safe_rel, items};
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::hash::Hash;
use std::path::{Path, PathBuf};

const DAY: i64 = 86400;

pub fn rules_path(data: &Path) -> PathBuf {
    data.join("rules.txt")
}
pub fn rules_text(data: &Path) -> Result<String> {
    Ok(std::fs::read_to_string(rules_path(data)).unwrap_or_else(|_| DEFAULT_RULES.to_string()))
}

pub fn init(data: &Path, url: &str, organiser: &str) -> Result<String> {
    let p = Config::path(data);
    if p.exists() {
        bail!("{} already exists; edit it instead", p.display());
    }
    if !url.starts_with("https://") && !url.starts_with("http://") {
        bail!("The address must start with https://");
    }
    std::fs::create_dir_all(data.join("app"))?;
    let cfg = Config { url: url.trim_end_matches('/').into(), organiser: organiser.into(), ..Default::default() };
    let mut text = toml::to_string_pretty(&cfg)?.replace(
        "contact = \"\"",
        "# One line that tells relatives how to reach you when they are stuck. It is shown on their\n# invitation page and in the app. For example: \"Call Mike on 01632 960123\"\ncontact = \"\"",
    );
    text = text.replace(
        "review = ",
        "# What relatives keep for the whole family waits until it has been looked over. \"by-hand\": you\n# decide about everything, with: reliquary review. \"automatic\": after review_days the server lets\n# through what looks harmless, and only the rest waits for you.\nreview = ",
    );
    text.push_str(
        "\n# Emails to you. Remove the # signs and fill in your mail provider's details,\n# then try it with: reliquary test-mail\n#[mail]\n#to = \"you@example.org\"\n#from = \"reliquary@example.org\"\n#host = \"smtp.example.org\"\n#port = 587\n#security = \"starttls\"\n#user = \"\"\n#password = \"\"\n",
    );
    std::fs::write(&p, text)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600))?;
    }
    if !rules_path(data).exists() {
        std::fs::write(rules_path(data), DEFAULT_RULES)?;
    }
    Store::open(data)?;
    db::open(data)?;
    let mut s = format!("Ready in {}.\nSettings: {}\n", data.display(), p.display());
    if url.starts_with("http://") {
        s.push_str("Warning: this address is not https. Use it only for trying things out.\n");
    }
    s.push_str("Set \"contact\" in the settings to one line that tells relatives how to reach you.\n");
    s.push_str("Next: start \"reliquary serve\", point your reverse proxy at it, then: reliquary invite \"Name\"\n");
    Ok(s)
}

/// "12 December", in the server's own time zone.
fn day(ts: i64) -> String {
    use chrono::TimeZone;
    chrono::Local.timestamp_opt(ts, 0).single().map(|d| d.format("%-d %B").to_string()).unwrap_or_default()
}

fn person(c: &Connection, name: &str) -> Result<(i64, String)> {
    c.query_row("SELECT id,name FROM persons WHERE name=?1", [name.trim()], |r| Ok((r.get(0)?, r.get(1)?))).optional()?.with_context(|| {
        let all: Vec<String> = c
            .prepare("SELECT name FROM persons ORDER BY name")
            .and_then(|mut s| s.query_map([], |r| r.get(0))?.collect())
            .unwrap_or_default();
        if all.is_empty() { format!("I do not know \"{name}\". Nobody has been invited yet") } else { format!("I do not know \"{name}\". There is: {}", all.join(", ")) }
    })
}

pub fn invite(data: &Path, name: &str, new_computer: bool) -> Result<String> {
    let cfg = Config::load(data)?;
    let mut c = db::open(data)?;
    let name = name.trim();
    if name.is_empty() || name.len() > 80 || name.contains(['<', '>', '\n', '"']) {
        bail!("That does not look like a name");
    }
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let known: Option<i64> = tx.query_row("SELECT id FROM persons WHERE name=?1", [name], |r| r.get(0)).optional()?;
    let has_computer = match known {
        Some(id) => tx.query_row("SELECT EXISTS(SELECT 1 FROM computers WHERE person=?1)", [id], |r| r.get::<_, bool>(0))?,
        None => false,
    };
    if new_computer && !has_computer {
        // name the people there are, so a typing slip does not become a new person
        person(&tx, name)?;
        bail!("{name} has no computer yet. Leave out --new-computer");
    }
    if has_computer && !new_computer {
        bail!("{name} already has a computer here. For another or a replacement one: reliquary invite \"{name}\" --new-computer\nFor a different person with the same name, use another name");
    }
    let t = now();
    let id = match known {
        Some(id) => id,
        None => {
            tx.execute("INSERT INTO persons(name,created) VALUES(?1,?2)", params![name, t])?;
            tx.last_insert_rowid()
        }
    };
    let (life, says) = if has_computer { (DAY, "one day") } else { (14 * DAY, "14 days") };
    // an older unused invitation for the same person stops working
    tx.execute("UPDATE invites SET expires=0 WHERE person=?1 AND used IS NULL", [id])?;
    let code = crate::api::four_words();
    tx.execute("INSERT INTO invites(code_hash,person,expires,created) VALUES(?1,?2,?3,?4)", params![hash_bytes(code.as_bytes()), id, t + life, t])?;
    tx.commit()?;
    let address = cfg.url.split_once("://").map_or(cfg.url.as_str(), |x| x.1);
    let words = code.replace('-', " ");
    let hello = if has_computer {
        format!("Hi {name}. This connects your other computer to the family archive.")
    } else {
        format!("Hi {name}. I've set up a safe place at my house for the family's photos, videos and papers.")
    };
    let mut s = format!(
        "Send {name} this message. The invitation works once, within {says}.\n\n    {hello}\n\n    To join, go to {address} on your computer and type these four words:\n\n        {words}\n\n    Reading this on your computer already? Just click:\n    {}/join/{code}\n\n",
        cfg.url
    );
    if has_computer {
        s.push_str("You will be emailed when it is used. The computer gets nothing until you confirm it.\n");
    }
    if !data.join("app/Reliquary-setup.exe").exists() && !data.join("app/Reliquary.AppImage").exists() {
        let _ = write!(s, "\nThe app itself is not on the server yet. Put the installers in {} first (see docs/OPERATING.md).\n", data.join("app").display());
    }
    if cfg.contact.ends_with('…') {
        let _ = write!(s, "\nYour \"contact\" line is too long and is shown cut short: {}\nMake it shorter than 120 characters in {}.\n", cfg.contact, Config::path(data).display());
    }
    if cfg.contact.is_empty() {
        let _ = write!(s, "\nTip: set \"contact\" in {}, so that the invitation page and the app say how to reach you.\n", Config::path(data).display());
    }
    Ok(s)
}

fn ids(s: &str) -> Vec<i64> {
    serde_json::from_str(s).unwrap_or_default()
}

fn describe(c: &Connection, id: i64) -> Result<Option<(String, String)>> {
    let row = c
        .query_row(
            "SELECT r.kind,r.state,p.name,r.computer,r.folder,r.ids,r.created FROM requests r JOIN persons p ON p.id=r.person WHERE r.id=?1",
            [id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, Option<i64>>(3)?,
                    r.get::<_, Option<String>>(4)?, r.get::<_, String>(5)?, r.get::<_, i64>(6)?,
                ))
            },
        )
        .optional()?;
    let Some((kind, state, name, computer, folder, list, created)) = row else { return Ok(None) };
    let text = match kind.as_str() {
        "new_computer" => {
            let (k, os): (String, String) = c.query_row("SELECT name,os FROM computers WHERE id=?1", [computer], |r| Ok((r.get(0)?, r.get(1)?)))?;
            format!("{name} has a new computer, \"{k}\" ({os}). Is it really theirs?")
        }
        "personal" => {
            let (f, n): (String, i64) = c.query_row(
                "SELECT name,(SELECT COUNT(*) FROM sightings WHERE folder=f.id AND removed IS NULL) FROM folders f WHERE id=?1", [folder], |r| Ok((r.get(0)?, r.get(1)?)))?;
            format!("{name} asks for the folder \"{f}\" ({}) to be made personal again", items(n as u64))
        }
        _ => {
            let list = ids(&list);
            let mut size = 0i64;
            let mut names = vec![];
            for i in &list {
                if let Some((p, z)) = c.query_row("SELECT path,size FROM sightings WHERE id=?1", [i], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))).optional()? {
                    size += z;
                    if names.len() < 3 {
                        names.push(p);
                    }
                }
            }
            let more = if list.len() > 3 { format!(" and {} more", commas(list.len() as u64 - 3)) } else { String::new() };
            format!("{name} asks for {} ({}) to be removed: {}{more}", items(list.len() as u64), human_size(size as u64), names.join(", "))
        }
    };
    Ok(Some((state, format!("{text}. Asked {}.", ago(created)))))
}

pub fn todo(data: &Path) -> Result<String> {
    let c = db::open(data)?;
    let open: Vec<i64> = c.prepare("SELECT id FROM requests WHERE state='open' ORDER BY id")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    if open.is_empty() {
        return Ok("Nothing is waiting for you.\n".into());
    }
    let mut s = String::new();
    for id in open {
        if let Some((_, t)) = describe(&c, id)? {
            let _ = writeln!(s, "{id:>4}  {t}");
        }
    }
    s.push_str("\nDecide with: reliquary yes <number>   or   reliquary no <number> \"reason\"\n");
    Ok(s)
}

#[allow(clippy::type_complexity)]
fn open_request(c: &Connection, id: i64) -> Result<(String, i64, Option<i64>, Option<String>, Vec<i64>)> {
    let (kind, state, p, k, f, l): (String, String, i64, Option<i64>, Option<String>, String) = c
        .query_row("SELECT kind,state,person,computer,folder,ids FROM requests WHERE id=?1", [id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))
        })
        .optional()?
        .with_context(|| format!("There is no number {id}. See: reliquary todo"))?;
    if state != "open" {
        bail!("Number {id} was already answered \"{state}\"");
    }
    Ok((kind, p, k, f, ids(&l)))
}

pub fn yes(data: &Path, id: i64) -> Result<String> {
    let cfg = Config::load(data)?;
    let mut c = db::open(data)?;
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let (kind, person, computer, folder, list) = open_request(&tx, id)?;
    let name: String = tx.query_row("SELECT name FROM persons WHERE id=?1", [person], |r| r.get(0))?;
    let t = now();
    let out = match kind.as_str() {
        "new_computer" => {
            tx.execute("UPDATE computers SET state='active' WHERE id=?1", [computer])?;
            let others: Vec<(String, i64)> = tx
                .prepare("SELECT name,last_seen FROM computers WHERE person=?1 AND state='active' AND id<>?2")?
                .query_map(params![person, computer], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<Result<_, _>>()?;
            let mut s = format!("Confirmed. {name} can now get their things back on it.\n");
            for (k, seen) in others {
                let _ = write!(s, "\nIs \"{k}\" (last in touch {}) gone? Then shut it out:\n    reliquary disconnect \"{name}\" \"{k}\"\n", ago(seen));
            }
            s
        }
        "personal" => {
            tx.execute("UPDATE folders SET level='personal' WHERE id=?1", [&folder])?;
            tx.execute("UPDATE sightings SET level='personal', shown=NULL WHERE folder=?1", [&folder])?;
            format!("Done. Only {name} and you can see it now.\n")
        }
        _ => {
            let mut n = 0;
            for i in &list {
                // A folder that came back on a new computer is the same folder there.
                // What goes from it goes from all of this person's computers, or
                // nothing would be gone. A copy in another folder of theirs stays.
                n += (tx.execute(
                    "UPDATE sightings SET removed=?2 WHERE removed IS NULL AND (person,folder,path,hash)=(SELECT person,folder,path,hash FROM sightings WHERE id=?1)",
                    params![i, id],
                )? > 0) as u64;
                tx.execute(
                    "INSERT INTO purges SELECT hash,?2 FROM sightings WHERE id=?1 ON CONFLICT(hash) DO UPDATE SET after=max(after,?2)",
                    params![i, t + cfg.undo_days * DAY],
                )?;
            }
            tx.execute("UPDATE persons SET removals=removals+1 WHERE id=?1", [person])?;
            format!(
                "Removed {}. The content is deleted on {}, except what someone else added too.\nTo bring it back before then: reliquary undo {id}\n",
                items(n),
                when(t + cfg.undo_days * DAY)
            )
        }
    };
    tx.execute("UPDATE requests SET state='yes', decided=?2 WHERE id=?1", params![id, t])?;
    tx.commit()?;
    Ok(out)
}

pub fn no(data: &Path, id: i64, reason: &str) -> Result<String> {
    let mut c = db::open(data)?;
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let (kind, _, computer, _, _) = open_request(&tx, id)?;
    let reason = (!reason.trim().is_empty()).then(|| reason.trim());
    tx.execute("UPDATE requests SET state='no', reason=?2, decided=?3 WHERE id=?1", params![id, reason, now()])?;
    let out = if kind == "new_computer" {
        tx.execute("UPDATE computers SET state='disconnected' WHERE id=?1", [computer])?;
        "That computer is shut out. It never saw anything.\n"
    } else {
        "Said no. Nothing changes in the archive, and they will see your answer.\n"
    };
    tx.commit()?;
    Ok(out.into())
}

pub fn undo(data: &Path, id: i64) -> Result<String> {
    let mut c = db::open(data)?;
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let row: Option<(String, String, i64, String)> = tx
        .query_row("SELECT kind,state,person,ids FROM requests WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .optional()?;
    let Some((kind, state, person, list)) = row else { bail!("There is no number {id}") };
    if kind != "remove" || state != "yes" {
        bail!("Only a removal you said yes to can be undone");
    }
    let (mut back, mut gone) = (0, 0);
    for i in ids(&list) {
        let held: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM sightings s JOIN blobs b ON b.hash=s.hash WHERE s.id=?1 AND b.state='ok')", [i], |r| r.get(0))?;
        if held {
            back += (tx.execute(
                "UPDATE sightings SET removed=NULL WHERE removed=?2 AND (person,folder,path,hash)=(SELECT person,folder,path,hash FROM sightings WHERE id=?1)",
                params![i, id],
            )? > 0) as u64;
        } else {
            gone += 1;
        }
    }
    tx.execute("DELETE FROM purges WHERE EXISTS(SELECT 1 FROM sightings s WHERE s.hash=purges.hash AND s.removed IS NULL)", [])?;
    tx.execute("UPDATE persons SET removals=removals+1 WHERE id=?1", [person])?;
    tx.execute("UPDATE requests SET state='undone', decided=?2 WHERE id=?1", params![id, now()])?;
    tx.commit()?;
    let mut s = format!("Brought back {}.\n", items(back));
    if gone > 0 {
        let _ = writeln!(s, "{} had already been deleted for good.", items(gone));
    }
    Ok(s)
}

/// Messages that could not be emailed because there are no mail settings. Each
/// is named, as a request for help is shown nowhere else; only the daily
/// summaries are counted together, so that they do not bury one.
fn unread(data: &Path) -> Result<String> {
    let all = crate::mail::unsent(data)?;
    if all.is_empty() {
        return Ok(String::new());
    }
    let (daily, single): (Vec<_>, Vec<_>) = all.iter().partition(|(_, subject)| crate::jobs::is_summary(subject));
    let mut s = format!("\n{} for you, not emailed:\n", if all.len() == 1 { "1 unread message".into() } else { format!("{} unread messages", all.len()) });
    for (at, subject) in single {
        let _ = writeln!(s, "    {}{subject}", at.map(|t| format!("{}: ", when(t))).unwrap_or_default());
    }
    if !daily.is_empty() {
        let _ = writeln!(s, "    {}", if daily.len() == 1 { "1 daily summary".into() } else { format!("{} daily summaries", daily.len()) });
    }
    s.push_str("Read them in the \"unsent\" folder, then delete them. They are listed here until you do.\n");
    Ok(s)
}

pub fn status(data: &Path) -> Result<String> {
    let cfg = Config::load(data)?;
    let c = db::open(data)?;
    let store = Store::open(data)?;
    let (n, size): (i64, i64) = c.query_row("SELECT COUNT(*),COALESCE(SUM(size),0) FROM blobs WHERE state='ok'", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let bad: i64 = c.query_row("SELECT COUNT(*) FROM blobs WHERE state<>'ok'", [], |r| r.get(0))?;
    let open: i64 = c.query_row("SELECT COUNT(*) FROM requests WHERE state='open'", [], |r| r.get(0))?;
    let free = store.free_bytes()?;
    let mut s = format!("{} different files, {}. {} free.\n", commas(n as u64), human_size(size as u64), human_size(free));
    if free < cfg.keep_free_gb * 1_000_000_000 {
        s.push_str("FULL: new files are being refused.\n");
    }
    if bad > 0 {
        let _ = writeln!(s, "{bad} missing or damaged. See: reliquary verify --list");
    }
    if open > 0 {
        let _ = writeln!(s, "{open} waiting for your decision. See: reliquary todo");
    }
    let waits = crate::review::waiting(&c)?;
    if waits.0 > 0 {
        let _ = writeln!(s, "{} kept for the whole family {} to be looked over{}. See: reliquary review", items(waits.0), if waits.0 == 1 { "waits" } else { "wait" }, crate::review::of_which(waits.1));
    }
    let troubles = crate::jobs::troubles(&c)?;
    if !troubles.is_empty() {
        s.push_str("\nNEEDS ATTENTION. The server could not do all of its own work:\n");
        for t in troubles {
            let _ = writeln!(s, "    {}", t.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>());
        }
    }
    s.push_str(&unread(data)?);
    let people_at = s.len();
    let mut quiet = 0;
    let people: Vec<(i64, String)> =
        c.prepare("SELECT id,name FROM persons ORDER BY name")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
    if people.is_empty() {
        s.push_str("\nNobody has been invited yet. Start with: reliquary invite \"Name\"\n");
    }
    for (id, name) in people {
        let (sn, ss): (i64, i64) = c.query_row(
            "SELECT COUNT(*),COALESCE(SUM(size),0) FROM (SELECT DISTINCT hash,size FROM sightings WHERE person=?1 AND removed IS NULL)", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let _ = writeln!(s, "\n{name}: {} safe, {}", items(sn as u64), human_size(ss as u64));
        let mut any = false;
        for row in c
            .prepare("SELECT name,state,last_seen,version,status,id FROM computers WHERE person=?1 ORDER BY id")?
            .query_map([id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?, r.get::<_, i64>(5)?)))?
        {
            any = true;
            let (k, state, seen, version, st, computer) = row?;
            let v: serde_json::Value = serde_json::from_str(&st).unwrap_or_default();
            let extra = match state.as_str() {
                "waiting" => "not confirmed yet".to_string(),
                "disconnected" => "disconnected".to_string(),
                _ => {
                    let mut e = vec![format!("last in touch {}", ago(seen))];
                    if let Some(usual) = crate::jobs::overdue(&c, computer, seen, cfg.silent_days)? {
                        quiet += 1;
                        e[0].insert_str(0, "OVERDUE, ");
                        match usual {
                            Some(1) => e.push("usually every day".into()),
                            Some(g) => e.push(format!("usually at least every {g} days")),
                            None => {}
                        }
                    }
                    for (key, word) in [("waiting", "waiting for their OK"), ("held_back", "held back"), ("failing", "could not be read")] {
                        if let Some(x) = v[key].as_u64().filter(|x| *x > 0) {
                            let mut w = format!("{} {word}", commas(x));
                            if let Some(secs) = v["waiting_secs"].as_i64().filter(|_| key == "waiting") {
                                let _ = write!(w, ", the oldest since {}", day(seen - secs));
                            }
                            e.push(w);
                        }
                    }
                    e.push(format!("version {version}"));
                    e.join(", ")
                }
            };
            let _ = writeln!(s, "    {k}: {extra}");
        }
        if !any {
            let live: bool = c.query_row("SELECT EXISTS(SELECT 1 FROM invites WHERE person=?1 AND used IS NULL AND expires>?2)", params![id, now()], |r| r.get(0))?;
            let _ = writeln!(s, "    invited, not joined{}", if live { "" } else { "; the invitation has run out" });
        }
    }
    if quiet > 0 {
        s.insert_str(people_at, &format!("\n{quiet} {} longer than usual, marked OVERDUE below.\n", if quiet == 1 { "computer has been quiet" } else { "computers have been quiet" }));
    }
    Ok(s)
}

pub fn disconnect(data: &Path, name: &str, computer: &str) -> Result<String> {
    let c = db::open(data)?;
    let (id, name) = person(&c, name)?;
    let n = c.execute("UPDATE computers SET state='disconnected' WHERE person=?1 AND name=?2 COLLATE NOCASE AND state<>'disconnected'", params![id, computer])?;
    if n == 0 {
        let all: Vec<String> = c
            .prepare("SELECT name FROM computers WHERE person=?1 AND state<>'disconnected'")?
            .query_map([id], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        bail!("{name} has no computer called \"{computer}\". There is: {}", if all.is_empty() { "none".into() } else { all.join(", ") });
    }
    c.execute(
        "UPDATE requests SET state='no', decided=?2 WHERE kind='new_computer' AND state='open' AND computer IN (SELECT id FROM computers WHERE person=?1 AND state='disconnected')",
        params![id, now()],
    )?;
    Ok(format!("\"{computer}\" is shut out. Everything {name} added stays safe.\n"))
}

/// Edit the rules in a copy, and only put the copy in place if it makes sense.
pub fn rules(data: &Path) -> Result<String> {
    let p = rules_path(data);
    let tmp = data.join("rules.editing.txt");
    std::fs::write(&tmp, rules_text(data)?)?;
    let editor = std::env::var("VISUAL").or_else(|_| std::env::var("EDITOR")).unwrap_or_else(|_| "nano".into());
    loop {
        let ok = std::process::Command::new("sh").arg("-c").arg(format!("{editor} \"$1\"")).arg("sh").arg(&tmp).status()
            .with_context(|| format!("could not start {editor}"))?.success();
        if !ok {
            let _ = std::fs::remove_file(&tmp);
            bail!("The editor gave up; the rules are unchanged");
        }
        let text = std::fs::read_to_string(&tmp)?;
        match Rules::parse(&text) {
            Ok(_) => {
                if text == rules_text(data)? {
                    std::fs::remove_file(&tmp)?;
                    return Ok("No changes.\n".into());
                }
                std::fs::rename(&tmp, &p)?;
                return Ok("Saved. Each computer picks it up the next time it is in touch.\n".into());
            }
            Err(e) => {
                eprintln!("{e}\nPress Enter to edit again, or Ctrl-C to leave the rules as they were.");
                let mut l = String::new();
                if std::io::stdin().read_line(&mut l)? == 0 {
                    let _ = std::fs::remove_file(&tmp);
                    bail!("The rules are unchanged");
                }
            }
        }
    }
}

/// Copy a person's files out, as they were at the end of a day.
/// Where each of a person's folders goes when their things are copied out, by
/// folder id. Another folder of the same name on a computer becomes "name (2)".
/// The oldest keeps the plain name, so that a second run finds the same places.
/// A folder that was stopped and added again is still one folder.
fn places(c: &Connection, person: i64) -> Result<HashMap<String, PathBuf>> {
    fn own<K: Eq + Hash>(taken: &mut HashMap<K, String>, key: K, name: &str) -> String {
        if let Some(n) = taken.get(&key) {
            return n.clone();
        }
        let plain = match name.replace(['/', '\\', '\0'], "_").trim_matches('.') {
            "" => "_".to_string(),
            n => n.to_string(),
        };
        let mut n = plain.clone();
        for i in 2.. {
            if !taken.values().any(|t| *t == n) {
                break;
            }
            n = format!("{plain} ({i})");
        }
        taken.insert(key, n.clone());
        n
    }
    let mut computers = HashMap::new();
    for row in c.prepare("SELECT id,name FROM computers WHERE person=?1 ORDER BY id")?.query_map([person], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
        let (id, name) = row?;
        own(&mut computers, id, &name);
    }
    let mut folders: HashMap<i64, HashMap<(String, String), String>> = HashMap::new();
    let mut all = HashMap::new();
    for row in c
        .prepare("SELECT id,computer,name,path FROM folders WHERE person=?1 ORDER BY created,rowid")?
        .query_map([person], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?)))?
    {
        let (id, computer, name, path) = row?;
        let Some(k) = computers.get(&computer) else { continue };
        let f = own(folders.entry(computer).or_default(), (name.clone(), path), &name);
        all.insert(id, Path::new(k).join(f));
    }
    Ok(all)
}

pub fn get(data: &Path, name: &str, as_of: Option<&str>, to: &Path, folder: Option<&str>) -> Result<String> {
    use chrono::TimeZone;
    let c = db::open(data)?;
    let store = Store::open(data)?;
    let (id, _) = person(&c, name)?;
    let until = match as_of {
        None => i64::MAX,
        Some(d) => {
            let d = chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").context("Write the date like 2026-12-01")?;
            chrono::Local.from_local_datetime(&d.and_hms_opt(23, 59, 59).unwrap()).earliest().context("odd date")?.timestamp()
        }
    };
    // of each path, the newest version that had arrived by then
    let mut q = c.prepare(
        "SELECT f.id,s.path,s.hash,s.mtime FROM sightings s JOIN folders f ON f.id=s.folder
         WHERE s.person=?1 AND s.removed IS NULL AND s.seen_at<=?2 AND (?3 IS NULL OR f.name=?3 COLLATE NOCASE)
           AND NOT EXISTS(SELECT 1 FROM sightings t WHERE t.computer=s.computer AND t.folder=s.folder AND t.path=s.path AND t.removed IS NULL
                          AND t.seen_at<=?2 AND (t.seen_at>s.seen_at OR (t.seen_at=s.seen_at AND t.id>s.id)))
         ORDER BY f.name,s.path,s.seen_at DESC,s.id DESC",
    )?;
    let rows = q.query_map(params![id, until, folder], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, i64>(3)?))
    })?;
    let places = places(&c, id)?;
    let mut seen = HashSet::new();
    let (mut n, mut had, mut lost) = (0u64, 0u64, vec![]);
    for row in rows {
        let (f, path, hash, mtime) = row?;
        if !is_safe_rel(&path) {
            continue;
        }
        let dest = to.join(places.get(&f).context("a folder without a computer")?).join(&path);
        if !seen.insert(dest.clone()) {
            continue; // the same folder, added again later: the newest version went first
        }
        if dest.exists() {
            had += 1;
            continue;
        }
        std::fs::create_dir_all(dest.parent().unwrap())?;
        let src = store.blob(&hash);
        let part = dest.with_file_name(format!("{}.reliquary-part", dest.file_name().unwrap().to_string_lossy()));
        if std::fs::copy(&src, &part).is_err() || reliquary_common::hash_reader(std::fs::File::open(&part)?)?.0 != hash {
            let _ = std::fs::remove_file(&part);
            lost.push(path);
            continue;
        }
        let file = std::fs::File::options().write(true).open(&part)?;
        file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(mtime.max(0) as u64))?;
        std::fs::rename(&part, &dest)?;
        n += 1;
    }
    let mut s = format!("Copied {} to {}.\n", items(n), to.display());
    if had > 0 {
        let _ = writeln!(s, "{} already there and left alone.", items(had));
    }
    if !lost.is_empty() {
        let _ = writeln!(s, "{} could not be read from the archive: {}", items(lost.len() as u64), lost.join(", "));
    }
    Ok(s)
}

pub fn verify(data: &Path, list: bool) -> Result<String> {
    let c = db::open(data)?;
    let store = Store::open(data)?;
    let mut s = String::new();
    if !list {
        // look again at what was bad, too: a disk may have come back
        c.execute("UPDATE blobs SET state='ok', checked=0 WHERE state<>'ok'", [])?;
        let (n, bad) = store.verify(&c, u64::MAX, i64::MAX)?;
        let _ = writeln!(s, "Read {} and compared each with its fingerprint. {} wrong.", items(n), bad.len());
    }
    let mut any = false;
    for row in c
        .prepare("SELECT b.state,b.hash,COALESCE((SELECT p.name||': '||s.path FROM sightings s JOIN persons p ON p.id=s.person WHERE s.hash=b.hash LIMIT 1),'(nobody)') FROM blobs b WHERE state<>'ok' ORDER BY 1")?
        .query_map([], |r| Ok(format!("{:<8} {}  {}", r.get::<_, String>(0)?, &r.get::<_, String>(1)?[..12], r.get::<_, String>(2)?)))?
    {
        any = true;
        let _ = writeln!(s, "{}", row?);
    }
    if !any {
        s.push_str("Nothing is missing or damaged.\n");
    }
    Ok(s)
}
