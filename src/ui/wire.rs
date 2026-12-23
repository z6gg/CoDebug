//! The strip on top: both PCs and the live line between them.

use eframe::egui::{Align2, Color32, Id, Painter, Pos2, Rect, Sense, Stroke, Ui, UiBuilder, pos2, vec2};
use egui_phosphor::regular as ic;

use super::motion::{hop, leap, swap, ticks};
use super::parts::{blend, cut, mix, spinner};
use super::theme::{Pal, bold, med, reg};
use crate::core::{Mood, Peer, Phase, Role, State};

pub const flight: f64 = 1.7;

/// A message on its way: it grows out of one end, trails a tail while it is fast, and sinks into the other.
fn travel(paint: &Painter, a: Pos2, b: Pos2, t: f32, c: Color32) {
    let ride = |t: f32| leap(t * 0.8 + 0.1);
    let (head, tail) = (a.lerp(b, ride(t)), a.lerp(b, ride((t - 0.14).max(0.0))));
    let on = leap(t / 0.25) * leap((1.0 - t) / 0.25);
    let long = 8.0 + (head - tail).length() * 0.3;
    let pill = |wide: f32, more: f32, c: Color32| {
        let s = vec2(wide, long + more) * (0.4 + 0.6 * on);
        let s = if a.x == b.x { s } else { s.yx() };
        paint.rect_filled(Rect::from_center_size(head, s), 9, c.gamma_multiply(on));
    };
    blend(paint, tail, head, c.gamma_multiply(0.0), c.gamma_multiply(on));
    pill(15.0, 9.0, c.gamma_multiply(0.2));
    pill(6.0, 0.0, c);
}

pub fn mood_text(agent: &str, m: Mood, note: &str) -> String {
    match m {
        Mood::Idle => format!("{agent} is waiting"),
        Mood::Working if !note.is_empty() => format!("{agent}: {}", note.to_lowercase()),
        Mood::Working => format!("{agent} is working"),
        Mood::Asking => format!("{agent} asks for approval"),
        Mood::Paused => format!("{agent} is paused"),
        Mood::Limit => "Message limit reached".into(),
        Mood::NeedsYou => format!("{agent} has a question"),
        Mood::Solved => "Done".into(),
        Mood::Failed => format!("{agent} hit a problem"),
    }
}

/// What goes on at our end while we are connected.
fn ours(st: &State) -> String {
    if st.role != Role::Guest {
        return mood_text(&st.agent, st.mood, "");
    }
    match st.mood {
        Mood::Asking => "Waiting for your answer".into(),
        Mood::Paused => "You paused it".into(),
        _ => format!("{} works here", st.peer().map_or("The agent", |q| &q.agent)),
    }
}

/// And at the end of one of the others.
fn theirs(st: &State, q: &Peer) -> String {
    match (st.role, q.mood) {
        (Role::Lead, Mood::Asking) => format!("Asking {}", q.name),
        (Role::Lead, Mood::Paused) => format!("{} paused it", q.name),
        (Role::Lead, _) => "Your agent works here".into(),
        // someone else who gets help from the same agent
        _ if q.agent.is_empty() => "Is here too".into(),
        _ => mood_text(&q.agent, q.mood, &q.note),
    }
}

pub fn show(ui: &mut Ui, p: &Pal, st: &State, ready: &str, pulses: &[(f64, bool)], still: bool) {
    let r = ui.max_rect();
    let (now, y) = (ui.input(|i| i.time), r.center().y);
    let live = st.phase == Phase::Live;
    let paint = ui.painter().clone();

    let mine = if live { ours(st) } else { ready.into() };
    let (name, theirs) = match (st.peer(), &st.phase) {
        (Some(q), Phase::Live) if st.up => (format!("{}'s PC", q.name), theirs(st, q)),
        (Some(q), Phase::Live) => (format!("{}'s PC", q.name), if st.back { "Not here yet" } else { "Offline" }.into()),
        (Some(q), _) => (format!("{}'s PC", q.name), "Session ended".into()),
        (_, Phase::Opening | Phase::Inviting { .. }) => ("Friend's PC".into(), "Not here yet".into()),
        (_, Phase::Joining) => ("Friend's PC".into(), "Connecting".into()),
        (_, Phase::Knocking) => ("Friend's PC".into(), "They have to let you in".into()),
        _ => ("Friend's PC".into(), "Nobody yet".into()),
    };

    let tile = |x: f32, dim: Color32, ink: Color32| {
        let t = Rect::from_center_size(pos2(x, y), vec2(46.0, 46.0));
        paint.rect_filled(t, 11, dim);
        paint.text(t.center(), Align2::CENTER_CENTER, ic::DESKTOP, reg(23.0), ink);
        t
    };
    let a = tile(r.left() + 23.0, p.you_dim, p.you);
    let b = tile(r.right() - 23.0, p.friend_dim, p.friend);
    let l1 = paint.text(pos2(a.right() + 12.0, y - 10.0), Align2::LEFT_CENTER, "Your PC", bold(15.0), p.text);
    let l2 = paint.text(pos2(a.right() + 12.0, y + 10.0), Align2::LEFT_CENTER, &mine, reg(13.0), p.muted);
    let r1 = paint.text(pos2(b.left() - 12.0, y - 10.0), Align2::RIGHT_CENTER, &name, bold(15.0), p.text);
    let r2 = paint.text(pos2(b.left() - 12.0, y + 10.0), Align2::RIGHT_CENTER, &theirs, reg(13.0), p.muted);
    if live && st.mood == Mood::Working {
        spinner(ui, a.right_top() + vec2(-3.0, 3.0), 6.0, p.you, still);
    }
    if live && st.up && st.peer().is_some_and(|q| q.mood == Mood::Working) {
        spinner(ui, b.left_top() + vec2(3.0, 3.0), 6.0, p.friend, still);
    }
    if live && st.mood == Mood::Asking {
        paint.circle(a.right_top() + vec2(-3.0, 3.0), 6.0, p.you, Stroke::new(2.0, p.bg));
    }

    let (x1, x2) = (l1.right().max(l2.right()) + 24.0, r1.left().min(r2.left()) - 24.0);
    if x2 - x1 < 60.0 {
        return;
    }
    let line = y - 8.0;
    if live && st.up {
        blend(&paint, pos2(x1, line), pos2(x2, line), p.you.gamma_multiply(0.75), p.friend.gamma_multiply(0.75));
        let (a, b) = (pos2(x1, line), pos2(x2, line));
        for (t, me) in pulses.iter() {
            let (a, b, c) = if *me { (a, b, p.you) } else { (b, a, p.friend) };
            travel(&paint, a, b, ((now - t) / flight) as f32, c);
        }
        if !pulses.is_empty() {
            ui.ctx().request_repaint();
        }
    } else {
        let seeking = matches!(st.phase, Phase::Opening | Phase::Inviting { .. } | Phase::Joining | Phase::Knocking) || live;
        let step = 18.0;
        let off = if seeking && !still { (now * 22.0 % step as f64) as f32 } else { 0.0 };
        let mut x = x1 + off;
        while x < x2 {
            // a glow that sweeps from us towards them while looking for the friend
            let k = (x - x1) / (x2 - x1);
            let wave = ((now * 0.55).fract() as f32 * 1.4 - 0.2 - k).abs();
            let hot = if seeking && !still { (1.0 - wave * 5.0).max(0.0) } else { 0.0 };
            let ink = if live { p.bad } else { p.you };
            let seg = [pos2(x, line), pos2((x + 9.0).min(x2), line)];
            paint.line_segment(seg, Stroke::new(2.0, mix(p.line, ink, hot)));
            x += step;
        }
        if seeking && !still {
            ticks(ui.ctx(), 1.0 / 30.0);
        }
    }
    let word = match (&st.phase, &st.path) {
        (Phase::Live, _) if st.back => "Waiting for them".into(),
        (Phase::Live, _) if !st.up => "Reconnecting".into(),
        (Phase::Live, Some((l, ms))) => format!("{l}, {ms} ms"),
        (Phase::Live, None) => "Connected".into(),
        (Phase::Opening, _) => "Opening a private link".into(),
        (Phase::Inviting { .. }, _) => "Waiting for your friend".into(),
        (Phase::Joining, _) => "Looking for your friend's PC".into(),
        (Phase::Knocking, _) => "Waiting at the door".into(),
        _ => "Not connected".into(),
    };
    paint.text(pos2((x1 + x2) / 2.0, y + 11.0), Align2::CENTER_CENTER, word, reg(12.5), p.muted);
}

/// The same for the side of a session, with everyone below each other. Returns where each of the others is.
pub fn card(ui: &mut Ui, p: &Pal, st: &State, pulses: &[(f64, bool)], still: bool) -> Vec<(u32, Rect)> {
    let more = st.peers.len().saturating_sub(1) as f32;
    let step = 48.0;
    let high = hop(ui.ctx(), Id::unique("wire-high"), 138.0 + more * step, 0.4, still);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), high), Sense::hover());
    let now = ui.input(|i| i.time);
    let paint = ui.painter().with_clip_rect(r.expand(12.0).intersect(ui.clip_rect()));
    let live = st.phase == Phase::Live;
    let x = r.left() + 16.0;
    let (y1, y2) = (r.top() + 18.0, r.top() + 120.0);
    let line = |y: f32, dim: Color32, ink: Color32, name: &str, sub: &str, busy: bool, key: u32, ui: &mut Ui| {
        let t = Rect::from_center_size(pos2(x, y), vec2(32.0, 32.0));
        paint.rect_filled(t, 10, dim);
        if busy {
            spinner(ui, t.center(), 7.0, ink, still);
        } else {
            paint.text(t.center(), Align2::CENTER_CENTER, ic::DESKTOP, reg(17.0), ink);
        }
        let wide = r.right() - t.right() - 12.0 - if key == u32::MAX { 0.0 } else { 30.0 };
        cut(&paint, pos2(t.right() + 12.0, y - 8.0), wide, name, med(13.5), p.text);
        let mut c = ui.new_child(UiBuilder::new().max_rect(r));
        swap(&mut c, Id::unique(("wire", key)), sub, 5.0, still, |ui| {
            cut(ui.painter(), pos2(t.right() + 12.0, y + 9.0), wide, sub, reg(12.5), p.muted);
        });
    };
    let mine = if live { ours(st) } else { "Session ended".into() };
    line(y1, p.you_dim, p.you, "Your PC", &mine, live && st.mood == Mood::Working, u32::MAX, ui);
    let mut spots = vec![];
    for (n, q) in st.peers.iter().enumerate() {
        let y = y2 + n as f32 * step;
        let sub = match (live, q.up && st.up) {
            (true, true) => theirs(st, q),
            (true, false) if st.back => "Not here yet".into(),
            (true, false) => "Offline".into(),
            _ => "Session ended".into(),
        };
        let busy = live && q.up && q.mood == Mood::Working;
        line(y, p.friend_dim, p.friend, &format!("{}'s PC", q.name), &sub, busy, q.id, ui);
        spots.push((q.id, Rect::from_center_size(pos2(r.right() - 14.0, y), vec2(28.0, 28.0))));
        if n > 0 {
            let c = if live && q.up { p.friend.gamma_multiply(0.7) } else { p.line };
            paint.line_segment([pos2(x, y - step + 19.0), pos2(x, y - 19.0)], Stroke::new(2.0, c));
        }
    }
    let (a, b) = (y1 + 22.0, y2 - 22.0);
    let on = live && st.up;
    if on {
        blend(&paint, pos2(x, a), pos2(x, b), p.you.gamma_multiply(0.7), p.friend.gamma_multiply(0.7));
    } else {
        for i in (0..12).step_by(2) {
            let at = |k: i32| a + (b - a) * k as f32 / 12.0;
            paint.line_segment([pos2(x, at(i)), pos2(x, at(i + 1))], Stroke::new(2.0, p.line));
        }
    }
    for (t, me) in pulses.iter().filter(|_| on) {
        let (a, b) = (pos2(x, a), pos2(x, b));
        let (a, b, c) = if *me { (a, b, p.you) } else { (b, a, p.friend) };
        travel(&paint, a, b, ((now - t) / flight) as f32, c);
        ui.ctx().request_repaint();
    }
    let word = match &st.path {
        _ if !live => String::new(),
        _ if st.back => "Waiting for them".into(),
        _ if !st.up => "Reconnecting".into(),
        Some((l, ms)) => format!("{l}, {ms} ms"),
        None => "Connected".into(),
    };
    cut(&paint, pos2(x + 28.0, (a + b) / 2.0), r.right() - x - 28.0, &word, reg(12.0), p.faint);
    spots
}
