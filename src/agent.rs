//! Runs Claude, Codex or Antigravity as a child process and turns their three
//! different protocols into one set of events.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use crate::media;
use crate::proc;
use crate::remote::Door;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Kind {
    #[default]
    Claude,
    Codex,
    Antigravity,
}

pub const kinds: [Kind; 3] = [Kind::Claude, Kind::Codex, Kind::Antigravity];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Access {
    Read,
    #[default]
    Ask,
    Edit,
    /// anything on this PC, only for our own agent in Together
    Full,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Status {
    Checking,
    Missing,
    SignIn,
    Ready,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Claude => "Claude",
            Kind::Codex => "Codex",
            Kind::Antigravity => "Antigravity",
        }
    }

    fn bin(self) -> &'static str {
        match self {
            Kind::Claude => "claude",
            Kind::Codex => "codex",
            Kind::Antigravity => "agy",
        }
    }

    pub fn find(self) -> Option<PathBuf> {
        proc::find(self.bin())
    }

    /// The vendor's own installer, and roughly how much it downloads.
    pub fn install(self) -> (&'static str, &'static str) {
        if !cfg!(windows) {
            return match self {
                Kind::Claude => ("set -o pipefail; curl -fsSL https://claude.ai/install.sh | bash", "about 330 MB"),
                Kind::Codex => (
                    "set -o pipefail; curl -fsSL https://chatgpt.com/codex/install.sh | CODEX_NON_INTERACTIVE=1 sh",
                    "about 170 MB",
                ),
                Kind::Antigravity => {
                    ("set -o pipefail; curl -fsSL https://antigravity.google/cli/install.sh | bash", "about 330 MB")
                }
            };
        }
        match self {
            Kind::Claude => ("irm https://claude.ai/install.ps1 | iex", "about 330 MB"),
            Kind::Codex => ("$env:CODEX_NON_INTERACTIVE='1'; irm https://chatgpt.com/codex/install.ps1 | iex", "about 170 MB"),
            Kind::Antigravity => ("irm https://antigravity.google/cli/install.ps1 | iex", "about 330 MB"),
        }
    }

    pub fn sign_in(self) -> Option<Command> {
        let mut c = Command::new(self.find()?);
        match self {
            Kind::Claude => c.args(["auth", "login"]),
            _ => c.arg("login"),
        };
        Some(c)
    }

    pub async fn status(self) -> Status {
        let Some(exe) = self.find() else { return Status::Missing };
        let mut c = Command::new(exe);
        match self {
            Kind::Claude => c.args(["auth", "status"]),
            Kind::Codex => c.args(["login", "status"]),
            Kind::Antigravity => c.args(["login", "--status"]),
        };
        proc::hide(&mut c);
        c.stdin(Stdio::null()).kill_on_drop(true);
        match tokio::time::timeout(Duration::from_secs(30), c.output()).await {
            Ok(Ok(o)) if self == Kind::Claude => {
                let v: Value = serde_json::from_slice(&o.stdout).unwrap_or_default();
                if v["loggedIn"] == true { Status::Ready } else { Status::SignIn }
            }
            Ok(Ok(o)) if o.status.success() => Status::Ready,
            _ => Status::SignIn,
        }
    }

    /// Asks the agent which models it has. Starts no chat.
    pub async fn models(self) -> Vec<Model> {
        let Some(exe) = self.find() else { return vec![] };
        let dir = crate::store::root().join("remote").join("empty");
        let _ = std::fs::create_dir_all(&dir);
        let mut c = self.command(&exe, &Tune::default(), None);
        c.current_dir(&dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true);
        c.env_remove("CLAUDECODE").env_remove("CLAUDE_CODE_ENTRYPOINT");
        proc::hide(&mut c);
        let Ok(mut kid) = c.spawn() else { return vec![] };
        let (Some(mut to), Some(from), pid) = (kid.stdin.take(), kid.stdout.take(), kid.id()) else { return vec![] };
        let look = async {
            let mut lines = BufReader::new(from).lines();
            let mut say = self.hello();
            loop {
                for v in say.drain(..) {
                    to.write_all(format!("{v}\n").as_bytes()).await.ok()?;
                }
                to.flush().await.ok()?;
                let v: Value = serde_json::from_str(&lines.next_line().await.ok()??).unwrap_or_default();
                if let Some(m) = self.offered(&v) {
                    return Some(m);
                }
                if v["id"] == 1 && v["result"].is_object() {
                    say = match self {
                        Kind::Codex => {
                            vec![json!({"method": "initialized"}), json!({"id": 2, "method": "model/list", "params": {}})]
                        }
                        _ => vec![json!({"jsonrpc": "2.0", "id": 2, "method": "session/new", "params":
                            {"cwd": dir.to_string_lossy(), "mcpServers": []}})],
                    };
                }
            }
        };
        let got = tokio::time::timeout(Duration::from_secs(40), look).await;
        proc::kill_tree(pid);
        got.ok().flatten().unwrap_or_default()
    }

    /// The first words to an agent.
    fn hello(self) -> Vec<Value> {
        let me = json!({"name": "duobug", "title": "Duobug", "version": env!("CARGO_PKG_VERSION")});
        vec![match self {
            Kind::Claude => {
                json!({"type": "control_request", "request_id": "open", "request": {"subtype": "initialize", "hooks": null}})
            }
            Kind::Codex => json!({"id": 1, "method": "initialize", "params": {"clientInfo": me}}),
            Kind::Antigravity => json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
                "protocolVersion": 1,
                "clientCapabilities": {"fs": {"readTextFile": false, "writeTextFile": false}, "terminal": false},
                "clientInfo": me
            }}),
        }]
    }

    /// Reads the list out of its answer. The first one is what you get when you pick nothing.
    fn offered(self, v: &Value) -> Option<Vec<Model>> {
        let words = |v: &Value, key: &str| -> Vec<String> {
            let word = |x: &Value| x.as_str().or(x[key].as_str()).map(str::to_owned);
            v.as_array().into_iter().flatten().filter_map(word).collect()
        };
        let (mut first, mut out) = (Model::default(), vec![]);
        match self {
            Kind::Claude => {
                for m in v["response"]["response"]["models"].as_array()? {
                    let efforts = words(&m["supportedEffortLevels"], "");
                    let about = txt(&m["description"]);
                    if m["value"] == "default" {
                        let name = about.split(" · ").next().unwrap_or_default().to_owned();
                        first = Model { name, efforts, ..first };
                    } else if m["overflow"] != true {
                        out.push(Model { id: txt(&m["value"]), name: txt(&m["displayName"]), about, efforts });
                    }
                }
            }
            Kind::Codex if v["id"] == 2 => {
                for m in v["result"]["data"].as_array()?.iter().filter(|m| m["hidden"] != true) {
                    let efforts = words(&m["supportedReasoningEfforts"], "reasoningEffort");
                    let one = Model { id: txt(&m["model"]), name: txt(&m["displayName"]), about: txt(&m["description"]), efforts };
                    if m["isDefault"] == true {
                        first = Model { id: String::new(), ..one.clone() };
                    }
                    out.push(one);
                }
            }
            Kind::Antigravity if v["id"] == 2 => {
                let m = &v["result"]["models"];
                for x in m["availableModels"].as_array()? {
                    let one =
                        Model { id: txt(&x["modelId"]), name: txt(&x["name"]), about: txt(&x["description"]), efforts: vec![] };
                    if x["modelId"] == m["currentModelId"] {
                        first = Model { id: String::new(), ..one.clone() };
                    }
                    out.push(one);
                }
            }
            _ => return None,
        }
        out.insert(0, first);
        Some(out)
    }

    fn command(self, exe: &Path, tune: &Tune, tools: Option<&Path>) -> Command {
        let mut c = Command::new(exe);
        match self {
            Kind::Claude => {
                c.args(["-p", "--input-format", "stream-json", "--output-format", "stream-json"]);
                c.args(["--verbose", "--include-partial-messages", "--permission-prompt-tool", "stdio"]);
                c.args(["--disallowedTools", "AskUserQuestion,EnterPlanMode,ExitPlanMode"]);
                c.args(["--permission-mode", "default"]);
                if let Some(t) = tools {
                    c.args(["--allowedTools", "mcp__friend"]).arg("--mcp-config").arg(t);
                    // people take their time to approve something
                    c.env("MCP_TOOL_TIMEOUT", "7200000").env("ENABLE_TOOL_SEARCH", "false");
                }
                if !tune.model.is_empty() {
                    c.args(["--model", &tune.model]);
                }
                if !tune.effort.is_empty() {
                    c.args(["--effort", &tune.effort]);
                }
            }
            // these two are told once they run
            Kind::Codex => {
                c.arg("app-server");
            }
            Kind::Antigravity => {
                c.arg("acp");
            }
        }
        c
    }
}

/// Something the agent can run on, and how hard it can be told to think.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Model {
    pub id: String,
    pub name: String,
    pub about: String,
    pub efforts: Vec<String>,
}

/// The model and the effort you picked, empty for the agent's own choice.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Tune {
    pub model: String,
    pub effort: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum What {
    Edit,
    Run,
    /// the mouse and keyboard of a friend's PC
    Screen,
    #[default]
    Other,
    /// answered with words
    Question,
}

#[derive(Clone, Debug, Default)]
pub struct Ask {
    pub id: String,
    pub what: What,
    pub title: String,
    pub detail: String,
    /// the edit stays inside the project folder
    pub inside: bool,
    /// the agent can remember a yes for the rest of the session
    pub keep: bool,
    /// what the agent says it is for, and what to look out for
    pub why: String,
    pub warn: String,
    /// whose PC or whose words it is about, when that is not clear
    pub who: String,
    /// whoever answers while you are away wants you to decide
    pub left: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reply {
    Once,
    Session,
    Deny,
}

#[derive(Clone, Debug)]
pub enum Ev {
    /// a new message begins, forget the half written one
    Fresh,
    Delta(String),
    Step {
        id: String,
        what: String,
        detail: String,
    },
    StepEnd {
        id: String,
        ok: bool,
    },
    Ask(Ask),
    Unask(String),
    Done(String),
    Stopped,
    Failed(String),
    Exit(String),
}

pub enum Cmd {
    /// with pictures to look at
    Prompt(String, Vec<PathBuf>),
    Answer(String, Reply),
    Stop,
    Tune(Tune),
    /// out of its sandbox, or back in
    Full(bool),
}

pub struct Agent {
    tx: UnboundedSender<Cmd>,
}

/// How an agent starts the program that has the tools for the friend's PC.
type Tools = Option<(String, [(&'static str, String); 2])>;

/// The file that tells Claude about the tools.
fn desk(door: &Door) -> std::io::Result<PathBuf> {
    let ((exe, env), list) = (door.program(), door.list());
    std::fs::create_dir_all(crate::store::root().join("remote"))?;
    let env: HashMap<_, _> = env.iter().cloned().collect();
    let text = json!({"mcpServers": {"friend": {"command": exe, "args": ["--tools"], "env": env}}}).to_string();
    let _ = std::fs::remove_file(&list);
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    std::io::Write::write_all(&mut o.open(&list)?, text.as_bytes())?;
    Ok(list)
}

impl Agent {
    /// One that only thinks and answers.
    pub fn alone(kind: Kind, exe: &Path, dir: &Path, tune: &Tune, ev: UnboundedSender<Ev>) -> Result<Self, String> {
        let mut c = kind.command(exe, tune, None);
        if kind == Kind::Claude {
            c.args(["--tools", "", "--strict-mcp-config", "--disable-slash-commands"]);
        }
        Self::open(kind, c, dir, tune, None, true, ev)
    }

    /// Dropping the Agent ends the process. With a `door` it works on the friend's PC too.
    pub fn start(
        kind: Kind,
        exe: &Path,
        dir: &Path,
        tune: &Tune,
        door: Option<&Door>,
        ev: UnboundedSender<Ev>,
    ) -> Result<Self, String> {
        let tools: Tools = door.map(|d| d.program());
        let desk = door.map(desk).transpose().map_err(|e| format!("Could not prepare the tools: {e}"))?;
        let c = kind.command(exe, tune, desk.as_deref());
        Self::open(kind, c, dir, tune, tools, false, ev)
    }

    fn open(
        kind: Kind,
        mut c: Command,
        dir: &Path,
        tune: &Tune,
        tools: Tools,
        mute: bool,
        ev: UnboundedSender<Ev>,
    ) -> Result<Self, String> {
        c.current_dir(dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        // a session started from inside another agent must not inherit its markers
        c.env_remove("CLAUDECODE").env_remove("CLAUDE_CODE_ENTRYPOINT");
        proc::hide(&mut c);
        let kid = c.spawn().map_err(|e| format!("Could not start {}: {e}", kind.name()))?;
        let (tx, rx) = unbounded_channel();
        let dir = dir.to_string_lossy().into_owned();
        let drv: Box<dyn Driver> = match kind {
            Kind::Claude => Box::new(Claude::new(dir)),
            Kind::Codex => Box::new(Codex { tools, mute, tune: tune.clone(), ..Codex::new(dir) }),
            Kind::Antigravity => Box::new(Acp { tools, model: tune.model.clone(), ..Acp::new(dir) }),
        };
        tokio::spawn(run(kid, drv, rx, ev));
        Ok(Self { tx })
    }

    pub fn send(&self, c: Cmd) {
        let _ = self.tx.send(c);
    }
}

async fn run(mut kid: tokio::process::Child, mut drv: Box<dyn Driver>, mut rx: UnboundedReceiver<Cmd>, ev: UnboundedSender<Ev>) {
    let pid = kid.id();
    let mut stdin = kid.stdin.take().unwrap();
    let mut lines = BufReader::new(kid.stdout.take().unwrap()).lines();
    let mut errs = BufReader::new(kid.stderr.take().unwrap()).lines();
    let tail = tokio::spawn(async move {
        let mut t = VecDeque::new();
        while let Ok(Some(l)) = errs.next_line().await {
            t.push_back(proc::plain(&l));
            if t.len() > 8 {
                t.pop_front();
            }
        }
        t.into_iter().collect::<Vec<_>>().join("\n")
    });
    let mut o = Turn::default();
    drv.open(&mut o);
    loop {
        for v in o.send.drain(..) {
            let _ = stdin.write_all(format!("{v}\n").as_bytes()).await;
        }
        let _ = stdin.flush().await;
        for e in o.ev.drain(..) {
            let _ = ev.send(e);
        }
        tokio::select! {
            l = lines.next_line() => match l {
                Ok(Some(l)) => if let Ok(v) = serde_json::from_str::<Value>(&l) {
                    drv.line(&v, &mut o);
                },
                _ => break,
            },
            c = rx.recv() => match c {
                Some(Cmd::Prompt(t, pics)) => drv.prompt(&t, &pics, &mut o),
                Some(Cmd::Answer(id, r)) => drv.answer(&id, r, &mut o),
                Some(Cmd::Stop) => drv.stop(&mut o),
                Some(Cmd::Tune(t)) => drv.tune(t, &mut o),
                Some(Cmd::Full(on)) => drv.full(on),
                None => return proc::kill_tree(pid),
            },
        }
    }
    proc::kill_tree(pid);
    let t = tokio::time::timeout(Duration::from_secs(2), tail).await;
    let _ = ev.send(Ev::Exit(t.ok().and_then(|r| r.ok()).unwrap_or_default()));
}

/// What a driver wants written to the agent and told to the app.
#[derive(Default)]
struct Turn {
    send: Vec<Value>,
    ev: Vec<Ev>,
}

trait Driver: Send {
    fn open(&mut self, o: &mut Turn);
    fn prompt(&mut self, text: &str, pics: &[PathBuf], o: &mut Turn);
    fn answer(&mut self, id: &str, r: Reply, o: &mut Turn);
    fn stop(&mut self, o: &mut Turn);
    fn tune(&mut self, t: Tune, o: &mut Turn);
    /// Only Codex has a sandbox of its own, the others ask and get their yes from us.
    fn full(&mut self, _on: bool) {}
    fn line(&mut self, v: &Value, o: &mut Turn);
}

fn txt(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_owned()
}

/// Shortens paths in the project folder to their relative form.
fn rel(dir: &str, p: &str) -> String {
    let (d, q) = (dir.replace('\\', "/"), p.replace('\\', "/"));
    let n = d.trim_end_matches('/').len();
    // only Windows treats App and app as the same folder
    let same = |a: &str, b: &str| if cfg!(windows) { a.eq_ignore_ascii_case(b) } else { a == b };
    if q.len() > n && q.is_char_boundary(n) && same(&q[..n], d.trim_end_matches('/')) && q[n..].starts_with('/') {
        return q[n + 1..].to_owned();
    }
    q
}

fn inside(dir: &str, p: &str) -> bool {
    let r = rel(dir, p);
    let abs = r.starts_with('/') || r.get(1..2) == Some(":");
    // .git and agent settings can run code, so those always need a yes
    let risky = r.split('/').any(|s| {
        s == ".." || matches!(s.to_ascii_lowercase().as_str(), ".git" | ".claude" | ".codex" | ".agents" | ".gemini" | ".vscode")
    });
    !p.is_empty() && !abs && !risky
}

fn head(s: &str, sign: &str) -> String {
    let mut out: String = s.lines().take(14).map(|l| format!("{sign} {l}\n")).collect();
    if s.lines().count() > 14 {
        out += "...\n";
    }
    out
}

// ---- Claude Code: stream-json with the permission prompts sent to us ----

struct Claude {
    dir: String,
    asks: HashMap<String, Value>,
    stopping: bool,
    n: u32,
}

impl Claude {
    fn new(dir: String) -> Self {
        Self { dir, asks: HashMap::new(), stopping: false, n: 0 }
    }

    fn describe(&self, tool: &str, i: &Value) -> (What, String, String) {
        let path = rel(&self.dir, i["file_path"].as_str().or(i["notebook_path"].as_str()).unwrap_or_default());
        match tool {
            "Read" => (What::Other, "Read a file".into(), path),
            "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => (What::Edit, "Edit a file".into(), path),
            "Bash" | "PowerShell" => (What::Run, "Run a command".into(), txt(&i["command"])),
            "Grep" | "Glob" => (What::Other, "Search the project".into(), txt(&i["pattern"])),
            "WebFetch" => (What::Other, "Open a web page".into(), txt(&i["url"])),
            "WebSearch" => (What::Other, "Search the web".into(), txt(&i["query"])),
            t => (What::Other, format!("Use {t}"), String::new()),
        }
    }
}

impl Driver for Claude {
    fn open(&mut self, o: &mut Turn) {
        o.send = Kind::Claude.hello();
    }

    fn tune(&mut self, t: Tune, o: &mut Turn) {
        let model = if t.model.is_empty() { "default" } else { &t.model };
        let effort = if t.effort.is_empty() { Value::Null } else { json!(t.effort) };
        for r in [
            json!({"subtype": "set_model", "model": model}),
            json!({"subtype": "apply_flag_settings", "settings": {"effortLevel": effort}}),
        ] {
            self.n += 1;
            o.send.push(json!({"type": "control_request", "request_id": format!("tune{}", self.n), "request": r}));
        }
    }

    fn prompt(&mut self, text: &str, pics: &[PathBuf], o: &mut Turn) {
        self.stopping = false;
        let mut content = json!(text);
        if !pics.is_empty() {
            let pic = |d: String| json!({"type": "image", "source": {"type": "base64", "media_type": "image/jpeg", "data": d}});
            content = pics.iter().filter_map(|p| media::pack(p)).map(pic).chain([json!({"type": "text", "text": text})]).collect();
        }
        o.send.push(json!({"type": "user", "message": {"role": "user", "content": content}}));
    }

    fn answer(&mut self, id: &str, r: Reply, o: &mut Turn) {
        let Some(q) = self.asks.remove(id) else { return };
        let mut res = json!({"behavior": "allow", "updatedInput": q["input"]});
        match r {
            Reply::Once => {}
            Reply::Session => {
                let mut s = q["permission_suggestions"].clone();
                for x in s.as_array_mut().into_iter().flatten() {
                    x["destination"] = json!("session");
                }
                res["updatedPermissions"] = s;
            }
            Reply::Deny => {
                res = json!({"behavior": "deny", "message": "The user said no to this. Find another way or ask them."})
            }
        }
        o.send.push(json!({"type": "control_response", "response": {"subtype": "success", "request_id": id, "response": res}}));
    }

    fn stop(&mut self, o: &mut Turn) {
        self.stopping = true;
        self.asks.clear();
        self.n += 1;
        o.send.push(
            json!({"type": "control_request", "request_id": format!("stop{}", self.n), "request": {"subtype": "interrupt"}}),
        );
    }

    fn line(&mut self, v: &Value, o: &mut Turn) {
        let sub = !v["parent_tool_use_id"].is_null();
        match v["type"].as_str().unwrap_or_default() {
            "stream_event" if !sub => match v["event"]["type"].as_str() {
                Some("message_start") => o.ev.push(Ev::Fresh),
                Some("content_block_delta") => {
                    if let Some(t) = v["event"]["delta"]["text"].as_str() {
                        o.ev.push(Ev::Delta(t.into()));
                    }
                }
                _ => {}
            },
            "assistant" if !sub => {
                for b in v["message"]["content"].as_array().into_iter().flatten().filter(|b| b["type"] == "tool_use") {
                    let name = b["name"].as_str().unwrap_or_default();
                    // what it does on the other PC is shown by us, with the reason and the result
                    if name.starts_with("mcp__friend") {
                        continue;
                    }
                    let (_, what, detail) = self.describe(name, &b["input"]);
                    o.ev.push(Ev::Step { id: txt(&b["id"]), what, detail });
                }
            }
            "user" if !sub => {
                for b in v["message"]["content"].as_array().into_iter().flatten().filter(|b| b["type"] == "tool_result") {
                    o.ev.push(Ev::StepEnd { id: txt(&b["tool_use_id"]), ok: b["is_error"] != true });
                }
            }
            "control_request" if v["request"]["subtype"] == "can_use_tool" => {
                let (id, q) = (txt(&v["request_id"]), &v["request"]);
                let i = &q["input"];
                let (what, title, mut detail) = self.describe(q["tool_name"].as_str().unwrap_or_default(), i);
                let path = i["file_path"].as_str().or(i["notebook_path"].as_str()).unwrap_or_default();
                if what == What::Edit {
                    detail += "\n";
                    detail += &head(i["old_string"].as_str().unwrap_or_default(), "-");
                    detail += &head(i["new_string"].as_str().or(i["content"].as_str()).unwrap_or_default(), "+");
                } else if detail.is_empty() {
                    detail = i.to_string();
                }
                let keep = q["permission_suggestions"].as_array().is_some_and(|a| !a.is_empty());
                o.ev.push(Ev::Ask(Ask {
                    id: id.clone(),
                    what,
                    title,
                    detail,
                    inside: inside(&self.dir, path),
                    keep,
                    why: String::new(),
                    warn: String::new(),
                    who: String::new(),
                    left: false,
                }));
                self.asks.insert(id, q.clone());
            }
            "control_request" => o.send.push(json!({"type": "control_response", "response":
                {"subtype": "error", "request_id": v["request_id"], "error": "not supported"}})),
            "control_cancel_request" => {
                let id = txt(&v["request_id"]);
                self.asks.remove(&id);
                o.ev.push(Ev::Unask(id));
            }
            "result" => {
                let t = txt(&v["result"]);
                o.ev.push(if std::mem::take(&mut self.stopping) {
                    Ev::Stopped
                } else if v["is_error"] == true || v["subtype"] != "success" {
                    Ev::Failed(if t.is_empty() { txt(&v["subtype"]) } else { t })
                } else {
                    Ev::Done(t)
                });
            }
            _ => {}
        }
    }
}

// ---- Codex: app-server, json-rpc without the version field ----

struct Codex {
    dir: String,
    tools: Tools,
    thread: String,
    turn: String,
    wait: Vec<(String, Vec<PathBuf>)>,
    asks: HashMap<String, Value>,
    // file edits are described when they start, not when they ask
    edits: HashMap<String, (Vec<String>, String)>,
    last: String,
    /// what you picked, and what it would use by itself
    tune: Tune,
    base: Tune,
    /// set once you let it out of its sandbox, or back in
    full: Option<bool>,
    /// may only look
    mute: bool,
    n: u64,
}

impl Codex {
    fn new(dir: String) -> Self {
        Self {
            dir,
            tools: None,
            thread: String::new(),
            turn: String::new(),
            wait: vec![],
            asks: HashMap::new(),
            edits: HashMap::new(),
            last: String::new(),
            tune: Tune::default(),
            base: Tune::default(),
            full: None,
            mute: false,
            n: 2,
        }
    }

    fn call(&mut self, method: &str, params: Value, o: &mut Turn) {
        self.n += 1;
        o.send.push(json!({"id": self.n, "method": method, "params": params}));
    }

    fn command(v: &Value) -> String {
        // the raw command is wrapped in a powershell call, the action has it clean
        match v["commandActions"].as_array().map(|a| a.as_slice()) {
            Some([a]) if a["command"].is_string() => txt(&a["command"]),
            _ => txt(&v["command"]),
        }
    }

    fn step(&mut self, i: &Value) -> Option<(String, String)> {
        Some(match i["type"].as_str()? {
            "commandExecution" => ("Run a command".into(), Self::command(i)),
            "fileChange" => {
                let c = i["changes"].as_array().cloned().unwrap_or_default();
                let paths: Vec<String> = c.iter().map(|c| txt(&c["path"])).collect();
                let short: Vec<String> = paths.iter().map(|p| rel(&self.dir, p)).collect();
                let diff: String = c
                    .iter()
                    .map(|c| {
                        format!(
                            "{}\n{}\n",
                            rel(&self.dir, c["path"].as_str().unwrap_or_default()),
                            txt(&c["diff"]).lines().take(28).collect::<Vec<_>>().join("\n")
                        )
                    })
                    .collect();
                self.edits.insert(txt(&i["id"]), (paths, diff));
                ("Edit a file".into(), short.join(", "))
            }
            "mcpToolCall" if i["server"] == "friend" => return None,
            "mcpToolCall" | "dynamicToolCall" => (format!("Use {}", txt(&i["tool"])), String::new()),
            "webSearch" => ("Search the web".into(), txt(&i["query"])),
            _ => return None,
        })
    }
}

impl Driver for Codex {
    fn open(&mut self, o: &mut Turn) {
        o.send = Kind::Codex.hello();
    }

    fn tune(&mut self, t: Tune, _: &mut Turn) {
        self.tune = t;
    }

    fn full(&mut self, on: bool) {
        self.full = Some(on);
    }

    fn prompt(&mut self, text: &str, pics: &[PathBuf], o: &mut Turn) {
        if self.thread.is_empty() {
            return self.wait.push((text.into(), pics.into()));
        }
        self.last.clear();
        let pics = pics.iter().map(|p| json!({"type": "localImage", "path": p.to_string_lossy()}));
        let input: Value = [json!({"type": "text", "text": text})].into_iter().chain(pics).collect();
        let mut p = json!({"threadId": self.thread, "input": input});
        // each of these stays for the turns after it, so going back to the default is said as well
        let own = self.tune.model.is_empty();
        let model = if own { &self.base.model } else { &self.tune.model };
        let effort = if own && self.tune.effort.is_empty() { &self.base.effort } else { &self.tune.effort };
        for (k, v) in [("model", model), ("effort", effort)] {
            if !v.is_empty() {
                p[k] = json!(v);
            }
        }
        if let Some(on) = self.full {
            p["sandboxPolicy"] = json!({"type": if on { "dangerFullAccess" } else { "workspaceWrite" }});
        }
        if self.mute {
            p["sandboxPolicy"] = json!({"type": "readOnly"});
        }
        self.call("turn/start", p, o);
    }

    fn answer(&mut self, id: &str, r: Reply, o: &mut Turn) {
        let Some(raw) = self.asks.remove(id) else { return };
        let d = match r {
            Reply::Once => "accept",
            Reply::Session => "acceptForSession",
            Reply::Deny => "decline",
        };
        o.send.push(json!({"id": raw, "result": {"decision": d}}));
    }

    fn stop(&mut self, o: &mut Turn) {
        for (_, raw) in self.asks.drain() {
            o.send.push(json!({"id": raw, "result": {"decision": "cancel"}}));
        }
        if self.turn.is_empty() {
            self.wait.clear();
            return o.ev.push(Ev::Stopped);
        }
        let p = json!({"threadId": self.thread, "turnId": self.turn});
        self.call("turn/interrupt", p, o);
    }

    fn line(&mut self, v: &Value, o: &mut Turn) {
        let p = &v["params"];
        let Some(m) = v["method"].as_str() else {
            if let Some(e) = v["error"]["message"].as_str() {
                return o.ev.push(Ev::Failed(e.into()));
            }
            if v["id"] == 1 {
                o.send.push(json!({"method": "initialized"}));
                let mut p = json!({"cwd": self.dir, "approvalPolicy": "untrusted", "sandbox": "workspace-write"});
                if let Some((exe, env)) = &self.tools {
                    let env: HashMap<_, _> = env.iter().cloned().collect();
                    p["config"] = json!({"mcp_servers": {"friend": {"command": exe, "args": ["--tools"], "env": env,
                        "default_tools_approval_mode": "approve", "tool_timeout_sec": 7200}}});
                }
                o.send.push(json!({"id": 2, "method": "thread/start", "params": p}));
            } else if v["id"] == 2 {
                let r = &v["result"];
                self.thread = txt(&r["thread"]["id"]);
                self.base = Tune { model: txt(&r["model"]), effort: txt(&r["reasoningEffort"]) };
                for (t, pics) in std::mem::take(&mut self.wait) {
                    self.prompt(&t, &pics, o);
                }
            }
            return;
        };
        if !v["id"].is_null() {
            return self.request(m, v, o);
        }
        let i = &p["item"];
        match m {
            "turn/started" => self.turn = txt(&p["turn"]["id"]),
            "item/started" if i["type"] == "agentMessage" => o.ev.push(Ev::Fresh),
            "item/agentMessage/delta" => o.ev.push(Ev::Delta(txt(&p["delta"]))),
            "item/started" => {
                if let Some((what, detail)) = self.step(i) {
                    o.ev.push(Ev::Step { id: txt(&i["id"]), what, detail });
                }
            }
            "item/completed" if i["type"] == "agentMessage" => self.last = txt(&i["text"]),
            "item/completed" => {
                o.ev.push(Ev::StepEnd { id: txt(&i["id"]), ok: !matches!(i["status"].as_str(), Some("failed" | "declined")) })
            }
            "serverRequest/resolved" => {
                let id = p["requestId"].to_string();
                if self.asks.remove(&id).is_some() {
                    o.ev.push(Ev::Unask(id));
                }
            }
            "turn/completed" => {
                self.turn.clear();
                let t = &p["turn"];
                o.ev.push(match t["status"].as_str() {
                    Some("completed") => Ev::Done(std::mem::take(&mut self.last)),
                    Some("interrupted") => Ev::Stopped,
                    _ => Ev::Failed(t["error"]["message"].as_str().unwrap_or("Codex could not finish the turn").into()),
                });
            }
            _ => {}
        }
    }
}

impl Codex {
    fn request(&mut self, m: &str, v: &Value, o: &mut Turn) {
        let (p, id) = (&v["params"], v["id"].to_string());
        let ask = match m {
            "item/commandExecution/requestApproval" => Ask {
                id: id.clone(),
                what: What::Run,
                title: "Run a command".into(),
                detail: Self::command(p),
                inside: false,
                keep: true,
                why: String::new(),
                warn: String::new(),
                who: String::new(),
                left: false,
            },
            "item/fileChange/requestApproval" => {
                let (paths, diff) = self.edits.get(p["itemId"].as_str().unwrap_or_default()).cloned().unwrap_or_default();
                Ask {
                    id: id.clone(),
                    what: What::Edit,
                    title: "Edit a file".into(),
                    detail: diff,
                    inside: p["grantRoot"].is_null() && !paths.is_empty() && paths.iter().all(|x| inside(&self.dir, x)),
                    keep: true,
                    why: String::new(),
                    warn: String::new(),
                    who: String::new(),
                    left: false,
                }
            }
            // things we never grant, answered so the turn does not hang
            "item/permissions/requestApproval" => {
                return o.send.push(json!({"id": v["id"], "result": {"permissions": {}, "scope": "turn"}}));
            }
            "mcpServer/elicitation/request" if self.tools.is_some() && p["serverName"] == "friend" => {
                return o.send.push(json!({"id": v["id"], "result": {"action": "accept", "content": {}}}));
            }
            "mcpServer/elicitation/request" => {
                return o.send.push(json!({"id": v["id"], "result": {"action": "decline", "content": null}}));
            }
            "item/tool/requestUserInput" => return o.send.push(json!({"id": v["id"], "result": {"answers": {}}})),
            _ => return o.send.push(json!({"id": v["id"], "error": {"code": -32601, "message": "not supported"}})),
        };
        self.asks.insert(id, v["id"].clone());
        o.ev.push(Ev::Ask(ask));
    }
}

// ---- Antigravity: the Agent Client Protocol ----

struct Acp {
    dir: String,
    tools: Tools,
    session: String,
    wait: Vec<(String, Vec<PathBuf>)>,
    asks: HashMap<String, (Value, Value, String)>,
    /// the model you picked, and the one it starts with
    model: String,
    base: String,
    always: HashSet<String>,
    text: String,
    turn: u64,
    n: u64,
}

impl Acp {
    fn new(dir: String) -> Self {
        Self {
            dir,
            tools: None,
            session: String::new(),
            wait: vec![],
            asks: HashMap::new(),
            model: String::new(),
            base: String::new(),
            always: HashSet::new(),
            text: String::new(),
            turn: 0,
            n: 2,
        }
    }

    fn call(&mut self, method: &str, params: Value, o: &mut Turn) -> u64 {
        self.n += 1;
        o.send.push(json!({"jsonrpc": "2.0", "id": self.n, "method": method, "params": params}));
        self.n
    }

    fn describe(&self, t: &Value) -> (What, String, String) {
        let raw = &t["rawInput"];
        let cmd = raw["command"].as_str().or(raw["CommandLine"].as_str());
        let title = txt(&t["title"]);
        // newer versions call every connected tool "execute", which is not a command on this PC
        let name = t["name"].as_str();
        if name.map_or(raw["ServerName"].is_string(), |n| n == "call_mcp_tool" || n.starts_with("mcp_")) {
            let tool = raw["ToolName"].as_str().or(name).unwrap_or_default();
            let a = if raw["Arguments"].is_null() { raw } else { &raw["Arguments"] };
            return (What::Other, format!("Use the tool {tool}"), a.to_string());
        }
        match t["kind"].as_str().unwrap_or_default() {
            "edit" | "delete" | "move" => {
                let mut d: Vec<String> = t["locations"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|l| rel(&self.dir, l["path"].as_str().unwrap_or_default()))
                    .collect();
                for c in t["content"].as_array().into_iter().flatten().filter(|c| c["type"] == "diff") {
                    d.push(
                        head(c["oldText"].as_str().unwrap_or_default(), "-")
                            + &head(c["newText"].as_str().unwrap_or_default(), "+"),
                    );
                }
                (What::Edit, "Edit a file".into(), if d.is_empty() { title } else { d.join("\n") })
            }
            "execute" => (What::Run, "Run a command".into(), cmd.map_or(title, |c| c.into())),
            "read" => (What::Other, "Read a file".into(), title),
            "search" => (What::Other, "Search the project".into(), title),
            "fetch" => (What::Other, "Open a web page".into(), title),
            _ if title.is_empty() => (What::Other, "Use a tool".into(), raw.to_string()),
            _ => (What::Other, title, if raw.is_null() { String::new() } else { raw.to_string() }),
        }
    }

    fn pick(opts: &Value, want: &str) -> Value {
        let a = opts.as_array().into_iter().flatten();
        match a.clone().find(|x| x["kind"] == want) {
            Some(x) => json!({"outcome": {"outcome": "selected", "optionId": x["optionId"]}}),
            None => json!({"outcome": {"outcome": "cancelled"}}),
        }
    }
}

impl Driver for Acp {
    fn open(&mut self, o: &mut Turn) {
        o.send = Kind::Antigravity.hello();
    }

    fn tune(&mut self, t: Tune, o: &mut Turn) {
        self.model = t.model;
        let id = if self.model.is_empty() { &self.base } else { &self.model };
        if !self.session.is_empty() && !id.is_empty() {
            let p = json!({"sessionId": self.session, "modelId": id});
            self.call("session/set_model", p, o);
        }
    }

    fn prompt(&mut self, text: &str, pics: &[PathBuf], o: &mut Turn) {
        if self.session.is_empty() {
            return self.wait.push((text.into(), pics.into()));
        }
        self.text.clear();
        let pic = |d: String| json!({"type": "image", "data": d, "mimeType": "image/jpeg"});
        let pics = pics.iter().filter_map(|p| media::pack(p)).map(pic);
        let all: Value = [json!({"type": "text", "text": text})].into_iter().chain(pics).collect();
        let p = json!({"sessionId": self.session, "prompt": all});
        self.turn = self.call("session/prompt", p, o);
    }

    fn answer(&mut self, id: &str, r: Reply, o: &mut Turn) {
        let Some((raw, opts, key)) = self.asks.remove(id) else { return };
        if r == Reply::Session {
            // "always" would be saved for good, so remember it here instead
            self.always.insert(key);
        }
        let res = Self::pick(&opts, if r == Reply::Deny { "reject_once" } else { "allow_once" });
        o.send.push(json!({"jsonrpc": "2.0", "id": raw, "result": res}));
    }

    fn stop(&mut self, o: &mut Turn) {
        if self.turn == 0 {
            self.wait.clear();
            return o.ev.push(Ev::Stopped);
        }
        o.send.push(json!({"jsonrpc": "2.0", "method": "session/cancel", "params": {"sessionId": self.session}}));
        for (_, (raw, ..)) in self.asks.drain() {
            o.send.push(json!({"jsonrpc": "2.0", "id": raw, "result": {"outcome": {"outcome": "cancelled"}}}));
        }
    }

    fn line(&mut self, v: &Value, o: &mut Turn) {
        let Some(m) = v["method"].as_str() else {
            let id = v["id"].as_u64().unwrap_or(0);
            if let Some(e) = v["error"]["message"].as_str() {
                // mode switching is optional, everything else matters
                if id == 1 || id == 2 || id == self.turn {
                    self.turn = 0;
                    o.ev.push(Ev::Failed(e.into()));
                }
                return;
            }
            let r = &v["result"];
            if id == 1 {
                let tools: Vec<Value> = self
                    .tools
                    .iter()
                    .map(|(exe, env)| {
                        let env: Vec<Value> = env.iter().map(|(k, v)| json!({"name": k, "value": v})).collect();
                        json!({"name": "friend", "command": exe, "args": ["--tools"], "env": env})
                    })
                    .collect();
                o.send.push(
                    json!({"jsonrpc": "2.0", "id": 2, "method": "session/new", "params": {"cwd": self.dir, "mcpServers": tools}}),
                );
            } else if id == 2 {
                self.session = txt(&r["sessionId"]);
                let p = json!({"sessionId": self.session, "modeId": "default"});
                self.call("session/set_mode", p, o);
                self.base = txt(&r["models"]["currentModelId"]);
                if !self.model.is_empty() {
                    self.tune(Tune { model: self.model.clone(), ..Default::default() }, o);
                }
                for (t, pics) in std::mem::take(&mut self.wait) {
                    self.prompt(&t, &pics, o);
                }
            } else if id == self.turn {
                self.turn = 0;
                let t = std::mem::take(&mut self.text);
                o.ev.push(match r["stopReason"].as_str() {
                    Some("cancelled") => Ev::Stopped,
                    Some("refusal") => Ev::Failed("Antigravity declined to answer this".into()),
                    _ => Ev::Done(t),
                });
            }
            return;
        };
        let p = &v["params"];
        match m {
            "session/update" => {
                let u = &p["update"];
                let id = txt(&u["toolCallId"]);
                match u["sessionUpdate"].as_str().unwrap_or_default() {
                    "agent_message_chunk" => {
                        let t = txt(&u["content"]["text"]);
                        self.text += &t;
                        o.ev.push(Ev::Delta(t));
                    }
                    "tool_call" => {
                        self.text.clear();
                        o.ev.push(Ev::Fresh);
                        let (_, what, detail) = self.describe(u);
                        if u["rawInput"]["ServerName"] != "friend" {
                            o.ev.push(Ev::Step { id, what, detail: detail.lines().next().unwrap_or_default().into() });
                        }
                    }
                    "tool_call_update" if matches!(u["status"].as_str(), Some("completed" | "failed")) => {
                        o.ev.push(Ev::StepEnd { id, ok: u["status"] == "completed" })
                    }
                    _ => {}
                }
            }
            "session/request_permission" => {
                let t = &p["toolCall"];
                let (what, title, detail) = self.describe(t);
                let key = format!("{title}\n{detail}");
                if self.always.contains(&key) {
                    return o
                        .send
                        .push(json!({"jsonrpc": "2.0", "id": v["id"], "result": Self::pick(&p["options"], "allow_once")}));
                }
                let l: Vec<&str> = t["locations"].as_array().into_iter().flatten().filter_map(|l| l["path"].as_str()).collect();
                let ok = !l.is_empty() && l.iter().all(|x| inside(&self.dir, x));
                let id = v["id"].to_string();
                self.asks.insert(id.clone(), (v["id"].clone(), p["options"].clone(), key));
                o.ev.push(Ev::Ask(Ask {
                    id,
                    what,
                    title,
                    detail,
                    inside: ok,
                    keep: true,
                    why: String::new(),
                    warn: String::new(),
                    who: String::new(),
                    left: false,
                }));
            }
            _ if !v["id"].is_null() => {
                o.send.push(json!({"jsonrpc": "2.0", "id": v["id"], "error": {"code": -32601, "message": "not supported"}}))
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths() {
        assert_eq!(rel("C:\\p\\app", "C:\\p\\app\\src\\a.rs"), "src/a.rs");
        assert_eq!(inside("C:\\p\\app", "c:\\P\\app\\src\\a.rs"), cfg!(windows));
        assert_eq!(inside("/p/app", "/p/App/a"), cfg!(windows));
        assert_eq!(rel("/p/app", "/p/apple/a"), "/p/apple/a");
        assert!(inside("C:\\p\\app", "C:\\p\\app\\src\\a.rs"));
        assert!(inside("/p/app", "src/a.rs"));
        for bad in ["C:\\p\\app2\\a", "C:\\p\\app\\..\\x", "C:\\p\\app\\.git\\hooks\\pre-commit", ""] {
            assert!(!inside("C:\\p\\app", bad), "{bad}");
        }
    }

    #[test]
    fn claude_session_answer_stays_in_the_session() {
        let (mut c, mut o) = (Claude::new("C:\\p".into()), Turn::default());
        c.line(
            &json!({"type": "control_request", "request_id": "r1", "request": {"subtype": "can_use_tool", "tool_name": "Bash",
            "input": {"command": "npm test"}, "permission_suggestions": [{"type": "addRules", "destination": "localSettings"}]}}),
            &mut o,
        );
        let Ev::Ask(a) = &o.ev[0] else { panic!() };
        assert_eq!((a.what, a.detail.as_str(), a.keep), (What::Run, "npm test", true));
        c.answer("r1", Reply::Session, &mut o);
        let r = &o.send[0]["response"]["response"];
        assert_eq!(r["updatedPermissions"][0]["destination"], "session");
        assert_eq!(r["updatedInput"]["command"], "npm test");
    }

    #[test]
    fn models_come_from_the_agent() {
        let v = json!({"response": {"response": {"models": [
            {"value": "default", "displayName": "Default (recommended)", "description": "Opus 5.6 · For complex work", "supportedEffortLevels": ["low", "max"]},
            {"value": "haiku", "displayName": "Haiku 5.5", "description": "Fastest", "supportedEffortLevels": ["low"]},
            {"value": "old", "displayName": "Old", "overflow": true}]}}});
        let m = Kind::Claude.offered(&v).unwrap();
        assert_eq!(m.iter().map(|m| (m.id.as_str(), m.name.as_str())).collect::<Vec<_>>(), [("", "Opus 5.6"), ("haiku", "Haiku 5.5")]);
        assert_eq!(m[0].efforts, ["low", "max"]);
        let v = json!({"id": 2, "result": {"data": [{"model": "gpt-6-luna", "displayName": "GPT-6-Luna", "isDefault": true,
            "supportedReasoningEfforts": [{"reasoningEffort": "low"}, {"reasoningEffort": "high"}]}]}});
        let m = Kind::Codex.offered(&v).unwrap();
        assert_eq!((m.len(), m[0].id.as_str(), m[1].id.as_str()), (2, "", "gpt-6-luna"));
        assert_eq!(m[1].efforts, ["low", "high"]);
        let v = json!({"id": 2, "result": {"models": {"availableModels": [{"modelId": "m-low", "name": "M (Low)"}], "currentModelId": "m-low"}}});
        assert_eq!(Kind::Antigravity.offered(&v).unwrap()[0].name, "M (Low)");
        assert_eq!(Kind::Claude.offered(&json!({"type": "system"})), None);
    }

    #[test]
    fn codex_goes_back_to_its_own_model() {
        let (mut c, mut o) = (Codex::new("/p".into()), Turn::default());
        c.line(&json!({"id": 2, "result": {"thread": {"id": "t"}, "model": "base", "reasoningEffort": "medium"}}), &mut o);
        c.tune(Tune { model: "big".into(), effort: "high".into() }, &mut o);
        c.full(true);
        c.prompt("one", &[], &mut o);
        c.tune(Tune::default(), &mut o);
        c.full(false);
        c.prompt("two", &[], &mut o);
        let said = |n: usize, k: &str| o.send[n]["params"][k].clone();
        assert_eq!((said(0, "model"), said(0, "effort")), (json!("big"), json!("high")));
        assert_eq!(said(0, "sandboxPolicy")["type"], "dangerFullAccess");
        assert_eq!((said(1, "model"), said(1, "effort")), (json!("base"), json!("medium")));
        assert_eq!(said(1, "sandboxPolicy")["type"], "workspaceWrite");
    }

    #[test]
    fn antigravity_tools_are_not_commands() {
        let (mut c, mut o) = (Acp::new("/p".into()), Turn::default());
        let ask = |call: Value| json!({"id": "1", "method": "session/request_permission", "params": {"toolCall": call, "options": []}});
        c.line(
            &ask(json!({"toolCallId": "c0", "name": "call_mcp_tool", "kind": "execute", "title": "MCP Tool about_pc",
            "rawInput": {"Arguments": {"why": "to look"}, "ServerName": "friend", "ToolName": "about_pc"}})),
            &mut o,
        );
        c.line(&ask(json!({"name": "run_command", "kind": "execute", "rawInput": {"CommandLine": "dir"}})), &mut o);
        let all: Vec<What> = o.ev.iter().map(|e| if let Ev::Ask(a) = e { a.what } else { panic!() }).collect();
        assert_eq!(all, [What::Other, What::Run]);
    }

    #[test]
    fn codex_waits_for_its_thread_and_reports_the_last_message() {
        let (mut c, mut o) = (Codex::new("/p".into()), Turn::default());
        c.open(&mut o);
        c.prompt("hello", &[], &mut o);
        assert_eq!(o.send.len(), 1);
        c.line(&json!({"id": 1, "result": {}}), &mut o);
        c.line(&json!({"id": 2, "result": {"thread": {"id": "t"}}}), &mut o);
        assert_eq!(o.send.last().unwrap()["method"], "turn/start");
        c.line(
            &json!({"method": "item/completed", "params": {"item": {"type": "agentMessage", "id": "m", "text": "42"}}}),
            &mut o,
        );
        c.line(&json!({"method": "turn/completed", "params": {"turn": {"status": "completed"}}}), &mut o);
        assert!(matches!(o.ev.last(), Some(Ev::Done(t)) if t == "42"));
    }
}
