//! Google Photos exports ("Takeout"). The archives are unpacked into a folder
//! in Pictures, which is then watched like any other.

use crate::discover::{Finding, Places};
use crate::engine::Inner;
use anyhow::{Context, Result, bail};
use reliquary_common::api::Level;
use reliquary_common::is_safe_rel;
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

pub const FOLDER: &str = "Google Photos export";

fn is_export(name: &str) -> bool {
    let l = name.to_lowercase();
    l.starts_with("takeout-") && (l.ends_with(".zip") || l.ends_with(".tgz") || l.ends_with(".tar.gz"))
}

/// Exports lie in Downloads, or in a cloud folder that syncs to the computer.
pub fn archives(places: &Places) -> Vec<PathBuf> {
    let mut dirs = vec![places.downloads.clone(), places.desktop.clone()];
    for x in std::fs::read_dir(&places.home).into_iter().flatten().flatten() {
        let n = x.file_name().to_string_lossy().to_lowercase();
        if n.starts_with("onedrive") || n.starts_with("dropbox") || n.starts_with("box") || n.contains("google drive") {
            dirs.push(x.path());
        }
    }
    let mut v = vec![];
    for d in dirs {
        for x in walkdir::WalkDir::new(d).max_depth(3).into_iter().flatten() {
            if x.file_type().is_file() && is_export(&x.file_name().to_string_lossy()) && !x.metadata().is_ok_and(|m| crate::platform::is_stand_in(&m)) {
                v.push(x.into_path());
            }
        }
    }
    v.sort();
    v
}

pub fn find(places: &Places, declined: &[String]) -> Vec<Finding> {
    let a: Vec<String> = archives(places).into_iter().map(|p| p.to_string_lossy().into_owned()).filter(|p| !declined.contains(p)).collect();
    if a.is_empty() {
        return vec![];
    }
    let bytes: u64 = a.iter().filter_map(|p| std::fs::metadata(p).ok()).map(|m| m.len()).sum();
    vec![Finding {
        name: "Google Photos export".into(),
        path: a.join("\n"),
        place: "downloaded from Google".into(),
        count: a.len() as u64,
        what: format!("{} to unpack, {}", if a.len() == 1 { "1 file".into() } else { format!("{} files", a.len()) }, reliquary_common::human_size(bytes)),
        years: String::new(),
        level: Level::Family,
        kind: "google".into(),
    }]
}

/// Put the pictures into `to`, never over a file that is there, dated the way
/// Google's data files say they were taken.
pub fn unpack(e: &Inner, archives: &[PathBuf], to: &Path) -> Result<u64> {
    let need: u64 = archives.iter().filter_map(|p| std::fs::metadata(p).ok()).map(|m| m.len()).sum();
    if crate::platform::free_space(to) < need + 2_000_000_000 {
        bail!("There is not enough room on this computer to unpack the export. It needs about {}.", reliquary_common::human_size(need + 2_000_000_000));
    }
    let mut taken: HashMap<String, i64> = HashMap::new();
    let mut files: Vec<(String, PathBuf)> = vec![];
    for a in archives {
        let name = a.to_string_lossy().to_lowercase();
        let f = File::open(a).with_context(|| format!("opening {}", a.display()))?;
        if name.ends_with(".zip") {
            let mut z = zip::ZipArchive::new(f)?;
            for i in 0..z.len() {
                let mut x = z.by_index(i)?;
                if !x.is_dir() {
                    let (n, size) = (x.name().to_string(), x.size());
                    one(e, &n, size, &mut x, to, &mut taken, &mut files)?;
                }
            }
        } else {
            let mut t = tar::Archive::new(flate2::read::GzDecoder::new(f));
            for x in t.entries()? {
                let mut x = x?;
                if x.header().entry_type().is_file() {
                    let (n, size) = (x.path()?.to_string_lossy().into_owned(), x.size());
                    one(e, &n, size, &mut x, to, &mut taken, &mut files)?;
                }
            }
        }
    }
    let n = files.len() as u64;
    for (rel, p) in files {
        if let Some(t) = date_for(&taken, &rel).filter(|t| *t > 0) {
            if let Ok(f) = File::options().write(true).open(&p) {
                let _ = f.set_modified(UNIX_EPOCH + Duration::from_secs(t as u64));
            }
        }
    }
    Ok(n)
}

fn one(e: &Inner, name: &str, size: u64, r: &mut dyn Read, to: &Path, taken: &mut HashMap<String, i64>, files: &mut Vec<(String, PathBuf)>) -> Result<()> {
    if e.stopping() {
        bail!("stopped");
    }
    let rel = name.replace('\\', "/");
    let rel = rel.trim_start_matches("Takeout/").trim_start_matches("Google Photos/").to_string();
    if !is_safe_rel(&rel) {
        return Ok(()); // a name that tries to leave the folder
    }
    if rel.to_lowercase().ends_with(".json") {
        if size < 1_000_000 {
            let mut s = String::new();
            if r.read_to_string(&mut s).is_ok() {
                if let Some(t) = serde_json::from_str::<serde_json::Value>(&s).ok().and_then(|v| v["photoTakenTime"]["timestamp"].as_str().and_then(|t| t.parse().ok())) {
                    taken.insert(rel, t);
                }
            }
        }
        return Ok(());
    }
    if rel.to_lowercase().ends_with(".html") {
        return Ok(());
    }
    let dest = crate::platform::join_rel(to, &rel);
    std::fs::create_dir_all(dest.parent().unwrap())?;
    if dest.metadata().is_ok_and(|m| m.len() == size) {
        files.push((rel, dest));
        return Ok(());
    }
    let part = dest.with_file_name(format!("{}.reliquary-part", dest.file_name().unwrap().to_string_lossy()));
    let mut f = File::create(&part)?;
    std::io::copy(r, &mut f)?;
    f.flush()?;
    drop(f);
    let mut at = dest.clone();
    let mut k = 2;
    while !crate::platform::rename_new(&part, &at)? {
        let stem = dest.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let ext = dest.extension().map(|x| format!(".{}", x.to_string_lossy())).unwrap_or_default();
        at = dest.with_file_name(format!("{stem} ({k}){ext}"));
        k += 1;
    }
    e.progress(|l| l.looked += 1);
    files.push((rel, at));
    Ok(())
}

/// Google's data file for `a.jpg` is called `a.jpg.json`, or
/// `a.jpg.supplemental-metadata.json`, cut short when the name is long.
fn date_for(taken: &HashMap<String, i64>, rel: &str) -> Option<i64> {
    if let Some(t) = taken.get(&format!("{rel}.json")).or_else(|| taken.get(&format!("{rel}.supplemental-metadata.json"))) {
        return Some(*t);
    }
    let edited = rel.replacen("-edited.", ".", 1);
    if edited != rel {
        if let Some(t) = date_for(taken, &edited) {
            return Some(t);
        }
    }
    taken.iter().find(|(k, _)| {
        let k = k.trim_end_matches(".json");
        k.len() >= rel.len().min(40) && (k.starts_with(rel) || (rel.starts_with(k) && k.len() > 40))
    }).map(|x| *x.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dates_are_found_under_googles_names() {
        let t: HashMap<String, i64> =
            [("A/a.jpg.json", 1), ("A/b.jpg.supplemental-metadata.json", 2), ("A/c.jpg.supplemental-me.json", 3)].map(|(k, v)| (k.to_string(), v)).into();
        assert_eq!(date_for(&t, "A/a.jpg"), Some(1));
        assert_eq!(date_for(&t, "A/b.jpg"), Some(2));
        assert_eq!(date_for(&t, "A/a-edited.jpg"), Some(1));
        assert_eq!(date_for(&t, "A/c.jpg"), Some(3));
        assert_eq!(date_for(&t, "A/zzz.jpg"), None);
    }
    #[test]
    fn export_names() {
        assert!(is_export("takeout-20261201T101010Z-1-001.zip") && is_export("takeout-x-3-001.tgz") && !is_export("holiday.zip"));
    }
}
