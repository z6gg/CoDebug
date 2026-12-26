//! Settings and past sessions, kept as json in the user's app data folder.

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::agent::{Access, Kind};
use crate::core::{Item, Role, Sort, Talk};

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cfg {
    pub name: String,
    pub kind: Kind,
    pub dir: String,
    pub task: String,
    pub access: Access,
    /// with full access: the whole PC and no project folder
    pub pc: bool,
    /// the Remote tab is open instead of Together
    pub remote: bool,
    /// there: what our agent should do, if it asks us before it acts, and if the friend may tell it things
    pub errand: String,
    pub lead: Access,
    pub talk: Talk,
    /// and when a friend's agent works here: in which folder, and what it may do
    pub share: String,
    pub guest: Access,
    /// files from others are saved without asking, or follow the access when not picked
    pub take: Option<bool>,
    /// Duobug starts as administrator
    pub admin: bool,
    /// how many messages the agents may send before they check with you, unless `endless`
    pub cap: u32,
    pub endless: bool,
    /// how many more you allow each time after that
    pub more: u32,
    /// save sessions, to read them again later
    pub keep: bool,
    pub light: bool,
    /// text and controls: small, normal or large
    pub zoom: u8,
    pub waves: bool,
    pub still: bool,
    /// notifications: they need you, your friend is there, the work is done
    #[serde(alias = "flash")]
    pub need: bool,
    pub friend: bool,
    pub done: bool,
    pub sound: bool,
    /// the sidebar is open
    pub side: bool,
    /// the setup was done
    pub ready: bool,
    /// play the start animation, and the one for closing
    pub intro: bool,
    pub outro: bool,
    /// looks for new versions by itself
    pub updates: bool,
    /// the version you put off, and the one that ran last
    pub later: String,
    pub seen: String,
    /// friends can see that we are online, and send us invites
    pub reach: bool,
    /// for each agent, empty for its own choice
    pub models: [String; 3],
    pub efforts: [String; 3],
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
            pc: true,
            remote: false,
            errand: String::new(),
            lead: Access::Edit,
            talk: Talk::Check,
            share: String::new(),
            guest: Access::Ask,
            take: None,
            admin: true,
            cap: 40,
            endless: false,
            more: 20,
            keep: true,
            light: false,
            zoom: 1,
            waves: true,
            still: false,
            need: true,
            friend: true,
            done: true,
            sound: true,
            side: true,
            ready: false,
            intro: true,
            outro: true,
            reach: true,
            updates: true,
            later: String::new(),
            seen: String::new(),
            models: Default::default(),
            efforts: Default::default(),
            cmds: vec![],
        }
    }
}

impl Cfg {
    /// The message limit, 0 for none.
    pub fn limit(&self) -> u32 {
        if self.endless { 0 } else { self.cap }
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Log {
    pub at: u64,
    pub task: String,
    /// what the user calls it, and if it stays on top
    pub name: String,
    pub pin: bool,
    pub peer: String,
    pub solved: bool,
    pub items: Vec<Item>,
    /// what it takes to go on with it, missing in sessions from before 2.2
    pub role: Option<Role>,
    pub kind: Option<Kind>,
    pub dir: String,
    pub with: Vec<With>,
    /// the other chats in it, and what the first one is called
    pub chats: Vec<Talked>,
    pub title: String,
}

/// One of several chats in a session.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Talked {
    pub id: u32,
    pub title: String,
    pub items: Vec<Item>,
}

/// Someone who was in a session: their friend id if we know it, and their agent.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct With {
    pub id: String,
    pub name: String,
    pub agent: String,
}

impl Log {
    /// Whose agent worked on whose PC.
    pub fn role(&self) -> Role {
        self.role.unwrap_or_else(|| {
            // the steps on another PC are numbered by us, and the first note tells the rest
            let far = self.items.iter().find(|i| i.sort == Sort::Step && i.id.starts_with('w')).map(|i| i.mine);
            let said = |s: &str| self.items.iter().any(|i| i.sort == Sort::Note && i.text.ends_with(s));
            match far {
                Some(true) => Role::Lead,
                Some(false) => Role::Guest,
                _ if said("let your agent in") => Role::Lead,
                _ if said("can now work on this PC") => Role::Guest,
                _ => Role::Pair,
            }
        })
    }

    /// Everyone else who was in it.
    pub fn others(&self) -> Vec<With> {
        if !self.with.is_empty() {
            return self.with.clone();
        }
        let one = |s: &str| {
            let (name, agent) = s.strip_suffix(')').and_then(|s| s.rsplit_once(" (")).unwrap_or((s, ""));
            With { name: name.into(), agent: agent.into(), ..Default::default() }
        };
        self.peer.split(", ").filter(|s| !s.is_empty()).map(one).collect()
    }

    pub fn title(&self) -> &str {
        if self.name.is_empty() { &self.task } else { &self.name }
    }

    pub fn markdown(&self) -> String {
        let mut s = format!("# {}\n\nWith {}\n", self.title(), self.peer);
        let mut put = |all: &[Item]| {
            for i in all.iter().filter(|i| !i.text.is_empty()) {
                let to = i.to.as_ref().map_or(String::new(), |t| format!(" to {}", t.1));
                s += &format!("\n**{}{to}**\n\n{}\n", i.name, i.text);
            }
        };
        put(&self.items);
        for c in &self.chats {
            put(&[Item::new(true, Sort::Note, "Chat", &c.title)]);
            put(&c.items);
        }
        s
    }
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub fn root() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_default();
    let (dir, old) = (base.join("Duobug"), base.join("CoDebug"));
    // the name before 2.0. While that version is still open its folder can't be moved, so both use it
    if !dir.exists() && old.exists() && std::fs::rename(&old, &dir).is_err() {
        return old;
    }
    dir
}

/// Written next to it first, so a crash in between can't leave half a file.
fn put(f: PathBuf, b: Vec<u8>) {
    static one: Mutex<()> = Mutex::new(());
    let _one = one.lock();
    let new = f.with_extension("new");
    if std::fs::write(&new, b).is_ok() {
        let _ = std::fs::rename(new, f);
    }
}

pub fn load() -> Cfg {
    std::fs::read(root().join("settings.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn save(c: &Cfg) {
    let _ = std::fs::create_dir_all(root());
    if let Ok(b) = serde_json::to_vec_pretty(c) {
        put(root().join("settings.json"), b);
    }
}

pub fn keep(l: &Log) {
    let dir = root().join("sessions");
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(b) = serde_json::to_vec(l) {
        put(dir.join(format!("{}.json", l.at)), b);
    }
}

/// Saves how a session stands now. Its name and its place on top were given in the sidebar meanwhile.
pub fn record(mut l: Log) {
    let f = root().join("sessions").join(format!("{}.json", l.at));
    if let Some(old) = std::fs::read(f).ok().and_then(|b| serde_json::from_slice::<Log>(&b).ok()) {
        (l.name, l.pin) = (old.name, old.pin);
    }
    keep(&l);
}

pub fn logs() -> Vec<Log> {
    let Ok(rd) = std::fs::read_dir(root().join("sessions")) else { return vec![] };
    let mut v: Vec<Log> = rd.flatten().filter_map(|e| serde_json::from_slice(&std::fs::read(e.path()).ok()?).ok()).collect();
    order(&mut v);
    v
}

/// Pinned ones first, then the newest.
pub fn order(v: &mut [Log]) {
    v.sort_by_key(|l| std::cmp::Reverse((l.pin, l.at)));
}

pub fn forget(at: u64) {
    let _ = std::fs::remove_file(root().join("sessions").join(format!("{at}.json")));
}
