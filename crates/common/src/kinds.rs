//! Kinds of file, judged from the name only.

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Picture,
    Video,
    Sound,
    Document,
    Archive,
    Program,
    Other,
}

const PICTURE: &[&str] = &[
    "jpg", "jpeg", "jpe", "png", "gif", "bmp", "tif", "tiff", "webp", "heic", "heif", "avif", "jxl", "dng", "cr2", "cr3", "nef",
    "arw", "orf", "rw2", "raf", "pef", "srw", "raw", "psd", "svg",
];
const VIDEO: &[&str] = &[
    "mp4", "mov", "m4v", "avi", "mkv", "wmv", "mpg", "mpeg", "3gp", "3g2", "webm", "mts", "m2ts", "vob", "flv", "dv", "mod",
];
const SOUND: &[&str] = &["mp3", "m4a", "wav", "flac", "ogg", "oga", "opus", "aac", "wma", "amr", "aif", "aiff", "mid"];
const DOCUMENT: &[&str] = &[
    "pdf", "doc", "docx", "odt", "rtf", "txt", "md", "xls", "xlsx", "ods", "csv", "ppt", "pptx", "odp", "pages", "numbers", "key",
    "epub", "mobi", "eml", "msg", "vcf", "ics", "wps", "wpd", "pub", "xps", "html", "htm", "mht", "one", "ged", "tex", "djvu",
];
const ARCHIVE: &[&str] = &["zip", "7z", "rar", "tar", "gz", "tgz", "bz2", "xz", "iso", "dmg", "img"];
const PROGRAM: &[&str] = &[
    "exe", "msi", "msix", "appx", "dll", "sys", "bat", "cmd", "com", "scr", "ps1", "vbs", "lnk", "url", "appimage", "deb", "rpm",
    "apk", "ipa", "jar", "so", "dylib", "bin", "cab", "drv", "ocx", "desktop",
];

pub fn ext(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, e)) if !stem.is_empty() && e.len() <= 8 => e.to_ascii_lowercase(),
        _ => String::new(),
    }
}

impl Kind {
    pub fn of(name: &str) -> Kind {
        let e = ext(name);
        let e = e.as_str();
        if PICTURE.contains(&e) {
            Kind::Picture
        } else if VIDEO.contains(&e) {
            Kind::Video
        } else if SOUND.contains(&e) {
            Kind::Sound
        } else if DOCUMENT.contains(&e) {
            Kind::Document
        } else if ARCHIVE.contains(&e) {
            Kind::Archive
        } else if PROGRAM.contains(&e) {
            Kind::Program
        } else {
            Kind::Other
        }
    }
    /// The word the organiser uses in the rules file.
    pub fn word(self) -> &'static str {
        match self {
            Kind::Picture => "pictures",
            Kind::Video => "videos",
            Kind::Sound => "sound",
            Kind::Document => "documents",
            Kind::Archive => "archives",
            Kind::Program => "programs",
            Kind::Other => "other",
        }
    }
    pub fn from_word(w: &str) -> Option<Kind> {
        Some(match w.to_ascii_lowercase().as_str() {
            "pictures" | "photos" | "picture" | "photo" => Kind::Picture,
            "videos" | "video" => Kind::Video,
            "sound" | "audio" | "music" => Kind::Sound,
            "documents" | "document" | "scans" => Kind::Document,
            "archives" | "archive" => Kind::Archive,
            "other" => Kind::Other,
            _ => return None,
        })
    }
    pub fn is_visual(self) -> bool {
        matches!(self, Kind::Picture | Kind::Video)
    }
}

/// The heading a file falls under when a folder is arranged by kind.
pub fn heading(name: &str) -> &'static str {
    match Kind::of(name) {
        Kind::Picture => "Pictures",
        Kind::Video => "Videos",
        Kind::Sound => "Music and sound",
        Kind::Archive => "Zip files and archives",
        Kind::Program => "Programs",
        Kind::Other => "Other files",
        Kind::Document => match ext(name).as_str() {
            "pdf" => "PDF documents",
            "doc" | "docx" | "odt" | "rtf" | "pages" | "wps" | "wpd" => "Word documents",
            "xls" | "xlsx" | "ods" | "csv" | "numbers" => "Spreadsheets",
            "ppt" | "pptx" | "odp" | "key" => "Presentations",
            "eml" | "msg" => "Saved emails",
            _ => "Other documents",
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn kinds() {
        assert_eq!(Kind::of("IMG_1.HEIC"), Kind::Picture);
        assert_eq!(Kind::of("a.b.MOV"), Kind::Video);
        assert_eq!(Kind::of("setup.exe"), Kind::Program);
        assert_eq!(Kind::of("README"), Kind::Other);
        assert_eq!(Kind::of(".jpg"), Kind::Other);
        assert_eq!(heading("t.xlsx"), "Spreadsheets");
        assert_eq!(heading("t.pdf"), "PDF documents");
    }
}
