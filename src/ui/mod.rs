mod changes;
mod chat;
mod code;
mod far;
mod files;
mod fresh;
mod friends;
mod gifts;
mod glow;
mod history;
mod home;
mod ink;
mod intro;
mod logo;
mod mode;
mod model;
mod motion;
mod parts;
mod pass;
mod pics;
mod run;
mod seats;
mod session;
mod settings;
mod setup;
mod shell;
mod talks;
mod text;
mod theme;
mod tide;
mod watch;
mod wire;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, Color32, Frame, Key, Panel, Rect, Sense, Stroke, StrokeKind, Ui, ViewportCommand, vec2};
use egui_phosphor::regular as ic;

use crate::agent::{Access, Kind, Model, Status, What, kinds};
use crate::core::{Core, Do, Go, Mood, Phase, Role, Sort};
use crate::net::{self, Opts};
use crate::notify;
use crate::pals::{self, Pals};
use crate::proc::{self, Job, Wake};
use crate::snap::{Change, Snap};
use crate::store::{self, Cfg, Log};
use crate::update;
pub use intro::Intro;
use intro::{glide, soft, span};
use logo::{Duo, Logo};
use parts::{Look, btn, ease, say};
pub use pics::Clips;
use theme::{Pal, bold, med, reg};

#[derive(Clone, Copy, PartialEq, Debug, Hash)]
pub enum Tab {
    Session,
    Files,
    Changes,
    Run,
    History,
    Friends,
    Settings,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Relay {
    Checking,
    Ok(u32),
    Down,
}

/// What was going on when we last looked, to notice what is new.
#[derive(Default)]
struct Seen {
    asks: usize,
    gifts: usize,
    mood: Mood,
    live: bool,
    said: usize,
    calls: usize,
    wishes: usize,
}

impl Seen {
    /// The agent can't go on without you.
    fn stuck(&self) -> bool {
        self.asks > 0 || matches!(self.mood, Mood::NeedsYou | Mood::Limit | Mood::Failed)
    }
}

pub struct App {
    /// on screen instead of the app while the start animation or the setup runs
    pub intro: Option<Intro>,
    pub logo: Logo,
    /// how long the closing animation has been running
    pub bye: Option<f32>,
    /// what is left empty shows what is behind the window
    pub clear: bool,
    /// the logo on its way out
    exit: Option<Duo>,
    /// when the session was told to end
    ended: Option<Instant>,
    pub cfg: Cfg,
    /// the session on screen, its number, and the others that are open
    pub core: Core,
    id: u32,
    last: u32,
    pub seats: Vec<seats::Seat>,
    /// which of its chats is open, the first one is the session itself
    pub talk: u32,
    /// a new chat was asked for when there were this many
    opening: Option<usize>,
    /// one that gets a new name or is about to be deleted
    chat_deed: Option<(u32, String, bool)>,
    /// pictures for the next message, and what was typed in the other chats
    pub clips: Clips,
    drafts: Vec<(u32, String, Clips)>,
    adding: Option<mpsc::Receiver<Option<Vec<PathBuf>>>>,
    pasted_at: f64,
    pub watch: watch::Watch,
    /// our friend knows what our agent can run on
    offered: bool,
    past_talk: (u64, u32),
    pub tab: Tab,
    pub status: Arc<Mutex<[Status; 3]>>,
    pub relay: Arc<Mutex<Relay>>,
    pub ways: Vec<(&'static str, std::net::Ipv4Addr)>,
    pub logs: Option<Vec<Log>>,
    pub changes: Arc<Mutex<Vec<Change>>>,
    pub run: Option<Job>,
    pub code_in: String,
    /// a short code we are looking up, and the last one that led nowhere
    seek: Option<(String, mpsc::Receiver<Result<String, String>>)>,
    lost: Option<(String, String)>,
    /// the friend list, and whether it is switched on
    pub pals: Pals,
    reach: bool,
    /// what our friends know about us: the name, and if we are busy
    shown: Option<(String, bool)>,
    pal_in: String,
    /// friends who get an invite once the session is open
    pub picks: Vec<String>,
    /// friends of a session that was opened again, who get theirs once they are online
    waits: Vec<String>,
    /// friends whose agent we need for a past session, and its task
    wants: Vec<(String, String)>,
    /// the past session an invite goes on with
    old: Option<Log>,
    /// the box with the invite, during a session
    pub asking: bool,
    hosting: bool,
    gave: f64,
    /// whose agent is at the door, by the code we were given
    pub visit: Option<String>,
    /// that agent may use the screen too, asked again for everyone
    pub screen: bool,
    pub words: String,
    answer: String,
    pub cmd: String,
    pub files: files::Files,
    rt: tokio::runtime::Runtime,
    wake: Wake,
    to_friend: bool,
    born: Vec<f64>,
    pub chat: chat::Chat,
    /// when our agent was last seen writing
    wrote: f64,
    pulses: Vec<(f64, bool)>,
    sent: u32,
    got: u32,
    epoch: u32,
    tab_at: f64,
    seen: Seen,
    /// the message limit the session knows, and the size the app is shown in
    limit: u32,
    zoom: u8,
    snap: Arc<Mutex<Option<(PathBuf, Arc<Snap>)>>>,
    snapping: Arc<AtomicBool>,
    diffing: Arc<AtomicBool>,
    diff_at: f64,
    pick: usize,
    armed: Option<(String, f64)>,
    /// a past session that gets a new name, and one that is about to be deleted
    naming: Option<(u64, String)>,
    dropping: Option<u64>,
    pub log_at: usize,
    /// when to read the saved sessions again, after one was started or ended
    reload: f64,
    was_live: bool,
    /// when the friend came in, and when the work was done
    met_at: f64,
    done_at: Option<f64>,
    tide: tide::Tide,
    /// which page is up
    scene: (Tab, u8, usize),
    task: Option<(Kind, Job)>,
    typed: String,
    consent: Option<Kind>,
    copied: f64,
    /// the session on screen has the whole PC, whatever is picked since
    base: Option<bool>,
    /// what each agent can run on, once we asked it
    pub models: Arc<Mutex<[Option<Vec<Model>>; 3]>>,
    looked: [bool; 3],
    asked_dir: Option<mpsc::Receiver<Option<PathBuf>>>,
    giving: Option<mpsc::Receiver<Option<Vec<PathBuf>>>>,
    toast: Option<(String, f64)>,
    /// a new version, and the box about it
    pub fresh: update::Now,
    pub fresh_open: bool,
    next_look: f64,
    /// opens again after it closed, as the new version
    restart: bool,
    /// the box with what changed, for those who had the app before
    pub news: bool,
    old_hand: bool,
    leaving: bool,
    styled: Option<f32>,
    saved: Cfg,
    probe: bool,
    /// the folder that was there a moment ago, asking the disk takes long
    there: RefCell<Option<(String, Instant)>>,
    /// the saved sessions while they are read
    loading: Option<mpsc::Receiver<Vec<Log>>>,
    pub rows: chat::Rows,
    past_rows: chat::Rows,
}

impl App {
    /// `probe` is off in tests, so they never touch the real agents or settings.
    pub fn new(ctx: &egui::Context, cfg: Cfg, probe: bool) -> Self {
        theme::fonts(ctx);
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(3).enable_all().build().expect("runtime");
        let c = ctx.clone();
        let wake: Wake = Arc::new(move || c.request_repaint());
        let core = Core::new(rt.handle(), wake.clone(), Opts::default(), probe);
        core.act(Do::Auto(cfg.take));
        let intro = match (cfg.ready, cfg.intro && probe) {
            (false, _) => Some(Intro::new(true)),
            (true, true) => Some(Intro::new(false)),
            _ => None,
        };
        let mut app = Self {
            intro,
            logo: Logo::new(ctx),
            bye: None,
            clear: false,
            exit: None,
            ended: None,
            core,
            id: 0,
            last: 0,
            seats: vec![],
            talk: 0,
            opening: None,
            chat_deed: None,
            clips: Default::default(),
            drafts: vec![],
            adding: None,
            pasted_at: -9.0,
            watch: Default::default(),
            offered: false,
            past_talk: (0, 0),
            tab: Tab::Session,
            status: Arc::new(Mutex::new([Status::Checking, Status::Checking, Status::Checking])),
            relay: Arc::new(Mutex::new(Relay::Checking)),
            ways: vec![],
            logs: None,
            changes: Default::default(),
            run: None,
            code_in: String::new(),
            seek: None,
            lost: None,
            pals: Pals::off(),
            reach: false,
            shown: None,
            pal_in: String::new(),
            picks: vec![],
            waits: vec![],
            wants: vec![],
            old: None,
            asking: false,
            hosting: false,
            gave: -9.0,
            visit: None,
            screen: false,
            words: String::new(),
            answer: String::new(),
            cmd: cfg.cmds.first().cloned().unwrap_or_default(),
            files: Default::default(),
            rt,
            wake,
            to_friend: false,
            born: vec![],
            chat: Default::default(),
            wrote: -9.0,
            pulses: vec![],
            sent: 0,
            got: 0,
            epoch: 0,
            tab_at: -9.0,
            seen: Default::default(),
            limit: cfg.limit(),
            zoom: 1,
            snap: Default::default(),
            snapping: Default::default(),
            diffing: Default::default(),
            diff_at: 0.0,
            pick: 0,
            armed: None,
            naming: None,
            dropping: None,
            log_at: 0,
            reload: 0.0,
            was_live: false,
            met_at: -9.0,
            done_at: None,
            tide: Default::default(),
            scene: (Tab::Session, 0, 0),
            task: None,
            typed: String::new(),
            consent: None,
            copied: -9.0,
            base: None,
            models: Default::default(),
            looked: [false; 3],
            asked_dir: None,
            giving: None,
            toast: None,
            fresh: Default::default(),
            fresh_open: false,
            next_look: 0.0,
            restart: false,
            news: false,
            old_hand: cfg.ready,
            leaving: false,
            styled: None,
            saved: cfg.clone(),
            cfg,
            probe,
            there: Default::default(),
            loading: None,
            rows: Default::default(),
            past_rows: Default::default(),
        };
        if probe {
            update::exe();
            update::sweep();
            app.check_agents();
            app.check_net();
        }
        app
    }

    pub fn check_agents(&self) {
        for (n, k) in kinds.into_iter().enumerate() {
            let (st, wake) = (self.status.clone(), self.wake.clone());
            st.lock().unwrap()[n] = Status::Checking;
            self.rt.spawn(async move {
                let s = k.status().await;
                st.lock().unwrap()[n] = s;
                wake();
            });
        }
    }

    pub fn check_net(&mut self) {
        self.ways = net::ways();
        let (r, wake) = (self.relay.clone(), self.wake.clone());
        *r.lock().unwrap() = Relay::Checking;
        self.rt.spawn(async move {
            let got = net::probe().await;
            *r.lock().unwrap() = got.map_or(Relay::Down, |d| Relay::Ok(d.as_millis() as u32));
            wake();
        });
    }

    fn pal(&self, ctx: &egui::Context) -> Pal {
        let t = motion::hop(ctx, egui::Id::unique("theme"), self.cfg.light as u8 as f32, 0.4, self.cfg.still);
        let heat = motion::hop(ctx, egui::Id::unique("heat"), (self.may() as u8).min(2) as f32, 0.7, self.cfg.still);
        Pal { heat: heat.clamp(0.0, 2.0), ..Pal::between(t.clamp(0.0, 1.0), self.cfg.still) }
    }

    pub fn agent_status(&self, k: Kind) -> Status {
        let n = kinds.iter().position(|x| *x == k).unwrap_or(0);
        self.status.lock().unwrap()[n].clone()
    }

    /// Our agent has the whole PC and no project folder.
    fn whole(&self) -> bool {
        !self.cfg.remote && self.base.unwrap_or(self.cfg.access == Access::Full && self.cfg.pc)
    }

    /// The name of where we work.
    fn place(&self) -> Option<String> {
        if self.whole() {
            return Some("This PC".into());
        }
        let d = self.folder()?;
        Some(d.file_name().unwrap_or(d.as_os_str()).to_string_lossy().into_owned())
    }

    /// A friend's agent works here, or is about to.
    fn lends(&self) -> bool {
        self.cfg.remote && (self.visit.is_some() || self.guest())
    }

    fn folder(&self) -> Option<PathBuf> {
        if self.whole() {
            return std::env::home_dir();
        }
        let dir = if self.lends() { &self.cfg.share } else { &self.cfg.dir };
        let d = Path::new(dir);
        let mut there = self.there.borrow_mut();
        if !there.as_ref().is_some_and(|(k, t)| k == dir && t.elapsed() < Duration::from_secs(1)) {
            *there = (!dir.is_empty() && d.is_dir()).then(|| (dir.clone(), Instant::now()));
        }
        there.is_some().then(|| d.into())
    }

    fn live(&self) -> bool {
        self.core.state.lock().unwrap().phase == Phase::Live
    }

    fn tell(&mut self, s: &str, now: f64) {
        self.toast = Some((s.into(), now));
    }

    /// How others in a session can become our friends.
    fn card(&self) -> Option<pals::Card> {
        self.pals.list.lock().unwrap().me.clone()
    }

    fn go(&self) -> Option<Go> {
        let k = self.cfg.kind;
        Some(Go {
            kind: k,
            exe: k.find()?,
            dir: self.folder()?,
            access: self.cfg.access,
            tune: self.tune(k),
            name: self.cfg.name.trim().into(),
            cap: self.cfg.limit(),
            keep: self.cfg.keep,
            screen: false,
            card: self.card(),
            old: None,
        })
    }

    fn notify(&self, ctx: &egui::Context, title: &str, text: &str) {
        let ctx = ctx.clone();
        let text: String = text.chars().take(160).collect();
        notify::send(title, &text, self.cfg.sound, move || {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(ViewportCommand::Focus);
            ctx.request_repaint();
        });
    }

    /// Tells about what is new while the app is not in front.
    fn alert(&mut self, ctx: &egui::Context, front: bool) {
        let shared = self.core.state.clone();
        let st = shared.lock().unwrap();
        // what waits for you in any of its chats
        let (mut asks, mut mood) = (st.asks.clone(), st.mood);
        for (_, c) in &st.chats {
            let k = c.state.lock().unwrap();
            asks.extend(k.asks.iter().cloned());
            if matches!(k.mood, Mood::NeedsYou | Mood::Limit | Mood::Failed) {
                mood = k.mood;
            }
        }
        let mut said = st.items.iter().filter(|i| !i.mine && i.sort == Sort::Human);
        let (calls, wishes) = {
            let l = self.pals.list.lock().unwrap();
            (l.calls.clone(), l.wishes.clone())
        };
        let new = Seen {
            // while you are away only what is left to you counts
            asks: asks.iter().filter(|a| st.away.is_none() || crate::away::mine(a)).count(),
            gifts: st.gifts.iter().filter(|g| !g.key.0).count(),
            mood,
            live: st.phase == Phase::Live,
            said: said.clone().count(),
            calls: calls.len(),
            wishes: wishes.len(),
        };
        let was = std::mem::replace(&mut self.seen, new);
        let new = &self.seen;
        let away = ctx.input(|i| i.viewport().focused == Some(false) || i.viewport().minimized == Some(true));
        if !self.probe || !away {
            return;
        }
        let friend = st.peer().map_or("Your friend", |p| &p.name);
        let agent = st.peer().filter(|_| st.role == Role::Guest).map_or(&st.agent, |p| &p.agent);
        let changed = new.mood != was.mood;
        if self.cfg.need {
            if let Some(a) = asks.last().filter(|_| new.asks > was.asks) {
                let head = match a.what {
                    What::Question => format!("{agent} has a question"),
                    _ if a.id.starts_with("knock") => format!("{} wants to join your session", a.who),
                    What::Other if st.role == Role::Lead => format!("{} wants to tell {agent} something", a.who),
                    _ => format!("{agent} asks for your permission"),
                };
                self.notify(ctx, &head, if a.why.is_empty() { &a.title } else { &a.why });
            }
            match new.mood {
                Mood::NeedsYou if changed => {
                    self.notify(ctx, &format!("{} is waiting for your answer", st.agent), "Open Duobug to reply.")
                }
                Mood::Limit if changed => {
                    self.notify(ctx, "The agents reached your message limit", "Open Duobug to let them go on.")
                }
                Mood::Failed if changed => {
                    self.notify(ctx, &format!("{} could not finish its turn", st.agent), "Open Duobug to try again.")
                }
                _ => {}
            }
        }
        if self.cfg.done && changed && new.mood == Mood::Solved {
            self.notify(ctx, "The work is done", &st.task);
        }
        if self.cfg.friend {
            if new.live && !was.live {
                self.notify(ctx, &format!("{friend} is here"), "You are connected and can start.");
            }
            if let Some(g) = st.gifts.iter().rfind(|g| !g.key.0).filter(|_| new.gifts > was.gifts) {
                let word = if st.auto { "sends you files" } else { "wants to give you files" };
                self.notify(ctx, &format!("{} {word}", g.who), &g.name);
            }
            if let Some(i) = said.next_back().filter(|_| new.said > was.said) {
                self.notify(ctx, &i.name, &i.text);
            }
            if let Some(c) = calls.last().filter(|_| front && new.calls > was.calls) {
                let word = if c.again { "wants to go on with a session" } else { "invites you" };
                self.notify(
                    ctx,
                    &format!("{} {word}", c.name),
                    if c.task.is_empty() { "Open Duobug to answer." } else { &c.task },
                );
            }
            if let Some(w) = wishes.last().filter(|_| front && new.wishes > was.wishes) {
                self.notify(ctx, &format!("{} wants to be friends", w.name), "Open Duobug to answer.");
            }
        }
    }

    fn set_folder(&mut self, d: String) {
        if self.lends() {
            self.cfg.share = d;
        } else {
            (self.cfg.dir, self.cfg.pc) = (d, false);
        }
    }

    /// From any file manager, let go over the window: a folder to work in, or files for the others.
    fn dropped(&mut self, all: Vec<PathBuf>, now: f64) {
        if self.live() {
            return self.give(all, now);
        }
        let f = all[0].as_path();
        let Some(dir) = (if f.is_dir() { Some(f) } else { f.parent() }) else { return };
        if self.core.state.lock().unwrap().phase != Phase::Idle {
            return self.tell("Wait until your friend is here", now);
        }
        self.set_folder(dir.to_string_lossy().into_owned());
        self.tell(&format!("Working in {}", dir.file_name().unwrap_or(dir.as_os_str()).to_string_lossy()), now);
    }

    /// Shown while files hang over the window.
    fn catch(&self, ctx: &egui::Context, p: &Pal) {
        let over = ctx.input(|i| !i.raw.hovered_files.is_empty());
        let k = motion::hop(ctx, egui::Id::unique("catch"), over as u8 as f32, 0.2, p.still).clamp(0.0, 1.0);
        if k > 0.0 {
            let paint = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("catch")));
            let r = ctx.viewport_rect();
            let (pic, word) = match self.live() {
                true => (ic::UPLOAD_SIMPLE, "Drop to give it to everyone in the session"),
                false => (ic::FOLDER_OPEN, "Drop a folder to work in it"),
            };
            paint.rect_filled(r, 0, p.bg.gamma_multiply(0.86 * k));
            paint.rect_stroke(r.shrink(18.0), 18, Stroke::new(2.0, p.you.gamma_multiply(k)), StrokeKind::Inside);
            let at = r.center();
            paint.text(at - vec2(0.0, 26.0), Align2::CENTER_CENTER, pic, reg(40.0), p.you.gamma_multiply(k));
            paint.text(at + vec2(0.0, 18.0), Align2::CENTER_CENTER, word, med(16.0), p.text.gamma_multiply(k));
        }
    }

    fn choose_folder(&mut self) {
        let (tx, rx) = mpsc::channel();
        let (dir, wake) = (self.folder(), self.wake.clone());
        // the system dialog blocks, so it gets its own thread
        std::thread::spawn(move || {
            let mut d = rfd::FileDialog::new().set_title("Choose the project folder");
            if let Some(p) = dir {
                d = d.set_directory(p);
            }
            let _ = tx.send(d.pick_folder());
            wake();
        });
        self.asked_dir = Some(rx);
    }

    /// How high the light at the bottom of the page stands, and how strong it is. It is only there
    /// while something is going on, never at rest.
    fn swell(&self, act: u8, now: f64) -> (f32, f32) {
        let mood = {
            let s = self.core.state.lock().unwrap();
            match s.peer() {
                Some(q) if s.role == Role::Guest && s.mood == Mood::Idle => q.mood,
                _ => s.mood,
            }
        };
        let k = [0.7, 1.0, 1.4, 1.4][self.may() as usize];
        match (self.tab, act) {
            _ if !self.cfg.waves => (0.0, 0.0),
            (Tab::Session, 1) => (0.5, 1.0),
            // a last swell when both are in, then it makes room for the words
            (Tab::Session, 2) if now - self.met_at < 1.1 => (0.72, 1.2),
            (Tab::Session, 2) if self.done_at.is_some_and(|t| now - t < 2.6) => (0.42, 0.9),
            (Tab::Session, 2) if self.live() && mood == Mood::Working => (0.22 * k, 0.5 * k),
            _ => (0.0, 0.0),
        }
    }

    fn need_folder(&mut self, ui: &mut Ui, p: &Pal) {
        ui.add_space(ui.available_height() * 0.32);
        ui.vertical_centered(|ui| {
            say(ui, "No project folder yet", bold(20.0), p.text);
            say(ui, "Choose the folder of the project you want to work on.", reg(14.0), p.muted);
            ui.add_space(8.0);
            if btn(ui, p, Look::Main, ic::FOLDER, "Choose folder").clicked() {
                self.choose_folder();
            }
        });
    }

    /// Keeps the friend list and the app in step.
    fn friends(&mut self, ctx: &egui::Context, busy: bool, now: f64) {
        if self.probe && self.reach != self.cfg.reach {
            self.reach = self.cfg.reach;
            self.shown = None;
            let name = self.cfg.name.trim().to_owned();
            self.pals = match self.reach {
                true => Pals::start(self.rt.handle(), self.wake.clone(), name, Some(store::root()), Opts::default()),
                false => Pals::off(),
            };
        }
        // not while the name is still being typed
        let me = (self.cfg.name.trim().to_owned(), busy);
        if self.shown.as_ref() != Some(&me) && ctx.memory(|m| m.focused().is_none()) {
            self.pals.act(pals::Do::Me(me.0.clone(), busy));
            self.shown = Some(me);
        }
        let news = std::mem::take(&mut self.pals.list.lock().unwrap().news);
        if let Some(s) = news.last() {
            self.tell(s, now);
        }
    }

    /// Calls whoever this session still waits for.
    fn invites(&mut self, hosting: bool) {
        if hosting && !self.picks.is_empty() {
            for id in std::mem::take(&mut self.picks) {
                self.call_friend(&id);
            }
        }
        let ready: Vec<String> = {
            let l = self.pals.list.lock().unwrap();
            l.friends.iter().filter(|f| f.on).map(|f| f.id.clone()).collect()
        };
        if hosting && !self.waits.is_empty() {
            let (go, stay): (Vec<String>, Vec<String>) =
                std::mem::take(&mut self.waits).into_iter().partition(|id| ready.contains(id));
            self.waits = stay;
            for id in go {
                self.call_friend(&id);
            }
        }
        self.wants.retain(|(id, task)| {
            let on = ready.contains(id);
            if on {
                self.pals.act(pals::Do::Want { to: id.clone(), task: task.clone() });
            }
            !on
        });
        if self.hosting && !hosting {
            self.waits.clear();
            // the invites lead nowhere any more
            self.pals.act(pals::Do::Hang);
            self.asking = false;
        }
        self.hosting = hosting;
    }

    fn take_snap(&self, dir: PathBuf) {
        if self.snapping.swap(true, Ordering::SeqCst) {
            return;
        }
        let (snap, busy, ch, wake) = (self.snap.clone(), self.snapping.clone(), self.changes.clone(), self.wake.clone());
        self.rt.spawn_blocking(move || {
            let s = Arc::new(Snap::take(&dir));
            let mut ch = ch.lock().unwrap();
            *snap.lock().unwrap() = Some((dir, s));
            ch.clear();
            drop(ch);
            busy.store(false, Ordering::SeqCst);
            wake();
        });
    }

    fn refresh_changes(&mut self, now: f64) {
        if now - self.diff_at < 2.0 || self.diffing.swap(true, Ordering::SeqCst) {
            return;
        }
        self.diff_at = now;
        let (snap, busy, ch, wake) = (self.snap.clone(), self.diffing.clone(), self.changes.clone(), self.wake.clone());
        self.rt.spawn_blocking(move || {
            // no lock is held while the files are read, or the window would stand still
            let now = || snap.lock().unwrap().as_ref().map(|s| s.1.clone());
            let (old, s) = {
                let ch = ch.lock().unwrap();
                (ch.clone(), now())
            };
            if let Some(s) = s {
                let new = s.update(&old);
                let mut ch = ch.lock().unwrap();
                let same = new.len() == ch.len() && new.iter().zip(ch.iter()).all(|(a, b)| a.same(b));
                // unless a new snapshot was taken meanwhile
                if !same && now().is_some_and(|n| Arc::ptr_eq(&n, &s)) {
                    *ch = new;
                    wake();
                }
            }
            busy.store(false, Ordering::SeqCst);
        });
    }

    fn tick(&mut self, ctx: &egui::Context, now: f64) {
        if ctx.input(|i| !i.events.is_empty()) {
            ctx.data_mut(|d| d.insert_temp(egui::Id::unique("touched"), now));
        }
        let p = self.pal(ctx);
        // the text colour stands for how far the change of theme is
        let look = p.text.r() as f32;
        if self.styled != Some(look) {
            theme::style(ctx, &p);
            self.styled = Some(look);
        }
        if let Some(rx) = &self.asked_dir
            && let Ok(d) = rx.try_recv()
        {
            if let Some(d) = d {
                let d = d.to_string_lossy().into_owned();
                self.set_folder(d);
            }
            self.asked_dir = None;
        }
        let fell: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        if !fell.is_empty() {
            self.dropped(fell, now);
        }
        self.chosen(now);
        self.look_out(ctx, now);
        // the first look at a folder is the state "Changes" compares with
        if self.probe
            && self.local()
            && !self.whole()
            && let Some(d) = self.folder()
        {
            let have = self.snap.lock().is_ok_and(|s| s.as_ref().is_some_and(|s| s.0 == d));
            if !have {
                self.take_snap(d);
            }
        }
        let mut busy = self.pulse(ctx, now);
        self.behind(|a| busy |= a.pulse(ctx, now));
        self.read_logs(now);
        self.friends(ctx, busy, now);

        let limit = self.cfg.limit();
        // not while the number is still being typed
        if limit != self.limit && ctx.memory(|m| m.focused().is_none()) {
            self.limit = limit;
            self.core.act(Do::Cap(limit));
        }
        if self.cfg.zoom != self.zoom {
            self.zoom = self.cfg.zoom;
            ctx.set_zoom_factor([0.9, 1.0, 1.15][self.zoom.min(2) as usize]);
            ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(vec2(900.0, 600.0)));
        }

        if self.probe {
            // wait for a pause in typing before writing to disk
            if self.cfg != self.saved && !ctx.input(|i| i.pointer.any_down() || !i.keys_down.is_empty()) {
                store::save(&self.cfg);
                self.saved = self.cfg.clone();
            }
        }
        let (asked, seen) = ctx.input(|i| (i.viewport().close_requested(), i.viewport().minimized != Some(true)));
        // asking to close again while it plays closes at once
        if asked && self.bye.is_none() {
            if !self.leaving && self.files.dirty() > 0 {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                self.leaving = true;
            } else if seen && self.cfg.outro && !self.cfg.still && self.intro.is_none() {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                (self.leaving, self.bye) = (false, Some(0.0));
                self.stop();
            }
        }
    }

    /// Follows one session, on screen or not. Returns whether it is going on.
    fn pulse(&mut self, ctx: &egui::Context, now: f64) -> bool {
        self.base = match self.core.state.lock().unwrap().phase {
            Phase::Idle => None,
            _ => self.base.or(Some(self.whole())),
        };
        let gone = self.talk > 0 && self.core.state.lock().unwrap().chats.iter().all(|c| c.0 != self.talk);
        if gone {
            self.to_chat(0);
        }
        let (role, epoch) = {
            let s = self.core.state.lock().unwrap();
            (s.role, s.epoch)
        };
        if epoch != self.epoch {
            self.epoch = epoch;
            (self.sent, self.got) = (0, 0);
            if self.probe
                && role != Role::Lead
                && !self.whole()
                && let Some(d) = self.folder()
            {
                self.take_snap(d);
            }
        }
        if role == Role::Lead && !self.offered {
            let k = self.core.state.lock().unwrap().kind;
            if let Some(all) = self.offers(k) {
                self.core.act(Do::Models(all));
                self.offered = true;
            }
        }
        let main = self.core.state.clone();
        let shared = self.line().state;
        let st = shared.lock().unwrap();
        while self.born.len() < st.items.len() {
            self.born.push(now);
        }
        self.born.truncate(st.items.len());
        if st.sent > self.sent {
            self.pulses.push((now, true));
        }
        if st.got > self.got {
            self.pulses.push((now, false));
        }
        (self.sent, self.got) = (st.sent, st.got);
        // the chats have their own words, the rest is the same for the whole session
        drop(st);
        let st = main.lock().unwrap();
        self.done_at = (st.phase == Phase::Live && st.mood == Mood::Solved).then(|| self.done_at.unwrap_or(now));
        self.pulses.retain(|(t, _)| now - t < wire::flight);
        let live = st.phase == Phase::Live;
        if live != self.was_live {
            self.was_live = live;
            if live {
                self.met_at = now;
            }
            self.reload = now + 0.6;
            ctx.request_repaint_after_secs(0.7);
        }
        let (busy, hosting) = (!matches!(st.phase, Phase::Idle | Phase::Ended), st.desk.is_some());
        drop(st);
        self.offered &= busy;
        self.invites(hosting);
        busy
    }

    fn read_logs(&mut self, now: f64) {
        let due = self.logs.is_none() || self.reload > 0.0 && now > self.reload;
        if due && self.probe && self.loading.is_none() {
            self.reload = 0.0;
            let ((tx, rx), wake) = (mpsc::channel(), self.wake.clone());
            std::thread::spawn(move || {
                let _ = tx.send(store::logs());
                wake();
            });
            self.loading = Some(rx);
        }
        if let Some(new) = self.loading.as_ref().and_then(|r| r.try_recv().ok()) {
            self.loading = None;
            // a new one moves the others down, the one that is open stays open
            let open = self.logs.iter().flatten().nth(self.log_at).map(|l| l.at);
            self.log_at = new.iter().position(|l| Some(l.at) == open).unwrap_or(self.log_at);
            self.logs = Some(new);
        }
    }

    /// Ends whatever runs, once.
    fn stop(&mut self) {
        if self.ended.is_none() {
            for j in self.run.iter().chain(self.task.as_ref().map(|t| &t.1)) {
                j.stop();
            }
            self.core.act(Do::End);
            self.behind(|a| a.core.act(Do::End));
            self.pals.act(pals::Do::Quit);
            self.ended = Some(Instant::now());
        }
    }

    pub fn install(&mut self, k: Kind) {
        let c = proc::script(k.install().0);
        self.typed.clear();
        self.task = Some((k, proc::job(self.rt.handle(), &format!("Installing {}", k.name()), c, self.wake.clone())));
    }

    pub fn sign_in(&mut self, k: Kind) {
        if let Some(c) = k.sign_in() {
            self.typed.clear();
            self.task = Some((k, proc::job(self.rt.handle(), &format!("Signing in to {}", k.name()), c, self.wake.clone())));
        }
    }

    fn popups(&mut self, ctx: &egui::Context, p: &Pal, now: f64) {
        let frame = Frame::new().fill(p.panel).stroke(Stroke::new(1.0, p.line)).corner_radius(14).inner_margin(24);
        if let Some(k) = self.consent {
            let (mut yes, mut no) = (false, false);
            let m = motion::dialog(ctx, "consent", frame, p.still, |ui| {
                ui.set_width(420.0);
                say(ui, &format!("Install {}?", k.name()), bold(20.0), p.text);
                say(
                    ui,
                    &format!("This downloads {} from the official {} installer.", k.install().1, k.name()),
                    reg(14.0),
                    p.muted,
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    yes = btn(ui, p, Look::Main, ic::DOWNLOAD_SIMPLE, "Download and install").clicked();
                    no = btn(ui, p, Look::Quiet, "", "Not now").clicked();
                });
            });
            if yes {
                self.install(k);
            }
            if yes || no || m.should_close() {
                self.consent = None;
            }
        }
        if let Some((k, job)) = &self.task {
            let k = *k;
            let (over, lines) = (job.over(), job.out.lock().unwrap().text());
            // sign in pages are printed as a link in case the browser did not open
            let link = lines.split_whitespace().find(|w| w.starts_with("https://")).map(str::to_owned);
            let mut close = false;
            motion::dialog(ctx, "task-box", frame, p.still, |ui| {
                ui.set_width(560.0);
                ui.horizontal(|ui| {
                    if over.is_none() {
                        let (r, _) = ui.allocate_exact_size(vec2(22.0, 26.0), Sense::hover());
                        parts::spinner(ui, r.center(), 8.0, p.you, self.cfg.still);
                    }
                    say(ui, &job.title, bold(20.0), p.text);
                });
                let hint = match over {
                    None if job.title.starts_with("Sign") => "Finish in the browser window that opened. This closes by itself.",
                    None => "This can take a few minutes on a slow line.",
                    Some(0) => "Done.",
                    Some(_) => "That did not work. The details are below.",
                };
                say(ui, hint, reg(14.0), p.muted);
                Frame::new().fill(p.bg).corner_radius(8).inner_margin(12).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    egui::ScrollArea::vertical().max_height(220.0).stick_to_bottom(true).show(ui, |ui| {
                        say(ui, if lines.is_empty() { "Starting" } else { &lines }, theme::mono(12.5), p.muted);
                    });
                });
                if over.is_none() && job.title.starts_with("Sign") {
                    let r = parts::field(
                        ui,
                        p,
                        "task-in",
                        &mut self.typed,
                        "If it asks for a code, paste it here and press Enter",
                        560.0,
                    );
                    if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) && !self.typed.is_empty() {
                        job.type_line(self.typed.trim());
                        self.typed.clear();
                    }
                }
                ui.horizontal(|ui| {
                    if let Some(l) = link.filter(|_| over.is_none())
                        && btn(ui, p, Look::Plain, ic::SIGN_IN, "Open the page again").clicked()
                    {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(l));
                    }
                    close = btn(
                        ui,
                        p,
                        if over.is_some() { Look::Main } else { Look::Quiet },
                        "",
                        if over.is_some() { "Close" } else { "Cancel" },
                    )
                    .clicked();
                });
            });
            if close && over.is_none() {
                job.stop();
            }
            if close || over == Some(0) {
                self.task = None;
                if over == Some(0) {
                    self.cfg.kind = k;
                }
                self.check_agents();
            }
        }
        if self.leaving {
            let n = self.files.dirty();
            let (mut save, mut drop_, mut stay) = (false, false, false);
            let m = motion::dialog(ctx, "leave", frame, p.still, |ui| {
                ui.set_width(400.0);
                say(ui, "Save before closing?", bold(20.0), p.text);
                say(ui, &format!("{n} {} unsaved changes.", if n == 1 { "file has" } else { "files have" }), reg(14.0), p.muted);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    save = btn(ui, p, Look::Main, ic::FLOPPY_DISK, "Save and close").clicked();
                    drop_ = btn(ui, p, Look::Bad, "", "Discard").clicked();
                    stay = btn(ui, p, Look::Quiet, "", "Stay").clicked();
                });
            });
            if save {
                self.files.save_all();
            }
            let lost = save && self.files.dirty() > 0;
            if lost {
                self.tell("Some files could not be saved, so nothing was closed", now);
            } else if save || drop_ {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            if lost || stay || !(save || drop_) && m.should_close() {
                (self.leaving, self.restart) = (false, false);
            }
        }
        self.chat_box(ctx, p, frame);
        self.past_box(ctx, p, frame, now);
        self.news_box(ctx, p);
        self.fresh_box(ctx, p);
        if let Some((s, at)) = &self.toast {
            let age = (now - at) as f32;
            // long enough to read it
            let stay = 2.0 + s.chars().count() as f32 * 0.03;
            if age > stay {
                self.toast = None;
            } else {
                let go = 1.0 - ease((age - stay + 0.3) / 0.3);
                let (t, y) = (ease(age / 0.2) * go, motion::land(age / 0.4) * go);
                egui::Area::new(egui::Id::unique("toast"))
                    .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -30.0 + 18.0 * (1.0 - y)))
                    .interactable(false)
                    .show(ctx, |ui| {
                        ui.multiply_opacity(t);
                        Frame::new().fill(p.text).corner_radius(9).inner_margin(egui::Margin::symmetric(16, 10)).show(ui, |ui| {
                            ui.label(egui::RichText::new(s).font(med(14.0)).color(p.bg));
                        });
                    });
                // it only moves when it comes and goes
                let rest = if age < 0.4 { 0.0 } else { (stay - 0.3 - age).max(0.0) };
                ctx.request_repaint_after_secs(rest);
            }
        }
    }

    fn ready_text(&self) -> String {
        let k = self.cfg.kind;
        match self.agent_status(k) {
            Status::Checking => format!("Checking {}", k.name()),
            Status::Ready => format!("{} is ready", k.name()),
            Status::SignIn => format!("{} needs a sign in", k.name()),
            Status::Missing => format!("{} is not installed", k.name()),
        }
    }
}

impl eframe::App for App {
    /// Also runs while the window is minimized, when nothing is drawn.
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.alert(ctx, true);
        self.behind(|a| a.alert(ctx, false));
    }

    /// Nothing, so the closing animation can uncover what is behind the window.
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let now = ui.input(|i| i.time);
        self.tick(&ctx, now);
        let p = self.pal(&ctx);
        let still = self.cfg.still;
        if self.bye.is_some_and(|t| t >= intro::hide) {
            return self.farewell(&ctx, &p, frame);
        }
        if self.intro_page(ui, &p, now) {
            self.tab_at = now;
            self.popups(&ctx, &p, now);
            motion::leftovers(&ctx, still);
            return shell::edges(&ctx, &p);
        }
        let open = motion::hop(&ctx, egui::Id::unique("side-open"), self.cfg.side as u8 as f32, 0.3, still);
        // after the intro the sidebar slides in and the page rises
        let entered = self.entered();
        let leave = soft(self.bye.unwrap_or(0.0) / intro::hide);
        let open = open * soft(span(entered, 0.05, 0.6)) * (1.0 - leave);
        let all = ui.max_rect();
        ui.painter().rect_filled(all, 0, p.shell);
        let left = shell::side * open + 8.0 * (1.0 - open);
        let page = Rect::from_min_max(all.min + vec2(left, shell::tall), all.max - vec2(8.0, 8.0));
        ui.painter().rect(page, 12, p.bg, Stroke::new(1.0, p.line), StrokeKind::Inside);
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique("page-rect"), page));
        let phase = self.core.state.lock().unwrap().phase.clone();
        let act = match phase {
            Phase::Idle => 0,
            Phase::Opening | Phase::Joining | Phase::Knocking | Phase::Inviting { .. } => 1,
            Phase::Live | Phase::Ended => 2,
        };
        // the waves of the intro fade out first, on top of the page
        if self.intro.is_none() {
            self.tide.go(&ctx, self.swell(act, now), still);
            if !still {
                self.tide.drift(ctx.input(|i| i.unstable_dt).min(0.05) * p.by([-0.4, 0.0, 1.0]));
            }
            self.tide.draw(ui.painter(), page.shrink(1.0), 11.0, &p);
        }
        let bare = |p: Panel| p.resizable(false).show_separator_line(false).frame(Frame::NONE);
        bare(Panel::top("title").exact_size(shell::tall)).show(ui, |ui| self.title_bar(ui, &p, open.clamp(0.0, 1.0)));
        if open > 0.0 {
            bare(Panel::left("side").exact_size(shell::side * open)).show(ui, |ui| {
                // slides out as one piece instead of being squeezed
                let r = ui.max_rect();
                ui.set_clip_rect(r);
                let at = r.left_top() - vec2(shell::side * (1.0 - open), 0.0);
                let r = Rect::from_min_size(at, vec2(shell::side, r.height()));
                let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(r));
                self.sidebar(&mut inner, &p, now);
            });
        }
        let gap = egui::Margin { left: (8.0 * (1.0 - open)) as i8, right: 8, top: 0, bottom: 8 };
        let page = Frame::new().stroke(Stroke::new(1.0, Color32::TRANSPARENT)).outer_margin(gap);
        egui::CentralPanel::no_frame().frame(page).show(ui, |ui| {
            let scene = match self.tab {
                Tab::Session if act == 0 => (Tab::Session, 0, self.cfg.remote as usize + self.visit.is_some() as usize),
                Tab::Session => (Tab::Session, act, 0),
                Tab::History => (Tab::History, 0, self.log_at),
                t => (t, self.folder().is_some() as u8, 0),
            };
            if scene != self.scene {
                (self.scene, self.tab_at) = (scene, now);
            }
            // the parts of the page come in once the intro is out of the way
            motion::opened(&ctx, self.tab_at + if self.intro.is_some() { 0.35 } else { 0.0 }, still);

            let rise = 26.0 * (1.0 - glide(span(entered, 0.1, 0.75))).max(leave);
            let seen = soft(span(entered, 0.1, 0.5)) * (1.0 - leave);
            motion::moved(ui, motion::down(rise), |ui| {
                ui.multiply_opacity(seen);
                motion::swap(ui, egui::Id::unique("page"), scene, 14.0, still, |ui| match self.tab {
                    Tab::Session if act == 0 && self.cfg.remote => self.far_home(ui, &p),
                    Tab::Session if act == 0 => self.home_page(ui, &p),
                    Tab::Session if act == 1 => self.wait_page(ui, &p, &phase, now),
                    Tab::Session => self.session_page(ui, &p, now),
                    Tab::Files => self.files_page(ui, &p, now),
                    Tab::Changes => self.changes_page(ui, &p, now),
                    Tab::Run => self.run_page(ui, &p, now),
                    Tab::History => self.history_page(ui, &p, now),
                    Tab::Friends => self.friends_page(ui, &p, now),
                    Tab::Settings => self.settings_page(ui, &p),
                });
            });
        });
        self.popups(&ctx, &p, now);
        self.invite_box(&ctx, &p, now);
        self.watch_box(&ctx, &p, now);
        self.callers(&ctx, &p, now);
        self.catch(&ctx, &p);
        motion::leftovers(&ctx, still);
        self.curtain(&ctx, &p);
        self.farewell(&ctx, &p, frame);
        shell::edges(&ctx, &p);
    }

    fn on_exit(&mut self) {
        self.stop();
        // long enough to say goodbye to the friend and stop the agent
        let gone = self.ended.map_or(Duration::ZERO, |t| t.elapsed());
        std::thread::sleep(Duration::from_millis(500).saturating_sub(gone));
        if self.restart {
            let _ = std::process::Command::new(update::exe()).spawn();
        }
    }
}
