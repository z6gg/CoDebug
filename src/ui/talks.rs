//! The chats of one session, as tabs above the conversation.

use eframe::egui::{
    self, Align, Align2, CursorIcon, Frame, Id, Key, Layout, ScrollArea, Sense, Stroke, Ui, UiBuilder, WidgetInfo,
    accesskit::Role, pos2, vec2,
};
use egui_phosphor::regular as ic;

use super::App;
use super::motion::{dialog, flow};
use super::parts::{Look, btn, context, cut, entry, field, icon_btn, mix, say};
use super::theme::{Pal, bold, med, reg};
use crate::core::{Core, Do, Mood, State};

pub struct Tabbed {
    pub id: u32,
    pub name: String,
    pub busy: bool,
    pub stuck: bool,
}

/// The tabs. Returns the one that was clicked, and one with what to do to it: true renames, false deletes.
pub fn strip(ui: &mut Ui, p: &Pal, all: &[Tabbed], at: u32, may: bool) -> (Option<u32>, Option<(u32, bool)>) {
    let (mut hit, mut deed) = (None, None);
    for t in all {
        let on = t.id == at;
        let wide = ui.painter().layout_no_wrap(super::text::one(&t.name), med(13.0), p.text).size().x.min(170.0);
        let mark = t.busy || t.stuck;
        let (r, res) = ui.allocate_exact_size(vec2(wide + if mark { 38.0 } else { 24.0 }, 30.0), Sense::click());
        res.widget_info(|| WidgetInfo::selected(Role::Tab, true, on, format!("Chat: {}", t.name)));
        let hot = flow(ui, res.id, res.hovered() || res.has_focus() || on, 0.16);
        ui.painter().rect(
            r,
            9,
            p.raised.gamma_multiply(hot * if on { 1.0 } else { 0.5 }),
            Stroke::new(1.0, mix(p.line, p.you, if on { 0.5 } else { 0.0 })),
            egui::StrokeKind::Inside,
        );
        let mut x = r.left() + 12.0;
        if mark {
            ui.painter().circle_filled(pos2(x + 3.0, r.center().y), 3.5, if t.stuck { p.you } else { p.ok });
            x += 14.0;
        }
        cut(ui.painter(), pos2(x, r.center().y), wide + 1.0, &t.name, med(13.0), mix(p.muted, p.text, hot));
        if may {
            context(&res, |ui| {
                if entry(ui, p, ic::PENCIL_SIMPLE, "Rename", p.text) {
                    deed = Some((t.id, true));
                }
                if t.id > 0 && entry(ui, p, ic::TRASH, "Delete", p.bad) {
                    deed = Some((t.id, false));
                }
            });
        }
        if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            hit = Some(t.id);
        }
    }
    (hit, deed)
}

pub fn first(title: &str) -> String {
    if title.is_empty() { "Main chat".into() } else { title.into() }
}

fn tab(id: u32, s: &State) -> Tabbed {
    let name = match (id, s.title.is_empty()) {
        (0, _) => first(&s.title),
        (_, true) => "New chat".into(),
        _ => s.title.clone(),
    };
    let stuck = !s.asks.is_empty() || matches!(s.mood, Mood::NeedsYou | Mood::Limit | Mood::Failed);
    Tabbed { id, name, busy: s.mood == Mood::Working || s.moving().is_some(), stuck }
}

impl App {
    /// The chat that is open, or the session itself, which is also its first chat.
    pub fn line(&self) -> Core {
        let c = self.core.state.lock().unwrap().chats.iter().find(|c| c.0 == self.talk).map(|c| c.1.clone());
        c.unwrap_or_else(|| self.core.clone())
    }

    fn tabs(&self) -> Vec<Tabbed> {
        let s = self.core.state.lock().unwrap();
        let rest = s.chats.iter().map(|(n, c)| tab(*n, &c.state.lock().unwrap()));
        std::iter::once(tab(0, &s)).chain(rest).collect()
    }

    /// Opens another chat of this session. What was typed in this one is there when you come back.
    pub fn to_chat(&mut self, n: u32) {
        if n == self.talk {
            return;
        }
        self.drafts.retain(|d| d.0 != self.talk);
        self.drafts.push((self.talk, std::mem::take(&mut self.words), std::mem::take(&mut self.clips)));
        if let Some(i) = self.drafts.iter().position(|d| d.0 == n) {
            (_, self.words, self.clips) = self.drafts.remove(i);
        }
        self.talk = n;
        self.answer.clear();
        (self.chat, self.rows, self.wrote) = Default::default();
        let line = self.line();
        let s = line.state.lock().unwrap();
        // what is already there does not come in again
        self.born = vec![-9.0; s.items.len()];
        (self.sent, self.got) = (s.sent, s.got);
    }

    pub fn chat_bar(&mut self, ui: &mut Ui, p: &Pal, live: bool) {
        let all = self.tabs();
        // a new chat opens as soon as the session made it
        if let Some(had) = self.opening
            && all.len() > had
        {
            self.opening = None;
            self.to_chat(all.last().map_or(0, |t| t.id));
            ui.memory_mut(|m| m.request_focus(Id::unique("words")));
        }
        let mut hit = (None, None);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
        let (tabs, new) = r.split_left_right_at_x(r.right() - 36.0);
        let mut c = ui.new_child(UiBuilder::new().max_rect(new).layout(Layout::right_to_left(Align::Center)));
        if live && icon_btn(&mut c, p, ic::NOTE_PENCIL, "New chat").clicked() {
            let old: Vec<String> = {
                let s = self.core.state.lock().unwrap();
                s.peers.iter().filter(|q| q.up && !q.new).map(|q| q.name.clone()).collect()
            };
            if old.is_empty() {
                self.opening = Some(all.len());
                self.core.act(Do::Open);
            } else {
                let now = ui.input(|i| i.time);
                self.tell(&format!("{} needs the newest Duobug for more than one chat", old.join(" and ")), now);
            }
        }
        let mut c = ui.new_child(UiBuilder::new().max_rect(tabs));
        ScrollArea::horizontal().id_salt("chats").auto_shrink(false).show(&mut c, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                hit = strip(ui, p, &all, self.talk, live);
            });
        });
        if let Some(n) = hit.0 {
            self.to_chat(n);
        }
        if let Some((n, name)) = hit.1 {
            let now = all.iter().find(|t| t.id == n).map_or(String::new(), |t| t.name.clone());
            self.chat_deed = Some((n, now, name));
        }
    }

    /// The boxes for a new name and for deleting a chat.
    pub fn chat_box(&mut self, ctx: &egui::Context, p: &Pal, frame: Frame) {
        let Some((n, mut name, rename)) = self.chat_deed.take() else { return };
        let (mut yes, mut no) = (false, false);
        let m = dialog(ctx, "chat-deed", frame, p.still, |ui| {
            ui.set_width(400.0);
            say(ui, if rename { "Rename this chat" } else { "Delete this chat?" }, bold(20.0), p.text);
            ui.add_space(4.0);
            if rename {
                let r = field(ui, p, "chat-name-in", &mut name, "Its name", 400.0);
                yes = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            } else {
                say(ui, &format!("\"{name}\" will be gone for everyone in this session."), reg(14.0), p.muted);
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let (look, icon, word) = if rename { (Look::Main, "", "Rename") } else { (Look::Bad, ic::TRASH, "Delete it") };
                yes |= btn(ui, p, look, icon, word).clicked();
                no = btn(ui, p, Look::Quiet, "", if rename { "Cancel" } else { "Keep it" }).clicked();
            });
        });
        if !yes {
            if !no && !m.should_close() {
                self.chat_deed = Some((n, name, rename));
            }
            return;
        }
        if !rename {
            if self.talk == n {
                self.to_chat(0);
            }
            self.drafts.retain(|d| d.0 != n);
            return self.core.act(Do::Shut(n));
        }
        let c = self.core.state.lock().unwrap().chats.iter().find(|c| c.0 == n).map(|c| c.1.clone());
        c.unwrap_or_else(|| self.core.clone()).act(Do::Title(name.trim().into()));
    }
}

/// The size and the place of a chat without words yet.
pub fn empty(ui: &mut Ui, p: &Pal, agent: &str) {
    ui.add_space(ui.available_height() * 0.3);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 60.0), Sense::hover());
    ui.painter().text(r.center_top(), Align2::CENTER_TOP, "What is this chat about?", bold(20.0), p.text);
    let s = format!("{agent} starts fresh here and knows nothing of the other chats.");
    ui.painter().text(r.center_top() + vec2(0.0, 32.0), Align2::CENTER_TOP, s, reg(14.0), p.muted);
}
