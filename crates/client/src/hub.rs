//! The people of one computer account. Nearly always that is one person, and
//! then this only passes things on. When two people share an account, each has
//! an engine of their own: their own folders, their own connection to the
//! archive, their own choices. Nothing in the engine has to know about it.

use crate::discover::Places;
use crate::engine::{Engine, Tuning};
use crate::net;
use reliquary_common::hash_bytes;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};

pub struct Hub {
    dir: PathBuf,
    places: Places,
    tune: Tuning,
    people: RwLock<Vec<Arc<Engine>>>,
    joining: Mutex<()>,
}

/// A notice, whose it is, and what it is about.
pub struct Notice {
    pub who: usize,
    pub about: String,
    pub text: String,
}

fn dir_of(base: &Path, n: usize) -> PathBuf {
    base.join(if n == 0 { "engine".to_string() } else { format!("engine-{}", n + 1) })
}

impl Hub {
    pub fn start(dir: &Path, places: Places, tune: Tuning) -> anyhow::Result<Hub> {
        crate::log_to(dir);
        let h = Hub { dir: dir.into(), places, tune, people: Default::default(), joining: Default::default() };
        let mut v = vec![Arc::new(h.engine(0)?)];
        while dir_of(dir, v.len()).join("identity.json").exists() {
            v.push(Arc::new(h.engine(v.len())?));
        }
        *h.people.write().unwrap() = v;
        h.introduce();
        Ok(h)
    }
    fn engine(&self, n: usize) -> anyhow::Result<Engine> {
        let mut t = self.tune.clone();
        if n > 0 {
            t.research = i64::MAX / 2; // one of them looking for new things is enough
        }
        Engine::start(&dir_of(&self.dir, n), self.places.clone(), t)
    }
    fn all(&self) -> Vec<Arc<Engine>> {
        self.people.read().unwrap().clone()
    }
    fn of(&self, a: &Value) -> Arc<Engine> {
        let v = self.all();
        v.get(a["who"].as_u64().unwrap_or(0) as usize).unwrap_or(&v[0]).clone()
    }
    /// Let each know what the others watch: a folder belongs to one person.
    fn introduce(&self) {
        let v = self.all();
        if v.len() < 2 {
            return;
        }
        let have: Vec<(Vec<PathBuf>, String)> = v.iter().map(|e| (e.watched(), e.person().unwrap_or_default())).collect();
        for (i, e) in v.iter().enumerate() {
            e.set_others(have.iter().enumerate().filter(|(j, _)| *j != i).flat_map(|(_, (w, n))| w.iter().map(|p| (p.clone(), n.clone()))).collect());
        }
    }

    /// The one door for the window. `who` says whose things are meant; without
    /// it, the first person's.
    pub fn call(&self, what: &str, a: Value) -> Result<Value, String> {
        match what {
            "status" => {
                let v = self.all();
                let mut s = v[0].call("status", json!({}))?;
                if v.len() > 1 {
                    let mut each = vec![s.clone()];
                    for e in &v[1..] {
                        each.push(e.call("status", json!({}))?);
                    }
                    // the icon by the clock speaks for everyone: the most pressing first
                    let rank = |s: &Value| ["warning", "wait", "paused", "moving", "calm"].iter().position(|k| s["tray"]["k"] == *k).unwrap_or(9);
                    if let Some(x) = each.iter().min_by_key(|s| rank(s)) {
                        s["tray"] = x["tray"].clone();
                    }
                    s["people"] = json!(each);
                }
                Ok(s)
            }
            "join" => self.join(&a),
            "not_here" => {
                self.remember(a["link"].as_str().unwrap_or(""));
                Ok(Value::Null)
            }
            "pause" | "resume" => {
                for e in self.all() {
                    e.call(what, a.clone())?;
                }
                Ok(Value::Null)
            }
            "answer" if self.all().len() > 1 => {
                // each found collection says whose it is
                let v = self.all();
                let found = v[0].call("findings", json!({}))?;
                let list = a["answers"].as_array().cloned().unwrap_or_default();
                for (i, e) in v.iter().enumerate() {
                    let mine: Vec<&Value> = list.iter().filter(|x| x["who"].as_u64().unwrap_or(0) as usize == i || (i == 0 && x["choice"] == "no")).collect();
                    if i == 0 || !mine.is_empty() {
                        e.call("answer", json!({"answers": mine, "ask_first": a["ask_first"], "findings": found}))?;
                    }
                    self.introduce();
                }
                Ok(Value::Null)
            }
            "find" | "add_folder" | "usual_places" | "relocate" => {
                self.introduce();
                self.of(&a).call(what, a)
            }
            _ => self.of(&a).call(what, a),
        }
    }

    fn join(&self, a: &Value) -> Result<Value, String> {
        let _one = self.joining.lock().unwrap();
        let link = a["link"].as_str().unwrap_or("");
        let v = self.all();
        if !v[0].is_connected() {
            let r = v[0].call("join", a.clone())?;
            self.remember(link);
            return Ok(r);
        }
        let Some((url, code)) = net::parse_invite(link) else { return v[0].call("join", a.clone()) };
        let to = net::invited(&url, &code).map_err(|t| t.to_string())?;
        if let Some(e) = v.iter().find(|e| e.person().as_deref() == Some(&to.person)) {
            if e.is_connected() {
                return Err(format!("This computer already keeps {}'s things. The invitation was not used.", to.person));
            }
            let r = e.call("join", a.clone())?;
            self.remember(link);
            return Ok(r);
        }
        let here: Vec<String> = v.iter().filter_map(|e| e.person()).collect();
        if a["second"] != true {
            // nobody is added to a computer without being asked about
            return Ok(json!({"second": {"name": to.person, "here": here.join(" and "), "link": link}}));
        }
        let e = Arc::new(self.engine(v.len()).map_err(|_| "Something went wrong. Nothing was changed.".to_string())?);
        match e.call("join", json!({"link": link})) {
            Ok(mut r) => {
                r["who"] = json!(v.len());
                self.people.write().unwrap().push(e);
                self.introduce();
                self.remember(link);
                Ok(r)
            }
            Err(x) => {
                e.shut_down();
                Err(x)
            }
        }
    }

    // An invitation that came with the installer is found again at every start.
    fn seen_file(&self) -> PathBuf {
        self.dir.join("invitations-seen.json")
    }
    fn mark(link: &str) -> Option<String> {
        net::parse_invite(link).map(|(u, c)| hash_bytes(format!("{u} {c}").as_bytes()))
    }
    fn seen(&self) -> Vec<String> {
        std::fs::read(self.seen_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    fn remember(&self, link: &str) {
        let Some(m) = Self::mark(link) else { return };
        let mut v = self.seen();
        if !v.contains(&m) {
            v.push(m);
            let _ = std::fs::write(self.seen_file(), serde_json::to_vec(&v).unwrap_or_default());
        }
    }
    /// Has this one been used here, or turned away?
    pub fn is_settled(&self, link: &str) -> bool {
        Self::mark(link).is_none_or(|m| self.seen().contains(&m))
    }

    /// `f12`, `o12`: the first person's; `1f12`: the second's.
    pub fn thumb(&self, kind: &str, id: i64, side: u32) -> Option<Vec<u8>> {
        let n = kind.find(['f', 'o'])?;
        let v = self.all();
        v.get(kind[..n].parse().unwrap_or(0))?.thumb(&kind[n..], id, side)
    }
    pub fn take_notice(&self) -> Option<Notice> {
        self.all().iter().enumerate().find_map(|(who, e)| e.take_notice_about().map(|(about, text)| Notice { who, about, text }))
    }
    pub fn note_update_failing(&self, failing: bool) {
        for e in self.all() {
            e.note_update_failing(failing);
        }
    }
    pub fn server(&self) -> Option<String> {
        self.all()[0].server()
    }
    pub fn shut_down(&self) {
        for e in self.all() {
            e.shut_down();
        }
    }
}
