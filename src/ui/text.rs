//! Agent messages: a little markdown, and right to left text, which egui
//! shapes but does not reorder.

use eframe::egui::text::{LayoutJob, TextFormat, TextWrapping};
use eframe::egui::{Align, Color32, FontId, Frame, Label, Layout, ScrollArea, Stroke, Ui};

use super::theme::{Pal, bold, mono, reg};

fn arabic(c: char) -> bool {
    matches!(c, '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{fefc}')
}

/// A paragraph reads right to left when its first letter does.
pub fn rtl(s: &str) -> bool {
    s.chars().find(|c| c.is_alphabetic()).is_some_and(arabic)
}

/// Puts the words of one right to left line in the order they are drawn.
/// Runs of left to right words keep their own order.
fn visual(words: &[&str]) -> String {
    let mut out: Vec<String> = vec![];
    let mut run: Vec<&str> = vec![];
    for w in words {
        if w.chars().any(arabic) {
            if !run.is_empty() {
                out.push(run.join(" "));
                run.clear();
            }
            out.push((*w).to_owned());
        } else {
            run.push(w);
        }
    }
    if !run.is_empty() {
        out.push(run.join(" "));
    }
    out.reverse();
    out.join(" ")
}

fn rtl_lines(ui: &Ui, s: &str, font: &FontId, width: f32) -> Vec<String> {
    let wide = |t: &str| ui.painter().layout_no_wrap(t.to_owned(), font.clone(), Color32::WHITE).size().x;
    let space = wide("a a") - wide("aa");
    let (mut lines, mut line, mut at) = (vec![], vec![], 0.0);
    for w in s.split_whitespace() {
        let n = wide(w);
        if !line.is_empty() && at + space + n > width {
            lines.push(visual(&line));
            line.clear();
            at = 0.0;
        }
        at += n + if line.is_empty() { 0.0 } else { space };
        line.push(w);
    }
    lines.push(visual(&line));
    lines
}

fn inline(p: &Pal, s: &str, color: Color32, size: f32) -> LayoutJob {
    let mut job = LayoutJob { wrap: TextWrapping::default(), ..Default::default() };
    let (s, base) = match s.trim_start_matches('#') {
        t if t.len() < s.len() && t.starts_with(' ') => (t.trim_start(), bold(size)),
        _ => (s, reg(size)),
    };
    let fmt = |font: FontId, bg: Color32| TextFormat {
        font_id: font,
        color,
        background: bg,
        line_height: Some(size * 1.5),
        ..Default::default()
    };
    for (i, part) in s.split('`').enumerate() {
        if i % 2 == 1 {
            job.append(part, 0.0, fmt(mono(size - 1.0), p.raised));
            continue;
        }
        for (j, t) in part.split("**").enumerate() {
            let font = if j % 2 == 1 { bold(size) } else { base.clone() };
            job.append(t, 0.0, fmt(font, Color32::TRANSPARENT));
        }
    }
    job
}

pub fn line(ui: &mut Ui, p: &Pal, s: &str, color: Color32, size: f32) {
    if rtl(s) {
        let width = ui.available_width();
        for l in rtl_lines(ui, s, &reg(size), width) {
            ui.with_layout(Layout::right_to_left(Align::TOP), |ui| ui.add(Label::new(inline(p, &l, color, size))));
        }
    } else {
        ui.add(Label::new(inline(p, s, color, size)).wrap());
    }
}

pub fn body(ui: &mut Ui, p: &Pal, s: &str) {
    ui.spacing_mut().item_spacing.y = 4.0;
    for (i, part) in s.split("```").enumerate() {
        if i % 2 == 0 {
            for l in part.trim_matches('\n').lines() {
                if l.trim().is_empty() {
                    ui.add_space(4.0);
                } else {
                    line(ui, p, l, p.text, 14.0);
                }
            }
            continue;
        }
        // the first line of a fence is the language name
        let code = part.split_once('\n').map_or(part, |x| x.1).trim_end();
        Frame::new().fill(p.shell).stroke(Stroke::new(1.0, p.line)).corner_radius(10).inner_margin(12).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ScrollArea::horizontal().id_salt(("fence", i)).show(ui, |ui| {
                let job = LayoutJob::simple(code.to_owned(), mono(13.0), p.text, f32::INFINITY);
                ui.add(Label::new(job).extend());
            });
        });
    }
}

/// How wide a message is drawn, up to `max`.
pub fn width(ui: &Ui, p: &Pal, s: &str, max: f32) -> f32 {
    if s.contains("```") {
        return max;
    }
    let wide = |l: &str| {
        let mut job = inline(p, l, p.text, 14.0);
        job.wrap.max_width = max;
        ui.painter().layout_job(job).size().x
    };
    let lines = s.lines().flat_map(|l| if rtl(l) { rtl_lines(ui, l, &reg(14.0), max) } else { vec![l.to_owned()] });
    (lines.map(|l| wide(&l)).fold(0.0, f32::max).ceil() + 1.0).min(max)
}

/// A title for a place with one short line, in the order it is drawn.
pub fn one(s: &str) -> String {
    let l = s.lines().next().unwrap_or_default();
    if !rtl(l) {
        return l.to_owned();
    }
    let (mut n, mut words) = (0, vec![]);
    for w in l.split_whitespace() {
        n += w.chars().count() + 1;
        if n > 36 {
            break;
        }
        words.push(w);
    }
    visual(&words)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn right_to_left() {
        assert!(rtl("- السيرفر") && !rtl("the السيرفر"));
        assert_eq!(visual(&["جرب", "npm", "run", "تاني"]), "تاني npm run جرب");
    }
}
