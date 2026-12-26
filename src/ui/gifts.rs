//! The box for files next to a session: drop some in, or say yes to what a friend gives you.

use std::path::PathBuf;
use std::sync::mpsc;

use eframe::egui::{self, Align, CursorIcon, Frame, Layout, Rect, ScrollArea, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use egui_phosphor::regular as ic;

use super::App;
use super::motion::{arrive, flow, hop};
use super::parts::{Look, btn, cut, icon_btn, mix, say, seg_in};
use super::theme::{Pal, bold, med, reg};
use crate::core::{Do, join};
use crate::desktop;
use crate::gift::{Gift, Step, human};

fn count(g: &Gift) -> String {
    match g.files {
        0 | 1 => human(g.size),
        n => format!("{n} files, {}", human(g.size)),
    }
}

impl App {
    /// Who would get a file now, or why nobody can.
    fn takers(&self) -> Result<String, (String, &'static str)> {
        let s = self.core.state.lock().unwrap();
        let on: Vec<_> = s.peers.iter().filter(|p| p.up).collect();
        let can: Vec<&str> = on.iter().filter(|p| p.files).map(|p| p.name.as_str()).collect();
        match (on.is_empty(), can.is_empty()) {
            (true, _) => Err(("Nobody is here yet".into(), "You can share once they are")),
            (_, true) => {
                Err((format!("{} can't get files yet", join(on.iter().map(|p| p.name.as_str()))), "It takes Duobug 2.2 or newer"))
            }
            _ => Ok(join(can.into_iter())),
        }
    }

    /// Offers these to everyone else in the session.
    pub fn give(&mut self, all: Vec<PathBuf>, now: f64) {
        match self.takers() {
            Ok(_) if all.is_empty() => {}
            Ok(_) => self.core.act(Do::Give(all)),
            Err((why, more)) => self.tell(&format!("{why}. {more}"), now),
        }
    }

    fn choose_gift(&mut self, folder: bool) {
        let (tx, rx) = mpsc::channel();
        let wake = self.wake.clone();
        std::thread::spawn(move || {
            let d = rfd::FileDialog::new().set_title("Choose what to give");
            let _ = tx.send(if folder { d.pick_folders() } else { d.pick_files() });
            wake();
        });
        self.giving = Some(rx);
    }

    /// What the file dialog came back with.
    pub fn chosen(&mut self, now: f64) {
        if let Some(got) = self.giving.as_ref().and_then(|g| g.try_recv().ok()) {
            self.giving = None;
            self.give(got.unwrap_or_default(), now);
        }
    }

    pub fn gift_card(&mut self, ui: &mut Ui, p: &Pal) {
        let gifts = self.core.state.lock().unwrap().gifts.clone();
        let to = self.takers();
        let live = self.live();
        Frame::new().fill(p.panel).stroke(Stroke::new(1.0, p.line)).corner_radius(14).inner_margin(14).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 8.0;
            say(ui, "Share files", med(13.5), p.text);
            if live {
                self.drop_zone(ui, p, &to);
            }
            if live {
                self.take_choice(ui, p);
            }
            let most = (ui.available_height() - 30.0).max(90.0);
            ScrollArea::vertical().id_salt("gifts").max_height(most).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 8.0;
                for g in gifts.iter().rev() {
                    ui.push_id(g.key, |ui| arrive(ui, |ui| self.gift_row(ui, p, g)));
                }
            });
        });
    }

    pub fn set_take(&mut self, all: bool) {
        self.cfg.take = Some(all);
        self.core.act(Do::Auto(Some(all)));
        self.behind(|a| a.core.act(Do::Auto(Some(all))));
    }

    /// What happens with files from the others. Until you pick, it goes by the access you gave.
    fn take_choice(&mut self, ui: &mut Ui, p: &Pal) {
        let on = self.core.state.lock().unwrap().auto;
        say(ui, "When someone sends you files", reg(12.5), p.muted);
        if let Some(n) = seg_in(ui, p, "take", &["Accept all", "Ask me first"], !on as usize, ui.available_width()) {
            self.set_take(n == 0);
        }
        let word = if on { "They are saved in Downloads right away" } else { "Nothing is saved without your yes" };
        say(ui, word, reg(12.0), p.faint);
    }

    fn drop_zone(&mut self, ui: &mut Ui, p: &Pal, to: &Result<String, (String, &str)>) {
        let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 92.0), if to.is_ok() { Sense::click() } else { Sense::hover() });
        res.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, to.is_ok(), "Choose files to share"));
        let over = to.is_ok() && ui.input(|i| !i.raw.hovered_files.is_empty());
        let hot = flow(ui, res.id, to.is_ok() && (res.hovered() || over), 0.18);
        let paint = ui.painter();
        paint.rect(r, 10, mix(p.bg, p.raised, hot * 0.7), Stroke::new(1.0, mix(p.line, p.you, hot)), StrokeKind::Inside);
        let at = |y: f32| pos2(r.center().x, r.top() + y);
        let mid = egui::Align2::CENTER_CENTER;
        paint.text(at(28.0 - 2.0 * hot), mid, ic::UPLOAD_SIMPLE, reg(22.0), mix(p.muted, p.you, hot));
        let (head, sub) = match to {
            Ok(who) => ("Drop files or folders here".to_owned(), format!("They go to {who}")),
            Err((why, more)) => (why.clone(), (*more).to_owned()),
        };
        let wide = r.width() - 16.0;
        for (y, s, font, ink) in [(54.0, head, med(13.0), if to.is_ok() { p.text } else { p.muted }), (72.0, sub, reg(12.0), p.faint)] {
            let g = paint.layout_no_wrap(s.clone(), font.clone(), ink);
            let x = (r.center().x - g.size().x / 2.0).max(r.left() + 8.0);
            cut(paint, pos2(x, r.top() + y), wide, &s, font, ink);
        }
        if to.is_err() {
            return;
        }
        if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            self.choose_gift(false);
        }
        // both together sit in the middle, going by how wide they were in the last frame
        let id = egui::Id::unique("gift-buttons");
        let both: f32 = ui.data(|d| d.get_temp(id)).unwrap_or(180.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.add_space(((ui.available_width() - both) / 2.0 - 6.0).max(0.0));
            let files = btn(ui, p, Look::Plain, "", "Add files");
            let folder = btn(ui, p, Look::Plain, "", "Add folder");
            ui.data_mut(|d| d.insert_temp(id, folder.rect.right() - files.rect.left()));
            if files.clicked() {
                self.choose_gift(false);
            }
            if folder.clicked() {
                self.choose_gift(true);
            }
        });
    }

    /// One gift. Theirs shows the two buttons until you decide.
    pub fn gift_row(&mut self, ui: &mut Ui, p: &Pal, g: &Gift) {
        let (ours, key) = (g.key.0, g.key);
        let many = self.crowd() > 1;
        let ask = !ours && g.step == Step::Asked;
        let ink = if ours { p.you } else { p.friend };
        let (word, tone) = match &g.step {
            Step::Count => ("Looking at it".to_owned(), p.muted),
            Step::Asked if ours => (format!("Waiting for {}", g.who), p.muted),
            Step::Asked => (format!("{} wants to give you this. {}", g.who, count(g)), p.muted),
            Step::Going => {
                let k = if g.size == 0 { 1.0 } else { g.done as f64 / g.size as f64 };
                (format!("{:.0}% of {}", k * 100.0, human(g.size)), p.muted)
            }
            Step::Saved if ours && many => (format!("{} has it", g.who), p.ok),
            Step::Saved if ours => ("Sent".into(), p.ok),
            Step::Saved => ("Saved in Downloads".into(), p.ok),
            Step::Declined if ours && many => (format!("{} declined", g.who), p.bad),
            Step::Declined => ("Declined".into(), p.bad),
            Step::Stopped(why) => (why.clone(), p.bad),
        };
        let fill = if ask { p.friend_dim } else { p.bg };
        Frame::new().fill(fill).corner_radius(10).inner_margin(egui::Margin::symmetric(10, 8)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.horizontal(|ui| {
                ui.set_min_height(32.0);
                let pic = match (g.many || g.files > 1, ours) {
                    (true, _) => ic::FOLDER,
                    _ => ic::FILE,
                };
                ui.label(egui::RichText::new(pic).font(reg(18.0)).color(ink));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let open = matches!(g.step, Step::Count | Step::Going) || ours && g.step == Step::Asked;
                    if open && icon_btn(ui, p, ic::X, "Stop").clicked() {
                        self.core.act(Do::Drop(key));
                    }
                    if !ours && g.step == Step::Saved && icon_btn(ui, p, ic::FOLDER_OPEN, "Show in file manager").clicked() {
                        desktop::open(g.path.parent().unwrap_or(&g.path));
                    }
                    let r = ui.available_rect_before_wrap();
                    if ask {
                        cut(ui.painter(), pos2(r.left() + 2.0, r.center().y), r.width() - 4.0, &g.name, bold(13.5), p.text);
                        return;
                    }
                    cut(ui.painter(), pos2(r.left() + 2.0, r.center().y - 8.0), r.width() - 4.0, &g.name, med(13.0), p.text);
                    cut(ui.painter(), pos2(r.left() + 2.0, r.center().y + 8.0), r.width() - 4.0, &word, reg(12.0), tone);
                });
            });
            if ask {
                say(ui, &word, reg(12.5), tone);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if btn(ui, p, Look::Main, ic::CHECK, "Accept").clicked() {
                        self.core.act(Do::Take(key, true));
                    }
                    if btn(ui, p, Look::Quiet, "", "Decline").clicked() {
                        self.core.act(Do::Take(key, false));
                    }
                });
            }
            if g.step == Step::Going {
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 4.0), Sense::hover());
                let k = if g.size == 0 { 1.0 } else { g.done as f32 / g.size as f32 };
                let k = hop(ui.ctx(), ui.scope_id().with("bar"), k, 0.3, p.still).clamp(0.0, 1.0);
                ui.painter().rect_filled(r, 2, p.line);
                ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(r.width() * k, r.height())), 2, ink);
            }
        });
    }
}
