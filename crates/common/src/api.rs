//! The wire protocol. JSON over HTTPS with a bearer token per computer.
//! Uploads use the tus 1.0 core protocol under `/api/v1/uploads`.

use serde::{Deserialize, Serialize};

/// Most hashes one "do you hold these?" question may carry.
pub const MAX_HELD: usize = 5000;
/// Most files one batch of sightings may carry.
pub const MAX_SIGHTINGS: usize = 1000;
pub const MINE_PAGE: usize = 5000;

/// Who can see something. There are two levels and no more. Neither is
/// encrypted: the organiser can read both.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Family,
    Personal,
}

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Family => "family",
            Level::Personal => "personal",
        }
    }
    pub fn parse(s: &str) -> Level {
        // Anything unexpected falls to the more private level.
        if s == "family" { Level::Family } else { Level::Personal }
    }
}

#[derive(Serialize, Deserialize, Debug)]
pub struct Join {
    pub code: String,
    pub computer: String,
    pub os: String,
    pub version: String,
}

/// Whom an invitation is for, asked before it is used up.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Invited {
    pub person: String,
    pub organiser: String,
}

/// "Tell Mike something is wrong": what the person wrote, if anything, and
/// what the app knows about itself. Never the name of a file.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Help {
    pub words: String,
    pub report: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Joined {
    pub token: String,
    pub person: String,
    pub organiser: String,
    /// The organiser has to confirm this computer before it can do anything.
    pub waiting: bool,
    /// One line that says how to reach the organiser, or empty.
    #[serde(default)]
    pub contact: String,
}

#[derive(Serialize, Deserialize, Debug, Default, Clone)]
pub struct CheckIn {
    pub version: String,
    pub safe: u64,
    pub waiting: u64,
    pub failing: u64,
    pub held_back: u64,
    /// Seconds since an update first failed, if one is failing.
    pub update_failing_secs: Option<u64>,
    /// Seconds the oldest thing has been waiting for the person's yes, if
    /// anything is. An age, not a time: the two clocks are never compared.
    #[serde(default)]
    pub waiting_secs: Option<u64>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct CheckedIn {
    pub person: String,
    pub organiser: String,
    pub waiting: bool,
    pub archive_full: bool,
    pub rules: String,
    /// Changes whenever this person's list of kept things changes.
    pub mine_rev: String,
    pub requests: Vec<RequestState>,
    /// The folders whose pictures Claude, a service on the internet, looks over.
    #[serde(default)]
    pub claude: Vec<String>,
    /// One line that says how to reach the organiser, or empty.
    #[serde(default)]
    pub contact: String,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct HeldQuery {
    pub hashes: Vec<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Held {
    pub hash: String,
    /// "you", the name of a relative who shared it with the family, or nothing
    /// when the only people who have it kept it personal.
    pub by: Option<String>,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct HeldAnswer {
    pub held: Vec<Held>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Folder {
    pub id: String,
    pub name: String,
    /// Where it is on the computer, for putting things back.
    pub path: String,
    pub level: Level,
    #[serde(default)]
    pub stopped: bool,
    #[serde(default)]
    pub computer: String,
    /// Opaque to the server: the switches and what is held back, so that a new
    /// computer behaves like the old one. Held-back things travel as hashes
    /// only, never as names.
    #[serde(default)]
    pub settings: serde_json::Value,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Seen {
    pub path: String,
    pub hash: String,
    pub size: u64,
    /// Modified time, seconds since 1970.
    pub mtime: i64,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct Sightings {
    pub folder: String,
    pub items: Vec<Seen>,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct SightingsAnswer {
    /// Hashes now recorded and safely stored.
    pub safe: Vec<String>,
    /// Hashes the archive does not hold; they must be uploaded first.
    pub missing: Vec<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Accepted {
    pub folder: String,
    pub already: u64,
    pub added: u64,
    pub added_bytes: u64,
    pub held_back: u64,
    pub skipped: u64,
    pub automatic: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Mine {
    pub id: i64,
    pub folder: String,
    pub path: String,
    pub hash: String,
    pub size: u64,
    pub mtime: i64,
    pub seen_at: i64,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct MineAnswer {
    pub rev: String,
    pub items: Vec<Mine>,
    pub more: bool,
    pub folders: Vec<Folder>,
    /// Content taken out at this person's request. Clients hold these back so
    /// that the next scan does not quietly put them in again.
    pub removed: Vec<String>,
}

#[derive(Serialize, Deserialize, Debug)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NewRequest {
    /// Take these out of the archive (ids from [`Mine`]).
    Remove { ids: Vec<i64> },
    /// Make a folder shared with the family personal again.
    Personal { folder: String },
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct RequestState {
    pub id: i64,
    pub kind: String,
    pub state: String,
    pub reason: Option<String>,
    pub folder: Option<String>,
    pub ids: Vec<i64>,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct ApiError {
    pub error: String,
    pub code: String,
}

/// So many things can be asked to be removed in one request.
pub const MAX_REMOVE: usize = 200_000;

pub mod code {
    pub const DISCONNECTED: &str = "disconnected";
    pub const WAITING: &str = "waiting";
    pub const BAD_INVITE: &str = "bad_invite";
    pub const FULL: &str = "full";
    pub const MISMATCH: &str = "mismatch";
    pub const BAD: &str = "bad_request";
    pub const NOT_FOUND: &str = "not_found";
    pub const BUSY: &str = "busy";
}
