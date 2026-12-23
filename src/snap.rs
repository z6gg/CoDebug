//! Remembers the project's text files when a session starts, so changes can be
//! shown and undone without needing git.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use similar::{ChangeTag, TextDiff};

const max_file: u64 = 512 * 1024;
const max_files: usize = 6000;
const max_total: usize = 64 * 1024 * 1024;

type Stamp = (u64, Option<SystemTime>);

#[derive(Default)]
pub struct Snap {
    dir: PathBuf,
    files: BTreeMap<String, (Stamp, String)>,
    // paths we saw but did not keep, so they are not reported as new
    skipped: std::collections::HashSet<String>,
}

#[derive(Clone)]
pub struct Change {
    pub path: String,
    pub add: usize,
    pub del: usize,
    pub fresh: bool,
    pub gone: bool,
    pub rows: Arc<Vec<Row>>,
    stamp: Stamp,
}

impl Change {
    /// The same state of the same file.
    pub fn same(&self, o: &Self) -> bool {
        self.path == o.path && self.stamp == o.stamp && self.gone == o.gone
    }
}

#[derive(Clone)]
pub struct Row {
    pub tag: char,
    pub n: usize,
    pub text: String,
}

fn walk(dir: &Path) -> impl Iterator<Item = (String, PathBuf, Stamp)> + '_ {
    ignore::WalkBuilder::new(dir)
        .hidden(false)
        .require_git(false)
        .filter_entry(|e| !matches!(e.file_name().to_str(), Some(".git" | "node_modules" | "target" | ".venv" | "__pycache__")))
        .build()
        .flatten()
        .filter(|e| e.file_type().is_some_and(|t| t.is_file()))
        .filter_map(move |e| {
            let m = e.metadata().ok()?;
            let rel = e.path().strip_prefix(dir).ok()?.to_string_lossy().replace('\\', "/");
            Some((rel, e.path().to_path_buf(), (m.len(), m.modified().ok())))
        })
}

fn read(p: &Path, len: u64) -> Option<String> {
    if len > max_file {
        return None;
    }
    std::fs::read_to_string(p).ok()
}

impl Snap {
    pub fn take(dir: &Path) -> Self {
        let mut s = Self { dir: dir.into(), ..Default::default() };
        let mut total = 0;
        for (rel, p, st) in walk(dir) {
            let text = (s.files.len() < max_files && total < max_total).then(|| read(&p, st.0)).flatten();
            match text {
                Some(t) => {
                    total += t.len();
                    s.files.insert(rel, (st, t));
                }
                None => {
                    s.skipped.insert(rel);
                }
            }
        }
        s
    }

    pub fn changes(&self) -> Vec<Change> {
        self.update(&[])
    }

    /// The same, but only compares files that are not as they were in `last`.
    pub fn update(&self, last: &[Change]) -> Vec<Change> {
        let last: BTreeMap<&str, &Change> = last.iter().map(|c| (c.path.as_str(), c)).collect();
        let mut out: Vec<Change> = vec![];
        let mut seen = std::collections::HashSet::new();
        for (rel, p, st) in walk(&self.dir) {
            seen.insert(rel.clone());
            if let Some(c) = last.get(rel.as_str()).filter(|c| !c.gone && c.stamp == st) {
                out.push((*c).clone());
                continue;
            }
            match self.files.get(&rel) {
                Some((old, _)) if *old == st => {}
                Some((_, old)) => {
                    if let Some(new) = read(&p, st.0).filter(|n| n != old) {
                        out.push(Change { stamp: st, ..diff(rel, old, &new) });
                    }
                }
                None if self.skipped.contains(&rel) => {}
                None => {
                    if let Some(new) = read(&p, st.0) {
                        out.push(Change { fresh: true, stamp: st, ..diff(rel, "", &new) });
                    }
                }
            }
        }
        for (rel, (_, old)) in &self.files {
            if !seen.contains(rel) && !self.dir.join(rel).exists() {
                let was = last.get(rel.as_str()).filter(|c| c.gone).map(|c| (*c).clone());
                out.push(was.unwrap_or_else(|| Change { gone: true, ..diff(rel.clone(), old, "") }));
            }
        }
        out.sort_by(|a, b| a.path.cmp(&b.path));
        out
    }

    pub fn undo(&self, c: &Change) -> std::io::Result<()> {
        let p = self.dir.join(&c.path);
        match self.files.get(&c.path) {
            Some((_, old)) => {
                if let Some(d) = p.parent() {
                    std::fs::create_dir_all(d)?;
                }
                std::fs::write(p, old)
            }
            None => std::fs::remove_file(p),
        }
    }
}

fn diff(path: String, old: &str, new: &str) -> Change {
    let d = TextDiff::from_lines(old, new);
    let (mut add, mut del, mut rows) = (0, 0, vec![]);
    for (g, ops) in d.grouped_ops(3).iter().enumerate() {
        if g > 0 {
            rows.push(Row { tag: '~', n: 0, text: String::new() });
        }
        for op in ops {
            for c in d.iter_changes(op) {
                let (tag, n) = match c.tag() {
                    ChangeTag::Insert => ('+', c.new_index()),
                    ChangeTag::Delete => ('-', c.old_index()),
                    ChangeTag::Equal => (' ', c.new_index()),
                };
                add += (tag == '+') as usize;
                del += (tag == '-') as usize;
                rows.push(Row { tag, n: n.unwrap_or(0) + 1, text: c.value().trim_end().replace('\t', "    ") });
            }
        }
    }
    Change { path, add, del, fresh: false, gone: false, rows: Arc::new(rows), stamp: (0, None) }
}

impl Change {
    pub fn patch(&self) -> String {
        let mut s = format!("{}\n", self.path);
        for r in self.rows.iter() {
            s += &if r.tag == '~' { "...\n".into() } else { format!("{}{}\n", r.tag, r.text) };
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sees_and_undoes_changes() {
        let d = std::env::temp_dir().join(format!("cd-snap-{}", std::process::id()));
        std::fs::create_dir_all(d.join("src")).unwrap();
        std::fs::write(d.join("src/a.txt"), "one\ntwo\n").unwrap();
        std::fs::write(d.join("b.txt"), "keep\n").unwrap();
        let s = Snap::take(&d);
        assert!(s.changes().is_empty());
        std::fs::write(d.join("src/a.txt"), "one\nthree and more\n").unwrap();
        std::fs::write(d.join("new.txt"), "hi\n").unwrap();
        std::fs::remove_file(d.join("b.txt")).unwrap();
        let c = s.changes();
        let names: Vec<_> = c.iter().map(|c| (c.path.as_str(), c.add, c.del, c.fresh, c.gone)).collect();
        assert_eq!(names, [("b.txt", 0, 1, false, true), ("new.txt", 1, 0, true, false), ("src/a.txt", 1, 1, false, false)]);
        let again = s.update(&c);
        assert!(again.len() == 3 && again.iter().zip(&c).all(|(a, b)| a.same(b) && Arc::ptr_eq(&a.rows, &b.rows)));
        std::fs::write(d.join("new.txt"), "hi there\n").unwrap();
        assert_eq!(s.update(&c)[1].rows[0].text, "hi there");
        for c in &c {
            s.undo(c).unwrap();
        }
        assert!(s.changes().is_empty());
        std::fs::remove_dir_all(d).unwrap();
    }
}
