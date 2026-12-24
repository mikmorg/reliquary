//! Finding collections worth protecting, and checking folders people choose.

use crate::engine::Inner;
use crate::{index, meta, platform};
use anyhow::Result;
use reliquary_common::api::Level;
use reliquary_common::kinds::Kind;
use reliquary_common::rules::{Rules, Switches};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// Fewer than this is a scattering, not a collection.
const ENOUGH: u64 = 12;

/// The usual places on this computer. Tests put them somewhere else.
#[derive(Clone, Debug)]
pub struct Places {
    pub home: PathBuf,
    pub pictures: PathBuf,
    pub videos: PathBuf,
    pub documents: PathBuf,
    pub desktop: PathBuf,
    pub downloads: PathBuf,
    pub drives: Vec<(String, PathBuf)>,
}

impl Places {
    pub fn real() -> Places {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
        Places {
            pictures: dirs::picture_dir().unwrap_or_else(|| home.join("Pictures")),
            videos: dirs::video_dir().unwrap_or_else(|| home.join("Videos")),
            documents: dirs::document_dir().unwrap_or_else(|| home.join("Documents")),
            desktop: dirs::desktop_dir().unwrap_or_else(|| home.join("Desktop")),
            downloads: dirs::download_dir().unwrap_or_else(|| home.join("Downloads")),
            drives: platform::other_drives(),
            home,
        }
    }
    pub fn under(home: &Path) -> Places {
        let j = |s: &str| home.join(s);
        Places {
            pictures: j("Pictures"), videos: j("Videos"), documents: j("Documents"), desktop: j("Desktop"), downloads: j("Downloads"),
            drives: vec![], home: home.into(),
        }
    }
    pub fn usual(&self) -> [(&'static str, &PathBuf); 5] {
        [("Pictures", &self.pictures), ("Videos", &self.videos), ("Documents", &self.documents), ("Desktop", &self.desktop), ("Downloads", &self.downloads)]
    }
    /// Where Apple's iCloud for Windows puts the photos, if it is there.
    pub fn icloud(&self) -> Option<PathBuf> {
        [self.pictures.join("iCloud Photos").join("Photos"), self.pictures.join("iCloud Photos"), self.home.join("iCloudPhotos").join("Photos")]
            .into_iter()
            .find(|p| p.is_dir())
    }
}

/// A place described so that a different computer can find its own version of
/// it: `pictures/Holidays`. Nothing for places only this computer has.
pub fn place_in(places: &Places, p: &Path) -> Option<String> {
    // the deepest match wins, as Pictures may lie inside another
    let mut best: Option<(usize, String)> = None;
    let all = places.usual();
    let home = places.home.clone();
    for (n, base) in all.iter().map(|(n, b)| (n.to_lowercase(), (*b).clone())).chain([("home".to_string(), home)]) {
        if let Ok(r) = p.strip_prefix(&base) {
            let rel = r.to_string_lossy().replace('\\', "/");
            let len = base.components().count();
            if best.as_ref().is_none_or(|b| b.0 < len) {
                best = Some((len, if rel.is_empty() { n } else { format!("{n}/{rel}") }));
            }
        }
    }
    best.map(|b| b.1)
}
pub fn find_place(places: &Places, s: &str) -> Option<PathBuf> {
    let (base, rel) = s.split_once('/').unwrap_or((s, ""));
    let b = places.usual().iter().find(|(n, _)| n.to_lowercase() == base).map(|x| x.1.clone()).or_else(|| (base == "home").then(|| places.home.clone()))?;
    if rel.is_empty() {
        return Some(b);
    }
    reliquary_common::is_safe_rel(rel).then(|| platform::join_rel(&b, rel))
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Finding {
    pub name: String,
    pub path: String,
    /// "in your Pictures folder"
    pub place: String,
    pub count: u64,
    pub what: String,
    pub years: String,
    pub level: Level,
    /// plain, icloud, google (an export to unpack) or phone
    pub kind: String,
}

#[derive(Default)]
struct Tally {
    pictures: u64,
    videos: u64,
    documents: u64,
    other: u64,
    first: i32,
    last: i32,
}
impl Tally {
    fn all(&self) -> u64 {
        self.pictures + self.videos + self.documents + self.other
    }
    fn what(&self) -> String {
        let mut v = vec![(self.pictures, "photos"), (self.videos, "videos"), (self.documents, "documents")];
        v.retain(|x| x.0 * 20 >= self.all().max(1));
        v.sort_by_key(|x| std::cmp::Reverse(x.0));
        let w: Vec<_> = v.iter().map(|x| x.1).collect();
        let n = self.all();
        let about = if n >= 1000 { n / 100 * 100 } else if n >= 100 { n / 10 * 10 } else { n };
        let words = match w.len() {
            0 => "files".to_string(),
            1 => w[0].to_string(),
            k => format!("{} and {}", w[..k - 1].join(", "), w[k - 1]),
        };
        format!("{}{} {words}", if n >= 100 { "about " } else { "" }, reliquary_common::commas(about))
    }
    fn years(&self) -> String {
        match (self.first, self.last) {
            (0, _) => String::new(),
            (a, b) if a == b => a.to_string(),
            (a, b) => format!("{a} to {b}"),
        }
    }
    /// Photos and videos start as shared with the family, documents do not.
    fn level(&self) -> Level {
        if self.pictures + self.videos > self.documents + self.other { Level::Family } else { Level::Personal }
    }
}

fn tally(e: &Inner, rules: &Rules, root: &Path, leave: &[PathBuf]) -> Tally {
    let mut t = Tally::default();
    let mut it = walkdir::WalkDir::new(root).follow_links(false).max_depth(12).into_iter();
    while let Some(x) = it.next() {
        if e.stopping() || t.all() > 500_000 {
            break;
        }
        let Ok(x) = x else { continue };
        let Some(rel) = x.path().strip_prefix(root).ok().and_then(|r| r.to_str()).map(|s| s.replace('\\', "/")) else { continue };
        if rel.is_empty() {
            continue;
        }
        if x.file_type().is_dir() {
            let looks_like_software = ["node_modules", "Program Files", "Program Files (x86)", "Windows", "AppData", "venv", ".git", "steamapps"].contains(&x.file_name().to_string_lossy().as_ref());
            if leave.iter().any(|l| l == x.path()) || looks_like_software || rules.skip_dir(&rel).is_some() {
                it.skip_current_dir();
            }
            continue;
        }
        if !x.file_type().is_file() {
            continue;
        }
        let Ok(m) = x.metadata() else { continue };
        let kind = Kind::of(&rel);
        // a scattering of text files is part of some program, not a keepsake
        if rules.skip_file(&rel, m.len(), Level::Family, Switches::default()).is_some() || (kind == Kind::Picture && m.len() < 20_000) {
            continue;
        }
        match kind {
            Kind::Picture => t.pictures += 1,
            Kind::Video => t.videos += 1,
            Kind::Document => t.documents += 1,
            _ => t.other += 1,
        }
        if t.all() % 200 == 0 {
            e.progress(|l| l.looked += 200);
        }
        if let Some(s) = m.modified().ok().and_then(|m| m.duration_since(UNIX_EPOCH).ok()) {
            use chrono::Datelike;
            if let Some(y) = chrono::DateTime::from_timestamp(s.as_secs() as i64, 0).map(|d| d.year()).filter(|y| (1980..2100).contains(y)) {
                t.first = if t.first == 0 { y } else { t.first.min(y) };
                t.last = t.last.max(y);
            }
        }
    }
    t
}

/// Look in the usual places and on other drives. Leaves out what is watched
/// already and, unless `again`, what the person said no to.
pub fn search(e: &Inner, c: &Connection) -> Result<Vec<Finding>> {
    let rules = e.rules();
    let places = e.places();
    let watched: Vec<PathBuf> = index::folders(c)?.into_iter().map(|f| f.path).collect();
    let declined: Vec<String> = c.prepare("SELECT path FROM declined")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    let wanted = |p: &Path| !watched.iter().any(|w| p.starts_with(w)) && !declined.contains(&p.to_string_lossy().into_owned());
    let icloud = places.icloud();
    let mut leave = watched.clone();
    leave.extend(icloud.clone());
    leave.push(e.dir.clone());
    // Pictures may lie inside Documents or the like: each is looked at once
    leave.extend(places.usual().iter().map(|x| x.1.clone()));

    let mut out = vec![];
    let mut add = |name: String, path: &Path, place: String, kind: &str, t: Tally| {
        if t.all() >= ENOUGH {
            out.push(Finding { name, path: path.to_string_lossy().into(), place, count: t.all(), what: t.what(), years: t.years(), level: t.level(), kind: kind.into() });
        }
    };
    if let Some(p) = icloud.filter(|p| wanted(p)) {
        let t = tally(e, &rules, &p, &[]);
        add("iPhone photos (iCloud)".into(), &p, "kept up to date by iCloud".into(), "icloud", t);
    }
    for (name, p) in places.usual() {
        if p.is_dir() && wanted(p) {
            let others: Vec<PathBuf> = leave.iter().filter(|l| *l != p).cloned().collect();
            let t = tally(e, &rules, p, &others);
            add(name.into(), p, format!("in your {name} folder"), "plain", t);
        }
    }
    for (label, root) in &places.drives {
        for x in std::fs::read_dir(root).into_iter().flatten().flatten() {
            let (p, name) = (x.path(), x.file_name().to_string_lossy().into_owned());
            if !p.is_dir() || !wanted(&p) || rules.skip_dir(&name).is_some() || refuse(&places, &p).is_some() {
                continue;
            }
            let t = tally(e, &rules, &p, &leave);
            // on other drives only photos and videos are taken as a sign
            if t.pictures + t.videos >= ENOUGH {
                add(name, &p, format!("on {label}"), "plain", t);
            }
        }
    }
    out.extend(crate::takeout::find(&places, &declined));
    out.extend(crate::phone::find(&declined));
    out.sort_by_key(|f| f.level == Level::Personal);
    Ok(out)
}

/// The level to suggest for a folder chosen by hand.
pub fn suggest(e: &Inner, p: &Path) -> Level {
    let t = tally(e, &e.rules(), p, &[]);
    if t.all() == 0 {
        // nothing to go by: the more private choice, except where pictures live
        let pl = e.places();
        return if p.starts_with(&pl.pictures) || p.starts_with(&pl.videos) { Level::Family } else { Level::Personal };
    }
    t.level()
}

/// Some choices would sweep in a whole computer. Say so, and what to do instead.
pub fn refuse(places: &Places, p: &Path) -> Option<String> {
    if !p.is_dir() {
        return Some("That folder is not there.".into());
    }
    let hint = "Pick the folder that holds the photos or papers instead.";
    if p.parent().is_none() || places.drives.iter().any(|d| d.1 == p) || p == Path::new("/") {
        return Some(format!("That is a whole drive. {hint}"));
    }
    if places.home == p || places.home.starts_with(p) {
        return Some(format!("That is everything of yours on this computer. {hint}"));
    }
    let low = p.to_string_lossy().to_lowercase().replace('\\', "/");
    let system = if cfg!(windows) {
        let tail = low.split_once(":/").map(|x| x.1).unwrap_or(&low);
        ["windows", "program files", "program files (x86)", "programdata"].iter().any(|s| tail == *s || tail.starts_with(&format!("{s}/"))) || low.contains("/appdata/")
    } else {
        ["/usr", "/etc", "/bin", "/boot", "/dev", "/lib", "/opt", "/proc", "/root", "/run", "/sys", "/var", "/sbin"].iter().any(|s| (low == *s || low.starts_with(&format!("{s}/"))) && !low.starts_with("/run/media/") && !places.home.starts_with(s))
    };
    system.then(|| format!("That folder belongs to {}. {hint}", if cfg!(windows) { "Windows" } else { "the system" }))
}

pub fn is_personal_name(rel: &str) -> bool {
    meta::personal(rel)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn places_travel_between_computers() {
        let a = Places::under(Path::new("/home/maria"));
        let b = Places::under(Path::new("/home/other"));
        let s = place_in(&a, Path::new("/home/maria/Pictures/2019/Beach")).unwrap();
        assert_eq!(s, "pictures/2019/Beach");
        assert_eq!(find_place(&b, &s).unwrap(), Path::new("/home/other/Pictures/2019/Beach"));
        assert_eq!(place_in(&a, Path::new("/home/maria/stuff")).unwrap(), "home/stuff");
        assert_eq!(place_in(&a, Path::new("/mnt/usb/x")), None);
        assert_eq!(find_place(&b, "pictures/../../etc"), None);
        assert_eq!(find_place(&b, "nowhere/x"), None);
    }
    #[test]
    fn sweeping_choices_are_refused() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("maria");
        std::fs::create_dir_all(home.join("Pictures")).unwrap();
        let p = Places::under(&home);
        assert!(refuse(&p, &home).unwrap().contains("everything of yours"));
        assert!(refuse(&p, d.path()).is_some());
        assert!(refuse(&p, Path::new("/")).is_some());
        assert!(refuse(&p, &home.join("nope")).unwrap().contains("not there"));
        assert!(refuse(&p, &home.join("Pictures")).is_none());
        #[cfg(unix)]
        assert!(refuse(&p, Path::new("/etc")).unwrap().contains("the system"));
    }
}
