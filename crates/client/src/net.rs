//! Talking to the home server.

use anyhow::Result;
use base64::Engine as _;
use reliquary_common::api::*;
use reqwest::StatusCode;
use reqwest::blocking::{Client, RequestBuilder, Response};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::time::Duration;

/// Why a request did not succeed, in the terms the engine acts on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    /// Could not be reached. Wait and try again.
    Offline,
    /// The organiser disconnected this computer.
    Disconnected,
    /// Not confirmed by the organiser yet.
    Waiting,
    Full,
    BadInvite,
    Mismatch,
    TooLarge,
    /// The server has no such thing (any more).
    Missing,
    Other(String),
}

impl std::fmt::Display for Trouble {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(match self {
            Trouble::Offline => "The family archive can't be reached right now.",
            Trouble::Disconnected => "This computer is no longer connected to the family archive.",
            Trouble::Waiting => "The family organiser has not confirmed this computer yet.",
            Trouble::Full => "The family archive is full.",
            Trouble::BadInvite => "This invitation has already been used, or it is too old. Ask for a new one.",
            Trouble::Mismatch => "The file changed while it was being sent.",
            Trouble::TooLarge => "Too much at once.",
            Trouble::Missing => "The family archive does not have it any more.",
            Trouble::Other(s) => s,
        })
    }
}
impl std::error::Error for Trouble {}

impl From<reqwest::Error> for Trouble {
    fn from(_: reqwest::Error) -> Self {
        Trouble::Offline
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Identity {
    pub url: String,
    pub token: String,
}

#[derive(Clone)]
pub struct Net {
    http: Client,
    pub id: Identity,
}

pub fn client() -> Client {
    Client::builder()
        .user_agent(concat!("Reliquary/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(20))
        .timeout(None)
        .build()
        .expect("http client")
}

fn check(r: Response) -> Result<Response, Trouble> {
    let s = r.status();
    if s.is_success() {
        return Ok(r);
    }
    if s == StatusCode::PAYLOAD_TOO_LARGE {
        return Err(Trouble::TooLarge);
    }
    // the server is still busy with what arrived a moment ago: try again later
    if s == StatusCode::CONFLICT || s == StatusCode::LOCKED {
        return Err(Trouble::Offline);
    }
    let e: Option<ApiError> = r.json().ok();
    Err(match e.as_ref().map(|e| e.code.as_str()) {
        Some(code::DISCONNECTED) => Trouble::Disconnected,
        Some(code::WAITING) => Trouble::Waiting,
        Some(code::FULL) => Trouble::Full,
        Some(code::BAD_INVITE) => Trouble::BadInvite,
        Some(code::MISMATCH) => Trouble::Mismatch,
        Some(code::NOT_FOUND) => Trouble::Missing,
        // An answer that is not ours, such as a proxy's error page while the
        // server restarts, means "not reachable", never "disconnected".
        None => Trouble::Offline,
        _ if s.is_server_error() => Trouble::Offline,
        _ => Trouble::Other(e.map(|e| e.error).unwrap_or_default()),
    })
}

/// The address and code from an invitation link, or from the name of the
/// downloaded installer: `Reliquary (code@host).exe`.
pub fn parse_invite(text: &str) -> Option<(String, String)> {
    let ok = |c: &str| c.len() == 32 && c.bytes().all(|b| b.is_ascii_hexdigit());
    let text = text.trim();
    if let Some((url, rest)) = text.split_once("/join/") {
        let url = url.rsplit("link=").next()?;
        let code: String = rest.chars().take_while(|c| c.is_ascii_hexdigit()).collect();
        let start = url.rfind("http")?;
        let url = &url[start..];
        return (ok(&code) && (url.starts_with("https://") || url.starts_with("http://"))).then(|| (url.to_string(), code));
    }
    let at = text.find('@')?;
    let code = text.get(at.checked_sub(32)?..at)?;
    let host: String = text[at + 1..].chars().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '=')).collect();
    if !ok(code) || host.is_empty() {
        return None;
    }
    let host = host.replace('=', ":");
    let local = host.starts_with("127.0.0.1") || host.starts_with("localhost");
    Some((format!("{}://{host}", if local { "http" } else { "https" }), code.to_string()))
}

pub fn join(url: &str, code: &str) -> Result<(Identity, Joined), Trouble> {
    let j = Join {
        code: code.into(),
        computer: crate::platform::computer_name(),
        os: crate::platform::os_name().into(),
        version: reliquary_common::VERSION.into(),
    };
    let r = check(client().post(format!("{url}/api/v1/join")).timeout(Duration::from_secs(60)).json(&j).send()?)?;
    let j: Joined = r.json()?;
    Ok((Identity { url: url.into(), token: j.token.clone() }, j))
}

pub enum Created {
    Held,
    At(String, u64),
}

impl Net {
    pub fn new(id: Identity) -> Net {
        Net { http: client(), id }
    }
    fn url(&self, p: &str) -> String {
        format!("{}{p}", self.id.url)
    }
    fn go(&self, b: RequestBuilder) -> Result<Response, Trouble> {
        check(b.bearer_auth(&self.id.token).send()?)
    }
    fn post<T: DeserializeOwned>(&self, p: &str, v: &impl Serialize) -> Result<T, Trouble> {
        Ok(self.go(self.http.post(self.url(p)).timeout(Duration::from_secs(180)).json(v))?.json()?)
    }

    pub fn checkin(&self, s: &CheckIn) -> Result<CheckedIn, Trouble> {
        self.post("/api/v1/checkin", s)
    }
    pub fn held(&self, hashes: Vec<String>) -> Result<Vec<Held>, Trouble> {
        Ok(self.post::<HeldAnswer>("/api/v1/held", &HeldQuery { hashes })?.held)
    }
    pub fn folder(&self, f: &Folder) -> Result<(), Trouble> {
        self.go(self.http.put(self.url(&format!("/api/v1/folders/{}", f.id))).timeout(Duration::from_secs(180)).json(f)).map(|_| ())
    }
    pub fn sightings(&self, s: &Sightings) -> Result<SightingsAnswer, Trouble> {
        self.post("/api/v1/sightings", s)
    }
    pub fn report(&self, a: &Accepted) -> Result<(), Trouble> {
        self.go(self.http.post(self.url("/api/v1/reports")).timeout(Duration::from_secs(60)).json(a)).map(|_| ())
    }
    pub fn request(&self, q: &NewRequest) -> Result<RequestState, Trouble> {
        self.post("/api/v1/requests", q)
    }
    pub fn mine(&self, after: i64) -> Result<MineAnswer, Trouble> {
        Ok(self.go(self.http.get(self.url(&format!("/api/v1/mine?after={after}"))).timeout(Duration::from_secs(180)))?.json()?)
    }

    /// Begin an upload, or find where an interrupted one got to.
    pub fn create(&self, hash: &str, size: u64) -> Result<Created, Trouble> {
        let meta = format!("hash {}", base64::engine::general_purpose::STANDARD.encode(hash));
        let r = self.go(
            self.http
                .post(self.url("/api/v1/uploads"))
                .timeout(Duration::from_secs(60))
                .header("Tus-Resumable", "1.0.0")
                .header("Upload-Length", size)
                .header("Upload-Metadata", meta),
        )?;
        if r.headers().contains_key("reliquary-held") {
            return Ok(Created::Held);
        }
        let loc = r.headers().get("location").and_then(|v| v.to_str().ok()).ok_or(Trouble::Offline)?.to_string();
        let r = self.go(self.http.head(self.url(&loc)).timeout(Duration::from_secs(60)).header("Tus-Resumable", "1.0.0"))?;
        let off = r.headers().get("upload-offset").and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok()).ok_or(Trouble::Offline)?;
        Ok(Created::At(loc, off))
    }

    /// Send one piece. Returns the new offset.
    pub fn patch(&self, loc: &str, f: &mut File, off: u64, len: u64) -> Result<u64, Trouble> {
        let mut buf = Vec::with_capacity(len as usize);
        f.seek(SeekFrom::Start(off)).and_then(|_| f.take(len).read_to_end(&mut buf)).map_err(|_| Trouble::Mismatch)?;
        if buf.len() as u64 != len {
            return Err(Trouble::Mismatch);
        }
        let r = self.go(
            self.http
                .patch(self.url(loc))
                // slow connections are fine as long as a piece gets through in ten minutes
                .timeout(Duration::from_secs(600))
                .header("Tus-Resumable", "1.0.0")
                .header("Upload-Offset", off)
                .header("Content-Type", "application/offset+octet-stream")
                .body(buf),
        )?;
        r.headers().get("upload-offset").and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok()).ok_or(Trouble::Offline)
    }

    /// Content, from a given place onwards.
    pub fn content(&self, hash: &str, from: u64) -> Result<Response, Trouble> {
        let mut b = self.http.get(self.url(&format!("/api/v1/content/{hash}")));
        if from > 0 {
            b = b.header("Range", format!("bytes={from}-"));
        }
        self.go(b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invitations_are_found_in_links_and_file_names() {
        let c = "0123456789abcdef0123456789abcdef";
        let want = Some(("https://a.example.org".to_string(), c.to_string()));
        for t in [
            format!("https://a.example.org/join/{c}"),
            format!("  Open this: https://a.example.org/join/{c}. Thanks"),
            format!("reliquary://join?link=https://a.example.org/join/{c}"),
            format!("C:\\Users\\Maria\\Downloads\\Reliquary ({c}@a.example.org).exe"),
            format!("Reliquary ({c}@a.example.org) (1).exe"),
        ] {
            assert_eq!(parse_invite(&t), want, "{t}");
        }
        assert_eq!(parse_invite(&format!("Reliquary ({c}@127.0.0.1=8460).AppImage")).unwrap().0, "http://127.0.0.1:8460");
        assert_eq!(parse_invite(&format!("Reliquary ({c}@h.org=8443).exe")).unwrap().0, "https://h.org:8443");
        for t in ["", "hello", "me@example.org", "https://a.example.org/join/short", "Reliquary-setup.exe", "ü@x"] {
            assert_eq!(parse_invite(t), None, "{t}");
        }
    }
}
