//! Arranging many files so that nobody has to face one long list. Used both
//! for reviewing what would be sent and for getting things back.

use chrono::{DateTime, Datelike};
use reliquary_common::kinds::{Kind, heading};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tick {
    /// Will be added.
    Go,
    Held,
    /// At home already; the tick is locked.
    Safe,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub id: i64,
    /// Path within the watched folder.
    pub rel: String,
    pub size: u64,
    pub when: i64,
    pub saved: bool,
    pub tick: Tick,
    /// For getting back: no longer on this computer.
    pub missing: bool,
}

impl Entry {
    pub fn name(&self) -> &str {
        self.rel.rsplit('/').next().unwrap_or(&self.rel)
    }
    /// The first folder on the way, or "." for files directly in the folder.
    pub fn sub(&self) -> &str {
        self.rel.split_once('/').map(|x| x.0).unwrap_or(".")
    }
    fn below(&self) -> &str {
        self.rel.split_once('/').map(|x| x.1).unwrap_or(&self.rel)
    }
}

/// Which files are meant: the whole of a sub-folder, one group of it, or a day.
#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Sel {
    pub sub: Option<String>,
    pub view: Option<String>,
    pub key: Option<String>,
    /// One of the "worth a look" groups: big, personal, saved.
    pub special: Option<String>,
    pub day: Option<String>,
    /// Only what is held back.
    pub held: bool,
}

fn date(t: i64) -> DateTime<chrono::Utc> {
    DateTime::from_timestamp(t, 0).unwrap_or_default()
}
pub fn day(t: i64) -> String {
    date(t).format("%-d %B %Y").to_string()
}

fn wide(es: &[&Entry]) -> bool {
    let y: Vec<i32> = es.iter().map(|e| date(e.when).year()).collect();
    matches!((y.iter().min(), y.iter().max()), (Some(a), Some(b)) if b - a >= 2)
}

fn key(e: &Entry, view: &str, wide: bool) -> (i64, String) {
    match view {
        "date" => {
            let d = date(e.when);
            if wide { (d.year() as i64, d.year().to_string()) } else { ((d.year() * 12 + d.month0() as i32) as i64, d.format("%B %Y").to_string()) }
        }
        "kind" => (0, heading(e.name()).to_string()),
        // the next folder down; "" for files directly in this one
        _ => (0, e.below().split_once('/').map(|x| x.0.to_string()).unwrap_or_default()),
    }
}

/// Has the person arranged this into folders of their own?
pub fn default_view(es: &[&Entry]) -> &'static str {
    if es.iter().any(|e| e.below().contains('/')) { "folder" } else { "date" }
}

pub fn select<'a>(all: &'a [Entry], s: &Sel) -> Vec<&'a Entry> {
    let mut v: Vec<&Entry> = all.iter().filter(|e| s.sub.as_deref().is_none_or(|x| e.sub() == x)).collect();
    if let Some(sp) = &s.special {
        v = special(&v, sp);
    } else if let Some(k) = &s.key {
        let view = s.view.as_deref().unwrap_or("folder");
        let w = view == "date" && wide(&v);
        v.retain(|e| key(e, view, w).1 == *k);
    }
    if let Some(d) = &s.day {
        v.retain(|e| day(e.when) == *d);
    }
    if s.held {
        v.retain(|e| e.tick == Tick::Held);
    }
    if s.special.as_deref() != Some("big") {
        v.sort_by(|a, b| a.when.cmp(&b.when).then_with(|| a.rel.cmp(&b.rel)));
    }
    v
}

/// Pointers to what people most often hold back, judged by name, size and
/// origin. They only point; nothing is ever unticked because of them.
fn special<'a>(v: &[&'a Entry], which: &str) -> Vec<&'a Entry> {
    match which {
        "big" => {
            if v.len() <= 40 {
                return vec![];
            }
            let mut b = v.to_vec();
            b.sort_by_key(|x| std::cmp::Reverse(x.size));
            b.truncate(20);
            b
        }
        "personal" => v.iter().copied().filter(|e| crate::meta::personal(&e.rel)).collect(),
        "saved" => v.iter().copied().filter(|e| e.saved).collect(),
        _ => vec![],
    }
}

fn mostly_visual(v: &[&Entry]) -> bool {
    let n = v.iter().filter(|e| Kind::of(e.name()).is_visual()).count();
    !v.is_empty() && n * 10 >= v.len() * 7
}

fn kinds(v: &[&Entry]) -> String {
    let mut m: HashMap<&str, usize> = HashMap::new();
    for e in v {
        let w = match heading(e.name()) {
            "PDF documents" => "PDFs",
            "Word documents" => "Word documents",
            "Pictures" => "pictures",
            "Videos" => "videos",
            "Spreadsheets" => "spreadsheets",
            "Presentations" => "presentations",
            "Music and sound" => "music and sound",
            "Zip files and archives" => "zip files",
            "Saved emails" => "saved emails",
            "Other documents" => "other documents",
            _ => "other files",
        };
        *m.entry(w).or_default() += 1;
    }
    let mut k: Vec<_> = m.into_iter().collect();
    k.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    k.iter().take(2).map(|x| x.0).collect::<Vec<_>>().join(" and ")
}

/// One line for a group, with everything needed to draw its tick.
pub fn card(title: &str, sel: Value, v: &[&Entry]) -> Value {
    let held = v.iter().filter(|e| e.tick == Tick::Held).count();
    let safe = v.iter().filter(|e| e.tick == Tick::Safe).count();
    let samples: Vec<i64> = if mostly_visual(v) { (0..5.min(v.len())).map(|i| v[i * (v.len() - 1) / 4].id).collect() } else { vec![] };
    json!({
        "title": title, "sel": sel, "n": v.len(), "bytes": v.iter().map(|e| e.size).sum::<u64>(), "held": held, "locked": safe == v.len(),
        "free": v.len() - safe, "kinds": kinds(v), "samples": samples, "missing": v.iter().filter(|e| e.missing).count(),
    })
}

/// The inside of a sub-folder: what is worth a look, and everything arranged.
pub fn inside(all: &[Entry], sub: &str, view: Option<&str>, pointers: bool) -> Value {
    let v = select(all, &Sel { sub: Some(sub.into()), ..Default::default() });
    let view = view.filter(|x| ["folder", "date", "kind"].contains(x)).unwrap_or_else(|| default_view(&v));
    let mut look = vec![];
    if pointers {
        for (k, title) in [("big", "The 20 largest files"), ("personal", "Names that suggest something personal"), ("saved", "Saved from the internet or from messages")] {
            let g = special(&v, k);
            if !g.is_empty() {
                look.push(card(title, json!({"sub": sub, "special": k}), &g));
            }
        }
    }
    let w = view == "date" && wide(&v);
    let mut order: Vec<(i64, String)> = vec![];
    let mut map: HashMap<(i64, String), Vec<&Entry>> = HashMap::new();
    for e in &v {
        let k = key(e, view, w);
        map.entry(k.clone()).or_insert_with(|| {
            order.push(k);
            vec![]
        }).push(e);
    }
    order.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.is_empty().cmp(&b.1.is_empty())).then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase())));
    let groups: Vec<Value> = order
        .iter()
        .map(|k| {
            let title = if k.1.is_empty() { "Not in a folder of its own" } else { &k.1 };
            card(title, json!({"sub": sub, "view": view, "key": k.1}), &map[k])
        })
        .collect();
    json!({
        "sub": sub, "view": view, "n": v.len(), "look": look, "groups": groups,
        "held": v.iter().filter(|e| e.tick == Tick::Held).count(), "go": v.iter().filter(|e| e.tick == Tick::Go).count(),
    })
}

pub fn item(e: &Entry) -> Value {
    let ext = reliquary_common::kinds::ext(e.name()).to_uppercase();
    json!({
        "id": e.id, "name": e.name(), "dir": e.rel.rsplit_once('/').map(|x| x.0).unwrap_or(""), "size": e.size, "day": day(e.when),
        "badge": if ext.is_empty() { "FILE".to_string() } else { ext.chars().take(4).collect() },
        "visual": Kind::of(e.name()).is_visual(), "video": Kind::of(e.name()) == Kind::Video,
        "tick": match e.tick { Tick::Go => "go", Tick::Held => "held", Tick::Safe => "safe" }, "missing": e.missing,
    })
}

/// A screenful of a group. Pictures come as pictures under a heading for each
/// day; anything else, and the largest files, as a plain list.
pub fn page(all: &[Entry], s: &Sel, title: &str, upto: usize) -> Value {
    let v = select(all, s);
    let grid = s.special.as_deref() != Some("big") && mostly_visual(&v);
    let mut days: Vec<Value> = vec![];
    if grid {
        let mut last = String::new();
        for e in v.iter().take(upto) {
            let d = day(e.when);
            if d != last {
                let of: Vec<&Entry> = v.iter().copied().filter(|x| day(x.when) == d).collect();
                let mut sel = json!(null);
                if let Value::Object(mut o) = serde_json::to_value(SelOut::from(s)).unwrap() {
                    o.insert("day".into(), json!(d));
                    sel = Value::Object(o);
                }
                days.push(card(&d, sel, &of));
                last = d;
            }
        }
    }
    json!({
        "title": title, "all": card(title, serde_json::to_value(SelOut::from(s)).unwrap(), &v), "grid": grid, "days": days,
        "items": v.iter().take(upto).map(|e| item(e)).collect::<Vec<_>>(), "total": v.len(),
    })
}

#[derive(serde::Serialize)]
struct SelOut<'a> {
    sub: &'a Option<String>,
    view: &'a Option<String>,
    key: &'a Option<String>,
    special: &'a Option<String>,
    day: &'a Option<String>,
    held: bool,
}
impl<'a> From<&'a Sel> for SelOut<'a> {
    fn from(s: &'a Sel) -> Self {
        SelOut { sub: &s.sub, view: &s.view, key: &s.key, special: &s.special, day: &s.day, held: s.held }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(id: i64, rel: &str, when: i64, size: u64) -> Entry {
        Entry { id, rel: rel.into(), size, when, saved: false, tick: Tick::Go, missing: false }
    }
    const Y: i64 = 31_557_600;

    #[test]
    fn arranging() {
        let v = vec![
            e(1, "Trip/Day one/a.jpg", 50 * Y, 5),
            e(2, "Trip/Day two/b.jpg", 50 * Y + 90_000, 5),
            e(3, "Trip/notes.pdf", 53 * Y, 9),
            e(4, "loose.jpg", 50 * Y, 5),
        ];
        let x = inside(&v, "Trip", None, true);
        assert_eq!(x["view"], "folder");
        let t: Vec<&str> = x["groups"].as_array().unwrap().iter().map(|g| g["title"].as_str().unwrap()).collect();
        assert_eq!(t, ["Day one", "Day two", "Not in a folder of its own"]);
        let x = inside(&v, "Trip", Some("date"), true);
        let t: Vec<&str> = x["groups"].as_array().unwrap().iter().map(|g| g["title"].as_str().unwrap()).collect();
        assert_eq!(t, ["2020", "2023"], "three years apart, so by year");
        assert_eq!(inside(&v, ".", None, true)["view"], "date");
        // every view holds every file exactly once
        for view in ["folder", "date", "kind"] {
            let n: u64 = inside(&v, "Trip", Some(view), true)["groups"].as_array().unwrap().iter().map(|g| g["n"].as_u64().unwrap()).sum();
            assert_eq!(n, 3, "{view}");
        }
        let s = Sel { sub: Some("Trip".into()), view: Some("kind".into()), key: Some("Pictures".into()), ..Default::default() };
        assert_eq!(select(&v, &s).len(), 2);
        assert_eq!(page(&v, &s, "Pictures", 24)["days"].as_array().unwrap().len(), 2);
    }
}
