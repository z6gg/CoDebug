//! Everything around the page: our own title bar, the sidebar and the window edges.

use eframe::egui::{
    self, Align, Align2, Color32, CursorIcon, Frame, Id, Layout, Panel, PointerButton, Pos2, Rect, ResizeDirection as Dir,
    ScrollArea, Sense, Shape, Stroke, Ui, UiBuilder, ViewportCommand, WidgetInfo, accesskit::Role, pos2, vec2,
};
use egui_phosphor::regular as ic;

use super::motion::{flow, grow, hop, hop_from, stretch, swap, tone};
use super::parts::{Look, btn, context, cut, icon_btn, mix, nav, nav_row, say, seg_in};
use super::theme::{Pal, med, reg};
use super::{App, Relay, Tab, history, intro};
use crate::core::{Do, Phase};

pub const side: f32 = 248.0;
pub const tall: f32 = 46.0;

#[derive(Clone, Copy, PartialEq)]
enum Win {
    Min,
    Max,
    Close,
}

fn win_btn(ui: &mut Ui, p: &Pal, w: Win, big: bool) -> bool {
    let (r, res) = ui.allocate_exact_size(vec2(46.0, tall), Sense::click());
    let name = match w {
        Win::Min => "Minimize",
        Win::Max if big => "Restore",
        Win::Max => "Maximize",
        Win::Close => "Close window",
    };
    res.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    let hot = flow(ui, res.id, res.hovered(), 0.16);
    let (fill, ink) = if w == Win::Close { (Color32::from_rgb(196, 43, 28), Color32::WHITE) } else { (p.raised, p.text) };
    let paint = ui.painter();
    paint.rect_filled(r, 0, fill.gamma_multiply(hot));
    let line = Stroke::new(1.0, mix(p.muted, ink, hot));
    let c = r.center().round() + vec2(0.5, 0.5);
    let k = 5.0;
    match w {
        Win::Min => {
            paint.line_segment([c - vec2(k, 0.0), c + vec2(k, 0.0)], line);
        }
        Win::Max if big => {
            let sq = |at: Pos2| Rect::from_center_size(at, vec2(8.0, 8.0));
            paint.rect_stroke(sq(c + vec2(1.0, -1.0)), 2, line, egui::StrokeKind::Middle);
            paint.rect(sq(c + vec2(-1.0, 1.0)), 2, mix(p.shell, fill, hot), line, egui::StrokeKind::Middle);
        }
        Win::Max => {
            paint.rect_stroke(Rect::from_center_size(c, vec2(10.0, 10.0)), 2, line, egui::StrokeKind::Middle);
        }
        Win::Close => {
            paint.line_segment([c - vec2(k, k), c + vec2(k, k)], line);
            paint.line_segment([c + vec2(-k, k), c + vec2(k, -k)], line);
        }
    }
    res.clicked()
}

/// Without the system frame the edges have to be made draggable by hand.
pub fn edges(ctx: &egui::Context, p: &Pal) {
    let (at, press, big) =
        ctx.input(|i| (i.pointer.hover_pos(), i.pointer.primary_pressed(), i.viewport().maximized == Some(true)));
    if !cfg!(windows) && !big {
        // Windows adds a shadow, elsewhere a thin line sets the window apart from what is behind it
        let paint = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::unique("window-line")));
        paint.rect_stroke(ctx.viewport_rect(), 0, Stroke::new(1.0, p.line), egui::StrokeKind::Inside);
    }
    let Some(at) = at.filter(|_| !big) else { return };
    let (r, m) = (ctx.viewport_rect(), 5.0);
    let (n, s) = (at.y < r.top() + m, at.y > r.bottom() - m);
    let (w, e) = (at.x < r.left() + m, at.x > r.right() - m);
    let (dir, cur) = match (n, s, w, e) {
        (true, _, true, _) => (Dir::NorthWest, CursorIcon::ResizeNwSe),
        (true, _, _, true) => (Dir::NorthEast, CursorIcon::ResizeNeSw),
        (_, true, true, _) => (Dir::SouthWest, CursorIcon::ResizeNeSw),
        (_, true, _, true) => (Dir::SouthEast, CursorIcon::ResizeNwSe),
        (true, ..) => (Dir::North, CursorIcon::ResizeVertical),
        (_, true, ..) => (Dir::South, CursorIcon::ResizeVertical),
        (_, _, true, _) => (Dir::West, CursorIcon::ResizeHorizontal),
        (.., true) => (Dir::East, CursorIcon::ResizeHorizontal),
        _ => return,
    };
    ctx.set_cursor_icon(cur);
    if press {
        ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
    }
}

/// How big the logo is in the title bar.
pub const logo: f32 = 22.0;

/// The middle of the logo in the title bar.
pub fn mark_at(r: Rect) -> Pos2 {
    r.left_top() + vec2(29.0, 23.0)
}

/// Makes the strip drag the window and puts the window buttons on it. Returns what is left of the strip.
pub fn window_bar(ui: &mut Ui, p: &Pal, r: Rect) -> Ui {
    let ctx = ui.ctx().clone();
    let big = ui.input(|i| i.viewport().maximized == Some(true));
    let grab = ui.interact(r, Id::unique("title-bar"), Sense::click_and_drag());
    if grab.double_clicked() {
        ctx.send_viewport_cmd(ViewportCommand::Maximized(!big));
    } else if grab.drag_started_by(PointerButton::Primary) {
        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
    }

    let mut right = ui.new_child(UiBuilder::new().max_rect(r).layout(Layout::right_to_left(Align::Center)));
    right.spacing_mut().item_spacing.x = 0.0;
    if win_btn(&mut right, p, Win::Close, big) {
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }
    if win_btn(&mut right, p, Win::Max, big) {
        ctx.send_viewport_cmd(ViewportCommand::Maximized(!big));
    }
    if win_btn(&mut right, p, Win::Min, big) {
        ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
    }
    right
}

impl App {
    pub fn title_bar(&mut self, ui: &mut Ui, p: &Pal, open: f32) {
        let r = ui.max_rect();
        let mut right = window_bar(ui, p, r);
        right.add_space(8.0);
        let live = self.live();
        let k = flow(ui, Id::unique("end-seen"), live, 0.3);
        if k > 0.0 {
            right.scope(|ui| {
                ui.multiply_opacity(k);
                if btn(ui, p, Look::Bad, "", "End session").clicked() && live {
                    self.core.act(Do::End);
                }
            });
            right.add_space(10.0);
        }
        self.link_word(&mut right, p);
        self.fresh_chip(&mut right, p);
        let end = right.min_rect().left() - 12.0;

        // the logo of the intro comes by here first
        ui.multiply_opacity(intro::span(self.entered(), 0.62, 0.8));
        let mut left = ui.new_child(UiBuilder::new().max_rect(r).layout(Layout::left_to_right(Align::Center)));
        left.add_space(16.0);
        left.allocate_exact_size(vec2(26.0, 20.0), Sense::hover());
        // while the intro flies the logo here, it draws it
        if self.home() && self.bye.is_none() {
            self.logo.draw(left.painter(), mark_at(r), logo, 1.0);
        }
        left.add_space(8.0);
        let word = if self.cfg.side { "Hide sidebar" } else { "Show sidebar" };
        if icon_btn(&mut left, p, ic::SIDEBAR_SIMPLE, word).clicked() {
            self.cfg.side = !self.cfg.side;
        }

        let x = (left.min_rect().right() + 14.0).max(r.left() + side * open + 14.0);
        let dir = self.place();
        let page = match self.tab {
            Tab::Session => match self.core.state.lock().unwrap().task.as_str() {
                "" => "New session".to_owned(),
                t => t.to_owned(),
            },
            Tab::Files => "Files".into(),
            Tab::Changes => "Changes".into(),
            Tab::Run => "Run".into(),
            Tab::History => self.logs.iter().flatten().nth(self.log_at).map_or("Saved session".into(), |l| l.title().to_owned()),
            Tab::Friends => "Friends".into(),
            Tab::Settings => "Settings".into(),
        };
        let spot = Rect::from_min_max(pos2(x, r.top()), pos2(end.max(x), r.bottom()));
        let mut c = ui.new_child(UiBuilder::new().max_rect(spot));
        let dir = dir.filter(|_| !matches!(self.tab, Tab::Settings | Tab::Friends) && self.local());
        swap(&mut c, Id::unique("page-name"), (&dir, &page), 7.0, p.still, |ui| {
            let paint = ui.painter();
            let mut x = x;
            if let Some(d) = &dir {
                x = cut(paint, pos2(x, r.center().y), (end - x) * 0.4, d, reg(13.5), p.muted).right() + 8.0;
                x = cut(paint, pos2(x, r.center().y), 12.0, "/", reg(13.5), p.faint).right() + 8.0;
            }
            cut(paint, pos2(x, r.center().y), end - x, &page, med(13.5), p.text);
        });
    }

    /// A new version, for as long as it is not installed.
    fn fresh_chip(&mut self, ui: &mut Ui, p: &Pal) {
        let Some(word) = self.fresh_word() else { return };
        ui.add_space(6.0);
        let g = ui.painter().layout_no_wrap(word.clone(), med(12.5), p.you);
        let (r, res) = ui.allocate_exact_size(vec2(g.size().x + 40.0, 28.0), Sense::click());
        res.widget_info(|| WidgetInfo::labeled(Role::Button, true, &word));
        let hot = flow(ui, res.id, res.hovered() || res.has_focus(), 0.16);
        ui.painter().rect_filled(r, 9, mix(p.you_dim, p.raised, hot * 0.5));
        let at = pos2(r.left() + 11.0, r.center().y);
        ui.painter().text(at, Align2::LEFT_CENTER, ic::ARROW_CIRCLE_UP, reg(15.0), p.you);
        ui.painter().galley(pos2(r.left() + 31.0, r.center().y - g.size().y / 2.0), g, p.you);
        if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            self.fresh_open = true;
        }
    }

    /// How we are connected, in a few words.
    fn link_word(&mut self, ui: &mut Ui, p: &Pal) {
        let (word, c) = {
            let s = self.core.state.lock().unwrap();
            match (&s.phase, &s.path) {
                (Phase::Live, _) if s.back => ("Waiting for your friend".into(), p.you),
                (Phase::Live, _) if !s.up => ("Reconnecting".to_owned(), p.bad),
                (Phase::Live, Some((l, ms))) => (format!("{l}, {ms} ms"), p.ok),
                (Phase::Live, None) => ("Connected".into(), p.ok),
                _ => match *self.relay.lock().unwrap() {
                    Relay::Checking => ("Checking".into(), p.faint),
                    Relay::Ok(_) => ("Online".into(), p.ok),
                    Relay::Down => ("Offline".into(), p.bad),
                },
            }
        };
        let g = ui.painter().layout_no_wrap(word.clone(), reg(12.5), p.muted);
        let wide = hop(ui.ctx(), Id::unique("link-wide"), g.size().x + 32.0, 0.3, p.still);
        let (r, res) = ui.allocate_exact_size(vec2(wide, 28.0), Sense::click());
        res.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Connection: {word}")));
        let hot = flow(ui, res.id, res.hovered() || res.has_focus(), 0.16);
        ui.painter().rect_filled(r, 9, p.raised.gamma_multiply(hot));
        ui.painter().circle_filled(pos2(r.left() + 12.0, r.center().y), 3.5, tone(ui.ctx(), Id::unique("link-dot"), c));
        let mut inner = ui.new_child(UiBuilder::new().max_rect(r));
        // the time in ms changes all the time, that is no reason to move
        let part = word.split(',').next().unwrap_or_default().to_owned();
        swap(&mut inner, Id::unique("link-word"), part, 6.0, p.still, |ui| {
            ui.painter().galley(pos2(r.left() + 22.0, r.center().y - g.size().y / 2.0), g, p.muted);
        });
        if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            self.go_to(Tab::Settings, ui.input(|i| i.time));
        }
    }

    pub fn go_to(&mut self, t: Tab, now: f64) {
        if self.tab != t {
            (self.tab, self.tab_at) = (t, now);
        }
    }

    pub fn sidebar(&mut self, ui: &mut Ui, p: &Pal, now: f64) {
        Panel::bottom("side-foot")
            .exact_size(50.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().inner_margin(egui::Margin { left: 10, right: 10, top: 6, bottom: 10 }))
            .show(ui, |ui| {
                if nav(ui, p, ic::GEAR_SIX, "Settings", "", self.tab == Tab::Settings, false).clicked() {
                    self.go_to(Tab::Settings, now);
                }
            });
        egui::CentralPanel::no_frame().frame(Frame::new().inner_margin(egui::Margin::symmetric(10, 2))).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let all = ui.available_width();
            if let Some(n) = seg_in(ui, p, "way", &["Together", "Remote"], self.cfg.remote as usize, all) {
                self.set_remote(n == 1, now);
            }
            ui.add_space(8.0);
            let local = self.local();
            if !local && matches!(self.tab, Tab::Files | Tab::Changes | Tab::Run) {
                self.go_to(Tab::Session, now);
            }
            let idle = self.core.state.lock().unwrap().phase == Phase::Idle;
            let (icon, name) = if idle { (ic::PLUS, "New session") } else { (ic::CHAT_CIRCLE_DOTS, "Current session") };
            let on = self.tab == Tab::Session;
            let under = ui.painter().add(Shape::Noop);
            let mut open: Option<Rect> = None;
            let going = self.open();
            let (_, res) = nav_row(ui, p, icon, name, "", on, going.is_empty() && self.seen.stuck() && !on);
            let r = res.rect;
            if res.clicked() {
                self.go_to(Tab::Session, now);
            }
            self.seat_menu(ui, p, r, &going, now);
            open = open.or(on.then_some(r));
            let (there, new) = {
                let l = self.pals.list.lock().unwrap();
                (l.friends.iter().filter(|f| f.on).count(), !l.wishes.is_empty())
            };
            let word = if there > 0 { format!("{there} online") } else { String::new() };
            let on = self.tab == Tab::Friends;
            let (_, res) = nav_row(ui, p, ic::USERS, "Friends", &word, on, new);
            if res.clicked() {
                self.go_to(Tab::Friends, now);
            }
            open = open.or(on.then_some(res.rect));
            let n = self.changes.lock().unwrap().len();
            let count = if n > 0 { n.to_string() } else { String::new() };
            // while our agent works elsewhere, the folder on this PC has no part in it
            grow(ui, Id::unique("nav-local"), p.still, |ui| {
                for (t, icon, name, note) in [
                    (Tab::Files, ic::FOLDER, "Files", ""),
                    (Tab::Changes, ic::GIT_DIFF, "Changes", count.as_str()),
                    (Tab::Run, ic::TERMINAL_WINDOW, "Run", ""),
                ] {
                    if !local {
                        break;
                    }
                    let on = self.tab == t;
                    let (_, res) = nav_row(ui, p, icon, name, note, on, false);
                    if res.clicked() {
                        self.go_to(t, now);
                    }
                    open = open.or(on.then_some(res.rect));
                }
            });
            // one mark for all of them, it glides to the open page
            let id = Id::unique("nav-mark");
            let seen = flow(ui, id, open.is_some(), 0.2);
            let top = ui.max_rect().top();
            let to = open.map_or_else(|| ui.data(|d| d.get_temp(id)).unwrap_or(0.0), |o| o.top() - top);
            ui.data_mut(|d| d.insert_temp(id, to));
            let (a, b) = stretch(ui.ctx(), id, to, to + r.height(), p.still || seen < 0.05);
            let mark = Rect::from_x_y_ranges(r.x_range(), top + a..=top + b);
            ui.painter().set(under, egui::epaint::RectShape::filled(mark, 9, p.raised.gamma_multiply(seen)));
            ui.add_space(18.0);
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
            ui.painter().text(pos2(r.left() + 11.0, r.center().y), Align2::LEFT_CENTER, "Sessions", med(12.5), p.faint);
            let (mut hit, mut deed) = (None, None);
            let mut seat = None;
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                let logs = self.logs.as_deref().unwrap_or_default();
                for o in &going {
                    ui.push_id(("open", o.id), |ui| {
                        let on = o.seat.is_none() && self.tab == Tab::Session;
                        let res = nav(ui, p, "", &o.name, if o.stuck { "" } else { "open" }, on, o.stuck);
                        if res.on_hover_text(&o.who).clicked() {
                            seat = Some(o.seat);
                        }
                    });
                }
                if logs.is_empty() && going.is_empty() {
                    ui.horizontal(|ui| {
                        ui.add_space(11.0);
                        say(ui, "None yet", reg(13.0), p.faint);
                    });
                }
                for (n, l) in logs.iter().enumerate().filter(|(_, l)| going.iter().all(|o| o.at != l.at)) {
                    let on = self.tab == Tab::History && self.log_at == n;
                    let k = hop_from(ui.ctx(), Id::unique(("log", l.at)), 0.0, 1.0, 0.45, p.still);
                    ui.push_id(l.at, |ui| {
                        ui.multiply_opacity(k);
                        let ago = history::ago(l.at);
                        let note = if l.pin { format!("{}  {ago}", ic::PUSH_PIN) } else { ago };
                        let res = nav(ui, p, "", l.title(), &note, on, false);
                        if res.clicked() {
                            hit = Some(n);
                        }
                        context(&res, |ui| deed = history::deeds(ui, p, l).map(|d| (n, d)).or(deed));
                    });
                }
            });
            match seat {
                Some(Some(n)) => self.sit(n, now),
                Some(None) => self.go_to(Tab::Session, now),
                None => {}
            }
            if let Some(n) = hit {
                self.log_at = n;
                (self.tab, self.tab_at) = (Tab::History, now);
            }
            if let Some((n, d)) = deed {
                self.past(ui.ctx(), n, d, now);
            }
        });
    }
}
