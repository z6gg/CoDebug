//! The handful of widgets everything is built from.

use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{
    self, Align2, Color32, CursorIcon, FontId, Frame, Label, Painter, Popup, Pos2, Rect, Response, RichText, Sense, Shape,
    Stroke, StrokeKind, TextEdit, Ui, WidgetInfo, accesskit::Role, pos2, vec2,
};
use egui_phosphor::regular as ic;

use super::glow::{Glow, wheel};
use super::ink;
use super::motion::{down as below, flow, grow, hop, moved, remember, stretch, ticks};
use super::text;
use super::theme::{Pal, bold, med, mono, reg};
use crate::core::{Item, Sort};

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    a.lerp_to_gamma(b, t.clamp(0.0, 1.0))
}

pub fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

/// How far the menu of a button is open.
pub fn dropped(ui: &Ui, button: &Response) -> f32 {
    flow(ui, button.id.with("drop"), Popup::is_id_open(ui.ctx(), Popup::default_response_id(button)), 0.18)
}

/// A menu that slides out from under its button.
pub fn menu(ui: &Ui, button: &Response, add: impl FnOnce(&mut Ui)) {
    let t = dropped(ui, button);
    if let Some(r) = Popup::menu(button).gap(8.0 * t - 2.0).show(add) {
        remember(ui.ctx(), button.id.with("menu"), r.response.layer_id);
    }
}

/// A menu for the right mouse button.
pub fn context(on: &Response, add: impl FnOnce(&mut Ui)) {
    if let Some(r) = Popup::context_menu(on).show(add) {
        remember(&on.ctx, on.id.with("context"), r.response.layer_id);
    }
}

/// One thing to do in such a menu.
pub fn entry(ui: &mut Ui, p: &Pal, icon: &str, name: &str, ink: Color32) -> bool {
    let (r, res) = ui.allocate_exact_size(vec2(216.0, 32.0), Sense::click());
    res.widget_info(|| WidgetInfo::labeled(Role::MenuItem, true, name));
    let hot = flow(ui, res.id, res.hovered() || res.has_focus(), 0.14);
    ui.painter().rect_filled(r, 8, p.raised.gamma_multiply(hot));
    ui.painter().text(pos2(r.left() + 11.0, r.center().y), Align2::LEFT_CENTER, icon, reg(16.0), mix(p.muted, ink, hot));
    ui.painter().text(pos2(r.left() + 38.0, r.center().y), Align2::LEFT_CENTER, name, reg(13.5), ink);
    res.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// A thin line between two groups of a menu.
pub fn rule(ui: &mut Ui, p: &Pal) {
    // as wide as what is above it
    let (r, _) = ui.allocate_exact_size(vec2(ui.min_rect().width().max(216.0), 9.0), Sense::hover());
    ui.painter().rect_filled(Rect::from_center_size(r.center(), vec2(r.width() - 12.0, 1.0)), 0, p.line);
}

#[derive(Clone, Copy, PartialEq)]
pub enum Look {
    Main,
    Plain,
    Quiet,
    Bad,
}

pub fn btn(ui: &mut Ui, p: &Pal, look: Look, icon: &str, label: &str) -> Response {
    btn_on(ui, p, look, icon, label, true)
}

pub fn btn_on(ui: &mut Ui, p: &Pal, look: Look, icon: &str, label: &str, on: bool) -> Response {
    let (fill, hot_fill, line, ink) = match look {
        Look::Main => (p.main, mix(p.main, p.bg, 0.06), Color32::TRANSPARENT, p.ink),
        Look::Plain => (p.raised, p.line, p.line, p.text),
        Look::Quiet => (Color32::TRANSPARENT, p.raised, Color32::TRANSPARENT, p.muted),
        Look::Bad => (Color32::TRANSPARENT, p.bad_dim, p.line, p.bad),
    };
    let paint = ui.painter();
    let word = paint.layout_no_wrap(label.to_owned(), med(13.5), Color32::PLACEHOLDER);
    let pic = (!icon.is_empty()).then(|| paint.layout_no_wrap(icon.to_owned(), reg(16.0), Color32::PLACEHOLDER));
    let gap = if pic.is_some() && !label.is_empty() { 7.0 } else { 0.0 };
    let pic_w = pic.as_ref().map_or(0.0, |g| g.size().x);
    let pad = if label.is_empty() { 10.0 } else { 14.0 };
    let size = vec2(word.size().x + pic_w + gap + pad * 2.0, 34.0);
    let (r, res) = ui.allocate_exact_size(size, if on { Sense::click() } else { Sense::hover() });
    let name = if label.is_empty() { icon } else { label };
    res.widget_info(|| WidgetInfo::labeled(Role::Button, on, name));
    let hot = flow(ui, res.id, on && res.hovered(), 0.18);
    let down = flow(ui, res.id.with("down"), res.is_pointer_button_down_on(), 0.1);
    let fade = 0.4 + 0.6 * flow(ui, res.id.with("on"), on, 0.25);
    let ink = ink.gamma_multiply(fade);
    let r2 = r.shrink2(vec2(2.0, 1.2) * down);
    let paint = ui.painter();
    if look == Look::Main {
        let color = p.main.gamma_multiply(0.22 * hot * (1.0 - down));
        paint.add(egui::Shadow { offset: [0, 2], blur: 16, spread: 0, color }.as_shape(r2, 8));
    }
    paint.rect(r2, 8, mix(fill, hot_fill, hot).gamma_multiply(fade), Stroke::new(1.0, line), StrokeKind::Inside);
    if res.has_focus() {
        paint.rect_stroke(r2.expand(2.0), 10, Stroke::new(2.0, p.friend), StrokeKind::Outside);
    }
    let mut x = r.left() + pad;
    if let Some(g) = pic {
        paint.galley(pos2(x, r.center().y - g.size().y / 2.0), g, ink);
        x += pic_w + gap;
    }
    paint.galley(pos2(x, r.center().y - word.size().y / 2.0), word, ink);
    if on { res.on_hover_cursor(CursorIcon::PointingHand) } else { res }
}

pub fn say(ui: &mut Ui, s: &str, font: egui::FontId, color: Color32) -> Response {
    ui.add(Label::new(RichText::new(s).font(font).color(color)).wrap())
}

pub fn title(ui: &mut Ui, p: &Pal, s: &str) {
    say(ui, s, bold(24.0), p.text);
}

pub fn card<R>(ui: &mut Ui, p: &Pal, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new()
        .fill(p.panel)
        .stroke(Stroke::new(1.0, p.line))
        .corner_radius(14)
        .inner_margin(20)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

pub fn boxed<R>(ui: &mut Ui, p: &Pal, id: egui::Id, add: impl FnOnce(&mut Ui) -> R) -> R {
    let on = ui.ctx().animate_bool_with_time(id.with("glow"), ui.memory(|m| m.has_focus(id)), 0.12);
    Frame::new()
        .fill(p.bg)
        .stroke(Stroke::new(1.0, mix(p.line, p.muted, on)))
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(12, 9))
        .show(ui, |ui| add(ui))
        .inner
}

pub fn field(ui: &mut Ui, p: &Pal, id: &str, s: &mut String, hint: &str, w: f32) -> Response {
    let id = egui::Id::unique(id);
    // its own layout, or the box stretches to the height of the row it sits in
    ui.allocate_ui_with_layout(vec2(w, 38.0), egui::Layout::top_down(egui::Align::LEFT), |ui| {
        boxed(ui, p, id, |ui| {
            ui.set_width(w - 26.0);
            ink::show(ui, p, edit(TextEdit::singleline(s), p, hint).id(id).desired_width(f32::INFINITY)).response.response
        })
    })
    .inner
}

/// A box for a whole number. What is typed counts at once, and nonsense is gone when you leave it.
pub fn number(ui: &mut Ui, p: &Pal, name: &str, n: &mut u32, w: f32) {
    let id = egui::Id::unique(name);
    let typing = ui.memory(|m| m.has_focus(id));
    let mut s = ui.data(|d| d.get_temp::<String>(id)).filter(|_| typing).unwrap_or_else(|| n.to_string());
    let res = field(ui, p, name, &mut s, "", w);
    ui.ctx().accesskit_node_builder(id, |b| b.set_label(name));
    s.retain(|c| c.is_ascii_digit());
    s.truncate(4);
    if res.changed()
        && let Some(v) = s.parse().ok().filter(|v| *v > 0)
    {
        *n = v;
    }
    ui.data_mut(|d| d.insert_temp(id, s));
}

/// A square button that stays on.
pub fn toggle(ui: &mut Ui, p: &Pal, icon: &str, name: &str, on: &mut bool) {
    let (r, res) = ui.allocate_exact_size(vec2(44.0, 38.0), Sense::click());
    if res.clicked() {
        *on = !*on;
    }
    res.widget_info(|| WidgetInfo::selected(Role::Switch, true, *on, name));
    let t = hop(ui.ctx(), res.id, *on as u8 as f32, 0.26, p.still);
    let hot = flow(ui, res.id.with("hot"), res.hovered() || res.has_focus(), 0.18);
    let fill = mix(mix(p.bg, p.raised, hot), p.main, t);
    ui.painter().rect(r, 10, fill, Stroke::new(1.0, mix(p.line, p.main, t)), StrokeKind::Inside);
    ui.painter().text(r.center(), Align2::CENTER_CENTER, icon, reg(20.0), mix(p.muted, p.ink, t));
    res.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(name);
}

pub fn edit<'a>(e: TextEdit<'a>, p: &Pal, hint: &str) -> TextEdit<'a> {
    e.frame(Frame::NONE).font(reg(14.0)).text_color(p.text).hint_text(RichText::new(hint).color(p.faint))
}

/// A row of choices with a highlight that slides to the picked one.
pub fn seg(ui: &mut Ui, p: &Pal, id: &str, names: &[&str], at: usize) -> Option<usize> {
    seg_in(ui, p, id, names, at, 0.0)
}

/// The same, at least `least` wide with the room shared equally.
pub fn seg_in(ui: &mut Ui, p: &Pal, id: &str, names: &[&str], at: usize, least: f32) -> Option<usize> {
    let id = egui::Id::unique(id);
    let words: Vec<_> =
        names.iter().map(|n| ui.painter().layout_no_wrap((*n).to_owned(), med(13.0), Color32::PLACEHOLDER)).collect();
    let need: f32 = words.iter().map(|g| g.size().x + 24.0).sum();
    let wide = need.max(least - 6.0);
    let (r, _) = ui.allocate_exact_size(vec2(wide + 6.0, 36.0), Sense::hover());
    ui.painter().rect(r, 9, p.bg, Stroke::new(1.0, p.line), StrokeKind::Inside);
    let mut spots = vec![];
    let mut x = r.left() + 3.0;
    for g in &words {
        let w = if wide > need { wide / words.len() as f32 } else { g.size().x + 24.0 };
        spots.push(Rect::from_min_size(pos2(x, r.top() + 3.0), vec2(w, 30.0)));
        x += w;
    }
    let to = spots[at.min(spots.len() - 1)];
    let (a, b) = stretch(ui.ctx(), id, to.left() - r.left(), to.right() - r.left(), p.still);
    ui.painter().rect_filled(Rect::from_x_y_ranges(r.left() + a..=r.left() + b, to.y_range()), 7, p.raised);
    let mut hit = None;
    for (i, (spot, g)) in spots.iter().zip(words).enumerate() {
        let res = ui.interact(*spot, id.with(i), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        res.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, i == at, names[i]));
        let ink = if i == at || res.hovered() { p.text } else { p.muted };
        if res.has_focus() {
            ui.painter().rect_stroke(*spot, 7, Stroke::new(2.0, p.friend), StrokeKind::Inside);
        }
        ui.painter().galley(spot.center() - g.size() / 2.0, g, ink);
        if res.clicked() && i != at {
            hit = Some(i);
        }
    }
    hit
}

pub fn switch(ui: &mut Ui, p: &Pal, name: &str, on: &mut bool) -> bool {
    let (r, res) = ui.allocate_exact_size(vec2(42.0, 24.0), Sense::click());
    if res.clicked() {
        *on = !*on;
    }
    res.widget_info(|| WidgetInfo::selected(Role::Switch, true, *on, name));
    let t = hop(ui.ctx(), res.id, *on as u8 as f32, 0.26, p.still);
    let push = flow(ui, res.id.with("down"), res.is_pointer_button_down_on(), 0.12);
    ui.painter().rect_filled(r, 12, mix(p.line, p.main, t));
    if res.has_focus() {
        ui.painter().rect_stroke(r.expand(2.0), 14, Stroke::new(2.0, p.friend), StrokeKind::Outside);
    }
    let x = egui::lerp(r.left() + 12.0..=r.right() - 12.0, t);
    // the knob gets wider while it is held, away from the side it rests on
    let knob = Rect::from_center_size(pos2(x + 2.5 * push * (1.0 - 2.0 * t), r.center().y), vec2(16.0 + 5.0 * push, 16.0));
    ui.painter().rect_filled(knob, 8, mix(p.text, p.ink, t));
    let hit = res.clicked();
    res.on_hover_cursor(CursorIcon::PointingHand);
    hit
}

pub fn spinner(ui: &Ui, at: Pos2, r: f32, color: Color32, still: bool) {
    let t = if still { 0.0 } else { ui.input(|i| i.time) * 4.0 };
    let pts = (0..=20).map(|i| {
        let a = t as f32 + i as f32 * 0.22;
        at + r * vec2(a.cos(), a.sin())
    });
    ui.painter().add(Shape::line(pts.collect(), Stroke::new(2.0, color)));
    if !still {
        ticks(ui.ctx(), 1.0 / 30.0);
    }
}

/// Words with a light that wanders over them, for what is going on right now.
pub fn shimmer(ui: &mut Ui, p: &Pal, s: &str, font: FontId, wide: f32) -> Response {
    let t = ui.input(|i| i.time) as f32 % 1000.0;
    let n = s.chars().count() as f32;
    let at = (t * 0.55).fract() * (n + 24.0) - 12.0;
    let mut job = LayoutJob::default();
    for (i, c) in s.chars().enumerate() {
        let k = if p.still { 0.5 } else { (-((i as f32 - at) / 4.5).powi(2)).exp() };
        let hot = mix(p.text, wheel(i as f32 * 0.02 - t * 0.1, p), 0.8 * p.free());
        job.append(c.encode_utf8(&mut [0; 4]), 0.0, egui::TextFormat::simple(font.clone(), mix(p.faint, hot, k)));
    }
    job.wrap = TextWrapping::truncate_at_width(wide);
    if !p.still {
        ticks(ui.ctx(), 1.0 / 30.0);
    }
    ui.add(Label::new(job))
}

/// A line that goes from one colour to the other. It is one piece, see-through parts that touch
/// show a bright spot at every joint.
pub fn blend(paint: &Painter, a: Pos2, b: Pos2, from: Color32, to: Color32) {
    let side = if a.x == b.x { vec2(1.0, 0.0) } else { vec2(0.0, 1.0) };
    let mut m = egui::Mesh::default();
    for (at, c) in [(a - side, from), (a + side, from), (b - side, to), (b + side, to)] {
        m.colored_vertex(at.round(), c);
    }
    m.add_triangle(0, 1, 2);
    m.add_triangle(1, 2, 3);
    paint.add(Shape::mesh(m));
}

/// Text on one line, cut with dots where it runs out of room.
pub fn cut(paint: &Painter, at: Pos2, wide: f32, s: &str, font: FontId, color: Color32) -> Rect {
    let mut job = LayoutJob::simple_singleline(text::one(s), font, color);
    job.wrap = TextWrapping::truncate_at_width(wide.max(8.0));
    let g = paint.layout_job(job);
    let r = Rect::from_min_size(pos2(at.x, at.y - g.size().y / 2.0), g.size());
    paint.galley(r.min, g, color);
    r
}

/// A small quiet button with only an icon. The name is its tooltip.
pub fn icon_btn(ui: &mut Ui, p: &Pal, icon: &str, name: &str) -> Response {
    let (r, res) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
    res.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    let hot = flow(ui, res.id, res.hovered() || res.has_focus(), 0.18);
    let down = flow(ui, res.id.with("down"), res.is_pointer_button_down_on(), 0.1);
    ui.painter().rect_filled(r.shrink(2.0 - 2.0 * hot + 2.0 * down), 9, p.raised.gamma_multiply(hot));
    ui.painter().text(r.center(), Align2::CENTER_CENTER, icon, reg(17.0), mix(p.muted, p.text, hot));
    res.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(name)
}

/// The round send button.
pub fn round(ui: &mut Ui, p: &Pal, icon: &str, name: &str, on: bool) -> Response {
    let (r, res) = ui.allocate_exact_size(vec2(34.0, 34.0), if on { Sense::click() } else { Sense::hover() });
    res.widget_info(|| WidgetInfo::labeled(Role::Button, on, name));
    let t = hop(ui.ctx(), res.id.with("on"), on as u8 as f32, 0.26, p.still);
    let hot = flow(ui, res.id, on && res.hovered(), 0.18);
    let down = flow(ui, res.id.with("down"), res.is_pointer_button_down_on(), 0.1);
    let fill = mix(p.raised, mix(p.main, p.bg, hot * 0.14), t);
    ui.painter().circle_filled(r.center(), 16.0 + t + hot * 0.6 - down * 2.0, fill);
    if res.has_focus() {
        ui.painter().circle_stroke(r.center(), 19.0, Stroke::new(2.0, p.friend));
    }
    ui.painter().text(r.center(), Align2::CENTER_CENTER, icon, reg(17.0), mix(p.faint, p.ink, t));
    res.on_hover_text(name)
}

/// Whether a chip has room for its name, with `rest` left for what follows. Without room it shows only the icon.
pub fn fits(ui: &Ui, name: &str, rest: f32) -> bool {
    ui.painter().layout_no_wrap(name.to_owned(), reg(13.0), Color32::PLACEHOLDER).size().x + 60.0 + rest < ui.available_width()
}

/// A setting that sits quietly in a composer and opens a menu.
pub fn chip(ui: &mut Ui, p: &Pal, icon: &str, label: &str, menu: bool) -> Response {
    chip_in(ui, p, icon, label, menu, None)
}

/// With `lit` every letter has a colour of its own, by its place from 0 to 1.
pub fn chip_in(ui: &mut Ui, p: &Pal, icon: &str, label: &str, menu: bool, lit: Option<&dyn Fn(f32) -> Color32>) -> Response {
    let g = match lit {
        None => ui.painter().layout_no_wrap(text::one(label), reg(13.0), Color32::PLACEHOLDER),
        Some(f) => {
            let mut job = LayoutJob::default();
            let n = label.chars().count() as f32;
            for (i, c) in label.chars().enumerate() {
                let ink = f((i as f32 + 2.0) / (n + 2.0));
                job.append(c.encode_utf8(&mut [0; 4]), 0.0, egui::TextFormat::simple(med(13.0), ink));
            }
            ui.painter().layout_job(job)
        }
    };
    let w = g.size().x + if label.is_empty() { 30.0 } else { 36.0 } + if menu { 16.0 } else { 0.0 };
    let (r, res) = ui.allocate_exact_size(vec2(w, 32.0), Sense::click());
    res.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    let open = if menu { dropped(ui, &res) } else { 0.0 };
    let hot = flow(ui, res.id, res.hovered() || res.has_focus(), 0.18).max(open);
    let down = flow(ui, res.id.with("down"), res.is_pointer_button_down_on(), 0.1);
    let ink = mix(p.muted, p.text, hot);
    let y = r.center().y;
    ui.painter().rect_filled(r.shrink(down * 1.5), 9, p.raised.gamma_multiply(hot));
    ui.painter().text(pos2(r.left() + 9.0, y), Align2::LEFT_CENTER, icon, reg(15.0), lit.map_or(ink, |f| f(0.0)));
    ui.painter().galley(pos2(r.left() + 29.0, y - g.size().y / 2.0), g, ink);
    if menu {
        let g = ui.painter().layout_no_wrap(ic::CARET_DOWN.to_owned(), reg(11.0), ink);
        let at = pos2(r.right() - 8.0 - g.size().x, y - g.size().y / 2.0);
        let turn = open * std::f32::consts::PI;
        ui.painter().add(egui::epaint::TextShape::new(at, g, ink).with_angle_and_anchor(turn, Align2::CENTER_CENTER));
    }
    res.on_hover_cursor(CursorIcon::PointingHand)
}

/// One choice in a menu, with a line under the name that explains it.
pub fn pick(ui: &mut Ui, p: &Pal, wide: f32, name: &str, hint: &str, on: bool) -> bool {
    pick_in(ui, p, wide, None, name, hint, on)
}

pub fn pick_in(ui: &mut Ui, p: &Pal, wide: f32, pic: Option<(&str, Color32)>, name: &str, hint: &str, on: bool) -> bool {
    let (r, res) = ui.allocate_exact_size(vec2(wide, 48.0), Sense::click());
    res.widget_info(|| WidgetInfo::selected(Role::MenuItemRadio, true, on, name));
    let hot = flow(ui, res.id, res.hovered() || res.has_focus(), 0.14);
    ui.painter().rect_filled(r, 9, p.raised.gamma_multiply(hot));
    let paint = ui.painter();
    let mut x = r.left() + 12.0;
    if let Some((pic, ink)) = pic {
        paint.text(pos2(x, r.center().y), Align2::LEFT_CENTER, pic, reg(18.0), ink);
        x += 31.0;
    }
    let wide = r.right() - 32.0 - x;
    cut(paint, pos2(x, r.center().y - 9.0), wide, name, med(13.5), p.text);
    cut(paint, pos2(x, r.center().y + 10.0), wide, hint, reg(12.5), p.muted);
    if on {
        paint.text(pos2(r.right() - 12.0, r.center().y), Align2::RIGHT_CENTER, ic::CHECK, reg(15.0), p.text);
    }
    res.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// A row of the sidebar.
pub fn nav(ui: &mut Ui, p: &Pal, icon: &str, name: &str, note: &str, on: bool, dot: bool) -> Response {
    let under = ui.painter().add(Shape::Noop);
    let (sel, res) = nav_row(ui, p, icon, name, note, on, dot);
    ui.painter().set(under, egui::epaint::RectShape::filled(res.rect, 9, p.raised.gamma_multiply(sel)));
    res
}

/// The same without the mark of the open page, for rows that share one which glides between them.
pub fn nav_row(ui: &mut Ui, p: &Pal, icon: &str, name: &str, note: &str, on: bool, dot: bool) -> (f32, Response) {
    let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
    res.widget_info(|| WidgetInfo::selected(Role::Tab, true, on, name));
    let sel = flow(ui, res.id.with("on"), on, 0.2);
    let hot = flow(ui, res.id, res.hovered() || res.has_focus(), 0.16);
    ui.painter().rect_filled(r, 9, p.raised.gamma_multiply(hot * 0.5 * (1.0 - sel)));
    let ink = mix(p.muted, p.text, sel.max(hot));
    let (paint, y) = (ui.painter(), r.center().y);
    let mut x = r.left() + 11.0;
    if !icon.is_empty() {
        paint.text(pos2(x, y), Align2::LEFT_CENTER, icon, reg(17.0), ink);
        x += 27.0;
    }
    let mut end = r.right() - 11.0;
    if dot {
        paint.circle_filled(pos2(end - 3.0, y), 3.5, p.you);
        end -= 14.0;
    }
    if !note.is_empty() {
        end = paint.text(pos2(end, y), Align2::RIGHT_CENTER, note, reg(12.0), p.faint).left() - 8.0;
    }
    cut(paint, pos2(x, y), end - x, name, reg(13.5), ink);
    (sel, res.on_hover_cursor(CursorIcon::PointingHand))
}

/// Everything readable sits in one centred column.
pub fn column<R>(ui: &mut Ui, wide: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let all = ui.available_width();
    let w = wide.min(all);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space((all - w) / 2.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            ui.set_width(w);
            add(ui)
        })
        .inner
    })
    .inner
}

/// The rounded box you write in, with the light around it. `rest` is how much of it is always there.
pub fn composer<R>(ui: &mut Ui, p: &Pal, id: egui::Id, rest: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let rest = rest.max(0.8 * p.free());
    let glow = Glow { bend: 18.0, rest, power: if rest > 0.0 { 1.0 } else { 0.7 } };
    glow.show(ui, p, id, |ui| {
        let res = Frame::new()
            .fill(p.panel)
            .stroke(Stroke::new(1.0, p.line))
            .corner_radius(18)
            .shadow(egui::Shadow {
                offset: [0, 6],
                blur: 22,
                spread: 0,
                color: Color32::from_black_alpha(if p.dark { 60 } else { 10 }),
            })
            .inner_margin(egui::Margin { left: 12, right: 10, top: 10, bottom: 10 })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing = vec2(4.0, 6.0);
                add(ui)
            });
        (res.inner, res.response.rect)
    })
}

/// One thing in the timeline. `t` is how much of it can be seen, `low` how far below its place it is.
pub fn item(ui: &mut Ui, p: &Pal, n: usize, i: &Item, t: f32, low: f32, still: bool) {
    ui.push_id(n, |ui| {
        moved(ui, below(low), |ui| {
            ui.multiply_opacity(t);
            match i.sort {
                Sort::Note => {
                    ui.vertical_centered(|ui| say(ui, &i.text, reg(12.5), p.faint));
                }
                Sort::Step if !i.why.is_empty() || !i.out.is_empty() => deed(ui, p, i, still),
                Sort::Step => {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 7.0;
                        mark(ui, p, i, still);
                        ui.label(RichText::new(&i.name).font(reg(13.0)).color(p.muted));
                        let detail = i.text.lines().next().unwrap_or_default();
                        ui.add(Label::new(RichText::new(detail).font(mono(12.0)).color(p.faint)).truncate())
                            .on_hover_text(&i.text);
                    });
                }
                Sort::Agent => agent(ui, p, i),
                Sort::Human => human(ui, p, i),
            }
        });
    });
}

fn mark(ui: &mut Ui, p: &Pal, i: &Item, still: bool) {
    let (r, _) = ui.allocate_exact_size(vec2(22.0, 18.0), Sense::hover());
    // the mark pops up where the spinner was
    let k = hop(ui.ctx(), ui.scope_id().with("ok"), i.ok.is_some() as u8 as f32, 0.3, still);
    match i.ok {
        None => spinner(ui, r.center(), 5.0, p.muted, still),
        Some(ok) => {
            let (pic, c) = if ok { (ic::CHECK, p.faint) } else { (ic::X, p.bad) };
            ui.painter().text(r.center(), Align2::CENTER_CENTER, pic, reg((13.0 * k).max(1.0)), c);
        }
    }
}

/// Work on the other PC: what it is for in plain words, what exactly was done, and on a click what came out.
fn deed(ui: &mut Ui, p: &Pal, i: &Item, still: bool) {
    let id = ui.scope_id().with("open");
    let mut open = ui.data(|d| d.get_temp(id)).unwrap_or(false);
    let detail = i.text.lines().next().unwrap_or_default();
    let head = if i.why.is_empty() { &i.name } else { &i.why };
    let res = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 7.0;
            mark(ui, p, i, still);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.add(Label::new(RichText::new(text::one(head)).font(reg(13.5)).color(p.text)).truncate().selectable(false));
                let line = if detail.is_empty() { i.name.clone() } else { format!("{}: {detail}", i.name) };
                ui.add(Label::new(RichText::new(text::one(&line)).font(mono(12.0)).color(p.faint)).truncate().selectable(false));
            });
        })
        .response;
    let long = !i.out.is_empty() || i.text.lines().nth(1).is_some();
    if long {
        let r = res.rect.expand2(vec2(4.0, 3.0));
        let hit = ui.interact(r, id.with("hit"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        hit.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Details of {head}")));
        let hot = flow(ui, hit.id, hit.hovered() || hit.has_focus(), 0.16);
        ui.painter().rect_filled(r, 9, p.raised.gamma_multiply(hot * 0.35));
        if hit.clicked() {
            open = !open;
            ui.data_mut(|d| d.insert_temp(id, open));
        }
    }
    // a command that is still going shows its latest lines by itself
    let busy = i.ok.is_none() && !i.out.is_empty();
    grow(ui, id.with("grow"), still, |ui| {
        if !open && !busy {
            return;
        }
        ui.horizontal(|ui| {
            ui.add_space(29.0);
            Frame::new().fill(p.panel).stroke(Stroke::new(1.0, p.line)).corner_radius(10).inner_margin(12).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let whole = match (open, i.text.lines().nth(1).is_some()) {
                    (true, true) => format!("{}\n\n{}", i.text.trim_end(), i.out),
                    (true, false) => i.out.clone(),
                    _ => {
                        let l: Vec<&str> = i.out.lines().collect();
                        l[l.len().saturating_sub(4)..].join("\n")
                    }
                };
                egui::ScrollArea::vertical().id_salt("out").max_height(240.0).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    say(ui, whole.trim(), mono(12.0), p.muted);
                });
            });
        });
    });
}

/// Our agent writes straight on the page. What comes from the other PC arrives as a card.
fn agent(ui: &mut Ui, p: &Pal, i: &Item) {
    let (dim, ink, side) = if i.mine { (p.you_dim, p.you, "Your PC") } else { (p.friend_dim, p.friend, "Friend's PC") };
    // with several in one conversation it says who it is for
    let group = !i.why.is_empty();
    let side = if group { i.why.as_str() } else { side };
    let mut f = Frame::new().inner_margin(egui::Margin::symmetric(0, 4));
    if !i.mine {
        f = f.fill(p.panel).stroke(Stroke::new(1.0, p.line)).corner_radius(14).inner_margin(egui::Margin::symmetric(16, 14));
    }
    let res = f.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
            if group && !i.mine {
                super::friends::face(ui.painter(), r.center(), 11.0, &i.id, &i.id, 1.0);
            } else {
                ui.painter().rect_filled(r, 7, dim);
                ui.painter().text(r.center(), Align2::CENTER_CENTER, ic::CODE_SIMPLE, reg(14.0), ink);
            }
            ui.label(RichText::new(&i.name).font(med(13.5)).color(p.text));
            ui.label(RichText::new(side).font(reg(12.5)).color(p.faint));
        });
        ui.add_space(2.0);
        text::body(ui, p, &i.text);
    });
    copy(ui, p, i, res.response.rect);
}

/// People get a pill: ours on the right, the friend's on the left.
fn human(ui: &mut Ui, p: &Pal, i: &Item) {
    let all = ui.available_width();
    let name = ui.painter().layout_no_wrap(i.name.clone(), med(12.5), p.friend).size().x.ceil();
    // words for an agent carry its tile and only an outline, words for a person are filled
    let tile = if i.to.is_some() { 30.0 } else { 0.0 };
    let max = all * 0.8 - 32.0 - tile;
    let mut w = text::width(ui, p, &i.text, max).max(if i.mine { 0.0 } else { name.min(max) });
    if !i.pics.is_empty() {
        w = w.max(super::pics::wide(i.pics.len(), max));
    }
    let mut f = Frame::new().corner_radius(18).inner_margin(egui::Margin::symmetric(16, 10));
    let look = i.to.as_ref().map(|(ours, _)| if *ours { (p.you_dim, p.you) } else { (p.friend_dim, p.friend) });
    f = match look {
        Some((_, ink)) => f.stroke(Stroke::new(1.0, mix(p.line, ink, 0.5))),
        None => f.fill(if i.mine { p.raised } else { p.friend_dim }),
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(if i.mine { (all - w - tile - 32.0).max(0.0) } else { 0.0 });
        let res = f.show(ui, |ui| {
            if let Some((dim, ink)) = look {
                let (r, res) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
                ui.painter().rect_filled(r, 6, dim);
                ui.painter().text(r.center(), Align2::CENTER_CENTER, ic::CODE_SIMPLE, reg(13.0), ink);
                let who = i.to.as_ref().map_or("", |t| &t.1);
                res.on_hover_text(format!("To {}", if who.is_empty() { "the agent" } else { who }));
                ui.add_space(10.0);
            }
            ui.vertical(|ui| {
                ui.set_width(w);
                ui.spacing_mut().item_spacing.y = 1.0;
                if !i.mine {
                    ui.label(RichText::new(&i.name).font(med(12.5)).color(p.friend));
                }
                if !i.text.is_empty() {
                    text::body(ui, p, &i.text);
                }
                if !i.pics.is_empty() {
                    ui.add_space(4.0);
                    super::pics::tiles(ui, p, &i.pics);
                }
            });
        });
        copy(ui, p, i, res.response.rect);
    });
}

/// Copy shows up on hover, so it does not clutter every message.
fn copy(ui: &mut Ui, p: &Pal, i: &Item, r: Rect) {
    if i.text.is_empty() || !ui.rect_contains_pointer(r) {
        return;
    }
    let spot = Rect::from_min_size(pos2(r.right() - 36.0, r.top() + 6.0), vec2(28.0, 26.0));
    let c = ui.interact(spot, ui.scope_id().with("copy"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    ui.painter().rect_filled(spot, 8, if c.hovered() { p.line } else { p.raised });
    ui.painter().text(spot.center(), Align2::CENTER_CENTER, ic::COPY, reg(15.0), p.text);
    if c.on_hover_text("Copy").clicked() {
        ui.ctx().copy_text(i.text.clone());
    }
}
