//! Several sessions at once. The one on screen lives in the app itself, the others wait in a seat
//! and trade places with it.

use std::sync::{Arc, Mutex};

use eframe::egui::{self, Id, Ui, UiBuilder, pos2, vec2};
use egui_phosphor::regular as ic;

use super::parts::{entry, icon_btn, menu, pick_in, rule};
use super::theme::Pal;
use super::{App, Clips, PathBuf, Seen, Snap, Tab, chat};
use crate::agent::{Access, Kind};
use crate::core::{Core, Do, Phase, Talk};
use crate::net::Opts;
use crate::snap::Change;
use crate::store::Log;

/// What was picked for a session, which is not the same in all of them.
#[derive(Clone)]
pub struct Picked {
    remote: bool,
    dir: String,
    share: String,
    pc: bool,
    kind: Kind,
    access: Access,
    lead: Access,
    guest: Access,
    talk: Talk,
    task: String,
    errand: String,
}

pub struct Seat {
    id: u32,
    pub core: Core,
    cfg: Picked,
    talk: u32,
    words: String,
    clips: Clips,
    drafts: Vec<(u32, String, Clips)>,
    answer: String,
    to_friend: bool,
    born: Vec<f64>,
    chat: chat::Chat,
    rows: chat::Rows,
    wrote: f64,
    pulses: Vec<(f64, bool)>,
    sent: u32,
    got: u32,
    epoch: u32,
    seen: Seen,
    was_live: bool,
    met_at: f64,
    done_at: Option<f64>,
    base: Option<bool>,
    snap: Arc<Mutex<Option<(PathBuf, Arc<Snap>)>>>,
    changes: Arc<Mutex<Vec<Change>>>,
    asking: bool,
    hosting: bool,
    picks: Vec<String>,
    waits: Vec<String>,
    visit: Option<String>,
    old: Option<Log>,
    screen: bool,
    code_in: String,
    offered: bool,
    limit: u32,
}

/// A session as the lists show it.
pub struct Open {
    /// none for the one on screen
    pub seat: Option<usize>,
    pub id: u32,
    pub at: u64,
    pub name: String,
    pub who: String,
    pub stuck: bool,
}

impl App {
    fn blank(&self) -> Seat {
        let c = &self.cfg;
        let core = Core::new(self.rt.handle(), self.wake.clone(), Opts::default(), self.probe);
        core.act(Do::Auto(c.take));
        Seat {
            id: self.last + 1,
            core,
            cfg: Picked {
                remote: c.remote,
                dir: c.dir.clone(),
                share: c.share.clone(),
                pc: c.pc,
                kind: c.kind,
                access: c.access,
                lead: c.lead,
                guest: c.guest,
                talk: c.talk,
                task: String::new(),
                errand: String::new(),
            },
            talk: 0,
            words: String::new(),
            clips: Clips::default(),
            drafts: vec![],
            answer: String::new(),
            to_friend: false,
            born: vec![],
            chat: Default::default(),
            rows: Default::default(),
            wrote: -9.0,
            pulses: vec![],
            sent: 0,
            got: 0,
            epoch: 0,
            seen: Default::default(),
            was_live: false,
            met_at: -9.0,
            done_at: None,
            base: None,
            snap: Default::default(),
            changes: Default::default(),
            asking: false,
            hosting: false,
            picks: vec![],
            waits: vec![],
            visit: None,
            old: None,
            screen: false,
            code_in: String::new(),
            offered: false,
            limit: c.limit(),
        }
    }

    fn swap(&mut self, s: &mut Seat) {
        use std::mem::swap;
        let (c, k) = (&mut self.cfg, &mut s.cfg);
        swap(&mut c.remote, &mut k.remote);
        swap(&mut c.dir, &mut k.dir);
        swap(&mut c.share, &mut k.share);
        swap(&mut c.pc, &mut k.pc);
        swap(&mut c.kind, &mut k.kind);
        swap(&mut c.access, &mut k.access);
        swap(&mut c.lead, &mut k.lead);
        swap(&mut c.guest, &mut k.guest);
        swap(&mut c.talk, &mut k.talk);
        swap(&mut c.task, &mut k.task);
        swap(&mut c.errand, &mut k.errand);
        swap(&mut self.id, &mut s.id);
        swap(&mut self.core, &mut s.core);
        swap(&mut self.talk, &mut s.talk);
        swap(&mut self.words, &mut s.words);
        swap(&mut self.clips, &mut s.clips);
        swap(&mut self.drafts, &mut s.drafts);
        swap(&mut self.answer, &mut s.answer);
        swap(&mut self.to_friend, &mut s.to_friend);
        swap(&mut self.born, &mut s.born);
        swap(&mut self.chat, &mut s.chat);
        swap(&mut self.rows, &mut s.rows);
        swap(&mut self.wrote, &mut s.wrote);
        swap(&mut self.pulses, &mut s.pulses);
        swap(&mut self.sent, &mut s.sent);
        swap(&mut self.got, &mut s.got);
        swap(&mut self.epoch, &mut s.epoch);
        swap(&mut self.seen, &mut s.seen);
        swap(&mut self.was_live, &mut s.was_live);
        swap(&mut self.met_at, &mut s.met_at);
        swap(&mut self.done_at, &mut s.done_at);
        swap(&mut self.base, &mut s.base);
        swap(&mut self.snap, &mut s.snap);
        swap(&mut self.changes, &mut s.changes);
        swap(&mut self.asking, &mut s.asking);
        swap(&mut self.hosting, &mut s.hosting);
        swap(&mut self.picks, &mut s.picks);
        swap(&mut self.waits, &mut s.waits);
        swap(&mut self.visit, &mut s.visit);
        swap(&mut self.old, &mut s.old);
        swap(&mut self.screen, &mut s.screen);
        swap(&mut self.code_in, &mut s.code_in);
        swap(&mut self.offered, &mut s.offered);
        swap(&mut self.limit, &mut s.limit);
    }

    fn phase(&self) -> Phase {
        self.core.state.lock().unwrap().phase.clone()
    }

    /// Does something for each session that is not on screen, as if it were.
    pub fn behind(&mut self, mut f: impl FnMut(&mut Self)) {
        let mut all = std::mem::take(&mut self.seats);
        for s in &mut all {
            self.swap(s);
            f(self);
            self.swap(s);
        }
        self.seats = all;
    }

    pub fn sit(&mut self, n: usize, now: f64) {
        let mut s = self.seats.remove(n);
        self.swap(&mut s);
        // one that is over is in the list of saved ones
        if s.core.state.lock().unwrap().phase == Phase::Ended {
            s.core.act(Do::Reset);
        } else {
            self.seats.push(s);
        }
        self.go_to(Tab::Session, now);
    }

    /// Makes room for a new session. The one on screen goes on behind it.
    pub fn another(&mut self, now: f64) {
        match self.phase() {
            Phase::Idle => {}
            Phase::Ended => self.core.act(Do::Reset),
            _ => {
                let idle = |s: &Seat| s.core.state.lock().unwrap().phase == Phase::Idle;
                let n = self.seats.iter().position(idle).unwrap_or_else(|| {
                    let s = self.blank();
                    self.last = s.id;
                    self.seats.push(s);
                    self.seats.len() - 1
                });
                self.sit(n, now);
            }
        }
        self.go_to(Tab::Session, now);
    }

    /// Every session that is going on, in the order they were started.
    pub fn open(&self) -> Vec<Open> {
        let one = |seat: Option<usize>, id: u32, core: &Core, seen: &Seen| {
            let s = core.state.lock().unwrap();
            let name = if s.task.is_empty() { "Joining a session".into() } else { s.task.clone() };
            let who = match s.phase {
                Phase::Live => s.names(),
                _ => "Waiting for someone".into(),
            };
            let on = !matches!(s.phase, Phase::Idle | Phase::Ended);
            on.then(|| Open { seat, id, at: s.at, name, who, stuck: seen.stuck() })
        };
        let rest = self.seats.iter().enumerate().filter_map(|(n, s)| one(Some(n), s.id, &s.core, &s.seen));
        let mut v: Vec<Open> = one(None, self.id, &self.core, &self.seen).into_iter().chain(rest).collect();
        v.sort_by_key(|o| o.id);
        v
    }

    /// On the right of the row for the current session: a new one, and the list of all that are open.
    pub fn seat_menu(&mut self, ui: &mut Ui, p: &Pal, row: egui::Rect, open: &[Open], now: f64) {
        if open.is_empty() {
            return;
        }
        let mut hit = None;
        let r = egui::Rect::from_min_max(pos2(row.right() - 68.0, row.top() + 1.0), row.max - vec2(2.0, 1.0));
        let right = egui::Layout::right_to_left(egui::Align::Center);
        let mut c = ui.new_child(UiBuilder::new().max_rect(r).layout(right).id_salt(Id::unique("seats")));
        c.spacing_mut().item_spacing.x = 0.0;
        let b = icon_btn(&mut c, p, ic::CARET_DOWN, "Open sessions");
        menu(&c, &b, |ui| {
            for o in open {
                let ink = if o.stuck { p.you } else { p.ok };
                if pick_in(ui, p, 320.0, Some((ic::CHAT_CIRCLE_DOTS, ink)), &o.name, &o.who, o.seat.is_none()) {
                    hit = Some(o.seat);
                }
            }
            rule(ui, p);
            if entry(ui, p, ic::PLUS, "New session", p.text) {
                hit = Some(Some(usize::MAX));
            }
        });
        if self.phase() != Phase::Idle && icon_btn(&mut c, p, ic::PLUS, "Start another session").clicked() {
            hit = Some(Some(usize::MAX));
        }
        match hit {
            Some(Some(usize::MAX)) => self.another(now),
            Some(Some(n)) => self.sit(n, now),
            Some(None) => self.go_to(Tab::Session, now),
            None => {}
        }
    }
}
