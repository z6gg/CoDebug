use eframe::egui::{self, Frame, Key, ScrollArea, Ui};
use egui_phosphor::regular as ic;

use super::motion::{arrive, dialog};
use super::parts::{self, Look, btn, entry, field, rule, say};
use super::talks::{Tabbed, first, strip};
use super::text;
use super::theme::{Pal, bold, reg};
use super::{App, Tab, far::far_desk};
use crate::agent::Status;
use crate::core::{Do, Go, Item, Role, Sort, join};
use crate::pals::Friend;
use crate::store::{self, Log};

/// What the menu of a past session can do.
#[derive(Clone, Copy)]
pub enum Deed {
    Open,
    Go,
    Again,
    Name,
    Pin,
    Copy,
    Save,
    Drop,
}

pub fn deeds(ui: &mut Ui, p: &Pal, l: &Log) -> Option<Deed> {
    ui.spacing_mut().item_spacing.y = 1.0;
    let (pin, unpin) = ((ic::PUSH_PIN, "Pin to the top"), (ic::PUSH_PIN_SLASH, "Unpin"));
    let pin = if l.pin { unpin } else { pin };
    let mut hit = None;
    for (icon, name, d) in [
        (ic::CHAT_CIRCLE_DOTS, "Open", Deed::Open),
        (ic::PLAY, "Continue", Deed::Go),
        (ic::ARROW_COUNTER_CLOCKWISE, "Use this task again", Deed::Again),
        (ic::PENCIL_SIMPLE, "Rename", Deed::Name),
        (pin.0, pin.1, Deed::Pin),
        (ic::COPY, "Copy as text", Deed::Copy),
        (ic::FLOPPY_DISK, "Save as a file", Deed::Save),
    ] {
        if matches!(d, Deed::Name | Deed::Copy) {
            rule(ui, p);
        }
        if entry(ui, p, icon, name, p.text) {
            hit = Some(d);
        }
    }
    rule(ui, p);
    if entry(ui, p, ic::TRASH, "Delete", p.bad) {
        hit = Some(Deed::Drop);
    }
    hit
}

/// Short, for the end of a sidebar row: 5m, 3h, 12d.
pub fn ago(at: u64) -> String {
    match store::now().saturating_sub(at) {
        0..60 => "now".into(),
        s @ 60..3600 => format!("{}m", s / 60),
        s @ 3600..86400 => format!("{}h", s / 3600),
        s => format!("{}d", s / 86400),
    }
}

impl App {
    pub fn past(&mut self, ctx: &egui::Context, n: usize, d: Deed, now: f64) {
        let Some(l) = self.logs.iter().flatten().nth(n).cloned() else { return };
        match d {
            Deed::Open => (self.log_at, self.tab, self.tab_at) = (n, Tab::History, now),
            Deed::Go => self.again(&l, now),
            Deed::Again => {
                self.another(now);
                *(if self.cfg.remote { &mut self.cfg.errand } else { &mut self.cfg.task }) = l.task;
                self.go_to(Tab::Session, now);
            }
            Deed::Name => self.naming = Some((l.at, l.title().into())),
            Deed::Pin => self.change(l.at, |l| l.pin = !l.pin),
            Deed::Copy => {
                ctx.copy_text(l.markdown());
                self.tell("Copied", now);
            }
            Deed::Save => {
                let (list, wake) = (self.pals.list.clone(), self.wake.clone());
                std::thread::spawn(move || {
                    let name: String = l.title().chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).take(60).collect();
                    let name = format!("{}.md", name.split_whitespace().collect::<Vec<_>>().join(" "));
                    let Some(f) = rfd::FileDialog::new().set_title("Save this chat").set_file_name(name).save_file() else {
                        return;
                    };
                    let word = match std::fs::write(&f, l.markdown()) {
                        Ok(()) => format!("Saved as {}", f.file_name().unwrap_or_default().to_string_lossy()),
                        Err(e) => format!("Could not save it: {e}"),
                    };
                    list.lock().unwrap().news.push(word);
                    wake();
                });
            }
            Deed::Drop => self.dropping = Some(l.at),
        }
    }

    /// Which of the people in it are friends, so they can get a message.
    fn known(&self, l: &Log) -> Vec<String> {
        let (all, list) = (l.others(), self.pals.list.lock().unwrap());
        let was = |f: &&Friend| all.iter().any(|w| if w.id.is_empty() { w.name == f.name } else { w.id == f.id });
        list.friends.iter().filter(was).map(|f| f.id.clone()).collect()
    }

    fn online(&self, ids: &[String]) -> bool {
        self.pals.list.lock().unwrap().friends.iter().any(|f| f.on && ids.contains(&f.id))
    }

    /// Goes on with a past session. What needs nobody else works at once, the others get an invite
    /// now or when they come online.
    pub fn again(&mut self, l: &Log, now: f64) {
        let (ids, role) = (self.known(l), l.role());
        let who = join(l.others().iter().map(|w| w.name.as_str()));
        if role == Role::Guest {
            let Some(id) = ids.first() else {
                return self.tell(&format!("Only {who} can open this again, and you are not friends here yet"), now);
            };
            if !self.online(&ids) {
                self.tell(&format!("{who} is offline. They get a message as soon as they are online"), now);
            }
            self.wants.retain(|w| w.0 != *id);
            return self.wants.push((id.clone(), l.task.clone()));
        }
        let (far, kind) = (role == Role::Lead, l.kind.unwrap_or(self.cfg.kind));
        if self.agent_status(kind) != Status::Ready {
            return self.tell(&format!("{} has to be ready first, look in Settings", kind.name()), now);
        }
        // whatever is on screen goes on behind it
        self.another(now);
        (self.cfg.kind, self.cfg.remote, self.visit) = (kind, far, None);
        let dir = std::path::Path::new(&l.dir);
        if dir.is_dir() && dir != far_desk() && std::env::home_dir().is_none_or(|h| h != dir) {
            self.set_folder(l.dir.clone());
        }
        self.go_to(Tab::Session, now);
        let go = if far { kind.find().map(|exe| Go { exe, access: self.cfg.lead, ..self.go_far() }) } else { self.go() };
        let Some(go) = go else { return self.tell("Choose the project folder first, then continue it", now) };
        let go = Go { old: Some(l.clone()), ..go };
        // without a friend to send it to, the code is shown
        self.asking = ids.is_empty();
        self.waits = ids;
        self.core.act(if far { Do::Lead(go, l.task.clone(), self.cfg.talk) } else { Do::Host(go, l.task.clone()) });
    }

    /// What happens when you continue this one.
    fn outlook(&self, l: &Log) -> String {
        let ids = self.known(l);
        let who = join(l.others().iter().map(|w| w.name.as_str()));
        let agent = l.others().first().map_or(String::new(), |w| w.agent.clone());
        let agent = if agent.is_empty() { "agent".into() } else { agent };
        let word = match (ids.is_empty(), self.online(&ids)) {
            (true, _) => format!("{who} can join with the new code."),
            (_, true) => format!("{who} is online and gets an invite."),
            _ => format!("{who} is offline and gets an invite once they are back."),
        };
        match l.role() {
            Role::Pair => format!("Your agent can go on right away. {word}"),
            Role::Lead => format!("You can talk to your agent right away. Work on their PC waits for them. {word}"),
            Role::Guest => format!("This runs on {who}'s {agent}, so it can only go on when they open it."),
        }
    }

    /// Changes one past session, or takes it away, while the open one stays open.
    fn change(&mut self, at: u64, f: impl FnOnce(&mut Log)) {
        self.reread();
        let open = self.logs.iter().flatten().nth(self.log_at).map(|l| l.at);
        let Some(all) = &mut self.logs else { return };
        if let Some(l) = all.iter_mut().find(|l| l.at == at) {
            f(l);
            if self.probe {
                store::keep(l);
            }
        }
        store::order(all);
        self.log_at = all.iter().position(|l| Some(l.at) == open).unwrap_or(0);
    }

    /// What is being read right now is about to be old.
    fn reread(&mut self) {
        if self.loading.take().is_some() {
            self.reload = f64::MIN_POSITIVE;
        }
    }

    fn drop_log(&mut self, at: u64, now: f64) {
        self.reread();
        let open = self.logs.iter().flatten().nth(self.log_at).map(|l| l.at);
        let Some(all) = &mut self.logs else { return };
        all.retain(|l| l.at != at);
        self.log_at = all.iter().position(|l| Some(l.at) == open).unwrap_or(0);
        if self.probe {
            store::forget(at);
        }
        if open == Some(at) && self.tab == Tab::History {
            self.go_to(Tab::Session, now);
        }
    }

    /// The boxes for a new name and for deleting.
    pub fn past_box(&mut self, ctx: &egui::Context, p: &Pal, frame: Frame, now: f64) {
        if let Some((at, mut name)) = self.naming.take() {
            let (mut yes, mut no) = (false, false);
            let m = dialog(ctx, "log-name", frame, p.still, |ui| {
                ui.set_width(400.0);
                say(ui, "Rename this chat", bold(20.0), p.text);
                ui.add_space(4.0);
                let r = field(ui, p, "log-name-in", &mut name, "Its name", 400.0);
                ui.ctx().accesskit_node_builder(r.id, |b| b.set_label("Chat name"));
                yes = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                if ui.memory(|m| m.focused().is_none()) && !yes {
                    r.request_focus();
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    yes |= btn(ui, p, Look::Main, "", "Rename").clicked();
                    no = btn(ui, p, Look::Quiet, "", "Cancel").clicked();
                });
            });
            if yes {
                // an empty one brings back the task
                self.change(at, |l| l.name = name.trim().chars().take(200).collect());
            } else if !no && !m.should_close() {
                self.naming = Some((at, name));
            }
        }
        if let Some(at) = self.dropping {
            let (mut yes, mut no) = (false, false);
            let name = self.logs.iter().flatten().find(|l| l.at == at).map_or(String::new(), |l| text::one(l.title()));
            let m = dialog(ctx, "log-drop", frame, p.still, |ui| {
                ui.set_width(400.0);
                say(ui, "Delete this chat?", bold(20.0), p.text);
                say(ui, &format!("\"{name}\" will be gone for good."), reg(14.0), p.muted);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    yes = btn(ui, p, Look::Bad, ic::TRASH, "Delete it").clicked();
                    no = btn(ui, p, Look::Quiet, "", "Keep it").clicked();
                });
            });
            if yes {
                self.drop_log(at, now);
            }
            if yes || no || m.should_close() {
                self.dropping = None;
            }
        }
    }

    pub fn history_page(&mut self, ui: &mut Ui, p: &Pal, now: f64) {
        let logs = self.logs.take().unwrap_or_default();
        let mut go = None;
        if let Some(l) = logs.get(self.log_at) {
            ScrollArea::vertical().id_salt(l.at).auto_shrink(false).show(ui, |ui| {
                Frame::new().inner_margin(egui::Margin::symmetric(24, 28)).show(ui, |ui| {
                    parts::column(ui, 760.0, |ui| {
                        ui.spacing_mut().item_spacing.y = 12.0;
                        text::line(ui, p, l.title(), p.text, 18.0);
                        ui.horizontal(|ui| {
                            let how = if l.solved { "Done" } else { "Ended" };
                            say(ui, &format!("{how} with {}", l.peer), reg(13.0), if l.solved { p.ok } else { p.muted });
                        });
                        say(ui, &self.outlook(l), reg(13.0), p.muted);
                        ui.horizontal(|ui| {
                            let word = match l.role() {
                                Role::Guest => "Ask them to continue",
                                _ => "Continue",
                            };
                            if btn(ui, p, Look::Main, ic::PLAY, word).clicked() {
                                go = Some(l.clone());
                            }
                            if btn(ui, p, Look::Plain, ic::COPY, "Copy as text").clicked() {
                                ui.ctx().copy_text(l.markdown());
                                self.tell("Copied", now);
                            }
                            if btn(ui, p, Look::Bad, ic::TRASH, "Delete").clicked() {
                                self.dropping = Some(l.at);
                            }
                        });
                        ui.add_space(8.0);
                        if self.past_talk.0 != l.at {
                            self.past_talk = (l.at, 0);
                        }
                        if !l.chats.is_empty() {
                            let tab = |id, name| Tabbed { id, name, busy: false, stuck: false };
                            let rest = l.chats.iter().map(|c| tab(c.id, c.title.clone()));
                            let all: Vec<Tabbed> = std::iter::once(tab(0, first(&l.title))).chain(rest).collect();
                            ui.horizontal_wrapped(|ui| {
                                if let Some(n) = strip(ui, p, &all, self.past_talk.1, false).0 {
                                    self.past_talk.1 = n;
                                }
                            });
                        }
                        let items = l.chats.iter().find(|c| c.id == self.past_talk.1).map_or(&l.items, |c| &c.items);
                        self.past_rows.begin(ui);
                        for (n, i) in items.iter().enumerate() {
                            // it was still going when the session ended
                            let cut = i.sort == Sort::Step && i.ok.is_none();
                            let cut = cut.then(|| Item { ok: Some(false), ..i.clone() });
                            let i = cut.as_ref().unwrap_or(i);
                            self.past_rows.show(ui, n, i, |ui| arrive(ui, |ui| parts::item(ui, p, n, i, 1.0, 0.0, true)));
                        }
                    });
                });
            });
        } else {
            ui.add_space(ui.available_height() * 0.36);
            ui.vertical_centered(|ui| {
                say(ui, "Pick a session", bold(20.0), p.text);
                say(ui, "They are listed in the sidebar.", reg(14.0), p.muted);
            });
        }
        self.logs = Some(logs);
        if let Some(l) = go {
            self.again(&l, now);
        }
    }
}
