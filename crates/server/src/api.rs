//! What the computers talk to.

use crate::config::Config;
use crate::store::{Commit, Store};
use crate::{db, now, warnings};
use axum::body::Body;
use axum::extract::{DefaultBodyLimit, Path as UrlPath, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use futures_util::StreamExt;
use rand::RngCore;
use reliquary_common::alone::Alone;
use reliquary_common::api::*;
use reliquary_common::{hash_bytes, human_size, invite_words, is_hash, is_safe_rel, items};
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};

#[derive(Clone)]
pub struct App {
    pub data: PathBuf,
    pub cfg: Arc<Config>,
    pub store: Store,
    db: Arc<Mutex<Connection>>,
    /// Held while content moves into or out of the archive.
    pub commit_lock: Arc<Mutex<()>>,
    /// Uploads being received or filed right now.
    pub busy: Arc<Mutex<HashSet<String>>>,
    guesses: Arc<Mutex<Guesses>>,
}

/// Four words can be typed, and so can be guessed at. However many computers
/// try, together they get ten tries a second, which leaves a guesser about one
/// chance in a million during the whole life of an invitation.
struct Guesses {
    left: f64,
    at: std::time::Instant,
    wrong_today: (i64, u32),
    /// The day on which the organiser was last told about it.
    said: i64,
}
const TRIES: f64 = 10.0;
impl Default for Guesses {
    fn default() -> Self {
        Guesses { left: TRIES * 6.0, at: std::time::Instant::now(), wrong_today: (0, 0), said: 0 }
    }
}

impl App {
    pub fn open(data: PathBuf, cfg: Config) -> anyhow::Result<App> {
        let store = Store::open(&data)?;
        let c = db::open(&data)?;
        // an older one may have gone on for a while after the command was updated
        db::one_decision(&c)?;
        Ok(App { data, cfg: Arc::new(cfg), store, db: Arc::new(Mutex::new(c)), commit_lock: Default::default(), busy: Default::default(), guesses: Default::default() })
    }
    fn full(&self, extra: u64) -> bool {
        self.store.free_bytes().map(|f| f < extra.saturating_add(self.cfg.keep_free_gb * 1_000_000_000)).unwrap_or(true)
    }
}

pub struct Fail(StatusCode, &'static str, String);

impl IntoResponse for Fail {
    fn into_response(self) -> Response {
        (self.0, Json(ApiError { error: self.2, code: self.1.into() })).into_response()
    }
}
impl<E: Into<anyhow::Error>> From<E> for Fail {
    fn from(e: E) -> Self {
        eprintln!("request failed: {:#}", e.into());
        Fail(StatusCode::INTERNAL_SERVER_ERROR, "server", "The server had a problem.".into())
    }
}
fn bad(why: &str) -> Fail {
    Fail(StatusCode::BAD_REQUEST, code::BAD, why.into())
}
fn missing() -> Fail {
    Fail(StatusCode::NOT_FOUND, code::NOT_FOUND, "Not here.".into())
}
type R<T> = Result<T, Fail>;

pub struct Who {
    pub computer: i64,
    pub person: i64,
    pub name: String,
    pub waiting: bool,
}

/// An invitation: four ordinary words, to be read off a phone and typed.
pub fn four_words() -> String {
    use rand::seq::IndexedRandom;
    let all: Vec<&str> = include_str!("words.txt").lines().collect();
    let mut r = rand::rng();
    (0..4).map(|_| *all.choose(&mut r).expect("words")).collect::<Vec<_>>().join("-")
}

pub fn random_code(bytes: usize) -> String {
    let mut b = vec![0u8; bytes];
    rand::rng().fill_bytes(&mut b);
    hex::encode(b)
}

fn who(c: &Connection, h: &HeaderMap) -> R<Who> {
    let gone = || Fail(StatusCode::UNAUTHORIZED, code::DISCONNECTED, "This computer is not connected to the archive.".into());
    let token = h.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")).ok_or_else(gone)?;
    let row = c
        .query_row(
            "SELECT k.id,k.person,p.name,k.state FROM computers k JOIN persons p ON p.id=k.person WHERE token_hash=?1",
            [hash_bytes(token.as_bytes())],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?)),
        )
        .optional()?
        .ok_or_else(gone)?;
    if row.3 == "disconnected" {
        return Err(gone());
    }
    Ok(Who { computer: row.0, person: row.1, name: row.2, waiting: row.3 == "waiting" })
}

/// The same, but a computer the organiser has not confirmed gets nothing.
fn confirmed(c: &Connection, h: &HeaderMap) -> R<Who> {
    let w = who(c, h)?;
    if w.waiting {
        return Err(Fail(StatusCode::FORBIDDEN, code::WAITING, "Waiting for the organiser to confirm this computer.".into()));
    }
    Ok(w)
}

pub fn router(app: App) -> Router {
    Router::new()
        .route("/", get(front))
        .route("/join", get(typed))
        .route("/api/v1/invite/{code}", get(invited))
        .route("/api/v1/help", post(help))
        .route("/health", get(health))
        .route("/join/{code}", get(join_page))
        .route("/get/{code}/{platform}", get(download_app))
        .route("/api/v1/join", post(join))
        .route("/api/v1/checkin", post(checkin))
        .route("/api/v1/held", post(held))
        .route("/api/v1/folders/{id}", put(folder))
        .route("/api/v1/sightings", post(sightings))
        .route("/api/v1/reports", post(report))
        .route("/api/v1/mine", get(mine))
        .route("/api/v1/content/{hash}", get(content))
        .route("/api/v1/requests", post(request))
        .route("/api/v1/uploads", post(tus_create).options(tus_options))
        .route("/api/v1/uploads/{id}", axum::routing::patch(tus_patch).head(tus_head))
        .route("/update/{target}/{arch}/{version}", get(update))
        .route("/update/file/{name}", get(update_file))
        .layer(DefaultBodyLimit::max(64 * 1024 * 1024))
        .with_state(app)
}

pub async fn serve(app: App, listener: tokio::net::TcpListener) -> anyhow::Result<()> {
    tokio::spawn(crate::jobs::run(app.clone()));
    tokio::spawn(crate::claude::run(app.clone()));
    axum::serve(listener, router(app))
        .with_graceful_shutdown(async {
            let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).expect("signal");
            tokio::select! { _ = tokio::signal::ctrl_c() => {}, _ = term.recv() => {} }
        })
        .await?;
    Ok(())
}

// ---------------------------------------------------------------- joining

fn page(title: &str, body: &str) -> Html<String> {
    Html(format!(
        "<!doctype html><html lang=en><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'><meta name=robots content=noindex>
<title>{title}</title><style>{}</style><main><h1>{title}</h1>{body}</main></html>",
        include_str!("page.css")
    ))
}

fn front_page(note: &str) -> Html<String> {
    page(
        "The family archive",
        &format!(
            "<p>Were you invited? Type the four words from your invitation.</p>{note}
<form action=/join><input name=words aria-label='The four words' autocomplete=off autocapitalize=none spellcheck=false placeholder='four words' autofocus>
<button class=b>Continue</button></form><p><small>Capital letters don't matter.</small></p>"
        ),
    )
}
async fn front() -> Html<String> {
    front_page("")
}

#[derive(serde::Deserialize)]
struct Typed {
    #[serde(default)]
    words: String,
}
/// The words as typed on the front page.
async fn typed(State(app): State<App>, Query(q): Query<Typed>) -> R<Response> {
    let note = |t: &str| (StatusCode::OK, front_page(&format!("<p class=w role=alert>{t}</p>"))).into_response();
    let Some(code) = invite_words(&q.words) else {
        return Ok(note("An invitation is four words, with a space between them."));
    };
    let found = may_guess(&app).and_then(|_| invite(&app, &app.db.lock().unwrap(), &code));
    Ok(match found {
        Ok(Some(_)) => axum::response::Redirect::to(&format!("/join/{code}")).into_response(),
        Ok(None) => note(&format!("Those words don't fit an open invitation. Please check them. If they are right, the invitation has been used or is too old: ask {} for a new one.", esc(&app.cfg.organiser))),
        Err(_) => note("Too many tries just now. Please wait a minute and try again."),
    })
}

fn may_guess(app: &App) -> R<()> {
    let mut g = app.guesses.lock().unwrap();
    let t = std::time::Instant::now();
    g.left = (g.left + t.duration_since(g.at).as_secs_f64() * TRIES).min(TRIES * 6.0);
    g.at = t;
    if g.left < 1.0 {
        return Err(Fail(StatusCode::TOO_MANY_REQUESTS, code::BUSY, "Too many tries just now. Please wait a minute and try again.".into()));
    }
    g.left -= 1.0;
    Ok(())
}
/// Nobody mistypes this often. Say so, once a day. Not inside a transaction
/// that is given up afterwards: the word would be lost with it.
fn wrong_guess(app: &App, c: &Connection) -> anyhow::Result<()> {
    let mut g = app.guesses.lock().unwrap();
    let day = now() / 86400;
    if g.wrong_today.0 != day {
        g.wrong_today = (day, 0);
    }
    g.wrong_today.1 += 1;
    if g.wrong_today.1 >= 500 && g.said != day {
        db::news(c, "guessing", true, 86400, "Someone is guessing at invitations\n\n500 wrong ones were tried today. Four words cannot be guessed at the speed this server allows, so nothing is lost. If you would rather be sure, invite people only when they are ready to join.")?;
        g.said = day;
    }
    Ok(())
}

pub fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

/// How to reach the organiser, for the pages behind an invitation. Nothing
/// when the organiser has not said.
fn stuck(app: &App) -> String {
    if app.cfg.contact.is_empty() { String::new() } else { format!("<p><b>Stuck?</b> {}</p>", esc(&app.cfg.contact)) }
}

/// Whether these words were ever an invitation, used up and run out included.
/// Only then is the person told how to reach the organiser.
fn once_invited(c: &Connection, code: &str) -> R<bool> {
    Ok(match invite_words(code) {
        Some(w) => c.query_row("SELECT EXISTS(SELECT 1 FROM invites WHERE code_hash=?1)", [hash_bytes(w.as_bytes())], |r| r.get(0))?,
        None => false,
    })
}

/// Whom an unused invitation is for. Call `may_guess` first.
fn invite(app: &App, c: &Connection, code: &str) -> R<Option<(i64, String, i64)>> {
    let r = look_up(c, code)?;
    if r.is_none() {
        wrong_guess(app, c)?;
    }
    Ok(r)
}
fn look_up(c: &Connection, code: &str) -> R<Option<(i64, String, i64)>> {
    Ok(match invite_words(code) {
        Some(w) => c
            .query_row(
                "SELECT i.person,p.name,i.expires FROM invites i JOIN persons p ON p.id=i.person WHERE code_hash=?1 AND used IS NULL AND expires>?2",
                params![hash_bytes(w.as_bytes()), now()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?,
        None => None,
    })
}

async fn invited(State(app): State<App>, UrlPath(code): UrlPath<String>) -> R<Json<Invited>> {
    may_guess(&app)?;
    let Some((_, person, _)) = invite(&app, &app.db.lock().unwrap(), &code)? else {
        return Err(Fail(StatusCode::GONE, code::BAD_INVITE, "This invitation has been used or is too old.".into()));
    };
    Ok(Json(Invited { person, organiser: app.cfg.organiser.clone() }))
}

#[derive(serde::Deserialize)]
struct Pick {
    /// The browser the person says they have, from the links under the steps.
    b: Option<String>,
}

async fn join_page(State(app): State<App>, UrlPath(code): UrlPath<String>, Query(q): Query<Pick>, h: HeaderMap) -> R<Response> {
    may_guess(&app)?;
    // The steps depend on the browser, so no cache may hand one browser's page to another.
    let fresh = [(header::CACHE_CONTROL, "no-store"), (header::VARY, "User-Agent")];
    let (found, once) = {
        let c = app.db.lock().unwrap();
        let found = invite(&app, &c, &code)?;
        let once = found.is_none() && once_invited(&c, &code)?;
        (found, once)
    };
    let org = esc(&app.cfg.organiser);
    let contact = esc(&app.cfg.contact);
    let Some((_, name, until)) = found else {
        let reach = if once && !contact.is_empty() { format!(" {contact}") } else { String::new() };
        return Ok((
            StatusCode::GONE,
            fresh,
            page("This invitation cannot be used", &format!("<p>It has already been used, or it is too old. Nothing is wrong with your computer. Ask {org} for a new one.{reach}</p>")),
        )
            .into_response());
    };
    let code = invite_words(&code).unwrap_or_default();
    let ua = h.get(header::USER_AGENT).and_then(|v| v.to_str().ok()).unwrap_or("").to_lowercase();
    let phone = ua.contains("android") || ua.contains("iphone") || ua.contains("ipad");
    let elsewhere = phone || warnings::other_device(&ua);
    let linux = ua.contains("linux") && !elsewhere;
    let name = esc(&name);
    let get = |k: &str| format!("/get/{code}/{k}");
    let stuck = stuck(&app);
    let body = if elsewhere {
        let day = chrono::DateTime::from_timestamp(until, 0).map(|d| d.format("%-d %B").to_string()).unwrap_or_default();
        let first = if phone { "This part is done on a computer, not on a phone." } else { "This part is done on a Windows or Linux computer, not on this device." };
        format!(
            "<p>{first}</p><ol><li><p>On your computer, open the internet (Edge, Chrome or Firefox).</p><li><p>At the very top, type<br><b class=k>{}</b></p><li><p>Then type your four words:<br><b class=k>{}</b></p></ol>{stuck}<p><small>The words work once, until {day}.</small></p>",
            esc(app.cfg.url.split_once("://").map_or(app.cfg.url.as_str(), |x| x.1)),
            code.replace('-', " ")
        )
    } else {
        let (list, looks) = if linux {
            (
                format!(
                    "<ol><li><a class=b href='{}'>Get the app for Linux</a><li><p>Open your Downloads. Right-click the file, choose <b>Properties</b>, and allow it to run as a program.</p><div class='pic dl'><span>Executable as program</span><span class=on></span></div><li><p>Open the file.</p></ol>",
                    get("linux")
                ),
                "",
            )
        } else {
            let b = warnings::browser(&ua, q.b.as_deref());
            (
                format!("<ol data-b={}>{}</ol>", b.name(), warnings::windows_steps(b, &get("windows"), &org, &contact)),
                "\n<p><small>Looks different on your screen? Steps for <a class=p href='?b=edge'>Edge</a> · <a class=p href='?b=chrome'>Chrome</a> · <a class=p href='?b=firefox'>Firefox</a> · <a class=p href='?b=other'>another browser</a>.</small></p>",
            )
        };
        let (other, other_name) = if linux { ("windows", "Windows") } else { ("linux", "Linux") };
        format!(
            "<p>This puts a small app on your computer. It keeps the family's photos, videos and papers safe at {org}'s house.</p>{list}{stuck}<p>The app starts by itself and already knows who you are.</p>{looks}
<p><small>Different computer? <a class=p href='{}'>Get it for {other_name}</a>.<br>Already have the app? <a class=p href='reliquary://join?link={}/join/{code}'>Open it with this invitation</a>.</small></p>",
            get(other), esc(&app.cfg.url)
        )
    };
    Ok((fresh, page(&format!("Hello, {name}."), &body)).into_response())
}

/// A relative asks for help. It reaches the organiser as an email at once.
async fn help(State(app): State<App>, h: HeaderMap, Json(q): Json<Help>) -> R<StatusCode> {
    let c = app.db.lock().unwrap();
    let w = who(&c, &h)?;
    let recent: i64 = c.query_row("SELECT COUNT(*) FROM news WHERE key LIKE ?1 AND created>?2", params![format!("help-{}-%", w.computer), now() - 86400], |r| r.get(0))?;
    if recent >= 10 {
        return Err(Fail(StatusCode::TOO_MANY_REQUESTS, code::BUSY, "That has been passed on already.".into()));
    }
    let cut = |t: &str, n: usize| t.chars().filter(|c| *c == '\n' || !c.is_control()).take(n).collect::<String>();
    let words = cut(&q.words, 4000);
    let computer: String = c.query_row("SELECT name FROM computers WHERE id=?1", [w.computer], |r| r.get(0))?;
    db::news(&c, &format!("help-{}-{}", w.computer, now()), true, 0, &format!(
        "{} says something is wrong\n\n{}\n\nOn the computer \"{computer}\". What the app says about itself:\n\n{}\n",
        w.name, if words.trim().is_empty() { "They wrote nothing." } else { words.trim() }, cut(&q.report, 20_000)
    ))?;
    Ok(StatusCode::NO_CONTENT)
}

/// The installer, under a file name that carries the invitation. The app reads
/// it from there on first start, so nobody types or pastes anything.
async fn download_app(State(app): State<App>, UrlPath((code, platform)): UrlPath<(String, String)>) -> R<Response> {
    may_guess(&app)?;
    if invite(&app, &app.db.lock().unwrap(), &code)?.is_none() {
        return Err(missing());
    }
    let code = invite_words(&code).unwrap_or_default();
    let (file, ext) = match platform.as_str() {
        "windows" => ("Reliquary-setup.exe", "exe"),
        "linux" => ("Reliquary.AppImage", "AppImage"),
        _ => return Err(missing()),
    };
    let path = app.data.join("app").join(file);
    if !path.exists() {
        return Ok((StatusCode::NOT_FOUND, page("Not ready yet", &format!("<p>The app for this kind of computer has not been put on the server yet. Please tell {}.</p>{}", esc(&app.cfg.organiser), stuck(&app)))).into_response());
    }
    let host = app.cfg.url.split_once("://").map(|x| x.1).unwrap_or(&app.cfg.url);
    // ':' cannot be in a Windows file name; '=' stands in for it before a port
    let name = format!("Family archive setup ({code} at {}).{ext}", host.replace(':', "="));
    let f = tokio::fs::File::open(&path).await?;
    let len = f.metadata().await?.len();
    Ok((
        [
            (header::CONTENT_TYPE, "application/octet-stream".to_string()),
            (header::CONTENT_LENGTH, len.to_string()),
            (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{name}\"")),
        ],
        Body::from_stream(tokio_util::io::ReaderStream::new(f)),
    )
        .into_response())
}

async fn join(State(app): State<App>, Json(j): Json<Join>) -> R<Json<Joined>> {
    may_guess(&app)?;
    let mut c = app.db.lock().unwrap();
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let Some((person, name, _)) = look_up(&tx, &j.code)? else {
        drop(tx);
        wrong_guess(&app, &c)?;
        return Err(Fail(StatusCode::GONE, code::BAD_INVITE, "This invitation has been used or is too old.".into()));
    };
    let t = now();
    tx.execute("UPDATE invites SET used=?2 WHERE code_hash=?1", params![hash_bytes(invite_words(&j.code).unwrap_or_default().as_bytes()), t])?;
    // A person who already has things here: whoever opened this could otherwise
    // fetch them, so the organiser looks first.
    let known: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM computers WHERE person=?1)", [person], |r| r.get(0))?;
    let mut computer = j.computer.trim().chars().filter(|c| !c.is_control()).take(60).collect::<String>();
    if computer.is_empty() {
        computer = "Computer".into();
    }
    let base = computer.clone();
    let mut n = 2;
    while tx.query_row("SELECT EXISTS(SELECT 1 FROM computers WHERE person=?1 AND name=?2 COLLATE NOCASE)", params![person, computer], |r| r.get(0))? {
        computer = format!("{base} {n}");
        n += 1;
    }
    let token = random_code(32);
    tx.execute(
        "INSERT INTO computers(person,name,os,token_hash,state,created,last_seen,version) VALUES(?1,?2,?3,?4,?5,?6,?6,?7)",
        params![person, computer, j.os, hash_bytes(token.as_bytes()), if known { "waiting" } else { "active" }, t, j.version],
    )?;
    let id = tx.last_insert_rowid();
    if known {
        tx.execute("INSERT INTO requests(kind,person,computer,created) VALUES('new_computer',?1,?2,?3)", params![person, id, t])?;
        let req = tx.last_insert_rowid();
        db::news(&tx, &format!("req-{req}"), true, 0, &format!(
            "{name} has a new computer to confirm\n\nA computer called \"{computer}\" ({}) has used {name}'s invitation on {}. It can see and fetch nothing until you confirm it.\n\nAsk {name} in person or by phone whether it is theirs, then on the server:\n\n    reliquary yes {req}      it is theirs\n    reliquary no {req}       it is not; the computer is shut out\n",
            j.os, crate::when(t)))?;
    }
    tx.commit()?;
    Ok(Json(Joined { token, person: name, organiser: app.cfg.organiser.clone(), waiting: known, contact: app.cfg.contact.clone() }))
}

// ---------------------------------------------------------------- everyday

fn mine_rev(c: &Connection, person: i64) -> rusqlite::Result<String> {
    c.query_row(
        "SELECT (SELECT COALESCE(MAX(id),0) FROM sightings WHERE person=?1) || '-' || removals FROM persons WHERE id=?1",
        [person],
        |r| r.get(0),
    )
}

/// For whatever watches the organiser's services. Anyone can ask, so it does
/// not say what is wrong.
async fn health(State(app): State<App>) -> R<Response> {
    let mut ok = crate::jobs::troubles(&app.db.lock().unwrap())?.is_empty();
    // without mail settings nothing else would tell the organiser of these
    ok &= crate::mail::unsent(&app.data)?.iter().all(|(_, subject)| crate::jobs::is_summary(subject));
    Ok(if ok { "ok".into_response() } else { (StatusCode::SERVICE_UNAVAILABLE, "needs attention: run \"reliquary status\" on the server").into_response() })
}

async fn checkin(State(app): State<App>, h: HeaderMap, Json(s): Json<CheckIn>) -> R<Json<CheckedIn>> {
    let full = app.full(0);
    let c = app.db.lock().unwrap();
    let w = who(&c, &h)?;
    c.execute(
        "UPDATE computers SET last_seen=?2, version=?3, status=?4 WHERE id=?1",
        params![w.computer, now(), s.version, serde_json::to_string(&s)?],
    )?;
    c.execute("INSERT OR IGNORE INTO contacts VALUES(?1,?2)", params![w.computer, now() / 86400])?;
    let requests = if w.waiting {
        vec![]
    } else {
        c.prepare("SELECT id,kind,state,reason,folder,ids FROM requests WHERE person=?1 AND kind<>'new_computer' ORDER BY id DESC LIMIT 200")?
            .query_map([w.person], |r| {
                Ok(RequestState {
                    id: r.get(0)?,
                    kind: r.get(1)?,
                    state: r.get(2)?,
                    reason: r.get(3)?,
                    folder: r.get(4)?,
                    ids: serde_json::from_str(&r.get::<_, String>(5)?).unwrap_or_default(),
                })
            })?
            .collect::<Result<_, _>>()?
    };
    let claude = c.prepare("SELECT id FROM folders WHERE person=?1 AND automatic=1 AND level='family'")?.query_map([w.person], |r| r.get(0))?.collect::<Result<_, _>>()?;
    Ok(Json(CheckedIn {
        claude,
        mine_rev: mine_rev(&c, w.person)?,
        person: w.name,
        organiser: app.cfg.organiser.clone(),
        waiting: w.waiting,
        archive_full: full,
        rules: crate::admin::rules_text(&app.data)?,
        requests,
        contact: app.cfg.contact.clone(),
    }))
}

async fn held(State(app): State<App>, h: HeaderMap, Json(q): Json<HeldQuery>) -> R<Json<HeldAnswer>> {
    if q.hashes.len() > MAX_HELD || !q.hashes.iter().all(|x| is_hash(x)) {
        return Err(bad("Too many hashes, or not hashes."));
    }
    let c = app.db.lock().unwrap();
    let w = confirmed(&c, &h)?;
    let mut have = c.prepare_cached("SELECT state FROM blobs WHERE hash=?1")?;
    let mut mine = c.prepare_cached("SELECT 1 FROM sightings WHERE hash=?1 AND person=?2 AND removed IS NULL LIMIT 1")?;
    let mut theirs = c.prepare_cached(
        "SELECT p.name FROM sightings s JOIN persons p ON p.id=s.person WHERE s.hash=?1 AND s.level='family' AND s.shown=1 AND s.removed IS NULL ORDER BY s.id LIMIT 1",
    )?;
    let mut out = vec![];
    for x in q.hashes {
        match have.query_row([&x], |r| r.get::<_, String>(0)).optional()?.as_deref() {
            Some("ok") => {
                let by = if mine.exists(params![x, w.person])? {
                    Some("you".to_string())
                } else {
                    theirs.query_row([&x], |r| r.get(0)).optional()?
                };
                out.push(Held { hash: x, by });
            }
            _ => {
                if mine.exists(params![x, w.person])? {
                    db::news(&c, "asked-again", false, 86400, "Some files that were safe are no longer on the server, and a computer is being asked for them again. Check the disks. Details: reliquary verify --list")?;
                }
            }
        }
    }
    Ok(Json(HeldAnswer { held: out }))
}

fn own_folder(c: &Connection, id: &str, person: i64) -> R<Option<Level>> {
    let row: Option<(i64, String)> =
        c.query_row("SELECT person,level FROM folders WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
    match row {
        Some((p, l)) if p == person => Ok(Some(Level::parse(&l))),
        Some(_) => Err(missing()),
        None => Ok(None),
    }
}

/// Create a watched folder or change it. A folder can be opened to the family
/// this way, but never closed again: that is a request.
async fn folder(State(app): State<App>, h: HeaderMap, UrlPath(id): UrlPath<String>, Json(f): Json<Folder>) -> R<StatusCode> {
    if f.id != id || id.len() > 64 || f.name.is_empty() || f.name.len() > 300 || f.path.len() > 4096 {
        return Err(bad("That folder is not described properly."));
    }
    let settings = serde_json::to_string(&f.settings)?;
    if settings.len() > 32 * 1024 * 1024 {
        return Err(bad("Too much."));
    }
    let mut c = app.db.lock().unwrap();
    let w = confirmed(&c, &h)?;
    let tx = c.transaction()?;
    let before = alone(&tx, &id)?;
    match own_folder(&tx, &id, w.person)? {
        None => {
            tx.execute(
                "INSERT INTO folders(id,person,computer,name,path,level,stopped,settings,created) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
                params![id, w.person, w.computer, f.name, f.path, f.level.as_str(), f.stopped, settings, now()],
            )?;
        }
        Some(old) => {
            let level = if f.level == Level::Family { Level::Family } else { old };
            tx.execute(
                "UPDATE folders SET computer=?2,name=?3,path=?4,level=?5,stopped=?6,settings=?7 WHERE id=?1",
                params![id, w.computer, f.name, f.path, level.as_str(), f.stopped, settings],
            )?;
            if level != old {
                tx.execute("UPDATE sightings SET level=?2 WHERE folder=?1", params![id, level.as_str()])?;
            }
        }
    }
    // also for what came before they chose so
    let wish = Alone::read(&f.settings["alone"]);
    if wish != before {
        let all: Vec<(i64, String, String)> =
            tx.prepare("SELECT id,path,hash FROM sightings WHERE folder=?1")?.query_map([&id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?;
        let mut up = tx.prepare("UPDATE sightings SET alone=?2 WHERE id=?1 AND alone<>?2")?;
        for (i, path, hash) in all {
            up.execute(params![i, wish.covers(&path, &hash)])?;
        }
    }
    tx.commit()?;
    Ok(StatusCode::NO_CONTENT)
}

/// What the owner of a folder wants looked over by the organiser alone.
fn alone(c: &Connection, folder: &str) -> R<Alone> {
    let v: Option<String> = c.query_row("SELECT json_extract(settings,'$.alone') FROM folders WHERE id=?1", [folder], |r| r.get(0)).optional()?.flatten();
    Ok(v.and_then(|v| serde_json::from_str(&v).ok()).map(|v| Alone::read(&v)).unwrap_or_default())
}

async fn sightings(State(app): State<App>, h: HeaderMap, Json(q): Json<Sightings>) -> R<Json<SightingsAnswer>> {
    if q.items.len() > MAX_SIGHTINGS || !q.items.iter().all(|i| is_hash(&i.hash) && is_safe_rel(&i.path)) {
        return Err(bad("That list is not right."));
    }
    let mut c = app.db.lock().unwrap();
    let w = confirmed(&c, &h)?;
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let level = own_folder(&tx, &q.folder, w.person)?.ok_or_else(missing)?;
    let t = now();
    let wish = alone(&tx, &q.folder)?;
    // A file that was only moved or renamed keeps what was decided about it,
    // and by whom. What the organiser kept stays so wherever it turns up again,
    // also when it had been removed.
    let [shown, decided] = ["shown", "decided"]
        .map(|x| format!("(SELECT {x} FROM sightings WHERE hash=?5 AND person=?1 AND (shown=0 OR folder=?3 AND shown=1) ORDER BY shown,decided=0 LIMIT 1)"));
    let (mut safe, mut gone) = (vec![], vec![]);
    for i in q.items {
        let size: Option<i64> = tx.query_row("SELECT size FROM blobs WHERE hash=?1 AND state='ok'", [&i.hash], |r| r.get(0)).optional()?;
        let Some(size) = size else {
            gone.push(i.hash);
            continue;
        };
        tx.execute(
            &format!("INSERT INTO sightings(person,computer,folder,path,hash,size,mtime,seen_at,level,alone,shown,decided) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,{shown},{decided})
             ON CONFLICT(computer,folder,path,hash) DO UPDATE SET removed=NULL, mtime=?7, seen_at=?8, level=?9, alone=?10"),
            params![w.person, w.computer, q.folder, i.path, i.hash, size, i.mtime, t, level.as_str(), wish.covers(&i.path, &i.hash)],
        )?;
        safe.push(i.hash);
    }
    tx.commit()?;
    Ok(Json(SightingsAnswer { safe, missing: gone }))
}

async fn report(State(app): State<App>, h: HeaderMap, Json(a): Json<Accepted>) -> R<StatusCode> {
    let c = app.db.lock().unwrap();
    let w = confirmed(&c, &h)?;
    own_folder(&c, &a.folder, w.person)?.ok_or_else(missing)?;
    c.execute(
        "INSERT INTO reports(person,computer,folder,at,body) VALUES(?1,?2,?3,?4,?5)",
        params![w.person, w.computer, a.folder, now(), serde_json::to_string(&a)?],
    )?;
    Ok(StatusCode::NO_CONTENT)
}

// ---------------------------------------------------------------- getting back

#[derive(serde::Deserialize)]
struct After {
    #[serde(default)]
    after: i64,
}

async fn mine(State(app): State<App>, h: HeaderMap, Query(q): Query<After>) -> R<Json<MineAnswer>> {
    let c = app.db.lock().unwrap();
    let w = confirmed(&c, &h)?;
    let mut items: Vec<Mine> = c
        .prepare_cached("SELECT id,folder,path,hash,size,mtime,seen_at FROM sightings WHERE person=?1 AND id>?2 AND removed IS NULL ORDER BY id LIMIT ?3")?
        .query_map(params![w.person, q.after, MINE_PAGE as i64 + 1], |r| {
            Ok(Mine { id: r.get(0)?, folder: r.get(1)?, path: r.get(2)?, hash: r.get(3)?, size: r.get::<_, i64>(4)? as u64, mtime: r.get(5)?, seen_at: r.get(6)? })
        })?
        .collect::<Result<_, _>>()?;
    let more = items.len() > MINE_PAGE;
    items.truncate(MINE_PAGE);
    let folders = c
        .prepare_cached("SELECT f.id,f.name,f.path,f.level,f.stopped,k.name,f.settings FROM folders f JOIN computers k ON k.id=f.computer WHERE f.person=?1 ORDER BY f.created")?
        .query_map([w.person], |r| {
            Ok(Folder {
                id: r.get(0)?,
                name: r.get(1)?,
                path: r.get(2)?,
                level: Level::parse(&r.get::<_, String>(3)?),
                stopped: r.get(4)?,
                computer: r.get(5)?,
                settings: serde_json::from_str(&r.get::<_, String>(6)?).unwrap_or_default(),
            })
        })?
        .collect::<Result<_, _>>()?;
    let removed = c
        .prepare_cached(
            "SELECT DISTINCT hash FROM sightings s WHERE person=?1 AND removed IS NOT NULL
             AND NOT EXISTS(SELECT 1 FROM sightings t WHERE t.person=?1 AND t.hash=s.hash AND t.removed IS NULL)",
        )?
        .query_map([w.person], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    Ok(Json(MineAnswer { rev: mine_rev(&c, w.person)?, items, more, folders, removed }))
}

async fn content(State(app): State<App>, h: HeaderMap, UrlPath(hash): UrlPath<String>) -> R<Response> {
    if !is_hash(&hash) {
        return Err(missing());
    }
    {
        let c = app.db.lock().unwrap();
        let w = confirmed(&c, &h)?;
        let own: bool = c.query_row(
            "SELECT EXISTS(SELECT 1 FROM sightings WHERE hash=?1 AND person=?2 AND removed IS NULL)",
            params![hash, w.person],
            |r| r.get(0),
        )?;
        if !own {
            return Err(missing());
        }
    }
    let Ok(mut f) = tokio::fs::File::open(app.store.blob(&hash)).await else {
        return Err(missing());
    };
    let len = f.metadata().await?.len();
    let start = h
        .get(header::RANGE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("bytes="))
        .and_then(|v| v.split('-').next())
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(0);
    if start > len {
        return Err(Fail(StatusCode::RANGE_NOT_SATISFIABLE, code::BAD, "Past the end.".into()));
    }
    f.seek(std::io::SeekFrom::Start(start)).await?;
    let status = if start > 0 { StatusCode::PARTIAL_CONTENT } else { StatusCode::OK };
    Ok((
        status,
        [
            (header::CONTENT_TYPE, "application/octet-stream".to_string()),
            (header::CONTENT_LENGTH, (len - start).to_string()),
            (header::CONTENT_RANGE, format!("bytes {start}-{}/{len}", len.saturating_sub(1))),
        ],
        Body::from_stream(tokio_util::io::ReaderStream::with_capacity(f.take(len - start), 256 * 1024)),
    )
        .into_response())
}

async fn request(State(app): State<App>, h: HeaderMap, Json(q): Json<NewRequest>) -> R<Json<RequestState>> {
    let mut c = app.db.lock().unwrap();
    let w = confirmed(&c, &h)?;
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let t = now();
    let (kind, folder, ids, text) = match q {
        NewRequest::Remove { ids } => {
            if ids.is_empty() || ids.len() > MAX_REMOVE {
                return Err(bad("Nothing to remove."));
            }
            let mut size = 0i64;
            for i in &ids {
                size += tx
                    .query_row("SELECT size FROM sightings WHERE id=?1 AND person=?2", params![i, w.person], |r| r.get::<_, i64>(0))
                    .optional()?
                    .ok_or_else(missing)?;
            }
            let text = format!("{} asks for {} ({}) to be removed", w.name, items(ids.len() as u64), human_size(size as u64));
            ("remove", None, ids, text)
        }
        NewRequest::Personal { folder } => {
            own_folder(&tx, &folder, w.person)?.ok_or_else(missing)?;
            let name: String = tx.query_row("SELECT name FROM folders WHERE id=?1", [&folder], |r| r.get(0))?;
            let text = format!("{} asks for the folder \"{name}\" to be made personal again", w.name);
            ("personal", Some(folder), vec![], text)
        }
    };
    let ids_json = serde_json::to_string(&ids)?;
    // asking twice is the same request
    let open: Option<i64> = tx
        .query_row(
            "SELECT id FROM requests WHERE person=?1 AND kind=?2 AND folder IS ?3 AND ids=?4 AND state='open'",
            params![w.person, kind, folder, ids_json],
            |r| r.get(0),
        )
        .optional()?;
    let id = match open {
        Some(id) => id,
        None => {
            tx.execute(
                "INSERT INTO requests(kind,person,computer,folder,ids,created) VALUES(?1,?2,?3,?4,?5,?6)",
                params![kind, w.person, w.computer, folder, ids_json, t],
            )?;
            let id = tx.last_insert_rowid();
            db::news(&tx, &format!("req-{id}"), false, 0, &format!("{text}. Decide with: reliquary yes {id}   or   reliquary no {id} \"reason\""))?;
            id
        }
    };
    tx.commit()?;
    Ok(Json(RequestState { id, kind: kind.into(), state: "open".into(), reason: None, folder, ids }))
}

// ---------------------------------------------------------------- uploads (tus 1.0 core + creation)

const TUS: (&str, &str) = ("tus-resumable", "1.0.0");

async fn tus_options() -> impl IntoResponse {
    (StatusCode::NO_CONTENT, [TUS, ("tus-version", "1.0.0"), ("tus-extension", "creation,expiration")])
}

fn hdr<'a>(h: &'a HeaderMap, k: &str) -> Option<&'a str> {
    h.get(k).and_then(|v| v.to_str().ok())
}

/// `Upload-Metadata: hash <base64 of the hash>`
fn meta_hash(h: &HeaderMap) -> Option<String> {
    let m = hdr(h, "upload-metadata")?;
    let v = m.split(',').find_map(|p| p.trim().strip_prefix("hash "))?;
    let b = b64(v.trim())?;
    String::from_utf8(b).ok().filter(|s| is_hash(s))
}

fn b64(s: &str) -> Option<Vec<u8>> {
    let mut out = vec![];
    let (mut acc, mut bits) = (0u32, 0);
    for c in s.trim_end_matches('=').bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        acc = (acc << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

async fn tus_create(State(app): State<App>, h: HeaderMap) -> R<Response> {
    let size: u64 = hdr(&h, "upload-length").and_then(|v| v.parse().ok()).ok_or_else(|| bad("Upload-Length is missing."))?;
    let hash = meta_hash(&h).ok_or_else(|| bad("The hash is missing."))?;
    let w = confirmed(&app.db.lock().unwrap(), &h)?;
    if app.store.held(&app.db.lock().unwrap(), &hash)? {
        return Ok((StatusCode::OK, [TUS, ("reliquary-held", "1")]).into_response());
    }
    if app.full(size) {
        crate::jobs::check_space(&app, &app.db.lock().unwrap())?;
        return Err(Fail(StatusCode::INSUFFICIENT_STORAGE, code::FULL, "The archive is full.".into()));
    }
    // the same computer sending the same content again carries on where it was
    let old: Option<String> = app
        .db
        .lock()
        .unwrap()
        .query_row("SELECT id FROM uploads WHERE computer=?1 AND hash=?2 AND size=?3", params![w.computer, hash, size as i64], |r| r.get(0))
        .optional()?;
    let id = match old {
        Some(id) if app.store.upload(&id).exists() => id,
        _ => {
            let id = random_code(16);
            tokio::fs::File::create_new(app.store.upload(&id)).await?;
            app.db.lock().unwrap().execute(
                "INSERT INTO uploads(id,computer,hash,size,created) VALUES(?1,?2,?3,?4,?5)",
                params![id, w.computer, hash, size as i64, now()],
            )?;
            id
        }
    };
    Ok((StatusCode::CREATED, [TUS], [(header::LOCATION, format!("/api/v1/uploads/{id}"))]).into_response())
}

fn upload_row(app: &App, h: &HeaderMap, id: &str) -> R<(String, u64)> {
    let c = app.db.lock().unwrap();
    let w = confirmed(&c, h)?;
    c.query_row("SELECT hash,size FROM uploads WHERE id=?1 AND computer=?2", params![id, w.computer], |r| {
        Ok((r.get(0)?, r.get::<_, i64>(1)? as u64))
    })
    .optional()?
    .ok_or_else(missing)
}

async fn tus_head(State(app): State<App>, h: HeaderMap, UrlPath(id): UrlPath<String>) -> R<Response> {
    let (_, size) = upload_row(&app, &h, &id)?;
    let off = tokio::fs::metadata(app.store.upload(&id)).await.map_err(|_| missing())?.len();
    Ok((
        StatusCode::OK,
        [TUS],
        [
            (header::HeaderName::from_static("upload-offset"), off.to_string()),
            (header::HeaderName::from_static("upload-length"), size.to_string()),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
    )
        .into_response())
}

struct Busy(Arc<Mutex<HashSet<String>>>, String);
impl Drop for Busy {
    fn drop(&mut self) {
        self.0.lock().unwrap().remove(&self.1);
    }
}

async fn tus_patch(State(app): State<App>, h: HeaderMap, UrlPath(id): UrlPath<String>, body: Body) -> R<Response> {
    if hdr(&h, "content-type") != Some("application/offset+octet-stream") {
        return Err(Fail(StatusCode::UNSUPPORTED_MEDIA_TYPE, code::BAD, "Wrong content type.".into()));
    }
    let offset: u64 = hdr(&h, "upload-offset").and_then(|v| v.parse().ok()).ok_or_else(|| bad("Upload-Offset is missing."))?;
    let (hash, size) = upload_row(&app, &h, &id)?;
    if !app.busy.lock().unwrap().insert(id.clone()) {
        return Err(Fail(StatusCode::LOCKED, code::BAD, "Already receiving this.".into()));
    }
    let busy = Busy(app.busy.clone(), id.clone());
    let mut f = tokio::fs::OpenOptions::new().append(true).open(app.store.upload(&id)).await.map_err(|_| missing())?;
    let mut at = f.metadata().await?.len();
    if at != offset {
        return Err(Fail(StatusCode::CONFLICT, code::BAD, format!("The offset is {at}.")));
    }
    let mut s = body.into_data_stream();
    while let Some(chunk) = s.next().await {
        // a dropped connection keeps what arrived; the client asks how far it got
        let Ok(chunk) = chunk else { break };
        if at + chunk.len() as u64 > size {
            return Err(bad("More than was promised."));
        }
        f.write_all(&chunk).await?;
        at += chunk.len() as u64;
    }
    f.flush().await?;
    drop(f);
    if at == size {
        let (a, i) = (app.clone(), id.clone());
        let done = tokio::task::spawn_blocking(move || -> anyhow::Result<Commit> {
            let _busy = busy; // filing goes on even if the line drops
            let c = db::open(&a.data)?;
            let _g = a.commit_lock.lock().unwrap();
            a.store.commit(&c, &i, &hash, size)
        })
        .await??;
        if done == Commit::Mismatch {
            return Err(Fail(StatusCode::from_u16(460).unwrap(), code::MISMATCH, "What arrived is not what was promised.".into()));
        }
    }
    Ok((StatusCode::NO_CONTENT, [TUS], [("upload-offset", at.to_string())]).into_response())
}

// ---------------------------------------------------------------- app updates

/// Tauri's updater asks here. `app/latest.json` is written by the release
/// script; the signature in it is checked by the app against a key it was
/// built with, so this server cannot pass off anything else as an update.
async fn update(State(app): State<App>, UrlPath((target, arch, version)): UrlPath<(String, String, String)>) -> R<Response> {
    let Ok(text) = std::fs::read_to_string(app.data.join("app/latest.json")) else {
        return Ok(StatusCode::NO_CONTENT.into_response());
    };
    let v: serde_json::Value = serde_json::from_str(&text)?;
    let latest = v["version"].as_str().unwrap_or("0");
    let p = &v["platforms"][format!("{target}-{arch}")];
    let (Some(file), Some(sig)) = (p["file"].as_str(), p["signature"].as_str()) else {
        return Ok(StatusCode::NO_CONTENT.into_response());
    };
    if !newer(latest, &version) {
        return Ok(StatusCode::NO_CONTENT.into_response());
    }
    Ok(Json(serde_json::json!({ "version": latest, "url": format!("{}/update/file/{file}", app.cfg.url), "signature": sig, "notes": "" })).into_response())
}

fn newer(a: &str, b: &str) -> bool {
    let p = |s: &str| s.split(['.', '-', '+']).take(3).map(|x| x.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    p(a) > p(b)
}

async fn update_file(State(app): State<App>, UrlPath(name): UrlPath<String>) -> R<Response> {
    if !is_safe_rel(&name) || name.contains('/') || name.starts_with('.') {
        return Err(missing());
    }
    let f = tokio::fs::File::open(app.data.join("app").join(&name)).await.map_err(|_| missing())?;
    let len = f.metadata().await?.len();
    Ok(([(header::CONTENT_LENGTH, len.to_string())], Body::from_stream(tokio_util::io::ReaderStream::new(f))).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The word about somebody guessing must not be lost with the attempt that
    /// brings it about.
    #[test]
    fn guessing_by_joining_is_reported() {
        let d = tempfile::tempdir().unwrap();
        crate::admin::init(d.path(), "http://127.0.0.1:1", "Mike").unwrap();
        let app = App::open(d.path().into(), Config::load(d.path()).unwrap()).unwrap();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let count = || app.db.lock().unwrap().query_row("SELECT COUNT(*) FROM news WHERE key='guessing' AND urgent=1", [], |r| r.get::<_, i64>(0)).unwrap();
        app.guesses.lock().unwrap().wrong_today = (now() / 86400, 498);
        for want in [0, 1, 1] {
            let j = Join { code: "river-apple-seven-moon".into(), computer: "x".into(), os: "x".into(), version: "x".into() };
            assert!(rt.block_on(join(State(app.clone()), Json(j))).is_err());
            assert_eq!(count(), want);
        }
    }
    #[test]
    fn base64_and_versions() {
        assert_eq!(b64("aGVsbG8=").unwrap(), b"hello");
        assert_eq!(b64("aGk").unwrap(), b"hi");
        assert!(b64("a b").is_none());
        assert!(newer("0.2.0", "0.1.9") && newer("1.0.0", "0.9.9") && !newer("0.1.0", "0.1.0") && !newer("0.1.0", "0.2.0"));
    }
}
