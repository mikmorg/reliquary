use crate::config::Config;
use anyhow::{Context, Result, bail};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{Message, SmtpTransport, Transport};
use std::path::Path;

/// Send one email to the organiser. Without mail settings the text goes to
/// `unsent/` in the data directory, so nothing is lost and tests can read it.
pub fn send(data: &Path, cfg: &Config, subject: &str, body: &str) -> Result<()> {
    let Some(m) = &cfg.mail else {
        let dir = data.join("unsent");
        std::fs::create_dir_all(&dir)?;
        let name = format!("{}.txt", chrono::Utc::now().format("%Y%m%d-%H%M%S%.6f"));
        std::fs::write(dir.join(name), format!("{subject}\n\n{body}"))?;
        return Ok(());
    };
    let msg = Message::builder()
        .from(m.from.parse().context("mail.from")?)
        .to(m.to.parse().context("mail.to")?)
        .subject(subject)
        .body(body.to_string())?;
    let mut t = match m.security.as_str() {
        "tls" => SmtpTransport::relay(&m.host)?,
        "starttls" => SmtpTransport::starttls_relay(&m.host)?,
        "none" => SmtpTransport::builder_dangerous(&m.host),
        s => bail!("mail.security must be tls, starttls or none, not \"{s}\""),
    }
    .port(m.port);
    if !m.user.is_empty() {
        let pw = if m.password.is_empty() { std::env::var("RELIQUARY_MAIL_PASSWORD").unwrap_or_default() } else { m.password.clone() };
        t = t.credentials(Credentials::new(m.user.clone(), pw));
    }
    t.build().send(&msg)?;
    Ok(())
}

/// What is in `unsent/`, oldest first: when it was written and its first line.
/// A message counts as unread for as long as its file is there.
pub fn unsent(data: &Path) -> Result<Vec<(Option<i64>, String)>> {
    let dir = data.join("unsent");
    let files = match std::fs::read_dir(&dir) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e).with_context(|| format!("could not look in {}", dir.display())),
    };
    let mut paths: Vec<_> = files.map(|f| f.map(|f| f.path())).collect::<std::io::Result<_>>()?;
    paths.retain(|p| p.extension().is_some_and(|x| x == "txt"));
    paths.sort();
    let mut all = vec![];
    for p in paths {
        let stem = p.file_stem().unwrap_or_default().to_string_lossy();
        let at = chrono::NaiveDateTime::parse_from_str(stem.split('.').next().unwrap_or(""), "%Y%m%d-%H%M%S").ok().map(|t| t.and_utc().timestamp());
        // one that cannot be read is still a message, and must not hide the others
        let subject = match std::fs::read(&p) {
            Ok(b) => {
                let text = String::from_utf8_lossy(&b);
                let line = text.lines().next().unwrap_or("");
                line.strip_prefix("Reliquary: ").unwrap_or(line).chars().filter(|c| !c.is_control()).collect()
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue, // deleted just now
            Err(e) => format!("{stem}.txt could not be read: {e}"),
        };
        all.push((at, subject));
    }
    Ok(all)
}
