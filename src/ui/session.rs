use eframe::egui::{
    self, Align, Frame, Key, KeyboardShortcut, Layout, Modifiers, Panel, RichText, ScrollArea, Sense, Stroke, TextEdit, Ui, vec2,
};
use egui_phosphor::regular as ic;

use super::glow::ring;
use super::ink;
use super::intro::soft;
use super::motion::{grow, hop, land, swap};
use super::parts::{self, Look, btn, column, composer, icon_btn, nav, round, say, seg, shimmer};
use super::theme::{Pal, bold, med, mono, reg};
use super::{App, Tab, text, wire};
use crate::agent::{Access, Ask, Reply, What};
use crate::core::{Do, Item, Mood, Phase, Role, Sort, Talk};
use crate::gift::{Gift, Step};

const wide: f32 = 760.0;

impl App {
    pub fn session_page(&mut self, ui: &mut Ui, p: &Pal, now: f64) {
        // the words come from the chat that is open, who is here is the same for all of them
        let (shared, main) = (self.line().state, self.core.state.clone());
        let (mood, count, cap, asks) = {
            let s = shared.lock().unwrap();
            (s.mood, s.count, s.cap, s.asks.clone())
        };
        let (live, role) = {
            let s = main.lock().unwrap();
            (s.phase == Phase::Live, s.role)
        };
        // whoever has the agent, its name and what it is up to
        let (agent, friend, busy, theirs) = {
            let (q, names) = {
                let s = main.lock().unwrap();
                (s.peer().cloned().unwrap_or_default(), s.names())
            };
            let s = shared.lock().unwrap();
            let waits = s.peers.iter().find(|p| p.mood == Mood::Asking).map(|p| p.name.clone());
            let there = s.peer().map_or(q.mood, |p| p.mood);
            let (a, m) = if role == Role::Guest { (q.agent.clone(), there) } else { (s.agent.clone(), s.mood) };
            (
                a,
                if role == Role::Guest { q.name } else { names },
                m == Mood::Working && (role != Role::Guest || s.asks.is_empty() && mood != Mood::Paused),
                (waits, q.theirs, s.held),
            )
        };
        // the link card needs room, a narrow window has the same facts in the title bar
        let slim = ui.available_width() <= 860.0;
        if !slim {
            Panel::right("link")
                .exact_size(272.0)
                .resizable(false)
                .show_separator_line(false)
                .frame(Frame::new().inner_margin(egui::Margin { left: 0, right: 16, top: 16, bottom: 0 }))
                .show(ui, |ui| {
                    Frame::new().fill(p.panel).stroke(Stroke::new(1.0, p.line)).corner_radius(14).inner_margin(14).show(
                        ui,
                        |ui| {
                            ui.set_width(ui.available_width());
                            let spots = wire::card(ui, p, &main.lock().unwrap(), &self.pulses, self.cfg.still);
                            self.meet(ui, p, &spots, now);
                            if live && self.hosting && nav(ui, p, ic::USER_PLUS, "Invite someone", "", false, false).clicked() {
                                self.asking = true;
                            }
                            self.watch_card(ui, p, now);
                            ui.add_space(4.0);
                            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
                            ui.painter().rect_filled(r, 0, p.line);
                            let n = self.changes.lock().unwrap().len();
                            let s = match n {
                                0 => "No files changed yet".to_owned(),
                                1 => "1 file changed".to_owned(),
                                n => format!("{n} files changed"),
                            };
                            if role == Role::Lead {
                                let word = match theirs.1 {
                                    _ if self.crowd() > 1 => "Each of them decides what it may do there",
                                    Some(Access::Read) => "It may only look around there",
                                    Some(Access::Ask) => "Your friend approves every change",
                                    Some(Access::Edit | Access::Full) => "Your friend gave it free access",
                                    None => "",
                                };
                                say(ui, word, reg(12.5), p.faint);
                                return;
                            }
                            if nav(ui, p, ic::GIT_DIFF, &s, "", false, false).clicked() {
                                (self.tab, self.tab_at) = (Tab::Changes, now);
                            }
                            if role == Role::Guest {
                                if n == 0 {
                                    return;
                                }
                                say(ui, "There you can also undo them", reg(12.5), p.faint);
                                return;
                            }
                            let cap = if cap == 0 { ic::INFINITY.to_owned() } else { cap.to_string() };
                            say(ui, &format!("{count} of {cap} messages used"), reg(12.5), p.faint);
                        },
                    );
                    ui.add_space(4.0);
                    self.gift_card(ui, p);
                });
        }
        Panel::top("chats")
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().inner_margin(egui::Margin { left: 24, right: 24, top: 12, bottom: 0 }))
            .show(ui, |ui| column(ui, wide, |ui| self.chat_bar(ui, p, live)));
        Panel::bottom("say")
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().inner_margin(egui::Margin { left: 24, right: 24, top: 6, bottom: 18 }))
            .show(ui, |ui| {
                column(ui, wide, |ui| {
                    ui.spacing_mut().item_spacing.y = 10.0;
                    if live {
                        let offers: Vec<_> = {
                            let s = main.lock().unwrap();
                            let open = |g: &&Gift| !g.key.0 && g.step == Step::Asked;
                            s.gifts.iter().filter(open).filter(|_| slim).take(2).cloned().collect()
                        };
                        let part = (
                            asks.iter().take(2).map(|a| a.id.clone()).collect::<Vec<_>>(),
                            mood as u8,
                            self.core.state.lock().unwrap().back,
                            offers.len(),
                        );
                        grow(ui, egui::Id::unique("asks"), p.still, |ui| {
                            swap(ui, egui::Id::unique("asks-part"), part, 12.0, p.still, |ui| {
                                // the box for files is only there when the window is wide enough
                                for g in &offers {
                                    self.gift_row(ui, p, g);
                                }
                                for a in asks.iter().take(2) {
                                    self.approval(ui, p, a, &agent, &friend, role);
                                }
                                self.banner(ui, p, mood, &agent, &friend, (role, theirs.2));
                            });
                        });
                        self.write_box(ui, p, mood, &agent, &friend, role);
                    } else {
                        ui.horizontal(|ui| {
                            say(ui, "This session has ended. It is saved in the sidebar.", reg(14.0), p.muted);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if btn(ui, p, Look::Main, "", "New session").clicked() {
                                    self.core.act(Do::Reset);
                                }
                            });
                        });
                    }
                });
            });
        if live && role == Role::Guest {
            Panel::top("guest")
                .resizable(false)
                .show_separator_line(false)
                .frame(Frame::new().inner_margin(egui::Margin { left: 24, right: 24, top: 16, bottom: 0 }))
                .show(ui, |ui| column(ui, wide, |ui| self.guest_bar(ui, p, &agent, &friend, mood)));
        }
        let mut chat = std::mem::take(&mut self.chat);
        egui::CentralPanel::no_frame().show(ui, |ui| {
            chat.show(ui, p.still, |ui, view| {
                Frame::new().inner_margin(egui::Margin { left: 24, right: 24, top: 24, bottom: 12 }).show(ui, |ui| {
                    column(ui, wide, |ui| {
                        ui.spacing_mut().item_spacing.y = 12.0;
                        let st = shared.lock().unwrap();
                        let other = self.talk > 0;
                        if !st.task.is_empty() && !other {
                            text::line(ui, p, &st.task, p.text, 18.0);
                        }
                        if other && live && st.items.is_empty() && st.draft.is_empty() {
                            super::talks::empty(ui, p, &agent);
                        }
                        let mut moving = false;
                        self.rows.begin(ui);
                        for (n, i) in st.items.iter().enumerate() {
                            let born = self.born.get(n).copied().unwrap_or(0.0);
                            let age = (now - born) as f32;
                            if p.still || age > 0.5 {
                                self.rows.show(ui, n, i, |ui| parts::item(ui, p, n, i, 1.0, 0.0, p.still));
                                continue;
                            }
                            // each has its full height from the start, or everything above it would
                            // move twice. What could be read while it was written stays where it is
                            moving = true;
                            let read = i.sort == Sort::Agent && born - self.wrote < 0.3;
                            let from = if read { 0.75 } else { 0.0 };
                            let low = if read || view.min.y > 0.0 { 0.0 } else { 12.0 * (1.0 - land(age / 0.45)) };
                            parts::item(ui, p, n, i, from + (1.0 - from) * soft(age / 0.35), low, false);
                        }
                        if !st.draft.trim().is_empty() {
                            self.wrote = now;
                            let name = format!("{agent} is writing");
                            let i = Item::new(true, Sort::Agent, &name, &st.draft);
                            parts::item(ui, p, usize::MAX, &i, 0.75, 0.0, p.still);
                        }
                        let busy = live && busy && st.draft.trim().is_empty();
                        let word = match &theirs.0 {
                            Some(who) if role == Role::Lead => format!("Waiting for {who}'s answer"),
                            _ => format!("{agent} is working"),
                        };
                        // its line is always kept free
                        if live {
                            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
                            let k = hop(ui.ctx(), egui::Id::unique("busy"), busy as u8 as f32, 0.25, p.still);
                            if k > 0.0 {
                                let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r));
                                c.multiply_opacity(k.min(1.0));
                                shimmer(&mut c, p, &word, med(13.5), wide);
                            }
                        }
                        if moving {
                            ui.ctx().request_repaint();
                        }
                    });
                });
            });
        });
        self.chat = chat;
    }

    fn approval(&mut self, ui: &mut Ui, p: &Pal, a: &Ask, agent: &str, friend: &str, role: Role) {
        let asked = a.what == What::Question;
        // the friend wants to tell our agent something
        let knock = a.id.starts_with("knock");
        let pass = role == Role::Lead && a.what == What::Other && !knock;
        let friend = if a.who.is_empty() { friend } else { a.who.as_str() };
        ui.scope(|ui| {
            let res = Frame::new()
                .fill(p.panel)
                .stroke(Stroke::new(1.0, p.you.gamma_multiply(0.7)))
                .corner_radius(16)
                .inner_margin(16)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(ic::SHIELD_CHECK).font(reg(18.0)).color(p.you));
                        let mut rest = a.title.chars();
                        let what: String = rest.next().into_iter().flat_map(char::to_lowercase).chain(rest).collect();
                        let word = match role {
                            _ if knock => format!("{friend} wants to join"),
                            _ if asked => format!("{agent} has a question for you"),
                            _ if pass => format!("{friend} wants to tell {agent}"),
                            Role::Lead if a.who.is_empty() => format!("{agent} wants to {what} on your PC"),
                            Role::Lead => format!("{agent} wants to {what} on {friend}'s PC"),
                            Role::Guest => format!("{agent} wants to {what} on this PC"),
                            Role::Pair => format!("{agent} wants to {what}"),
                        };
                        say(ui, &word, bold(15.0), p.text);
                    });
                    if !a.why.is_empty() {
                        say(ui, &format!("Reason: {}", a.why), reg(14.0), p.muted);
                    }
                    let (away, looks) = {
                        let line = self.line();
                        let s = line.state.lock().unwrap();
                        (s.away.map_or("", |k| k.name()), s.looks.as_ref() == Some(&a.id))
                    };
                    if looks {
                        shimmer(ui, p, &format!("{away} is looking at this for you"), med(13.5), wide);
                    } else if a.left {
                        say(ui, &format!("{away} left this one to you"), med(13.5), p.you);
                    }
                    Frame::new().fill(p.bg).corner_radius(10).inner_margin(12).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ScrollArea::vertical().id_salt(&a.id).max_height(150.0).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = 2.0;
                            for l in a.detail.lines() {
                                let c = match l.as_bytes().first() {
                                    Some(b'+') => p.ok,
                                    Some(b'-') => p.bad,
                                    _ => p.text,
                                };
                                say(ui, l, if asked || pass || knock { reg(14.0) } else { mono(13.0) }, c);
                            }
                        });
                    });
                    if !a.warn.is_empty() {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(ic::WARNING).font(reg(16.0)).color(p.bad));
                            say(ui, &a.warn, reg(13.5), p.bad);
                        });
                    }
                    if asked {
                        ui.horizontal(|ui| {
                            let w = (ui.available_width() - 170.0).max(120.0);
                            let r = parts::field(ui, p, "answer", &mut self.answer, "Your answer", w);
                            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                            let full = !self.answer.trim().is_empty();
                            if (parts::btn_on(ui, p, Look::Main, "", "Answer", full).clicked() || enter) && full {
                                let t = std::mem::take(&mut self.answer).trim().to_owned();
                                self.line().act(Do::Words(a.id.clone(), t));
                            }
                            if btn(ui, p, Look::Quiet, "", "Skip").clicked() {
                                self.line().act(Do::Answer(a.id.clone(), Reply::Deny));
                            }
                        });
                        return;
                    }
                    ui.horizontal(|ui| {
                        let mut r = None;
                        if btn(
                            ui,
                            p,
                            Look::Main,
                            ic::CHECK,
                            if knock {
                                "Let them in"
                            } else if pass {
                                "Pass it on"
                            } else {
                                "Allow once"
                            },
                        )
                        .clicked()
                        {
                            r = Some(Reply::Once);
                        }
                        if a.keep && btn(ui, p, Look::Plain, "", "Allow for this session").clicked() {
                            r = Some(Reply::Session);
                        }
                        if btn(ui, p, Look::Bad, "", "Decline").clicked() {
                            r = Some(Reply::Deny);
                        }
                        if let Some(r) = r {
                            self.line().act(Do::Answer(a.id.clone(), r));
                        }
                    });
                });
            ring(ui, p, res.response.rect, 16.0, 0.75);
        });
    }

    pub fn crowd(&self) -> usize {
        self.core.state.lock().unwrap().peers.len()
    }

    /// A small button next to everyone who is not a friend yet.
    fn meet(&mut self, ui: &mut Ui, p: &Pal, spots: &[(u32, egui::Rect)], now: f64) {
        let peers = self.core.state.lock().unwrap().peers.clone();
        for (id, r) in spots {
            let Some(q) = peers.iter().find(|q| q.id == *id) else { continue };
            let Some(c) = q.card.clone().filter(|_| self.cfg.reach) else { continue };
            let (known, asked) = {
                let l = self.pals.list.lock().unwrap();
                (l.friends.iter().any(|f| f.id == c.id), l.asked.iter().any(|a| a.id == c.id))
            };
            if known {
                continue;
            }
            let mut one = ui.new_child(egui::UiBuilder::new().max_rect(*r).id_salt(("meet", id)));
            if asked {
                one.painter().text(r.center(), egui::Align2::CENTER_CENTER, ic::HOURGLASS_MEDIUM, reg(15.0), p.faint);
            } else if icon_btn(&mut one, p, ic::USER_PLUS, &format!("Add {} as a friend", q.name)).clicked() {
                self.pals.act(crate::pals::Do::Meet(c));
                self.tell(&format!("Asking {} to be friends", q.name), now);
            }
        }
    }

    /// Asks more people along while the session runs.
    pub fn invite_box(&mut self, ctx: &egui::Context, p: &Pal, now: f64) {
        let code = self.core.state.lock().unwrap().code.clone();
        let Some(code) = code.filter(|_| self.asking && self.live()) else { return };
        let frame = Frame::new().fill(p.panel).stroke(Stroke::new(1.0, p.line)).corner_radius(18).inner_margin(24);
        let mut close = false;
        let m = super::motion::dialog(ctx, "invite-box", frame, p.still, |ui| {
            ui.set_width(520.0);
            say(ui, "Invite someone", bold(20.0), p.text);
            say(
                ui,
                "Up to eight people fit in one session. Whoever uses this code waits until you let them in.",
                reg(14.0),
                p.muted,
            );
            ui.add_space(6.0);
            if self.ticket(ui, p, &code, 520.0, now) {
                self.copy_code(ui, &code, now);
            }
            ui.add_space(6.0);
            self.ask_along(ui, p);
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                self.copy_btn(ui, p, &code, now);
                close = btn(ui, p, Look::Quiet, "", "Close").clicked();
            });
        });
        if close || m.should_close() {
            self.asking = false;
        }
    }

    /// Says why nothing is happening, with the one button that gets it going again.
    fn banner(&mut self, ui: &mut Ui, p: &Pal, mood: Mood, agent: &str, friend: &str, (role, held): (Role, bool)) {
        let back = self.core.state.lock().unwrap().back;
        let (text, act, icon) = match mood {
            Mood::Idle | Mood::Working | Mood::Solved if back => {
                let sent = self.waits.is_empty();
                let word = if sent { "They can join any time." } else { "They get an invite once they are online." };
                let may = match role {
                    Role::Lead => format!("You can talk to {agent}, their PC has to wait."),
                    _ => format!("{agent} can already work here."),
                };
                (format!("{friend} is not here yet. {word} {may}"), None, ic::HOURGLASS_MEDIUM)
            }
            _ if held => (format!("{friend} put {agent} on hold. It goes on when they let it."), None, ic::HAND_PALM),
            Mood::Solved if role == Role::Guest => {
                (format!("{agent} says it is done. Changes shows what it did to your files."), None, ic::CHECK)
            }
            Mood::Limit => (
                "The agents reached your message limit.".to_owned(),
                Some((format!("Allow {} more", self.cfg.more), Do::More(self.cfg.more))),
                ic::HAND_PALM,
            ),
            Mood::NeedsYou => (format!("{agent} is waiting for your answer. Type it below."), None, ic::CHAT_CIRCLE_DOTS),
            Mood::Solved => ("Done. You can still write to your agent, or end the session.".into(), None, ic::CHECK),
            Mood::Failed => {
                (format!("{agent} could not finish its turn."), Some(("Try again".to_owned(), Do::Retry)), ic::WARNING)
            }
            _ => return,
        };
        let (fill, ink) = match mood {
            Mood::Solved if !back => (p.ok_dim, p.ok),
            Mood::Failed => (p.bad_dim, p.bad),
            _ => (p.you_dim, p.you),
        };
        Frame::new().fill(fill).corner_radius(14).inner_margin(egui::Margin::symmetric(14, 8)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.set_min_height(34.0);
                ui.label(RichText::new(icon).font(reg(18.0)).color(ink));
                ui.label(RichText::new(text).font(med(14.0)).color(p.text));
                if let Some((word, d)) = act {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if btn(ui, p, Look::Plain, "", &word).clicked() {
                            self.line().act(d);
                        }
                    });
                }
            });
        });
    }

    fn write_box(&mut self, ui: &mut Ui, p: &Pal, mood: Mood, agent: &str, friend: &str, role: Role) {
        let guest = role == Role::Guest;
        let talk = self.core.state.lock().unwrap().talk;
        // the owner of the agent decides who may talk to it
        let to_friend = self.to_friend || guest && talk == Talk::No;
        let id = egui::Id::unique("words");
        composer(ui, p, id, 0.0, |ui| {
            let now = ui.input(|i| i.time);
            if ui.memory(|m| m.has_focus(id)) {
                self.pasted(ui, now);
            }
            let ready = self.clip_row(ui, p, now);
            // grows with the text up to about five lines, going by its height in the last frame
            let tid = id.with("tall");
            let tall = ui.data(|d| d.get_temp(tid)).unwrap_or(34.0_f32).clamp(34.0, 124.0);
            let mut go = false;
            ScrollArea::vertical().max_height(tall).min_scrolled_height(tall).show(ui, |ui| {
                let hint = match talk {
                    _ if to_friend && guest => format!("Write to {friend}"),
                    _ if to_friend && self.crowd() > 1 => "Write to everyone".to_owned(),
                    _ if to_friend => "Write to your friend".to_owned(),
                    Talk::Check if guest => format!("Ask {agent} for something, {friend} passes it on"),
                    _ => format!("Tell {agent} something"),
                };
                let newline = KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter);
                let e = parts::edit(TextEdit::multiline(&mut self.words), p, &hint)
                    .frame(Frame::NONE.inner_margin(egui::Margin::symmetric(6, 6)));
                let e = e.id(id).desired_rows(1).desired_width(f32::INFINITY).return_key(newline);
                let r = ink::show(ui, p, e).response.response;
                ui.data_mut(|d| d.insert_temp(tid, r.rect.height()));
                go = r.has_focus() && ui.input(|i| i.key_pressed(Key::Enter) && !i.modifiers.shift);
            });
            ui.horizontal(|ui| {
                if icon_btn(ui, p, ic::PAPERCLIP, "Add pictures or videos").clicked() {
                    self.attach_box();
                }
                let names =
                    if guest { [agent, friend] } else { ["My agent", if self.crowd() > 1 { "Everyone" } else { "Friend" }] };
                if !(guest && talk == Talk::No)
                    && let Some(n) = seg(ui, p, "to", &names, to_friend as usize)
                {
                    self.to_friend = n == 1;
                    ui.memory_mut(|m| m.request_focus(id));
                }
                match role {
                    Role::Pair => self.access_menu(ui, p),
                    Role::Guest => self.guest_menu(ui, p),
                    Role::Lead => {
                        self.lead_menu(ui, p);
                        self.talk_menu(ui, p);
                    }
                }
                if guest {
                    self.guest_models(ui, p, 90.0);
                } else {
                    let k = self.core.state.lock().unwrap().kind;
                    self.model_menu(ui, p, k, 90.0);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let full = ready && !(self.words.trim().is_empty() && self.clips.ready.is_empty());
                    go |= round(ui, p, ic::ARROW_UP, "Send", full).clicked();
                    ui.add_space(4.0);
                    if guest {
                        // the bar on top has it
                    } else if mood == Mood::Paused {
                        if icon_btn(ui, p, ic::PLAY, "Resume").clicked() {
                            self.line().act(Do::Pause(false));
                        }
                        say(ui, "Paused", reg(13.0), p.muted);
                    } else if mood != Mood::Solved && icon_btn(ui, p, ic::PAUSE, "Pause").clicked() {
                        self.line().act(Do::Pause(true));
                    }
                    if go && full {
                        let t = std::mem::take(&mut self.words).trim().to_owned();
                        let clips = std::mem::take(&mut self.clips.ready);
                        self.line().act(match clips.is_empty() {
                            false => Do::Show(t, clips, !to_friend),
                            _ if to_friend => Do::Chat(t),
                            _ => Do::Tell(t),
                        });
                        ui.memory_mut(|m| m.request_focus(id));
                    }
                });
            });
        });
    }
}
