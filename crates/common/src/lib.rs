//! What the client and the server must agree on: the protocol, the kinds of
//! file, and the skip rules.

pub mod alone;
pub mod api;
pub mod kinds;
pub mod names;
pub mod rules;

use sha2::{Digest, Sha256};
use std::io::Read;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// SHA-256 of everything a reader yields, as lowercase hex, with the byte count.
pub fn hash_reader(mut r: impl Read) -> std::io::Result<(String, u64)> {
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    let mut n = 0u64;
    loop {
        let k = match r.read(&mut buf) {
            Ok(k) => k,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        if k == 0 {
            break;
        }
        h.update(&buf[..k]);
        n += k as u64;
    }
    Ok((hex::encode(h.finalize()), n))
}

pub fn hash_bytes(b: &[u8]) -> String {
    hex::encode(Sha256::digest(b))
}

/// A content hash as it travels: 64 lowercase hex digits and nothing else, so
/// it is always safe to use as a file name.
/// The four words of an invitation, however they were typed or passed on:
/// "River Apple  seven, moon" is `river-apple-seven-moon`.
pub fn invite_words(t: &str) -> Option<String> {
    let v: Vec<String> = t.split(|c: char| !c.is_ascii_alphabetic()).filter(|w| !w.is_empty()).map(|w| w.to_ascii_lowercase()).collect();
    (v.len() == 4 && v.iter().all(|w| (3..=8).contains(&w.len()))).then(|| v.join("-"))
}

pub fn is_hash(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

/// Paths travel relative to the watched folder, with `/` between the parts.
/// Anything that could step outside the folder is refused.
pub fn is_safe_rel(p: &str) -> bool {
    !p.is_empty()
        && p.len() < 4096
        && !p.contains('\0')
        && !p.contains('\\')
        && p.split('/').all(|c| !c.is_empty() && c != "." && c != "..")
}

/// "3.4 GB", in the units people see in File Explorer.
pub fn human_size(b: u64) -> String {
    const U: [&str; 5] = ["bytes", "KB", "MB", "GB", "TB"];
    let mut v = b as f64;
    let mut i = 0;
    while v >= 1000.0 && i < 4 {
        v /= 1000.0;
        i += 1;
    }
    if i == 0 {
        format!("{b} bytes")
    } else if v >= 10.0 {
        format!("{v:.0} {}", U[i])
    } else {
        format!("{v:.1} {}", U[i])
    }
}

/// 1412 -> "1,412"
pub fn commas(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

pub fn items(n: u64) -> String {
    if n == 1 { "1 item".into() } else { format!("{} items", commas(n)) }
}

/// How long something has been waiting, in the words people use: "a week",
/// "two weeks", "three weeks", "a month", "3 months". Meant for seven days
/// and more.
pub fn how_long(secs: u64) -> String {
    let days = secs / 86400;
    match days {
        0..=13 => "a week".into(),
        14..=20 => "two weeks".into(),
        21..=27 => "three weeks".into(),
        28..=59 => "a month".into(),
        _ => format!("{} months", days / 30),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashing_and_checks() {
        let (h, n) = hash_reader(&b"abc"[..]).unwrap();
        assert_eq!(h, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(n, 3);
        assert!(is_hash(&h));
        assert!(!is_hash(&h.to_uppercase()));
        assert!(!is_hash("../../etc/passwd"));
    }

    #[test]
    fn relative_paths_cannot_escape() {
        for good in ["a.jpg", "2019/Beach/a b.jpg", "...odd", "a..b"] {
            assert!(is_safe_rel(good), "{good}");
        }
        for bad in ["", "/etc/passwd", "../a", "a/../b", "a//b", "a/", "a\\..\\b", "./a", "a\0b"] {
            assert!(!is_safe_rel(bad), "{bad:?}");
        }
    }

    #[test]
    fn numbers_for_people() {
        assert_eq!(commas(1), "1");
        assert_eq!(commas(1412), "1,412");
        assert_eq!(commas(1234567), "1,234,567");
        assert_eq!(human_size(999), "999 bytes");
        assert_eq!(human_size(3_400_000_000), "3.4 GB");
        assert_eq!(items(1), "1 item");
    }

    #[test]
    fn a_wait_in_words() {
        for (days, words) in [
            (7, "a week"),
            (13, "a week"),
            (14, "two weeks"),
            (20, "two weeks"),
            (21, "three weeks"),
            (27, "three weeks"),
            (28, "a month"),
            (59, "a month"),
            (60, "2 months"),
            (95, "3 months"),
        ] {
            assert_eq!(how_long(days * 86400), words, "{days} days");
            assert_eq!(how_long(days * 86400 + 86399), words, "{days} days and most of another");
        }
    }
}
