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
