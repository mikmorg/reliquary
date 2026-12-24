//! Plain facts about a file: when a picture was taken, how large it is, and
//! where it seems to have come from. Contents are never analysed.

use reliquary_common::kinds::Kind;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

/// When a picture was taken, from its camera details, as local seconds.
pub fn taken(p: &Path, name: &str) -> Option<i64> {
    if Kind::of(name) != Kind::Picture {
        return None;
    }
    let f = File::open(p).ok()?;
    let ex = exif::Reader::new().read_from_container(&mut BufReader::new(f)).ok()?;
    for tag in [exif::Tag::DateTimeOriginal, exif::Tag::DateTimeDigitized] {
        if let Some(exif::Value::Ascii(v)) = ex.get_field(tag, exif::In::PRIMARY).map(|f| &f.value) {
            if let Some(d) = v.first().and_then(|b| exif::DateTime::from_ascii(b).ok()) {
                let d = chrono::NaiveDate::from_ymd_opt(d.year as i32, d.month as u32, d.day as u32)?.and_hms_opt(d.hour as u32, d.minute as u32, d.second as u32)?;
                let t = d.and_utc().timestamp();
                // cameras with a flat battery say 1970 or 2000-01-01
                return (t > 0).then_some(t);
            }
        }
    }
    None
}

pub fn dimensions(p: &Path) -> Option<(usize, usize)> {
    imagesize::size(p).ok().map(|s| (s.width, s.height))
}

/// Looks like something saved from the internet or received in a message.
pub fn saved(path: &Path, rel: &str) -> bool {
    let l = rel.to_lowercase();
    let name = l.rsplit('/').next().unwrap_or(&l);
    let by_name = l.contains("whatsapp")
        || l.contains("telegram")
        || l.split('/').rev().skip(1).any(|d| d == "downloads" || d == "signal" || d == "messenger" || d == "snapchat")
        || name.starts_with("fb_img")
        || name.starts_with("received_")
        || name.starts_with("signal-")
        || (name.starts_with("img-") && name.contains("-wa"))
        || (name.starts_with("vid-") && name.contains("-wa"));
    if by_name {
        return true;
    }
    #[cfg(windows)]
    {
        // Windows notes on each download which zone it came from
        let mut s = path.as_os_str().to_owned();
        s.push(":Zone.Identifier");
        if let Ok(t) = std::fs::read_to_string(s) {
            return t.contains("ZoneId=3");
        }
    }
    let _ = path;
    false
}

const PERSONAL: &[&str] = &[
    "tax", "bank", "payslip", "passport", "medical", "insurance", "password", "salary", "pension", "mortgage", "divorce", "diary",
    "statement", "loan", "invoice", "social security", "ssn", "will and testament", "test results", "prescription",
];

/// A name that suggests something personal. Only ever used to point.
pub fn personal(rel: &str) -> bool {
    let l = rel.to_lowercase();
    PERSONAL.iter().any(|w| {
        l.match_indices(w).any(|(i, _)| {
            let letter = |c: Option<char>| c.is_some_and(char::is_alphabetic);
            let after = &l[i + w.len()..];
            let end = after.strip_prefix("es").or_else(|| after.strip_prefix('s')).unwrap_or(after);
            // "tax" but not "syntax" or "taxi"; "banks" and "taxes" do count
            !letter(l[..i].chars().next_back()) && (!letter(after.chars().next()) || !letter(end.chars().next()))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn personal_words() {
        for y in ["Tax return 2019.pdf", "bank/statement.pdf", "taxes.xlsx", "my_passport.jpg", "Passwords.docx"] {
            assert!(personal(y), "{y}");
        }
        for n in ["Taxi ride.jpg", "syntax.txt", "Beach.jpg", "embankment.jpg", "bankside.jpg"] {
            assert!(!personal(n), "{n}");
        }
    }
    #[test]
    fn saved_from_elsewhere() {
        let p = Path::new("/nowhere");
        assert!(saved(p, "WhatsApp Images/a.jpg") && saved(p, "IMG-20200101-WA0001.jpg") && saved(p, "FB_IMG_1.jpg"));
        assert!(!saved(p, "IMG_2041.jpg") && !saved(p, "Holiday/img-1.jpg"));
    }
}
