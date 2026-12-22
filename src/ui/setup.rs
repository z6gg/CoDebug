//! The first start: a few questions, each answer drawn so it needs no explaining.

use eframe::egui::{
    self, Align2, Color32, CursorIcon, FontId, Key, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, UiBuilder,
    WidgetInfo, accesskit::Role, pos2, vec2,
};
use egui_phosphor::regular as ic;

use super::App;
use super::home::{access, status_word};
use super::intro::{lower, soft};
use super::motion::{flow, hop, land};
use super::parts::{Look, btn, ease, field, mix, number, say, switch};
use super::theme::{Pal, bold, day, med, mono, night, reg};
use crate::agent::{Access, kinds};

const last: usize = 5;

fn head(ui: &mut Ui, p: &Pal, a: &str, b: &str) {
    ui.vertical_centered(|ui| {
        say(ui, a, bold(27.0), p.text);
        say(ui, b, reg(14.5), p.muted);
    });
    ui.add_space(14.0);
}

fn big_btn(ui: &mut Ui, p: &Pal, name: &str) -> bool {
    let g = ui.painter().layout_no_wrap(name.to_owned(), med(15.0), p.ink);
    let (r, res) = ui.allocate_exact_size(g.size() + vec2(56.0, 27.0), Sense::click());
    res.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    let hot = ui.ctx().animate_bool_with_time(res.id, res.hovered() || res.has_focus(), 0.16);
    let paint = ui.painter();
    let r = r.shrink(res.is_pointer_button_down_on() as u8 as f32);
    paint.rect_filled(r, 12, mix(p.main, p.muted, hot * 0.25));
    paint.galley(r.center() - g.size() / 2.0, g, p.ink);
    res.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// Lays out `n` things of one width next to each other, in the middle.
pub fn row(ui: &mut Ui, n: usize, wide: f32, mut add: impl FnMut(&mut Ui, usize)) {
    let gap = 14.0;
    let all = wide * n as f32 + gap * (n as f32 - 1.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(((ui.available_width() - all) / 2.0).max(0.0));
        for i in 0..n {
            if i > 0 {
                ui.add_space(gap);
            }
            add(ui, i);
        }
    });
}

pub struct Card<'a> {
    pub name: &'a str,
    pub hint: &'a str,
    /// None for a picture that is only there to look at
    pub on: Option<bool>,
    pub wide: f32,
    /// how long it has been on screen, for coming in one after the other
    pub age: f32,
}

const art: f32 = 132.0;

pub fn show(ui: &mut Ui, p: &Pal, c: Card, draw: impl FnOnce(&Painter, Rect)) -> bool {
    let sense = if c.on.is_some() { Sense::click() } else { Sense::hover() };
    let (r, res) = ui.allocate_exact_size(vec2(c.wide, art + 86.0), sense);
    let on = c.on == Some(true);
    if c.on.is_some() {
        res.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, c.name));
    }
    let t = hop(ui.ctx(), res.id, on as u8 as f32, 0.28, p.still);
    let hot = flow(ui, res.id.with("hot"), c.on.is_some() && (res.hovered() || res.has_focus()), 0.2);
    let k = ease(c.age / 0.5);
    let r = r.translate(vec2(0.0, (1.0 - land(c.age / 0.6)) * 30.0 - hot * 3.0));
    let mut paint = ui.painter().clone();
    paint.multiply_opacity(k);
    paint.rect(r, 18, mix(p.panel, p.raised, hot * 0.4), Stroke::new(1.0 + t, mix(p.line, p.main, t)), StrokeKind::Inside);
    let pic = Rect::from_min_size(r.min + vec2(10.0, 10.0), vec2(c.wide - 20.0, art));
    paint.rect_filled(pic, 11, p.bg);
    draw(&paint.with_clip_rect(pic.intersect(paint.clip_rect())), pic);
    paint.text(pos2(r.left() + 16.0, pic.bottom() + 19.0), Align2::LEFT_CENTER, c.name, med(14.5), p.text);
    let g = paint.layout(c.hint.to_owned(), reg(12.5), p.muted, c.wide - 32.0);
    paint.galley(pos2(r.left() + 16.0, pic.bottom() + 32.0), g, p.muted);
    if t > 0.0 {
        let at = pic.right_top() + vec2(-14.0, 14.0);
        paint.circle_filled(at, 10.0 * t, p.main);
        paint.text(at, Align2::CENTER_CENTER, ic::CHECK, reg(12.0), p.ink.gamma_multiply(t));
    }
    if c.on.is_none() {
        return false;
    }
    res.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

fn bar(paint: &Painter, at: Pos2, wide: f32, c: Color32) {
    paint.rect_filled(Rect::from_min_size(at, vec2(wide.max(0.0), 6.0)), 3, c);
}

/// The app itself, very small, in the theme it stands for.
fn tiny_app(paint: &Painter, r: Rect, q: &Pal) {
    let f = r.shrink2(vec2(r.width() * 0.09, 13.0));
    paint.rect(f, 9, q.shell, Stroke::new(1.0, q.line), StrokeKind::Outside);
    let page = Rect::from_min_max(f.min + vec2(f.width() * 0.27, 13.0), f.max - vec2(5.0, 5.0));
    paint.rect(page, 6, q.bg, Stroke::new(1.0, q.line), StrokeKind::Inside);
    paint.circle_filled(f.min + vec2(9.0, 7.5), 2.5, q.you);
    paint.circle_filled(f.min + vec2(17.0, 7.5), 2.5, q.friend);
    let s = f.width() * 0.27 - 16.0;
    paint.rect_filled(Rect::from_min_size(f.min + vec2(5.0, 16.0), vec2(s + 6.0, 11.0)), 4, q.raised);
    for (i, k) in [0.7, 0.9, 0.55, 0.8].into_iter().enumerate() {
        bar(paint, f.min + vec2(9.0, 18.5 + i as f32 * 14.0), s * k, if i == 0 { q.muted } else { q.line });
    }
    let c = page.center();
    let wide = page.width() * 0.8;
    bar(paint, pos2(c.x - wide * 0.27, page.top() + 17.0), wide * 0.54, q.text);
    let b = Rect::from_center_size(c + vec2(0.0, 13.0), vec2(wide, 38.0));
    paint.rect(b, 8, q.panel, Stroke::new(1.0, q.line), StrokeKind::Inside);
    bar(paint, b.min + vec2(8.0, 8.0), wide * 0.5, q.faint);
    paint.rect_filled(Rect::from_min_size(b.max - vec2(34.0, 16.0), vec2(28.0, 10.0)), 4, q.main);
}

fn terminal(paint: &Painter, r: Rect, p: &Pal, word: &str, t: f32) {
    let f = r.shrink2(vec2(16.0, 16.0));
    paint.rect(f, 9, p.panel, Stroke::new(1.0, p.line), StrokeKind::Inside);
    bar(paint, f.min + vec2(13.0, 10.0), 34.0, p.line);
    let t = t % 4.6;
    let n = ((t - 0.4).max(0.0) * 9.0) as usize;
    let typed: String = word.chars().take(n).collect();
    let y = f.top() + 36.0;
    let a = paint.text(pos2(f.left() + 13.0, y), Align2::LEFT_CENTER, ">", mono(13.0), p.faint);
    let b = paint.text(pos2(a.right() + 7.0, y), Align2::LEFT_CENTER, typed, mono(13.0), p.text);
    if (t * 2.2).fract() < 0.55 || t < 1.6 {
        paint.rect_filled(Rect::from_min_size(pos2(b.right() + 2.0, y - 7.0), vec2(6.0, 14.0)), 1, p.muted);
    }
    for (i, k) in [0.62, 0.8, 0.4].into_iter().enumerate() {
        let e = ease((t - 1.6 - i as f32 * 0.3) / 0.5);
        bar(paint, pos2(f.left() + 13.0, y + 16.0 + i as f32 * 12.0), (f.width() - 26.0) * k * e, p.line);
    }
}

fn sheet(paint: &Painter, r: Rect, p: &Pal) -> Rect {
    let f = Rect::from_center_size(r.center(), vec2((r.width() - 44.0).min(170.0), 104.0));
    paint.rect(f, 9, p.panel, Stroke::new(1.0, p.line), StrokeKind::Inside);
    f
}

const lines: [f32; 5] = [0.55, 0.8, 0.68, 0.86, 0.45];

fn line_at(f: Rect, i: usize) -> Pos2 {
    f.min + vec2(14.0, 15.0 + i as f32 * 16.5)
}

/// Read only: an eye goes over the lines, and nothing changes.
pub fn reads(paint: &Painter, r: Rect, p: &Pal, t: f32) {
    let f = sheet(paint, r, p);
    let y = (t * 0.32).fract() * 6.4 - 0.7;
    for (i, k) in lines.into_iter().enumerate() {
        let near = (1.0 - (y - i as f32).abs()).clamp(0.0, 1.0);
        bar(paint, line_at(f, i), (f.width() - 28.0) * k, mix(p.line, p.friend, soft(near)));
    }
    let at = pos2(f.right() - 4.0, line_at(f, 0).y + 3.0 + y.clamp(0.0, 4.0) * 16.5);
    paint.circle(at, 13.0, p.friend_dim, Stroke::new(1.0, p.friend.gamma_multiply(0.6)));
    paint.text(at, Align2::CENTER_CENTER, ic::EYE, reg(15.0), p.friend);
}

/// Ask me: it wants to change a line, you click yes, and only then it happens.
pub fn asks(paint: &Painter, r: Rect, p: &Pal, t: f32) {
    let f = sheet(paint, r, p);
    let t = t % 4.6;
    let yes = ease((t - 2.5) / 0.35);
    let end = 1.0 - ease((t - 4.2) / 0.4);
    for (i, k) in lines.into_iter().enumerate() {
        let c = if i == 1 { mix(mix(p.line, p.you, ease((t - 0.3) / 0.3)), p.ok, yes) } else { p.line };
        bar(paint, line_at(f, i), (f.width() - 28.0) * k, mix(p.line, c, end));
    }
    let pop = ease((t - 0.6) / 0.35) * (1.0 - ease((t - 2.8) / 0.3));
    let b = Rect::from_center_size(f.center() + vec2(12.0, 16.0 + (1.0 - pop) * 8.0), vec2(108.0, 40.0));
    let ink = |c: Color32| c.gamma_multiply(pop);
    paint.rect(b, 10, ink(p.raised), Stroke::new(1.0, ink(p.you)), StrokeKind::Inside);
    let (ok, no) = (pos2(b.left() + 31.0, b.center().y), pos2(b.right() - 31.0, b.center().y));
    let press = ease((t - 2.2) / 0.12) * (1.0 - ease((t - 2.4) / 0.2));
    for (at, pic, fill, c) in [(ok, ic::CHECK, p.main, p.ink), (no, ic::X, p.line, p.muted)] {
        let s = vec2(44.0, 24.0) * if at == ok { 1.0 - press * 0.12 } else { 1.0 };
        paint.rect_filled(Rect::from_center_size(at, s), 7, ink(fill));
        paint.text(at, Align2::CENTER_CENTER, pic, reg(14.0), ink(c));
    }
    let go = soft((t - 1.2) / 0.9);
    let at = (f.right_bottom() + vec2(4.0, 6.0)).lerp(ok + vec2(3.0, 3.0), go);
    let arrow = [(0.0, 0.0), (0.0, 15.0), (4.0, 11.5), (6.8, 17.5), (9.4, 16.3), (6.7, 10.5), (11.5, 10.5)];
    let v: Vec<Pos2> = arrow.into_iter().map(|(x, y)| at + vec2(x, y)).collect();
    let seen = soft((t - 0.8) / 0.4) * (1.0 - soft((t - 3.0) / 0.4));
    // not convex, so the inside is drawn as two pieces
    paint.add(Shape::convex_polygon(vec![v[0], v[1], v[2], v[5], v[6]], p.text.gamma_multiply(seen), Stroke::NONE));
    paint.add(Shape::convex_polygon(vec![v[2], v[3], v[4], v[5]], p.text.gamma_multiply(seen), Stroke::NONE));
}

/// Edit freely: line after line gets written without a question.
pub fn writes(paint: &Painter, r: Rect, p: &Pal, t: f32) {
    let f = sheet(paint, r, p);
    let t = t % 4.6;
    let gone = ease((t - 4.1) / 0.45);
    for (i, k) in lines.into_iter().enumerate() {
        let wide = (f.width() - 28.0) * k;
        let e = ((t - 0.3 - i as f32 * 0.62) / 0.55).clamp(0.0, 1.0);
        let at = line_at(f, i);
        bar(paint, at, wide, p.line);
        bar(paint, at, wide * e, p.ok.gamma_multiply(1.0 - gone));
        if e > 0.0 && e < 1.0 {
            let tip = at + vec2(wide * e + 9.0, 1.0);
            paint.text(tip, Align2::CENTER_CENTER, ic::PENCIL_SIMPLE, reg(16.0), p.text);
        }
    }
}

/// One dot per message, yours and theirs in turn.
fn dots(paint: &Painter, r: Rect, p: &Pal, n: usize, age: f32) {
    let cols = 16;
    let gap = ((r.width() - 28.0) / cols as f32).min(9.6);
    let rows = n.div_ceil(cols);
    let from = r.center() - vec2(cols as f32 - 1.0, rows as f32 - 1.0) * gap / 2.0;
    for i in 0..n {
        let k = ease((age - 0.25 - i as f32 / n as f32 * 1.1) / 0.3);
        let at = from + vec2((i % cols) as f32, (i / cols) as f32) * gap;
        paint.circle_filled(at, gap * 0.31 * k, if i % 2 == 0 { p.you } else { p.friend });
    }
}

/// Messages that go round and round.
fn forever(paint: &Painter, r: Rect, p: &Pal, t: f32) {
    let n = 44;
    for i in 0..n {
        let w = (i as f32 / n as f32 + t * 0.035) * std::f32::consts::TAU;
        let d = 1.0 + w.sin().powi(2);
        let at = r.center() + vec2(w.cos(), w.sin() * w.cos() * 1.15) * 76.0 / d;
        let k = ease((t - 0.25 - i as f32 / n as f32 * 1.1) / 0.3);
        paint.circle_filled(at, 3.0 * k, if i % 2 == 0 { p.you } else { p.friend });
    }
}

fn pc(paint: &Painter, at: Pos2, p: &Pal, mine: bool) {
    let (dim, ink) = if mine { (p.you_dim, p.you) } else { (p.friend_dim, p.friend) };
    paint.rect_filled(Rect::from_center_size(at, vec2(44.0, 44.0)), 13, dim);
    paint.text(at, Align2::CENTER_CENTER, ic::DESKTOP, reg(23.0), ink);
}

fn describes(paint: &Painter, r: Rect, p: &Pal, t: f32) {
    let b = Rect::from_center_size(r.center(), vec2((r.width() - 36.0).min(190.0), 66.0));
    paint.rect(b, 12, p.panel, Stroke::new(1.0, p.line), StrokeKind::Inside);
    let all = "Add a dark mode";
    let n = ((t % 4.6) * 9.0) as usize;
    let s: String = all.chars().take(n).collect();
    let e = paint.text(b.min + vec2(12.0, 19.0), Align2::LEFT_CENTER, s, FontId::proportional(13.0), p.text);
    paint.rect_filled(Rect::from_min_size(pos2(e.right() + 2.0, b.top() + 12.0), vec2(1.5, 14.0)), 0, p.text);
    let go = b.max - vec2(17.0, 17.0);
    paint.circle_filled(go, 10.0, mix(p.raised, p.main, ease((n as f32 - all.len() as f32) / 3.0)));
    paint.text(go, Align2::CENTER_CENTER, ic::ARROW_UP, reg(12.0), p.ink);
}

fn sends(paint: &Painter, r: Rect, p: &Pal, t: f32) {
    let (a, b) = (r.center() - vec2(68.0, 0.0), r.center() + vec2(68.0, 0.0));
    pc(paint, a, p, true);
    pc(paint, b, p, false);
    let k = soft(((t % 2.8) - 0.4) / 1.3);
    let at = a.lerp(b, k) - vec2(0.0, (k * std::f32::consts::PI).sin() * 34.0);
    let seen = soft(k * 6.0) * soft((1.0 - k) * 6.0);
    paint.rect_filled(Rect::from_center_size(at, vec2(50.0, 22.0)), 7, p.main.gamma_multiply(seen));
    paint.text(at, Align2::CENTER_CENTER, "cd2-…", mono(11.5), p.ink.gamma_multiply(seen));
}

fn works(paint: &Painter, r: Rect, p: &Pal, t: f32) {
    let (a, b) = (r.center() - vec2(68.0, 0.0), r.center() + vec2(68.0, 0.0));
    let (x1, x2, y) = (a.x + 28.0, b.x - 28.0, a.y);
    for i in 0..16 {
        let at = |k: i32| x1 + (x2 - x1) * k as f32 / 16.0;
        let c = mix(p.you, p.friend, i as f32 / 16.0).gamma_multiply(0.6);
        paint.line_segment([pos2(at(i), y), pos2(at(i + 1), y)], Stroke::new(2.0, c));
    }
    pc(paint, a, p, true);
    pc(paint, b, p, false);
    let t = t % 5.0;
    let k = if (t / 0.8) as i32 % 2 == 0 { soft((t / 0.8).fract()) } else { 1.0 - soft((t / 0.8).fract()) };
    let done = ease((t - 3.2) / 0.4) * (1.0 - ease((t - 4.7) / 0.3));
    let c = if (t / 0.8) as i32 % 2 == 0 { p.you } else { p.friend };
    paint.rect_filled(Rect::from_center_size(pos2(x1 + (x2 - x1) * k, y), vec2(18.0, 8.0)), 4, c.gamma_multiply(1.0 - done));
    let m = pos2((x1 + x2) / 2.0, y);
    paint.circle_filled(m, 17.0 * done, p.ok);
    paint.text(m, Align2::CENTER_CENTER, ic::CHECK, reg(18.0), p.bg.gamma_multiply(done));
}

impl App {
    pub fn setup_page(&mut self, ui: &mut Ui, p: &Pal, now: f64, seen: f32) {
        let Some(i) = &self.intro else { return };
        let (step, age, dir) = (i.step, i.step_t, i.dir);
        let r = ui.max_rect();
        let top = match step {
            0 => r.center().y + 14.0,
            last => r.top() + 150.0 + lower(r) * 0.7,
            _ => r.top() + 104.0 + lower(r),
        };
        let wide = (r.width() - 64.0).min(820.0);
        let k = ease(age / 0.45);
        let left = r.center().x - wide / 2.0 + (1.0 - land(age / 0.6)) * 60.0 * dir;
        let at = Rect::from_min_max(pos2(left, top), pos2(left + wide, r.bottom() - 74.0));
        // a frozen moment that shows the point, when motion is off
        let t = if self.cfg.still { 1.9 } else { now as f32 };
        let mut to = None;
        // every step gets its own ids, so nothing animates over from the one before
        let mut page = ui.new_child(UiBuilder::new().max_rect(at).id_salt(("setup", step)));
        page.set_opacity(seen * k);
        page.spacing_mut().item_spacing = vec2(8.0, 8.0);
        match step {
            0 => {
                page.vertical_centered(|ui| {
                    say(ui, "Two people, two PCs, one project.", med(18.0), p.text);
                    say(ui, "Your coding agent and your friend's work on it together.", reg(15.0), p.muted);
                    ui.add_space(22.0);
                    if big_btn(ui, p, "Get started") {
                        to = Some(1);
                    }
                    ui.add_space(4.0);
                    if btn(ui, p, Look::Quiet, "", "Skip the setup").clicked() {
                        to = Some(last + 1);
                    }
                });
            }
            1 => self.step_look(&mut page, p, age),
            2 => self.step_agent(&mut page, p, age, t),
            3 => self.step_access(&mut page, p, age, t),
            4 => self.step_limit(&mut page, p, age),
            _ => {
                head(&mut page, p, "You're all set", "This is how a session goes.");
                let w = ((wide - 28.0) / 3.0).min(256.0);
                row(&mut page, 3, w, |ui, n| {
                    let (name, hint) = [
                        ("1. Say what you want", "Something to build, change or fix"),
                        ("2. Send the invite", "Your friend pastes it in their CoDebug"),
                        ("3. Watch them work", "You approve, chat or pause at any time"),
                    ][n];
                    let c = Card { name, hint, on: None, wide: w, age: age - n as f32 * 0.12 };
                    show(ui, p, c, |paint, r| [describes, sends, works][n](paint, r, p, t));
                });
                page.add_space(12.0);
                self.reach(&mut page, p);
            }
        }
        if step > 0 {
            let foot = Rect::from_center_size(pos2(r.center().x, r.bottom() - 42.0), vec2(wide, 44.0));
            to = self.setup_foot(ui, p, foot, step, seen).or(to);
        }
        let free = self.consent.is_none() && self.task.is_none();
        if free && seen > 0.9 && ui.input(|i| i.key_pressed(Key::Enter)) {
            to = to.or(Some(step + 1));
        }
        if let (Some(n), Some(i)) = (to, &mut self.intro) {
            if n > last {
                self.cfg.ready = true;
                i.leave();
            } else {
                i.go(n);
            }
        }
    }

    fn setup_foot(&mut self, ui: &mut Ui, p: &Pal, r: Rect, step: usize, seen: f32) -> Option<usize> {
        let mut to = None;
        let layout = egui::Layout::left_to_right(egui::Align::Center);
        let mut foot = ui.new_child(UiBuilder::new().max_rect(r).layout(layout).id_salt("setup-foot"));
        foot.set_opacity(seen);
        if step > 1 && btn(&mut foot, p, Look::Quiet, ic::ARROW_LEFT, "Back").clicked() {
            to = Some(step - 1);
        }
        let mut x = r.center().x - 42.0;
        for i in 1..=last {
            let on = hop(foot.ctx(), egui::Id::unique(("setup-dot", i)), (i == step) as u8 as f32, 0.32, p.still);
            let w = 7.0 + 15.0 * on;
            let c = mix(if i < step { p.muted } else { p.faint.gamma_multiply(0.6) }, p.main, on);
            foot.painter().rect_filled(Rect::from_min_size(pos2(x, r.center().y - 3.5), vec2(w, 7.0)), 4, c);
            x += w + 8.0;
        }
        foot.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if big_btn(ui, p, if step == last { "Open CoDebug" } else { "Continue" }) {
                to = Some(step + 1);
            }
        });
        to
    }

    fn step_look(&mut self, ui: &mut Ui, p: &Pal, age: f32) {
        head(ui, p, "Make it yours", "Pick a look, and the name your friend sees.");
        row(ui, 1, 300.0, |ui, _| {
            field(ui, p, "setup-name", &mut self.cfg.name, "Your name", 300.0);
        });
        ui.add_space(10.0);
        row(ui, 2, 290.0, |ui, n| {
            let (name, hint, q) = [("Dark", "Easy on the eyes at night", night), ("Light", "Clear in a bright room", day)][n];
            let c = Card { name, hint, on: Some(self.cfg.light == (n == 1)), wide: 290.0, age: age - n as f32 * 0.09 };
            if show(ui, p, c, |paint, r| tiny_app(paint, r, &q)) {
                self.cfg.light = n == 1;
            }
        });
    }

    fn step_agent(&mut self, ui: &mut Ui, p: &Pal, age: f32, t: f32) {
        head(
            ui,
            p,
            "Which agent do you use?",
            "Your friend can use a different one. If you have none, go on, a friend's agent can still help you.",
        );
        let w = ((ui.available_width() - 28.0) / 3.0).min(256.0);
        row(ui, 3, w, |ui, n| {
            let k = kinds[n];
            let word = status_word(&self.agent_status(k));
            let c = Card { name: k.name(), hint: word, on: Some(self.cfg.kind == k), wide: w, age: age - n as f32 * 0.09 };
            if show(ui, p, c, |paint, r| terminal(paint, r, p, ["claude", "codex", "agy"][n], t + n as f32 * 1.3)) {
                self.cfg.kind = k;
            }
        });
        ui.add_space(6.0);
        self.agent_help(ui, p);
    }

    fn step_access(&mut self, ui: &mut Ui, p: &Pal, age: f32, t: f32) {
        head(ui, p, "How much may it do by itself?", "This is about your own PC. Your friend picks for theirs.");
        let w = ((ui.available_width() - 28.0) / 3.0).min(256.0);
        row(ui, 3, w, |ui, n| {
            let (a, name, hint): (Access, _, _) = access[n];
            let c = Card { name, hint, on: Some(self.cfg.access == a), wide: w, age: age - n as f32 * 0.09 };
            if show(ui, p, c, |paint, r| [reads, asks, writes][n](paint, r, p, t)) {
                self.cfg.access = a;
            }
        });
    }

    fn step_limit(&mut self, ui: &mut Ui, p: &Pal, age: f32) {
        head(
            ui,
            p,
            "When should they check with you?",
            "Every dot is a message. After the last one they stop, and you decide if they go on.",
        );
        let after = format!("After {} messages", self.cfg.cap);
        row(ui, 2, 240.0, |ui, n| {
            let endless = n == 1;
            let (name, hint) = match endless {
                true => ("Unlimited", "Until they are done or need you. Uses more of your plan"),
                false => (after.as_str(), "They stop, and you decide if they go on"),
            };
            let c = Card { name, hint, on: Some(self.cfg.endless == endless), wide: 240.0, age: age - n as f32 * 0.09 };
            let t = if self.cfg.still { 9.0 } else { age };
            let hit = show(ui, p, c, |paint, r| match endless {
                true => forever(paint, r, p, t),
                false => dots(paint, r, p, self.cfg.cap.min(160) as usize, t),
            });
            if hit {
                self.cfg.endless = endless;
            }
        });
        ui.add_space(14.0);
        row(ui, 1, 330.0, |ui, _| {
            ui.spacing_mut().item_spacing.x = 12.0;
            ui.set_min_height(38.0);
            if self.cfg.endless {
                say(ui, "You can stop them at any time.", reg(14.0), p.muted);
            } else {
                number(ui, p, "Messages", &mut self.cfg.cap, 84.0);
                say(ui, "messages, type any number", reg(14.0), p.muted);
            }
        });
        ui.add_space(6.0);
        row(ui, 1, 330.0, |ui, _| {
            ui.spacing_mut().item_spacing.x = 12.0;
            switch(ui, p, "Send a notification", &mut self.cfg.need);
            say(ui, "Send a notification when they need you", reg(14.0), p.text);
        });
    }
}
