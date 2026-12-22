//! Settings and past sessions, kept as json in the user's app data folder.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::agent::{Access, Kind};
use crate::core::Item;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Cfg {
    pub name: String,
    pub kind: Kind,
    pub dir: String,
    pub task: String,
    pub access: Access,
    pub cap: u32,
    pub light: bool,
    pub still: bool,
    pub flash: bool,
    /// the sidebar is open
    pub side: bool,
    /// the setup was done
    pub ready: bool,
    /// play the short start animation
    pub intro: bool,
    pub models: [String; 3],
    pub cmds: Vec<String>,
}

impl Default for Cfg {
    fn default() -> Self {
        let name = std::env::var("USERNAME").or_else(|_| std::env::var("USER"));
        Self {
            name: name.unwrap_or_else(|_| "Friend".into()),
            kind: Kind::Claude,
            dir: String::new(),
            task: String::new(),
            access: Access::Ask,
            cap: 40,
            light: false,
            still: false,
            flash: true,
            side: true,
            ready: false,
            intro: true,
            models: Default::default(),
            cmds: vec![],
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Log {
    pub at: u64,
    pub task: String,
    pub peer: String,
    pub solved: bool,
    pub items: Vec<Item>,
}

impl Log {
    pub fn markdown(&self) -> String {
        let mut s = format!("# {}\n\nWith {}\n", self.task, self.peer);
        for i in &self.items {
            if !i.text.is_empty() {
                s += &format!("\n**{}**\n\n{}\n", i.name, i.text);
            }
        }
        s
    }
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn root() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_default();
    base.join("CoDebug")
}

pub fn load() -> Cfg {
    std::fs::read(root().join("settings.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn save(c: &Cfg) {
    let _ = std::fs::create_dir_all(root());
    if let Ok(b) = serde_json::to_vec_pretty(c) {
        let _ = std::fs::write(root().join("settings.json"), b);
    }
}

pub fn keep(l: &Log) {
    let dir = root().join("sessions");
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(b) = serde_json::to_vec(l) {
        let _ = std::fs::write(dir.join(format!("{}.json", l.at)), b);
    }
}

pub fn logs() -> Vec<Log> {
    let Ok(rd) = std::fs::read_dir(root().join("sessions")) else { return vec![] };
    let mut v: Vec<Log> = rd.flatten().filter_map(|e| serde_json::from_slice(&std::fs::read(e.path()).ok()?).ok()).collect();
    v.sort_by_key(|l| std::cmp::Reverse(l.at));
    v
}

pub fn forget(at: u64) {
    let _ = std::fs::remove_file(root().join("sessions").join(format!("{at}.json")));
}
