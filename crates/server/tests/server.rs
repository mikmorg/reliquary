//! The server as the computers and the organiser meet it, over real HTTP.

use reliquary_common::api::*;
use reliquary_common::hash_bytes;
use reliquary_server::{admin, api::App, config::Config, db, jobs, review};
use reqwest::blocking::{Client, Response};
use serde_json::{Value, json};
use std::path::PathBuf;

struct T {
    _d: tempfile::TempDir,
    data: PathBuf,
    url: String,
    app: App,
    http: Client,
    _rt: tokio::runtime::Runtime,
}

fn start() -> T {
    start_with("")
}

/// A server whose organiser wrote this line under "contact" in the settings.
fn start_with(contact: &str) -> T {
    let d = tempfile::tempdir().unwrap();
    let data = d.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    admin::init(&data, "https://archive.example.org", "Mike").unwrap();
    if !contact.is_empty() {
        set_contact(&data, contact);
    }
    let mut cfg = Config::load(&data).unwrap();
    cfg.keep_free_gb = 0;
    let app = App::open(data.clone(), cfg).unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let l = rt.block_on(tokio::net::TcpListener::bind("127.0.0.1:0")).unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    let a = app.clone();
    rt.spawn(async move { axum::serve(l, reliquary_server::api::router(a)).await.unwrap() });
    T { _d: d, data, url, app, http: Client::new(), _rt: rt }
}

fn set_contact(data: &std::path::Path, contact: &str) {
    let p = Config::path(data);
    let text = std::fs::read_to_string(&p).unwrap();
    let at = text.find("\ncontact = ").expect("init writes the contact line") + 1;
    let end = at + text[at..].find('\n').unwrap();
    std::fs::write(&p, format!("{}contact = {}{}", &text[..at], serde_json::to_string(contact).unwrap(), &text[end..])).unwrap();
}

struct Pc<'a> {
    t: &'a T,
    token: String,
}

fn code(link_text: &str) -> String {
    link_text.split("/join/").nth(1).unwrap().split_whitespace().next().unwrap().to_string()
}

impl T {
    fn join_raw(&self, code: &str, pc: &str) -> Response {
        let j = json!({"code": code, "computer": pc, "os": "Windows 11", "version": "0.1.0"});
        self.http.post(format!("{}/api/v1/join", self.url)).json(&j).send().unwrap()
    }
    /// Let the family see everything that waits.
    fn show_all(&self) {
        let c = db::open(&self.data).unwrap();
        review::list(&self.data, false).unwrap();
        let n: Vec<String> = c.prepare("SELECT id FROM reviews WHERE doubt<2").unwrap().query_map([], |r| r.get::<_, i64>(0)).unwrap().map(|n| n.unwrap().to_string()).collect();
        review::decide(&self.data, &n, true).unwrap();
    }
    fn join(&self, name: &str, pc: &str, new: bool) -> (Pc<'_>, Joined) {
        let c = code(&admin::invite(&self.data, name, new).unwrap());
        let j: Joined = self.join_raw(&c, pc).json().unwrap();
        (Pc { t: self, token: j.token.clone() }, j)
    }
}

impl Pc<'_> {
    fn req(&self, m: &str, p: &str) -> reqwest::blocking::RequestBuilder {
        self.t.http.request(m.parse().unwrap(), format!("{}{p}", self.t.url)).bearer_auth(&self.token)
    }
    fn post(&self, p: &str, v: Value) -> Response {
        self.req("POST", p).json(&v).send().unwrap()
    }
    fn folder(&self, id: &str, level: &str) -> u16 {
        let f = json!({"id": id, "name": format!("Folder {id}"), "path": "C:/x", "level": level});
        self.req("PUT", &format!("/api/v1/folders/{id}")).json(&f).send().unwrap().status().as_u16()
    }
    fn create(&self, body: &[u8], claim: &str) -> Response {
        use std::fmt::Write;
        let mut b = String::new();
        const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        for c in claim.as_bytes().chunks(3) {
            let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
            for i in 0..=c.len() {
                let _ = write!(b, "{}", A[(n >> (18 - 6 * i) & 63) as usize] as char);
            }
        }
        self.req("POST", "/api/v1/uploads").header("Upload-Length", body.len()).header("Upload-Metadata", format!("hash {b}")).send().unwrap()
    }
    fn patch(&self, loc: &str, off: u64, part: &[u8]) -> Response {
        self.req("PATCH", loc)
            .header("Upload-Offset", off)
            .header("Content-Type", "application/offset+octet-stream")
            .body(part.to_vec())
            .send()
            .unwrap()
    }
    fn send(&self, folder: &str, path: &str, body: &[u8]) -> String {
        let h = hash_bytes(body);
        let r = self.create(body, &h);
        if r.status() == 201 {
            let loc = r.headers()["location"].to_str().unwrap().to_string();
            assert_eq!(self.patch(&loc, 0, body).status(), 204);
        }
        let a = self.see(folder, path, &h, 100);
        assert_eq!(a.safe, std::slice::from_ref(&h));
        h
    }
    fn see(&self, folder: &str, path: &str, h: &str, mtime: i64) -> SightingsAnswer {
        self.post("/api/v1/sightings", json!({"folder": folder, "items": [{"path": path, "hash": h, "size": 1, "mtime": mtime}]})).json().unwrap()
    }
    fn held(&self, h: &str) -> Option<Held> {
        let a: HeldAnswer = self.post("/api/v1/held", json!({"hashes": [h]})).json().unwrap();
        a.held.into_iter().next()
    }
    fn mine(&self) -> MineAnswer {
        self.req("GET", "/api/v1/mine").send().unwrap().json().unwrap()
    }
    fn fetch(&self, h: &str) -> Response {
        self.req("GET", &format!("/api/v1/content/{h}")).send().unwrap()
    }
    fn says(&self, waiting: u64, waiting_secs: i64) -> CheckedIn {
        let v = json!({"version": "0.2.0", "safe": 5, "waiting": waiting, "failing": 0, "held_back": 0, "update_failing_secs": null, "waiting_secs": waiting_secs});
        self.post("/api/v1/checkin", v).json().unwrap()
    }
    fn checkin(&self) -> Response {
        self.post("/api/v1/checkin", json!({"version": "0.1.0", "safe": 5, "waiting": 2, "failing": 0, "held_back": 1, "update_failing_secs": null}))
    }
}

#[test]
fn invitations_work_once_and_run_out() {
    let t = start();
    let c = code(&admin::invite(&t.data, "Maria", false).unwrap());
    let page = t.http.get(format!("{}/join/{c}", t.url)).send().unwrap();
    assert!(page.status().is_success() && page.text().unwrap().contains("Hello, Maria"));
    let j: Joined = t.join_raw(&c, "Laptop").json().unwrap();
    assert_eq!((j.person.as_str(), j.organiser.as_str(), j.waiting), ("Maria", "Mike", false));
    assert_eq!(t.join_raw(&c, "Laptop").status(), 410, "a second use");
    assert_eq!(t.http.get(format!("{}/join/{c}", t.url)).send().unwrap().status(), 410);
    // a newer invitation replaces an unused older one, and time runs out
    let a = code(&admin::invite(&t.data, "Dad", false).unwrap());
    let b = code(&admin::invite(&t.data, "Dad", false).unwrap());
    assert_eq!(t.join_raw(&a, "x").status(), 410);
    db::open(&t.data).unwrap().execute("UPDATE invites SET expires=1 WHERE used IS NULL", []).unwrap();
    assert_eq!(t.join_raw(&b, "x").status(), 410);
    assert_eq!(t.join_raw("nonsense", "x").status(), 410);
    // typing slips are caught instead of making a new person
    assert!(admin::invite(&t.data, "Marai", true).unwrap_err().to_string().contains("There is: Dad, Maria"));
    assert!(admin::invite(&t.data, "maria", false).unwrap_err().to_string().contains("already has a computer"));
}

#[test]
fn uploads_resume_and_are_checked() {
    let t = start();
    let (pc, _) = t.join("Maria", "Laptop", false);
    pc.folder("f1", "family");
    let body: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
    let h = hash_bytes(&body);
    assert!(pc.held(&h).is_none());
    assert_eq!(pc.see("f1", "a.bin", &h, 1).missing, std::slice::from_ref(&h), "nothing is safe before it has arrived");
    let r = pc.create(&body, &h);
    assert_eq!(r.status(), 201);
    let loc = r.headers()["location"].to_str().unwrap().to_string();
    assert_eq!(pc.patch(&loc, 0, &body[..70_000]).headers()["upload-offset"], "70000");
    assert_eq!(pc.patch(&loc, 0, &body[..10]).status(), 409, "wrong offset");
    // asking again gives the same place to carry on from
    assert_eq!(pc.create(&body, &h).headers()["location"].to_str().unwrap(), loc);
    assert_eq!(pc.req("HEAD", &loc).send().unwrap().headers()["upload-offset"], "70000");
    assert!(pc.held(&h).is_none());
    assert_eq!(pc.patch(&loc, 70_000, &body[70_000..]).status(), 204);
    assert!(pc.held(&h).is_some());
    assert_eq!(pc.create(&body, &h).headers()["reliquary-held"], "1", "no second upload");
    // lies about the content are refused
    let claim = hash_bytes(b"something else");
    let loc = pc.create(b"not that", &claim).headers()["location"].to_str().unwrap().to_string();
    assert_eq!(pc.patch(&loc, 0, b"not that").status().as_u16(), 460);
    assert!(pc.held(&claim).is_none());
    // more than promised is refused
    let loc = pc.create(b"abc", &hash_bytes(b"abc")).headers()["location"].to_str().unwrap().to_string();
    assert_eq!(pc.patch(&loc, 0, b"abcdef").status(), 400);
    // another computer cannot touch the upload
    let (dad, _) = t.join("Dad", "PC", false);
    assert_eq!(dad.req("HEAD", &loc).send().unwrap().status(), 404);
}

#[test]
fn people_see_only_what_they_should() {
    let t = start();
    let (maria, _) = t.join("Maria", "Laptop", false);
    let (dad, _) = t.join("Dad", "PC", false);
    maria.folder("m-fam", "family");
    maria.folder("m-own", "personal");
    dad.folder("d1", "family");
    let beach = maria.send("m-fam", "beach.jpg", b"beach");
    let tax = maria.send("m-own", "tax.pdf", b"tax");
    // names only for what was shared with the family, and looked over
    assert_eq!(dad.held(&beach).unwrap().by, None);
    t.show_all();
    assert_eq!(dad.held(&beach).unwrap().by.as_deref(), Some("Maria"));
    assert_eq!(dad.held(&tax).unwrap().by, None);
    assert_eq!(maria.held(&tax).unwrap().by.as_deref(), Some("you"));
    // Dad can fetch neither, and cannot use Maria's folder
    assert_eq!(dad.fetch(&beach).status(), 404);
    assert_eq!(dad.fetch(&tax).status(), 404);
    assert_eq!(dad.folder("m-fam", "family"), 404);
    let r = dad.post("/api/v1/sightings", json!({"folder": "m-own", "items": []}));
    assert_eq!(r.status(), 404);
    let ids: Vec<i64> = maria.mine().items.iter().map(|m| m.id).collect();
    assert_eq!(dad.post("/api/v1/requests", json!({"kind": "remove", "ids": ids})).status(), 404);
    assert!(dad.mine().items.is_empty());
    // the same content seen by Dad becomes his too, without an upload
    assert_eq!(dad.see("d1", "copy.jpg", &beach, 1).safe, std::slice::from_ref(&beach));
    assert_eq!(dad.fetch(&beach).bytes().unwrap().as_ref(), b"beach");
    // part of a file, for carrying on after an interruption
    let r = maria.req("GET", &format!("/api/v1/content/{beach}")).header("Range", "bytes=2-").send().unwrap();
    assert_eq!((r.status().as_u16(), r.bytes().unwrap().as_ref()), (206, &b"ach"[..]));
    // no token, wrong token, silly paths
    assert_eq!(t.http.get(format!("{}/api/v1/mine", t.url)).send().unwrap().status(), 401);
    assert_eq!(Pc { t: &t, token: "x".into() }.fetch(&beach).status(), 401);
    let bad = json!({"folder": "m-fam", "items": [{"path": "../../etc/passwd", "hash": beach, "size": 1, "mtime": 1}]});
    assert_eq!(maria.post("/api/v1/sightings", bad).status(), 400);
    assert_eq!(t.http.get(format!("{}/update/file/..%2Freliquary.toml", t.url)).send().unwrap().status(), 404);
}

#[test]
fn opening_up_is_immediate_and_closing_is_a_request() {
    let t = start();
    let (maria, _) = t.join("Maria", "Laptop", false);
    let (dad, _) = t.join("Dad", "PC", false);
    maria.folder("f", "personal");
    let h = maria.send("f", "a.jpg", b"a");
    assert_eq!(dad.held(&h).unwrap().by, None);
    maria.folder("f", "family");
    assert_eq!(dad.held(&h).unwrap().by, None, "not before it was looked over");
    t.show_all();
    assert_eq!(dad.held(&h).unwrap().by.as_deref(), Some("Maria"));
    // simply saying "personal" does not take it back
    maria.folder("f", "personal");
    assert_eq!(dad.held(&h).unwrap().by.as_deref(), Some("Maria"));
    let r: RequestState = maria.post("/api/v1/requests", json!({"kind": "personal", "folder": "f"})).json().unwrap();
    let again: RequestState = maria.post("/api/v1/requests", json!({"kind": "personal", "folder": "f"})).json().unwrap();
    assert_eq!(r.id, again.id, "asking twice is one request");
    assert!(admin::todo(&t.data).unwrap().contains("made personal again"));
    admin::yes(&t.data, r.id).unwrap();
    assert_eq!(dad.held(&h).unwrap().by, None);
    assert_eq!(maria.mine().folders[0].level, Level::Personal);
    // opened up once more, it is looked over once more
    maria.folder("f", "family");
    assert_eq!(dad.held(&h).unwrap().by, None);
}

#[test]
fn a_new_computer_waits_for_the_organiser() {
    let t = start();
    let (old, _) = t.join("Maria", "Old laptop", false);
    old.folder("f", "personal");
    let h = old.send("f", "passport.pdf", b"passport");
    let (new, j) = t.join("Maria", "Laptop", true);
    assert!(j.waiting);
    for r in [new.req("GET", "/api/v1/mine").send().unwrap(), new.fetch(&h), new.post("/api/v1/held", json!({"hashes": [h]}))] {
        assert_eq!(r.status(), 403);
    }
    let c: CheckedIn = new.checkin().json().unwrap();
    assert!(c.waiting && c.requests.is_empty());
    // the organiser is told at once, with the command and no deciding link
    jobs::minute(&t.app).unwrap();
    let mail: String = std::fs::read_dir(t.data.join("unsent")).unwrap().map(|f| std::fs::read_to_string(f.unwrap().path()).unwrap()).collect();
    assert!(mail.contains("Maria has a new computer") && mail.contains("reliquary yes 1") && !mail.contains("http"), "{mail}");
    let said = admin::yes(&t.data, 1).unwrap();
    assert!(said.contains("reliquary disconnect \"Maria\" \"Old laptop\""), "{said}");
    assert_eq!(new.fetch(&h).bytes().unwrap().as_ref(), b"passport");
    assert_eq!(new.mine().folders[0].computer, "Old laptop");
    admin::disconnect(&t.data, "maria", "old laptop").unwrap();
    assert_eq!(old.checkin().status(), 401);
    assert!(new.checkin().status().is_success());
    // and a refused one never gets in
    let (thief, _) = t.join("Maria", "Laptop", true);
    admin::no(&t.data, 2, "").unwrap();
    assert_eq!(thief.checkin().status(), 401);
    assert!(admin::yes(&t.data, 2).is_err(), "answered once");
}

#[test]
fn removing_undoing_and_deleting_for_good() {
    let t = start();
    let (maria, _) = t.join("Maria", "Laptop", false);
    let (dad, _) = t.join("Dad", "PC", false);
    maria.folder("m", "family");
    dad.folder("d", "family");
    let only = maria.send("m", "only.jpg", b"only maria");
    let both = maria.send("m", "both.jpg", b"both");
    dad.send("d", "both.jpg", b"both");
    let rev = maria.mine().rev;
    let ids: Vec<i64> = maria.mine().items.iter().map(|m| m.id).collect();
    let r: RequestState = maria.post("/api/v1/requests", json!({"kind": "remove", "ids": ids})).json().unwrap();
    assert_eq!(maria.fetch(&only).status(), 200, "nothing changes until the organiser agrees");
    admin::yes(&t.data, r.id).unwrap();
    assert_eq!(maria.fetch(&only).status(), 404);
    let m = maria.mine();
    let mut want = vec![only.clone(), both.clone()];
    want.sort();
    let mut removed = m.removed.clone();
    removed.sort();
    assert!(m.items.is_empty() && m.rev != rev && removed == want);
    admin::undo(&t.data, r.id).unwrap();
    assert_eq!(maria.fetch(&only).status(), 200);
    assert_eq!(maria.mine().items.len(), 2);
    // again, and this time the days pass
    let r: RequestState = maria.post("/api/v1/requests", json!({"kind": "remove", "ids": ids})).json().unwrap();
    admin::yes(&t.data, r.id).unwrap();
    jobs::daily(&t.app).unwrap();
    assert!(t.app.store.blob(&only).exists(), "not before its time");
    db::open(&t.data).unwrap().execute("UPDATE purges SET after=0", []).unwrap();
    jobs::daily(&t.app).unwrap();
    assert!(!t.app.store.blob(&only).exists());
    assert_eq!(dad.fetch(&both).status(), 200, "Dad's copy stays");
    assert!(admin::undo(&t.data, r.id).unwrap().contains("1 item had already been deleted"));
    assert_eq!(maria.fetch(&both).status(), 200);
}

#[test]
fn the_organiser_can_copy_things_out_as_of_a_day() {
    let t = start();
    let (maria, _) = t.join("Maria", "Laptop", false);
    maria.folder("f", "personal");
    let old = maria.send("f", "sub/letter.docx", b"first draft");
    db::open(&t.data).unwrap().execute("UPDATE sightings SET seen_at=1764547200", []).unwrap(); // 1 Dec 2025
    maria.send("f", "sub/letter.docx", b"second draft");
    let out = t.data.join("out-then");
    let said = admin::get(&t.data, "maria", Some("2025-12-31"), &out, None).unwrap();
    assert!(said.contains("Copied 1 item"), "{said}");
    let p = "Laptop/Folder f/sub/letter.docx";
    assert_eq!(std::fs::read(out.join(p)).unwrap(), b"first draft");
    let now = t.data.join("out-now");
    admin::get(&t.data, "maria", None, &now, None).unwrap();
    assert_eq!(std::fs::read(now.join(p)).unwrap(), b"second draft");
    assert!(admin::get(&t.data, "maria", None, &now, None).unwrap().contains("left alone"));
    // damage is found, reported and never handed out
    std::fs::write(t.app.store.blob(&old), b"rubbish").unwrap();
    let v = admin::verify(&t.data, false).unwrap();
    assert!(v.contains("1 wrong") && v.contains("Maria: sub/letter.docx"), "{v}");
    assert!(maria.held(&old).is_none(), "so the computer sends it again");
}

#[test]
fn status_names_what_could_not_be_emailed() {
    let t = start();
    let (maria, _) = t.join("Maria", "Laptop", false);
    let status = || admin::status(&t.data).unwrap();
    assert!(!status().contains("unread"), "{}", status());
    assert_eq!(maria.post("/api/v1/help", json!({"words": "It is stuck", "report": ""})).status(), 204);
    jobs::minute(&t.app).unwrap();
    let s = status();
    assert!(s.contains("1 unread message for you") && s.contains(": Maria says something is wrong\n") && !s.contains("daily"), "{s}");
    assert!(s.contains(&reliquary_server::when(reliquary_server::now())[..6]), "with its date: {s}");
    // weeks of summaries do not push it out of sight, and nothing in a file reaches the terminal raw
    let dir = t.data.join("unsent");
    for d in 10..40 {
        std::fs::write(dir.join(format!("209901{d}-120000.000001.txt")), "Reliquary: 2 things to know\n\n- a").unwrap();
    }
    std::fs::write(dir.join("odd.txt"), b"Odd \x1b[31m\xff\n\nbody").unwrap();
    let s = status();
    assert!(s.contains("32 unread messages") && s.contains("30 daily summaries") && !s.contains("things to know"), "{s}");
    assert!(s.contains("Maria says something is wrong") && s.contains("    Odd [31m") && !s.contains('\x1b'), "{s}");
    // the real summary is recognised, and deleting is what marks as read
    std::fs::remove_dir_all(&dir).unwrap();
    let c = rusqlite::Connection::open(t.data.join("catalogue.sqlite")).unwrap();
    c.execute("INSERT INTO news(key,urgent,text,created) VALUES('x',0,'Something',1)", []).unwrap();
    jobs::daily(&t.app).unwrap();
    assert!(status().contains("    1 daily summary\n"), "{}", status());
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(!status().contains("unread"), "{}", status());
}

/// Nothing listens there, so every email fails at once.
fn no_post(t: &T) -> App {
    let mut cfg = Config::load(&t.data).unwrap();
    cfg.keep_free_gb = 0;
    cfg.mail = Some(toml::from_str("to='a@example.org'\nfrom='b@example.org'\nhost='127.0.0.1'\nport=1\nsecurity='none'").unwrap());
    App::open(t.data.clone(), cfg).unwrap()
}

#[test]
fn mail_that_fails_does_not_stop_the_daily_work() {
    let t = start();
    let (maria, _) = t.join("Maria", "Laptop", false);
    maria.post("/api/v1/help", json!({"words": "It is stuck", "report": ""}));
    let app = no_post(&t);
    let c = db::open(&t.data).unwrap();
    let health = || { let r = t.http.get(format!("{}/health", t.url)).send().unwrap(); (r.status().as_u16(), r.text().unwrap()) };
    assert!(jobs::tick(&app).is_err());
    assert_eq!(std::fs::read_dir(t.data.join("catalogue-copies")).unwrap().count(), 1, "the copy is made all the same");
    assert_eq!(health(), (200, "ok".into()), "a minute's failure is no alarm");
    assert!(!admin::status(&t.data).unwrap().contains("NEEDS ATTENTION"));
    // but a request for help that does not get out is
    c.execute("UPDATE news SET created=created-1000", []).unwrap();
    let (code, said) = health();
    assert!(code == 503 && !said.contains("Maria"), "{said}");
    let s = admin::status(&t.data).unwrap();
    assert!(s.contains("Not emailed to you: \"Maria says something is wrong\"") && s.contains("The last error when sending email: "), "{s}");
    // once mail works, it goes, and all is well
    jobs::tick(&t.app).unwrap();
    assert!(!admin::status(&t.data).unwrap().contains("NEEDS ATTENTION"));
    // here it has gone to a folder, as there are no mail settings: an alarm until it is read and deleted
    let (code, said) = health();
    assert!(code == 503 && !said.contains("Maria"), "{said}");
    let unsent = t.data.join("unsent");
    std::fs::remove_dir_all(&unsent).unwrap();
    assert_eq!(health().0, 200);
    // a daily summary is none
    std::fs::create_dir(&unsent).unwrap();
    std::fs::write(unsent.join("20270101-030000.000001.txt"), "Reliquary: 2 things to know\n\n- a").unwrap();
    assert_eq!(health().0, 200);
}

#[test]
fn a_failing_part_of_the_daily_work_is_tried_again_and_told() {
    let t = start();
    let c = db::open(&t.data).unwrap();
    let mark = |k: &str| db::mark(&c, k).unwrap().map(|v| v.parse::<i64>().unwrap_or(-1));
    let back = |secs: i64| { c.execute("UPDATE marks SET value=value-?1 WHERE key LIKE 'daily%' AND key NOT LIKE '%error'", [secs]).unwrap(); };
    let health = || t.http.get(format!("{}/health", t.url)).send().unwrap().status().as_u16();
    // a file where the folder for the copies should be
    let copies = t.data.join("catalogue-copies");
    std::fs::write(&copies, "").unwrap();
    assert!(jobs::tick(&t.app).is_err());
    let round = mark("daily");
    assert!(mark("daily-verify") == round && mark("daily-digest") == round && mark("daily-backup").is_none(), "the others were done");
    let mail: String = std::fs::read_dir(t.data.join("unsent")).unwrap().map(|f| std::fs::read_to_string(f.unwrap().path()).unwrap()).collect();
    assert!(mail.contains("Copying the catalogue did not work: "), "{mail}");
    // not again within the hour; after it only what failed
    jobs::tick(&t.app).unwrap();
    back(3700);
    let checked = mark("daily-verify");
    assert!(jobs::tick(&t.app).is_err());
    assert_eq!(mark("daily-verify"), checked);
    assert_eq!(health(), 200);
    // it misses more than a day
    back(2 * 86400);
    assert_eq!(health(), 503);
    let s = admin::status(&t.data).unwrap();
    assert!(s.contains("NEEDS ATTENTION") && s.contains("Copying the catalogue has never worked. The last error: "), "{s}");
    std::fs::remove_file(&copies).unwrap();
    jobs::tick(&t.app).unwrap();
    assert_eq!(health(), 200);
    assert_eq!(std::fs::read_dir(&copies).unwrap().count(), 1);
    // a clock that was wrong does not put it off for ever
    back(-400 * 86400);
    jobs::tick(&t.app).unwrap();
    assert!(mark("daily").unwrap() <= reliquary_server::now());
}

#[test]
fn a_computer_quieter_than_usual_is_overdue() {
    let t = start();
    let c = db::open(&t.data).unwrap();
    let now = reliquary_server::now();
    let today = now / 86400;
    // days ago on which each was in touch, the last of them first
    let pc = |name: &str, days: &[i64]| {
        let (p, _) = t.join(name, "PC", false);
        p.checkin();
        let id: i64 = c.query_row("SELECT MAX(id) FROM computers", [], |r| r.get(0)).unwrap();
        assert_eq!(c.execute("DELETE FROM contacts WHERE computer=?1", [id]).unwrap(), 1, "a contact is noted");
        for d in days {
            c.execute("INSERT INTO contacts VALUES(?1,?2)", [id, today - d]).unwrap();
        }
        c.execute("UPDATE computers SET last_seen=?2 WHERE id=?1", [id, now - days[0] * 86400 - 60]).unwrap();
    };
    pc("Daily", &[4, 5, 6, 7, 21, 22, 23]); // a fortnight away does not count
    pc("Weekdays", &[4, 7, 8, 9, 10, 11, 14, 15]);
    pc("Weekly", &[13, 20, 27, 34]);
    pc("Weekly-gone", &[15, 22, 29, 36]);
    pc("New", &[6]);
    pc("New-gone", &[8]);
    let s = admin::status(&t.data).unwrap();
    let line = |who: &str| s.split(&format!("\n{who}: ")).nth(1).unwrap().lines().nth(1).unwrap().to_string();
    assert!(line("Daily").contains("PC: OVERDUE, last in touch 4 days ago, usually every day, "), "{s}");
    assert!(line("Weekly-gone").contains("OVERDUE, last in touch 15 days ago, usually at least every 7 days"), "{s}");
    assert!(line("New-gone").contains("OVERDUE, last in touch 8 days ago, 2 waiting"), "{s}");
    for fine in ["Weekdays", "Weekly", "New"] {
        assert!(!line(fine).contains("OVERDUE"), "{fine}\n{s}");
    }
    assert!(s.contains("3 computers have been quiet longer than usual"), "{s}");
}

#[test]
fn copying_out_keeps_things_of_the_same_name_apart() {
    let t = start();
    let c = db::open(&t.data).unwrap();
    let folder = |p: &Pc, id: &str, path: &str| {
        let f = json!({"id": id, "name": "Pictures", "path": path, "level": "personal"});
        assert!(p.req("PUT", &format!("/api/v1/folders/{id}")).json(&f).send().unwrap().status().is_success());
    };
    let (old, _) = t.join("Maria", "Laptop", false);
    // D: first, and with an id that sorts last: the order of adding decides
    folder(&old, "z", "D:/Pictures");
    old.send("z", "a.jpg", b"on D");
    folder(&old, "c", "C:/Pictures");
    old.send("c", "a.jpg", b"on C");
    old.send("c", "b.jpg", b"b, first");
    c.execute("UPDATE sightings SET seen_at=seen_at-10", []).unwrap();
    // C: stopped and added again, with a newer b.jpg
    folder(&old, "c2", "C:/Pictures");
    old.send("c2", "b.jpg", b"b, better");
    // a new computer that is called the same; the server has numbered it on joining
    let (new, _) = t.join("Maria", "Laptop", true);
    admin::yes(&t.data, 1).unwrap();
    folder(&new, "n", "C:/Pictures");
    new.send("n", "a.jpg", b"on the new one");
    let out = t.data.join("out");
    let get = |to: &std::path::Path, only: Option<&str>| admin::get(&t.data, "Maria", None, to, only).unwrap();
    let said = get(&out, None);
    assert_eq!(said, format!("Copied 4 items to {}.\n", out.display()));
    for (p, what) in [("Laptop/Pictures/a.jpg", "on D"), ("Laptop/Pictures (2)/a.jpg", "on C"), ("Laptop/Pictures (2)/b.jpg", "b, better"), ("Laptop 2/Pictures/a.jpg", "on the new one")] {
        assert_eq!(std::fs::read_to_string(out.join(p)).unwrap_or_else(|e| panic!("{p}: {e}")), what);
    }
    // a second run finds the same places
    assert!(get(&out, Some("pictures")).contains("4 items already there and left alone."));
}

/// The way out for whoever comes after the organiser: a copy of the archive and
/// Python, without this program. It fails here when the catalogue changes shape.
#[test]
fn a_copy_can_be_read_without_this_program() {
    let t = start();
    let (maria, _) = t.join("Maria", "Laptop", false);
    let folder = |id: &str, path: &str| {
        let f = json!({"id": id, "name": "Pictures", "path": path, "level": "personal"});
        assert!(maria.req("PUT", &format!("/api/v1/folders/{id}")).json(&f).send().unwrap().status().is_success());
    };
    folder("c", "C:/Pictures");
    folder("d", "D:/Pictures");
    maria.send("c", "2019/Été 100% #1?.jpg", b"first");
    let c = db::open(&t.data).unwrap();
    c.execute("UPDATE sightings SET seen_at=seen_at-10", []).unwrap();
    maria.send("c", "2019/Été 100% #1?.jpg", b"better");
    maria.send("d", "2019/Été 100% #1?.jpg", b"another");
    // looked after, stopped, and added again: still one folder
    folder("c2", "C:/Pictures");
    maria.send("c2", "new.jpg", b"new");
    let gone = maria.send("c", "gone.jpg", b"gone");
    c.execute("UPDATE sightings SET removed=1 WHERE hash=?1", [&gone]).unwrap();
    let (jose, _) = t.join("José", "PC", false);
    jose.folder("j", "family");
    let hurt = jose.send("j", "a.txt", b"whole");
    jobs::daily(&t.app).unwrap();
    // only what the guide says to copy
    let d = tempfile::tempdir().unwrap();
    let copy = d.path().join("the copy");
    std::fs::create_dir(&copy).unwrap();
    for n in ["blobs", "catalogue-copies"] {
        assert!(std::process::Command::new("cp").arg("-a").arg(t.data.join(n)).arg(&copy).status().unwrap().success());
    }
    let rescue = |to: &str| {
        let r = std::process::Command::new("python3").arg(concat!(env!("CARGO_MANIFEST_DIR"), "/../../scripts/rescue.py")).arg(&copy).arg(d.path().join(to)).output().expect("python3");
        (r.status.success(), String::from_utf8(r.stdout).unwrap() + &String::from_utf8(r.stderr).unwrap())
    };
    let (ok, said) = rescue("out");
    assert!(ok && said.contains("4 files copied"), "{said}");
    let read = |p: &str| std::fs::read(d.path().join("out").join(p)).unwrap_or_else(|e| panic!("{p}: {e}"));
    assert_eq!(read("Maria/Laptop/Pictures/2019/Été 100% #1?.jpg"), b"better");
    assert_eq!(read("Maria/Laptop/Pictures (2)/2019/Été 100% #1?.jpg"), b"another");
    assert_eq!(read("Maria/Laptop/Pictures/new.jpg"), b"new");
    assert_eq!(read("José/PC/Folder j/a.txt"), b"whole");
    let at = std::fs::metadata(d.path().join("out/José/PC/Folder j/a.txt")).unwrap().modified().unwrap();
    assert_eq!(at, std::time::UNIX_EPOCH + std::time::Duration::from_secs(100));
    // it never adds to what is there, and says what is damaged
    assert!(rescue("out").1.contains("is not empty"));
    std::fs::write(copy.join("blobs").join(&hurt[..2]).join(&hurt[2..4]).join(&hurt), "hole").unwrap();
    let (ok, said) = rescue("again");
    assert!(!ok && said.contains("3 files copied") && said.contains("José: a.txt (damaged; kept as a.txt.damaged)"), "{said}");
}

#[test]
fn status_rules_and_a_full_disk() {
    let t = start();
    assert!(admin::status(&t.data).unwrap().contains("Nobody has been invited"));
    let (maria, _) = t.join("Maria", "Laptop", false);
    maria.folder("f", "family");
    maria.send("f", "a.jpg", b"a");
    let c: CheckedIn = maria.checkin().json().unwrap();
    assert!(c.rules.contains("@largest 50 GB") && !c.archive_full);
    let s = admin::status(&t.data).unwrap();
    assert!(s.contains("Maria: 1 item safe") && s.contains("2 waiting for their OK") && s.contains("1 held back"), "{s}");
    // a server with no room says so, and tells the organiser once
    let mut cfg = Config::load(&t.data).unwrap();
    cfg.keep_free_gb = 1_000_000;
    let full = App::open(t.data.clone(), cfg).unwrap();
    jobs::minute(&full).unwrap();
    jobs::minute(&full).unwrap();
    let n = std::fs::read_dir(t.data.join("unsent")).unwrap().count();
    assert_eq!(n, 1);
}

#[test]
fn four_words_typed_passed_on_and_guessed_at() {
    let t = start();
    let text = reliquary_server::admin::invite(&t.data, "Maria", false).unwrap();
    let c = code(&text);
    assert!(text.contains(&c.replace('-', " ")) && c.split('-').count() == 4, "{text}");
    let get = |p: &str| t.http.get(format!("{}{p}", t.url)).send().unwrap();
    // typed with capitals and spaces, on the front page
    assert!(get("/").text().unwrap().contains("four words"));
    let page = get(&format!("/join?words=%20{}%20", c.replace('-', "%20%20").to_uppercase())).text().unwrap();
    assert!(page.contains("Hello, Maria.") && page.contains("Windows protected your PC"), "{page}");
    assert!(get("/join?words=one+two").text().unwrap().contains("four words, with a space"));
    assert!(get("/join?words=river+apple+seven+river").text().unwrap().contains("don't fit an open invitation"));
    // on a phone: what to type on the computer
    let phone = t.http.get(format!("{}/join/{c}", t.url)).header("User-Agent", "iPhone").send().unwrap().text().unwrap();
    assert!(phone.contains(&c.replace('-', " ")) && phone.contains("not on a phone"), "{phone}");
    // asking whom it is for does not use it up
    for _ in 0..2 {
        assert_eq!(get(&format!("/api/v1/invite/{c}")).json::<Value>().unwrap()["person"], "Maria");
    }
    // guessing is slowed down for everyone together
    let mut busy = 0;
    for i in 0..90 {
        let w = format!("{}-apple-seven-moon", ["river", "house", "table"][i % 3]);
        busy += (get(&format!("/api/v1/invite/{w}")).status() == 429) as u32;
    }
    assert!(busy > 5, "{busy}");
    std::thread::sleep(std::time::Duration::from_millis(400));
    assert_eq!(get(&format!("/api/v1/invite/{c}")).status(), 200, "and the right one works again at once");
}

const WINDOWS: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36";
const FIREFOX: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:145.0) Gecko/20100101 Firefox/145.0";

#[test]
fn the_invitation_page_fits_the_browser() {
    let t = start();
    let c = code(&admin::invite(&t.data, "Maria", false).unwrap());
    let ask = |query: &str, agent: Option<&str>| {
        let r = t.http.get(format!("{}/join/{c}{query}", t.url));
        let r = match agent {
            Some(a) => r.header("User-Agent", a),
            None => r,
        };
        let r = r.send().unwrap();
        assert_eq!(r.status(), 200, "{agent:?}");
        // one browser's steps must never be kept and handed to another
        assert_eq!(r.headers()["cache-control"], "no-store");
        assert_eq!(r.headers()["vary"], "User-Agent");
        r.text().unwrap()
    };
    let page = |agent: &str| ask("", Some(agent));
    let edge = page(&format!("{WINDOWS} Edg/142.0.0.0"));
    let chrome = page(WINDOWS);
    let firefox = page(FIREFOX);
    let opera = page(&format!("{WINDOWS} OPR/125.0.0.0"));
    let none = ask("", None);
    assert!(edge.contains("<ol data-b=edge>") && edge.contains("Do you want to keep it anyway?") && edge.contains("Open file"), "{edge}");
    assert!(chrome.contains("<ol data-b=chrome>") && chrome.contains("Suspicious download blocked") && !chrome.contains("Edge may say"), "{chrome}");
    assert!(firefox.contains("<ol data-b=firefox>") && firefox.contains("This file is not commonly downloaded"), "{firefox}");
    for p in [&opera, &none] {
        assert!(p.contains("<ol data-b=other>") && !p.contains("class='pic dl'") && p.contains("Choose to keep the file."), "{p}");
    }
    let picked = ask("?b=edge", Some(FIREFOX));
    assert!(picked.contains("<ol data-b=edge>") && picked.contains("Edge may say"), "what the person picked wins: {picked}");
    assert!(ask("?b=netscape", Some(FIREFOX)).contains("<ol data-b=firefox>"));
    // "Microsoft" has "cros" in it, and is no Chromebook
    let outlook = page(&format!("{WINDOWS} Microsoft Outlook 16.0"));
    assert!(outlook.contains("<ol data-b=chrome>"), "{outlook}");
    for p in [&edge, &chrome, &firefox, &opera, &none, &picked, &outlook] {
        assert!(p.contains("Windows protected your PC") && p.contains(&format!("/get/{c}/windows")), "{p}");
        assert!(p.contains("Windows may show a blue box") && p.contains("Do this only for this file."), "{p}");
        // nothing is quoted that Windows may word differently
        assert!(!p.contains("prevented an unrecognised app"), "{p}");
        // four steps, every picture can be read out, and the other browsers are one click away
        assert_eq!(p.matches("<li>").count(), 4, "{p}");
        assert_eq!(p.matches("class='pic").count(), p.matches("role=img aria-label='").count(), "{p}");
        for b in ["edge", "chrome", "firefox", "other"] {
            assert!(p.contains(&format!("href='?b={b}'")), "{p}");
        }
        // no contact line was set: nothing about being stuck, and the organiser by name
        assert!(!p.contains("Stuck?") && p.contains("Tell Mike."), "{p}");
    }
    // the app runs on neither of these
    for agent in [
        "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15",
        "Mozilla/5.0 (X11; CrOS x86_64 14541.0.0) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36",
    ] {
        let p = page(agent);
        assert!(p.contains("This part is done on a Windows or Linux computer, not on this device.") && !p.contains("/get/"), "{p}");
        assert!(p.contains(&c.replace('-', " ")), "{p}");
    }
    // Linux and a phone as before
    let linux = page("Mozilla/5.0 (X11; Linux x86_64; rv:145.0) Gecko/20100101 Firefox/145.0");
    assert!(linux.contains("Get the app for Linux") && linux.contains("Executable as program") && linux.contains(&format!("/get/{c}/linux")), "{linux}");
    assert!(!linux.contains("data-b=") && !linux.contains("?b=") && !linux.contains("Windows protected your PC"), "{linux}");
    let phone = page("Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1");
    assert!(phone.contains("not on a phone") && !phone.contains("/get/") && !phone.contains("not on this device"), "{phone}");
    let android = page("Mozilla/5.0 (Linux; Android 15; Pixel 9) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Mobile Safari/537.36");
    assert!(android.contains("not on a phone") && !android.contains("/get/"), "{android}");
}

#[test]
fn the_contact_line_is_only_for_the_invited() {
    let t = start_with("Call  Mike <at home>\ton 01632 960123");
    let line = "Call Mike &lt;at home&gt; on 01632 960123.";
    let said = admin::invite(&t.data, "Maria", false).unwrap();
    assert!(!said.contains("Tip:"), "{said}");
    let c = code(&said);
    let get = |p: &str, agent: Option<&str>| {
        let r = t.http.get(format!("{}{p}", t.url));
        match agent {
            Some(a) => r.header("User-Agent", a),
            None => r,
        }
        .send()
        .unwrap()
    };
    // on a computer: once where Windows may refuse the program, once under the steps
    let page = get(&format!("/join/{c}"), Some(WINDOWS)).text().unwrap();
    let stuck = format!("<b>Stuck?</b> {line}");
    assert!(page.find(&stuck).unwrap() < page.find("The app starts by itself").unwrap(), "{page}");
    assert!(page.find("</ol>").unwrap() < page.find(&stuck).unwrap(), "{page}");
    assert_eq!(page.matches(line).count(), 2, "{page}");
    assert_eq!(page.matches("Stuck?").count(), 1, "{page}");
    assert!(page.contains(&format!("do not allow programs like this one yet. {line}")) && !page.contains("Tell Mike."), "{page}");
    assert!(!page.contains("<at home>"), "{page}");
    let linux = get(&format!("/join/{c}"), Some("Mozilla/5.0 (X11; Linux x86_64; rv:145.0) Gecko/20100101 Firefox/145.0")).text().unwrap();
    assert!(linux.contains(&format!("</ol><p>{stuck}</p><p>The app starts by itself")), "{linux}");
    let phone = get(&format!("/join/{c}"), Some("iPhone")).text().unwrap();
    assert!(phone.contains(&format!("</ol><p>{stuck}</p>")) && phone.matches("960123").count() == 1, "{phone}");
    // the app is not on the server yet
    let r = get(&format!("/get/{c}/windows"), None);
    assert_eq!(r.status(), 404);
    let not_ready = r.text().unwrap();
    assert!(not_ready.contains("Not ready yet") && not_ready.ends_with(&format!("<p>{stuck}</p></main></html>")), "{not_ready}");
    // the app is told, as the organiser wrote it
    let j: Joined = t.join_raw(&c, "Laptop").json().unwrap();
    assert_eq!(j.contact, "Call Mike <at home> on 01632 960123.");
    let pc = Pc { t: &t, token: j.token };
    let i: CheckedIn = pc.checkin().json().unwrap();
    assert_eq!(i.contact, "Call Mike <at home> on 01632 960123.");
    // used up: still someone who was invited, so they are told whom to call
    let r = get(&format!("/join/{c}"), Some(WINDOWS));
    assert_eq!(r.status(), 410);
    let used = r.text().unwrap();
    assert!(used.contains(&format!("Ask Mike for a new one. {line}</p>")) && !used.contains("Stuck?"), "{used}");
    // everybody else learns nothing about how to reach the family
    let never = if c == "river-apple-seven-moon" { "table-house-green-river" } else { "river-apple-seven-moon" };
    let r = get(&format!("/join/{never}"), Some(WINDOWS));
    assert_eq!(r.status(), 410);
    let stranger = r.text().unwrap();
    assert!(stranger.contains("Ask Mike for a new one.</p>") && !stranger.contains("960123"), "{stranger}");
    for p in ["/", "/join?words=one+two", "/join?words=river+apple+seven+moon", "/health", &format!("/get/{c}/windows"), &format!("/api/v1/invite/{c}")] {
        let text = get(p, Some(WINDOWS)).text().unwrap();
        assert!(!text.contains("960123") && !text.contains("Stuck?"), "{p}: {text}");
    }
    // a line without a full stop gets one; none at all is said to the organiser
    set_contact(&t.data, "Call Mike");
    assert_eq!(Config::load(&t.data).unwrap().contact, "Call Mike.");
    set_contact(&t.data, "");
    assert_eq!(Config::load(&t.data).unwrap().contact, "");
    let said = admin::invite(&t.data, "Dad", false).unwrap();
    assert!(said.contains("Tip: set \"contact\" in") && said.contains("reliquary.toml"), "{said}");
    // and without one, nothing about being stuck appears anywhere
    let plain = start();
    let text = std::fs::read_to_string(Config::path(&plain.data)).unwrap();
    assert!(text.contains("# For example") || text.contains("For example: \"Call Mike on 01632 960123\"\ncontact = \"\"\n"), "{text}");
    let c = code(&admin::invite(&plain.data, "Maria", false).unwrap());
    for agent in [WINDOWS, "iPhone"] {
        let p = plain.http.get(format!("{}/join/{c}", plain.url)).header("User-Agent", agent).send().unwrap().text().unwrap();
        assert!(!p.contains("Stuck?"), "{p}");
    }
    let j: Joined = plain.join_raw(&c, "Laptop").json().unwrap();
    assert_eq!(j.contact, "");
    let used = plain.http.get(format!("{}/join/{c}", plain.url)).send().unwrap().text().unwrap();
    assert!(used.contains("Ask Mike for a new one.</p>"), "{used}");
}

#[test]
fn the_daily_email_names_who_is_stuck() {
    const DAY: i64 = 86400;
    let t = start();
    let c = db::open(&t.data).unwrap();
    let now = reliquary_server::now();
    // Maria has added things before; now 40 wait, the oldest for 15 days
    let (maria, _) = t.join("Maria", "Laptop", false);
    maria.folder("m", "family");
    maria.send("m", "a.jpg", b"a");
    maria.says(40, 15 * DAY);
    // Dad too, but one item, and his computer has been off since
    let (dad, _) = t.join("Dad", "Desktop", false);
    dad.folder("d", "family");
    dad.send("d", "b.jpg", b"b");
    dad.says(1, 10 * DAY);
    c.execute("UPDATE computers SET last_seen=?1 WHERE name='Desktop'", [now - 5 * DAY]).unwrap();
    // Eve agreed to everything only days ago
    let (eve, _) = t.join("Eve", "Eve-PC", false);
    eve.folder("e", "family");
    eve.send("e", "c.jpg", b"c");
    eve.says(7, 9 * DAY);
    // Ana joined six days ago and never said yes to anything; Ben is new
    let (ana, _) = t.join("Ana", "Ana-PC", false);
    ana.says(240, 6 * DAY);
    c.execute("UPDATE computers SET created=?1 WHERE name='Ana-PC'", [now - 6 * DAY]).unwrap();
    let (_ben, _) = t.join("Ben", "Ben-PC", false);
    c.execute("UPDATE computers SET created=?1 WHERE name='Ben-PC'", [now - 2 * DAY]).unwrap();

    jobs::daily(&t.app).unwrap();
    let news = || -> Vec<String> { c.prepare("SELECT text FROM news ORDER BY id").unwrap().query_map([], |r| r.get(0)).unwrap().collect::<Result<_, _>>().unwrap() };
    let all = news();
    let has = |text: &str| assert_eq!(all.iter().filter(|n| n.as_str() == text).count(), 1, "{text}\n{all:#?}");
    has("Maria has 40 items waiting for their OK on the computer \"Laptop\", the oldest for two weeks. They are not in the archive until Maria says yes in the app. A call from you may help.");
    has("Dad has 1 item waiting for their OK on the computer \"Desktop\", for two weeks. It is not in the archive until Dad says yes in the app. The computer was last in touch 5 days ago. A call from you may help.");
    has("Ana joined 6 days ago and has added nothing yet. 240 items are waiting for their OK on the computer \"Ana-PC\". A call from you may help.");
    assert!(!all.iter().any(|n| n.contains("Ben") || n.contains("Eve")), "{all:#?}");
    has("3 items kept for the whole family wait for you to look over. Until then only you and whoever added them can see them. To begin: reliquary review");
    assert_eq!(all.len(), 4, "{all:#?}");
    // it is in the one email of the day
    let mail: String = std::fs::read_dir(t.data.join("unsent")).unwrap().map(|f| std::fs::read_to_string(f.unwrap().path()).unwrap()).collect();
    assert!(mail.contains("Ana joined 6 days ago and has added nothing yet.") && mail.contains("the oldest for two weeks"), "{mail}");
    // and it is not said again tomorrow
    jobs::daily(&t.app).unwrap();
    assert_eq!(news().len(), 4);
    // the organiser's own look
    let s = admin::status(&t.data).unwrap();
    let since = s.split("40 waiting for their OK, the oldest since ").nth(1).unwrap_or_else(|| panic!("{s}"));
    assert!(since.starts_with(|c: char| c.is_ascii_digit()), "{s}");
    // a computer that does not say how long is shown as before
    maria.checkin();
    let s = admin::status(&t.data).unwrap();
    assert!(s.contains("Laptop: last in touch just now, 2 waiting for their OK, 1 held back, version"), "{s}");
}

#[test]
fn what_is_for_the_family_waits_to_be_looked_over() {
    let t = start();
    let (maria, _) = t.join("Maria", "Laptop", false);
    let (dad, _) = t.join("Dad", "PC", false);
    maria.folder("m", "family");
    maria.folder("own", "personal");
    let by = |h: &str| dad.held(h).unwrap().by;
    let see = |h: &str| by(h).as_deref() == Some("Maria");
    let list = || review::list(&t.data, false).unwrap();
    let number = |s: &str, of: &str| -> String {
        let l = s.lines().find(|l| l.contains(of)).unwrap_or_else(|| panic!("{of} in\n{s}"));
        l.split_whitespace().next().unwrap().to_string()
    };
    let decide = |n: &str, show: bool| review::decide(&t.data, &[n.to_string()], show).unwrap();

    assert!(list().contains("Nothing is waiting"));
    let beach = maria.send("m", "Beach/a.jpg", b"beach");
    let card = maria.send("m", "Beach/bank card.jpg", b"card");
    let letter = maria.send("m", "letter.docx", b"letter");
    let own = maria.send("own", "x.jpg", b"own");
    // safe and hers meanwhile, but nobody else hears of it
    assert_eq!(by(&beach), None);
    assert_eq!(maria.fetch(&beach).bytes().unwrap().as_ref(), b"beach");
    let s = list();
    assert!(s.contains("bank card.jpg  (a name that suggests something private)") && s.contains("letter.docx  (not a picture, video or sound)"), "{s}");
    assert!(s.find("bank card").unwrap() < s.find("Nothing about their names looks private").unwrap(), "{s}");
    assert!(!s.contains("x.jpg"), "what is only for her and the organiser has nothing to wait for: {s}");
    assert_eq!(s, list(), "the numbers stay");
    assert!(admin::status(&t.data).unwrap().contains("3 items kept for the whole family wait to be looked over, 2 of them with a remark"));

    // a number stands for what was listed, not for what came later
    let later = maria.send("m", "Beach/later.jpg", b"later");
    decide("harmless", true);
    assert!(see(&beach) && !see(&card) && !see(&later));
    let s = list();
    let out = t.data.join("look");
    let n = number(&s, "Folder m/Beach: 1 item");
    assert!(review::look(&t.data, n.parse().unwrap(), &out).unwrap().contains("Copied 1 item"));
    assert_eq!(std::fs::read(out.join("Beach/bank card.jpg")).unwrap(), b"card");
    assert!(review::look(&t.data, n.parse().unwrap(), &out).is_err(), "never into a folder with something in it");

    // kept back: also when it is renamed, and until it is decided otherwise
    assert!(decide(&n, false).contains("Maria is not told"));
    maria.see("m", "Beach/IMG_1.jpg", &card, 1);
    assert!(!see(&card) && !list().contains("IMG_1"));
    assert_eq!(maria.fetch(&card).status(), 200, "it is still hers");
    let kept = review::list(&t.data, true).unwrap();
    assert!(kept.contains("bank card.jpg") && kept.contains("IMG_1.jpg"), "{kept}");

    // shown by mistake, renamed since, and taken back
    let n = number(&list(), "Maria, Folder m: 1 item");
    decide(&n, true);
    maria.see("m", "renamed.docx", &letter, 1);
    assert!(see(&letter));
    decide(&n, false);
    assert!(!see(&letter));

    // what she keeps to herself elsewhere is not harmless here
    maria.see("m", "Beach/y.jpg", &own, 1);
    assert!(list().contains("Beach/y.jpg  (the same is kept between them and you elsewhere)"));
    assert!(review::decide(&t.data, &["999".into()], true).is_err() && review::decide(&t.data, &[], true).is_err());
}

/// Stands in for Anthropic's batches: what was asked, and answers by the
/// colour of the picture.
#[derive(Default)]
struct Claude {
    asked: Vec<Vec<Value>>,
    deleted: usize,
    broken: bool,
}
fn claude(t: &T) -> (App, std::sync::Arc<std::sync::Mutex<Claude>>) {
    use axum::{Json, Router, extract::Path, http::StatusCode, routing::{get, post}};
    let s = std::sync::Arc::new(std::sync::Mutex::new(Claude::default()));
    let batch = |id: String| Json(json!({"id": id, "type": "message_batch", "processing_status": "ended", "created_at": "2027-01-01T00:00:00Z", "expires_at": "2027-01-02T00:00:00Z",
        "ended_at": "2027-01-01T00:01:00Z", "archived_at": null, "cancel_initiated_at": null, "results_url": "http://127.0.0.1/", "request_counts": {"processing": 0, "succeeded": 1, "errored": 0, "canceled": 0, "expired": 0}}));
    let (a, b, d) = (s.clone(), s.clone(), s.clone());
    let r = Router::new()
        .route("/v1/messages/batches", post(move |h: axum::http::HeaderMap, Json(q): Json<Value>| async move {
            assert_eq!(h["authorization"], "Bearer test");
            let mut s = a.lock().unwrap();
            if s.broken {
                return Err((StatusCode::UNAUTHORIZED, Json(json!({"type": "error", "error": {"type": "authentication_error", "message": "invalid x-api-key"}}))));
            }
            s.asked.push(q["requests"].as_array().unwrap().clone());
            Ok(batch(format!("b{}", s.asked.len() - 1)))
        }).layer(axum::extract::DefaultBodyLimit::disable()))
        .route("/v1/messages/batches/{id}", get(move |Path(id): Path<String>| async move { batch(id) }).delete(move |Path(id): Path<String>| async move {
            d.lock().unwrap().deleted += 1;
            Json(json!({"id": id, "type": "message_batch_deleted"}))
        }))
        .route("/v1/messages/batches/{id}/results", get(move |Path(id): Path<String>| async move {
            let s = b.lock().unwrap();
            s.asked[id[1..].parse::<usize>().unwrap()].iter().rev().map(|q| {
                let p = picture(q).to_rgb8().get_pixel(5, 5).0;
                let (text, stop) = match p.map(|x| x > 128) {
                    [false, true, false] => (r#"{"why":"a garden","answer":"fine"}"#, "end_turn"),
                    [true, false, false] => (r#"{"why":"a bank card","answer":"ask"}"#, "end_turn"),
                    [false, false, true] => (r#"{"why":"","answer":"fine"}"#, "refusal"),
                    _ => ("It is fine.", "end_turn"),
                };
                let result = if p.iter().all(|x| *x > 128) {
                    json!({"type": "errored", "error": {"type": "error", "request_id": null, "error": {"type": "api_error", "message": "x"}}})
                } else {
                    json!({"type": "succeeded", "message": {"id": "m", "type": "message", "role": "assistant", "model": "x", "content": [{"type": "text", "text": text, "citations": null}],
                        "stop_reason": stop, "stop_sequence": null, "usage": {"input_tokens": 1, "output_tokens": 1}}})
                };
                format!("{}\n", json!({"custom_id": q["custom_id"], "result": result}))
            }).collect::<String>()
        }));
    let l = t._rt.block_on(tokio::net::TcpListener::bind("127.0.0.1:0")).unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    t._rt.spawn(async move { axum::serve(l, r).await.unwrap() });
    let mut cfg = (*t.app.cfg).clone();
    (cfg.claude.key, cfg.claude.url) = ("test".into(), url);
    let mut app = t.app.clone();
    app.cfg = std::sync::Arc::new(cfg);
    (app, s)
}
fn picture(q: &Value) -> image::DynamicImage {
    use base64::Engine as _;
    let d = q["params"]["messages"][0]["content"][0]["source"]["data"].as_str().unwrap();
    image::load_from_memory(&base64::engine::general_purpose::STANDARD.decode(d).unwrap()).unwrap()
}
fn colour(rgb: [u8; 3], side: u32) -> Vec<u8> {
    let mut b = std::io::Cursor::new(vec![]);
    image::RgbImage::from_pixel(side, side / 2, image::Rgb(rgb)).write_to(&mut b, image::ImageFormat::Png).unwrap();
    b.into_inner()
}

#[test]
fn claude_looks_over_what_is_on_automatic_and_nothing_else() {
    let t = start();
    let (maria, _) = t.join("Maria", "Laptop", false);
    let (dad, _) = t.join("Dad", "PC", false);
    for (f, level) in [("m", "family"), ("hand", "family"), ("own", "personal")] {
        maria.folder(f, level);
    }
    let see = |h: &str| dad.held(h).unwrap().by.as_deref() == Some("Maria");
    let list = || review::list(&t.data, false).unwrap();
    let (app, claude) = claude(&t);
    let step = || t._rt.block_on(reliquary_server::claude::step(&app));
    let asked = || claude.lock().unwrap().asked.iter().map(|b| b.len()).collect::<Vec<_>>();
    let (green, red, blue, black, white) = ([0, 200, 0], [200, 0, 0], [0, 0, 200], [0, 0, 0], [250, 250, 250]);

    let fine = maria.send("m", "Beach/a.png", &colour(green, 3000));
    maria.see("m", "Beach/the same.png", &fine, 1);
    let card = maria.send("m", "Beach/b.png", &colour(red, 40));
    let refused = maria.send("m", "Beach/c.png", &colour(blue, 40));
    let chatty = maria.send("m", "Beach/d.png", &colour(black, 40));
    let trouble = maria.send("m", "Beach/e.png", &colour(white, 40));
    let named = maria.send("m", "my bank card.png", &colour(green, 41));
    let film = maria.send("m", "film.mp4", b"film");
    let broken = maria.send("m", "broken.jpg", b"not a picture");
    let hand = maria.send("hand", "a.png", &colour(green, 42));
    let own = maria.send("own", "a.png", &colour(green, 43));
    maria.see("m", "own too.png", &own, 1);

    // as installed, nothing goes anywhere
    step().unwrap();
    assert!(asked().is_empty());
    assert!(maria.says(0, 0).claude.is_empty());
    assert!(review::redirect(&t.data, "Maria", "Folder own", true).is_err(), "what is only for her is nobody's to look over");
    assert!(review::redirect(&t.data, "Maria", "Nowhere", true).unwrap_err().to_string().contains("Folder m"));

    let said = review::redirect(&t.data, "Maria", "folder m", true).unwrap();
    assert!(said.contains("goes to Anthropic") && said.contains("There is no key"), "{said}");
    assert_eq!(maria.says(0, 0).claude, ["m"], "her app is told");
    assert!(dad.says(0, 0).claude.is_empty());
    let s = list();
    assert!(s.contains("Claude looks at these first") && s.contains("On automatic, looked over by Claude: Maria, Folder m"), "{s}");

    step().unwrap();
    assert_eq!(asked(), [5], "each content once; not the telling name, the film, the broken one, by hand or her own");
    {
        let c = claude.lock().unwrap();
        let all = serde_json::to_string(&c.asked).unwrap();
        for word in ["Maria", "Beach", "Folder", "a.png", "Mike", &fine] {
            assert!(!all.contains(word), "{word} went along");
        }
        assert!(c.asked[0].iter().all(|q| picture(q).width() <= 1024));
        assert_eq!(c.asked[0][0]["params"]["model"], "claude-opus-5-6");
    }
    assert!(!see(&fine), "not before there is an answer");
    step().unwrap();
    assert!(see(&fine));
    for (h, what) in [(&card, "card"), (&refused, "refused"), (&chatty, "chatty"), (&trouble, "trouble"), (&named, "named"), (&film, "film"), (&broken, "broken"), (&hand, "hand"), (&own, "own")] {
        assert!(!see(h), "{what}");
    }
    let s = list();
    assert!(s.contains("b.png  (Claude: a bank card)") && s.contains("c.png  (Claude gave no clear answer)") && s.contains("d.png  (Claude gave no clear answer)"), "{s}");
    assert!(!s.contains("the same.png"), "{s}");
    assert_eq!(claude.lock().unwrap().deleted, 1);
    assert_eq!(asked(), [5, 1], "only its own trouble is asked about again");

    // the same picture later is not paid for twice
    db::set_mark(&db::open(&t.data).unwrap(), "claude-batch", "").unwrap();
    db::open(&t.data).unwrap().execute("INSERT INTO verdicts VALUES(?1,0,'x',0)", [&trouble]).unwrap();
    maria.folder("m2", "family");
    review::redirect(&t.data, "Maria", "Folder m2", true).unwrap();
    maria.see("m2", "again.png", &fine, 1);
    step().unwrap();
    assert_eq!(asked(), [5, 1]);
    assert!(!list().contains("Folder m2:"), "{}", list());

    // no answer is never a yes, and the organiser hears of it
    claude.lock().unwrap().broken = true;
    let new = maria.send("m", "new.png", &colour(green, 44));
    assert!(step().is_err());
    assert!(!see(&new));
    assert!(admin::status(&t.data).unwrap().contains("CLAUDE COULD NOT BE ASKED"));
    claude.lock().unwrap().broken = false;

    // taken back while the question is out: the answer no longer decides
    step().unwrap();
    review::redirect(&t.data, "Maria", "Folder m", false).unwrap();
    step().unwrap();
    assert!(!see(&new) && see(&fine));
    assert!(!admin::status(&t.data).unwrap().contains("CLAUDE"));

    // a limit for the day
    let mut few = app.clone();
    let mut cfg = (*app.cfg).clone();
    cfg.claude.most_a_day = asked().iter().sum::<usize>() as u64;
    few.cfg = std::sync::Arc::new(cfg);
    review::redirect(&t.data, "Maria", "Folder hand", true).unwrap();
    let before = asked();
    t._rt.block_on(reliquary_server::claude::step(&few)).unwrap();
    assert_eq!(asked(), before);
    assert!(!see(&hand));
}

/// What a relative wants only the organiser to look at never leaves, whatever
/// the organiser switched on and whoever else has the same picture.
#[test]
fn what_is_for_the_organiser_alone_never_goes_to_claude() {
    use reliquary_common::alone::{Alone, mark};
    let t = start();
    let (maria, _) = t.join("Maria", "Laptop", false);
    let (dad, _) = t.join("Dad", "PC", false);
    let wish = |marks: &[&str], hashes: &[&String]| {
        let a = Alone { marks: marks.iter().map(|m| mark(m)).collect(), hashes: hashes.iter().map(|h| h.to_string()).collect() };
        let f = json!({"id": "m", "name": "Folder m", "path": "C:/x", "level": "family", "settings": {"alone": a.write()}});
        assert_eq!(maria.req("PUT", "/api/v1/folders/m").json(&f).send().unwrap().status().as_u16(), 204);
    };
    wish(&["Bath", "one.png"], &[]);
    dad.folder("d", "family");
    review::redirect(&t.data, "Dad", "Folder d", true).unwrap();
    let (app, claude) = claude(&t);
    let step = || t._rt.block_on(reliquary_server::claude::step(&app)).unwrap();
    let asked = || claude.lock().unwrap().asked.iter().map(|b| b.len()).collect::<Vec<_>>();
    let see = |h: &str| dad.held(h).unwrap().by.as_deref() == Some("Maria");
    let green = |side| colour([0, 200, 0], side);

    let bath = maria.send("m", "Bath/Deep/a.png", &green(40));
    let one = maria.send("m", "one.png", &green(41));
    let free = maria.send("m", "Bathroom/a.png", &green(42));
    dad.see("d", "the same.png", &bath, 1);
    let said = review::redirect(&t.data, "Maria", "Folder m", true).unwrap();
    assert!(said.contains("Maria asked that only you look at 2 items waiting here. They are not sent."), "{said}");
    step();
    step();
    assert_eq!(asked(), [1], "only the one nobody minded");
    assert!(see(&free) && !see(&bath) && !see(&one));
    let s = review::list(&t.data, false).unwrap();
    assert!(s.contains("a.png  (its owner asked that only you look at it)") && s.contains("the same.png  (its owner asked"), "{s}");

    // chosen while the question is out: the answer decides nothing
    let late = maria.send("m", "late.png", &green(43));
    step();
    assert_eq!(asked(), [1, 1]);
    wish(&["Bath", "one.png"], &[&late]);
    step();
    assert!(!see(&late));
    // moved, it is still the same picture
    maria.see("m", "elsewhere/late.png", &late, 1);
    // the whole folder, with what comes later
    wish(&[""], &[]);
    let new = maria.send("m", "any/new.png", &green(44));
    step();
    assert_eq!(asked(), [1, 1]);
    // the organiser's own yes is what counts, and she may change her mind
    wish(&["Bath"], &[]);
    step();
    step();
    assert_eq!(asked(), [1, 1, 2], "one.png and new.png; late.png was answered before");
    assert!(see(&late) && see(&new) && see(&one) && !see(&bath));
}

#[test]
fn claude_gets_iphone_pictures_too() {
    let t = start();
    let (maria, _) = t.join("Maria", "Laptop", false);
    maria.folder("m", "family");
    let (from, to) = (t.data.join("x.png"), t.data.join("x.heic"));
    std::fs::write(&from, colour([0, 200, 0], 1400)).unwrap();
    if !std::process::Command::new("heif-enc").arg(&from).arg("-o").arg(&to).output().is_ok_and(|o| o.status.success()) {
        eprintln!("skipped: needs libheif-examples, libheif-plugin-x265 and libheif-plugin-libde265");
        return;
    }
    maria.send("m", "IMG_1.HEIC", &std::fs::read(&to).unwrap());
    review::redirect(&t.data, "Maria", "Folder m", true).unwrap();
    let (app, claude) = claude(&t);
    t._rt.block_on(reliquary_server::claude::step(&app)).unwrap();
    assert_eq!(picture(&claude.lock().unwrap().asked[0][0]).width(), 1024);
}

#[test]
fn an_older_catalogue_waits_to_be_looked_over_too() {
    let t = start();
    let (maria, _) = t.join("Maria", "Laptop", false);
    let (dad, _) = t.join("Dad", "PC", false);
    maria.folder("m", "family");
    let h = maria.send("m", "a.jpg", b"a");
    db::open(&t.data).unwrap().execute_batch("DROP INDEX sightings_waiting; ALTER TABLE sightings DROP COLUMN shown; DROP TABLE reviews;").unwrap();
    db::open(&t.data).unwrap();
    assert_eq!(dad.held(&h).unwrap().by, None);
    t.show_all();
    assert_eq!(dad.held(&h).unwrap().by.as_deref(), Some("Maria"));
}
