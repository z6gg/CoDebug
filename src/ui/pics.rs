//! Pictures and videos in the chat: the ones that wait to be sent, and those that were.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use eframe::egui::{
    self, Align2, Color32, CursorIcon, Id, Rect, Sense, Stroke, StrokeKind, TextureHandle, Ui, WidgetInfo, accesskit::Role, pos2,
    vec2,
};
use egui_phosphor::regular as ic;

use super::App;
use super::motion::flow;
use super::parts::spinner;
use super::theme::{Pal, med, reg};
use crate::desktop;
use crate::media::{self, Clip};

/// Pictures by their file, empty while they load or when they can't be read.
type Shelf = Arc<Mutex<HashMap<PathBuf, Option<TextureHandle>>>>;

/// What waits to be sent, and what is still being read.
#[derive(Default)]
pub struct Clips {
    pub ready: Vec<Clip>,
    coming: usize,
    inbox: Arc<Mutex<Vec<Result<Clip, String>>>>,
}

pub fn image(b: &[u8]) -> Option<egui::ColorImage> {
    let (w, h, px) = media::pixels(b)?;
    Some(egui::ColorImage::from_rgba_unmultiplied([w, h], &px))
}

fn shown(ui: &Ui, f: &Path) -> Option<TextureHandle> {
    let shelf = ui.data_mut(|d| d.get_temp_mut_or_default::<Shelf>(Id::unique("shelf")).clone());
    let mut s = shelf.lock().unwrap();
    if let Some(t) = s.get(f) {
        return t.clone();
    }
    // a long session must not keep all of them in memory
    if s.len() > 60 {
        s.clear();
    }
    s.insert(f.into(), None);
    let (f, ctx, shelf) = (f.to_owned(), ui.ctx().clone(), shelf.clone());
    std::thread::spawn(move || {
        if let Some(i) = std::fs::read(&f).ok().and_then(|b| image(&b)) {
            let t = ctx.load_texture(f.to_string_lossy(), i, egui::TextureOptions::LINEAR);
            shelf.lock().unwrap().insert(f, Some(t));
            ctx.request_repaint();
        }
    });
    None
}

/// Fills the place with the middle of the picture.
fn fill(ui: &Ui, p: &Pal, r: Rect, f: &Path) {
    ui.painter().rect_filled(r, 10, p.raised);
    if let Some(t) = shown(ui, f) {
        let s = t.resolution_vec2();
        let k = (r.width() / s.x).max(r.height() / s.y);
        let part = vec2(r.width() / (s.x * k), r.height() / (s.y * k));
        let uv = Rect::from_center_size(pos2(0.5, 0.5), part);
        egui::Image::new(&t).uv(uv).corner_radius(10).paint_at(ui, r);
    }
    ui.painter().rect_stroke(r, 10, Stroke::new(1.0, p.line), StrokeKind::Inside);
}

const tile: egui::Vec2 = vec2(150.0, 104.0);

/// How wide a row of them is.
pub fn wide(n: usize, most: f32) -> f32 {
    let fit = ((most + 6.0) / (tile.x + 6.0)).floor().clamp(1.0, 3.0);
    (n as f32).min(fit) * (tile.x + 6.0) - 6.0
}

pub fn tiles(ui: &mut Ui, p: &Pal, all: &[PathBuf]) {
    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
    let fit = ((ui.available_width() + 7.0) / (tile.x + 6.0)).floor().clamp(1.0, 3.0) as usize;
    for row in all.chunks(fit) {
        ui.horizontal(|ui| {
            for f in row {
                let (r, res) = ui.allocate_exact_size(tile, Sense::click());
                res.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Open picture"));
                fill(ui, p, r, f);
                if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    desktop::open(f);
                }
            }
        });
    }
}

impl App {
    fn read(&mut self, f: impl FnOnce() -> Result<Clip, String> + Send + 'static) {
        self.clips.coming += 1;
        let (inbox, wake) = (self.clips.inbox.clone(), self.wake.clone());
        std::thread::spawn(move || {
            let c = f();
            inbox.lock().unwrap().push(c);
            wake();
        });
    }

    /// Puts files into the message. What is no picture or video is shared with everyone instead.
    pub fn attach(&mut self, all: Vec<PathBuf>, now: f64) {
        let (pics, rest): (Vec<PathBuf>, Vec<PathBuf>) = all.into_iter().partition(|f| media::picture(f) || media::video(f));
        for f in pics.into_iter().take(media::most) {
            self.read(move || media::open(&f));
        }
        if !rest.is_empty() {
            self.give(rest, now);
        }
    }

    pub fn attach_box(&mut self) {
        let (tx, rx) = std::sync::mpsc::channel();
        let wake = self.wake.clone();
        std::thread::spawn(move || {
            let kinds = ["png", "jpg", "jpeg", "gif", "webp", "bmp", "mp4", "mov", "mkv", "webm", "avi", "wmv", "m4v"];
            let d = rfd::FileDialog::new().set_title("Choose pictures or videos").add_filter("Pictures and videos", &kinds);
            let _ = tx.send(d.pick_files());
            wake();
        });
        self.adding = Some(rx);
    }

    /// Pictures from the clipboard, and files that were copied in the file manager.
    pub fn pasted(&mut self, ui: &Ui, now: f64) {
        let (pics, text, key) = ui.input(|i| {
            let pics: Vec<_> =
                i.events.iter().filter_map(|e| if let egui::Event::PasteImage(p) = e { Some(p.clone()) } else { None }).collect();
            let text = i.events.iter().any(|e| matches!(e, egui::Event::Paste(_)));
            (pics, text, i.modifiers.command && i.key_released(egui::Key::V))
        });
        if text || !pics.is_empty() {
            self.pasted_at = now;
        }
        for i in pics {
            self.read(move || {
                media::paste(
                    i.resolution()[0],
                    i.resolution()[1],
                    i.pixels().iter().flat_map(|c| c.to_srgba_unmultiplied()).collect(),
                )
            });
        }
        // copied files are neither text nor a picture, so all we hear of them is the key
        if key && now - self.pasted_at > 1.0 && self.probe {
            let files = arboard::Clipboard::new().and_then(|mut c| c.get().file_list()).unwrap_or_default();
            self.attach(files, now);
        }
    }

    /// The row above the words. Returns whether all of it can be sent.
    pub fn clip_row(&mut self, ui: &mut Ui, p: &Pal, now: f64) -> bool {
        if let Some(got) = self.adding.as_ref().and_then(|a| a.try_recv().ok()) {
            self.adding = None;
            self.attach(got.unwrap_or_default(), now);
        }
        let new = std::mem::take(&mut *self.clips.inbox.lock().unwrap());
        for c in new {
            self.clips.coming = self.clips.coming.saturating_sub(1);
            match c {
                Err(e) => self.tell(&e, now),
                Ok(c) if self.clips.ready.iter().map(|c| c.pics.len()).sum::<usize>() + c.pics.len() > media::most => {
                    self.tell(&format!("{} does not fit, {} pictures are the most for one message", c.name, media::most), now)
                }
                Ok(c) => self.clips.ready.push(c),
            }
        }
        let coming = self.clips.coming;
        if self.clips.ready.is_empty() && coming == 0 {
            return true;
        }
        let mut gone = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.add_space(4.0);
            for (n, c) in self.clips.ready.iter().enumerate() {
                let (r, res) = ui.allocate_exact_size(vec2(78.0, 58.0), Sense::hover());
                if let Some(f) = c.pics.first() {
                    fill(ui, p, r, f);
                }
                if let Some((_, secs)) = c.video {
                    let bar = Rect::from_min_max(pos2(r.left(), r.bottom() - 20.0), r.max);
                    ui.painter().rect_filled(
                        bar,
                        egui::CornerRadius { sw: 10, se: 10, ..Default::default() },
                        Color32::from_black_alpha(150),
                    );
                    let word = format!("{} {}:{:02}", ic::VIDEO_CAMERA, secs / 60, secs % 60);
                    ui.painter().text(bar.center(), Align2::CENTER_CENTER, word, med(11.5), Color32::WHITE);
                }
                res.on_hover_text(&c.name);
                let at = Rect::from_center_size(r.right_top() + vec2(-9.0, 9.0), vec2(20.0, 20.0));
                let x = ui.interact(at, Id::unique(("clip", n)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                x.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Remove {}", c.name)));
                let hot = flow(ui, x.id, x.hovered() || x.has_focus(), 0.14);
                ui.painter().circle_filled(at.center(), 9.0 + hot, p.text);
                ui.painter().text(at.center(), Align2::CENTER_CENTER, ic::X, reg(11.0), p.bg);
                if x.clicked() {
                    gone = Some(n);
                }
            }
            for _ in 0..coming {
                let (r, _) = ui.allocate_exact_size(vec2(78.0, 58.0), Sense::hover());
                ui.painter().rect_filled(r, 10, p.raised);
                spinner(ui, r.center(), 8.0, p.muted, p.still);
            }
        });
        if let Some(n) = gone {
            self.clips.ready.remove(n);
        }
        coming == 0
    }
}
