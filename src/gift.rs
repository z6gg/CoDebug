//! Files handed from one PC to another during a session. They go in small pieces over the line of
//! the session, and only a few are on their way at once, so what is said meanwhile is not held up.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};

use data_encoding::BASE64;
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc::UnboundedSender;

use crate::desktop;

const bit: usize = 128 * 1024;
const ahead: u64 = 8 * bit as u64;
/// how many offers of one person can wait for an answer
pub const most: usize = 12;

/// What the two PCs tell each other about one gift.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Note {
    /// `many` is for several things at once, which get a folder of their own
    Offer { name: String, many: bool, files: u32, size: u64 },
    Answer(bool),
    /// the next file, by its path in what is given
    File(String),
    /// a piece of it
    Bit(String),
    /// this much is written
    Got(u64),
    End,
    Saved,
    /// from whoever gave it (true) or got it
    Stop(bool, String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// looking at what is in it
    Count,
    Asked,
    Going,
    Saved,
    Declined,
    Stopped(String),
}

/// One gift, as the app shows it.
#[derive(Clone, Debug)]
pub struct Gift {
    pub key: Key,
    pub who: String,
    pub name: String,
    pub many: bool,
    pub files: u32,
    pub size: u64,
    pub done: u64,
    pub step: Step,
    /// where it is on this PC
    pub path: PathBuf,
}

impl Gift {
    pub fn new(key: Key, name: &str) -> Self {
        let name = name.to_owned();
        Self { key, name, who: String::new(), many: false, files: 0, size: 0, done: 0, step: Step::Count, path: PathBuf::new() }
    }
}

/// Ours or theirs, whose PC is at the other end, and its number.
pub type Key = (bool, u32, u64);

pub enum Ev {
    Tell(Key, Note),
    Size(Key, u32, u64),
    Done(Key, u64),
    Saved(Key, PathBuf),
    Fail(Key, String),
}

/// The threads that read and write. Dropping one ends its thread, which cleans up after itself.
#[derive(Default)]
pub struct Work(HashMap<Key, Sender<Note>>);

impl Work {
    pub fn give(&mut self, key: Key, all: Vec<PathBuf>, name: String, ev: UnboundedSender<Ev>) {
        let (tx, rx) = channel();
        self.0.insert(key, tx);
        std::thread::spawn(move || {
            if let Err(why) = send(key, &all, name, &rx, &ev) {
                let _ = ev.send(Ev::Fail(key, why));
            }
        });
    }

    pub fn take(&mut self, g: &Gift, dir: PathBuf, ev: UnboundedSender<Ev>) {
        let (tx, rx) = channel();
        let (key, size) = (g.key, g.size);
        let name = if g.many { format!("Files from {}", g.who) } else { g.name.clone() };
        self.0.insert(key, tx);
        std::thread::spawn(move || {
            let e = match receive(key, &dir, &tame(&name), size, &rx, &ev) {
                Ok(p) => Ev::Saved(key, p),
                Err(why) => Ev::Fail(key, why),
            };
            let _ = ev.send(e);
        });
    }

    pub fn tell(&self, key: Key, n: Note) {
        if let Some(t) = self.0.get(&key) {
            let _ = t.send(n);
        }
    }

    pub fn has(&self, key: Key) -> bool {
        self.0.contains_key(&key)
    }

    pub fn drop(&mut self, key: Key) {
        self.0.remove(&key);
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }
}

/// Every file in it, with the name it gets on the other side. Links are left out.
fn walk(at: &Path, name: String, out: &mut Vec<(PathBuf, String, u64)>) -> std::io::Result<()> {
    let m = fs::symlink_metadata(at)?;
    if m.is_file() {
        out.push((at.into(), name, m.len()));
    } else if m.is_dir() {
        for e in fs::read_dir(at)? {
            let e = e?;
            let part = e.file_name().to_string_lossy().into_owned();
            walk(&e.path(), if name.is_empty() { part } else { format!("{name}/{part}") }, out)?;
        }
    }
    Ok(())
}

fn send(key: Key, all: &[PathBuf], name: String, rx: &Receiver<Note>, ev: &UnboundedSender<Ev>) -> Result<(), String> {
    let gone = "It was stopped";
    let tell = |n: Note| ev.send(Ev::Tell(key, n)).map_err(|_| gone.to_owned());
    let many = all.len() > 1;
    let mut list = vec![];
    for a in all {
        let part = a.file_name().unwrap_or_default().to_string_lossy().into_owned();
        walk(a, if many { part } else { String::new() }, &mut list).map_err(|e| format!("Could not read it: {e}"))?;
    }
    if list.is_empty() {
        return Err("There are no files in it".into());
    }
    let size = list.iter().map(|f| f.2).sum();
    let files = list.len() as u32;
    let _ = ev.send(Ev::Size(key, files, size));
    tell(Note::Offer { name, many, files, size })?;
    // a no ends this thread
    while !matches!(rx.recv().map_err(|_| gone)?, Note::Answer(true)) {}

    let (mut sent, mut got) = (0u64, 0u64);
    let mut buf = vec![0u8; bit];
    for (path, name, len) in list {
        let bad = |e: std::io::Error| format!("Could not read {}: {e}", path.file_name().unwrap_or_default().to_string_lossy());
        // not more than was offered, even if it grew since
        let mut f = File::open(&path).map_err(bad)?.take(len);
        tell(Note::File(name))?;
        loop {
            let n = f.read(&mut buf).map_err(bad)?;
            if n == 0 {
                break;
            }
            sent += n as u64;
            tell(Note::Bit(BASE64.encode(&buf[..n])))?;
            while sent - got > ahead {
                if let Note::Got(n) = rx.recv().map_err(|_| gone)? {
                    got = n.min(sent);
                }
            }
            let _ = ev.send(Ev::Done(key, got));
        }
    }
    tell(Note::End)?;
    while let Ok(n) = rx.recv() {
        if let Note::Got(n) = n {
            let _ = ev.send(Ev::Done(key, n));
        }
    }
    Ok(())
}

/// A name from another PC, made safe for this one.
fn tame(name: &str) -> String {
    let s: String = name.chars().map(|c| if desktop::odd(c) { '_' } else { c }).take(120).collect();
    let s = s.trim().trim_end_matches(['.', ' ']);
    let stem = s.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT"));
    if s.is_empty() || device { format!("_{s}") } else { s.to_owned() }
}

/// A place that is still free: a, a (2), a (3)
fn free(dir: &Path, name: &str) -> PathBuf {
    let (stem, end) = match name.rsplit_once('.') {
        Some((a, b)) if !a.is_empty() && b.len() < 9 => (a, format!(".{b}")),
        _ => (name, String::new()),
    };
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    (2..).map(|n| dir.join(format!("{stem} ({n}){end}"))).find(|p| !p.exists()).unwrap_or(first)
}

/// Half a gift is of no use to anyone.
struct Half(PathBuf);

impl Drop for Half {
    fn drop(&mut self) {
        let _ = if self.0.is_dir() { fs::remove_dir_all(&self.0) } else { fs::remove_file(&self.0) };
    }
}

fn receive(
    key: Key,
    dir: &Path,
    name: &str,
    size: u64,
    rx: &Receiver<Note>,
    ev: &UnboundedSender<Ev>,
) -> Result<PathBuf, String> {
    let bad = |e: std::io::Error| format!("Could not save it: {e}");
    fs::create_dir_all(dir).map_err(bad)?;
    let half = Half(free(dir, &format!("{name}.part")));
    let mut now: Option<File> = None;
    let mut done = 0u64;
    loop {
        match rx.recv().map_err(|_| "It was stopped")? {
            Note::File(path) => {
                let mut at = half.0.clone();
                for part in path.split('/').filter(|p| !p.is_empty()) {
                    at.push(tame(part));
                }
                let up = at.parent().unwrap_or(dir).to_owned();
                fs::create_dir_all(&up).map_err(bad)?;
                let at = free(&up, &at.file_name().unwrap_or_default().to_string_lossy());
                now = Some(File::create_new(&at).map_err(bad)?);
                desktop::mark(&at);
            }
            Note::Bit(s) => {
                let b = BASE64.decode(s.as_bytes()).map_err(|_| "It came in broken")?;
                done += b.len() as u64;
                if done > size {
                    return Err("It is bigger than what was offered".into());
                }
                now.as_mut().ok_or("It came in broken")?.write_all(&b).map_err(bad)?;
                let _ = ev.send(Ev::Tell(key, Note::Got(done)));
                let _ = ev.send(Ev::Done(key, done));
            }
            Note::End => break,
            _ => {}
        }
    }
    drop(now);
    let to = free(dir, name);
    fs::rename(&half.0, &to).map_err(bad)?;
    Ok(to)
}

/// 812 KB, 3.4 MB
pub fn human(n: u64) -> String {
    match n {
        0..1000 => format!("{n} bytes"),
        1000..1_000_000 => format!("{} KB", n / 1000),
        1_000_000..1_000_000_000 => format!("{:.1} MB", n as f64 / 1e6),
        _ => format!("{:.1} GB", n as f64 / 1e9),
    }
}

/// How the app calls what is given: its name, or how many things it is.
pub fn title(all: &[PathBuf]) -> String {
    match all {
        [one] => one.file_name().unwrap_or(one.as_os_str()).to_string_lossy().into_owned(),
        _ => format!("{} items", all.len()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_from_elsewhere_are_harmless() {
        for (raw, safe) in [("a.txt", "a.txt"), ("..", "_"), ("nul.txt", "_nul.txt"), ("a/b", "a_b"), ("  ", "_"), ("com1", "_com1")] {
            assert_eq!(tame(raw), safe, "{raw}");
        }
        assert!(!tame("..\\..\\x").contains('\\') || !cfg!(windows));
        assert_eq!((human(812), human(812_400), human(3_400_000)), ("812 bytes".into(), "812 KB".into(), "3.4 MB".into()));
    }

    #[test]
    fn more_than_offered_is_not_kept() {
        let dir = std::env::temp_dir().join(format!("duobug-gift-{}", std::process::id()));
        let (tx, rx) = channel();
        let (ev, _keep) = tokio::sync::mpsc::unbounded_channel();
        for n in [Note::File("../../x".into()), Note::Bit(BASE64.encode(b"12345"))] {
            tx.send(n).unwrap();
        }
        assert!(receive((false, 1, 1), &dir, "x", 4, &rx, &ev).unwrap_err().contains("bigger"));
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        fs::remove_dir_all(dir).unwrap();
    }
}
