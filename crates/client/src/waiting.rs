//! What waits for a yes, and the words that say so. A notice about it is
//! worded at the moment it is shown, from what is true then.

use crate::index::{self, phase};
use crate::now;
use crate::scan::new_items;
use anyhow::Result;
use reliquary_common::{commas, how_long};
use rusqlite::Connection;
use std::collections::HashMap;

const WEEK: i64 = 7 * 86400;

/// Everything of this person that waits for a yes. Folders are id and name.
pub struct Waits {
    /// First reports nobody has agreed to, in the order they are shown.
    pub reports: Vec<(String, String)>,
    pub items: u64,
    pub item_folders: Vec<(String, String)>,
    pub oldest_report: Option<i64>,
    pub oldest_item: Option<i64>,
    /// The folder to open first.
    pub first: String,
}

impl Waits {
    /// Since when the oldest of it all has waited.
    pub fn oldest(&self) -> i64 {
        self.oldest_report.into_iter().chain(self.oldest_item).min().unwrap_or_else(now)
    }
}

/// How many files each found collection had when it was found.
pub fn sizes(c: &Connection) -> Result<HashMap<String, u64>> {
    let rows: Vec<(String, String)> = c.prepare_cached("SELECT k,v FROM settings WHERE k LIKE 'size-%'")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
    Ok(rows.into_iter().map(|(k, v)| (k["size-".len()..].to_string(), v.parse().unwrap_or(0))).collect())
}

pub fn waits(c: &Connection) -> Result<Option<Waits>> {
    let sizes = sizes(c)?;
    let t = now();
    let mut reports: Vec<(u64, String, String)> = vec![];
    let mut w = Waits { reports: vec![], items: 0, item_folders: vec![], oldest_report: None, oldest_item: None, first: String::new() };
    for f in index::folders(c)?.into_iter().filter(|f| f.connected) {
        if f.phase == phase::REPORT {
            // a report made ready by an earlier version has no time of its own
            let since: i64 = index::get(c, &format!("ready-{}", f.id))?.unwrap_or(if f.scanned > 0 { f.scanned } else { t });
            w.oldest_report = Some(w.oldest_report.map_or(since, |o| o.min(since)));
            reports.push((sizes.get(&f.id).copied().unwrap_or(0), f.id, f.name));
        } else if f.phase == phase::WATCHING && !f.auto {
            let (n, since): (i64, Option<i64>) =
                c.query_row("SELECT COUNT(*),MIN(since) FROM files WHERE folder=?1 AND state=5 AND held=0 AND gone IS NULL", [&f.id], |r| Ok((r.get(0)?, r.get(1)?)))?;
            if n > 0 {
                let since = since.unwrap_or(t);
                w.items += n as u64;
                w.oldest_item = Some(w.oldest_item.map_or(since, |o| o.min(since)));
                w.item_folders.push((f.id, f.name));
            }
        }
    }
    // the smallest report first, as the window shows them
    reports.sort_by_key(|r| r.0);
    w.reports = reports.into_iter().map(|r| (r.1, r.2)).collect();
    let Some(first) = w.reports.first().or(w.item_folders.first()) else { return Ok(None) };
    w.first = first.0.clone();
    Ok(Some(w))
}

/// The notice, as of `t`. Something that has waited for `week` or longer is
/// said to have, with its true age in words.
pub fn words(w: &Waits, t: i64, week: i64) -> String {
    let age = |since: Option<i64>| since.map(|s| t - s).filter(|a| *a >= week).map(|a| how_long(a.max(0) as u64));
    let n = w.items;
    if let Some((_, name)) = w.reports.first() {
        let more = w.reports.len() as u64 - 1;
        let others = match more {
            0 => String::new(),
            1 => " and 1 more folder".into(),
            m => format!(" and {} more folders", commas(m)),
        };
        let ready = match (age(w.oldest_report), more) {
            (None, 0) => format!("{name} is ready to add to the family archive."),
            (None, _) => format!("{name}{others} are ready to add to the family archive."),
            (Some(a), 0) => format!("{name} has been ready to add to the family archive for {a}."),
            (Some(a), _) => format!("{name}{others} have been ready to add to the family archive, the first for {a}."),
        };
        let too = match n {
            0 => String::new(),
            1 => " 1 new item is waiting for your OK as well.".into(),
            _ => format!(" {} are waiting for your OK as well.", new_items(n)),
        };
        return format!("{ready}{too} Nothing is sent until you say yes. Open Family archive to look.");
    }
    let place = match &w.item_folders[..] {
        [(_, name)] => name.clone(),
        v => format!("{} folders", commas(v.len() as u64)),
    };
    match (age(w.oldest_item), n) {
        (None, 1) => format!("1 new item in {place} is waiting for your OK."),
        (None, _) => format!("{} in {place} are waiting for your OK.", new_items(n)),
        (Some(a), 1) => format!("1 new item in {place} has been waiting for your OK for {a}. It is not in the family archive yet. Open Family archive to look at it."),
        (Some(a), _) => format!("{} in {place} are waiting for your OK, the oldest for {a}. They are not in the family archive yet. Open Family archive to look at them.", new_items(n)),
    }
}

/// Leave a notice about what waits, if anything does. It is filed under the
/// folder that brought it up; whichever is shown speaks for all of them.
pub fn note(c: &Connection, id: &str) -> Result<()> {
    if let Some(w) = waits(c)? {
        index::notice(c, &format!("waiting-{id}"), &words(&w, now(), WEEK))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(reports: &[&str], items: u64, folders: &[&str], oldest_report: Option<i64>, oldest_item: Option<i64>) -> Waits {
        let pairs = |v: &[&str]| v.iter().map(|n| (n.to_lowercase(), n.to_string())).collect::<Vec<_>>();
        Waits { reports: pairs(reports), items, item_folders: pairs(folders), oldest_report, oldest_item, first: String::new() }
    }

    #[test]
    fn the_words_for_what_waits() {
        const D: i64 = 86400;
        let t = 100 * D;
        let say = |x: Waits| words(&x, t, 7 * D);
        assert_eq!(say(w(&[], 3, &["Pictures"], None, Some(t - D))), "3 new items in Pictures are waiting for your OK.");
        assert_eq!(say(w(&[], 1, &["Pictures"], None, Some(t))), "1 new item in Pictures is waiting for your OK.");
        assert_eq!(say(w(&[], 5, &["Pictures", "Documents"], None, Some(t))), "5 new items in 2 folders are waiting for your OK.");
        assert_eq!(
            say(w(&[], 3, &["Pictures"], None, Some(t - 8 * D))),
            "3 new items in Pictures are waiting for your OK, the oldest for a week. They are not in the family archive yet. Open Family archive to look at them."
        );
        assert_eq!(
            say(w(&[], 1, &["Pictures"], None, Some(t - 22 * D))),
            "1 new item in Pictures has been waiting for your OK for three weeks. It is not in the family archive yet. Open Family archive to look at it."
        );
        let tail = "Nothing is sent until you say yes. Open Family archive to look.";
        assert_eq!(say(w(&["Pictures"], 0, &[], Some(t), None)), format!("Pictures is ready to add to the family archive. {tail}"));
        assert_eq!(say(w(&["Pictures", "A", "B"], 0, &[], Some(t), None)), format!("Pictures and 2 more folders are ready to add to the family archive. {tail}"));
        assert_eq!(say(w(&["Pictures", "A"], 0, &[], Some(t), None)), format!("Pictures and 1 more folder are ready to add to the family archive. {tail}"));
        assert_eq!(say(w(&["Pictures"], 0, &[], Some(t - 7 * D), None)), format!("Pictures has been ready to add to the family archive for a week. {tail}"));
        assert_eq!(
            say(w(&["Pictures", "A", "B"], 0, &[], Some(t - 15 * D), None)),
            format!("Pictures and 2 more folders have been ready to add to the family archive, the first for two weeks. {tail}")
        );
        // old items do not make a fresh report old
        assert_eq!(
            say(w(&["Pictures"], 3, &["Documents"], Some(t), Some(t - 30 * D))),
            format!("Pictures is ready to add to the family archive. 3 new items are waiting for your OK as well. {tail}")
        );
        assert_eq!(say(w(&["Pictures"], 1, &["Documents"], Some(t), Some(t))), format!("Pictures is ready to add to the family archive. 1 new item is waiting for your OK as well. {tail}"));
    }
}
