use eframe::egui::{self, Align, Frame, Key, Label, Layout, RichText, ScrollArea, Sense, Stroke, TextEdit, Ui, UiBuilder, vec2};
use egui_phosphor::regular as ic;

use super::glow::Glow;
use super::ink;
use super::intro::soft;
use super::mode;
use super::motion::{arrive, grow, quiet, swap};
use super::parts::{Look, btn, btn_on, card, chip, column, composer, edit, menu, pick, say, shimmer, title};
use super::theme::{Pal, bold, med, mono, reg};
use super::{App, Relay};
use crate::agent::{Access, Status, kinds};
use crate::core::{Do, Go, Phase};
use crate::net::{self, Code, Opts};

/// What the empty box suggests, one after the other.
const ideas: [&str; 5] = [
    "Something to build, change, figure out or fix",
    "Build a small game we can both play",
    "Connect my website to your server",
    "Find out why it only works on my PC",
    "Clean up the code before we share it",
];

pub const access: [(Access, &str, &str); 4] = [
    (Access::Read, "Read only", "It reads files, but never edits or runs anything"),
    (Access::Ask, "Ask me", "You approve edits and commands your agent doesn't already allow"),
    (Access::Edit, "Edit freely", "Edits in the project are allowed, commands still ask"),
    (Access::Full, "Full access", "Does anything on this PC without asking. Only with people you trust"),
];

pub fn status_word(s: &Status) -> &'static str {
    match s {
        Status::Checking => "Checking",
        Status::Ready => "Ready",
        Status::SignIn => "Sign in needed",
        Status::Missing => "Not installed",
    }
}

impl App {
    pub fn home_page(&mut self, ui: &mut Ui, p: &Pal) {
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.add_space(((ui.available_height() - 470.0) * 0.45).max(28.0));
            Frame::new().inner_margin(egui::Margin::symmetric(24, 0)).show(ui, |ui| {
                column(ui, 700.0, |ui| {
                    arrive(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            say(ui, "What should we work on together?", bold(28.0), p.text);
                            say(
                                ui,
                                "Your agent and your friends' agents team up on it, across all your PCs.",
                                reg(14.5),
                                p.muted,
                            );
                        });
                    });
                    ui.add_space(18.0);
                    arrive(ui, |ui| self.start_form(ui, p));
                    ui.add_space(32.0);
                    arrive(ui, |ui| self.join_form(ui, p));
                    ui.add_space(18.0);
                    arrive(ui, |ui| self.reach(ui, p));
                });
            });
        });
    }

    /// The suggestion in the empty box, fading over to the next one every few seconds.
    pub fn idea(&self, ui: &Ui, p: &Pal, at: egui::Pos2, list: &[&str]) {
        let every = 6.0;
        let t = if self.cfg.still { 1.0 } else { (ui.input(|i| i.time) - self.tab_at) as f32 };
        let (n, t) = ((t / every) as usize, t % every);
        let quiet = quiet(ui.ctx());
        let come = if n == 0 || quiet { 1.0 } else { soft(t / 0.7) };
        let go = if quiet { 0.0 } else { soft((t - every + 0.5) / 0.5) };
        if !self.cfg.still && (come < 1.0 || go > 0.0) {
            ui.ctx().request_repaint();
        }
        let y = 7.0 * (1.0 - come) - 7.0 * go;
        let ink = p.faint.gamma_multiply(come * (1.0 - go));
        ui.painter().text(at + vec2(0.0, y), egui::Align2::LEFT_TOP, list[n % list.len()], reg(14.0), ink);
    }

    /// Why the last try did not work.
    pub fn trouble(&self, ui: &mut Ui, p: &Pal) {
        let err = self.core.state.lock().unwrap().err.clone();
        grow(ui, egui::Id::unique("start-err"), p.still, |ui| {
            let Some(e) = &err else { return };
            Frame::new().fill(p.bad_dim).corner_radius(12).inner_margin(14).show(ui, |ui| {
                ui.set_width(ui.available_width());
                say(ui, e, reg(14.0), p.bad);
            });
        });
    }

    fn start_form(&mut self, ui: &mut Ui, p: &Pal) {
        self.trouble(ui, p);
        let id = egui::Id::unique("task");
        let why = self.missing(true);
        composer(ui, p, id, 1.0, |ui| {
            let e = edit(TextEdit::multiline(&mut self.cfg.task), p, "");
            let e = e.frame(Frame::NONE.inner_margin(egui::Margin::symmetric(6, 6)));
            let out = ink::show(ui, p, e.id(id).desired_rows(3).desired_width(f32::INFINITY));
            ui.ctx().accesskit_node_builder(id, |b| b.set_label("What to work on"));
            if self.cfg.task.is_empty() {
                self.idea(ui, p, out.galley_pos, &ideas);
            }
            ui.horizontal(|ui| {
                self.folder_chip(ui, p);
                self.agent_menu(ui, p);
                self.model_menu(ui, p, self.cfg.kind, 256.0);
                self.access_menu(ui, p);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let b = btn_on(ui, p, Look::Main, "", "Start session", why.is_none());
                    let hit = b.clicked();
                    if let Some(w) = why {
                        b.on_hover_text(w);
                    }
                    if hit && let Some(g) = self.go() {
                        self.core.act(Do::Host(g, self.cfg.task.trim().into()));
                    }
                });
            });
        });
        grow(ui, egui::Id::unique("start-help"), p.still, |ui| self.agent_help(ui, p));
        self.guest_list(ui, p);
    }

    /// Where the agent works. With full access that can be the whole PC.
    pub fn folder_chip(&mut self, ui: &mut Ui, p: &Pal) {
        let far = self.cfg.remote;
        let (full, whole) = (self.cfg.access == Access::Full && !far, self.whole());
        let icon = if whole { ic::DESKTOP } else { ic::FOLDER };
        let none = if far { "Folder on this PC" } else { "Choose folder" };
        let name = self.place().unwrap_or(none.into());
        let c = chip(ui, p, icon, &name, full);
        if full {
            menu(ui, &c, |ui| {
                if pick(ui, p, 300.0, "This PC", "No project folder, it goes where the task is", whole) {
                    self.cfg.pc = true;
                }
                if pick(ui, p, 300.0, "Choose a folder", "It starts there, and Changes keeps track", !whole) {
                    self.choose_folder();
                }
            });
            return;
        }
        let tip = match self.folder() {
            Some(_) => self.cfg.dir.as_str(),
            None if far => "Your agent can use this PC too. Pick a folder for it, or leave it",
            None => "The project you want to work on",
        };
        if c.on_hover_text(format!("{tip}\nYou can also drop a folder on the window")).clicked() {
            self.choose_folder();
        }
    }

    /// What is in the way when the chosen agent can't be used yet, and the button that fixes it.
    pub fn agent_help(&mut self, ui: &mut Ui, p: &Pal) {
        let k = self.cfg.kind;
        let (what, icon, word) = match self.agent_status(k) {
            Status::Missing => ("is not installed on this PC", ic::DOWNLOAD_SIMPLE, "Install"),
            Status::SignIn => ("needs you to sign in", ic::SIGN_IN, "Sign in"),
            _ => return,
        };
        ui.add_space(2.0);
        Frame::new().stroke(Stroke::new(1.0, p.line)).corner_radius(14).inner_margin(egui::Margin::symmetric(16, 9)).show(
            ui,
            |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    say(ui, &format!("{} {what}", k.name()), reg(13.5), p.muted);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if btn(
                            ui,
                            p,
                            Look::Plain,
                            icon,
                            &format!("{word} {}", if word == "Install" { k.name() } else { "to continue" }),
                        )
                        .clicked()
                        {
                            if word == "Install" {
                                self.consent = Some(k);
                            } else {
                                self.sign_in(k);
                            }
                        }
                    });
                });
            },
        );
    }

    pub fn missing(&self, host: bool) -> Option<&'static str> {
        if self.agent_status(self.cfg.kind) != Status::Ready {
            return Some("Your agent has to be ready first");
        }
        if self.folder().is_none() {
            return Some("Choose a project folder first");
        }
        if host && self.cfg.task.trim().is_empty() {
            return Some("Say what you want to work on first");
        }
        None
    }

    pub fn agent_menu(&mut self, ui: &mut Ui, p: &Pal) {
        let c = chip(ui, p, ic::CODE_SIMPLE, self.cfg.kind.name(), true);
        menu(ui, &c, |ui| {
            for k in kinds {
                if pick(ui, p, 230.0, k.name(), status_word(&self.agent_status(k)), k == self.cfg.kind) {
                    self.cfg.kind = k;
                }
            }
        });
    }

    pub fn access_menu(&mut self, ui: &mut Ui, p: &Pal) {
        let c = self.may_button(ui, p, self.cfg.access, access[self.cfg.access as usize].1);
        menu(ui, &c, |ui| {
            for one in access {
                if mode::choice(ui, p, 480.0, one, one.0 == self.cfg.access) {
                    self.cfg.access = one.0;
                    self.core.act(Do::Access(one.0));
                }
            }
            self.away_choice(ui, p, 480.0, self.cfg.access);
        });
    }

    /// Asks the PC behind a short code whose agent it is about.
    fn look_up(&mut self) {
        let (tx, rx) = std::sync::mpsc::channel();
        let (code, wake) = (self.code_in.clone(), self.wake.clone());
        self.lost = None;
        self.seek = Some((code.clone(), rx));
        self.rt.spawn(async move {
            let got = net::find(&code, Opts::default()).await;
            let _ = tx.send(got);
            wake();
        });
    }

    /// Takes any code. The code itself says what it is for.
    pub fn join_form(&mut self, ui: &mut Ui, p: &Pal) {
        if let Some((asked, rx)) = &self.seek
            && let Ok(got) = rx.try_recv()
        {
            // something else may have been typed since
            let same = *asked == self.code_in;
            self.seek = None;
            match got {
                Ok(long) if same => {
                    if let Some(Code::Help(name)) = net::read(&long) {
                        (self.cfg.remote, self.visit, self.code_in) = (true, Some(name), long);
                    }
                }
                Err(e) if same => self.lost = Some((self.code_in.clone(), e)),
                _ => {}
            }
        }
        let busy = self.seek.as_ref().is_some_and(|s| s.0 == self.code_in);
        let lost = self.lost.as_ref().filter(|l| l.0 == self.code_in).map(|l| l.1.clone());
        let far = self.cfg.remote;
        say(ui, if far { "Or let a friend's agent help you on this PC" } else { "Or join a friend" }, med(13.5), p.muted);
        let id = egui::Id::unique("code");
        let code = net::read(&self.code_in);
        let ok = code.is_some();
        let (word, why) = match code {
            _ if busy => ("Looking", None),
            Some(Code::Help(_)) => ("Continue", None),
            Some(Code::Pair) if far => ("Go to Together", None),
            Some(Code::Friend) => ("Add friend", None),
            Some(Code::Old) => ("Join session", Some("This code comes from an older Duobug. Your friend has to update theirs")),
            _ if far => ("Continue", None),
            _ => ("Join session", self.missing(false)),
        };
        Glow { bend: 16.0, rest: 0.0, power: 0.75 }.show(ui, p, id, |ui| {
            let res = Frame::new()
                .fill(p.panel)
                .stroke(Stroke::new(1.0, p.line))
                .corner_radius(16)
                .inner_margin(egui::Margin { left: 16, right: 8, top: 7, bottom: 7 })
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    // a fixed height, or the row fills the page
                    ui.allocate_ui_with_layout(vec2(ui.available_width(), 34.0), Layout::right_to_left(Align::Center), |ui| {
                        let look = if ok { Look::Main } else { Look::Plain };
                        let hit = btn_on(ui, p, look, "", word, ok && !busy && why.is_none()).clicked();
                        let e = edit(TextEdit::singleline(&mut self.code_in), p, "Paste the invite code they sent you");
                        let r = ink::show(ui, p, e.id(id).desired_width(f32::INFINITY)).response.response;
                        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                        if hit || enter && ok && !busy && why.is_none() {
                            match code {
                                Some(Code::Help(name)) if name.is_empty() => self.look_up(),
                                Some(Code::Help(name)) => (self.cfg.remote, self.visit) = (true, Some(name)),
                                Some(Code::Pair) if far => self.cfg.remote = false,
                                Some(Code::Friend) => {
                                    self.pals.act(crate::pals::Do::Add(std::mem::take(&mut self.code_in)));
                                }
                                _ => {
                                    if let Some(g) = self.go() {
                                        let old = self.old.take();
                                        self.core.act(Do::Join(Go { old, ..g }, std::mem::take(&mut self.code_in)));
                                    }
                                }
                            }
                        }
                    });
                });
            ((), res.response.rect)
        });
        grow(ui, egui::Id::unique("join-err"), p.still, |ui| match why {
            _ if self.code_in.is_empty() => {}
            _ if lost.is_some() => {
                say(ui, lost.as_deref().unwrap_or_default(), reg(13.0), p.bad);
            }
            _ if !ok => {
                say(ui, "That is not a whole invite code yet.", reg(13.0), p.bad);
            }
            Some(w) => {
                say(ui, w, reg(13.0), p.muted);
            }
            None => {}
        });
    }

    /// One line that says how a friend can get through to this PC.
    pub fn reach(&self, ui: &mut Ui, p: &Pal) {
        let relay = *self.relay.lock().unwrap();
        let mut names: Vec<&str> = if matches!(relay, Relay::Ok(_)) { vec!["the internet"] } else { vec![] };
        for (n, _) in &self.ways {
            let n = if *n == "Local network" { "your Wi-Fi" } else { n };
            if !names.contains(&n) && n != "Direct" {
                names.push(n);
            }
        }
        let list = match names.as_slice() {
            [] => String::new(),
            [a] => (*a).to_owned(),
            [a @ .., z] => format!("{} and {z}", a.join(", ")),
        };
        let (s, c) = match relay {
            Relay::Checking => ("Checking your connection".to_owned(), p.faint),
            Relay::Ok(_) => (format!("Friends can reach you over {list}"), p.faint),
            Relay::Down if names.is_empty() => ("No connection. Check your internet, then look in Settings".into(), p.bad),
            Relay::Down => (format!("The internet relay is blocked here, but {list} can still work"), p.you),
        };
        ui.vertical_centered(|ui| say(ui, &s, reg(12.5), c));
    }

    pub fn ways_card(&mut self, ui: &mut Ui, p: &Pal, name: &str) {
        let relay = *self.relay.lock().unwrap();
        card(ui, p, |ui| {
            say(ui, name, bold(17.0), p.text);
            ui.add_space(2.0);
            let row = |ui: &mut Ui, ok: Option<bool>, a: &str, b: &str, code: bool| {
                ui.horizontal(|ui| {
                    let (pic, c) = match ok {
                        Some(true) => (ic::CHECK, p.ok),
                        Some(false) => (ic::X, p.bad),
                        None => (ic::DOTS_THREE, p.faint),
                    };
                    ui.label(RichText::new(pic).font(reg(15.0)).color(c));
                    ui.label(RichText::new(a).font(reg(14.0)).color(p.text));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add(
                            Label::new(RichText::new(b).font(if code { mono(12.5) } else { reg(13.0) }).color(p.muted))
                                .truncate(),
                        );
                    });
                });
            };
            match relay {
                Relay::Checking => row(ui, None, "Internet", "Checking", false),
                Relay::Ok(ms) => row(ui, Some(true), "Internet", &format!("Relay reached in {ms} ms"), false),
                Relay::Down => row(ui, Some(false), "Internet", "Relay not reachable", false),
            }
            for (n, a) in &self.ways {
                row(ui, Some(true), n, &a.to_string(), true);
            }
            ui.add_space(4.0);
            let tip = if relay == Relay::Down {
                "Without the relay you both need the same Radmin VPN or Tailscale network, or the same Wi-Fi."
            } else {
                "All of them are tried at once and the fastest one that works is used."
            };
            say(ui, tip, reg(13.0), p.muted);
        });
    }

    pub fn copy_code(&mut self, ui: &Ui, code: &str, now: f64) {
        ui.ctx().copy_text(code.to_owned());
        self.copied = now;
        ui.ctx().request_repaint_after_secs(1.7);
    }

    pub fn copy_btn(&mut self, ui: &mut Ui, p: &Pal, code: &str, now: f64) {
        let fresh = now - self.copied < 1.6;
        let (pic, word) = if fresh { (ic::CHECK, "Copied") } else { (ic::COPY, "Copy code") };
        if btn(ui, p, Look::Main, pic, word).clicked() {
            self.copy_code(ui, code, now);
        }
    }

    pub fn wait_page(&mut self, ui: &mut Ui, p: &Pal, phase: &Phase, now: f64) {
        ui.add_space((ui.available_height() - 560.0).max(20.0) / 2.0);
        ui.horizontal(|ui| {
            ui.add_space((ui.available_width() - 560.0).max(0.0) / 2.0);
            ui.vertical(|ui| {
                ui.set_width(560.0);
                let (r, _) = ui.allocate_exact_size(vec2(560.0, 64.0), Sense::hover());
                let far = self.cfg.remote;
                let guest = far && *phase == Phase::Joining;
                let ready = if guest { "Nothing happens without you".into() } else { self.ready_text() };
                let mut wire = ui.new_child(UiBuilder::new().max_rect(r));
                super::wire::show(&mut wire, p, &self.core.state.lock().unwrap(), &ready, &[], self.cfg.still);
                ui.add_space(28.0);
                let part = std::mem::discriminant(phase);
                swap(ui, egui::Id::unique("wait"), part, 14.0, p.still, |ui| match phase {
                    Phase::Inviting { code, relay } => {
                        title(ui, p, "Send this code to your friend");
                        let hint = if far {
                            "They type or paste it into Duobug on their PC and choose what your agent may do there. They need no agent of their own."
                        } else {
                            "They type or paste it into Duobug on their PC. More people can use the same code, and you let each of them in."
                        };
                        say(ui, hint, reg(15.0), p.muted);
                        ui.add_space(14.0);
                        if self.ticket(ui, p, code, 560.0, now) {
                            self.copy_code(ui, code, now);
                        }
                        if !relay {
                            ui.add_space(4.0);
                            say(ui, "The internet relay is not reachable from here, so your friend has to be on the same Radmin VPN, Tailscale or Wi-Fi network.", reg(14.0), p.bad);
                        }
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            self.copy_btn(ui, p, code, now);
                            if btn(ui, p, Look::Plain, ic::DOWNLOAD_SIMPLE, "Copy the app's link").on_hover_text("For a friend who doesn't have Duobug yet").clicked() {
                                ui.ctx().copy_text("https://github.com/z6gg/Duobug/releases/latest".into());
                                self.tell("Link copied", now);
                            }
                            let long = self.core.state.lock().unwrap().desk.as_ref().and_then(|d| d.long());
                            if let Some(long) = long.filter(|l| l != code)
                                && btn(ui, p, Look::Quiet, "", "Copy long code")
                                    .on_hover_text("For a friend with an older Duobug, or when the short code doesn't work for them")
                                    .clicked()
                            {
                                ui.ctx().copy_text(long);
                                self.tell("Long code copied", now);
                            }
                            if btn(ui, p, Look::Quiet, "", "Cancel").clicked() {
                                self.core.act(Do::Reset);
                            }
                        });
                        ui.add_space(14.0);
                        self.ask_along(ui, p);
                    }
                    Phase::Knocking => {
                        shimmer(ui, p, "Waiting for them to let you in", bold(24.0), 560.0);
                        say(ui, "The session already runs, so whoever opened it has to say yes first.", reg(15.0), p.muted);
                        ui.add_space(12.0);
                        if btn(ui, p, Look::Quiet, "", "Cancel").clicked() {
                            self.core.act(Do::Reset);
                        }
                    }
                    other => {
                        let join = *other == Phase::Joining;
                        let word = if join { "Looking for your friend's PC" } else { "Opening a private link" };
                        shimmer(ui, p, word, bold(24.0), 560.0);
                        let hint = if join { "Trying every way there is to reach it. This can take up to a minute." } else { "This takes a few seconds." };
                        say(ui, hint, reg(15.0), p.muted);
                        ui.add_space(12.0);
                        if btn(ui, p, Look::Quiet, "", "Cancel").clicked() {
                            self.core.act(Do::Reset);
                        }
                    }
                });
            });
        });
    }
}
