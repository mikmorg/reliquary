//! The home server: one directory of data, one HTTP API for the computers, and
//! one command for the organiser.

pub mod admin;
pub mod api;
pub mod claude;
pub mod config;
pub mod db;
pub mod jobs;
pub mod mail;
pub mod page;
pub mod pictures;
pub mod review;
pub mod store;
pub mod warnings;

pub fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

/// "24 December 2026, 14:05" in the server's own time zone.
pub fn when(ts: i64) -> String {
    use chrono::TimeZone;
    chrono::Local.timestamp_opt(ts, 0).single().map(|d| d.format("%-d %B %Y, %H:%M").to_string()).unwrap_or_default()
}

pub fn ago(ts: i64) -> String {
    let s = (now() - ts).max(0);
    match s {
        0..=119 => "just now".into(),
        120..=7199 => format!("{} minutes ago", s / 60),
        7200..=172_799 => format!("{} hours ago", s / 3600),
        _ => format!("{} days ago", s / 86400),
    }
}
