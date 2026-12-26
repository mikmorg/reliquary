//! The whole path, with a real server, real folders and no window:
//! joining, reviewing, sending, holding back, losing things, getting them back.
#![cfg(unix)]

use reliquary_client::discover::Places;
use reliquary_client::engine::{Engine, Tuning};
use reliquary_server::{admin, api::App, config::Config, db, jobs};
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
    fn joined(&self, who: &str) -> Pc {
        let p = self.pc(who);
        p.ok("join", json!({"link": self.invite(who, false)}));
        p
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
        self.ok("accept", json!({"id": id, "as_of": r["as_of"]}));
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
    assert_eq!(maria.status()["tray"]["text"], "Everything is safe.");
    for b in [&b"beach a"[..], b"beach b", b"loose"] {
        assert_eq!(fs::read(h.app.store.blob(&reliquary_common::hash_bytes(b))).unwrap(), b);
    }
    assert_eq!(everything(&maria.root.join("Pictures")), before);
    let kept: String = c.query_row("SELECT body FROM reports", [], |r| r.get(0)).unwrap();
    assert!(kept.contains("\"added\":3") && kept.contains("\"automatic\":false"), "{kept}");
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
    pc.ok("accept", json!({"id": id, "as_of": r["as_of"]}));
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
    pc.ok("accept", json!({"id": id, "as_of": r["as_of"]}));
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
    pc.ok("accept", json!({"id": id, "as_of": r["as_of"]}));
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
        assert!(safe == 6 || s["tray"]["text"] != "Everything is safe.", "{s}");
        safe == 6
    });
    assert_eq!(s["tray"]["text"], "Everything is safe.");
    new.write("Pictures/just now.jpg", b"perhaps still being written");
    let s = new.wait("a new file", |s| s["tray"]["text"] != "Everything is safe.");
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
    pc.ok("accept", json!({"id": docs, "as_of": r["as_of"]}));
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
    assert!(e.contains("watched already"), "{e}");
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
    pc.ok("accept", json!({"id": id, "as_of": r["as_of"]}));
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
    pc.ok("accept", json!({"id": id, "as_of": r["as_of"]}));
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
    // a folder belongs to one of them
    let e = hub.call("add_folder", json!({"who": 0, "path": root.join("Scans"), "level": "family"})).unwrap_err();
    assert!(e.contains("José's already"), "{e}");
    for i in 0..2 {
        let id = s["people"][i]["folders"][0]["id"].clone();
        let r = ok(&hub, "report", json!({"who": i, "id": id}));
        ok(&hub, "accept", json!({"who": i, "id": id, "as_of": r["as_of"]}));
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
        self.ok("accept", json!({"who": who, "id": id, "as_of": r["as_of"]}));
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
    assert_ne!(s.ok("status", json!({}))["tray"]["text"], "Everything is safe.", "his report is waiting");
    s.agree(1, &b);
    s.wait("calm", |s| s["tray"]["text"] == "Everything is safe.");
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
