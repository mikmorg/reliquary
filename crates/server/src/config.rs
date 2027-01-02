use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Config {
    /// The public address relatives' computers use, e.g. https://photos.example.org
    pub url: String,
    /// How relatives know the organiser. Shown in the app.
    pub organiser: String,
    /// One line that tells relatives how to reach the organiser when they are
    /// stuck, e.g. "Call Mike on 01632 960123". Shown on the pages behind an
    /// invitation and in the app. Empty: nothing is shown.
    pub contact: String,
    /// Address the reverse proxy forwards to.
    pub listen: String,
    /// Uploads are refused when less than this much disk would be left.
    pub keep_free_gb: u64,
    /// How long removed things can still be brought back with `undo`.
    pub undo_days: i64,
    /// A computer silent for this long is mentioned in the daily email.
    pub silent_days: i64,
    pub claude: Claude,
    pub mail: Option<Mail>,
}

/// The service that looks over the collections put on automatic.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Claude {
    /// Or leave empty and set ANTHROPIC_API_KEY.
    pub key: String,
    pub model: String,
    /// Pictures asked about in one day, so that the bill has a limit.
    pub most_a_day: u64,
    /// For tests. Empty: the real one.
    #[serde(skip_serializing)]
    pub url: String,
}
impl Default for Claude {
    fn default() -> Self {
        Claude { key: String::new(), model: "claude-opus-5-6".into(), most_a_day: 500, url: String::new() }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Mail {
    pub to: String,
    pub from: String,
    pub host: String,
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default)]
    pub user: String,
    /// The password itself, or leave empty and set RELIQUARY_MAIL_PASSWORD.
    #[serde(default)]
    pub password: String,
    /// "tls" (port 465), "starttls" (port 587) or "none" (a relay on this machine).
    #[serde(default = "default_security")]
    pub security: String,
}
fn default_port() -> u16 {
    587
}
fn default_security() -> String {
    "starttls".into()
}

impl Default for Config {
    fn default() -> Self {
        Config {
            url: "http://127.0.0.1:8460".into(),
            organiser: "the family organiser".into(),
            contact: String::new(),
            listen: "127.0.0.1:8460".into(),
            keep_free_gb: 50,
            undo_days: 30,
            silent_days: 30,
            claude: Claude::default(),
            mail: None,
        }
    }
}

impl Config {
    pub fn path(data: &Path) -> PathBuf {
        data.join("reliquary.toml")
    }
    pub fn load(data: &Path) -> Result<Config> {
        let p = Self::path(data);
        let text = std::fs::read_to_string(&p)
            .with_context(|| format!("No Reliquary here yet: {} is missing. Run \"reliquary init\" first", p.display()))?;
        let mut c: Config = toml::from_str(&text).with_context(|| format!("{} has a mistake in it", p.display()))?;
        c.url = c.url.trim_end_matches('/').to_string();
        c.contact = tidy(&c.contact);
        // a container has to listen on its own network, whatever the file says
        if let Ok(l) = std::env::var("RELIQUARY_LISTEN") {
            c.listen = l;
        }
        Ok(c)
    }
}

/// The contact line as it is shown: one line, no control characters, at most
/// about 120 characters, and ending like a sentence. A longer one is cut
/// between words and ends in "…".
pub fn tidy(t: &str) -> String {
    let words: Vec<String> =
        t.split_whitespace().map(|w| w.chars().filter(|c| !c.is_control()).collect::<String>()).filter(|w| !w.is_empty()).collect();
    let all = words.join(" ");
    let mut s: String = all.chars().take(120).collect();
    if s.len() < all.len() {
        // cut between words, and visibly: half a telephone number looks like a whole one
        let keep = s.rfind(' ').unwrap_or(s.len());
        s.truncate(keep);
        s.push('…');
    }
    if !s.is_empty() && !s.ends_with(['.', '!', '?', '…']) {
        s.push('.');
    }
    s
}

#[cfg(test)]
mod tests {
    use super::tidy;

    #[test]
    fn the_contact_line_is_one_tidy_sentence() {
        assert_eq!(tidy(""), "");
        assert_eq!(tidy("  \n "), "");
        assert_eq!(tidy("Call Mike"), "Call Mike.");
        assert_eq!(tidy("  Call\tMike   on\n01632 960123 "), "Call Mike on 01632 960123.");
        assert_eq!(tidy("Call\u{7} Mike!"), "Call Mike!");
        assert_eq!(tidy("Stuck? Why not call?"), "Stuck? Why not call?");
        let long = tidy(&"word ".repeat(100));
        assert!(long.chars().count() <= 120 && long.ends_with("word…"), "{long}");
        assert_eq!(tidy(&format!("{} 01632 960123", "word ".repeat(22).trim())), format!("{} 01632…", "word ".repeat(22).trim()));
    }
}
