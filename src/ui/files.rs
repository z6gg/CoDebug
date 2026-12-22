//! Browse and edit the project without leaving the app.

use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use eframe::egui::{
    self, Align, Align2, CursorIcon, Frame, Galley, Key, Layout, Modifiers, ScrollArea, Sense, TextBuffer, TextEdit, Ui, pos2,
    vec2,
};
use egui_phosphor::regular as ic;

use super::motion::{arrive, flow, swap};
use super::parts::{Look, btn_on, mix, say};
use super::theme::{Pal, bold, mono, reg};
use super::{App, code};

#[derive(Default)]
pub struct Files {
    root: PathBuf,
    open: HashSet<PathBuf>,
    seen: HashMap<PathBuf, Vec<(bool, PathBuf, String)>>,
    bufs: HashMap<PathBuf, Buf>,
    cur: Option<PathBuf>,
    err: Option<String>,
    at: f64,
}

struct Buf {
    text: String,
    crlf: bool,
    dirty: bool,
    stamp: Option<SystemTime>,
    // changed on disk while we have unsaved edits
    clash: bool,
    memo: Option<(u64, Arc<Galley>)>,
}

fn stamp(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).ok()?.modified().ok()
}

fn read(p: &Path) -> Result<Buf, String> {
    let len = std::fs::metadata(p).map_err(|e| e.to_string())?.len();
    if len > 1024 * 1024 {
        return Err("This file is over 1 MB, too big to edit here.".into());
    }
    let raw = std::fs::read(p).map_err(|e| e.to_string())?;
    let s = String::from_utf8(raw).map_err(|_| "This is not a text file.".to_string())?;
    let crlf = s.contains("\r\n");
    Ok(Buf { text: s.replace("\r\n", "\n"), crlf, dirty: false, stamp: stamp(p), clash: false, memo: None })
}

impl Files {
    fn list(&mut self, d: &Path) -> Vec<(bool, PathBuf, String)> {
        self.seen
            .entry(d.into())
            .or_insert_with(|| {
                let mut v: Vec<_> = std::fs::read_dir(d)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .map(|e| (e.path().is_dir(), e.path(), e.file_name().to_string_lossy().into_owned()))
                    .filter(|e| !matches!(e.2.as_str(), ".git" | "node_modules" | "target" | "__pycache__"))
                    .collect();
                v.sort_by_key(|e| (!e.0, e.2.to_lowercase()));
                v
            })
            .clone()
    }

    fn save(&mut self, p: &Path) {
        let Some(b) = self.bufs.get_mut(p) else { return };
        let out = if b.crlf { b.text.replace('\n', "\r\n") } else { b.text.clone() };
        match std::fs::write(p, out) {
            Ok(()) => {
                (b.dirty, b.clash, b.stamp) = (false, false, stamp(p));
                self.err = None;
            }
            Err(e) => self.err = Some(format!("Could not save: {e}")),
        }
    }

    pub fn dirty(&self) -> usize {
        self.bufs.values().filter(|b| b.dirty).count()
    }

    pub fn save_all(&mut self) {
        let all: Vec<_> = self.bufs.iter().filter(|(_, b)| b.dirty).map(|(p, _)| p.clone()).collect();
        for p in all {
            self.save(&p);
        }
    }

    pub fn show_file(&mut self, p: PathBuf) {
        if !self.bufs.contains_key(&p) {
            match read(&p) {
                Ok(b) => {
                    self.bufs.insert(p.clone(), b);
                    self.err = None;
                }
                Err(e) => self.err = Some(e),
            }
        }
        self.open.extend(p.ancestors().skip(1).map(PathBuf::from));
        self.cur = Some(p);
    }

    fn refresh(&mut self, root: &Path, now: f64) {
        if self.root != root {
            self.root = root.into();
            self.seen.clear();
            self.open.retain(|d| d.starts_with(root));
            self.cur = self.cur.take().filter(|c| c.starts_with(root));
        }
        if now - self.at < 1.5 {
            return;
        }
        self.at = now;
        self.seen.clear();
        for (p, b) in &mut self.bufs {
            let s = stamp(p);
            if s.is_some() && s != b.stamp {
                if b.dirty {
                    b.clash = true;
                } else if let Ok(n) = read(p) {
                    *b = n;
                }
            }
        }
    }

    fn tree(&mut self, ui: &mut Ui, p: &Pal, d: &Path, deep: usize, seen: f32) {
        for (dir, path, name) in self.list(d) {
            arrive(ui, |ui| self.row(ui, p, (dir, &path, &name), deep, seen));
            // an open folder unfolds, a closed one stays until it is folded away
            if dir {
                let k = seen * flow(ui, egui::Id::unique(("fold", &path)), self.open.contains(&path), 0.24);
                if k > 0.01 {
                    self.tree(ui, p, &path, deep + 1, k);
                }
            }
        }
    }

    fn row(&mut self, ui: &mut Ui, p: &Pal, (dir, path, name): (bool, &PathBuf, &str), deep: usize, seen: f32) {
        ui.multiply_opacity(seen * seen);
        let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0 * seen), Sense::click());
        let on = self.cur.as_ref() == Some(path);
        let hot = flow(ui, res.id, res.hovered(), 0.16);
        let sel = flow(ui, res.id.with("on"), on, 0.2);
        ui.painter().rect_filled(r, 6, p.raised.gamma_multiply(sel.max(hot * 0.6)));
        let open = self.open.contains(path);
        let icon = match (dir, open) {
            (true, true) => ic::FOLDER_OPEN,
            (true, false) => ic::FOLDER,
            _ => ic::FILE_CODE,
        };
        let x = r.left() + 8.0 + deep as f32 * 14.0;
        let paint = ui.painter_at(r);
        paint.text(pos2(x, r.center().y), Align2::LEFT_CENTER, icon, reg(16.0), if dir { p.you } else { p.muted });
        let ink = mix(p.muted, p.text, sel);
        paint.text(pos2(x + 23.0, r.center().y), Align2::LEFT_CENTER, name, reg(13.5), ink);
        if self.bufs.get(path).is_some_and(|b| b.dirty) {
            paint.circle_filled(pos2(r.right() - 10.0, r.center().y), 3.5, p.you);
        }
        res.widget_info(|| egui::WidgetInfo::selected(egui::accesskit::Role::TreeItem, true, on, name));
        if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            if !dir {
                self.show_file(path.clone());
            } else if !self.open.remove(path) {
                self.open.insert(path.clone());
            }
        }
    }

    fn editor(&mut self, ui: &mut Ui, p: &Pal) {
        let Some(cur) = self.cur.clone() else {
            ui.centered_and_justified(|ui| say(ui, "Pick a file to read or edit it", reg(14.0), p.faint));
            return;
        };
        let (mut save, mut reload) = (false, false);
        ui.horizontal(|ui| {
            let short = cur.strip_prefix(&self.root).unwrap_or(&cur).to_string_lossy().replace('\\', "/");
            ui.label(egui::RichText::new(short).font(mono(14.0)).color(p.text));
            let (dirty, clash) = self.bufs.get(&cur).map_or((false, false), |b| (b.dirty, b.clash));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                save = btn_on(ui, p, Look::Main, ic::FLOPPY_DISK, "Save", dirty).clicked();
                if clash {
                    reload = btn_on(ui, p, Look::Plain, ic::ARROW_CLOCKWISE, "Load the new version", true).clicked();
                    say(ui, "Changed on disk too", reg(13.0), p.bad);
                }
            });
        });
        save |= ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::S));
        if save {
            self.save(&cur);
        }
        if reload && let Ok(b) = read(&cur) {
            self.bufs.insert(cur.clone(), b);
        }
        if let Some(e) = &self.err {
            say(ui, e, reg(14.0), p.bad);
        }
        let Some(b) = self.bufs.get_mut(&cur) else { return };
        let ext = cur.extension().unwrap_or_default().to_string_lossy().to_lowercase();
        Frame::new().fill(p.panel).corner_radius(10).inner_margin(10).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            ScrollArea::both().id_salt(&cur).auto_shrink(false).show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    let count = b.text.split('\n').count();
                    let gutter = 18.0 + count.to_string().len() as f32 * 8.0;
                    let (g, _) = ui.allocate_exact_size(vec2(gutter, 10.0), Sense::hover());
                    let Buf { text, memo, .. } = b;
                    let mut lay = |ui: &Ui, t: &dyn TextBuffer, _: f32| {
                        let mut h = DefaultHasher::new();
                        (t.as_str(), p.dark, ui.ctx().pixels_per_point().to_bits()).hash(&mut h);
                        let h = h.finish();
                        match &*memo {
                            Some((n, g)) if *n == h => g.clone(),
                            _ => {
                                let g = ui.painter().layout_job(code::paint(&p.pure(), &ext, t.as_str(), mono(13.0)));
                                *memo = Some((h, g.clone()));
                                g
                            }
                        }
                    };
                    let out = TextEdit::multiline(text)
                        .id_salt(&cur)
                        .code_editor()
                        .frame(Frame::NONE)
                        .desired_width(f32::INFINITY)
                        .desired_rows(20)
                        .layouter(&mut lay)
                        .show(ui);
                    if out.response.response.changed() {
                        b.dirty = true;
                    }
                    let clip = ui.clip_rect();
                    let tall = out.galley.rect.height() / out.galley.rows.len().max(1) as f32;
                    for n in 0..count {
                        let y = out.galley_pos.y + tall * (n as f32 + 0.5);
                        if y > clip.top() - 20.0 && y < clip.bottom() + 20.0 {
                            ui.painter().text(pos2(g.right() - 14.0, y), Align2::RIGHT_CENTER, n + 1, mono(12.0), p.faint);
                        }
                    }
                });
            });
        });
    }
}

impl App {
    pub fn files_page(&mut self, ui: &mut Ui, p: &Pal, now: f64) {
        let Some(root) = self.folder() else { return self.need_folder(ui, p) };
        self.files.refresh(&root, now);
        ui.ctx().request_repaint_after_secs(1.6);
        egui::Panel::left("tree")
            .default_size(250.0)
            .size_range(170.0..=460.0)
            .show_separator_line(false)
            .frame(Frame::new().inner_margin(egui::Margin { left: 12, right: 8, top: 16, bottom: 8 }))
            .show(ui, |ui| {
                say(ui, &root.file_name().unwrap_or_default().to_string_lossy(), bold(15.0), p.text);
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    self.files.tree(ui, p, &root, 0, 1.0);
                });
            });
        egui::CentralPanel::no_frame().frame(Frame::new().inner_margin(16)).show(ui, |ui| {
            let cur = self.files.cur.clone();
            swap(ui, egui::Id::unique("editor"), cur, 12.0, p.still, |ui| self.files.editor(ui, p));
        });
    }
}
