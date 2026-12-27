//! Everything the app does, without a window: finding, classifying, sending
//! and getting back. The window (see app/) only calls [`engine::Engine::call`].

pub mod discover;
pub mod engine;
pub mod getback;
pub mod hub;
pub mod index;
pub mod meta;
pub mod net;
pub mod peek;
pub mod phone;
pub mod platform;
pub mod scan;
pub mod send;
pub mod takeout;
pub mod thumbs;
pub mod views;
pub mod waiting;

static LOG: std::sync::Mutex<Option<std::path::PathBuf>> = std::sync::Mutex::new(None);

/// Keep a record beside the app's data, for when someone helps by phone. It
/// stays on this computer.
pub fn log_to(dir: &std::path::Path) {
    let _ = std::fs::create_dir_all(dir);
    *LOG.lock().unwrap() = Some(dir.join("log.txt"));
}
pub fn log(text: &str) {
    use std::io::Write;
    eprintln!("{text}");
    let g = LOG.lock().unwrap();
    let Some(p) = g.as_ref() else { return };
    if p.metadata().is_ok_and(|m| m.len() > 1_000_000) {
        let _ = std::fs::rename(p, p.with_extension("old.txt"));
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
        let _ = writeln!(f, "{} {text}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"));
    }
}

pub fn now() -> i64 {
    chrono::Utc::now().timestamp()
}
