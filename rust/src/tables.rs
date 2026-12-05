//! Word lists and patterns exported from the Python modules (rust/data/*.json),
//! so the Rust port reads exactly the same phrases.

use crate::pyre::Re;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub struct Table {
    raw: serde_json::Map<String, Value>,
    sets: HashMap<String, HashSet<String>>,
    res: HashMap<String, Arc<Re>>,
}

impl Table {
    pub fn load(text: &str) -> Table {
        let raw: serde_json::Map<String, Value> = serde_json::from_str(text).expect("table json");
        let mut sets = HashMap::new();
        let mut res = HashMap::new();
        for (key, value) in &raw {
            match value {
                Value::Array(items) if items.iter().all(|v| v.is_string()) => {
                    sets.insert(key.clone(), items.iter().filter_map(|v| v.as_str().map(String::from)).collect());
                }
                Value::Object(map) if map.contains_key("__re__") => {
                    let pattern = map["__re__"].as_str().unwrap_or("");
                    let icase = map.get("i").and_then(|v| v.as_bool()).unwrap_or(false);
                    res.insert(key.clone(), Arc::new(Re::new(pattern, icase)));
                }
                _ => {}
            }
        }
        Table { raw, sets, res }
    }

    /// Membership in an exported set, tuple or list of strings.
    pub fn has(&self, name: &str, value: &str) -> bool {
        self.sets.get(name).map(|s| s.contains(value)).unwrap_or(false)
    }
    pub fn set(&self, name: &str) -> &HashSet<String> {
        self.sets.get(name).unwrap_or_else(|| panic!("no set {name}"))
    }
    /// The list in its original order.
    pub fn list(&self, name: &str) -> Vec<String> {
        match self.raw.get(name) {
            Some(Value::Array(items)) => items.iter().filter_map(|v| v.as_str().map(String::from)).collect(),
            _ => panic!("no list {name}"),
        }
    }
    pub fn value(&self, name: &str) -> &Value { self.raw.get(name).unwrap_or_else(|| panic!("no value {name}")) }
    pub fn s(&self, name: &str) -> &str { self.value(name).as_str().unwrap_or("") }
    pub fn re(&self, name: &str) -> &Re { self.res.get(name).unwrap_or_else(|| panic!("no pattern {name}")) }
    /// A word -> string table.
    pub fn map_s(&self, name: &str, key: &str) -> Option<String> {
        self.value(name).get(key).and_then(|v| v.as_str()).map(String::from)
    }
    /// A word -> number table.
    pub fn map_i(&self, name: &str, key: &str) -> Option<i64> {
        self.value(name).get(key).and_then(|v| v.as_i64())
    }
    /// Keys of an object table, in their original order.
    pub fn keys(&self, name: &str) -> Vec<String> {
        self.value(name).as_object().map(|m| m.keys().cloned().collect()).unwrap_or_default()
    }
}

#[macro_export]
macro_rules! table {
    ($name:ident, $file:literal) => {
        static $name: once_cell::sync::Lazy<$crate::tables::Table> =
            once_cell::sync::Lazy::new(|| $crate::tables::Table::load(include_str!(concat!("../data/", $file))));
    };
}
