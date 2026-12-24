//! Writing. The caret glides to its place and breathes instead of blinking, and what is typed
//! fades in, fast enough that it never feels late.

use std::ops::Range;
use std::sync::Arc;

use eframe::egui::emath::GuiRounding;
use eframe::egui::epaint::RectShape;
use eframe::egui::layers::ShapeIdx;
use eframe::egui::text::LayoutJob;
use eframe::egui::text_edit::TextEditOutput;
use eframe::egui::{Galley, Rect, Shape, TextEdit, Ui, vec2};

use super::intro::soft;
use super::motion::{land, next, quiet};
use super::theme::Pal;

/// How long a letter takes to come in.
const come: f32 = 0.16;

/// Which characters came in, and when.
type Fresh = Vec<(Range<usize>, f64)>;

#[derive(Clone, Default)]
struct Ink {
    text: Option<Arc<LayoutJob>>,
    typed: bool,
    fresh: Fresh,
    /// where the caret is and where it goes, from the start of the text
    at: Option<Rect>,
    to: Option<Rect>,
    since: f64,
    pass: u64,
}

/// What is different: where it starts, and where it ends in the old and in the new text.
fn part(old: &str, new: &str) -> (usize, usize, usize) {
    let start = old.chars().zip(new.chars()).take_while(|(a, b)| a == b).count();
    let (a, b) = (old.chars().count(), new.chars().count());
    let tail = old.chars().rev().zip(new.chars().rev()).take(a.min(b) - start).take_while(|(a, b)| a == b).count();
    (start, a - tail, b - tail)
}

/// How much of the caret can be seen `t` seconds after it moved, and how long it stays like that.
fn breath(t: f32, still: bool) -> (f32, f32) {
    if still {
        let u = t % 1.0;
        return if u < 0.5 { (1.0, 0.5 - u) } else { (0.0, 1.0 - u) };
    }
    match t % 1.15 {
        u if u < 0.5 => (1.0, 0.5 - u),
        u if u < 0.7 => (1.0 - soft((u - 0.5) / 0.2), 0.0),
        u if u < 0.9 => (0.0, 0.9 - u),
        u => (soft((u - 0.9) / 0.25), 0.0),
    }
}

fn fade(g: &mut Arc<Galley>, fresh: &Fresh, now: f64) {
    let mut c = 0;
    for placed in &mut Arc::make_mut(g).rows {
        let n = placed.row.glyphs.len();
        for (r, at) in fresh {
            let (a, b) = (r.start.max(c), r.end.min(c + n));
            if a < b {
                let k = land((now - at) as f32 / come);
                let row = Arc::make_mut(&mut placed.row);
                let from = row.glyphs[a - c].first_vertex as usize;
                let to = row.glyphs.get(b - c).map_or(row.visuals.glyph_vertex_range.end, |g| g.first_vertex as usize);
                for v in &mut row.visuals.mesh.vertices[from..to] {
                    v.color = v.color.gamma_multiply(k);
                }
            }
        }
        c += n + placed.ends_with_newline as usize;
    }
}

/// Every box you write in goes through here.
pub fn show(ui: &mut Ui, p: &Pal, e: TextEdit) -> TextEditOutput {
    let (ctx, layer) = (ui.ctx().clone(), ui.layer_id());
    let from = next(&ctx, layer);
    let out = e.show(ui);
    let res = &out.response.response;
    let id = res.id.with("ink");
    let mut k: Ink = ctx.data(|d| d.get_temp(id)).unwrap_or_default();
    let (now, dt, front) = ctx.input(|i| (i.time, i.stable_dt.min(0.05), i.focused));
    let pass = ctx.cumulative_pass_nr();

    let job = &out.galley.job;
    if k.text.as_ref().is_none_or(|t| !Arc::ptr_eq(t, job))
        && let Some(old) = k.text.replace(job.clone())
        && old.text != job.text
    {
        let (start, was, end) = part(&old.text, &job.text);
        for (r, _) in &mut k.fresh {
            if r.start >= was {
                *r = r.start + end - was..r.end + end - was;
            } else {
                r.end = r.end.min(start);
            }
        }
        // the first letter in an empty box is drawn one frame late
        if (res.changed() || k.typed) && start < end {
            k.fresh.push((start..end, now));
        }
    }
    k.typed = res.changed();
    k.fresh.retain(|(r, at)| !p.still && !r.is_empty() && ((now - at) as f32) < come);
    if !k.fresh.is_empty() {
        ctx.request_repaint();
        ctx.graphics_mut(|g| {
            let all = g.entry(layer);
            for i in from.0..all.next_idx().0 {
                all.mutate_shape(ShapeIdx(i), |s| {
                    if let Shape::Text(t) = &mut s.shape
                        && Arc::ptr_eq(&t.galley.job, job)
                    {
                        fade(&mut t.galley, &k.fresh, now);
                    }
                });
            }
        });
    }

    let spot = out.state.cursor.range(&out.galley).filter(|_| front && ui.is_enabled() && res.has_focus());
    if let Some(r) = spot {
        let mut to = out.galley.pos_from_cursor(r.primary).expand2(vec2(0.0, 1.5));
        to.max.y = to.max.y.max(to.min.y + 17.0);
        if k.to != Some(to) || res.changed() {
            (k.to, k.since) = (Some(to), now);
        }
        // it glides, but not from where it was before the box had the focus
        let mut at = k.at.filter(|_| !p.still && pass - k.pass < 3).unwrap_or(to);
        at = at.lerp_towards(&to, 1.0 - (-dt * 28.0).exp());
        let there = at.min.distance(to.min) + at.max.distance(to.max) < 0.4;
        let (seen, wait) = breath((now - k.since) as f32, p.still);
        if there {
            at = to;
            // once nobody is there it stays lit, because each blink draws the whole window again
            if seen < 1.0 || !quiet(&ctx) {
                ctx.request_repaint_after_secs(wait.max(1.0 / 60.0));
            }
        } else {
            ctx.request_repaint();
        }
        k.at = Some(at);

        let ppp = ctx.pixels_per_point();
        let wide = (1.5 * ppp).round().max(1.0) / ppp;
        let mut r = at.translate(out.galley_pos.to_vec2() - vec2(wide / 2.0, 0.0));
        if there {
            r = r.round_to_pixels(ppp);
        }
        r.max.x = r.min.x + wide;
        let paint = ui.painter_at(out.text_clip_rect.expand(1.0));
        paint.add(RectShape::filled(r, 0, p.text.gamma_multiply(seen)).with_round_to_pixels(false));
    } else {
        k.at = None;
    }
    k.pass = pass;
    ctx.data_mut(|d| d.insert_temp(id, k));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_new_fades() {
        assert_eq!(part("hel", "hell"), (3, 3, 4));
        assert_eq!(part("héo", "héllo"), (2, 2, 4));
        assert_eq!(part("one two", "one 2"), (4, 7, 5));
        assert_eq!(part("aaa", "aa"), (2, 3, 2));
        assert_eq!(part("", "all"), (0, 0, 3));
    }

    #[test]
    fn the_caret_never_jumps_between_seen_and_gone() {
        let all: Vec<f32> = (0..300).map(|i| breath(i as f32 / 120.0, false).0).collect();
        assert!(all.windows(2).all(|w| (w[1] - w[0]).abs() < 0.12));
        assert!(all[0] == 1.0 && all.contains(&0.0));
    }
}
