//! Child processes: finding them, hiding their windows, streaming their output.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;
use tokio::sync::{Notify, mpsc};

pub type Wake = Arc<dyn Fn() + Send + Sync>;

/// Runs it without a window. Elsewhere it gets a process group, so its children can be stopped with it.
pub fn hide(c: &mut Command) {
    #[cfg(windows)]
    c.creation_flags(0x0800_0000);
    #[cfg(unix)]
    c.process_group(0);
}

fn extra_dirs() -> Vec<PathBuf> {
    let var = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let mut out = vec![];
    if let Some(h) = var("USERPROFILE").or_else(|| var("HOME")) {
        out.push(h.join(".local/bin"));
    }
    if let Some(l) = var("LOCALAPPDATA") {
        out.push(l.join("agy/bin"));
        out.push(l.join("Programs/OpenAI/Codex/bin"));
    }
    if let Some(a) = var("APPDATA") {
        out.push(a.join("npm"));
    }
    out
}

/// PATH plus the usual install folders, because a tool installed while we run
/// is not in our own PATH yet.
pub fn find(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let exts: &[&str] = if cfg!(windows) { &["exe", "cmd", "bat"] } else { &[""] };
    std::env::split_paths(&path)
        .chain(extra_dirs())
        .find_map(|d| exts.iter().map(|e| d.join(name).with_extension(e)).find(|f| f.is_file()))
}

pub fn kill_tree(pid: Option<u32>) {
    let Some(pid) = pid else { return };
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("taskkill")
            .args(["/T", "/F", "/PID", &pid.to_string()])
            .creation_flags(0x0800_0000)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
    #[cfg(not(windows))]
    {
        // the whole group: first a request, then by force
        let _ = std::process::Command::new("sh")
            .args(["-c", "kill -s TERM -- -$0; sleep 2; kill -s KILL -- -$0", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}

#[derive(Default)]
pub struct Out {
    pub lines: Vec<String>,
    pub code: Option<i32>,
    pub over: bool,
    // index of the unfinished last line of stdout and stderr
    open: [Option<usize>; 2],
}

impl Out {
    fn push(&mut self, src: usize, text: &str) {
        for (i, part) in text.split('\n').enumerate() {
            if i > 0 {
                self.open[src] = None;
            }
            let part = part.trim_end_matches('\r');
            // a bare \r redraws the line (progress bars), keep the newest state only
            let redraw = part.contains('\r');
            let part = part.rsplit('\r').next().unwrap_or("");
            match self.open[src] {
                Some(n) if redraw => self.lines[n] = part.into(),
                Some(n) => self.lines[n].push_str(part),
                None if part.is_empty() && i + 1 == text.split('\n').count() => {}
                None => {
                    self.lines.push(part.into());
                    self.open[src] = Some(self.lines.len() - 1);
                }
            }
        }
        if self.lines.len() > 6000 {
            self.lines.drain(..1000);
            for o in &mut self.open {
                *o = o.and_then(|n| n.checked_sub(1000));
            }
        }
    }

    pub fn text(&self) -> String {
        self.lines.join("\n")
    }
}

/// Drops terminal colour and cursor codes.
pub fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c != '\u{1b}' {
            if c != '\u{7}' && c != '\u{8}' {
                out.push(c);
            }
            continue;
        }
        match it.next() {
            Some('[') => while it.next().is_some_and(|c| !('@'..='~').contains(&c)) {},
            Some(']') => {
                while let Some(c) = it.next() {
                    if c == '\u{7}' {
                        break;
                    }
                    if c == '\u{1b}' {
                        it.next();
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    out
}

pub struct Job {
    pub title: String,
    pub out: Arc<Mutex<Out>>,
    tx: mpsc::UnboundedSender<String>,
    stop: Arc<Notify>,
}

impl Job {
    pub fn type_line(&self, s: &str) {
        let _ = self.tx.send(format!("{s}\n"));
    }
    pub fn stop(&self) {
        self.stop.notify_one();
    }
    pub fn over(&self) -> Option<i32> {
        let o = self.out.lock().unwrap();
        o.over.then(|| o.code.unwrap_or(-1))
    }
}

async fn drain(mut r: impl AsyncRead + Unpin, src: usize, out: Arc<Mutex<Out>>, wake: Wake) {
    let mut buf = [0u8; 8192];
    let mut left: Vec<u8> = vec![];
    while let Ok(n) = r.read(&mut buf).await {
        if n == 0 {
            break;
        }
        left.extend_from_slice(&buf[..n]);
        // hold back a character that was cut in half by the read
        let cut = match std::str::from_utf8(&left) {
            Err(e) if e.error_len().is_none() => e.valid_up_to(),
            _ => left.len(),
        };
        let text = String::from_utf8_lossy(&left[..cut]).into_owned();
        left.drain(..cut);
        out.lock().unwrap().push(src, &plain(&text));
        wake();
    }
}

pub fn job(rt: &tokio::runtime::Handle, title: &str, mut c: Command, wake: Wake) -> Job {
    hide(&mut c);
    c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let (tx, mut rx) = mpsc::unbounded_channel::<String>();
    let out = Arc::new(Mutex::new(Out::default()));
    let stop = Arc::new(Notify::new());
    let (o, s) = (out.clone(), stop.clone());
    rt.spawn(async move {
        let mut kid = match c.spawn() {
            Ok(k) => k,
            Err(e) => {
                let mut o = o.lock().unwrap();
                o.lines.push(format!("Could not start: {e}"));
                o.over = true;
                drop(o);
                return wake();
            }
        };
        let pid = kid.id();
        let a = tokio::spawn(drain(kid.stdout.take().unwrap(), 0, o.clone(), wake.clone()));
        let b = tokio::spawn(drain(kid.stderr.take().unwrap(), 1, o.clone(), wake.clone()));
        let mut stdin = kid.stdin.take();
        let mut rx_open = true;
        let code = loop {
            tokio::select! {
                r = kid.wait() => break r.ok().and_then(|s| s.code()),
                _ = s.notified() => kill_tree(pid),
                l = rx.recv(), if rx_open => match l {
                    Some(l) => if let Some(i) = &mut stdin {
                        let _ = i.write_all(l.as_bytes()).await;
                        let _ = i.flush().await;
                    },
                    None => { rx_open = false; stdin = None; }
                },
            }
        };
        // a grandchild can keep the pipes open, so don't wait for them forever
        let _ = tokio::time::timeout(std::time::Duration::from_millis(500), async {
            let _ = a.await;
            let _ = b.await;
        })
        .await;
        let mut o = o.lock().unwrap();
        o.code = code;
        o.over = true;
        drop(o);
        wake();
    });
    Job { title: title.into(), out, tx, stop }
}

pub fn shell(line: &str, dir: &Path) -> Command {
    #[cfg(windows)]
    let mut c = {
        let mut c = Command::new("cmd");
        c.raw_arg(format!("/D /S /C \"{line}\""));
        c
    };
    #[cfg(not(windows))]
    let mut c = {
        let mut c = Command::new("sh");
        c.arg("-c").arg(line);
        c
    };
    c.current_dir(dir);
    c
}

/// A script in the system's own language, for the installers.
pub fn script(s: &str) -> Command {
    let (exe, args): (_, &[&str]) =
        if cfg!(windows) { ("powershell", &["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command"]) } else { ("bash", &["-c"]) };
    let mut c = Command::new(exe);
    c.args(args).arg(s);
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[tokio::test]
    async fn stopping_takes_the_children_along() {
        let f = std::env::temp_dir().join(format!("cd-kill-{}", std::process::id()));
        let c = shell(&format!("(sleep 1.5; touch '{}') & sleep 30", f.display()), &std::env::temp_dir());
        let j = job(&tokio::runtime::Handle::current(), "", c, Arc::new(|| {}));
        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
        j.stop();
        tokio::time::sleep(std::time::Duration::from_millis(2000)).await;
        assert!(j.over().is_some() && !f.exists());
    }

    #[test]
    fn strips_codes_and_joins_partial_lines() {
        assert_eq!(plain("\u{1b}[31mred\u{1b}[0m \u{1b}]0;t\u{7}ok"), "red ok");
        let mut o = Out::default();
        o.push(0, "one\ntw");
        o.push(1, "err\n");
        o.push(0, "o\nthree");
        assert_eq!(o.lines, ["one", "two", "err", "three"]);
    }
}
