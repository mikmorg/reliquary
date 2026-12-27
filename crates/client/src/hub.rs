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
            t.looks = false;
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
        let have: Vec<_> = v.iter().map(|e| e.theirs()).collect();
        let dealt: Vec<_> = v.iter().map(|e| e.dealt()).collect();
        for (i, e) in v.iter().enumerate() {
            let mut d = crate::engine::Dealt::default();
            for (_, x) in dealt.iter().enumerate().filter(|(j, _)| *j != i) {
                d.done.extend(x.done.iter().cloned());
                d.failed.extend(x.failed.iter().cloned());
            }
            e.set_dealt(d);
            e.set_others(have.iter().enumerate().filter(|(j, _)| *j != i).flat_map(|(_, w)| w.clone()).collect());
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
                    // what was added on another thread, such as a copy from a phone
                    self.introduce();
                    let mut each = vec![s.clone()];
                    for e in &v[1..] {
                        each.push(e.call("status", json!({}))?);
                    }
                    // the icon by the clock speaks for everyone: the most pressing first
                    let rank = |s: &Value| ["warning", "wait", "paused", "moving", "calm"].iter().position(|k| s["tray"]["k"] == *k).unwrap_or(9);
                    let fresh = |s: &Value| s["fresh"].as_u64().unwrap_or(0);
                    // of those with nothing pressing: who has something new, then who has anything
                    let calm = |s: &Value| if fresh(s) > 0 { 0 } else if s["folders"].as_array().is_some_and(|f| !f.is_empty()) { 1 } else { 2 };
                    if let Some(x) = each.iter().min_by_key(|s| (rank(s), calm(s))) {
                        s["tray"] = x["tray"].clone();
                    }
                    let new: u64 = each.iter().map(fresh).sum();
                    if s["tray"]["k"] == "calm" && new > 0 {
                        s["tray"]["text"] = json!(crate::engine::looking_at(new));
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
                // the list is the one of whoever was shown it
                let shown = (a["who"].as_u64().unwrap_or(0) as usize).min(v.len() - 1);
                let found = v[shown].call("findings", json!({}))?;
                let list = a["answers"].as_array().cloned().unwrap_or_default();
                for (i, e) in v.iter().enumerate() {
                    let mine: Vec<&Value> = list.iter().filter(|x| x["who"].as_u64().unwrap_or(0) as usize == i || (i == shown && x["choice"] == "no")).collect();
                    if i == shown || !mine.is_empty() {
                        e.call("answer", json!({"answers": mine, "ask_first": a["ask_first"], "findings": found}))?;
                    }
                    self.introduce();
                }
                Ok(Value::Null)
            }
            // the search is the first person's, and so is what it is asked to wait for
            "icloud_wanted" => self.all()[0].call(what, a),
            "find" | "add_folder" | "usual_places" | "relocate" | "copy_phone" | "phone" | "new_computer" | "put_all_back" | "stop" => {
                self.introduce();
                let r = self.of(&a).call(what, a);
                self.introduce();
                r
            }
            _ => self.of(&a).call(what, a),
        }
    }

    fn join(&self, a: &Value) -> Result<Value, String> {
        let _one = self.joining.lock().unwrap();
        let link = a["link"].as_str().unwrap_or("");
        let v = self.all();
        // Nobody is here yet. Once somebody is, even if this computer has been
        // disconnected, an invitation is first asked whom it is for.
        if v[0].person().is_none() {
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
    /// Something to tell whoever is at this computer, if now is a good moment.
    /// `front` when the window is open in front of them. The one notice a day
    /// is the computer's, not each person's; and with two people here, a
    /// notice says whose things it is about, unless it is about the computer.
    pub fn take_notice(&self, front: bool) -> Option<Notice> {
        let v = self.all();
        let last: Vec<i64> = if v.len() > 1 { v.iter().map(|e| e.last_noticed()).collect() } else { vec![0] };
        v.iter().enumerate().find_map(|(who, e)| {
            let elsewhere = last.iter().enumerate().filter(|(i, _)| *i != who).map(|x| *x.1).max().unwrap_or(0);
            let (about, text) = e.take_notice_when(front, elsewhere)?;
            let whose = e.person().filter(|_| v.len() > 1 && !matches!(about.as_str(), "found" | "google"));
            Some(Notice { who, about, text: whose.map(|p| format!("{p}: {text}")).unwrap_or(text) })
        })
    }
    pub fn note_update_failing(&self, failing: bool) {
        for e in self.all() {
            e.note_update_failing(failing);
        }
    }
    /// Is anybody here yet?
    pub fn is_joined(&self) -> bool {
        self.all()[0].person().is_some()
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
