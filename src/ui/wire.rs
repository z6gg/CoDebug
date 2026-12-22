//! The strip on top: both PCs and the live line between them.

use eframe::egui::{Align2, Color32, Id, Rect, Sense, Stroke, Ui, UiBuilder, pos2, vec2};
use egui_phosphor::regular as ic;

use super::motion::{leap, swap};
use super::parts::{cut, mix, spinner};
use super::theme::{Pal, bold, med, reg};
use crate::core::{Mood, Phase, Role, State};

pub const flight: f64 = 0.9;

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

/// What goes on at both ends while they are connected.
fn words(st: &State) -> (String, String) {
    let q = st.peer.clone().unwrap_or_default();
    match st.role {
        Role::Pair => (mood_text(&st.agent, st.mood, ""), mood_text(&q.agent, q.mood, &q.note)),
        Role::Lead => {
            let theirs = match q.mood {
                Mood::Asking => format!("Waiting for {}'s answer", q.name),
                Mood::Paused => format!("{} paused it", q.name),
                _ => "Your agent works here".into(),
            };
            (mood_text(&st.agent, st.mood, ""), theirs)
        }
        Role::Guest => {
            let mine = match st.mood {
                Mood::Asking => "Waiting for your answer".into(),
                Mood::Paused => "You paused it".into(),
                _ => format!("{} works here", q.agent),
            };
            (mine, mood_text(&q.agent, q.mood, &q.note))
        }
    }
}

pub fn show(ui: &mut Ui, p: &Pal, st: &State, ready: &str, pulses: &[(f64, bool)], still: bool) {
    let r = ui.max_rect();
    let (now, y) = (ui.input(|i| i.time), r.center().y);
    let live = st.phase == Phase::Live;
    let paint = ui.painter().clone();

    let mine = if live { words(st).0 } else { ready.into() };
    let (name, theirs) = match (&st.peer, &st.phase) {
        (Some(q), Phase::Live) if st.up => (format!("{}'s PC", q.name), words(st).1),
        (Some(q), Phase::Live) => (format!("{}'s PC", q.name), "Offline".into()),
        (Some(q), _) => (format!("{}'s PC", q.name), "Session ended".into()),
        (_, Phase::Opening | Phase::Inviting { .. }) => ("Friend's PC".into(), "Not here yet".into()),
        (_, Phase::Joining) => ("Friend's PC".into(), "Connecting".into()),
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
    if live && st.up && st.peer.as_ref().is_some_and(|q| q.mood == Mood::Working) {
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
        let n = 32;
        for i in 0..n {
            let at = |k: i32| x1 + (x2 - x1) * k as f32 / n as f32;
            let c = mix(p.you, p.friend, i as f32 / n as f32);
            paint.line_segment([pos2(at(i), line), pos2(at(i + 1), line)], Stroke::new(2.0, c.gamma_multiply(0.75)));
        }
        for (t, me) in pulses.iter() {
            let k = leap(((now - t) / flight) as f32);
            let k = if *me { k } else { 1.0 - k };
            let c = if *me { p.you } else { p.friend };
            let at = pos2(x1 + (x2 - x1) * k, line);
            paint.rect_filled(Rect::from_center_size(at, vec2(46.0, 18.0)), 9, c.gamma_multiply(0.22));
            paint.rect_filled(Rect::from_center_size(at, vec2(28.0, 8.0)), 4, c);
        }
        if !pulses.is_empty() {
            ui.ctx().request_repaint();
        }
    } else {
        let seeking = matches!(st.phase, Phase::Opening | Phase::Inviting { .. } | Phase::Joining) || live;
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
            ui.ctx().request_repaint();
        }
    }
    let word = match (&st.phase, &st.path) {
        (Phase::Live, _) if !st.up => "Reconnecting".into(),
        (Phase::Live, Some((l, ms))) => format!("{l}, {ms} ms"),
        (Phase::Live, None) => "Connected".into(),
        (Phase::Opening, _) => "Opening a private link".into(),
        (Phase::Inviting { .. }, _) => "Waiting for your friend".into(),
        (Phase::Joining, _) => "Looking for your friend's PC".into(),
        _ => "Not connected".into(),
    };
    paint.text(pos2((x1 + x2) / 2.0, y + 11.0), Align2::CENTER_CENTER, word, reg(12.5), p.muted);
}

/// The same two PCs for the side of a session, one above the other.
pub fn card(ui: &mut Ui, p: &Pal, st: &State, pulses: &[(f64, bool)], still: bool) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 138.0), Sense::hover());
    let now = ui.input(|i| i.time);
    let paint = ui.painter().clone();
    let live = st.phase == Phase::Live;
    let peer = st.peer.clone().unwrap_or_default();
    let mine = if live { words(st).0 } else { "Session ended".into() };
    let theirs = match (live, st.up) {
        (true, true) => words(st).1,
        (true, false) => "Offline".into(),
        _ => "Session ended".into(),
    };
    let x = r.left() + 16.0;
    let (y1, y2) = (r.top() + 18.0, r.bottom() - 18.0);
    for (y, dim, ink, name, sub, busy) in [
        (y1, p.you_dim, p.you, "Your PC".to_owned(), mine, live && st.mood == Mood::Working),
        (y2, p.friend_dim, p.friend, format!("{}'s PC", peer.name), theirs, live && st.up && peer.mood == Mood::Working),
    ] {
        let t = Rect::from_center_size(pos2(x, y), vec2(32.0, 32.0));
        paint.rect_filled(t, 10, dim);
        if busy {
            spinner(ui, t.center(), 7.0, ink, still);
        } else {
            paint.text(t.center(), Align2::CENTER_CENTER, ic::DESKTOP, reg(17.0), ink);
        }
        let wide = r.right() - t.right() - 12.0;
        cut(&paint, pos2(t.right() + 12.0, y - 8.0), wide, &name, med(13.5), p.text);
        let mut c = ui.new_child(UiBuilder::new().max_rect(r));
        swap(&mut c, Id::unique(("wire", y == y1)), &sub, 5.0, still, |ui| {
            cut(ui.painter(), pos2(t.right() + 12.0, y + 9.0), wide, &sub, reg(12.5), p.muted);
        });
    }
    let (a, b) = (y1 + 22.0, y2 - 22.0);
    let on = live && st.up;
    for i in 0..12 {
        let at = |k: i32| a + (b - a) * k as f32 / 12.0;
        let c = if on { mix(p.you, p.friend, i as f32 / 12.0).gamma_multiply(0.7) } else { p.line };
        if on || i % 2 == 0 {
            paint.line_segment([pos2(x, at(i)), pos2(x, at(i + 1))], Stroke::new(2.0, c));
        }
    }
    for (t, me) in pulses.iter().filter(|_| on) {
        let k = leap(((now - t) / flight) as f32);
        let k = if *me { k } else { 1.0 - k };
        let c = if *me { p.you } else { p.friend };
        let at = pos2(x, a + (b - a) * k);
        paint.rect_filled(Rect::from_center_size(at, vec2(16.0, 22.0)), 8, c.gamma_multiply(0.22));
        paint.rect_filled(Rect::from_center_size(at, vec2(7.0, 14.0)), 4, c);
        ui.ctx().request_repaint();
    }
    let word = match &st.path {
        _ if !live => String::new(),
        _ if !st.up => "Reconnecting".into(),
        Some((l, ms)) => format!("{l}, {ms} ms"),
        None => "Connected".into(),
    };
    cut(&paint, pos2(x + 28.0, (a + b) / 2.0), r.right() - x - 28.0, &word, reg(12.0), p.faint);
}
