//! Friends: the page with the list, the way to ask one along, and the card when one of them asks us.

use std::f32::consts::TAU;

use eframe::egui::{
    self, Align, Align2, Color32, CursorIcon, Frame, Id, Layout, Mesh, Order, Painter, Pos2, Response, RichText, ScrollArea,
    Sense, Shape, Stroke, TextEdit, Ui, WidgetInfo, accesskit::Role as Kind, vec2,
};
use egui_phosphor::regular as ic;

use super::glow::ring;
use super::ink;
use super::motion::{arrive, flow, grow, hop, hop_from, remember};
use super::parts::{Look, boxed, btn, btn_on, card, column, cut, edit, icon_btn, mix, say};
use super::theme::{Pal, bold, hex, med, mono, reg};
use super::{App, Tab};
use crate::core::{Do, Go, Phase, Role};
use crate::pals::{self, Call, Card, Friend, Sent};
use crate::store::Log;

/// A round picture made of the first letter and two colours that are always the same for one person.
pub fn face(paint: &Painter, at: Pos2, r: f32, id: &str, name: &str, k: f32) {
    const pairs: [(u32, u32); 6] = [
        (0xff9a4c, 0xe0457c),
        (0x8a5cf0, 0x3f86f0),
        (0xf0609c, 0x8a3ce0),
        (0x2fae8c, 0x3f7ff0),
        (0xf0a83c, 0xe8603c),
        (0x5a6cff, 0x2fb0d0),
    ];
    let n = id.bytes().fold(7usize, |n, b| n.wrapping_mul(31).wrapping_add(b as usize));
    let (a, b) = pairs[n % pairs.len()];
    let mut m = Mesh::default();
    m.colored_vertex(at, mix(hex(a), hex(b), 0.5).gamma_multiply(k));
    let steps = 40;
    for i in 0..steps {
        let t = TAU * i as f32 / steps as f32;
        let d = vec2(t.cos(), t.sin());
        let c = mix(hex(a), hex(b), 0.5 + 0.35 * (d.x + d.y)).gamma_multiply(k);
        m.colored_vertex(at + d * (r - 0.6), c);
        m.colored_vertex(at + d * (r + 0.6), Color32::TRANSPARENT);
        let (p, q) = (1 + i * 2, 1 + (i + 1) % steps * 2);
        m.add_triangle(0, p, q);
        m.add_triangle(p, p + 1, q);
        m.add_triangle(p + 1, q + 1, q);
    }
    paint.add(Shape::mesh(m));
    let first: String = name.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
    paint.text(at, Align2::CENTER_CENTER, first, bold(r * 1.05), Color32::WHITE.gamma_multiply(k));
}

/// The green light of someone who is there.
fn lamp(paint: &Painter, at: Pos2, back: Color32, c: Color32) {
    paint.circle_filled(at, 5.0, back);
    paint.circle_filled(at, 3.4, c);
}

/// A friend as a small button: a face, the name and a word.
fn pill(ui: &mut Ui, p: &Pal, f: &Friend, word: &str, on: bool, ink: Color32) -> Response {
    let name = ui.painter().layout_no_wrap(super::text::one(&f.name), med(13.0), p.text);
    let note = ui.painter().layout_no_wrap(word.to_owned(), reg(12.5), ink);
    let w = 38.0 + name.size().x + if word.is_empty() { 0.0 } else { note.size().x + 8.0 } + 12.0;
    let id = Id::unique(("pill", &f.id));
    let wide = hop(ui.ctx(), id.with("wide"), w, 0.3, p.still);
    let (r, res) = ui.allocate_exact_size(vec2(wide, 34.0), Sense::click());
    res.widget_info(|| WidgetInfo::selected(Kind::Button, true, on, format!("Invite {}", f.name)));
    let hot = flow(ui, id, res.hovered() || res.has_focus(), 0.18);
    let sel = flow(ui, id.with("on"), on, 0.25);
    let paint = ui.painter();
    paint.rect(
        r,
        17,
        mix(p.panel, p.raised, hot.max(sel)),
        Stroke::new(1.0, mix(p.line, p.friend, sel)),
        egui::StrokeKind::Inside,
    );
    let y = r.center().y;
    face(paint, egui::pos2(r.left() + 18.0, y), 11.0, &f.id, &f.name, 1.0);
    if f.on {
        lamp(paint, egui::pos2(r.left() + 26.0, y + 8.0), p.panel, if f.busy { p.you } else { p.ok });
    }
    let x = r.left() + 36.0;
    let end = x + name.size().x + 8.0;
    paint.galley(egui::pos2(x, y - name.size().y / 2.0), name, p.text);
    let clip = paint.with_clip_rect(r);
    clip.galley(egui::pos2(end, y - note.size().y / 2.0), note, ink);
    res.on_hover_cursor(CursorIcon::PointingHand)
}

fn presence(f: &Friend, p: &Pal) -> (&'static str, Color32) {
    match (f.on, f.busy) {
        (true, true) => ("In a session", p.you),
        (true, false) => ("Online", p.ok),
        _ => ("Offline", p.faint),
    }
}

impl App {
    /// The list, whoever is there first.
    fn pal_list(&self) -> Vec<Friend> {
        let mut v = self.pals.list.lock().unwrap().friends.clone();
        v.sort_by_key(|f| (!f.on, f.busy, f.name.to_lowercase()));
        v
    }

    /// Sends a code of their own to a friend, for the session that is open.
    pub fn call_friend(&mut self, id: &str) {
        let (code, task, far) = {
            let s = self.core.state.lock().unwrap();
            (s.desk.as_ref().and_then(|d| d.invite()), s.task.clone(), s.role == Role::Lead)
        };
        if let Some(code) = code {
            self.pals.act(pals::Do::Call { to: id.into(), code, task, far });
        }
    }

    /// Before a session: who should get an invite as soon as it is open.
    pub fn guest_list(&mut self, ui: &mut Ui, p: &Pal) {
        let all: Vec<Friend> = self.pal_list().into_iter().filter(|f| f.on).take(8).collect();
        self.picks.retain(|id| all.iter().any(|f| f.id == *id));
        grow(ui, Id::unique("guest-list"), p.still, |ui| {
            if all.is_empty() {
                return;
            }
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                let (r, _) = ui.allocate_exact_size(vec2(38.0, 34.0), Sense::hover());
                ui.painter().text(r.left_center(), Align2::LEFT_CENTER, "Invite", reg(13.0), p.muted);
                for f in &all {
                    let on = self.picks.contains(&f.id);
                    let word = if on { ic::CHECK } else { "" };
                    if pill(ui, p, f, word, on, p.friend).clicked() {
                        match on {
                            true => self.picks.retain(|i| *i != f.id),
                            false => self.picks.push(f.id.clone()),
                        }
                    }
                }
            });
        });
    }

    /// While a session is open: one click asks a friend along.
    pub fn ask_along(&mut self, ui: &mut Ui, p: &Pal) {
        let all: Vec<Friend> = self.pal_list().into_iter().filter(|f| f.on).take(10).collect();
        let sent = self.pals.list.lock().unwrap().sent.clone();
        let here: Vec<String> = {
            let s = self.core.state.lock().unwrap();
            s.peers.iter().filter_map(|q| q.card.as_ref().map(|c| c.id.clone())).collect()
        };
        let mut hit = None;
        grow(ui, Id::unique("ask-along"), p.still, |ui| {
            if all.is_empty() {
                return;
            }
            say(ui, "Or invite a friend with one click", med(13.5), p.muted);
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                for f in &all {
                    let (word, on, ink) = match sent.get(&f.id) {
                        _ if here.contains(&f.id) => ("Here", true, p.ok),
                        Some(Sent::Going) => ("Sending", true, p.faint),
                        Some(Sent::There) => ("Invited", true, p.friend),
                        Some(Sent::No) => ("Declined", false, p.bad),
                        Some(Sent::Lost) => ("Not reached", false, p.bad),
                        None if f.busy => ("In a session", false, p.faint),
                        None => ("Invite", false, p.faint),
                    };
                    if pill(ui, p, f, word, on, ink).clicked() && !on {
                        hit = Some(f.id.clone());
                    }
                }
            });
        });
        if let Some(id) = hit {
            self.call_friend(&id);
        }
    }

    pub fn friends_page(&mut self, ui: &mut Ui, p: &Pal, now: f64) {
        let (wishes, asked, me) = {
            let l = self.pals.list.lock().unwrap();
            (l.wishes.clone(), l.asked.clone(), l.me.clone())
        };
        let all = self.pal_list();
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            Frame::new().inner_margin(egui::Margin::symmetric(24, 32)).show(ui, |ui| {
                column(ui, 680.0, |ui| {
                    ui.spacing_mut().item_spacing.y = 12.0;
                    arrive(ui, |ui| {
                        say(ui, "Friends", bold(26.0), p.text);
                        say(ui, "Invite them with one click. They get a card and only have to accept.", reg(14.5), p.muted);
                    });
                    if !self.cfg.reach {
                        arrive(ui, |ui| {
                            card(ui, p, |ui| {
                                say(ui, "Friends are switched off, so nobody can reach you here.", reg(14.0), p.muted);
                                if btn(ui, p, Look::Main, "", "Switch on").clicked() {
                                    self.cfg.reach = true;
                                }
                            });
                        });
                        return;
                    }
                    for w in &wishes {
                        arrive(ui, |ui| self.wish(ui, p, &w.card, &w.name));
                    }
                    arrive(ui, |ui| self.add_card(ui, p, me.as_ref(), now));
                    ui.add_space(6.0);
                    if all.is_empty() && asked.is_empty() {
                        arrive(ui, |ui| {
                            ui.vertical_centered(|ui| {
                                ui.add_space(18.0);
                                say(ui, "No friends here yet", med(15.0), p.text);
                                say(
                                    ui,
                                    "Swap friend codes once, or add someone while you are in a session with them.",
                                    reg(13.5),
                                    p.muted,
                                );
                            });
                        });
                    }
                    for f in &all {
                        arrive(ui, |ui| self.friend_row(ui, p, f, now));
                    }
                    for c in &asked {
                        arrive(ui, |ui| {
                            row(ui, p, |ui| {
                                spot(ui, |paint, at| {
                                    paint.circle_stroke(at, 16.0, Stroke::new(1.0, p.line));
                                    paint.text(at, Align2::CENTER_CENTER, ic::HOURGLASS_MEDIUM, reg(15.0), p.faint);
                                });
                                two(ui, p, &self.code_of(&c.id), "Waiting for them to accept", p.faint, |ui| {
                                    if btn(ui, p, Look::Quiet, "", "Take back").clicked() {
                                        self.pals.act(pals::Do::Drop(c.id.clone()));
                                    }
                                });
                            });
                        });
                    }
                    ui.add_space(20.0);
                });
            });
        });
    }

    fn code_of(&self, id: &str) -> String {
        self.pals.list.lock().unwrap().codes.get(id).map_or("New here".into(), |c| format!("Friend code {c}"))
    }

    fn wish(&mut self, ui: &mut Ui, p: &Pal, c: &Card, name: &str) {
        let r = row(ui, p, |ui| {
            spot(ui, |paint, at| face(paint, at, 17.0, &c.id, name, 1.0));
            two(ui, p, &format!("{name} wants to be friends"), &self.code_of(&c.id), p.muted, |ui| {
                if btn(ui, p, Look::Main, ic::CHECK, "Accept").clicked() {
                    self.pals.act(pals::Do::Yes(c.id.clone()));
                }
                if btn(ui, p, Look::Quiet, "", "Decline").clicked() {
                    self.pals.act(pals::Do::No(c.id.clone()));
                }
            });
        });
        ring(ui, p, r, 14.0, 0.6);
    }

    fn add_card(&mut self, ui: &mut Ui, p: &Pal, me: Option<&Card>, now: f64) {
        card(ui, p, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            say(ui, "Your friend code", med(13.5), p.muted);
            ui.horizontal(|ui| {
                ui.set_min_height(36.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let fresh = now - self.gave < 1.6;
                    let (pic, word) = if fresh { (ic::CHECK, "Copied") } else { (ic::COPY, "Copy friend code") };
                    let code = me.and_then(|m| self.pals.list.lock().unwrap().codes.get(&m.id).cloned());
                    if btn_on(ui, p, Look::Plain, pic, word, code.is_some()).clicked()
                        && let Some(c) = &code
                    {
                        ui.ctx().copy_text(c.clone());
                        self.gave = now;
                        ui.ctx().request_repaint_after_secs(1.7);
                    }
                    let r = ui.available_rect_before_wrap();
                    match &code {
                        Some(c) => tiles(ui, p, r, c),
                        None => {
                            cut(ui.painter(), r.left_center(), r.width(), "Getting it", reg(14.0), p.faint);
                        }
                    }
                });
            });
            ui.add_space(2.0);
            let id = Id::unique("friend-code");
            ui.horizontal(|ui| {
                let w = ui.available_width() - 130.0;
                let res = ui.allocate_ui_with_layout(vec2(w, 38.0), Layout::top_down(Align::LEFT), |ui| {
                    boxed(ui, p, id, |ui| {
                        ui.set_width(w - 26.0);
                        let e = edit(TextEdit::singleline(&mut self.pal_in), p, "Paste the code of a friend");
                        ink::show(ui, p, e.id(id).desired_width(f32::INFINITY)).response.response
                    })
                });
                let ok = pals::parse(&self.pal_in).is_some();
                let enter = res.inner.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if btn_on(ui, p, if ok { Look::Main } else { Look::Plain }, ic::USER_PLUS, "Add friend", ok).clicked()
                    || enter && ok
                {
                    self.pals.act(pals::Do::Add(std::mem::take(&mut self.pal_in)));
                }
            });
            if !self.pal_in.trim().is_empty() && pals::parse(&self.pal_in).is_none() {
                say(ui, "That is not a friend code. It looks like PAL-K7Q-2MX-4TB", reg(13.0), p.bad);
            }
            if let Some(m) = me {
                ui.horizontal(|ui| {
                    ui.set_min_height(34.0);
                    say(ui, "A friend with Duobug 2.1 or older needs the long one.", reg(13.0), p.faint);
                    if btn(ui, p, Look::Quiet, "", "Copy long code").clicked() {
                        ui.ctx().copy_text(pals::long(&m.id));
                        self.tell("Copied", now);
                    }
                });
            }
        });
    }

    fn friend_row(&mut self, ui: &mut Ui, p: &Pal, f: &Friend, now: f64) {
        let (word, ink) = presence(f, p);
        row(ui, p, |ui| {
            spot(ui, |paint, at| {
                face(paint, at, 17.0, &f.id, &f.name, if f.on { 1.0 } else { 0.55 });
                if f.on {
                    lamp(paint, at + vec2(12.0, 12.0), p.panel, ink);
                }
            });
            two(ui, p, &f.name, word, ink, |ui| {
                let sure = self.armed.as_ref().is_some_and(|(id, t)| *id == f.id && now - t < 3.0);
                if sure {
                    if btn(ui, p, Look::Bad, "", "Remove").clicked() {
                        self.pals.act(pals::Do::Drop(f.id.clone()));
                        self.armed = None;
                    }
                    ui.ctx().request_repaint_after_secs(0.5);
                } else if icon_btn(ui, p, ic::TRASH, &format!("Remove {}", f.name)).clicked() {
                    self.armed = Some((f.id.clone(), now));
                }
                if f.on && btn(ui, p, Look::Plain, ic::PAPER_PLANE_TILT, "Invite").clicked() {
                    let open = self.core.state.lock().unwrap().desk.is_some();
                    if open {
                        self.call_friend(&f.id);
                        self.tell(&format!("Invite sent to {}", f.name), now);
                    } else {
                        if !self.picks.contains(&f.id) {
                            self.picks.push(f.id.clone());
                        }
                        self.go_to(Tab::Session, now);
                    }
                }
            });
        });
    }

    /// A friend is calling: the card slides in at the top and waits for an answer.
    pub fn callers(&mut self, ctx: &egui::Context, p: &Pal, now: f64) {
        let calls = self.pals.list.lock().unwrap().calls.clone();
        let mut y = 62.0;
        for c in calls.iter().take(3) {
            let id = Id::unique(("call", &c.code));
            let k = hop_from(ctx, id.with("come"), 0.0, 1.0, 0.5, p.still).clamp(0.0, 1.0);
            let mut say_yes = None;
            let res = egui::Area::new(id)
                .order(Order::Foreground)
                .anchor(Align2::RIGHT_TOP, vec2(-22.0 + 60.0 * (1.0 - k), y))
                .show(ctx, |ui| {
                    // solid early, so the page does not shine through
                    ui.multiply_opacity((k * 1.8).min(1.0));
                    let r = Frame::new().fill(p.panel).corner_radius(18).inner_margin(18).show(ui, |ui| {
                        ui.set_width(340.0);
                        ui.spacing_mut().item_spacing.y = 8.0;
                        say_yes = self.call_card(ui, p, c);
                    });
                    ring(ui, p, r.response.rect, 18.0, 0.9 * k);
                });
            remember(ctx, id, res.response.layer_id);
            y += res.response.rect.height() + 14.0;
            match say_yes {
                Some(true) => self.follow(c, now),
                Some(false) => self.pals.act(pals::Do::Reply(c.code.clone(), false)),
                None => {}
            }
        }
    }

    fn call_card(&mut self, ui: &mut Ui, p: &Pal, c: &Call) -> Option<bool> {
        ui.horizontal(|ui| {
            spot(ui, |paint, at| face(paint, at, 17.0, &c.id, &c.name, 1.0));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                say(ui, &c.name, bold(15.5), p.text);
                let word = match (c.again, c.far) {
                    (true, _) => "wants to go on with this session",
                    (_, true) => "wants to help you with their agent",
                    _ => "wants to work with you",
                };
                say(ui, word, reg(13.5), p.muted);
            });
        });
        if !c.task.is_empty() {
            Frame::new().fill(p.bg).corner_radius(10).inner_margin(12).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(egui::Label::new(RichText::new(&c.task).font(reg(13.5)).color(p.text)).wrap());
            });
        }
        let ready = self.why_not().is_none();
        let hint = if c.again {
            "It needs your agent. Duobug opens it again and invites them.".to_owned()
        } else if c.far {
            "Next you choose the folder and what their agent may do. Nothing happens before that.".to_owned()
        } else {
            match std::path::Path::new(&self.cfg.dir).file_name().filter(|_| ready) {
                Some(d) => format!("You join with {} in the folder {}.", self.cfg.kind.name(), d.to_string_lossy()),
                None => "You can get everything ready first, the invite stays open.".into(),
            }
        };
        say(ui, &hint, reg(12.5), p.faint);
        ui.horizontal(|ui| {
            let mut out = None;
            if btn(ui, p, Look::Main, ic::CHECK, if c.again { "Continue" } else if c.far { "Have a look" } else { "Join" }).clicked() {
                out = Some(true);
            }
            if btn(ui, p, Look::Quiet, "", "Decline").clicked() {
                out = Some(false);
            }
            out
        })
        .inner
    }

    /// What keeps us from joining a session with our own agent.
    fn why_not(&mut self) -> Option<&'static str> {
        let was = std::mem::replace(&mut self.cfg.remote, false);
        let why = self.missing(false);
        self.cfg.remote = was;
        why
    }

    /// The past session an invite is about, if it is one we were in with them.
    fn same(&self, c: &Call) -> Option<Log> {
        let was = |l: &&Log| {
            l.others().iter().any(|w| if w.id.is_empty() { w.name == c.name } else { w.id == c.id })
                && !c.task.is_empty()
                && l.task.starts_with(&c.task)
        };
        self.logs.iter().flatten().filter(was).max_by_key(|l| l.at).cloned()
    }

    fn follow(&mut self, c: &Call, now: f64) {
        let old = self.same(c);
        let phase = self.core.state.lock().unwrap().phase.clone();
        match phase {
            Phase::Idle => {}
            Phase::Ended => self.core.act(Do::Reset),
            _ => return self.tell("End this session first", now),
        }
        self.pals.act(pals::Do::Reply(c.code.clone(), true));
        if c.again {
            return match old {
                Some(l) => self.again(&l, now),
                None => self.tell("That session is not on this PC any more", now),
            };
        }
        self.go_to(Tab::Session, now);
        self.cfg.remote = c.far;
        self.visit = c.far.then(|| c.name.clone());
        if !c.far
            && self.missing(false).is_none()
            && let Some(g) = self.go()
        {
            return self.core.act(Do::Join(Go { old, ..g }, c.code.clone()));
        }
        self.old = old;
        self.code_in = c.code.clone();
        if let Some(w) = self.missing(false).filter(|_| !c.far) {
            self.tell(w, now);
        }
    }
}

/// A friend code, in tiles so nobody takes it for the code of a session.
fn tiles(ui: &Ui, p: &Pal, r: egui::Rect, code: &str) {
    let paint = ui.painter();
    let mut x = r.left();
    for (n, s) in code.split('-').enumerate() {
        let (font, ink) = if n == 0 { (med(14.0), p.muted) } else { (mono(17.0), p.friend) };
        let g = paint.layout_no_wrap(s.into(), font, ink);
        let pad = if n == 0 { 0.0 } else { 11.0 };
        let b = egui::Rect::from_min_size(egui::pos2(x, r.center().y - 17.0), vec2(g.size().x + 2.0 * pad, 34.0));
        if n > 0 {
            paint.rect_filled(b, 9, p.friend_dim);
        }
        paint.galley(egui::pos2(b.left() + pad, b.center().y - g.size().y / 2.0), g, ink);
        x = b.right() + if n == 0 { 10.0 } else { 6.0 };
    }
}

fn row(ui: &mut Ui, p: &Pal, add: impl FnOnce(&mut Ui)) -> egui::Rect {
    let f = Frame::new().fill(p.panel).stroke(Stroke::new(1.0, p.line)).corner_radius(14);
    f.inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.allocate_ui_with_layout(vec2(ui.available_width(), 40.0), Layout::left_to_right(Align::Center), add);
        })
        .response
        .rect
}

/// Room for a face.
fn spot(ui: &mut Ui, add: impl FnOnce(&Painter, Pos2)) {
    let (r, _) = ui.allocate_exact_size(vec2(38.0, 38.0), Sense::hover());
    add(ui.painter(), r.center());
}

/// Two lines on the left and buttons on the right.
fn two(ui: &mut Ui, p: &Pal, name: &str, sub: &str, ink: Color32, add: impl FnOnce(&mut Ui)) {
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        add(ui);
        let r = ui.available_rect_before_wrap();
        cut(ui.painter(), egui::pos2(r.left() + 4.0, r.center().y - 9.0), r.width() - 10.0, name, med(14.5), p.text);
        cut(ui.painter(), egui::pos2(r.left() + 4.0, r.center().y + 10.0), r.width() - 10.0, sub, reg(12.5), ink);
    });
}
