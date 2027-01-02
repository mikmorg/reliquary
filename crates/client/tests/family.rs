//! The whole path, with a real server, real folders and no window:
//! joining, reviewing, sending, holding back, losing things, getting them back.
#![cfg(unix)]

use reliquary_client::discover::Places;
use reliquary_client::engine::{Engine, Tuning};
use reliquary_server::{admin, api::App, config::Config, db, jobs, review};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

struct Home {
    d: tempfile::TempDir,
    data: PathBuf,
    app: App,
    rt: Option<tokio::runtime::Runtime>,
    port: u16,
}

impl Home {
    fn new() -> Home {
        let d = tempfile::tempdir().unwrap();
        let data = d.path().join("server");
        fs::create_dir_all(&data).unwrap();
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        drop(l);
        let url = format!("http://127.0.0.1:{port}");
        admin::init(&data, &url, "Mike").unwrap();
        let mut cfg = Config::load(&data).unwrap();
        cfg.keep_free_gb = 0;
        let app = App::open(data.clone(), cfg).unwrap();
        let mut h = Home { d, data, app, rt: None, port };
        h.up();
        h
    }
    fn up(&mut self) {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let l = rt.block_on(async {
            for _ in 0..50 {
                if let Ok(l) = tokio::net::TcpListener::bind(("127.0.0.1", self.port)).await {
                    return l;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            panic!("port")
        });
        let a = self.app.clone();
        rt.spawn(async move { axum::serve(l, reliquary_server::api::router(a)).await.unwrap() });
        self.rt = Some(rt);
    }
    fn down(&mut self) {
        self.rt.take().unwrap().shutdown_background();
    }
    /// How much must stay free on the archive's disk: a great deal means that it is full.
    fn keep_free(&mut self, gb: u64) {
        let mut cfg = (*self.app.cfg).clone();
        cfg.keep_free_gb = gb;
        self.down();
        self.app.cfg = std::sync::Arc::new(cfg);
        self.up();
    }
    fn invite(&self, who: &str, new: bool) -> String {
        let t = admin::invite(&self.data, who, new).unwrap();
        t.split_whitespace().find(|w| w.contains("/join/")).unwrap().to_string()
    }
    fn pc(&self, name: &str) -> Pc {
        let root = self.d.path().join(name);
        for f in ["Pictures", "Documents", "Desktop", "Videos", "Downloads"] {
            fs::create_dir_all(root.join(f)).unwrap();
        }
        let mut p = Pc { root, e: None };
        p.on();
        p
    }
    /// The organiser lets the family see everything that waits for it.
    fn show_all(&self) {
        review::list(&self.data, false).unwrap();
        let n: Vec<String> = db::open(&self.data).unwrap().prepare("SELECT id FROM reviews WHERE doubt<2").unwrap().query_map([], |r| r.get::<_, i64>(0)).unwrap().map(|n| n.unwrap().to_string()).collect();
        review::decide(&self.data, &n, true).unwrap();
    }
    fn joined(&self, who: &str) -> Pc {
        let p = self.pc(who);
        p.ok("join", json!({"link": self.invite(who, false)}));
        p
    }
    fn joined_with(&self, who: &str, t: Tuning) -> Pc {
        let mut p = self.pc(who);
        p.on_with(t);
        p.ok("join", json!({"link": self.invite(who, false)}));
        p
    }
    /// The organiser's line in the settings, as the server reads it at a start.
    fn contact(&mut self, line: &str) {
        let mut cfg = (*self.app.cfg).clone();
        cfg.contact = reliquary_server::config::tidy(line);
        self.down();
        self.app.cfg = std::sync::Arc::new(cfg);
        self.up();
    }
}

struct Pc {
    root: PathBuf,
    e: Option<Engine>,
}

fn quick() -> Tuning {
    Tuning { settle: 1, checkin: 1, rescan: 3600, recheck: 3600, research: 1 << 40, offline_quiet: 0, notice_gap: 0, retry: Duration::from_millis(300), mind_power: false, ..Default::default() }
}

impl Pc {
    fn on(&mut self) {
        self.on_with(quick())
    }
    fn on_with(&mut self, t: Tuning) {
        self.e = Some(Engine::start(&self.root.join("app"), Places::under(&self.root), t).unwrap());
    }
    fn off(&mut self) {
        self.e = None;
    }
    fn call(&self, w: &str, a: Value) -> Result<Value, String> {
        self.e.as_ref().unwrap().call(w, a)
    }
    #[track_caller]
    fn ok(&self, w: &str, a: Value) -> Value {
        self.call(w, a).unwrap_or_else(|e| panic!("{w}: {e}"))
    }
    fn status(&self) -> Value {
        self.ok("status", json!({}))
    }
    #[track_caller]
    fn wait(&self, what: &str, f: impl Fn(&Value) -> bool) -> Value {
        let t = Instant::now();
        loop {
            let s = self.status();
            if f(&s) {
                return s;
            }
            if t.elapsed() > Duration::from_secs(25) {
                panic!("waited for {what}: {}", serde_json::to_string_pretty(&s).unwrap());
            }
            std::thread::sleep(Duration::from_millis(40));
        }
    }
    #[track_caller]
    fn folder(&self, id: &str, what: &str, f: impl Fn(&Value) -> bool) -> Value {
        let s = self.wait(what, |s| s["folders"].as_array().unwrap().iter().any(|x| x["id"] == json!(id) && f(x)));
        s["folders"].as_array().unwrap().iter().find(|x| x["id"] == json!(id)).unwrap().clone()
    }
    #[track_caller]
    fn add(&self, rel: &str, level: &str) -> String {
        let id = self.ok("add_folder", json!({"path": self.root.join(rel), "level": level, "by_hand": true})).as_str().unwrap().to_string();
        self.folder(&id, "a report", |f| f["phase"] == 1);
        id
    }
    #[track_caller]
    fn agree(&self, id: &str) {
        let r = self.report(id);
        self.ok("accept", json!({"id": id, "as_of": r["as_of"], "expect": r["add"]}));
        self.folder(id, "everything safe", |f| f["phase"] == 2 && f["sending"].is_null());
    }
    fn write_and_add(&self) -> String {
        self.write("Pictures/a.jpg", b"everything arrived");
        self.write("Pictures/b.jpg", b"what arrived was damaged");
        self.write("Pictures/c.jpg", b"still being received");
        self.write("Pictures/d.jpg", b"nothing odd about this one");
        self.add("Pictures", "family")
    }
    fn report(&self, id: &str) -> Value {
        self.ok("report", json!({"id": id}))
    }
    fn numbers(&self, id: &str) -> [u64; 4] {
        let r = self.report(id);
        ["already", "add", "held", "skipped"].map(|k| r[k].as_u64().unwrap())
    }
    fn write(&self, rel: &str, body: &[u8]) {
        write(&self.root.join(rel), body)
    }
    /// A file that is there all at once, as a camera or a download leaves it.
    fn drop_in(&self, rel: &str, body: &[u8]) {
        let tmp = self.root.join("arriving").join(rel.replace('/', " "));
        write(&tmp, body);
        fs::create_dir_all(self.root.join(rel).parent().unwrap()).unwrap();
        fs::rename(tmp, self.root.join(rel)).unwrap();
    }
    /// The app's own index, read beside it.
    fn db(&self) -> rusqlite::Connection {
        reliquary_client::index::open(&self.root.join("app")).unwrap()
    }
    fn setting(&self, k: &str) -> Value {
        reliquary_client::index::get(&self.db(), k).unwrap().unwrap_or(Value::Null)
    }
    /// Notices not shown yet, of kinds like this: kind and text.
    fn unshown(&self, like: &str) -> Vec<(String, String)> {
        let c = self.db();
        c.prepare("SELECT kind,text FROM notices WHERE shown IS NULL AND kind LIKE ?1 ORDER BY id").unwrap().query_map([like], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().collect::<Result<_, _>>().unwrap()
    }
    /// The next notice about something waiting for a yes, if one comes in time.
    fn next_waiting(&self, secs: f32) -> Option<String> {
        let t = Instant::now();
        loop {
            match self.e.as_ref().unwrap().take_notice_about() {
                Some((kind, text)) if kind.starts_with("waiting-") => return Some(text),
                Some(_) => {}
                None if t.elapsed() > Duration::from_secs_f32(secs) => return None,
                None => std::thread::sleep(Duration::from_millis(50)),
            }
        }
    }
    #[track_caller]
    fn pending(&self, id: &str, n: u64) -> Value {
        self.folder(id, "new items to wait", |f| f["pending"] == n && f["checking"] == 0)
    }
    #[track_caller]
    fn mine_is(&self, n: u64) {
        let t = Instant::now();
        loop {
            let h = self.ok("back_home", json!({}));
            let have: u64 = h["folders"].as_array().unwrap().iter().map(|f| f["n"].as_u64().unwrap()).sum();
            if have == n {
                return;
            }
            assert!(t.elapsed() < Duration::from_secs(20), "wanted {n}, have {h}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

fn write(p: &Path, body: &[u8]) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, body).unwrap();
    // as if it had been there for a while
    let f = fs::File::options().write(true).open(p).unwrap();
    f.set_modified(std::time::UNIX_EPOCH + Duration::from_secs(1_600_000_000)).unwrap();
}

fn everything(root: &Path) -> Vec<(String, Vec<u8>)> {
    let mut v = vec![];
    fn go(b: &Path, d: &Path, v: &mut Vec<(String, Vec<u8>)>) {
        for x in fs::read_dir(d).unwrap().flatten() {
            if x.path().is_dir() {
                go(b, &x.path(), v)
            } else {
                v.push((x.path().strip_prefix(b).unwrap().to_string_lossy().into(), fs::read(x.path()).unwrap()));
            }
        }
    }
    go(root, root, &mut v);
    v.sort();
    v
}

#[test]
fn nothing_leaves_before_a_yes_and_the_folder_is_never_touched() {
    let h = Home::new();
    let maria = h.joined("Maria");
    maria.write("Pictures/2019 Beach/a.jpg", b"beach a");
    maria.write("Pictures/2019 Beach/b.jpg", b"beach b");
    maria.write("Pictures/loose.jpg", b"loose");
    maria.write("Pictures/Thumbs.db", b"junk");
    maria.write("Pictures/setup.exe", b"program");
    maria.write("Pictures/Screenshot 1.png", b"shot");
    maria.write("Pictures/.hidden/x.jpg", b"hidden");
    maria.write("Pictures/empty.jpg", b"");
    let before = everything(&maria.root.join("Pictures"));
    let id = maria.add("Pictures", "family");
    let r = maria.report(&id);
    assert_eq!((r["already"].as_u64(), r["add"].as_u64(), r["held"].as_u64(), r["skipped"].as_u64()), (Some(0), Some(3), Some(0), Some(5)), "{r}");
    assert_eq!(r["subs"].as_array().unwrap().iter().map(|s| s["title"].as_str().unwrap()).collect::<Vec<_>>(), ["2019 Beach", "Not in a folder of its own"]);
    // the server knows hashes were asked about, and nothing else
    std::thread::sleep(Duration::from_millis(500));
    let c = db::open(&h.data).unwrap();
    for t in ["blobs", "sightings", "folders", "reports"] {
        assert_eq!(c.query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get::<_, i64>(0)).unwrap(), 0, "{t}");
    }
    maria.agree(&id);
    assert_eq!(maria.numbers(&id), [3, 0, 0, 5]);
    assert_eq!(maria.status()["tray"]["text"], "Everything you added is safe.");
    for b in [&b"beach a"[..], b"beach b", b"loose"] {
        assert_eq!(fs::read(h.app.store.blob(&reliquary_common::hash_bytes(b))).unwrap(), b);
    }
    assert_eq!(everything(&maria.root.join("Pictures")), before);
    let kept: String = c.query_row("SELECT body FROM reports", [], |r| r.get(0)).unwrap();
    assert!(kept.contains("\"added\":3") && kept.contains("\"automatic\":false"), "{kept}");
}

#[test]
fn a_folder_left_out_and_added_again_for_fewer_people_is_for_fewer_people() {
    let h = Home::new();
    let maria = h.joined("Maria");
    maria.write("Documents/will.txt", b"for nobody else");
    let id = maria.add("Documents", "family");
    assert_eq!(maria.report(&id)["level"], "family");
    // never agreed to, and left out after all
    maria.ok("stop", json!({"id": id}));
    let again = maria.add("Documents", "personal");
    let r = maria.report(&again);
    assert_eq!(r["level"], "personal", "{r}");
    maria.agree(&again);
    let c = db::open(&h.data).unwrap();
    let levels: Vec<String> = c.prepare("SELECT DISTINCT level FROM sightings").unwrap().query_map([], |r| r.get(0)).unwrap().collect::<Result<_, _>>().unwrap();
    assert_eq!(levels, ["personal"]);
}

#[test]
fn what_someone_else_added_is_not_sent_again() {
    let h = Home::new();
    let maria = h.joined("Maria");
    maria.write("Pictures/a.jpg", b"same photo");
    maria.write("Documents/tax.pdf", b"same tax form");
    let p = maria.add("Pictures", "family");
    maria.agree(&p);
    let d = maria.add("Documents", "personal");
    maria.agree(&d);
    h.show_all();
    let dad = h.joined("Dad");
    dad.write("Pictures/copy of a.jpg", b"same photo");
    dad.write("Pictures/form.pdf", b"same tax form");
    dad.write("Pictures/new.jpg", b"new");
    let id = dad.add("Pictures", "family");
    let r = dad.report(&id);
    assert_eq!((r["already"].as_u64(), r["add"].as_u64()), (Some(2), Some(1)));
    // Maria is named for the shared photo; the personal form does not add to her count
    assert_eq!(r["by"], "Maria");
    dad.agree(&id);
    dad.mine_is(3);
}

#[test]
fn new_files_wait_unless_told_otherwise() {
    let h = Home::new();
    let pc = h.joined("Maria");
    pc.write("Pictures/a.jpg", b"a");
    let id = pc.add("Pictures", "family");
    pc.agree(&id);
    pc.write("Pictures/b.jpg", b"b");
    pc.folder(&id, "b to wait", |f| f["pending"] == 1);
    std::thread::sleep(Duration::from_millis(600));
    let s = pc.status();
    assert_eq!(s["tray"]["text"], "1 new item is waiting for your OK.");
    assert!(!h.app.store.blob(&reliquary_common::hash_bytes(b"b")).exists());
    // only what was shown goes
    let r = pc.report(&id);
    std::thread::sleep(Duration::from_millis(1100));
    pc.write("Pictures/c.jpg", b"c");
    pc.folder(&id, "c to wait too", |f| f["pending"] == 2);
    pc.ok("accept", json!({"id": id, "as_of": r["as_of"], "expect": r["add"]}));
    pc.folder(&id, "b to be safe", |f| f["already"] == 2 && f["pending"] == 1);
    // from now on by itself, but not what was already waiting for a yes... until the next look
    pc.ok("set_auto", json!({"id": id, "on": true}));
    pc.write("Pictures/d.jpg", b"d");
    pc.folder(&id, "all by itself", |f| f["already"] == 4 && f["pending"] == 0);
    assert!(pc.status()["summary"].as_str().unwrap().contains("from Pictures"));
    // a renamed file is nothing new
    fs::rename(pc.root.join("Pictures/a.jpg"), pc.root.join("Pictures/renamed.jpg")).unwrap();
    pc.folder(&id, "the rename to settle", |f| f["already"] == 4 && f["sending"].is_null());
    pc.mine_is(5);
    assert_eq!(pc.ok("back_missing", json!({})), json!([]), "renamed is not missing");
}

#[test]
fn holding_back_and_putting_back() {
    let h = Home::new();
    let pc = h.joined("Maria");
    for i in 0..6 {
        pc.write(&format!("Pictures/Phone/2019/{i}.jpg"), format!("phone {i}").as_bytes());
        pc.write(&format!("Pictures/Beach/{i}.jpg"), format!("beach {i}").as_bytes());
    }
    let id = pc.add("Pictures", "family");
    assert_eq!(pc.numbers(&id), [0, 12, 0, 0]);
    let phone = json!({"sub": "Phone"});
    assert_eq!(pc.ok("hold", json!({"id": id, "sel": phone})), "Held back the folder \"Phone\".");
    assert_eq!(pc.numbers(&id), [0, 6, 6, 0]);
    pc.ok("undo", json!({}));
    assert_eq!(pc.numbers(&id), [0, 12, 0, 0]);
    pc.ok("hold", json!({"id": id, "sel": phone}));
    let g = pc.ok("group", json!({"id": id, "sel": {"sub": "Beach", "view": "kind", "key": "Pictures"}, "title": "Pictures"}));
    let one = g["items"][2]["id"].clone();
    assert_eq!(pc.ok("hold", json!({"id": id, "file": one})), "Held back 2.jpg.");
    assert_eq!(pc.numbers(&id), [0, 5, 7, 0]);
    pc.agree(&id);
    assert_eq!(pc.numbers(&id), [5, 0, 7, 0]);
    // a held-back folder covers what appears in it later, and a rename does not free a file
    pc.write("Pictures/Phone/2020/new.jpg", b"phone new");
    fs::rename(pc.root.join("Pictures/Beach/2.jpg"), pc.root.join("Pictures/Beach/other name.jpg")).unwrap();
    pc.folder(&id, "both still held", |f| f["held"] == 8 && f["pending"] == 0 && f["checking"] == 0);
    assert!(!h.app.store.blob(&reliquary_common::hash_bytes(b"beach 2")).exists());
    assert!(!h.app.store.blob(&reliquary_common::hash_bytes(b"phone new")).exists());
    // names of held-back things do not reach the server
    std::thread::sleep(Duration::from_millis(400));
    let c = db::open(&h.data).unwrap();
    let s: String = c.query_row("SELECT settings FROM folders", [], |r| r.get(0)).unwrap();
    assert!(!s.contains("Phone") && !s.contains("other name"), "{s}");
    // one file out of the held-back folder; the rest stays
    let g = pc.ok("group", json!({"id": id, "sel": {"sub": "Phone"}, "title": ""}));
    pc.ok("put_back", json!({"id": id, "file": g["items"][0]["id"]}));
    assert_eq!(pc.numbers(&id), [5, 1, 7, 0]);
    pc.ok("undo", json!({}));
    assert_eq!(pc.numbers(&id), [5, 0, 8, 0]);
    pc.ok("put_back", json!({"id": id, "sel": {"sub": "Phone"}}));
    assert_eq!(pc.numbers(&id), [5, 7, 1, 0]);
    // it waits for the next yes
    assert_eq!(pc.status()["folders"][0]["pending"], 7);
    pc.agree(&id);
    assert_eq!(pc.numbers(&id), [12, 0, 1, 0]);
    // already sent cannot be held back
    pc.ok("hold", json!({"id": id, "sel": {"sub": "Beach", "view": "kind", "key": "Pictures"}}));
    assert_eq!(pc.numbers(&id), [12, 0, 1, 0]);
}

#[test]
fn interrupted_by_everything() {
    let mut h = Home::new();
    let mut pc = h.joined("Maria");
    let big: Vec<u8> = (0..30_000_000u32).map(|i| (i.wrapping_mul(2654435761) >> 13) as u8).collect();
    pc.write("Pictures/big.mp4", &big);
    for i in 0..40 {
        pc.write(&format!("Pictures/{i}.jpg"), format!("photo {i}").as_bytes());
    }
    let id = pc.add("Pictures", "family");
    let r = pc.report(&id);
    h.down();
    pc.ok("accept", json!({"id": id, "as_of": r["as_of"], "expect": r["add"]}));
    let s = pc.wait("the trouble to be noticed", |s| s["banners"].as_array().unwrap().iter().any(|b| b["id"] == "offline"));
    assert!(s["tray"]["text"].as_str().unwrap().contains("Nothing is lost"));
    // the app is closed, the server returns, the app starts again
    pc.off();
    h.up();
    pc.on();
    std::thread::sleep(Duration::from_millis(150));
    h.down();
    std::thread::sleep(Duration::from_millis(300));
    h.up();
    pc.folder(&id, "everything safe after all that", |f| f["already"] == 41 && f["sending"].is_null());
    assert_eq!(fs::read(h.app.store.blob(&reliquary_common::hash_bytes(&big))).unwrap(), big);
    pc.wait("the trouble to be over", |s| s["banners"].as_array().unwrap().is_empty());
}

/// What a server that died, or a line that dropped, can leave behind. None of
/// it may stop the queue, and none of it may ask the person a second time.
#[test]
fn left_over_uploads_sort_themselves_out() {
    let h = Home::new();
    let pc = h.joined("Maria");
    let id = pc.write_and_add();
    let r = pc.report(&id);
    let c = db::open(&h.data).unwrap();
    let left = |name: &str, whole: &[u8], arrived: &[u8]| {
        let up = format!("{name:0>32}");
        let hash = reliquary_common::hash_bytes(whole);
        c.execute("INSERT INTO uploads VALUES(?1,1,?2,?3,?4)", (&up, hash, whole.len() as i64, reliquary_server::now())).unwrap();
        fs::write(h.app.store.upload(&up), arrived).unwrap();
        up
    };
    left("a", b"everything arrived", b"everything arrived"); // but it was never filed
    left("b", b"what arrived was damaged", b"what XXX");
    let busy = left("c", b"still being received", b"still");
    h.app.busy.lock().unwrap().insert(busy.clone());
    pc.ok("accept", json!({"id": id, "as_of": r["as_of"], "expect": r["add"]}));
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(pc.report(&id)["add"], 0, "nobody is asked again");
    h.app.busy.lock().unwrap().remove(&busy);
    pc.folder(&id, "everything safe", |f| f["already"] == 4 && f["sending"].is_null() && f["pending"] == 0);
}

#[test]
fn losing_things_and_getting_them_back() {
    let h = Home::new();
    let pc = h.joined("Maria");
    for i in 0..8 {
        pc.write(&format!("Pictures/Christmas/Eve/{i}.jpg"), format!("eve {i}").as_bytes());
    }
    pc.write("Pictures/keep.jpg", b"keep");
    pc.write("Pictures/letter.docx", b"first version");
    let id = pc.add("Pictures", "family");
    pc.agree(&id);
    pc.mine_is(10);
    // a changed file keeps its earlier version
    write(&pc.root.join("Pictures/letter.docx"), b"second version, longer");
    pc.folder(&id, "the change", |f| f["pending"] == 1);
    pc.agree(&id);
    // a whole folder goes: said once
    fs::remove_dir_all(pc.root.join("Pictures/Christmas")).unwrap();
    fs::remove_file(pc.root.join("Pictures/keep.jpg")).unwrap();
    let s = pc.wait("the loss to be noticed", |s| !s["vanished"].as_array().unwrap().is_empty());
    assert_eq!((s["vanished"][0]["name"].as_str(), s["vanished"][0]["n"].as_i64()), (Some("Christmas"), Some(8)));
    pc.mine_is(10);
    let m = pc.ok("back_missing", json!({}));
    assert_eq!(m.as_array().unwrap().iter().map(|x| x["n"].as_u64().unwrap()).collect::<Vec<_>>(), [8, 1], "{m}");
    // nothing about it changes at home
    assert_eq!(db::open(&h.data).unwrap().query_row("SELECT COUNT(*) FROM blobs", [], |r| r.get::<_, i64>(0)).unwrap(), 11);
    // back where it was
    let picks = json!([m[0]["pick"], m[1]["pick"]]);
    let p = pc.ok("back_plan", json!({"picks": picks}));
    assert_eq!((p["miss"].as_u64(), p["there"].as_u64(), p["no_place"].as_u64()), (Some(9), Some(0), Some(0)), "{p}");
    pc.ok("back_start", json!({"picks": picks, "orig": true}));
    pc.wait("them to be back", |s| s["got"]["done"] == true);
    assert_eq!(fs::read(pc.root.join("Pictures/Christmas/Eve/3.jpg")).unwrap(), b"eve 3");
    assert_eq!(fs::read(pc.root.join("Pictures/keep.jpg")).unwrap(), b"keep");
    let age = fs::metadata(pc.root.join("Pictures/keep.jpg")).unwrap().modified().unwrap().duration_since(std::time::UNIX_EPOCH).unwrap();
    assert_eq!(age.as_secs(), 1_600_000_000, "with its own date");
    pc.wait("the word about it to go", |s| s["vanished"].as_array().unwrap().is_empty());
    assert_eq!(pc.ok("back_missing", json!({})), json!([]));
    pc.folder(&id, "nothing to send again", |f| f["pending"] == 0 && f["already"] == 10);
    // an earlier version goes beside the newer one
    let f = pc.ok("back_search", json!({"q": "letter"}));
    assert_eq!((f["total"].as_u64(), f["items"][0]["versions"].as_u64(), f["items"][0]["status"].as_str()), (Some(1), Some(1), Some("here")), "{f}");
    let it = pc.ok("back_item", json!({"sid": f["items"][0]["id"]}));
    pc.ok("back_start", json!({"picks": [{"sid": it["versions"][0]["sid"], "version": true}], "orig": true}));
    pc.wait("the version", |s| s["got"]["done"] == true && s["got"]["versions"] == 1);
    assert_eq!(fs::read(pc.root.join("Pictures/letter.docx")).unwrap(), b"second version, longer");
    assert_eq!(fs::read(pc.root.join("Pictures/letter (as of 13 September 2020).docx")).unwrap(), b"first version");
}

#[test]
fn getting_back_never_overwrites() {
    let h = Home::new();
    let pc = h.joined("Maria");
    pc.write("Pictures/a.jpg", b"the original");
    let id = pc.add("Pictures", "family");
    pc.agree(&id);
    pc.mine_is(1);
    let sid = pc.ok("back_search", json!({"q": "a.jpg"}))["items"][0]["id"].clone();
    // still there: only a copy on the desktop is on offer
    let p = pc.ok("back_plan", json!({"picks": [{"sid": sid}]}));
    assert_eq!((p["miss"].as_u64(), p["there"].as_u64()), (Some(0), Some(1)));
    pc.ok("back_start", json!({"picks": [{"sid": sid}], "orig": false}));
    let s = pc.wait("the copy", |s| s["got"]["done"] == true);
    let desk = PathBuf::from(s["got"]["open"].as_str().unwrap());
    assert!(desk.starts_with(pc.root.join("Desktop")));
    assert_eq!(fs::read(desk.join("a.jpg")).unwrap(), b"the original");
    // something else has taken its name since
    pc.write("Pictures/a.jpg", b"something quite different");
    pc.folder(&id, "the change", |f| f["pending"] == 1);
    pc.ok("back_start", json!({"picks": [{"sid": sid}], "orig": true}));
    pc.wait("it to be beside", |s| s["got"]["done"] == true && s["got"]["desk"] == 0);
    assert_eq!(fs::read(pc.root.join("Pictures/a.jpg")).unwrap(), b"something quite different");
    assert_eq!(fs::read(pc.root.join("Pictures/a (from the archive).jpg")).unwrap(), b"the original");
}

#[test]
fn a_new_computer_gets_everything_back_once_confirmed() {
    let h = Home::new();
    let mut old = h.joined("Maria");
    for i in 0..5 {
        old.write(&format!("Pictures/Trip/{i}.jpg"), format!("trip {i}").as_bytes());
    }
    old.write("Pictures/Secret/s.jpg", b"held back");
    old.write("Documents/will.pdf", b"will");
    let p = old.add("Pictures", "family");
    old.ok("hold", json!({"id": p, "sel": {"sub": "Secret"}}));
    old.agree(&p);
    let d = old.add("Documents", "personal");
    old.agree(&d);
    old.mine_is(6);
    std::thread::sleep(Duration::from_millis(1200));
    old.off();
    let mut new = h.pc("Maria new");
    // what comes back is safe at once, though new files wait their usual three minutes
    new.off();
    new.on_with(Tuning { settle: 180, ..quick() });
    new.ok("join", json!({"link": h.invite("Maria", true)}));
    let s = new.wait("the wait", |s| s["state"] == "waiting");
    assert_eq!(s["tray"]["text"], "Waiting for Mike to confirm this computer.");
    assert_eq!(new.ok("back_home", json!({}))["folders"], json!([]));
    admin::yes(&h.data, 1).unwrap();
    new.wait("to be welcomed back", |s| s["returning"] == true);
    assert_eq!(new.e.as_ref().unwrap().take_notice().unwrap(), "This computer has been confirmed. Your things are ready to come back.");
    let n = new.ok("new_computer", json!({}));
    assert_eq!(n["total"], 6);
    new.ok("put_all_back", json!({}));
    new.wait("everything", |s| s["got"]["done"] == true && s["folders"].as_array().unwrap().len() == 2);
    assert_eq!(fs::read(new.root.join("Pictures/Trip/3.jpg")).unwrap(), b"trip 3");
    assert_eq!(fs::read(new.root.join("Documents/will.pdf")).unwrap(), b"will");
    // at no moment is it said that everything is safe while it is not
    let s = new.wait("them to be known as safe", |s| {
        let safe: u64 = s["folders"].as_array().unwrap().iter().map(|f| f["already"].as_u64().unwrap()).sum();
        assert!(safe == 6 || s["tray"]["text"] != "Everything you added is safe.", "{s}");
        safe == 6
    });
    assert_eq!(s["tray"]["text"], "Everything you added is safe.");
    new.write("Pictures/just now.jpg", b"perhaps still being written");
    let s = new.wait("a new file", |s| s["tray"]["text"] != "Everything you added is safe.");
    assert_eq!(s["tray"]["text"], "Looking at 1 new item. The rest is safe.");
    fs::remove_file(new.root.join("Pictures/just now.jpg")).unwrap();
    new.off();
    new.on();
    // the folder held back on the old computer is held back here as well
    new.write("Pictures/Secret/s2.jpg", b"another secret");
    new.folder(&p, "the secret to be held", |f| f["held"] == 1 && f["pending"] == 0 && f["checking"] == 0);
    new.folder(&d, "documents personal", |f| f["level"] == "personal");
}

#[test]
fn asking_for_removal() {
    let h = Home::new();
    let pc = h.joined("Maria");
    pc.write("Pictures/oops.jpg", b"oops");
    pc.write("Pictures/fine.jpg", b"fine");
    let id = pc.add("Pictures", "family");
    pc.agree(&id);
    pc.mine_is(2);
    let sid = pc.ok("back_search", json!({"q": "oops"}))["items"][0]["id"].clone();
    pc.ok("ask_remove", json!({"sid": sid}));
    assert_eq!(pc.ok("back_item", json!({"sid": sid}))["asked"], true);
    let t = Instant::now();
    while !admin::todo(&h.data).unwrap().contains("oops.jpg") {
        assert!(t.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(50));
    }
    admin::yes(&h.data, 1).unwrap();
    pc.mine_is(1);
    // the file here is untouched, and is held back so it does not creep in again
    assert_eq!(pc.numbers(&id), [1, 0, 1, 0]);
    assert!(pc.root.join("Pictures/oops.jpg").exists());
    pc.write("Pictures/later.jpg", b"later");
    pc.folder(&id, "a later look", |f| f["pending"] == 1);
    pc.agree(&id);
    assert_eq!(pc.numbers(&id), [2, 0, 1, 0]);
    db::open(&h.data).unwrap().execute("UPDATE purges SET after=0", []).unwrap();
    jobs::daily(&h.app).unwrap();
    assert!(!h.app.store.blob(&reliquary_common::hash_bytes(b"oops")).exists());
}

/// A full archive takes nothing new, says so, and still settles what it holds.
#[test]
fn a_full_archive() {
    let mut h = Home::new();
    let pc = h.joined("Maria");
    pc.write("Pictures/a.jpg", b"in the archive already");
    let first = pc.add("Pictures", "family");
    pc.agree(&first);
    h.keep_free(1_000_000);
    pc.wait("word that it is full", |s| s["tray"]["text"] == "The family archive is full. Mike has been told.");
    pc.write("Documents/copy.jpg", b"in the archive already");
    pc.write("Documents/new.jpg", b"not there yet");
    let docs = pc.add("Documents", "personal");
    let r = pc.report(&docs);
    pc.ok("accept", json!({"id": docs, "as_of": r["as_of"], "expect": r["add"]}));
    pc.folder(&docs, "the one it holds to be settled", |f| f["already"] == 1 && f["pending"] == 0 && !f["sending"].is_null());
    std::thread::sleep(Duration::from_millis(800));
    assert!(!h.app.store.blob(&reliquary_common::hash_bytes(b"not there yet")).exists());
    pc.mine_is(2);
    h.keep_free(0);
    pc.folder(&docs, "the other, once there is room", |f| f["already"] == 2 && f["sending"].is_null());
}

/// Her folder is on two computers, as after moving to a new one. What she asks to
/// have removed is then gone from both, and not merely from the one she asked on.
#[test]
fn removal_covers_all_of_a_persons_computers() {
    let h = Home::new();
    let old = h.joined("Maria");
    old.write("Pictures/oops.jpg", b"oops");
    old.write("Pictures/fine.jpg", b"fine");
    old.write("Documents/copy of fine.jpg", b"fine");
    let id = old.add("Pictures", "family");
    old.agree(&id);
    let docs = old.add("Documents", "personal");
    old.agree(&docs);
    old.mine_is(3);
    let new = h.pc("Maria new");
    new.ok("join", json!({"link": h.invite("Maria", true)}));
    new.wait("the wait", |s| s["state"] == "waiting");
    admin::yes(&h.data, 1).unwrap();
    new.wait("to be welcomed back", |s| s["returning"] == true);
    new.ok("put_all_back", json!({}));
    new.folder(&id, "both on the new one", |f| f["already"] == 2);
    let c = db::open(&h.data).unwrap();
    let left = |w: &str| c.query_row(&format!("SELECT COUNT(*) FROM sightings WHERE removed IS NULL AND {w}"), [], |r| r.get::<_, i64>(0)).unwrap();
    let t = Instant::now();
    while left("path='oops.jpg'") < 2 {
        assert!(t.elapsed() < Duration::from_secs(20), "the new computer never said what it has");
        std::thread::sleep(Duration::from_millis(50));
    }
    // the whole folder, asked on the old computer
    assert_eq!(old.ok("ask_remove", json!({"id": id, "sel": {}})), 2);
    let t = Instant::now();
    while !admin::todo(&h.data).unwrap().contains("2 items") {
        assert!(t.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(admin::yes(&h.data, 2).unwrap().starts_with("Removed 2 items."));
    assert_eq!((left("path='oops.jpg'"), left("path='fine.jpg'")), (0, 0));
    assert!(left("path='copy of fine.jpg'") > 0, "a copy in another folder of hers stays");
    // neither computer puts it in again
    for pc in [&old, &new] {
        pc.mine_is(1);
        pc.folder(&id, "it to be held back", |f| f["held"].as_u64() >= Some(1) && f["pending"] == 0 && f["checking"] == 0);
        assert!(pc.root.join("Pictures/oops.jpg").exists());
    }
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(left("path='oops.jpg'"), 0);
    assert!(admin::undo(&h.data, 2).unwrap().starts_with("Brought back 2 items."));
    assert_eq!(left("path='oops.jpg'"), 2);
}

/// The regular word with the server carries a list of open requests. One that
/// was made up before a request arrived must not make the app forget it.
#[test]
fn a_request_is_not_forgotten() {
    let h = Home::new();
    let pc = h.joined("Maria");
    for i in 0..150 {
        pc.write(&format!("Pictures/p{i}.jpg"), format!("p{i}").as_bytes());
    }
    let id = pc.add("Pictures", "family");
    pc.agree(&id);
    pc.mine_is(150);
    let sids: Vec<Value> = (0..150).map(|i| pc.ok("back_search", json!({"q": format!("p{i}.jpg")}))["items"][0]["id"].clone()).collect();
    for sid in &sids {
        pc.ok("ask_remove", json!({"sid": sid}));
        for _ in 0..5 {
            assert_eq!(pc.ok("back_item", json!({"sid": sid}))["asked"], true);
            std::thread::sleep(Duration::from_millis(7));
        }
    }
    // and once it is answered, it can be asked again
    admin::no(&h.data, 1, "No").unwrap();
    let t = Instant::now();
    while pc.ok("back_item", json!({"sid": sids[0]}))["asked"] == true {
        assert!(t.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(50));
    }
    pc.ok("ask_remove", json!({"sid": sids[0]}));
    std::thread::sleep(Duration::from_millis(2500));
    assert_eq!(pc.ok("back_item", json!({"sid": sids[0]}))["asked"], true);
}

#[test]
fn opening_up_and_asking_for_personal_again() {
    let h = Home::new();
    let pc = h.joined("Maria");
    pc.write("Documents/a.pdf", b"a");
    let id = pc.add("Documents", "personal");
    pc.agree(&id);
    pc.ok("open_up", json!({"id": id}));
    pc.ok("ask_personal", json!({"id": id}));
    pc.folder(&id, "asked", |f| f["asked_personal"] == true && f["level"] == "family");
    let t = Instant::now();
    while !admin::todo(&h.data).unwrap().contains("personal again") {
        assert!(t.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(50));
    }
    admin::no(&h.data, 1, "Everyone has seen it").unwrap();
    pc.folder(&id, "the answer", |f| f["asked_personal"] == false);
    let n = pc.e.as_ref().unwrap().take_notice().unwrap();
    assert!(n.contains("decided not to make a folder personal again. \"Everyone has seen it\""), "{n}");
}

#[test]
fn a_drive_that_is_not_there_and_a_folder_no_longer_watched() {
    let h = Home::new();
    let pc = h.joined("Maria");
    for i in 0..6 {
        pc.write(&format!("Drive/Old camera/{i}.jpg"), format!("old {i}").as_bytes());
    }
    let id = pc.add("Drive/Old camera", "family");
    pc.agree(&id);
    pc.mine_is(6);
    fs::rename(pc.root.join("Drive"), pc.root.join("Unplugged")).unwrap();
    let f = pc.folder(&id, "not connected", |f| f["connected"] == false);
    assert_eq!(f["already"], 6, "never read as everything deleted");
    assert_eq!(pc.ok("back_missing", json!({})), json!([]));
    assert!(pc.status()["vanished"].as_array().unwrap().is_empty());
    // with nowhere to go back to, the desktop is offered
    let p = pc.ok("back_plan", json!({"picks": [{"folder": id}]}));
    assert_eq!((p["drive"].as_bool(), p["no_place"].as_u64()), (Some(true), Some(6)), "{p}");
    fs::rename(pc.root.join("Unplugged"), pc.root.join("Drive")).unwrap();
    pc.folder(&id, "connected again", |f| f["connected"] == true && f["already"] == 6 && f["pending"] == 0);
    pc.ok("stop", json!({"id": id}));
    pc.wait("to stop", |s| s["folders"].as_array().unwrap().is_empty());
    let b = pc.ok("back_home", json!({}));
    assert_eq!((b["folders"][0]["n"].as_u64(), b["folders"][0]["place"].as_str()), (Some(6), Some("stopped")));
    // choosing it again starts with a report, and everything is there already
    let again = pc.add("Drive/Old camera", "family");
    assert_eq!(again, id);
    assert_eq!(pc.numbers(&id), [6, 0, 0, 0]);
}

#[test]
fn the_search_and_its_questions() {
    let h = Home::new();
    let pc = h.joined("Dad");
    let photo = vec![7u8; 30_000];
    for i in 0..15 {
        let mut p = photo.clone();
        p.extend(format!("{i}").as_bytes());
        pc.write(&format!("Pictures/{i}.jpg"), &p);
        pc.write(&format!("Documents/letter {i}.docx"), format!("letter {i}").as_bytes());
        if i < 3 {
            pc.write(&format!("Videos/{i}.mp4"), format!("clip {i}").as_bytes());
        }
    }
    pc.ok("find", json!({}));
    pc.wait("the findings", |s| s["found"] == 2);
    let f = pc.ok("findings", json!({}));
    let seen: Vec<_> = f.as_array().unwrap().iter().map(|x| (x["name"].as_str().unwrap(), x["level"].as_str().unwrap(), x["what"].as_str().unwrap())).collect();
    assert_eq!(seen, [("Pictures", "family", "15 photos"), ("Documents", "personal", "15 documents")]);
    // "just add them": no report first
    let a = json!([{"path": f[0]["path"], "choice": "family"}, {"path": f[1]["path"], "choice": "no"}]);
    pc.ok("answer", json!({"answers": a, "ask_first": false}));
    pc.wait("it to go by itself", |s| s["folders"][0]["already"] == 15 && s["sending"].is_null());
    // no is remembered
    pc.ok("find", json!({}));
    std::thread::sleep(Duration::from_millis(300));
    pc.wait("the second search", |s| s["finding"].is_null());
    assert_eq!(pc.ok("findings", json!({})), json!([]));
    // and sweeping choices are refused in plain words
    let e = pc.call("add_folder", json!({"path": pc.root, "level": "family"})).unwrap_err();
    assert!(e.contains("everything of yours"), "{e}");
    let e = pc.call("add_folder", json!({"path": pc.root.join("Pictures"), "level": "family"})).unwrap_err();
    assert!(e.contains("added already"), "{e}");
}

#[test]
fn a_loss_at_home_is_made_good() {
    let h = Home::new();
    let mut pc = h.joined("Maria");
    pc.write("Pictures/a.jpg", b"precious");
    let id = pc.add("Pictures", "family");
    pc.agree(&id);
    let b = h.app.store.blob(&reliquary_common::hash_bytes(b"precious"));
    fs::write(&b, b"bitrot!!").unwrap();
    assert!(admin::verify(&h.data, false).unwrap().contains("1 wrong"));
    pc.off();
    pc.on_with(Tuning { recheck: 1, ..quick() });
    let t = Instant::now();
    while fs::read(&b).unwrap() != b"precious" {
        assert!(t.elapsed() < Duration::from_secs(20), "sent again by itself");
        std::thread::sleep(Duration::from_millis(50));
    }
    pc.folder(&id, "safe again", |f| f["already"] == 1 && f["sending"].is_null());
}

#[test]
fn disconnected_paused_and_rules_from_home() {
    let h = Home::new();
    let pc = h.joined("Maria");
    pc.write("Pictures/a.jpg", b"a");
    pc.write("Pictures/b.gif", b"b");
    let id = pc.add("Pictures", "family");
    pc.ok("pause", json!({"until": "tomorrow"}));
    let r = pc.report(&id);
    pc.ok("accept", json!({"id": id, "as_of": r["as_of"], "expect": r["add"]}));
    std::thread::sleep(Duration::from_millis(700));
    let s = pc.status();
    assert_eq!((s["tray"]["text"].as_str(), s["folders"][0]["already"].as_u64()), (Some("Paused until tomorrow."), Some(0)));
    // the organiser changes the rules meanwhile
    fs::write(h.data.join("rules.txt"), "*.gif # Moving pictures\n").unwrap();
    pc.folder(&id, "the new rule", |f| f["skipped"] == 1);
    pc.ok("resume", json!({}));
    pc.folder(&id, "a to be safe", |f| f["already"] == 1 && f["sending"].is_null());
    let l = pc.ok("rules", json!({"id": id}));
    assert!(l["list"].as_array().unwrap().iter().any(|x| x["reason"] == "Moving pictures" && x["layer"] == "organiser"), "{l}");
    let name = reliquary_client::platform::computer_name();
    admin::disconnect(&h.data, "Maria", &name).unwrap();
    let s = pc.wait("to notice", |s| s["state"] == "disconnected");
    assert!(s["banners"][0]["text"].as_str().unwrap().contains("Ask Mike"));
}

/// A Google export the way Google makes them, cut in two.
fn export(pc: &Pc) {
    use std::io::Write;
    let taken = r#"{"title":"a.jpg","photoTakenTime":{"timestamp":"1500000000","formatted":"14 Jul 2017"}}"#;
    let p = pc.root.join("Downloads/takeout-20261201T101010Z-1-001.zip");
    let mut z = zip::ZipWriter::new(fs::File::create(p).unwrap());
    let o = zip::write::SimpleFileOptions::default();
    for (n, b) in [
        ("Takeout/Google Photos/Trip/a.jpg", "google a"),
        ("Takeout/Google Photos/Trip/a.jpg.supplemental-metadata.json", taken),
        ("Takeout/Google Photos/Trip/metadata.json", "{}"),
        ("Takeout/archive_browser.html", "<html>"),
        ("Takeout/Google Photos/../../../../escape.jpg", "bad"),
    ] {
        z.start_file(n, o).unwrap();
        z.write_all(b.as_bytes()).unwrap();
    }
    z.finish().unwrap();
    let f = flate2::write::GzEncoder::new(fs::File::create(pc.root.join("Downloads/takeout-20261201T101010Z-1-002.tgz")).unwrap(), Default::default());
    let mut t = tar::Builder::new(f);
    let mut h = tar::Header::new_gnu();
    h.set_size(8);
    h.set_mode(0o644);
    h.set_cksum();
    t.append_data(&mut h, "Takeout/Google Photos/Trip/b.jpg", &b"google b"[..]).unwrap();
    t.into_inner().unwrap().finish().unwrap();
}

#[test]
fn a_google_export_is_unpacked_dated_and_watched() {
    let h = Home::new();
    let pc = h.joined("Maria");
    export(&pc);
    pc.ok("find", json!({}));
    pc.wait("the export", |s| s["found"] == 1);
    let f = pc.ok("findings", json!({}));
    assert_eq!((f[0]["kind"].as_str(), f[0]["count"].as_u64()), (Some("google"), Some(2)));
    pc.ok("answer", json!({"answers": [{"path": f[0]["path"], "choice": "family"}], "ask_first": true}));
    let s = pc.wait("a report on it", |s| s["folders"][0]["phase"] == 1);
    let id = s["folders"][0]["id"].as_str().unwrap().to_string();
    assert_eq!(s["folders"][0]["name"], "Google Photos export");
    let dir = pc.root.join("Pictures/Google Photos export");
    assert_eq!(everything(&dir).iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["Trip/a.jpg", "Trip/b.jpg"]);
    assert!(!pc.root.join("escape.jpg").exists() && !h.d.path().join("escape.jpg").exists());
    let t = fs::metadata(dir.join("Trip/a.jpg")).unwrap().modified().unwrap().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    assert_eq!(t, 1_500_000_000, "dated as Google says it was taken");
    pc.agree(&id);
    // the archives stay where they were, and are not offered twice
    assert!(pc.root.join("Downloads/takeout-20261201T101010Z-1-001.zip").exists());
    pc.ok("find", json!({}));
    std::thread::sleep(Duration::from_millis(300));
    pc.wait("the second search", |s| s["finding"].is_null());
    assert_eq!(pc.ok("findings", json!({})), json!([]));
}

#[test]
fn a_damaged_export_says_so_plainly() {
    let h = Home::new();
    let pc = h.joined("Maria");
    fs::write(pc.root.join("Downloads/takeout-1-001.zip"), b"not a zip at all").unwrap();
    pc.ok("find", json!({}));
    pc.wait("the export", |s| s["found"] == 1);
    let f = pc.ok("findings", json!({}));
    pc.ok("answer", json!({"answers": [{"path": f[0]["path"], "choice": "family"}]}));
    let s = pc.wait("a word about it", |s| !s["banners"].as_array().unwrap().is_empty());
    assert!(s["banners"][0]["title"].as_str().unwrap().starts_with("That did not work, and nothing was sent."), "{s}");
}

/// Sixty thousand files. The window asks for the status all the time, so it
/// must stay quick; everything else may take a moment, not minutes.
#[test]
fn a_very_large_library_stays_quick() {
    let h = Home::new();
    let pc = h.joined("Maria");
    for d in 0..120 {
        let dir = pc.root.join(format!("Pictures/{}/Album {d}", 2005 + d % 20));
        fs::create_dir_all(&dir).unwrap();
        for i in 0..500 {
            fs::write(dir.join(format!("IMG_{d}_{i}.jpg")), format!("{d}/{i}")).unwrap();
        }
    }
    std::thread::sleep(Duration::from_secs(2)); // so that none counts as still being written
    let t = Instant::now();
    let id = pc.ok("add_folder", json!({"path": pc.root.join("Pictures"), "level": "family"})).as_str().unwrap().to_string();
    while pc.status()["folders"][0]["phase"] != 1 {
        assert!(t.elapsed() < Duration::from_secs(300), "{}", pc.status());
        std::thread::sleep(Duration::from_millis(100));
    }
    println!("looked through 60,000 files in {:?}", t.elapsed());
    let slow = if cfg!(debug_assertions) { 6 } else { 1 };
    let quick = |what: &str, a: Value, ms: u128| {
        let t = Instant::now();
        let v = pc.ok(what, a);
        println!("{what}: {:?}", t.elapsed());
        assert!(t.elapsed().as_millis() < ms * slow, "{what} took {:?}", t.elapsed());
        v
    };
    quick("status", json!({}), 60);
    let r = quick("report", json!({"id": id}), 500);
    assert_eq!(r["add"], 60_000);
    quick("inside", json!({"id": id, "sub": "2010"}), 500);
    quick("group", json!({"id": id, "sel": {"sub": "2010", "view": "date", "key": "2026"}}), 500);
    quick("hold", json!({"id": id, "sel": {"sub": "2010"}}), 1000);
    assert_eq!(quick("report", json!({"id": id}), 500)["held"], 3_000);
    quick("undo", json!({}), 1000);
}

#[test]
fn papers_can_be_read_found_and_held_by_name() {
    let h = Home::new();
    let pc = h.joined("Maria");
    for f in ["letter.docx", "letter.pdf", "people.xlsx"] {
        let b = fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/samples").join(f)).unwrap();
        pc.write(&format!("Documents/Family/Letters/{f}"), &b);
    }
    for n in [1, 2, 10] {
        pc.write(&format!("Documents/Family/Bills/Bill {n}.txt"), format!("bill {n}").as_bytes());
    }
    pc.write("Documents/Family/Bills/Old/Tax letter.txt", b"to the tax office");
    pc.write("Documents/Smith.ftm", b"a family tree");
    let id = pc.add("Documents", "personal");
    // listed under the folders they are in, in the order a person would expect
    let g = pc.ok("group", json!({"id": id, "sel": {"sub": "Family"}}));
    let names = |g: &Value| g["items"].as_array().unwrap().iter().map(|x| x["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(names(&g)[..4], ["Bill 1.txt", "Bill 2.txt", "Bill 10.txt", "Tax letter.txt"]);
    let dirs: Vec<_> = g["dirs"].as_array().unwrap().iter().map(|d| (d["title"].as_str().unwrap(), d["n"].as_u64().unwrap())).collect();
    assert_eq!(dirs, [("Bills", 3), ("Bills › Old", 1), ("Letters", 3)]);
    // a heading's tick holds back what is under it and nothing below that
    pc.ok("hold", json!({"id": id, "sel": g["dirs"][0]["sel"]}));
    assert_eq!(pc.numbers(&id), [0, 5, 3, 0]);
    pc.ok("undo", json!({}));
    // by name, in names of folders too
    let sel = json!({"find": "LETTER family"});
    let g = pc.ok("group", json!({"id": id, "sel": sel}));
    assert_eq!(g["total"], 4);
    pc.ok("hold", json!({"id": id, "sel": sel}));
    assert_eq!(pc.numbers(&id), [0, 4, 4, 0]);
    pc.ok("put_back", json!({"id": id, "sel": sel}));
    // the inside of one
    let at = |n: &str| g["items"].as_array().unwrap().iter().find(|x| x["name"] == n).unwrap().clone();
    let v = pc.ok("peek", json!({"file": at("letter.docx")["id"]}));
    assert!(v["text"].as_str().unwrap().starts_with("Letter to Grandma"), "{v}");
    assert_eq!(pc.ok("peek", json!({"file": at("people.xlsx")["id"]}))["form"], "table");
    let e = pc.e.as_ref().unwrap();
    assert!(e.thumb("f", at("letter.pdf")["id"].as_i64().unwrap(), 400).is_some());
    assert_eq!(pc.ok("group", json!({"id": id, "sel": {"find": "smith"}}))["items"][0]["about"], "A family tree, from a genealogy program.");
    pc.agree(&id);
    pc.mine_is(8);
    // and once it is only at home
    fs::remove_dir_all(pc.root.join("Documents/Family")).unwrap();
    let find = |q: &str| pc.ok("back_search", json!({"q": q}))["items"][0]["id"].clone();
    assert!(pc.ok("peek", json!({"sid": find("letter.docx")}))["text"].as_str().unwrap().contains("Dear Grandma"));
    assert!(e.thumb("o", find("letter.pdf").as_i64().unwrap(), 400).is_some());
}

/// A mailbox changes every day. Each version is kept whole, so a large one
/// goes at most once in a while, and says so; a letter goes every time.
#[test]
fn what_keeps_changing_goes_now_and_then() {
    let h = Home::new();
    let mut pc = h.pc("Maria");
    pc.on_with(Tuning { large: 1000, often: 6, ..quick() });
    pc.ok("join", json!({"link": h.invite("Maria", false)}));
    pc.write("Documents/mail.pst", &[1; 2000]);
    pc.write("Documents/letter.txt", b"first");
    let id = pc.add("Documents", "personal");
    pc.agree(&id);
    pc.mine_is(2);
    pc.write("Documents/mail.pst", &[2; 2100]);
    pc.write("Documents/letter.txt", b"second");
    pc.write("Documents/another large one.dat", &[3; 3000]);
    pc.folder(&id, "the changes", |f| f["pending"] == 2);
    let r = pc.report(&id);
    assert_eq!((&r["add"], &r["changed"], &r["often"], &r["checking"]), (&json!(2), &json!(1), &json!(["mail.pst"]), &json!(0)));
    let x = pc.ok("inside", json!({"id": id, "sub": "."}));
    assert_eq!((x["look"][0]["sel"]["special"].as_str(), x["look"][0]["n"].as_u64()), (Some("changed"), Some(1)));
    // later its turn comes
    std::thread::sleep(Duration::from_secs(6));
    pc.ok("set_switch", json!({"id": id, "switch": "small", "on": true}));
    pc.folder(&id, "the mailbox's turn", |f| f["pending"] == 3);
    pc.agree(&id);
    assert_eq!(pc.numbers(&id), [3, 0, 0, 0]);
}

#[test]
fn the_search_looks_beyond_the_usual_folders() {
    let h = Home::new();
    let pc = h.joined("Maria");
    for n in 0..4 {
        pc.write(&format!("Documents/Letter {n}.docx"), format!("{n}").as_bytes());
        pc.write(&format!("Genealogy/Tree {n}.ged"), format!("tree {n}").as_bytes());
        pc.write(&format!("Downloads/Leaflet {n}.pdf"), format!("leaflet {n}").as_bytes());
    }
    pc.write("Genealogy/old backup.zip", b"zip");
    // programs: pages of help, and someone's code
    for n in 0..30 {
        pc.write(&format!("Some Game/help/{n}.html"), b"help");
        pc.write(&format!("code/docs/{n}.pdf"), b"manual");
    }
    fs::create_dir_all(pc.root.join("code/.git")).unwrap();
    for n in 0..6 {
        pc.write(&format!("Some Game/manual {n}.pdf"), b"manual");
    }
    pc.ok("find", json!({}));
    pc.wait("the search", |s| s["finding"].is_null() && s["found"].as_u64() > Some(0));
    let f = pc.ok("findings", json!({}));
    let got: Vec<_> = f.as_array().unwrap().iter().map(|x| (x["name"].as_str().unwrap(), x["what"].as_str().unwrap(), x["level"].as_str().unwrap())).collect();
    assert_eq!(got, [("Documents", "4 documents", "personal"), ("Genealogy", "5 documents and other files", "personal")]);
}

// ---------------------------------------------------------------- after the usability review

#[test]
fn stop_that_was_a_mistake() {
    let h = Home::new();
    let mut pc = h.joined("Maria");
    // slowly enough to stop in the middle
    for i in 0..60 {
        pc.write(&format!("Pictures/{i}.jpg"), format!("photo {i}").as_bytes());
    }
    let id = pc.add("Pictures", "family");
    pc.ok("pause", json!({"until": "hour"}));
    let r = pc.report(&id);
    pc.ok("accept", json!({"id": id, "as_of": r["as_of"], "expect": r["add"]}));
    let s = pc.status();
    assert_eq!((&s["sending"]["total"], s["sending"]["secs"].is_u64()), (&json!(60), true));
    assert_eq!(pc.ok("stop_sending", json!({"id": id})), 60);
    pc.ok("resume", json!({}));
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(pc.numbers(&id), [0, 60, 0, 0], "nothing went, and all of it waits for a yes");
    assert!(admin::status(&h.data).unwrap().contains("Maria: 0 items safe"));
    // a folder that adds by itself asks first from then on
    pc.ok("set_auto", json!({"id": id, "on": true}));
    pc.ok("stop_sending", json!({"id": id}));
    pc.off();
    pc.on();
    assert_eq!(pc.status()["folders"][0]["auto"], false);
    pc.agree(&id);
    assert_eq!(pc.numbers(&id), [60, 0, 0, 0]);
}

#[test]
fn a_folder_that_moved_is_found_again() {
    let h = Home::new();
    let pc = h.joined("Maria");
    for i in 0..5 {
        pc.write(&format!("Pictures/Scans/{i}.jpg"), format!("scan {i}").as_bytes());
    }
    let id = pc.add("Pictures/Scans", "family");
    pc.agree(&id);
    pc.mine_is(5);
    fs::rename(pc.root.join("Pictures/Scans"), pc.root.join("Pictures/Old scans")).unwrap();
    pc.folder(&id, "it cannot be found", |f| f["connected"] == false && f["already"] == 5);
    let wrong = pc.root.join("Documents/Other");
    fs::create_dir_all(&wrong).unwrap();
    fs::write(wrong.join("x.jpg"), "x").unwrap();
    assert!(pc.call("relocate", json!({"id": id, "path": wrong})).unwrap_err().contains("does not hold the files"));
    assert_eq!(pc.ok("relocate", json!({"id": id, "path": pc.root.join("Pictures/Old scans")})), "Old scans");
    let f = pc.folder(&id, "watched again", |f| f["connected"] == true && f["looking"].is_null());
    assert_eq!((&f["already"], &f["pending"]), (&json!(5), &json!(0)), "nothing is sent or asked about again: {f}");
    assert!(pc.ok("back_missing", json!({})).as_array().unwrap().is_empty());
    // and it goes on noticing
    pc.write("Pictures/Old scans/new.jpg", b"new");
    pc.folder(&id, "the new one", |f| f["pending"] == 1);
}

#[test]
fn asking_for_help_and_for_a_whole_folder_to_go() {
    let h = Home::new();
    let pc = h.joined("Maria");
    pc.write("Documents/Secret name.pdf", b"one");
    pc.write("Documents/b.pdf", b"two");
    pc.write("Documents/c.pdf", b"three");
    let id = pc.add("Documents", "personal");
    pc.agree(&id);
    pc.mine_is(3);
    pc.ok("tell", json!({"words": "The green line is gone"}));
    jobs::minute(&h.app).unwrap();
    let mails: Vec<String> = fs::read_dir(h.data.join("unsent")).unwrap().flatten().map(|f| fs::read_to_string(f.path()).unwrap()).collect();
    let m = mails.iter().find(|m| m.contains("Maria says something is wrong")).expect("an email at once");
    assert!(m.contains("The green line is gone") && m.contains("Folder \"Documents\": 3 safe"), "{m}");
    assert!(!m.contains("Secret name"), "never the name of a file");
    // a changed file goes with its earlier version
    write(&pc.root.join("Documents/b.pdf"), b"two, better");
    pc.folder(&id, "the change", |f| f["pending"] == 1);
    pc.agree(&id);
    let t = Instant::now();
    while pc.ok("back_search", json!({"q": "b.pdf"}))["items"][0]["versions"] != 1 {
        assert!(t.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(pc.ok("ask_remove", json!({"id": id})), 4);
    let t = Instant::now();
    while !admin::todo(&h.data).unwrap().contains("4 items") {
        assert!(t.elapsed() < Duration::from_secs(10), "{}", admin::todo(&h.data).unwrap());
        std::thread::sleep(Duration::from_millis(50));
    }
    admin::yes(&h.data, 1).unwrap();
    pc.mine_is(0);
}

#[test]
fn putting_everything_back_resumes() {
    let h = Home::new();
    let mut old = h.joined("Maria");
    old.write("Pictures/a.jpg", b"a");
    old.write("Documents/b.pdf", b"b");
    for (f, l) in [("Pictures", "family"), ("Documents", "personal")] {
        let id = old.add(f, l);
        old.agree(&id);
    }
    old.off();
    let new = h.pc("new");
    new.ok("join", json!({"link": h.invite("Maria", true)}));
    admin::yes(&h.data, 1).unwrap();
    new.wait("her things", |s| s["returning"] == true);
    // begun, and cut off after the first folder was set up
    let c = reliquary_client::index::open(&new.root.join("app")).unwrap();
    c.execute("INSERT INTO settings VALUES('putting_back','true')", []).unwrap();
    c.execute("INSERT INTO folders(id,name,path,level,phase,created) SELECT id,name,?1,level,2,1 FROM own_folders WHERE name='Pictures'", [new.root.join("Pictures").to_string_lossy()]).unwrap();
    assert_eq!(new.status()["returning"], true, "it is offered again");
    assert_eq!(new.ok("put_all_back", json!({})), 2);
    new.wait("both back", |s| s["getting"].is_null() && s["got"]["n"] == 2);
    assert_eq!(fs::read(new.root.join("Pictures/a.jpg")).unwrap(), b"a");
    assert_eq!(fs::read(new.root.join("Documents/b.pdf")).unwrap(), b"b");
    assert_eq!(new.status()["returning"], false);
}

#[test]
fn photos_from_a_phone() {
    let h = Home::new();
    let pc = h.joined("Maria");
    assert_eq!(pc.ok("phone", json!({}))["icloud"], Value::Null);
    // Apple's folder appears first and is empty for a while
    fs::create_dir_all(pc.root.join("Pictures/iCloud Photos/Photos")).unwrap();
    assert_eq!(pc.ok("phone", json!({}))["icloud"], Value::Null);
    pc.write("Pictures/iCloud Photos/Photos/IMG_0001.HEIC", b"heic");
    let p = pc.ok("phone", json!({}));
    let id = pc.ok("add_folder", json!({"path": p["icloud"], "level": "family", "by_hand": true})).as_str().unwrap().to_string();
    let f = pc.folder(&id, "its report", |f| f["phase"] == 1);
    assert_eq!((f["name"].as_str(), f["kind"].as_str()), (Some("iPhone photos (iCloud)"), Some("icloud")));
    assert_eq!(pc.ok("phone", json!({}))["icloud_watched"], true);
    // and a plugged-in one
    let dcim = pc.root.join("phone/DCIM");
    fs::create_dir_all(dcim.join("100APPLE")).unwrap();
    fs::write(dcim.join("100APPLE/IMG_1.JPG"), "one").unwrap();
    pc.ok("copy_phone", json!({"level": "personal", "phone": {"name": "Photos on Maria's iPhone", "path": dcim, "place": "", "count": 0, "what": "", "years": "", "level": "family", "kind": "phone"}}));
    let s = pc.wait("its report", |s| s["folders"].as_array().unwrap().iter().any(|f| f["name"] == "From Maria's iPhone" && f["phase"] == 1));
    assert_eq!(s["folders"][1]["level"], "personal");
    assert!(pc.root.join("Pictures/From Maria's iPhone/100APPLE/IMG_1.JPG").exists());
}

#[test]
fn a_copy_from_google_is_noticed_by_itself() {
    let h = Home::new();
    let mut pc = h.pc("Maria");
    pc.on_with(Tuning { busy: 1, ..quick() });
    pc.ok("join", json!({"link": h.invite("Maria", false)}));
    pc.ok("started", json!({}));
    pc.ok("google_set", json!({}));
    export(&pc);
    pc.wait("it to be offered", |s| s["found"] == 1);
    assert_eq!(pc.ok("findings", json!({}))[0]["kind"], "google");
    let e = pc.e.as_ref().unwrap();
    assert_eq!(e.take_notice_about().unwrap().0, "found");
}

/// Two people, one computer account.
#[test]
fn two_people_share_a_computer() {
    use reliquary_client::hub::Hub;
    let h = Home::new();
    let root = h.d.path().join("shared");
    for f in ["Pictures", "Documents", "Desktop", "Videos", "Downloads", "Scans"] {
        fs::create_dir_all(root.join(f)).unwrap();
    }
    for i in 0..13 {
        write(&root.join(format!("Pictures/{i}.jpg")), &[i as u8; 30_000]);
        write(&root.join(format!("Scans/{i}.pdf")), format!("scan {i}").as_bytes());
    }
    let start = || Hub::start(&root.join("app"), Places::under(&root), quick()).unwrap();
    let ok = |b: &Hub, w: &str, a: Value| b.call(w, a).unwrap_or_else(|e| panic!("{w}: {e}"));
    let until = |b: &Hub, what: &str, f: &dyn Fn(&Value) -> bool| {
        let t = Instant::now();
        loop {
            let s = ok(b, "status", json!({}));
            if f(&s) {
                return s;
            }
            assert!(t.elapsed() < Duration::from_secs(20), "waited for {what}: {s:#}");
            std::thread::sleep(Duration::from_millis(40));
        }
    };
    let hub = start();
    ok(&hub, "join", json!({"link": h.invite("Maria", false)}));
    assert!(ok(&hub, "status", json!({}))["people"].is_null(), "one person sees nothing of this");
    // his invitation does not add him before somebody has said yes
    let his = h.invite("José", false);
    let r = ok(&hub, "join", json!({"link": his}));
    assert_eq!((&r["second"]["name"], &r["second"]["here"]), (&json!("José"), &json!("Maria")));
    assert!(ok(&hub, "status", json!({}))["people"].is_null());
    assert!(!hub.is_settled(&his));
    let r = ok(&hub, "join", json!({"link": his, "second": true}));
    assert_eq!((&r["person"], &r["who"]), (&json!("José"), &json!(1)));
    assert!(hub.is_settled(&his));
    // the search: each found collection says whose it is
    ok(&hub, "find", json!({}));
    until(&hub, "the search", &|s| s["finding"].is_null() && s["found"] == 2);
    let f = ok(&hub, "findings", json!({}));
    let at = |n: &str| f.as_array().unwrap().iter().find(|x| x["name"] == n).unwrap()["path"].clone();
    ok(&hub, "answer", json!({"ask_first": true, "answers": [{"path": at("Pictures"), "choice": "family", "who": 0}, {"path": at("Scans"), "choice": "personal", "who": 1}]}));
    let s = until(&hub, "both reports", &|s| (0..2).all(|i| s["people"][i]["folders"][0]["phase"] == 1));
    assert_eq!((&s["people"][0]["folders"][0]["name"], &s["people"][1]["folders"][0]["name"]), (&json!("Pictures"), &json!("Scans")));
    // what needs a yes is each one's own
    let todo = |s: &Value, i: usize| s["people"][i]["todo"].as_array().unwrap().iter().map(|t| t["id"].clone()).collect::<Vec<_>>();
    assert_eq!((todo(&s, 0), todo(&s, 1)), (vec![s["people"][0]["folders"][0]["id"].clone()], vec![s["people"][1]["folders"][0]["id"].clone()]));
    // a folder belongs to one of them
    let e = hub.call("add_folder", json!({"who": 0, "path": root.join("Scans"), "level": "family"})).unwrap_err();
    assert!(e.contains("José's already"), "{e}");
    for i in 0..2 {
        let id = s["people"][i]["folders"][0]["id"].clone();
        let r = ok(&hub, "report", json!({"who": i, "id": id}));
        ok(&hub, "accept", json!({"who": i, "id": id, "as_of": r["as_of"], "expect": r["add"]}));
    }
    until(&hub, "both safe", &|s| (0..2).all(|i| s["people"][i]["safe"] == 13));
    let st = admin::status(&h.data).unwrap();
    assert!(st.contains("Maria: 13 items safe") && st.contains("José: 13 items safe"), "{st}");
    // a second invitation for someone who is here already is not used up
    let again = h.invite("José", true);
    assert!(hub.call("join", json!({"link": again})).unwrap_err().contains("already keeps José's things"));
    // both are there after a restart, apart
    drop(hub);
    let hub = start();
    let s = ok(&hub, "status", json!({}));
    assert_eq!((&s["people"][0]["person"], &s["people"][1]["person"], s["people"].as_array().unwrap().len()), (&json!("Maria"), &json!("José"), 2));
    let id = s["people"][1]["folders"][0]["id"].clone();
    let g = ok(&hub, "group", json!({"who": 1, "id": id, "sel": {"sub": "."}}));
    assert_eq!(g["total"], 13);
    // a notice says whose things it is about, unless it is about the computer
    // the app has only just started: written again until it has begun to notice changes
    let t = Instant::now();
    let s = loop {
        write(&root.join("Scans/new.pdf"), b"a new scan");
        let seen = Instant::now();
        let s = loop {
            let s = ok(&hub, "status", json!({}));
            if s["people"][1]["folders"][0]["pending"] == 1 || seen.elapsed() > Duration::from_secs(4) {
                break s;
            }
            std::thread::sleep(Duration::from_millis(40));
        };
        if s["people"][1]["folders"][0]["pending"] == 1 {
            break s;
        }
        assert!(t.elapsed() < Duration::from_secs(20), "waited for his new scan to wait: {s:#}");
    };
    assert_eq!((todo(&s, 0), todo(&s, 1)), (vec![], vec![id.clone()]), "hers never names his folder");
    let index_of = |n: usize| reliquary_client::index::open(&root.join("app").join(if n == 0 { "engine".to_string() } else { format!("engine-{}", n + 1) })).unwrap();
    reliquary_client::index::notice(&index_of(0), "found", "Found 1 more collection on this computer that could be kept safe.").unwrap();
    let mut said = vec![];
    let t = Instant::now();
    while !said.iter().any(|n: &reliquary_client::hub::Notice| n.about.starts_with("waiting-")) {
        match hub.take_notice(false) {
            Some(n) => said.push(n),
            None => std::thread::sleep(Duration::from_millis(50)),
        }
        assert!(t.elapsed() < Duration::from_secs(10), "waited for the notice about his scan");
    }
    for n in &said {
        match n.about.split('-').next().unwrap() {
            "waiting" => assert_eq!((n.who, n.text.as_str()), (1, "José: 1 new item in Scans is waiting for your OK.")),
            "found" => assert_eq!((n.who, n.text.as_str()), (0, "Found 1 more collection on this computer that could be kept safe.")),
            _ => assert!(n.text.starts_with(["Maria: ", "José: "][n.who]), "{}", n.text),
        }
    }
    assert!(said.iter().any(|n| n.about == "found"), "the search's notice was among them");
    // the one notice a day is the computer's: hers today means his waits
    drop(hub);
    let hub = Hub::start(&root.join("app"), Places::under(&root), Tuning { notice_gap: 3, ..quick() }).unwrap();
    for n in 0..2 {
        reliquary_client::index::notice(&index_of(n), "weekly", "This week, 1 new item from somewhere was added.").unwrap();
    }
    let unshown = |n: usize| index_of(n).query_row("SELECT COUNT(*) FROM notices WHERE shown IS NULL", [], |r| r.get::<_, i64>(0)).unwrap();
    use chrono::Timelike;
    // notices keep to the daytime, and so does this part
    if (9..20).contains(&chrono::Local::now().hour()) {
        let his = unshown(1);
        let t = Instant::now();
        let first = loop {
            match hub.take_notice(false) {
                Some(n) => break n,
                None => std::thread::sleep(Duration::from_millis(50)),
            }
            assert!(t.elapsed() < Duration::from_secs(10), "waited for the first of the two");
        };
        assert_eq!((first.who, first.text.starts_with("Maria: ")), (0, true));
        assert!(hub.take_notice(false).is_none(), "his is not shown right after hers");
        assert_eq!((unshown(0), unshown(1)), (0, his));
        std::thread::sleep(Duration::from_millis(3200));
        assert_eq!(hub.take_notice(false).map(|n| n.who), Some(1), "but it is, later");
    }
}

// ---------------------------------------------------------------- after the code review

/// Two people on one computer, with nothing of theirs watched yet.
struct Shared {
    h: Home,
    root: PathBuf,
    hub: Option<reliquary_client::hub::Hub>,
}
impl Shared {
    fn new() -> Shared {
        let h = Home::new();
        let root = h.d.path().join("shared");
        for f in ["Pictures", "Documents", "Desktop", "Videos", "Downloads"] {
            fs::create_dir_all(root.join(f)).unwrap();
        }
        let mut s = Shared { h, root, hub: None };
        s.on();
        s.ok("join", json!({"link": s.h.invite("Maria", false)}));
        s.ok("join", json!({"link": s.h.invite("José", false), "second": true}));
        s
    }
    fn on(&mut self) {
        self.hub = None;
        self.hub = Some(reliquary_client::hub::Hub::start(&self.root.join("app"), Places::under(&self.root), Tuning { busy: 1, ..quick() }).unwrap());
    }
    fn call(&self, w: &str, a: Value) -> Result<Value, String> {
        self.hub.as_ref().unwrap().call(w, a)
    }
    #[track_caller]
    fn ok(&self, w: &str, a: Value) -> Value {
        self.call(w, a).unwrap_or_else(|e| panic!("{w}: {e}"))
    }
    #[track_caller]
    fn wait(&self, what: &str, f: impl Fn(&Value) -> bool) -> Value {
        let t = Instant::now();
        loop {
            let s = self.ok("status", json!({}));
            if f(&s) {
                return s;
            }
            assert!(t.elapsed() < Duration::from_secs(20), "waited for {what}: {s:#}");
            std::thread::sleep(Duration::from_millis(40));
        }
    }
    #[track_caller]
    fn add(&self, who: usize, rel: &str, level: &str) -> String {
        let id = self.ok("add_folder", json!({"who": who, "path": self.root.join(rel), "level": level, "by_hand": true}));
        self.wait("a report", |s| s["people"][who]["folders"].as_array().unwrap().iter().any(|f| f["id"] == id && f["phase"] == 1));
        id.as_str().unwrap().into()
    }
    #[track_caller]
    fn agree(&self, who: usize, id: &str) {
        let r = self.ok("report", json!({"who": who, "id": id}));
        self.ok("accept", json!({"who": who, "id": id, "as_of": r["as_of"], "expect": r["add"], "asked": true}));
        self.wait("all of it to be safe", |s| s["people"][who]["folders"].as_array().unwrap().iter().any(|f| f["id"] == id && f["phase"] == 2 && f["sending"].is_null()));
    }
    fn write(&self, rel: &str, body: &[u8]) {
        write(&self.root.join(rel), body)
    }
}
/// Who has a file of this name in the archive, and who may see it.
fn at_home(h: &Home, name: &str) -> Vec<(String, String)> {
    let c = db::open(&h.data).unwrap();
    c.prepare("SELECT p.name,s.level FROM sightings s JOIN persons p ON p.id=s.person WHERE s.path=?1 OR s.path LIKE '%/'||?1 ORDER BY 1")
        .unwrap().query_map([name], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().collect::<Result<_, _>>().unwrap()
}

#[test]
fn a_folder_around_someone_elses_leaves_theirs_out() {
    let mut s = Shared::new();
    s.write("Documents/José/diary.docx", b"his alone");
    s.write("Documents/recipe.docx", b"for everyone");
    let his = s.add(1, "Documents/José", "personal");
    s.agree(1, &his);
    let hers = s.add(0, "Documents", "family");
    let r = s.ok("report", json!({"who": 0, "id": hers}));
    assert_eq!((&r["add"], &r["already"]), (&json!(1), &json!(0)), "{r}");
    s.agree(0, &hers);
    // it adds by itself, the app is started again, and he stops watching: still his
    s.ok("set_auto", json!({"who": 0, "id": hers, "on": true}));
    s.write("Documents/José/second.docx", b"his alone too");
    s.on();
    s.ok("stop", json!({"who": 1, "id": his}));
    s.write("Documents/cake.docx", b"another recipe");
    let t = Instant::now();
    while at_home(&s.h, "cake.docx").is_empty() {
        assert!(t.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(50));
    }
    std::thread::sleep(Duration::from_millis(2500));
    assert_eq!(at_home(&s.h, "diary.docx"), [("José".to_string(), "personal".to_string())]);
    assert_eq!(at_home(&s.h, "second.docx"), []);
    // nor by showing the app where a folder has gone
    let again = s.add(1, "Documents/José", "personal");
    assert_eq!(again, his, "he can have it watched again");
    let pics = s.add(0, "Pictures", "family");
    s.write("Videos/José/clip.mp4", b"clip");
    s.add(1, "Videos/José", "personal");
    let e = s.call("relocate", json!({"who": 0, "id": pics, "path": s.root.join("Videos/José")})).unwrap_err();
    assert!(e.contains("José's things"), "{e}");
}

fn a_phone(root: &Path, name: &str) -> Value {
    let dcim = root.join(format!("{name}/DCIM"));
    fs::create_dir_all(dcim.join("100APPLE")).unwrap();
    fs::write(dcim.join(format!("100APPLE/{name}.JPG")), name).unwrap();
    json!({"name": format!("Photos on {name}"), "path": dcim, "place": "", "count": 0, "what": "", "years": "", "level": "family", "kind": "phone"})
}

#[test]
fn a_phones_photos_are_for_whom_the_person_said() {
    let s = Shared::new();
    s.write("Pictures/a.jpg", b"a");
    let pics = s.add(0, "Pictures", "family");
    s.agree(0, &pics);
    s.ok("set_auto", json!({"who": 0, "id": pics, "on": true}));
    // hers, only for her, although Pictures is for everyone and adds without asking
    let to = s.ok("copy_phone", json!({"who": 0, "level": "personal", "phone": a_phone(&s.root, "one")}));
    assert_eq!(to, "Pictures › From one");
    let st = s.wait("a report of its own", |s| s["people"][0]["folders"].as_array().unwrap().iter().any(|f| f["name"] == "From one" && f["phase"] == 1));
    let f = st["people"][0]["folders"].as_array().unwrap().iter().find(|f| f["name"] == "From one").unwrap().clone();
    assert_eq!((&f["level"], &f["auto"]), (&json!("personal"), &json!(false)));
    // his does not go into her Pictures at all
    let to = s.ok("copy_phone", json!({"who": 1, "level": "personal", "phone": a_phone(&s.root, "two")}));
    assert_eq!(to, "your own folder › From two");
    s.wait("his report", |s| s["people"][1]["folders"][0]["phase"] == 1);
    std::thread::sleep(Duration::from_millis(2500));
    assert_eq!((at_home(&s.h, "one.JPG"), at_home(&s.h, "two.JPG")), (vec![], vec![]), "nothing went without a yes");
    let id = f["id"].as_str().unwrap();
    s.agree(0, id);
    assert_eq!(at_home(&s.h, "one.JPG"), [("Maria".to_string(), "personal".to_string())]);
    // the same phone for the family: a folder beside it, and what was kept back stays so
    let to = s.ok("copy_phone", json!({"who": 0, "level": "family", "phone": a_phone(&s.root, "one")}));
    assert_eq!(to, "Pictures › From one (for the family)");
    // turned down at the report: Pictures does not take it in after all
    let st = s.wait("that report", |s| s["people"][0]["folders"].as_array().unwrap().iter().any(|f| f["name"] == "From one (for the family)" && f["phase"] == 1));
    let id = st["people"][0]["folders"].as_array().unwrap().iter().find(|f| f["name"] == "From one (for the family)").unwrap()["id"].clone();
    s.ok("stop", json!({"who": 0, "id": id}));
    std::thread::sleep(Duration::from_millis(2500));
    assert_eq!(at_home(&s.h, "one.JPG"), [("Maria".to_string(), "personal".to_string())]);
}

#[test]
fn an_invitation_never_takes_over_someone_elses_things() {
    let h = Home::new();
    let root = h.d.path().join("shared");
    fs::create_dir_all(root.join("Pictures")).unwrap();
    write(&root.join("Pictures/hers.jpg"), b"hers");
    let hub = reliquary_client::hub::Hub::start(&root.join("app"), Places::under(&root), quick()).unwrap();
    assert!(!hub.is_joined());
    hub.call("join", json!({"link": h.invite("Maria", false)})).unwrap();
    assert!(hub.is_joined());
    hub.call("add_folder", json!({"path": root.join("Pictures"), "level": "personal", "by_hand": true})).unwrap();
    let name = db::open(&h.data).unwrap().query_row("SELECT name FROM computers", [], |r| r.get::<_, String>(0)).unwrap();
    admin::disconnect(&h.data, "Maria", &name).unwrap();
    let until = |what: &str, f: &dyn Fn(&Value) -> bool| {
        let t = Instant::now();
        while !f(&hub.call("status", json!({})).unwrap()) {
            assert!(t.elapsed() < Duration::from_secs(20), "waited for {what}");
            std::thread::sleep(Duration::from_millis(40));
        }
    };
    until("the disconnection", &|s| s["state"] == "disconnected");
    let his = h.invite("José", false);
    let r = hub.call("join", json!({"link": his})).unwrap();
    assert_eq!(r["second"]["name"], "José", "he is asked about, not put in her place");
    hub.call("join", json!({"link": his, "second": true})).unwrap();
    let s = hub.call("status", json!({})).unwrap();
    assert_eq!((&s["people"][0]["person"], &s["people"][1]["person"]), (&json!("Maria"), &json!("José")));
    assert_eq!((s["people"][0]["folders"].as_array().unwrap().len(), s["people"][1]["folders"].as_array().unwrap().len()), (1, 0));
    // her own new invitation is for her
    hub.call("join", json!({"link": h.invite("Maria", true)})).unwrap();
    let s = hub.call("status", json!({})).unwrap();
    assert_eq!((&s["people"][0]["person"], &s["people"][0]["state"], s["people"].as_array().unwrap().len()), (&json!("Maria"), &json!("waiting"), 2));
}

#[test]
fn what_is_found_is_offered_once_and_every_answer_counts() {
    let s = Shared::new();
    for i in 0..2 {
        s.ok("started", json!({"who": i}));
    }
    fs::write(s.root.join("Downloads/takeout-1-001.zip"), b"not a zip at all").unwrap();
    let st = s.wait("the export", |s| s["people"][0]["found"] == 1);
    std::thread::sleep(Duration::from_millis(2500));
    assert_eq!(st["people"][1]["found"], 0, "one of them is asked, and says whose it is");
    assert_eq!(s.ok("status", json!({}))["people"][1]["found"], 0);
    let f = s.ok("findings", json!({}));
    s.ok("answer", json!({"who": 0, "ask_first": true, "answers": [{"path": f[0]["path"], "choice": "personal", "who": 1}]}));
    s.wait("a word about the damage", |s| s["people"][1]["banners"].as_array().unwrap().iter().any(|b| b["id"] == "trouble"));
    // not offered over and over, and no empty folder is left on the screen
    std::thread::sleep(Duration::from_millis(3500));
    let st = s.ok("status", json!({}));
    assert_eq!((&st["people"][0]["found"], &st["people"][1]["found"], &st["people"][1]["folders"]), (&json!(0), &json!(0), &json!([])));
    // a list that was made for him is answered from his list
    for i in 0..13 {
        s.write(&format!("Pictures/{i}.jpg"), &[i as u8; 30_000]);
    }
    s.ok("find", json!({"who": 1}));
    s.wait("his search", |s| s["people"][1]["finding"].is_null() && s["people"][1]["found"].as_u64() > Some(0));
    s.ok("answer", json!({"who": 1, "ask_first": true, "answers": [{"path": s.root.join("Pictures"), "choice": "personal", "who": 1}]}));
    s.wait("his folder", |s| s["people"][1]["folders"][0]["name"] == "Pictures");
}

/// An export is not offered again while it is being unpacked.
#[test]
fn an_export_being_unpacked_is_not_offered_again() {
    let h = Home::new();
    let mut pc = h.pc("Maria");
    pc.on_with(Tuning { busy: 1, ..quick() });
    pc.ok("join", json!({"link": h.invite("Maria", false)}));
    pc.ok("started", json!({}));
    export(&pc);
    pc.wait("it to be offered", |s| s["found"] == 1);
    let f = pc.ok("findings", json!({}));
    let e = &pc.e.as_ref().unwrap().inner;
    // as it is in the middle of a long one
    let v: Vec<PathBuf> = f[0]["path"].as_str().unwrap().lines().map(PathBuf::from).collect();
    e.progress(|l| l.busy.extend(v.clone()));
    let c = reliquary_client::index::open(&pc.root.join("app")).unwrap();
    assert!(reliquary_client::takeout::find(&Places::under(&pc.root), &reliquary_client::discover::not_offered(e, &c).unwrap()).is_empty());
    reliquary_client::index::put(&c, "findings", &json!([])).unwrap();
    std::thread::sleep(Duration::from_millis(3000));
    assert_eq!(pc.ok("findings", json!({})), json!([]));
    let r = pc.call("answer", json!({"findings": f, "answers": [{"path": f[0]["path"], "choice": "family"}]}));
    assert!(r.unwrap_err().contains("being copied already"));
    e.progress(|l| l.busy.clear());
}

#[test]
fn the_clock_speaks_for_both() {
    let s = Shared::new();
    s.write("Pictures/a.jpg", b"a");
    s.write("Documents/b.pdf", b"b");
    let a = s.add(0, "Pictures", "family");
    let b = s.add(1, "Documents", "personal");
    s.agree(0, &a);
    assert_ne!(s.ok("status", json!({}))["tray"]["text"], "Everything you added is safe.", "his report is waiting");
    s.agree(1, &b);
    s.wait("calm", |s| s["tray"]["text"] == "Everything you added is safe.");
    // new things of his, looked at only after a while
    fs::write(s.root.join("Documents/new.pdf"), b"new").unwrap();
    let mut said = vec![];
    s.wait("his new one to wait", |s| {
        if s["people"][1]["fresh"].as_u64() > Some(0) {
            assert_eq!(s["tray"]["text"], "Looking at 1 new item. The rest is safe.");
        }
        s["people"][1]["folders"][0]["pending"] == 1
    });
    said.push(s.ok("status", json!({}))["tray"]["text"].clone());
    assert_eq!(said, ["1 new item is waiting for your OK."]);
}

// ---------------------------------------------------------------- after the first relative tried it

/// A real picture, large enough to count as a photo.
fn photo(seed: u32) -> Vec<u8> {
    let mut x = seed.wrapping_mul(2654435761).wrapping_add(1);
    let img = image::RgbImage::from_fn(400, 300, |_, _| {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        image::Rgb([x as u8, (x >> 8) as u8, (x >> 16) as u8])
    });
    let mut out = std::io::Cursor::new(vec![]);
    img.write_to(&mut out, image::ImageFormat::Jpeg).unwrap();
    let v = out.into_inner();
    assert!(v.len() > 20_000, "{}", v.len());
    v
}

fn ids_of(v: &Value) -> Vec<i64> {
    v["items"].as_array().unwrap().iter().map(|x| x["id"].as_i64().unwrap()).collect()
}
fn todo_of(s: &Value) -> Vec<(String, String, bool)> {
    s["todo"].as_array().unwrap().iter().map(|t| (t["id"].as_str().unwrap().to_string(), t["screen"].as_str().unwrap().to_string(), t["first"].as_bool().unwrap())).collect()
}

#[test]
fn one_report_leads_to_the_next() {
    let mut h = Home::new();
    let pc = h.joined("Maria");
    // found together, and the largest is named first
    let mut found = vec![];
    for (name, n) in [("Slides", 9), ("Letters", 5), ("Genealogy", 2)] {
        for i in 0..n {
            pc.write(&format!("{name}/{i}.docx"), format!("{name} {i}").as_bytes());
        }
        found.push(json!({"name": name, "path": pc.root.join(name), "place": "", "count": n, "what": "", "years": "", "level": "personal", "kind": "plain"}));
    }
    let answers: Vec<Value> = found.iter().map(|f| json!({"path": f["path"], "choice": "personal"})).collect();
    pc.ok("answer", json!({"findings": found, "answers": answers, "ask_first": true}));
    let s = pc.wait("all three reports", |s| s["folders"].as_array().unwrap().iter().all(|f| f["phase"] == 1));
    let id = |name: &str| s["folders"].as_array().unwrap().iter().find(|f| f["name"] == name).unwrap()["id"].as_str().unwrap().to_string();
    let (slides, letters, genealogy) = (id("Slides"), id("Letters"), id("Genealogy"));
    // each left its word as its report became ready: the smallest was first
    let c = pc.db();
    let order: Vec<String> = c.prepare("SELECT kind FROM notices ORDER BY id").unwrap().query_map([], |r| r.get(0)).unwrap().collect::<Result<_, _>>().unwrap();
    assert_eq!(order.first(), Some(&format!("waiting-{genealogy}")), "{order:?}");
    let report = |id: &String| (id.clone(), "report".to_string(), true);
    assert_eq!(todo_of(&s), [report(&genealogy), report(&letters), report(&slides)]);
    assert_eq!(s["todo"][0]["n"], 2);
    assert!(s["folders"].as_array().unwrap().iter().all(|f| f["waiting_since"].is_i64() && f["few"] == false), "{s}");
    pc.agree(&genealogy);
    assert_eq!(todo_of(&pc.status()), [report(&letters), report(&slides)]);
    pc.agree(&slides);
    pc.agree(&letters);
    assert_eq!(pc.status()["todo"], json!([]));
    // one that adds by itself is never asked about: from looking straight to looked after
    for i in 0..3 {
        pc.write(&format!("Music/{i}.mp3"), format!("song {i}").as_bytes());
    }
    let music = json!({"name": "Music", "path": pc.root.join("Music"), "place": "", "count": 3, "what": "", "years": "", "level": "personal", "kind": "plain"});
    pc.ok("answer", json!({"findings": [music], "answers": [{"path": pc.root.join("Music"), "choice": "personal"}], "ask_first": false}));
    let t = Instant::now();
    loop {
        let s = pc.status();
        let f = s["folders"].as_array().unwrap().iter().find(|f| f["name"] == "Music").unwrap();
        assert!(f["phase"] != 1 && s["todo"] == json!([]), "{s}");
        if f["phase"] == 2 && f["already"] == 3 && f["sending"].is_null() {
            break;
        }
        assert!(t.elapsed() < Duration::from_secs(20), "{s}");
        std::thread::sleep(Duration::from_millis(10));
    }
    // out of reach: a look that cannot end is not something to wait for on screen
    h.down();
    pc.wait("to notice", |s| s["held_up"] == "offline");
    pc.write("Later/a.docx", b"later");
    let later = pc.ok("add_folder", json!({"path": pc.root.join("Later"), "level": "personal", "by_hand": true}));
    for _ in 0..30 {
        let s = pc.status();
        let f = s["folders"].as_array().unwrap().iter().find(|f| f["id"] == later).unwrap();
        assert!(f["phase"] == 0 && s["todo"] == json!([]), "{s}");
        std::thread::sleep(Duration::from_millis(50));
    }
    // within reach again, it is: the window shows the look until its report is ready
    h.up();
    pc.wait("the look to be shown", |s| s["todo"] == json!([{"id": later, "screen": "scan", "first": true, "n": 0}]));
}

#[test]
fn a_yes_covers_what_was_shown_and_no_more() {
    let h = Home::new();
    let pc = h.joined("Maria");
    for i in 0..3 {
        pc.write(&format!("Pictures/{i}.jpg"), format!("photo {i}").as_bytes());
    }
    let id = pc.add("Pictures", "family");
    let r = pc.report(&id);
    assert_eq!(r["add"], 3);
    // the look finds one more in the moment between the report and the yes
    let c = pc.db();
    c.execute(
        "INSERT INTO files(folder,rel,dir,name,size,mtime,mtime_ns,hash,state,since) VALUES(?1,'late.jpg','','late.jpg',4,1,1,?2,5,?3)",
        (&id, reliquary_common::hash_bytes(b"late"), r["as_of"].as_i64()),
    )
    .unwrap();
    let queued = || c.query_row("SELECT COUNT(*) FROM files WHERE state=7", [], |r| r.get::<_, i64>(0)).unwrap();
    let e = pc.call("accept", json!({"id": id, "as_of": r["as_of"], "expect": r["add"]})).unwrap_err();
    assert_eq!(e, "Something changed while you were looking. Here it is again.");
    assert_eq!((queued(), pc.status()["folders"][0]["phase"].as_i64()), (0, Some(1)), "nothing was sent or agreed to");
    let again = pc.report(&id);
    assert_eq!(again["add"], 4, "the next report counts it");
    // a yes says when it was given and to how many
    for a in [json!({"id": id, "as_of": again["as_of"]}), json!({"id": id, "expect": 4}), json!({"id": id})] {
        assert!(pc.call("accept", a).unwrap_err().contains("Something is missing"));
    }
    assert_eq!(queued(), 0);
    assert_eq!(pc.ok("accept", json!({"id": id, "as_of": again["as_of"], "expect": 4})), json!({"n": 4, "added": 4}));
}

#[test]
fn a_few_new_items_go_exactly_as_shown() {
    let h = Home::new();
    let pc = h.joined("Maria");
    pc.write("Pictures/1.jpg", &photo(1));
    pc.write("Pictures/2.jpg", &photo(2));
    let id = pc.add("Pictures", "family");
    assert_eq!(pc.status()["folders"][0]["few"], false, "a first report is a report");
    assert_eq!(pc.ok("few", json!({"id": id}))["too_many"], true);
    pc.agree(&id);
    for i in 3..6 {
        pc.drop_in(&format!("Pictures/{i}.jpg"), &photo(i));
    }
    assert_eq!(pc.pending(&id, 3)["few"], true);
    let s = pc.status();
    assert_eq!(s["todo"], json!([{"id": id, "screen": "few", "first": false, "n": 3}]));
    let few = pc.ok("few", json!({"id": id}));
    let shown = ids_of(&few);
    assert_eq!((&few["n"], &few["known"], &few["too_many"], &few["grid"], &few["name"], &few["level"]), (&json!(3), &json!(0), &json!(false), &json!(true), &json!("Pictures"), &json!("family")), "{few}");
    assert_eq!(few["items"].as_array().unwrap().iter().map(|x| (x["name"].as_str().unwrap(), x["tick"].as_str().unwrap(), x["known"].as_bool().unwrap())).collect::<Vec<_>>(), [("3.jpg", "go", false), ("4.jpg", "go", false), ("5.jpg", "go", false)]);
    assert_eq!(ids_of(&pc.ok("group", json!({"id": id, "sel": {"ids": shown}}))), shown, "the same ones in the same order as the large view");
    // unticked on that screen: they stay where they were, held back
    for i in &shown {
        pc.ok("hold", json!({"id": id, "file": i}));
    }
    let held = pc.ok("few", json!({"id": id, "keep": shown}));
    assert_eq!((ids_of(&held), &held["n"], &held["too_many"]), (shown.clone(), &json!(0), &json!(false)));
    assert!(held["items"].as_array().unwrap().iter().all(|x| x["tick"] == "held"), "{held}");
    assert_eq!(pc.ok("few", json!({"id": id}))["too_many"], true, "without them there is nothing to show");
    for i in &shown {
        pc.ok("put_back", json!({"id": id, "file": i}));
    }
    // a yes to two of the three
    let few = pc.ok("few", json!({"id": id}));
    assert_eq!(few["n"], 3);
    let accept = |as_of: &Value, expect: u64, only: Value| pc.call("accept", json!({"id": id, "as_of": as_of, "expect": expect, "only": only}));
    assert_eq!(accept(&few["as_of"], 2, json!(shown[..2])).unwrap(), json!({"n": 2, "added": 2}));
    pc.drop_in("Pictures/6.jpg", &photo(6));
    pc.folder(&id, "two safe and two waiting", |f| f["already"] == 4 && f["pending"] == 2 && f["sending"].is_null() && f["checking"] == 0);
    let blob = |n: u32| h.app.store.blob(&reliquary_common::hash_bytes(&photo(n))).exists();
    assert_eq!([3, 4, 5, 6].map(blob), [true, true, false, false], "the third, and one that came after, still wait");
    // one of those shown has been held back meanwhile: nothing goes
    let few = pc.ok("few", json!({"id": id}));
    let both = ids_of(&few);
    assert_eq!((both.len(), both[0]), (2, shown[2]));
    pc.ok("hold", json!({"id": id, "file": shown[2]}));
    assert!(accept(&few["as_of"], 2, json!(both)).unwrap_err().contains("changed while you were looking"));
    assert!(accept(&few["as_of"], 1, json!([shown[2]])).unwrap_err().contains("changed while you were looking"));
    // nor when one more is new than was ticked
    assert!(accept(&few["as_of"], 2, json!([both[1]])).unwrap_err().contains("changed while you were looking"));
    pc.ok("undo", json!({}));
    let few = pc.ok("few", json!({"id": id}));
    // a yes to nothing, a yes that does not say to which, and one to a first report
    assert_eq!(accept(&few["as_of"], 0, json!([])).unwrap(), json!({"n": 0, "added": 0}));
    assert!(accept(&few["as_of"], 2, json!("all")).unwrap_err().contains("Something is missing (only)"));
    pc.write("Documents/a.pdf", b"a");
    let docs = pc.add("Documents", "personal");
    let r = pc.report(&docs);
    let one = pc.ok("group", json!({"id": docs, "sel": {"sub": "."}}));
    assert!(pc.call("accept", json!({"id": docs, "as_of": r["as_of"], "expect": 1, "only": ids_of(&one)})).is_err(), "a first report is agreed to as a whole");
    std::thread::sleep(Duration::from_millis(700));
    assert_eq!([5, 6].map(blob), [false, false]);
    let s = pc.status();
    assert_eq!((&s["folders"][0]["pending"], &s["folders"][0]["already"], &s["folders"][1]["phase"]), (&json!(2), &json!(4), &json!(1)), "{s}");
    // something the family already has from someone else: shown, and not sent again
    let dad = h.joined("Dad");
    dad.write("Pictures/x.jpg", &photo(77));
    let theirs = dad.add("Pictures", "family");
    dad.agree(&theirs);
    h.show_all();
    pc.drop_in("Pictures/from dad.jpg", &photo(77));
    let t = Instant::now();
    let few = loop {
        let f = pc.ok("few", json!({"id": id}));
        if f["known"] == 1 {
            break f;
        }
        assert!(t.elapsed() < Duration::from_secs(20), "{f}");
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!((&few["n"], &few["too_many"], few["items"].as_array().unwrap().len()), (&json!(2), &json!(false), 3), "{few}");
    let known = few["items"].as_array().unwrap().iter().find(|x| x["known"] == true).unwrap();
    assert_eq!((&known["name"], &known["by"], &known["tick"]), (&json!("from dad.jpg"), &json!("Dad"), &json!("safe")));
    assert_eq!(pc.status()["folders"][0]["few"], true);
    assert_eq!(accept(&few["as_of"], 0, json!([known["id"]])).unwrap(), json!({"n": 1, "added": 0}));
    pc.folder(&id, "it to be kept under her name too", |f| f["already"] == 5 && f["pending"] == 2 && f["sending"].is_null());
    let t = Instant::now();
    while at_home(&h, "from dad.jpg") != [("Maria".to_string(), "family".to_string())] {
        assert!(t.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(50));
    }
    // more than a screenful is a report again
    for i in 10..21 {
        pc.drop_in(&format!("Pictures/more {i}.jpg"), format!("more {i}").as_bytes());
    }
    let f = pc.pending(&id, 13);
    assert_eq!(f["few"], false);
    assert_eq!(pc.ok("few", json!({"id": id}))["too_many"], true);
    // the first report that still waits comes before it
    assert_eq!(pc.status()["todo"], json!([{"id": docs, "screen": "report", "first": true, "n": 1}, {"id": id, "screen": "report", "first": false, "n": 13}]));
}

#[test]
fn what_was_just_made_safe_is_shown_until_seen() {
    let h = Home::new();
    let pc = h.joined("Maria");
    for i in 0..3 {
        pc.write(&format!("Pictures/{i}.jpg"), &photo(i));
    }
    let id = pc.add("Pictures", "family");
    let yes = |id: &str| {
        let r = pc.report(id);
        pc.ok("accept", json!({"id": id, "as_of": r["as_of"], "expect": r["add"]}));
    };
    pc.ok("pause", json!({"until": "hour"}));
    yes(&id);
    std::thread::sleep(Duration::from_millis(700));
    assert_eq!(pc.status()["done"], json!([]), "nothing is safe before the archive says so");
    pc.ok("resume", json!({}));
    let s = pc.wait("word that they are safe", |s| s["done"].as_array().unwrap().len() == 1);
    let d = &s["done"][0];
    assert_eq!((&d["folder"], &d["name"], &d["level"], &d["n"], &d["short"], &d["more_names"]), (&json!(id), &json!("Pictures"), &json!("family"), &json!(3), &json!(0), &json!(0)), "{d}");
    let ids: Vec<i64> = d["ids"].as_array().unwrap().iter().map(|x| x.as_i64().unwrap()).collect();
    assert_eq!((ids.len(), d["names"].as_array().unwrap().len()), (3, 3));
    for i in ids {
        assert!(pc.e.as_ref().unwrap().thumb("f", i, 128).is_some(), "there is a picture of each to show");
    }
    // what follows from the same folder joins it
    pc.drop_in("Pictures/3.jpg", &photo(3));
    pc.drop_in("Pictures/4.jpg", &photo(4));
    pc.pending(&id, 2);
    pc.agree(&id);
    let s = pc.wait("both in one", |s| s["done"][0]["n"] == 5);
    assert_eq!((s["done"].as_array().unwrap().len(), s["done"][0]["ids"].as_array().unwrap().len(), &s["done"][0]["more_names"]), (1, 5, &json!(2)));
    // one of three is held back after the yes: the number is what the archive confirmed,
    // and the one held back is not said to have changed or gone, because it did neither
    for i in 0..3 {
        pc.write(&format!("Album/{i}.jpg"), &photo(20 + i));
    }
    let album = pc.add("Album", "family");
    pc.ok("pause", json!({"until": "hour"}));
    yes(&album);
    let g = pc.ok("group", json!({"id": album, "sel": {"sub": "."}}));
    pc.ok("hold", json!({"id": album, "file": g["items"][0]["id"]}));
    pc.ok("resume", json!({}));
    let s = pc.wait("the album", |s| s["done"][0]["folder"] == json!(album));
    assert_eq!((&s["done"][0]["n"], &s["done"][0]["short"], s["done"].as_array().unwrap().len()), (&json!(2), &json!(0), 2), "{s}");
    assert_eq!(pc.unshown(&format!("finished-{album}")), [(format!("finished-{album}"), "2 items from Album are safe in the family archive.".to_string())]);
    // papers have no picture to show, so their names are there
    for n in ["Tax return 2020.docx", "letter.docx", "list.txt", "notes.txt"] {
        pc.write(&format!("Documents/{n}"), n.as_bytes());
    }
    let docs = pc.add("Documents", "personal");
    pc.agree(&docs);
    let s = pc.wait("the papers", |s| s["done"][0]["folder"] == json!(docs));
    let d = &s["done"][0];
    assert_eq!((&d["ids"], d["names"].as_array().unwrap().len(), &d["more_names"], &d["n"], &d["level"]), (&json!([]), 3, &json!(1), &json!(4), &json!("personal")), "{d}");
    // seen: only what was on screen goes, and only its notice
    pc.ok("seen_done", json!({"upto": 0}));
    let done = pc.status()["done"].as_array().unwrap().clone();
    assert_eq!((done.len(), pc.unshown("finished-%").len()), (3, 3));
    let at = |d: &Value| d["at"].as_i64().unwrap();
    let first = done.iter().map(at).min().unwrap();
    pc.ok("seen_done", json!({"upto": first}));
    let mut left: Vec<String> = done.iter().filter(|d| at(d) > first).map(|d| format!("finished-{}", d["folder"].as_str().unwrap())).collect();
    assert_eq!(pc.status()["done"].as_array().unwrap().len(), left.len());
    let mut notices: Vec<String> = pc.unshown("finished-%").into_iter().map(|n| n.0).collect();
    left.sort();
    notices.sort();
    assert_eq!(notices, left);
    pc.ok("seen_done", json!({"upto": done.iter().map(at).max().unwrap()}));
    assert_eq!((pc.status()["done"].clone(), pc.unshown("finished-%")), (json!([]), vec![]));
    assert!(pc.call("seen_done", json!({})).is_err());
    // a folder that adds by itself has its weekly summary, and no box
    pc.ok("set_auto", json!({"id": docs, "on": true}));
    pc.drop_in("Documents/new.docx", b"new");
    pc.folder(&docs, "it to go by itself", |f| f["already"] == 5 && f["pending"] == 0 && f["sending"].is_null());
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!((pc.status()["done"].clone(), pc.unshown("finished-%")), (json!([]), vec![]));
}

#[test]
fn waiting_is_remembered_twice_and_then_left_alone() {
    let twice = || {
        let h = Home::new();
        let pc = h.joined_with("Maria", Tuning { remind: 3, nudge: 0, settle: 0, ..quick() });
        pc.write("Pictures/a.jpg", b"a");
        let id = pc.add("Pictures", "family");
        pc.agree(&id);
        pc.drop_in("Pictures/b.jpg", b"b");
        pc.pending(&id, 1);
        assert_eq!(pc.next_waiting(2.0).expect("a notice at once"), "1 new item in Pictures is waiting for your OK.");
        let old = "1 new item in Pictures has been waiting for your OK for a week. It is not in the family archive yet. Open Family archive to look at it.";
        assert_eq!(pc.next_waiting(7.0).expect("a reminder"), old);
        assert_eq!(pc.next_waiting(10.0).expect("a second and last one"), old);
        assert_eq!(pc.next_waiting(7.0), None, "and then it is left alone");
        assert_eq!(pc.setting("reminded")["stage"], 2);
        // the organiser hears how long, not what
        let status: String = db::open(&h.data).unwrap().query_row("SELECT status FROM computers", [], |r| r.get(0)).unwrap();
        let v: Value = serde_json::from_str(&status).unwrap();
        assert!(v["waiting"] == 1 && v["waiting_secs"].as_u64() >= Some(10), "{status}");
    };
    let the_rest = || {
        let h = Home::new();
        let pc = h.joined_with("Maria", Tuning { nudge: 0, settle: 0, ..quick() });
        pc.write("Pictures/a.jpg", b"a");
        pc.write("Documents/b.pdf", b"b");
        let (p, d) = (pc.add("Pictures", "family"), pc.add("Documents", "personal"));
        pc.agree(&p);
        pc.agree(&d);
        let settle = || std::thread::sleep(Duration::from_millis(400));
        // two folders, one notice
        pc.drop_in("Pictures/new.jpg", b"new picture");
        pc.drop_in("Documents/new.pdf", b"new paper");
        pc.pending(&p, 1);
        pc.pending(&d, 1);
        settle();
        assert_eq!(pc.next_waiting(2.0).unwrap(), "2 new items in 2 folders are waiting for your OK.");
        assert_eq!(pc.unshown("waiting-%"), [], "one speaks for both");
        // a yes in between: there is nothing left to mention
        pc.drop_in("Pictures/c.jpg", b"c");
        pc.pending(&p, 2);
        settle();
        assert_eq!(pc.unshown("waiting-%").len(), 1);
        pc.agree(&p);
        pc.agree(&d);
        assert_eq!(pc.next_waiting(1.0), None);
        // everything held back: what was about to be said is not
        pc.drop_in("Pictures/e.jpg", b"e");
        let since = pc.pending(&p, 1)["waiting_since"].as_i64().unwrap();
        settle();
        let item = pc.ok("few", json!({"id": p}))["items"][0]["id"].clone();
        pc.ok("hold", json!({"id": p, "file": item}));
        assert_eq!(pc.unshown("waiting-%").len(), 1);
        assert_eq!((pc.next_waiting(1.0), pc.unshown("waiting-%")), (None, vec![]));
        assert_eq!(pc.status()["folders"][0]["waiting_since"], Value::Null);
        // put back: it has waited since then, not since it was found
        std::thread::sleep(Duration::from_millis(1100));
        let before = reliquary_client::now();
        pc.ok("put_back", json!({"id": p, "file": item}));
        let again = pc.pending(&p, 1)["waiting_since"].as_i64().unwrap();
        assert!(again >= before && again > since, "{since} {before} {again}");
        // "Not now" takes back what has not been said yet, and puts the reminder off
        pc.drop_in("Pictures/f.jpg", b"f");
        pc.pending(&p, 2);
        settle();
        assert_eq!(pc.unshown("waiting-%").len(), 1);
        pc.ok("not_now", json!({}));
        assert_eq!(pc.unshown("waiting-%"), []);
        assert!(pc.setting("reminded")["at"].as_i64() >= Some(before));
        // a folder that adds by itself has nothing waiting
        pc.agree(&p);
        pc.ok("set_auto", json!({"id": d, "on": true}));
        pc.drop_in("Documents/g.pdf", b"g");
        pc.folder(&d, "it to go by itself", |f| f["already"] == 3 && f["pending"] == 0 && f["sending"].is_null());
        assert_eq!((pc.next_waiting(1.0), pc.unshown("waiting-%")), (None, vec![]));
    };
    std::thread::scope(|s| {
        s.spawn(twice);
        s.spawn(the_rest);
    });
}

#[test]
fn a_report_nobody_agreed_to_is_mentioned() {
    let h = Home::new();
    let mut pc = h.joined_with("Maria", Tuning { nudge: 3600, ..quick() });
    pc.write("Pictures/a.jpg", b"a");
    let p = pc.add("Pictures", "family");
    let t = Instant::now();
    while pc.unshown("waiting-%").is_empty() {
        assert!(t.elapsed() < Duration::from_secs(5), "a word that the report is ready");
        std::thread::sleep(Duration::from_millis(30));
    }
    let e = pc.e.as_ref().unwrap();
    assert_eq!(e.take_notice_when(true, 0), None, "not while they are looking at it");
    assert_eq!(e.take_notice_when(false, 0), None, "nor in the hour after");
    let tail = "Nothing is sent until you say yes. Open Family archive to look.";
    pc.off();
    pc.on_with(Tuning { nudge: 0, ..quick() });
    assert_eq!(pc.e.as_ref().unwrap().take_notice_when(true, 0), None);
    assert_eq!(pc.next_waiting(2.0).unwrap(), format!("Pictures is ready to add to the family archive. {tail}"));
    pc.write("Documents/b.pdf", b"b");
    let d = pc.add("Documents", "personal");
    assert_eq!(pc.next_waiting(3.0).unwrap(), format!("Pictures and 1 more folder are ready to add to the family archive. {tail}"));
    // and once more when it has been lying there
    pc.off();
    pc.on_with(Tuning { nudge: 0, remind: 3, ..quick() });
    assert_eq!(pc.next_waiting(9.0).unwrap(), format!("Pictures and 1 more folder have been ready to add to the family archive, the first for a week. {tail}"));
    // after a yes there is nothing to say, nor about a folder left out after all
    pc.agree(&p);
    pc.ok("stop", json!({"id": d}));
    assert_eq!(pc.next_waiting(4.5), None);
    assert_eq!(pc.status()["folders"].as_array().unwrap().len(), 1);
    let row: (bool, i64) = pc.db().query_row("SELECT stopped,phase FROM folders WHERE id=?1", [&d], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    assert_eq!(row, (true, 1), "it is remembered, so that no folder around it takes it in");
}

#[test]
fn adding_without_asking_is_offered_once_it_is_earned() {
    // a folder with something in it, agreed to: that first yes does not count
    fn begin(pc: &Pc, name: &str) -> String {
        pc.write(&format!("{name}/first.jpg"), name.as_bytes());
        let id = pc.add(name, "family");
        pc.agree(&id);
        id
    }
    // one more new item in each of these folders, and a yes to each
    fn round(pc: &Pc, n: &mut u32, folders: &[(&str, &String)]) {
        *n += 1;
        for (name, _) in folders {
            pc.drop_in(&format!("{name}/{n}.jpg"), format!("{name} {n}").as_bytes());
        }
        for (_, id) in folders {
            pc.pending(id, 1);
        }
        for (_, id) in folders {
            pc.agree(id);
        }
    }
    // something new arrives and is held back instead
    fn hold_one(pc: &Pc, n: &mut u32, name: &str, id: &String) {
        *n += 1;
        pc.drop_in(&format!("{name}/not this {n}.jpg"), format!("{name} not this {n}").as_bytes());
        pc.pending(id, 1);
        let item = pc.ok("few", json!({"id": id}))["items"][0]["id"].clone();
        pc.ok("hold", json!({"id": id, "file": item}));
    }
    let main = || {
        let h = Home::new();
        let pc = h.joined_with("Maria", Tuning { earn_gap: 0, settle: 0, ..quick() });
        let (f1, f2, f3, f4) = (begin(&pc, "One"), begin(&pc, "Two"), begin(&pc, "Three"), begin(&pc, "Four"));
        let (one, two, three, four) = (("One", &f1), ("Two", &f2), ("Three", &f3), ("Four", &f4));
        let yes = |id: &String| pc.setting(&format!("yes-{id}"));
        let offer = || pc.status()["offer"].clone();
        let n = &mut 0;
        assert_eq!(yes(&f1), Value::Null);
        round(&pc, n, &[one, two, three, four]);
        round(&pc, n, &[one, two, three, four]);
        assert_eq!((&yes(&f1)["n"], &yes(&f4)["n"]), (&json!(2), &json!(2)));
        // "stop, that was a mistake" starts the count again
        assert_eq!(pc.ok("stop_sending", json!({"id": f4})), 0);
        assert_eq!(yes(&f4)["n"], 0);
        round(&pc, n, &[one, two, three, four]);
        // and so does holding something back
        hold_one(&pc, n, "Two", &f2);
        assert_eq!(yes(&f2)["n"], 0);
        round(&pc, n, &[one, three, four]);
        assert_eq!(offer(), Value::Null, "four are not five");
        round(&pc, n, &[one, two, three, four]);
        assert_eq!(offer(), json!({"id": f1, "name": "One", "level": "family", "times": 5}));
        // and so does wanting something out of the archive again
        assert_eq!(yes(&f4)["n"], 3);
        let t = Instant::now();
        while pc.call("ask_remove", json!({"id": f4})).is_err() {
            assert!(t.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(yes(&f4)["n"], 0);
        // not while something new waits
        pc.drop_in("One/waits.jpg", b"it waits");
        pc.pending(&f1, 1);
        assert_eq!(offer(), Value::Null);
        pc.agree(&f1);
        assert_eq!(offer()["times"], 6);
        // no: it stays as it is, the offer is gone, and the next one earned has its turn
        pc.ok("auto_answer", json!({"id": f1, "yes": false}));
        let s = pc.status();
        assert_eq!((&s["folders"][0]["auto"], &s["offer"]), (&json!(false), &json!({"id": f3, "name": "Three", "level": "family", "times": 5})));
        assert_eq!(pc.call("auto_answer", json!({"id": f1, "yes": true})).unwrap_err(), "That offer is no longer open.");
        assert_eq!(pc.status()["folders"][0]["auto"], false);
        // yes: what is new there goes by itself from now on
        pc.ok("auto_answer", json!({"id": f3, "yes": true}));
        assert_eq!(offer(), Value::Null);
        pc.drop_in("Three/by itself.jpg", b"by itself");
        pc.folder(&f3, "it to go by itself", |f| f["auto"] == true && f["already"] == 7 && f["pending"] == 0 && f["sending"].is_null());
        // five more yeses do not bring the first back; the second earns its own meanwhile
        for _ in 0..3 {
            round(&pc, n, &[one, two]);
        }
        assert_eq!((offer(), &yes(&f2)["n"]), (Value::Null, &json!(4)));
        round(&pc, n, &[one, two]);
        assert_eq!(offer(), json!({"id": f2, "name": "Two", "level": "family", "times": 5}));
        // seen, and then something is held back: gone for good
        pc.ok("offer_seen", json!({"id": f2}));
        assert!(yes(&f2)["seen"].as_i64() > Some(0));
        hold_one(&pc, n, "Two", &f2);
        assert_eq!((offer(), &yes(&f2)["state"], &yes(&f2)["n"]), (Value::Null, &json!("closed"), &json!(0)));
        round(&pc, n, &[one, two]);
        assert_eq!((offer(), &yes(&f1)["state"], &yes(&f2)["state"], yes(&f1)["n"].as_u64() >= Some(11)), (Value::Null, &json!("closed"), &json!("closed"), true));
    };
    // never where things land that nobody chose, or where a phone feeds the folder
    let never = || {
        let h = Home::new();
        let root = h.d.path().join("Ana");
        for f in ["Pictures/iCloud Photos/Photos", "Documents", "Stuff/Desktop", "Videos", "Downloads"] {
            fs::create_dir_all(root.join(f)).unwrap();
        }
        let places = Places { desktop: root.join("Stuff/Desktop"), ..Places::under(&root) };
        let pc = Pc { root: root.clone(), e: Some(Engine::start(&root.join("app"), places, Tuning { earn: 1, earn_gap: 0, settle: 0, ..quick() }).unwrap()) };
        pc.ok("join", json!({"link": h.invite("Ana", false)}));
        let names = ["Downloads/Saved", "Stuff", "Pictures/iCloud Photos/Photos", "Plain"];
        let ids = names.map(|n| begin(&pc, n));
        assert_eq!(pc.status()["folders"][2]["kind"], "icloud");
        let all: Vec<(&str, &String)> = names.iter().copied().zip(&ids).collect();
        round(&pc, &mut 0, &all);
        assert_eq!(pc.status()["offer"], json!({"id": ids[3], "name": "Plain", "level": "family", "times": 1}));
        pc.ok("auto_answer", json!({"id": ids[3], "yes": false}));
        assert_eq!(pc.status()["offer"], Value::Null);
        for id in &ids[..3] {
            let y = pc.setting(&format!("yes-{id}"));
            assert_eq!((&y["n"], &y["state"]), (&json!(1), &json!("")), "{y}");
            assert!(pc.call("auto_answer", json!({"id": id, "yes": true})).is_err());
        }
    };
    // a morning's worth of yeses is one
    let in_a_row = || {
        let h = Home::new();
        let pc = h.joined_with("Ben", Tuning { earn_gap: 3600, settle: 0, ..quick() });
        let id = begin(&pc, "One");
        let n = &mut 0;
        for _ in 0..5 {
            round(&pc, n, &[("One", &id)]);
        }
        assert_eq!((pc.setting(&format!("yes-{id}"))["n"].clone(), pc.status()["offer"].clone()), (json!(1), Value::Null));
    };
    std::thread::scope(|s| {
        s.spawn(main);
        s.spawn(never);
        s.spawn(in_a_row);
    });
}

#[test]
fn the_phone_is_suggested_once() {
    let h = Home::new();
    let mut pc = h.joined("Maria");
    let next = |pc: &Pc| pc.status()["phone_next"].clone();
    assert_eq!(next(&pc), false, "not before anything of the computer's own is in hand");
    pc.write("Pictures/a.jpg", b"a");
    let id = pc.add("Pictures", "family");
    assert_eq!(next(&pc), false, "not while the first report waits");
    pc.ok("pause", json!({"until": "hour"}));
    let r = pc.report(&id);
    pc.ok("accept", json!({"id": id, "as_of": r["as_of"], "expect": r["add"]}));
    let s = pc.status();
    assert_eq!((s["sending"].is_object(), &s["phone_next"]), (true, &json!(true)), "right after the yes, while it is still on its way");
    pc.ok("resume", json!({}));
    pc.folder(&id, "it to be safe", |f| f["already"] == 1 && f["sending"].is_null());
    pc.drop_in("Pictures/b.jpg", b"b");
    pc.pending(&id, 1);
    assert_eq!(next(&pc), false, "not while something waits for a yes");
    pc.agree(&id);
    assert_eq!(next(&pc), true);
    pc.ok("phone_answer", json!({}));
    assert_eq!(next(&pc), false);
    pc.off();
    pc.on();
    assert_eq!(next(&pc), false, "once, also after a restart");
    // whoever has their iPhone photos here already is not told how to get them here
    let ana = h.joined("Ana");
    ana.write("Documents/a.pdf", b"a");
    let d = ana.add("Documents", "personal");
    ana.agree(&d);
    assert_eq!(next(&ana), true);
    ana.write("Pictures/iCloud Photos/Photos/IMG_1.jpg", b"from the phone");
    let i = ana.add("Pictures/iCloud Photos/Photos", "family");
    ana.agree(&i);
    assert_eq!((ana.status()["folders"][1]["kind"].clone(), next(&ana)), (json!("icloud"), json!(false)));
    ana.ok("stop", json!({"id": i}));
    assert_eq!(next(&ana), false, "nor after they stopped it");
}

#[test]
fn iphone_photos_that_arrive_later_are_offered() {
    let h = Home::new();
    let waiting = |who: &str| {
        let mut pc = h.pc(who);
        pc.on_with(Tuning { busy: 1, ..quick() });
        pc.ok("join", json!({"link": h.invite(who, false)}));
        // from the very first list, before anything else was chosen or added
        pc.ok("icloud_wanted", json!({"on": true}));
        pc
    };
    let pc = waiting("Maria");
    // she changed her mind on "Your iPhone photos are here"
    let ana = waiting("Ana");
    ana.ok("icloud_wanted", json!({"on": false}));
    // Apple's folder is there first, and empty for a while
    for p in [&pc, &ana] {
        fs::create_dir_all(p.root.join("Pictures/iCloud Photos/Photos")).unwrap();
    }
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(pc.status()["found"], 0);
    for p in [&pc, &ana] {
        p.write("Pictures/iCloud Photos/Photos/IMG_0001.jpg", &photo(1));
    }
    pc.wait("them to be offered", |s| s["found"] == 1);
    let f = pc.ok("findings", json!({}));
    assert_eq!((&f[0]["kind"], &f[0]["name"], &f[0]["count"]), (&json!("icloud"), &json!("iPhone photos (iCloud)"), &json!(1)));
    assert_eq!(pc.e.as_ref().unwrap().take_notice_about().unwrap(), ("found".to_string(), "Your iPhone photos have arrived on this computer. Open to choose who should see them.".to_string()));
    assert_eq!(pc.setting("icloud_wanted"), Value::Null, "said once");
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!((ana.status()["found"].clone(), ana.e.as_ref().unwrap().take_notice()), (json!(0), None));
}

#[test]
fn the_contact_line_reaches_the_app_and_stays_when_offline() {
    let mut h = Home::new();
    let mut pc = h.joined("Maria");
    assert_eq!(pc.status()["contact"], "", "nothing where the organiser gave none");
    h.contact("Call  Mike on 01632 960123");
    pc.wait("the line", |s| s["contact"] == "Call Mike on 01632 960123.");
    // a computer that joins has it from the first moment, also one that waits to be confirmed
    let ana = h.joined("Ana");
    assert_eq!(ana.status()["contact"], "Call Mike on 01632 960123.");
    pc.write("Pictures/a.jpg", b"a");
    let id = pc.add("Pictures", "family");
    pc.agree(&id);
    let second = h.pc("second");
    second.ok("join", json!({"link": h.invite("Maria", true)}));
    let s = second.status();
    assert_eq!((&s["state"], &s["contact"]), (&json!("waiting"), &json!("Call Mike on 01632 960123.")));
    h.contact("Ring Mike: 01632 960123.");
    second.wait("the new line while it waits", |s| s["state"] == "waiting" && s["contact"] == "Ring Mike: 01632 960123.");
    // out of reach is when it is needed
    h.down();
    let s = pc.wait("to notice", |s| s["held_up"] == "offline");
    assert_eq!(s["contact"], "Ring Mike: 01632 960123.");
    pc.off();
    pc.on();
    assert_eq!(pc.status()["contact"], "Ring Mike: 01632 960123.");
}

#[test]
fn the_desktop_icon_is_mentioned_only_where_it_is() {
    let h = Home::new();
    let pc = h.joined("Maria");
    assert_eq!(pc.status()["desktop_icon"], false);
    fs::write(pc.root.join("Desktop/Family archive.lnk"), b"a shortcut").unwrap();
    // the disk is asked every ten seconds at most
    pc.e.as_ref().unwrap().inner.look_again();
    assert_eq!(pc.status()["desktop_icon"], true);
    fs::remove_file(pc.root.join("Desktop/Family archive.lnk")).unwrap();
    assert_eq!(pc.status()["desktop_icon"], true, "not asked again so soon");
    pc.e.as_ref().unwrap().inner.look_again();
    assert_eq!(pc.status()["desktop_icon"], false);
}

#[test]
fn what_stands_in_the_way_is_said() {
    let mut h = Home::new();
    let pc = h.joined("Maria");
    pc.wait("nothing in the way", |s| s["state"] == "ok" && s["held_up"].is_null());
    pc.ok("pause", json!({"until": "hour"}));
    assert_eq!(pc.status()["held_up"], "paused");
    pc.ok("resume", json!({}));
    assert_eq!(pc.status()["held_up"], Value::Null);
    h.down();
    pc.wait("to notice", |s| s["held_up"] == "offline");
    pc.ok("pause", json!({"until": "hour"}));
    assert_eq!(pc.status()["held_up"], "paused", "the pause is the nearer reason");
    pc.ok("resume", json!({}));
    h.up();
    pc.wait("to be back", |s| s["held_up"].is_null());
    admin::disconnect(&h.data, "Maria", &reliquary_client::platform::computer_name()).unwrap();
    pc.wait("to hear of it", |s| s["held_up"] == "disconnected");
    // a new computer of someone who has things already waits for the organiser
    let ana = h.joined("Ana");
    ana.write("Pictures/a.jpg", b"a");
    let id = ana.add("Pictures", "family");
    ana.agree(&id);
    let second = h.pc("second");
    second.ok("join", json!({"link": h.invite("Ana", true)}));
    assert_eq!(second.status()["held_up"], "unconfirmed");
}

#[test]
fn telling_names_are_asked_about_before_the_yes() {
    let h = Home::new();
    let pc = h.joined("Maria");
    for p in ["Private/a.jpg", "Private/2020/b.jpg", "Beach/c.jpg", "Beach/bank card.jpg"] {
        pc.write(&format!("Pictures/{p}"), p.as_bytes());
    }
    pc.write("Documents/passwords.txt", b"1234");
    pc.write("Documents/Bank/January.pdf", b"bank");
    let yes = |id: &str, more: Value| {
        let r = pc.ok("report", json!({"id": id}));
        let mut a = json!({"id": id, "as_of": r["as_of"], "expect": r["add"]});
        a.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        (r, pc.ok("accept", a))
    };
    let pics = pc.add("Pictures", "family");
    pc.folder(&pics, "its report", |f| f["phase"] == 1);
    let (r, a) = yes(&pics, json!({}));
    assert_eq!(r["ask"], json!([{"dir": true, "name": "Private", "n": 2}, {"dir": false, "name": "Beach/bank card.jpg", "n": 1}]));
    assert_eq!(a, json!({"ask": true}));
    assert_eq!(pc.ok("report", json!({"id": pics}))["phase"], 1, "nothing was agreed to");
    // left out: also what comes into that folder later
    assert_eq!(pc.ok("hold_doubtful", json!({"id": pics})), 3);
    assert_eq!(yes(&pics, json!({})).1["added"], 1);
    pc.folder(&pics, "the rest to be safe", |f| f["already"] == 1 && f["held"] == 3 && f["sending"].is_null());
    pc.write("Pictures/Private/later.jpg", b"later");
    pc.folder(&pics, "the later one to be held too", |f| f["held"] == 4 && f["pending"] == 0);
    // where only the organiser sees it, bank papers are what it is for; passwords are not
    let docs = pc.add("Documents", "personal");
    pc.folder(&docs, "its report", |f| f["phase"] == 1);
    let (r, _) = yes(&docs, json!({}));
    assert_eq!(r["ask"], json!([{"dir": false, "name": "passwords.txt", "n": 1}]));
    assert_eq!(yes(&docs, json!({"asked": true})).1["added"], 2, "a yes to them is a yes");
    pc.folder(&docs, "both to be safe", |f| f["already"] == 2 && f["sending"].is_null());
    // what is deleted here is still in the archive, and is still counted
    fs::remove_file(pc.root.join("Documents/Bank/January.pdf")).unwrap();
    pc.folder(&docs, "it to be counted as gone from here", |f| f["already"] == 1 && f["gone"] == 1);
    // a file that was only moved is not gone
    fs::rename(pc.root.join("Documents/passwords.txt"), pc.root.join("Documents/old.txt")).unwrap();
    pc.folder(&docs, "the move to be noticed", |f| f["already"] == 1 && f["gone"] == 1 && f["pending"] == 0 && f["checking"] == 0);
}

/// A folder, a folder inside it or one file can be kept for the organiser's
/// eyes, before or after it was sent, and no names of it are told.
#[test]
fn a_person_chooses_that_only_the_organiser_looks() {
    let h = Home::new();
    let mut pc = h.joined("Maria");
    for p in ["Bath/1.jpg", "Trip/2.jpg", "Trip/3.jpg", "secret plan/4.jpg"] {
        pc.write(&format!("Pictures/{p}"), p.as_bytes());
    }
    let id = pc.add("Pictures", "family");
    let db = || reliquary_server::db::open(&h.data).unwrap();
    let alone = || -> Vec<String> {
        db().prepare("SELECT path FROM sightings WHERE alone=1 AND removed IS NULL ORDER BY path").unwrap().query_map([], |r| r.get(0)).unwrap().map(|x| x.unwrap()).collect()
    };
    let until = |want: &[&str]| {
        for _ in 0..200 {
            if alone() == want {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("{:?} instead of {want:?}", alone());
    };
    // before anything was sent
    assert_eq!(pc.ok("alone", json!({"id": id, "dir": "Bath", "on": true})), "From now on only Mike looks over Bath, never Claude.");
    pc.ok("alone", json!({"id": id, "dir": "secret plan", "on": true}));
    pc.ok("hold", json!({"id": id, "sel": {"sub": "secret plan"}}));
    assert_eq!(pc.ok("inside", json!({"id": id, "sub": "Bath"}))["alone"], "");
    assert_eq!(pc.ok("inside", json!({"id": id, "sub": "Trip"}))["alone"], Value::Null);
    let g = pc.ok("group", json!({"id": id, "sel": {"sub": "Bath"}}));
    assert_eq!(g["items"][0]["alone"], "Bath");
    pc.agree(&id);
    until(&["Bath/1.jpg"]);
    let told: String = db().query_row("SELECT settings FROM folders", [], |r| r.get(0)).unwrap();
    assert!(!told.contains("secret") && !told.contains("Bath"), "{told}");
    // afterwards, one that is safe already
    let g = pc.ok("group", json!({"id": id, "sel": {"sub": "Trip"}}));
    let two = g["items"].as_array().unwrap().iter().find(|x| x["name"] == "2.jpg").unwrap()["id"].clone();
    pc.ok("alone", json!({"id": id, "file": two, "on": true}));
    until(&["Bath/1.jpg", "Trip/2.jpg"]);
    // what comes later
    pc.write("Pictures/Bath/5.jpg", b"5");
    pc.folder(&id, "a new one", |f| f["pending"] == 1);
    pc.agree(&id);
    until(&["Bath/1.jpg", "Bath/5.jpg", "Trip/2.jpg"]);
    // all of it, and the app says so; the single choices are still there afterwards
    review::redirect(&h.data, "Maria", "Pictures", true).unwrap();
    pc.folder(&id, "Claude", |f| f["claude"] == true);
    let said = pc.ok("alone", json!({"id": id, "dir": "", "on": true}));
    assert!(said.as_str().unwrap().ends_with("What Claude has seen already cannot be taken back."), "{said}");
    until(&["Bath/1.jpg", "Bath/5.jpg", "Trip/2.jpg", "Trip/3.jpg"]);
    pc.folder(&id, "it to be said", |f| f["claude"] == false && f["alone"] == true);
    pc.off();
    pc.on();
    assert_eq!(pc.ok("alone", json!({"id": id, "dir": "", "on": false})), "Claude may help to look over Pictures again.");
    until(&["Bath/1.jpg", "Bath/5.jpg", "Trip/2.jpg"]);
    pc.ok("alone", json!({"id": id, "file": two, "on": false}));
    until(&["Bath/1.jpg", "Bath/5.jpg"]);
    // a new computer carries the choice on
    let new = h.pc("Maria new");
    new.ok("join", json!({"link": h.invite("Maria", true)}));
    new.wait("the wait", |s| s["state"] == "waiting");
    admin::yes(&h.data, 1).unwrap();
    new.wait("to be welcomed back", |s| s["returning"] == true);
    new.ok("put_all_back", json!({}));
    new.wait("the folder", |s| s["folders"].as_array().is_some_and(|f| f.len() == 1));
    assert_eq!(new.ok("inside", json!({"id": id, "sub": "Bath"}))["alone"], "");
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert_eq!(alone()[0], "Bath/1.jpg");
}

#[test]
fn a_person_is_told_when_claude_looks_at_their_pictures() {
    let h = Home::new();
    let pc = h.joined("Maria");
    pc.write("Pictures/a.jpg", b"a");
    let pics = pc.add("Pictures", "family");
    pc.folder(&pics, "its report", |f| f["phase"] == 1 && f["claude"] == false);
    let r = pc.ok("report", json!({"id": pics}));
    pc.ok("accept", json!({"id": pics, "as_of": r["as_of"], "expect": r["add"]}));
    pc.folder(&pics, "it to be safe", |f| f["already"] == 1);
    while pc.e.as_ref().unwrap().take_notice().is_some() {}
    review::redirect(&h.data, "Maria", "Pictures", true).unwrap();
    pc.folder(&pics, "her app to know", |f| f["claude"] == true);
    assert_eq!(pc.ok("report", json!({"id": pics}))["claude"], true);
    let n = pc.e.as_ref().unwrap().take_notice().unwrap();
    assert!(n.contains("now lets Claude, a service on the internet, look over the pictures in Pictures"), "{n}");
    review::redirect(&h.data, "Maria", "Pictures", false).unwrap();
    pc.folder(&pics, "her app to know again", |f| f["claude"] == false);
    assert!(pc.e.as_ref().unwrap().take_notice().is_none(), "nothing leaves any more: nothing to tell");
}
