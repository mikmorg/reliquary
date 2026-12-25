//! The skip rules. Three layers; the first match decides:
//! built in, set by the organiser, chosen by the person.
//!
//! The organiser's layer is one text file: `.gitignore`-style patterns, each
//! with a plain reason after ` # `, plus three `@` lines.

use crate::api::Level;
use crate::kinds::Kind;
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use serde::{Deserialize, Serialize};

pub const DEFAULT_RULES: &str = "\
# Family-wide skip rules for Reliquary.
#
# Lines starting with @ set limits. Every other line is a pattern in the style
# of .gitignore, with a plain reason after \" # \". Relatives see the reason.
# Computers pick up changes the next time they are in touch. A rule never
# removes anything that is already in the archive.
#
# Kinds of file: pictures videos sound documents archives other

@largest 50 GB
@family pictures videos sound documents
@personal pictures videos sound documents archives other

# Examples:
# *.iso                # Copies of discs
# *.ost                # Outlook's copies of mail kept by the provider
";

const BUILT_IN: &[(&str, &str)] = &[
    ("Thumbs.db", SYSTEM),
    ("ehthumbs*.db", SYSTEM),
    ("desktop.ini", SYSTEM),
    (".*", SYSTEM),
    ("$RECYCLE.BIN/", SYSTEM),
    ("System Volume Information/", SYSTEM),
    ("found.000/", SYSTEM),
    ("lost+found/", SYSTEM),
    ("*.lrdata/", SYSTEM),
    ("*.photoslibrary/resources/", SYSTEM),
    ("node_modules/", PARTS),
    ("bower_components/", PARTS),
    ("__pycache__/", PARTS),
    ("site-packages/", PARTS),
    ("~$*", TEMP),
    ("*.laccdb", TEMP),
    ("*.tmp", TEMP),
    ("*.temp", TEMP),
    ("*.part", TEMP),
    ("*.partial", TEMP),
    ("*.crdownload", TEMP),
    ("*.download", TEMP),
    ("*.reliquary-part", TEMP),
    ("*.lock", TEMP),
    ("*~", TEMP),
];

pub const SYSTEM: &str = "Hidden and system files";
pub const PARTS: &str = "Parts of programs that can be downloaded again";
pub const TEMP: &str = "Temporary and unfinished files";
pub const PROGRAMS: &str = "Programs and installers";
pub const EMPTY: &str = "Empty files";
pub const SIDECAR: &str = "Data files that came with a Google export";
pub const SCREENSHOTS: &str = "Screenshots";
pub const SMALL: &str = "Pictures too small to be photos (icons, thumbnails)";

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Layer {
    /// Always on.
    Builtin,
    /// Set by the family organiser.
    Organiser,
    /// A switch the person can flip.
    Person,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skip {
    pub reason: String,
    pub layer: Layer,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Switches {
    pub screenshots: bool,
    pub small: bool,
}

impl Default for Switches {
    fn default() -> Self {
        Switches { screenshots: true, small: true }
    }
}

struct Pattern {
    matcher: Gitignore,
    reason: String,
}

pub struct Rules {
    builtin: Vec<Pattern>,
    organiser: Vec<Pattern>,
    pub largest: u64,
    family: Vec<Kind>,
    personal: Vec<Kind>,
}

fn pattern(p: &str, reason: &str) -> Result<Pattern, String> {
    let mut b = GitignoreBuilder::new("");
    b.case_insensitive(true).map_err(|e| e.to_string())?;
    b.add_line(None, p).map_err(|e| format!("\"{p}\" is not a pattern I understand: {e}"))?;
    let matcher = b.build().map_err(|e| e.to_string())?;
    Ok(Pattern { matcher, reason: reason.to_string() })
}

fn parse_size(s: &str) -> Option<u64> {
    let s = s.trim().to_ascii_uppercase();
    let split = s.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(s.len());
    let n: f64 = s[..split].parse().ok()?;
    let m = match s[split..].trim() {
        "" | "B" | "BYTES" => 1.0,
        "KB" | "K" => 1e3,
        "MB" | "M" => 1e6,
        "GB" | "G" => 1e9,
        "TB" | "T" => 1e12,
        _ => return None,
    };
    Some((n * m) as u64)
}

impl Rules {
    /// Parse the organiser's file. Errors name the line, so that the command
    /// which edits the file can refuse a mistake before any computer sees it.
    pub fn parse(text: &str) -> Result<Rules, String> {
        let mut r = Rules {
            builtin: BUILT_IN.iter().map(|(p, why)| pattern(p, why).expect("built-in pattern")).collect(),
            organiser: vec![],
            largest: u64::MAX,
            family: vec![Kind::Picture, Kind::Video, Kind::Sound, Kind::Document],
            personal: vec![Kind::Picture, Kind::Video, Kind::Sound, Kind::Document, Kind::Archive, Kind::Other],
        };
        for (i, raw) in text.lines().enumerate() {
            let at = |e: String| format!("Line {}: {e}", i + 1);
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(d) = line.strip_prefix('@') {
                let d = d.split(" #").next().unwrap_or("").trim();
                let (word, rest) = d.split_once(char::is_whitespace).unwrap_or((d, ""));
                match word {
                    "largest" => {
                        r.largest = parse_size(rest).ok_or_else(|| at(format!("\"{rest}\" is not a size. Try: @largest 50 GB")))?
                    }
                    "family" | "personal" => {
                        let mut v = vec![];
                        for w in rest.split_whitespace() {
                            v.push(Kind::from_word(w).ok_or_else(|| {
                                at(format!("\"{w}\" is not a kind of file. Use: pictures videos sound documents archives other"))
                            })?);
                        }
                        if v.is_empty() {
                            return Err(at(format!("@{word} needs at least one kind of file")));
                        }
                        if word == "family" { r.family = v } else { r.personal = v }
                    }
                    _ => return Err(at(format!("I do not know \"@{word}\". Use @largest, @family or @personal"))),
                }
                continue;
            }
            let (pat, why) = match line.split_once(" #") {
                Some((p, w)) => (p.trim(), w.trim()),
                None => (line, ""),
            };
            let why = if why.is_empty() { format!("Files matching {pat}") } else { why.to_string() };
            r.organiser.push(pattern(pat, &why).map_err(at)?);
        }
        Ok(r)
    }

    fn first(list: &[Pattern], rel: &str, dir: bool) -> Option<String> {
        list.iter().find(|p| p.matcher.matched(rel, dir).is_ignore()).map(|p| p.reason.clone())
    }

    /// Should this whole folder be passed over? Checked on the way down, so
    /// that nothing inside a skipped folder is even listed.
    pub fn skip_dir(&self, rel: &str) -> Option<Skip> {
        if let Some(reason) = Self::first(&self.builtin, rel, true) {
            return Some(Skip { reason, layer: Layer::Builtin });
        }
        Self::first(&self.organiser, rel, true).map(|reason| Skip { reason, layer: Layer::Organiser })
    }

    /// Everything that can be decided from the name and size alone.
    pub fn skip_file(&self, rel: &str, size: u64, level: Level, sw: Switches) -> Option<Skip> {
        let builtin = |r: &str| Some(Skip { reason: r.to_string(), layer: Layer::Builtin });
        let organiser = |r: String| Some(Skip { reason: r, layer: Layer::Organiser });
        if let Some(r) = Self::first(&self.builtin, rel, false) {
            return builtin(&r);
        }
        let name = rel.rsplit('/').next().unwrap_or(rel);
        let kind = Kind::of(name);
        if kind == Kind::Program {
            return builtin(PROGRAMS);
        }
        if size == 0 {
            return builtin(EMPTY);
        }
        if is_google_sidecar(rel) {
            return builtin(SIDECAR);
        }
        if let Some(r) = Self::first(&self.organiser, rel, false) {
            return organiser(r);
        }
        let allowed = if level == Level::Family { &self.family } else { &self.personal };
        if !allowed.contains(&kind) {
            return organiser(format!("Files that are not {}", list(allowed)));
        }
        if size > self.largest {
            return organiser(format!("Files larger than {}", crate::human_size(self.largest)));
        }
        if sw.screenshots && kind == Kind::Picture && is_screenshot(rel) {
            return Some(Skip { reason: SCREENSHOTS.into(), layer: Layer::Person });
        }
        None
    }

    /// The part that needs the picture's dimensions.
    pub fn skip_small(&self, w: usize, h: usize, sw: Switches) -> Option<Skip> {
        (sw.small && w > 0 && h > 0 && w.max(h) < 320).then(|| Skip { reason: SMALL.into(), layer: Layer::Person })
    }
}

fn list(kinds: &[Kind]) -> String {
    let w: Vec<&str> = kinds.iter().map(|k| k.word()).collect();
    match w.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} or {last}", rest.join(", ")),
        Some((last, _)) => last.to_string(),
        None => String::new(),
    }
}

fn is_google_sidecar(rel: &str) -> bool {
    let l = rel.to_ascii_lowercase();
    l.ends_with(".json") && (l.contains("google photos/") || l.contains("takeout/") || l.ends_with("supplemental-metadata.json"))
}

pub fn is_screenshot(rel: &str) -> bool {
    let l = rel.to_lowercase();
    let name = l.rsplit('/').next().unwrap_or(&l);
    name.starts_with("screenshot")
        || name.starts_with("screen shot")
        || name.starts_with("screen recording")
        || name.starts_with("schermafbeelding")
        || name.starts_with("captura de pantalla")
        || name.starts_with("bildschirmfoto")
        || l.split('/').rev().skip(1).any(|d| d == "screenshots")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn why(r: &Rules, rel: &str, size: u64, level: Level) -> Option<String> {
        r.skip_file(rel, size, level, Switches::default()).map(|s| s.reason)
    }

    #[test]
    fn default_file_parses_and_built_in_rules_apply() {
        let r = Rules::parse(DEFAULT_RULES).unwrap();
        assert_eq!(r.largest, 50_000_000_000);
        for sys in ["Thumbs.db", "a/THUMBS.DB", ".DS_Store", "x/.hidden/a.jpg", "desktop.ini"] {
            assert_eq!(why(&r, sys, 9, Level::Family).as_deref(), if sys == "x/.hidden/a.jpg" { None } else { Some(SYSTEM) }, "{sys}");
        }
        assert!(r.skip_dir("x/.hidden").is_some());
        assert!(r.skip_dir("$RECYCLE.BIN").is_some());
        assert!(r.skip_dir("Holiday").is_none());
        assert_eq!(why(&r, "~$letter.docx", 9, Level::Personal).as_deref(), Some(TEMP));
        assert_eq!(why(&r, "film.mp4.crdownload", 9, Level::Family).as_deref(), Some(TEMP));
        assert_eq!(why(&r, "setup.EXE", 9, Level::Personal).as_deref(), Some(PROGRAMS));
        assert_eq!(why(&r, "a.jpg", 0, Level::Family).as_deref(), Some(EMPTY));
        assert_eq!(why(&r, "a.jpg", 5, Level::Family), None);
    }

    #[test]
    fn kinds_differ_by_level() {
        let r = Rules::parse(DEFAULT_RULES).unwrap();
        assert!(why(&r, "backup.zip", 5, Level::Family).unwrap().starts_with("Files that are not pictures"));
        assert_eq!(why(&r, "backup.zip", 5, Level::Personal), None);
        assert_eq!(why(&r, "model.xyz", 5, Level::Personal), None);
    }

    #[test]
    fn organiser_patterns_reasons_and_limits() {
        let r = Rules::parse("@largest 1 MB\n*.iso # Copies of discs\nold stuff/\n!keep.txt\n").unwrap();
        assert_eq!(why(&r, "a/b.iso", 5, Level::Personal).as_deref(), Some("Copies of discs"));
        assert!(r.skip_dir("x/old stuff").is_some());
        assert_eq!(why(&r, "a.jpg", 1_000_001, Level::Family).as_deref(), Some("Files larger than 1.0 MB"));
        assert_eq!(why(&r, "a.jpg", 1_000_000, Level::Family), None);
    }

    #[test]
    fn mistakes_name_the_line() {
        for (text, want) in [
            ("\n@largest lots", "Line 2"),
            ("@family photos frogs", "frogs"),
            ("@colour red", "@colour"),
            ("[z-a]", "Line 1"),
        ] {
            let e = Rules::parse(text).err().unwrap();
            assert!(e.contains(want), "{e}");
        }
    }

    #[test]
    fn personal_switches() {
        let r = Rules::parse("").unwrap();
        let off = Switches { screenshots: false, small: false };
        assert_eq!(r.skip_file("Screenshot 2024.png", 5, Level::Family, Switches::default()).unwrap().layer, Layer::Person);
        assert!(r.skip_file("Screenshots/a.png", 5, Level::Family, Switches::default()).is_some());
        assert!(r.skip_file("Screenshot 2024.png", 5, Level::Family, off).is_none());
        assert!(r.skip_small(64, 64, Switches::default()).is_some());
        assert!(r.skip_small(64, 64, off).is_none());
        assert!(r.skip_small(4000, 200, Switches::default()).is_none());
    }

    #[test]
    fn google_sidecars() {
        let r = Rules::parse("").unwrap();
        assert_eq!(why(&r, "Google Photos/2020/a.jpg.supplemental-metadata.json", 5, Level::Personal).as_deref(), Some(SIDECAR));
        assert_eq!(why(&r, "notes/data.json", 5, Level::Personal), None);
    }
}
