//! Browse and edit the project without leaving the app.

use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::SystemTime;

use eframe::egui::{
    self, Align, Align2, CursorIcon, Frame, Galley, Key, Layout, Modifiers, ScrollArea, Sense, TextBuffer, TextEdit, Ui, pos2,
    vec2,
};
use egui_phosphor::regular as ic;

use super::ink;
use super::motion::{arrive, dialog, flow, grow, swap};
use super::parts::{Look, btn, btn_on, context, cut, entry, field, icon_btn, mix, rule, say};
use super::theme::{Pal, bold, mono, reg};
use super::{App, code};
use crate::desktop;

#[derive(Default)]
pub struct Files {
    root: PathBuf,
    open: HashSet<PathBuf>,
    seen: HashMap<PathBuf, Arc<Vec<(bool, PathBuf, String)>>>,
    bufs: HashMap<PathBuf, Buf>,
    cur: Option<PathBuf>,
    err: Option<String>,
    at: f64,
    /// where something new goes: the folder clicked last
    near: Option<PathBuf>,
    typing: Option<Typing>,
    todo: Option<Act>,
    /// about to be deleted, and what came of the last time
    drop: Option<PathBuf>,
    bin: Option<Receiver<(PathBuf, Result<(), String>)>>,
    oops: Option<String>,
}

/// A name that is being typed right in the list.
struct Typing {
    job: Job,
    text: String,
    err: Option<String>,
    fresh: bool,
}

#[derive(Clone, PartialEq)]
enum Job {
    File(PathBuf),
    Folder(PathBuf),
    Name(PathBuf),
}

/// What the menus of the list can do.
enum Act {
    Type(Job),
    Twin(PathBuf),
    Copy(PathBuf),
    Show(PathBuf),
    Drop(PathBuf),
}

/// What is wrong with a name.
fn fits(name: &str) -> Result<(), String> {
    if name.is_empty() || name == "." || name == ".." {
        return Err("Type a name first".into());
    }
    if let Some(c) = name.chars().find(|c| desktop::odd(*c)) {
        return Err(format!("A name can't have {c} in it"));
    }
    if cfg!(windows) && name.ends_with(['.', ' ']) {
        return Err("A name can't end with a dot or a space".into());
    }
    Ok(())
}

/// Does it, and says where the result is. New things may be in folders that are not there yet.
fn make(job: &Job, text: &str) -> Result<PathBuf, String> {
    let said = |e: std::io::Error| match e.kind() {
        std::io::ErrorKind::AlreadyExists => "Something with that name is already there".to_owned(),
        _ => e.to_string(),
    };
    let taken = || Err("Something with that name is already there".to_owned());
    let text = text.trim();
    if let Job::Name(from) = job {
        fits(text)?;
        let to = from.with_file_name(text);
        // on Windows a change of capitals finds the file itself
        let same = cfg!(windows) && from.to_string_lossy().to_lowercase() == to.to_string_lossy().to_lowercase();
        if to != *from {
            if to.exists() && !same {
                return taken();
            }
            std::fs::rename(from, &to).map_err(said)?;
        }
        return Ok(to);
    }
    let (Job::File(dir) | Job::Folder(dir) | Job::Name(dir)) = job;
    let mut to = dir.clone();
    for part in text.trim_end_matches(['/', '\\']).split(['/', '\\']) {
        fits(part.trim())?;
        to.push(part.trim());
    }
    if to.exists() {
        return taken();
    }
    if matches!(job, Job::Folder(_)) {
        std::fs::create_dir_all(&to).map_err(said)?;
    } else {
        std::fs::create_dir_all(to.parent().unwrap_or(dir)).map_err(said)?;
        std::fs::File::create_new(&to).map_err(said)?;
    }
    Ok(to)
}

/// A copy next to it, with a name that is still free.
fn double(p: &Path) -> Result<PathBuf, String> {
    let stem = p.file_stem().unwrap_or_default().to_string_lossy();
    let end = p.extension().map_or(String::new(), |e| format!(".{}", e.to_string_lossy()));
    let name = |n: u32| match n {
        1 => format!("{stem} copy{end}"),
        n => format!("{stem} copy {n}{end}"),
    };
    let to = (1..).map(|n| p.with_file_name(name(n))).find(|f| !f.exists()).unwrap_or_default();
    std::fs::copy(p, &to).map_err(|e| e.to_string())?;
    Ok(to)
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
    fn list(&mut self, d: &Path) -> Arc<Vec<(bool, PathBuf, String)>> {
        self.seen
            .entry(d.into())
            .or_insert_with(|| {
                // the listing knows this already, only links have to be followed
                let folder = |e: &std::fs::DirEntry| match e.file_type() {
                    Ok(t) if !t.is_symlink() => t.is_dir(),
                    _ => e.path().is_dir(),
                };
                let mut v: Vec<_> = std::fs::read_dir(d)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .map(|e| (folder(&e), e.path(), e.file_name().to_string_lossy().into_owned()))
                    .filter(|e| !matches!(e.2.as_str(), ".git" | "node_modules" | "target" | "__pycache__"))
                    .collect();
                v.sort_by_cached_key(|e| (!e.0, e.2.to_lowercase()));
                Arc::new(v)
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
        self.err = None;
        if !self.bufs.contains_key(&p) {
            match read(&p) {
                Ok(b) => {
                    self.bufs.insert(p.clone(), b);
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

    /// Something has another path now.
    fn moved(&mut self, from: &Path, to: &Path) {
        let fix =
            |p: &Path| p.strip_prefix(from).ok().map(|rest| if rest.as_os_str().is_empty() { to.into() } else { to.join(rest) });
        for old in self.bufs.keys().filter(|p| p.starts_with(from)).cloned().collect::<Vec<_>>() {
            if let (Some(b), Some(new)) = (self.bufs.remove(&old), fix(&old)) {
                self.bufs.insert(new, b);
            }
        }
        self.open = self.open.iter().map(|p| fix(p).unwrap_or_else(|| p.clone())).collect();
        for p in [&mut self.cur, &mut self.near].into_iter().flatten() {
            *p = fix(p).unwrap_or_else(|| p.clone());
        }
    }

    /// Something is not there any more.
    fn forget(&mut self, gone: &Path) {
        self.bufs.retain(|p, _| !p.starts_with(gone));
        self.open.retain(|p| !p.starts_with(gone));
        self.cur = self.cur.take().filter(|p| !p.starts_with(gone));
        self.near = self.near.take().filter(|p| !p.starts_with(gone));
    }

    fn act(&mut self, ctx: &egui::Context, a: Act) {
        self.oops = None;
        match a {
            Act::Type(job) => {
                let text = match &job {
                    Job::Name(p) => p.file_name().unwrap_or_default().to_string_lossy().into_owned(),
                    Job::File(d) | Job::Folder(d) => {
                        self.open.insert(d.clone());
                        String::new()
                    }
                };
                self.typing = Some(Typing { job, text, err: None, fresh: true });
            }
            Act::Twin(p) => match double(&p) {
                Ok(new) => self.show_file(new),
                Err(e) => self.oops = Some(format!("Could not copy it: {e}")),
            },
            Act::Copy(p) => ctx.copy_text(p.to_string_lossy().into_owned()),
            Act::Show(p) => desktop::open(if p.is_dir() { &p } else { p.parent().unwrap_or(&p) }),
            Act::Drop(p) => self.drop = Some(p),
        }
        self.seen.clear();
    }

    /// The box for a name. Enter or a click elsewhere takes it, Escape does not.
    fn name_box(&mut self, ui: &mut Ui, p: &Pal, deep: usize) {
        let Some(mut t) = self.typing.take() else { return };
        let (mut done, mut enter) = (false, false);
        let esc = ui.input(|i| i.key_pressed(Key::Escape));
        ui.horizontal(|ui| {
            ui.add_space(4.0 + deep as f32 * 14.0);
            let hint = if matches!(t.job, Job::Folder(_)) { "Folder name" } else { "File name" };
            let r = field(ui, p, "file-name", &mut t.text, hint, ui.available_width() - 4.0);
            ui.ctx().accesskit_node_builder(r.id, |b| b.set_label("Name"));
            if std::mem::take(&mut t.fresh) {
                r.request_focus();
            } else if r.lost_focus() {
                (done, enter) = (true, ui.input(|i| i.key_pressed(Key::Enter)));
            }
            if r.changed() {
                t.err = None;
            }
        });
        if let Some(e) = &t.err {
            say(ui, e, reg(12.5), p.bad);
        }
        if esc {
            return;
        }
        if !done {
            self.typing = Some(t);
            return;
        }
        match make(&t.job, &t.text) {
            Ok(new) => {
                self.seen.clear();
                match t.job {
                    Job::Name(old) => self.moved(&old, &new),
                    Job::File(_) => self.show_file(new),
                    Job::Folder(_) => {
                        self.open.extend(new.ancestors().map(PathBuf::from));
                        self.near = Some(new);
                    }
                }
            }
            // a click elsewhere with nothing useful in it means never mind
            Err(e) if enter => self.typing = Some(Typing { err: Some(e), fresh: true, ..t }),
            Err(_) => {}
        }
    }

    /// The menu of the right mouse button, on a file, a folder or the empty space below them.
    fn choices(&mut self, ui: &mut Ui, p: &Pal, path: &Path, dir: bool, top: bool) {
        ui.spacing_mut().item_spacing.y = 1.0;
        let home = if dir { path } else { path.parent().unwrap_or(path) };
        let mut hit = None;
        let mut one = |ui: &mut Ui, icon: &str, name: &str, a: Act| {
            if entry(ui, p, icon, name, p.text) {
                hit = Some(a);
            }
        };
        one(ui, ic::FILE_PLUS, "New file", Act::Type(Job::File(home.into())));
        one(ui, ic::FOLDER_PLUS, "New folder", Act::Type(Job::Folder(home.into())));
        rule(ui, p);
        if !top {
            one(ui, ic::PENCIL_SIMPLE, "Rename", Act::Type(Job::Name(path.into())));
            if !dir {
                one(ui, ic::COPY_SIMPLE, "Duplicate", Act::Twin(path.into()));
            }
        }
        one(ui, ic::COPY, "Copy path", Act::Copy(path.into()));
        one(ui, ic::ARROW_SQUARE_OUT, "Show in file manager", Act::Show(path.into()));
        if !top {
            rule(ui, p);
            if entry(ui, p, ic::TRASH, "Delete", p.bad) {
                hit = Some(Act::Drop(path.into()));
            }
        }
        self.todo = hit.or(self.todo.take());
    }

    fn drop_box(&mut self, ctx: &egui::Context, p: &Pal) {
        if let Some((gone, got)) = self.bin.as_ref().and_then(|b| b.try_recv().ok()) {
            self.bin = None;
            self.seen.clear();
            match got {
                Ok(()) => self.forget(&gone),
                Err(e) => self.oops = Some(e),
            }
        }
        let Some(path) = self.drop.clone() else { return };
        let frame = Frame::new().fill(p.panel).stroke(egui::Stroke::new(1.0, p.line)).corner_radius(14).inner_margin(24);
        let (mut yes, mut no) = (false, false);
        let m = dialog(ctx, "file-drop", frame, p.still, |ui| {
            ui.set_width(400.0);
            let what = if path.is_dir() { "folder" } else { "file" };
            say(ui, &format!("Delete this {what}?"), bold(20.0), p.text);
            let bin = if cfg!(windows) { "recycle bin" } else { "trash" };
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            say(ui, &format!("{name} goes to the {bin}, so you can still get it back."), reg(14.0), p.muted);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                yes = btn(ui, p, Look::Bad, ic::TRASH, "Delete it").clicked();
                no = btn(ui, p, Look::Quiet, "", "Keep it").clicked();
            });
        });
        if yes {
            let (tx, rx) = channel();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let got = desktop::trash(&path);
                let _ = tx.send((path, got));
                ctx.request_repaint();
            });
            self.bin = Some(rx);
        }
        if yes || no || m.should_close() {
            self.drop = None;
        }
    }

    fn tree(&mut self, ui: &mut Ui, p: &Pal, d: &Path, deep: usize, seen: f32) {
        if self.typing.as_ref().is_some_and(|t| matches!(&t.job, Job::File(x) | Job::Folder(x) if x == d)) {
            self.name_box(ui, p, deep);
        }
        for (dir, path, name) in self.list(d).iter() {
            if self.typing.as_ref().is_some_and(|t| matches!(&t.job, Job::Name(x) if x == path)) {
                self.name_box(ui, p, deep);
                continue;
            }
            arrive(ui, |ui| self.row(ui, p, (*dir, path, name), deep, seen));
            // an open folder unfolds, a closed one stays until it is folded away
            if *dir {
                let k = seen * flow(ui, egui::Id::unique(("fold", path)), self.open.contains(path), 0.24);
                if k > 0.01 {
                    self.tree(ui, p, path, deep + 1, k);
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
        if ui.is_rect_visible(r) {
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
        }
        res.widget_info(|| egui::WidgetInfo::selected(egui::accesskit::Role::TreeItem, true, on, name));
        let res = res.on_hover_cursor(CursorIcon::PointingHand);
        context(&res, |ui| self.choices(ui, p, path, dir, false));
        if res.clicked() {
            self.near = Some(if dir { path.clone() } else { path.parent().unwrap_or(path).into() });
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
                    let e = TextEdit::multiline(text)
                        .id_salt(&cur)
                        .code_editor()
                        .frame(Frame::NONE)
                        .desired_width(f32::INFINITY)
                        .desired_rows(20)
                        .layouter(&mut lay);
                    let out = ink::show(ui, p, e);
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
                let f = &mut self.files;
                let near = f.near.clone().filter(|d| d.starts_with(&root) && d.is_dir()).unwrap_or_else(|| root.clone());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let r = ui.available_rect_before_wrap();
                    let name = root.file_name().unwrap_or_default().to_string_lossy();
                    cut(ui.painter(), pos2(r.left(), r.top() + 16.0), r.width() - 102.0, &name, bold(15.0), p.text);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icon_btn(ui, p, ic::ARROW_SQUARE_OUT, "Open in file manager").clicked() {
                            f.todo = Some(Act::Show(root.clone()));
                        }
                        if icon_btn(ui, p, ic::FOLDER_PLUS, "New folder").clicked() {
                            f.todo = Some(Act::Type(Job::Folder(near.clone())));
                        }
                        if icon_btn(ui, p, ic::FILE_PLUS, "New file").clicked() {
                            f.todo = Some(Act::Type(Job::File(near.clone())));
                        }
                    });
                });
                grow(ui, egui::Id::unique("files-oops"), p.still, |ui| {
                    if let Some(e) = &f.oops {
                        say(ui, e, reg(12.5), p.bad);
                    }
                });
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    f.tree(ui, p, &root, 0, 1.0);
                    let left = (ui.clip_rect().bottom() - ui.cursor().top() - 4.0).max(40.0);
                    let (_, rest) = ui.allocate_exact_size(vec2(ui.available_width(), left), Sense::click());
                    context(&rest, |ui| f.choices(ui, p, &root, true, true));
                    if rest.clicked() {
                        f.near = None;
                    }
                });
                if let Some(a) = f.todo.take() {
                    f.act(ui.ctx(), a);
                }
                f.drop_box(ui.ctx(), p);
            });
        egui::CentralPanel::no_frame().frame(Frame::new().inner_margin(16)).show(ui, |ui| {
            let cur = self.files.cur.clone();
            swap(ui, egui::Id::unique("editor"), cur, 12.0, p.still, |ui| self.files.editor(ui, p));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_things_in_a_folder() {
        let dir = std::env::temp_dir().join(format!("duobug-files-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = make(&Job::File(dir.clone()), " src/deep/a.txt ").unwrap();
        assert_eq!(file, dir.join("src").join("deep").join("a.txt"));
        assert!(file.is_file() && make(&Job::File(dir.clone()), "src/deep/a.txt").is_err());
        assert!(make(&Job::Folder(dir.clone()), "docs").unwrap().is_dir());
        for bad in ["", "  ", "..", "../out", "a//b"] {
            assert!(make(&Job::File(dir.clone()), bad).is_err(), "{bad:?}");
        }
        std::fs::write(&file, "hi").unwrap();
        assert_eq!(double(&file).unwrap().file_name().unwrap(), "a copy.txt");
        assert_eq!(double(&file).unwrap().file_name().unwrap(), "a copy 2.txt");
        assert!(make(&Job::Name(file.clone()), "a copy.txt").is_err() && make(&Job::Name(file.clone()), "x/y").is_err());

        let mut f = Files::default();
        f.show_file(file.clone());
        let src = dir.join("src");
        let new = make(&Job::Name(src.clone()), "code").unwrap();
        f.moved(&src, &new);
        let now = new.join("deep").join("a.txt");
        assert_eq!(f.cur.as_ref(), Some(&now));
        assert!(f.bufs[&now].text == "hi" && f.open.contains(&new) && !f.open.contains(&src));
        f.forget(&new);
        assert!(f.cur.is_none() && f.bufs.is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
