//! The handful of widgets everything is built from.

use eframe::egui::{
    self, Align2, Color32, CursorIcon, Frame, Label, Pos2, Rect, Response, RichText, Sense, Shape, Stroke, StrokeKind, TextEdit,
    Ui, WidgetInfo, accesskit::Role, pos2, vec2,
};
use egui_phosphor::regular as ic;

use super::text;
use super::theme::{Pal, bold, med, mono, reg};
use crate::core::{Item, Sort};

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    a.lerp_to_gamma(b, t.clamp(0.0, 1.0))
}

pub fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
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
        Look::Main => (p.you, mix(p.you, p.text, 0.18), Color32::TRANSPARENT, p.ink),
        Look::Plain => (p.raised, p.line, p.line, p.text),
        Look::Quiet => (Color32::TRANSPARENT, p.raised, Color32::TRANSPARENT, p.muted),
        Look::Bad => (Color32::TRANSPARENT, p.bad_dim, p.line, p.bad),
    };
    let fade = if on { 1.0 } else { 0.4 };
    let ink = ink.gamma_multiply(fade);
    let paint = ui.painter();
    let word = paint.layout_no_wrap(label.to_owned(), med(14.0), ink);
    let pic = (!icon.is_empty()).then(|| paint.layout_no_wrap(icon.to_owned(), reg(17.0), ink));
    let gap = if pic.is_some() && !label.is_empty() { 8.0 } else { 0.0 };
    let pic_w = pic.as_ref().map_or(0.0, |g| g.size().x);
    let pad = if label.is_empty() { 10.0 } else { 14.0 };
    let size = vec2(word.size().x + pic_w + gap + pad * 2.0, 38.0);
    let (r, res) = ui.allocate_exact_size(size, if on { Sense::click() } else { Sense::hover() });
    let name = if label.is_empty() { icon } else { label };
    res.widget_info(|| WidgetInfo::labeled(Role::Button, on, name));
    let hot = ui.ctx().animate_bool_with_time(res.id, on && res.hovered(), 0.12);
    let down = ui.ctx().animate_bool_with_time(res.id.with("down"), res.is_pointer_button_down_on(), 0.07);
    let r2 = r.shrink(down * 1.5);
    let paint = ui.painter();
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
    say(ui, s, bold(26.0), p.text);
}

pub fn card<R>(ui: &mut Ui, p: &Pal, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new()
        .fill(p.panel)
        .corner_radius(12)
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
        .corner_radius(8)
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
            ui.add(edit(TextEdit::singleline(s), p, hint).id(id).desired_width(f32::INFINITY))
        })
    })
    .inner
}

pub fn edit<'a>(e: TextEdit<'a>, p: &Pal, hint: &str) -> TextEdit<'a> {
    e.frame(Frame::NONE).font(reg(14.0)).text_color(p.text).hint_text(RichText::new(hint).color(p.faint))
}

/// A row of choices with a highlight that slides to the picked one.
pub fn seg(ui: &mut Ui, p: &Pal, id: &str, names: &[&str], at: usize) -> Option<usize> {
    let id = egui::Id::unique(id);
    let words: Vec<_> =
        names.iter().map(|n| ui.painter().layout_no_wrap((*n).to_owned(), med(13.0), Color32::PLACEHOLDER)).collect();
    let wide: f32 = words.iter().map(|g| g.size().x + 24.0).sum();
    let (r, _) = ui.allocate_exact_size(vec2(wide + 6.0, 36.0), Sense::hover());
    ui.painter().rect(r, 9, p.bg, Stroke::new(1.0, p.line), StrokeKind::Inside);
    let mut spots = vec![];
    let mut x = r.left() + 3.0;
    for g in &words {
        let w = g.size().x + 24.0;
        spots.push(Rect::from_min_size(pos2(x, r.top() + 3.0), vec2(w, 30.0)));
        x += w;
    }
    let to = spots[at.min(spots.len() - 1)];
    let l = ui.ctx().animate_value_with_time(id.with("l"), to.left() - r.left(), 0.14);
    let w = ui.ctx().animate_value_with_time(id.with("w"), to.width(), 0.14);
    ui.painter().rect_filled(Rect::from_min_size(pos2(r.left() + l, to.top()), vec2(w, 30.0)), 7, p.raised);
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
    let t = ui.ctx().animate_bool_with_time(res.id, *on, 0.14);
    ui.painter().rect_filled(r, 12, mix(p.line, p.you, t));
    if res.has_focus() {
        ui.painter().rect_stroke(r.expand(2.0), 14, Stroke::new(2.0, p.friend), StrokeKind::Outside);
    }
    let x = egui::lerp(r.left() + 12.0..=r.right() - 12.0, t);
    ui.painter().circle_filled(pos2(x, r.center().y), 8.0, mix(p.text, p.ink, t));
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
        ui.ctx().request_repaint();
    }
}

/// One thing in the timeline. `t` runs from 0 to 1 while it slides in from its side.
pub fn item(ui: &mut Ui, p: &Pal, n: usize, i: &Item, t: f32, still: bool) {
    let slide = (1.0 - t) * 26.0;
    ui.push_id(n, |ui| {
        ui.set_opacity(t);
        match i.sort {
            Sort::Note => {
                ui.vertical_centered(|ui| say(ui, &i.text, reg(13.0), p.faint));
            }
            Sort::Step => {
                ui.horizontal(|ui| {
                    ui.add_space(4.0 - slide / 2.0);
                    let (r, _) = ui.allocate_exact_size(vec2(18.0, 20.0), Sense::hover());
                    match i.ok {
                        None => spinner(ui, r.center(), 6.0, p.you, still),
                        Some(ok) => {
                            let (pic, c) = if ok { (ic::CHECK, p.ok) } else { (ic::X, p.bad) };
                            ui.painter().text(r.center(), Align2::CENTER_CENTER, pic, reg(14.0), c);
                        }
                    }
                    ui.label(RichText::new(&i.name).font(reg(13.0)).color(p.muted));
                    let detail = i.text.lines().next().unwrap_or_default();
                    ui.add(Label::new(RichText::new(detail).font(mono(12.0)).color(p.faint)).truncate()).on_hover_text(&i.text);
                });
            }
            Sort::Agent | Sort::Human => bubble(ui, p, i, slide),
        }
    });
}

fn bubble(ui: &mut Ui, p: &Pal, i: &Item, slide: f32) {
    let (fill, ink) = if i.mine { (p.you_dim, p.you) } else { (p.friend_dim, p.friend) };
    let all = ui.available_width();
    let human = i.sort == Sort::Human;
    let edge = if human { 2.0 } else { 0.0 };
    let w = text::width(&i.text, (all * 0.74).min(660.0)) + edge;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(if i.mine { -slide } else { (all - w).max(0.0) + slide });
        // people get an outline, agents a filled bubble
        let f = Frame::new()
            .fill(if human { Color32::TRANSPARENT } else { fill })
            .stroke(if human { Stroke::new(1.0, ink.gamma_multiply(0.6)) } else { Stroke::NONE })
            .corner_radius(12)
            .inner_margin(egui::Margin::symmetric(14, 11));
        let res = f.show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width(w - 28.0 - edge);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let pic = if human { ic::USER } else { ic::ROBOT };
                    ui.label(RichText::new(pic).font(reg(14.0)).color(ink));
                    ui.label(RichText::new(&i.name).font(med(12.5)).color(ink));
                });
                text::body(ui, p, &i.text);
            });
        });
        let r = res.response.rect;
        // copy shows up on hover so it does not clutter every bubble
        if !i.text.is_empty() && ui.rect_contains_pointer(r) {
            let spot = Rect::from_min_size(pos2(r.right() - 34.0, r.top() + 6.0), vec2(28.0, 26.0));
            let c = ui.interact(spot, ui.scope_id().with("copy"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            ui.painter().rect_filled(spot, 6, if c.hovered() { p.line } else { p.raised });
            ui.painter().text(spot.center(), Align2::CENTER_CENTER, ic::COPY, reg(15.0), p.text);
            if c.on_hover_text("Copy").clicked() {
                ui.ctx().copy_text(i.text.clone());
            }
        }
    });
}
