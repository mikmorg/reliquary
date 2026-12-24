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
    /// Address the reverse proxy forwards to.
    pub listen: String,
    /// Uploads are refused when less than this much disk would be left.
    pub keep_free_gb: u64,
    /// How long removed things can still be brought back with `undo`.
    pub undo_days: i64,
    /// A computer silent for this long is mentioned in the daily email.
    pub silent_days: i64,
    pub mail: Option<Mail>,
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
            listen: "127.0.0.1:8460".into(),
            keep_free_gb: 50,
            undo_days: 30,
            silent_days: 30,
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
        // a container has to listen on its own network, whatever the file says
        if let Ok(l) = std::env::var("RELIQUARY_LISTEN") {
            c.listen = l;
        }
        Ok(c)
    }
}
