//! The promise behind "safe at home": whatever the server confirmed is still
//! there, whole, after the server is killed at any moment. The real program is
//! killed with SIGKILL while several computers send.

use reliquary_common::hash_bytes;
use reliquary_server::{admin, store::Store};
use reqwest::blocking::Client;
use serde_json::{Value, json};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn b64(s: &str) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut o = String::new();
    for c in s.as_bytes().chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..=c.len() {
            o.push(A[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    o
}

struct Server(Child);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill(); // SIGKILL: no chance to tidy up
        let _ = self.0.wait();
    }
}

#[test]
fn what_was_confirmed_survives_kill_9() {
    let d = tempfile::tempdir().unwrap();
    let data = d.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let url = format!("http://127.0.0.1:{port}");
    admin::init(&data, &url, "Mike").unwrap();
    let toml = data.join("reliquary.toml");
    let t = std::fs::read_to_string(&toml).unwrap().replace("127.0.0.1:8460", &format!("127.0.0.1:{port}")).replace("keep_free_gb = 50", "keep_free_gb = 0");
    std::fs::write(&toml, t).unwrap();
    let start = || Server(Command::new(env!("CARGO_BIN_EXE_reliquary")).arg("--data").arg(&data).arg("serve").stderr(Stdio::null()).spawn().unwrap());
    let server = Mutex::new(Some(start()));
    let http = Client::builder().timeout(Duration::from_secs(5)).build().unwrap();
    let ready = || {
        for _ in 0..200 {
            if http.get(format!("{url}/health")).send().is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("server did not start");
    };
    ready();
    let mut tokens = vec![];
    for who in ["Maria", "Dad", "Jo"] {
        let link = admin::invite(&data, who, false).unwrap();
        let code = link.split("/join/").nth(1).unwrap().split_whitespace().next().unwrap().to_string();
        let j: Value = http.post(format!("{url}/api/v1/join")).json(&json!({"code": code, "computer": "x", "os": "y", "version": "0"})).send().unwrap().json().unwrap();
        let token = j["token"].as_str().unwrap().to_string();
        let f = json!({"id": who, "name": who, "path": "/x", "level": "family"});
        assert!(http.put(format!("{url}/api/v1/folders/{who}")).bearer_auth(&token).json(&f).send().unwrap().status().is_success());
        tokens.push((who, token));
    }

    let confirmed = Arc::new(Mutex::new(Vec::<(String, Vec<u8>)>::new()));
    let stop = AtomicBool::new(false);
    let n = AtomicU64::new(0);
    let kills = 25;
    std::thread::scope(|s| {
        for (who, token) in &tokens {
            let (http, url, confirmed, stop, n) = (&http, &url, confirmed.clone(), &stop, &n);
            s.spawn(move || {
                while !stop.load(Relaxed) {
                    // some content is the same for everyone, to meet in the middle
                    let k = n.fetch_add(1, Relaxed) / 2;
                    let body: Vec<u8> = (0..40_000u64 + k * 37 % 90_000).map(|i| ((i * 31 + k * 101) >> 3) as u8).collect();
                    let h = hash_bytes(&body);
                    let go = || -> Option<()> {
                        let r = http.post(format!("{url}/api/v1/uploads")).bearer_auth(token).header("Upload-Length", body.len()).header("Upload-Metadata", format!("hash {}", b64(&h))).send().ok()?;
                        if r.status() == 201 {
                            let loc = r.headers()["location"].to_str().ok()?.to_string();
                            let off: usize = http.head(format!("{url}{loc}")).bearer_auth(token).send().ok()?.headers().get("upload-offset")?.to_str().ok()?.parse().ok()?;
                            let r = http.patch(format!("{url}{loc}")).bearer_auth(token).header("Upload-Offset", off).header("Content-Type", "application/offset+octet-stream").body(body[off..].to_vec()).send().ok()?;
                            r.status().is_success().then_some(())?;
                        }
                        let q = json!({"folder": who, "items": [{"path": format!("{k}.bin"), "hash": h, "size": body.len(), "mtime": 1}]});
                        let a: Value = http.post(format!("{url}/api/v1/sightings")).bearer_auth(token).json(&q).send().ok()?.json().ok()?;
                        (a["safe"][0] == json!(h)).then_some(())
                    };
                    for _ in 0..200 {
                        if go().is_some() {
                            confirmed.lock().unwrap().push((h.clone(), body.clone()));
                            break;
                        }
                        if stop.load(Relaxed) {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(15));
                    }
                }
            });
        }
        for i in 0..kills {
            std::thread::sleep(Duration::from_millis(60 + i * 37 % 240));
            *server.lock().unwrap() = None;
            *server.lock().unwrap() = Some(start());
            ready();
        }
        stop.store(true, Relaxed);
    });
    drop(server);
    let confirmed = confirmed.lock().unwrap();
    assert!(confirmed.len() > 50, "only {} were confirmed; the test proves little", confirmed.len());
    let store = Store::open(&data).unwrap();
    for (h, body) in confirmed.iter() {
        assert!(std::fs::read(store.blob(h)).is_ok_and(|b| &b == body), "{h} was confirmed and is not there");
    }
    assert!(admin::verify(&data, false).unwrap().contains("0 wrong"));
    println!("{} confirmed files whole after {kills} kills", confirmed.len());
}
