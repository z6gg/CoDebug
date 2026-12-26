//! The Remote tab: our agent on a friend's PC, or a friend's agent on this one.

use std::path::PathBuf;

use eframe::egui::{self, Align, Frame, Layout, RichText, ScrollArea, Stroke, TextEdit, Ui, vec2};
use egui_phosphor::regular as ic;

use super::ink;
use super::motion::{arrive, grow};
use super::parts::{Look, btn, btn_on, chip, column, composer, cut, edit, fits, menu, pick, pick_in, rule, say, switch};
use super::setup::{self, Card};
use super::theme::{Pal, bold, med, reg};
use super::{App, mode};
use crate::agent::{Access, Status};
use crate::core::{Do, Go, Mood, Phase, Role, Talk};
use crate::screen;

const ideas: [&str; 5] = [
    "Something to fix, set up or find out on their PC",
    "Find out why the game crashes when it starts",
    "Install what the project needs and get it running",
    "See why the build fails only on their PC",
    "Free the port that something else is using",
];

/// What a friend's agent may do here.
pub const lets: [(Access, &str, &str); 3] = [
    (Access::Read, "Look only", "It reads files in the folder and changes nothing"),
    (Access::Ask, "Ask me each time", "You say yes to every change and every command"),
    (Access::Edit, "Free access", "It works by itself and asks only for risky things"),
];

const leads: [(Access, &str, &str); 2] = [
    (Access::Edit, "Works by itself", "Your friend's own rules still apply on their PC"),
    (Access::Ask, "Asks me first", "You approve each change and command before it is sent to them"),
];

const talks: [(Talk, &str, &str); 3] = [
    (Talk::No, "Only I tell it what to do", "Your friend watches, and can write to you"),
    (Talk::Check, "Friend asks through me", "What they ask your agent for waits for your yes"),
    (Talk::Free, "Friend can ask too", "What they write goes straight to your agent"),
];

/// Where our agent sits when no folder of ours was picked.
pub fn far_desk() -> PathBuf {
    let dir = crate::store::root().join("remote").join("desk");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

impl App {
    /// This PC is the one being worked on.
    pub fn guest(&self) -> bool {
        let s = self.core.state.lock().unwrap();
        s.role == Role::Guest && matches!(s.phase, Phase::Live | Phase::Ended)
    }

    /// The pages about a folder on this PC have something to show.
    pub fn local(&self) -> bool {
        !self.cfg.remote || self.guest()
    }

    /// Changes between the two tabs.
    pub fn set_remote(&mut self, on: bool, now: f64) {
        if self.cfg.remote == on {
            self.visit = None;
            return self.go_to(super::Tab::Session, now);
        }
        // a session that is open goes on behind it
        self.another(now);
        self.cfg.remote = on;
        self.visit = None;
        self.go_to(super::Tab::Session, now);
    }

    pub fn far_home(&mut self, ui: &mut Ui, p: &Pal) {
        if let Some(name) = self.visit.clone() {
            return self.visit_page(ui, p, &name);
        }
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.add_space(((ui.available_height() - 470.0) * 0.45).max(28.0));
            Frame::new().inner_margin(egui::Margin::symmetric(24, 0)).show(ui, |ui| {
                column(ui, 700.0, |ui| {
                    arrive(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            say(ui, "What should your agent do on their PC?", bold(28.0), p.text);
                            let sub = "Your friend needs no agent. They see every step and can stop it at any time.";
                            say(ui, sub, reg(14.5), p.muted);
                        });
                    });
                    ui.add_space(18.0);
                    arrive(ui, |ui| self.lead_form(ui, p));
                    ui.add_space(32.0);
                    arrive(ui, |ui| self.join_form(ui, p));
                    ui.add_space(18.0);
                    arrive(ui, |ui| self.reach(ui, p));
                });
            });
        });
    }

    fn lead_form(&mut self, ui: &mut Ui, p: &Pal) {
        self.trouble(ui, p);
        let id = egui::Id::unique("errand");
        let why = if self.agent_status(self.cfg.kind) != Status::Ready {
            Some("Your agent has to be ready first")
        } else if self.cfg.errand.trim().is_empty() {
            Some("Say what your agent should do first")
        } else {
            None
        };
        composer(ui, p, id, 1.0, |ui| {
            let e = edit(TextEdit::multiline(&mut self.cfg.errand), p, "");
            let e = e.frame(Frame::NONE.inner_margin(egui::Margin::symmetric(6, 6)));
            let out = ink::show(ui, p, e.id(id).desired_rows(3).desired_width(f32::INFINITY));
            ui.ctx().accesskit_node_builder(id, |b| b.set_label("What to do on their PC"));
            if self.cfg.errand.is_empty() {
                self.idea(ui, p, out.galley_pos, &ideas);
            }
            ui.horizontal(|ui| {
                self.folder_chip(ui, p);
                self.agent_menu(ui, p);
                self.model_menu(ui, p, self.cfg.kind, 440.0);
                self.lead_menu(ui, p);
                self.talk_menu(ui, p);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let b = btn_on(ui, p, Look::Main, "", "Create invite", why.is_none());
                    let hit = b.clicked();
                    if let Some(w) = why {
                        b.on_hover_text(w);
                    }
                    if hit && let Some(exe) = self.cfg.kind.find() {
                        let g = Go { exe, access: self.cfg.lead, ..self.go_far() };
                        self.core.act(Do::Lead(g, self.cfg.errand.trim().into(), self.cfg.talk));
                    }
                });
            });
        });
        grow(ui, egui::Id::unique("start-help"), p.still, |ui| self.agent_help(ui, p));
        self.guest_list(ui, p);
    }

    pub fn go_far(&self) -> Go {
        let k = self.cfg.kind;
        Go {
            kind: k,
            exe: Default::default(),
            dir: self.folder().unwrap_or_else(far_desk),
            access: self.cfg.guest,
            tune: self.tune(k),
            name: self.cfg.name.trim().into(),
            cap: 0,
            keep: self.cfg.keep,
            screen: self.screen && screen::able,
            card: self.card(),
            old: None,
        }
    }

    pub fn lead_menu(&mut self, ui: &mut Ui, p: &Pal) {
        let at = leads.iter().position(|l| l.0 == self.cfg.lead).unwrap_or(0);
        let c = self.may_button(ui, p, leads[at].0, leads[at].1);
        menu(ui, &c, |ui| {
            for one in leads {
                if mode::choice(ui, p, 480.0, one, one.0 == leads[at].0) {
                    self.cfg.lead = one.0;
                    self.core.act(Do::Access(one.0));
                }
            }
            self.away_choice(ui, p, 480.0, self.cfg.lead);
        });
    }

    pub fn talk_menu(&mut self, ui: &mut Ui, p: &Pal) {
        let name = talks[self.cfg.talk as usize].1;
        let c = chip(ui, p, ic::CHAT_CIRCLE_DOTS, if fits(ui, name, 140.0) { name } else { "" }, true).on_hover_text(name);
        menu(ui, &c, |ui| {
            for (t, name, hint) in talks {
                if pick(ui, p, 400.0, name, hint, t == self.cfg.talk) {
                    self.cfg.talk = t;
                    self.core.act(Do::Talk(t));
                }
            }
        });
    }

    pub fn guest_menu(&mut self, ui: &mut Ui, p: &Pal) {
        let c = self.may_button(ui, p, self.cfg.guest, lets[self.cfg.guest as usize].1);
        menu(ui, &c, |ui| {
            for one in lets {
                if mode::choice(ui, p, 430.0, one, one.0 == self.cfg.guest) {
                    self.cfg.guest = one.0;
                    self.core.act(Do::Access(one.0));
                }
            }
            if screen::able {
                rule(ui, p);
                let on = self.core.state.lock().unwrap().screen;
                let hint = if on { "It and your friend can see your screen and use your mouse" } else { "Off. It only works with files and commands" };
                if pick_in(ui, p, 430.0, Some((ic::CURSOR_CLICK, p.friend)), "Let it use my screen", hint, on) {
                    self.core.act(Do::Screen(!on));
                }
            }
            self.away_choice(ui, p, 430.0, self.cfg.guest);
        });
    }

    /// Before anyone gets in: who it is, where they may go and what they may do.
    fn visit_page(&mut self, ui: &mut Ui, p: &Pal, name: &str) {
        let (mut yes, mut no) = (false, false);
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.add_space(((ui.available_height() - 610.0) * 0.45).max(20.0));
            Frame::new().inner_margin(egui::Margin::symmetric(24, 0)).show(ui, |ui| {
                column(ui, 760.0, |ui| {
                    arrive(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            say(ui, &format!("Let {name}'s agent work on this PC?"), bold(26.0), p.text);
                            let sub = "Only go on if you know who sent you this code. Anyone can write any name in it.";
                            say(ui, sub, reg(14.5), p.muted);
                        });
                    });
                    ui.add_space(14.0);
                    arrive(ui, |ui| {
                        let w = ((ui.available_width() - 28.0) / 3.0).min(256.0);
                        let now = ui.input(|i| i.time);
                        let age = if p.still { 9.0 } else { (now - self.tab_at) as f32 };
                        let t = if p.still { 1.9 } else { now as f32 };
                        setup::row(ui, 3, w, |ui, n| {
                            let (a, name, hint) = lets[n];
                            let c = Card { name, hint, on: Some(self.cfg.guest == a), wide: w, age: age - n as f32 * 0.09 };
                            if setup::show(ui, p, c, |paint, r| [setup::reads, setup::asks, setup::writes][n](paint, r, p, t)) {
                                self.cfg.guest = a;
                            }
                        });
                    });
                    ui.add_space(10.0);
                    arrive(ui, |ui| {
                        let f = Frame::new().fill(p.panel).stroke(Stroke::new(1.0, p.line)).corner_radius(14);
                        f.inner_margin(egui::Margin::symmetric(16, 12)).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = 7.0;
                            let row = vec2(ui.available_width(), 34.0);
                            ui.allocate_ui_with_layout(row, Layout::left_to_right(Align::Center), |ui| {
                                ui.label(RichText::new(ic::FOLDER).font(reg(16.0)).color(p.you));
                                say(ui, "It works in this folder", med(14.0), p.text);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let have = self.folder().is_some();
                                    let word = if have { "Change" } else { "Choose folder" };
                                    if btn(ui, p, if have { Look::Quiet } else { Look::Plain }, "", word).clicked() {
                                        self.choose_folder();
                                    }
                                    if have {
                                        let r = ui.available_rect_before_wrap();
                                        let at = egui::pos2(r.left() + 6.0, r.center().y);
                                        cut(ui.painter(), at, r.width() - 12.0, &self.cfg.share, reg(13.0), p.muted);
                                    }
                                });
                            });
                            ui.allocate_ui_with_layout(row, Layout::left_to_right(Align::Center), |ui| {
                                ui.label(RichText::new(ic::CURSOR_CLICK).font(reg(16.0)).color(p.you));
                                say(ui, "They can use my screen, mouse and keyboard", med(14.0), p.text);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if screen::able {
                                        switch(ui, p, "Let it use my screen", &mut self.screen);
                                    } else {
                                        say(ui, "Only on Windows", reg(13.0), p.muted);
                                    }
                                });
                            });
                            if self.screen {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(ic::WARNING).font(reg(16.0)).color(p.bad));
                                    let s = "Your friend can watch too. They see everything you have open, and the limits for files and commands don't hold there. Close what is private.";
                                    say(ui, s, reg(13.5), p.bad);
                                });
                            }
                            for (pic, s) in [
                                (ic::EYE, "You see every step while it happens, and can pause or end it at any time."),
                                (
                                    ic::SHIELD_CHECK,
                                    "Files outside the folder, and files that can hold passwords, always ask you first.",
                                ),
                                (
                                    ic::WARNING,
                                    if crate::desktop::admin() {
                                        "Duobug runs as administrator, so a command can change anything on this PC. Read it before you say yes."
                                    } else {
                                        "A command can do whatever you can do on this PC, so read it before you say yes."
                                    },
                                ),
                            ] {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(pic).font(reg(16.0)).color(p.muted));
                                    say(ui, s, reg(13.5), p.muted);
                                });
                            }
                        });
                    });
                    ui.add_space(14.0);
                    arrive(ui, |ui| {
                        ui.horizontal(|ui| {
                            let b = btn_on(ui, p, Look::Main, ic::CHECK, "Allow and connect", self.folder().is_some());
                            yes = b.clicked();
                            if self.folder().is_none() {
                                b.on_hover_text("Choose the folder first");
                            }
                            no = btn(ui, p, Look::Quiet, "", "Cancel").clicked();
                        });
                    });
                    ui.add_space(20.0);
                });
            });
        });
        if yes && self.folder().is_some() {
            let g = Go { old: self.old.take(), ..self.go_far() };
            self.core.act(Do::Guest(g, std::mem::take(&mut self.code_in)));
        }
        if yes || no {
            (self.visit, self.old, self.screen) = (None, None, false);
            self.code_in.clear();
        }
    }

    /// Always on top while someone's agent can work here.
    pub fn guest_bar(&mut self, ui: &mut Ui, p: &Pal, agent: &str, friend: &str, mood: Mood) {
        let paused = mood == Mood::Paused;
        Frame::new().fill(p.you_dim).corner_radius(14).inner_margin(egui::Margin::symmetric(14, 8)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.set_min_height(34.0);
                ui.label(RichText::new(ic::DESKTOP).font(reg(18.0)).color(p.you));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if btn(ui, p, Look::Bad, "", "Stop it now").clicked() {
                        self.core.act(Do::End);
                    }
                    let (pic, word) = if paused { (ic::PLAY, "Let it go on") } else { (ic::PAUSE, "Hold it") };
                    if btn(ui, p, Look::Plain, pic, word).clicked() {
                        self.core.act(Do::Pause(!paused));
                    }
                    let (away, sees, eyes) = {
                        let s = self.core.state.lock().unwrap();
                        let eyes = s.viewer.as_ref().filter(|v| v.1.elapsed().as_secs() < 6).map(|v| v.0.clone());
                        (s.away, s.screen, eyes)
                    };
                    // the word has to go away by itself once they stop
                    if eyes.is_some() {
                        ui.ctx().request_repaint_after_secs(1.0);
                    }
                    let does = if sees { "can use this PC and its screen" } else { "can work on this PC" };
                    let s = if paused {
                        format!("{agent} is on hold and can't do anything here")
                    } else if let Some(who) = eyes {
                        format!("{who} watches your screen right now")
                    } else if let Some(k) = away {
                        format!("{agent} {does}, and {} answers for you", k.name())
                    } else {
                        format!("{agent}, {friend}'s agent, {does}")
                    };
                    let r = ui.available_rect_before_wrap();
                    cut(ui.painter(), egui::pos2(r.left() + 4.0, r.center().y), r.width() - 8.0, &s, med(14.0), p.text);
                });
            });
        });
    }
}
