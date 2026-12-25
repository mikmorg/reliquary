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
/// Things people write, keep and make, under the heading each is listed by.
const DOCUMENT: &[(&str, &[&str])] = &[
    ("PDF documents", &["pdf", "xps", "djvu"]),
    ("Word documents", &["doc", "docx", "docm", "dot", "dotx", "odt", "ott", "sxw", "rtf", "pages", "wps", "wpd", "wri", "abw"]),
    ("Spreadsheets", &["xls", "xlsx", "xlsm", "xlsb", "ods", "sxc", "csv", "tsv", "numbers", "wks", "wk1", "qpw"]),
    ("Presentations", &["ppt", "pptx", "pps", "ppsx", "odp", "key"]),
    ("Saved emails", &["eml", "emlx", "msg"]),
    ("Contacts and calendars", &["vcf", "ics"]),
    ("Books", &["epub", "mobi", "azw", "azw3", "fb2", "cbz", "cbr"]),
    ("Family trees", &["ged", "gedz", "gramps", "ftm", "ftmb", "paf", "rmgc", "rmtree"]),
    ("Drawings and designs", &["ai", "eps", "indd", "cdr", "xcf", "afdesign", "afphoto", "afpub", "dwg", "dxf", "skp", "odg", "vsd", "vsdx", "kra", "pub"]),
    ("Sheet music", &["mscz", "mscx", "sib", "musx", "mxl", "musicxml", "gp", "gp5"]),
    ("Maps and routes", &["gpx", "kml", "kmz", "tcx", "fit"]),
    ("Notes and other text", &["txt", "md", "html", "htm", "mht", "mhtml", "one", "onepkg", "enex", "tex"]),
];
/// Not documents, but worth calling by name.
const OTHER: &[(&str, &[&str])] = &[
    ("Mailboxes", &["pst", "ost", "olm", "mbox", "mbx", "dbx", "nsf"]),
    ("Databases and accounts", &["mdb", "accdb", "sqlite", "sqlite3", "db", "odb", "kdbx", "kdb", "qbw", "qbb", "qdf", "mny", "gnucash", "ofx", "qif"]),
];
fn under(table: &[(&'static str, &[&str])], e: &str) -> Option<&'static str> {
    table.iter().find(|(_, v)| v.contains(&e)).map(|x| x.0)
}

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
        } else if under(DOCUMENT, e).is_some() {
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
        Kind::Other => under(OTHER, &ext(name)).unwrap_or("Other files"),
        Kind::Document => under(DOCUMENT, &ext(name)).unwrap_or("Notes and other text"),
    }
}

/// Something a person wrote or was sent, as opposed to the loose text and web
/// pages that come with programs. A few of these are already a collection.
pub fn is_paper(name: &str) -> bool {
    Kind::of(name) == Kind::Document && heading(name) != "Notes and other text"
}

/// What a file is, in a sentence, for kinds whose inside cannot be shown.
pub fn about(name: &str) -> Option<&'static str> {
    Some(match ext(name).as_str() {
        "pst" | "olm" => "An Outlook mailbox: mail, contacts and calendar together in one file.",
        "ost" => "Outlook's own copy of a mailbox that is kept by the mail provider.",
        "mbox" | "mbx" | "dbx" | "nsf" => "A mailbox: many emails together in one file.",
        "msg" => "An email saved from Outlook.",
        "doc" | "wps" | "wpd" | "wri" | "sxw" => "A document from an older word processor.",
        "xls" | "xlsb" | "wks" | "wk1" | "qpw" | "sxc" => "A spreadsheet from an older program.",
        "ppt" | "pps" => "A presentation from an older version of PowerPoint.",
        "pages" | "numbers" | "key" => "A document made on an Apple device.",
        "one" | "onepkg" => "A OneNote notebook.",
        "kdbx" | "kdb" => "A password safe. It stays locked with its own password.",
        "mdb" | "accdb" | "odb" | "sqlite" | "sqlite3" | "db" => "A database that belongs to another program.",
        "qbw" | "qbb" | "qdf" | "mny" | "gnucash" => "The books of an accounting program.",
        "iso" | "img" | "dmg" => "A copy of a whole disc.",
        "7z" | "rar" | "bz2" | "xz" => "Several files packed into one.",
        _ => match heading(name) {
            "Books" => "An electronic book.",
            "Family trees" => "A family tree, from a genealogy program.",
            "Drawings and designs" => "A drawing or design.",
            "Sheet music" => "Written music.",
            "Maps and routes" => "A map or a route.",
            _ => return None,
        },
    })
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
        assert_eq!((Kind::of("Smith.FTM"), heading("Smith.ftm")), (Kind::Document, "Family trees"));
        assert_eq!((Kind::of("archive.pst"), heading("archive.pst")), (Kind::Other, "Mailboxes"));
        assert!(is_paper("letter.docx") && !is_paper("readme.txt") && !is_paper("a.jpg"));
        assert!(about("archive.pst").is_some() && about("letter.docx").is_none());
    }
}
