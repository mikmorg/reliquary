//! What a person wants looked over by the organiser alone, never by a service
//! on the internet. It travels like what is held back: as hashes, never as
//! names. The computer and the server read it with the same code.

use crate::hash_bytes;
use serde_json::{Value, json};
use std::collections::HashSet;

/// How a folder or file is told: its path within the watched folder, which
/// itself is "".
pub fn mark(rel: &str) -> String {
    hash_bytes(format!("alone:{rel}").as_bytes())
}

#[derive(Default, Debug, PartialEq, Eq)]
pub struct Alone {
    pub marks: HashSet<String>,
    /// Single files by their content too, so that moving one changes nothing.
    pub hashes: HashSet<String>,
}

impl Alone {
    pub fn read(v: &Value) -> Alone {
        let set = |k: &str| v[k].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect();
        Alone { marks: set("marks"), hashes: set("hashes") }
    }
    pub fn write(&self) -> Value {
        json!({"marks": self.marks, "hashes": self.hashes})
    }
    pub fn is_empty(&self) -> bool {
        self.marks.is_empty() && self.hashes.is_empty()
    }
    pub fn whole(&self) -> bool {
        self.marks.contains(&mark(""))
    }
    /// The nearest folder around `rel`, itself not included, that was chosen.
    pub fn above<'a>(&self, rel: &'a str) -> Option<&'a str> {
        if self.marks.is_empty() {
            return None;
        }
        let mut up = rel;
        while !up.is_empty() {
            up = up.rsplit_once('/').map_or("", |x| x.0);
            if self.marks.contains(&mark(up)) {
                return Some(up);
            }
        }
        None
    }
    /// Chosen by itself, not for a folder around it.
    pub fn itself(&self, rel: &str, hash: Option<&str>) -> bool {
        hash.is_some_and(|h| self.hashes.contains(h)) || (!self.marks.is_empty() && self.marks.contains(&mark(rel)))
    }
    pub fn covers(&self, rel: &str, hash: &str) -> bool {
        self.itself(rel, Some(hash)) || self.above(rel).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_folder_covers_what_is_in_it_and_not_its_neighbours() {
        let a = Alone { marks: [mark("Trip/Bath"), mark("x.jpg")].into(), hashes: ["h".to_string()].into() };
        assert_eq!(Alone::read(&a.write()), a);
        for (rel, hash, yes) in [
            ("Trip/Bath/1.jpg", "", true), ("Trip/Bath/Deep/1.jpg", "", true), ("x.jpg", "", true), ("moved.jpg", "h", true),
            ("Trip/Bathroom/1.jpg", "", false), ("Trip/1.jpg", "", false), ("y/x.jpg", "", false),
        ] {
            assert_eq!(a.covers(rel, hash), yes, "{rel}");
        }
        assert!(!a.whole() && Alone { marks: [mark("")].into(), ..Default::default() }.covers("any/thing.jpg", ""));
        assert!(!Alone::read(&Value::Null).covers("a", "b"));
    }
}
