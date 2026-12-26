//! The app on a phone: the lists come first, a tap opens a chart, and the market page has its own tabs.
use crate::app::{App, Confirm, Dialog, NameFor, Next, Page, Pick};
use crate::chart::ChartStyle;
use crate::hours::State;
use crate::market::{ago, clip, gauge, mood_color, movers, Mover};
use crate::model::*;
use crate::drawings::{Drawing, Tool};
use crate::store::{Col, Group, FLAGS, SECTION};
use crate::touch;
use crate::theme::Palette;
use crate::watch::{badge, flag_color, logo, To, WatchAct};
use crate::widgets::icon_button;
use eframe::egui::{self, pos2, vec2, Align, Align2, Color32, FontId, Rect, RichText, Sense, Stroke, Ui};
use egui_phosphor::regular as ic;

#[derive(Clone, Copy, PartialEq, Default)]
pub(crate) enum Tab {
    #[default]
    Overview,
    News,
    Calendar,
    Coins,
    Stocks,
}

/// Which movers are on screen.
#[derive(Clone, Copy, PartialEq, Default)]
pub(crate) enum Moving {
    #[default]
    Up,
    Down,
    Trending,
}

/// What people look at first.
pub(crate) const MAIN: [(&str, &str); 6] = [("^GSPC", "S&P 500"), ("^NDX", "Nasdaq 100"), ("GC=F", "Gold"), ("BTC-USD", "Bitcoin"), ("DX-Y.NYB", "US Dollar Index"), ("CL=F", "Crude Oil")];

fn f(size: f32) -> FontId {
    FontId::proportional(size)
}

/// A price as text that can be edited and read back.
fn plain(symbol: &str, p: f64) -> String {
    fmt_price(symbol, p).replace(',', "")
}

/// Reads what `plain` writes, and what people type: 1,234.5 or 600B.
fn price_in(text: &str) -> Option<f64> {
    let t = text.trim().replace([',', ' '], "").to_uppercase();
    let (n, k) = [('T', 1e12), ('B', 1e9), ('M', 1e6), ('K', 1e3)].into_iter().find_map(|(c, k)| Some((t.strip_suffix(c)?, k))).unwrap_or((&t, 1.0));
    n.parse::<f64>().ok().map(|x| x * k).filter(|x| x.is_finite() && *x > 0.0)
}

/// A pill that can be chosen.
fn chip(ui: &mut Ui, pal: &Palette, text: &str, on: bool) -> egui::Response {
    let g = ui.painter().layout_no_wrap(text.into(), f(14.0), if on { pal.on_accent } else { pal.text });
    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 28.0, 36.0), Sense::click());
    let p = ui.painter();
    p.rect_filled(r, 18.0, if on { pal.accent } else { pal.raised });
    gloss(p, r.shrink2(vec2(16.0, 0.0)), if on { 0.5 } else { 0.18 });
    p.galley(r.center() - g.size() / 2.0, g, pal.text);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, text));
    resp
}

/// The shine along the upper edge of glass.
pub(crate) fn gloss(p: &egui::Painter, r: Rect, k: f32) {
    let mut m = egui::Mesh::default();
    let y = r.top() + 0.5;
    for (x, a) in [(r.left(), 0.0), (r.center().x, k), (r.right(), 0.0)] {
        let i = m.vertices.len() as u32;
        m.colored_vertex(pos2(x, y), Color32::WHITE.gamma_multiply(a));
        m.colored_vertex(pos2(x, y + 1.2), Color32::WHITE.gamma_multiply(a * 0.3));
        if i > 0 {
            m.add_triangle(i - 2, i - 1, i);
            m.add_triangle(i - 1, i, i + 1);
        }
    }
    p.add(egui::Shape::mesh(m));
}

fn card(ui: &mut Ui, pal: &Palette, add: impl FnOnce(&mut Ui)) {
    let fill = if pal.glass { pal.panel } else { pal.bg };
    let r = egui::Frame::new().fill(fill).stroke(Stroke::new(1.0_f32, pal.border)).corner_radius(14).inner_margin(egui::Margin::symmetric(12, 10)).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        add(ui);
    });
    gloss(ui.painter(), r.response.rect.shrink2(vec2(16.0, 0.0)), 0.35);
    ui.add_space(10.0);
}

/// A card's title with a way to everything behind it. Returns true on a tap on that.
fn heading(ui: &mut Ui, pal: &Palette, text: &str, more: bool) -> bool {
    let mut hit = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(text).strong().size(16.0));
        if more {
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                let t = RichText::new(format!("See all {}", ic::CARET_RIGHT)).size(13.0).color(pal.accent);
                hit = ui.add(egui::Button::new(t).frame(false).min_size(vec2(60.0, 28.0))).clicked();
            });
        }
    });
    hit
}

impl App {
    /// One page at a time, with the pages along the bottom.
    pub(crate) fn phone_ui(&mut self, ctx: &egui::Context) {
        let pal = self.pal;
        let bar = |x: i8, y: i8| pal.card(x, y);
        let line = !pal.glass;
        let room = ctx.content_rect();
        // Held sideways, the chart gets all the height there is.
        let wide = room.width() > room.height() && self.page == Page::Chart;
        if !wide {
            egui::TopBottomPanel::bottom("pages").show_separator_line(line).frame(bar(4, 3)).exact_height(58.0).show(ctx, |ui| self.page_bar(ui));
        }
        match self.page {
            Page::Chart => {
                egui::TopBottomPanel::top("top").show_separator_line(line).frame(bar(4, 4)).show(ctx, |ui| self.chart_head(ui, wide));
                if self.tools_open {
                    egui::SidePanel::left("tools").show_separator_line(line).frame(bar(4, 6)).exact_width(54.0).resizable(false).show(ctx, |ui| {
                        egui::ScrollArea::vertical().scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| self.tool_bar(ui));
                    });
                }
                egui::CentralPanel::default().frame(egui::Frame::new().inner_margin(if pal.glass { 3 } else { 0 })).show(ctx, |ui| self.charts(ui));
            }
            Page::Watch => {
                egui::CentralPanel::default().frame(bar(10, 8)).show(ctx, |ui| self.lists_page(ui));
            }
            Page::Market => {
                egui::CentralPanel::default().frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(10, 8))).show(ctx, |ui| self.market_page(ui));
            }
        }
    }

    fn page_bar(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        let all = [(Some(Page::Watch), ic::LIST_BULLETS, "Lists"), (Some(Page::Chart), ic::CHART_LINE_UP, "Chart"), (Some(Page::Market), ic::GLOBE_HEMISPHERE_WEST, "Market"), (None, ic::GEAR_SIX, "Settings")];
        let w = ui.available_width() / all.len() as f32;
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.horizontal(|ui| {
            for (page, icon, name) in all {
                let (r, resp) = ui.allocate_exact_size(vec2(w, 50.0), Sense::click());
                let on = page == Some(self.page);
                let c = if on { pal.accent } else { pal.muted };
                if on {
                    let b = Rect::from_center_size(pos2(r.center().x, r.top() + 17.0), vec2(54.0, 29.0));
                    ui.painter().rect_filled(b, 14.5, pal.accent.gamma_multiply(0.18));
                }
                ui.painter().text(pos2(r.center().x, r.top() + 17.0), Align2::CENTER_CENTER, icon, f(22.0), c);
                ui.painter().text(pos2(r.center().x, r.top() + 41.0), Align2::CENTER_CENTER, name, f(11.5), c);
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
                if resp.clicked() {
                    match page {
                        Some(p) => {
                            self.page = p;
                            self.came_from = Page::Watch;
                            self.dialog = None;
                        }
                        None => self.dialog = Some(Dialog::Settings),
                    }
                }
            }
        });
    }

    // ---- lists ----

    fn lists_page(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        ui.horizontal(|ui| {
            ui.label(RichText::new("My lists").strong().size(22.0));
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if icon_button(ui, ic::SLIDERS_HORIZONTAL, 24.0, "List options", false).clicked() {
                    self.dialog = Some(Dialog::List);
                }
                if icon_button(ui, ic::PLUS_CIRCLE, 24.0, "Add a symbol", false).clicked() {
                    self.open_search(Pick::Watch, String::new());
                }
                if icon_button(ui, ic::MAGNIFYING_GLASS, 24.0, "Open any symbol", false).clicked() {
                    self.open_search(Pick::Symbol, String::new());
                }
            });
        });
        ui.add_space(4.0);
        egui::ScrollArea::horizontal().id_salt("chips").scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
            ui.horizontal(|ui| {
                for i in 0..self.store.lists.len() {
                    let name = self.store.lists[i].name.clone();
                    let resp = chip(ui, &pal, &name, i == self.store.list);
                    if resp.clicked() {
                        self.store.list = i;
                    }
                    if resp.long_touched() || resp.secondary_clicked() {
                        self.store.list = i;
                        self.dialog = Some(Dialog::List);
                        crate::platform::buzz();
                    }
                }
                if chip(ui, &pal, &format!("{} New list", ic::PLUS), false).clicked() {
                    self.ask_name(NameFor::NewList, "");
                }
            });
        });
        ui.add_space(6.0);
        self.watch_rows(ui);
    }

    /// The coin's logo, or a round badge with a letter.
    pub(crate) fn face(&mut self, ui: &Ui, r: Rect, symbol: &str) {
        match self.coin_id(symbol).and_then(|id| self.logo(ui.ctx(), id)) {
            Some(t) => logo(ui, r, &t),
            None => badge(ui.painter(), r, symbol),
        }
    }

    /// The options of the open list.
    pub(crate) fn list_ui(&mut self, ui: &mut Ui) -> bool {
        let pal = self.pal;
        let name = self.store.lists[self.store.list].name.clone();
        let mut keep = true;
        if touch::row(ui, ic::PENCIL_SIMPLE, "Rename list", pal.text) {
            self.ask_name(NameFor::RenameList, &name);
            keep = false;
        }
        if touch::row(ui, ic::ROWS, "Add section", pal.text) {
            self.ask_name(NameFor::Section(usize::MAX, true), "");
            keep = false;
        }
        if self.store.lists.len() > 1 && touch::row(ui, ic::TRASH, "Delete list", self.change_color(-1.0)) {
            self.dialog = Some(Dialog::Confirm { text: format!("Delete the watchlist \"{name}\"?"), act: Confirm::DeleteList });
            keep = false;
        }
        let head = |ui: &mut Ui, t: &str| {
            ui.add_space(8.0);
            ui.label(RichText::new(t).size(12.0).color(pal.muted));
        };
        head(ui, "GROUP BY");
        let s = &mut self.store.settings;
        ui.horizontal_wrapped(|ui| {
            for (g, t) in [(None, "Automatic"), (Some(Group::Kind), "Asset type"), (Some(Group::Sections), "My sections"), (Some(Group::Flag), "Color flag"), (Some(Group::Currency), "Currency"), (Some(Group::Sector), "Sector"), (Some(Group::Exchange), "Exchange"), (Some(Group::None), "No groups")] {
                if chip(ui, &pal, t, s.phone_group == g).clicked() {
                    s.phone_group = g;
                }
            }
        });
        if s.phone_group.is_none() {
            ui.label(RichText::new("Groups by type, such as crypto, stocks and currencies. A list with your own sections keeps those.").size(12.5).color(pal.muted));
        }
        head(ui, "SORT BY");
        let w = &mut s.watch;
        ui.horizontal_wrapped(|ui| {
            for (v, t) in [(None, "My own order"), (Some((Col::Symbol, false)), "Name"), (Some((Col::Percent, true)), "Biggest rise"), (Some((Col::Percent, false)), "Biggest fall")] {
                if chip(ui, &pal, t, w.sort == v).clicked() {
                    w.sort = v;
                }
            }
        });
        head(ui, "SHOW FIRST");
        ui.horizontal_wrapped(|ui| {
            for (v, t) in [(false, "Symbol"), (true, "Name")] {
                if chip(ui, &pal, t, w.by_name == v).clicked() {
                    w.by_name = v;
                }
            }
        });
        ui.add_space(4.0);
        ui.checkbox(&mut s.phone_table, "Table with columns");
        if s.phone_table {
            let w = &mut s.watch;
            for (on, n) in [(&mut w.last, "Last"), (&mut w.change, "Change"), (&mut w.percent, "Change %"), (&mut w.volume, "Volume"), (&mut w.extended, "Extended hours"), (&mut w.logo, "Logo")] {
                ui.checkbox(on, n);
            }
        }
        keep
    }

    /// Everything that can be done with a row of the list. Opens with a long press.
    pub(crate) fn asset_ui(&mut self, ui: &mut Ui, symbol: &str) -> bool {
        let pal = self.pal;
        let red = self.change_color(-1.0);
        ui.spacing_mut().item_spacing.y = 2.0;
        let Some(i) = self.store.lists[self.store.list].items.iter().position(|s| s.symbol == symbol) else { return false };
        let s = self.store.lists[self.store.list].items[i].clone();
        if symbol.starts_with(SECTION) {
            if touch::row(ui, ic::PENCIL_SIMPLE, "Rename section", pal.text) {
                self.ask_name(NameFor::Section(i, false), &symbol[SECTION.len()..]);
                return false;
            }
            if touch::row(ui, ic::TRASH, "Remove section, keep its assets", red) {
                self.store.lists[self.store.list].items.remove(i);
                return false;
            }
            return true;
        }
        if touch::row(ui, ic::CHART_LINE_UP, "Open chart", pal.text) {
            self.open_chart(s);
            return false;
        }
        if touch::row(ui, ic::BELL, "Add price alert", pal.text) {
            let text = self.quotes.get(symbol).map_or(String::new(), |q| plain(symbol, q.price));
            self.dialog = Some(Dialog::Alert { sym: s, text });
            return false;
        }
        if touch::row(ui, ic::PLUS_CIRCLE, "Add symbol below", pal.text) {
            self.open_search(Pick::Watch, String::new());
            self.add_after = Some(symbol.into());
            return false;
        }
        if touch::row(ui, ic::ROWS_PLUS_TOP, "Add section above", pal.text) {
            self.ask_name(NameFor::Section(i, true), "");
            return false;
        }
        ui.add_space(8.0);
        let w = ui.available_width();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let now = self.store.flags.get(symbol).copied();
            for k in 0..FLAGS.len() as u8 {
                let (r, resp) = ui.allocate_exact_size(vec2(w / FLAGS.len() as f32, 46.0), Sense::click());
                let c = flag_color(k).unwrap_or(pal.text);
                ui.painter().circle_filled(r.center(), 14.0, c);
                if now == Some(k) {
                    ui.painter().circle_stroke(r.center(), 18.0, Stroke::new(2.0_f32, c));
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, ic::CHECK, f(15.0), Color32::WHITE);
                }
                let name = FLAGS[k as usize].0;
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("{name} flag")));
                if resp.clicked() {
                    // The same colour again takes the flag away.
                    if now == Some(k) {
                        self.store.flags.remove(symbol);
                    } else {
                        self.store.flags.insert(symbol.into(), k);
                    }
                }
            }
        });
        ui.add_space(8.0);
        if self.store.settings.watch.sort.is_some() {
            ui.horizontal(|ui| {
                ui.label(RichText::new("The list is sorted, so rows cannot be moved.").size(13.0).color(pal.muted));
                if ui.add(egui::Button::new(RichText::new("My order").color(pal.accent)).frame(false)).clicked() {
                    self.store.settings.watch.sort = None;
                }
            });
        } else {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for (to, icon, name) in [(To::Top, ic::ARROW_LINE_UP, "To top"), (To::Up, ic::ARROW_UP, "Up"), (To::Down, ic::ARROW_DOWN, "Down"), (To::Bottom, ic::ARROW_LINE_DOWN, "To bottom")] {
                    let can = self.way(i, to).is_some();
                    let (r, resp) = ui.allocate_exact_size(vec2((w - 18.0) / 4.0, 58.0), Sense::click());
                    let c = if can { pal.text } else { pal.muted.gamma_multiply(0.45) };
                    ui.painter().rect_filled(r, 12.0, if resp.is_pointer_button_down_on() && can { pal.accent.gamma_multiply(0.3) } else { pal.raised });
                    ui.painter().text(pos2(r.center().x, r.top() + 21.0), Align2::CENTER_CENTER, icon, f(20.0), c);
                    ui.painter().text(pos2(r.center().x, r.top() + 44.0), Align2::CENTER_CENTER, name, f(12.0), c);
                    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, can, name));
                    if resp.clicked() && can {
                        self.go_to(i, to);
                        // The next buttons would still count with the old place.
                        break;
                    }
                }
            });
        }
        ui.add_space(4.0);
        if touch::row(ui, ic::TRASH, "Remove from list", red) {
            let until = ui.input(|x| x.time) + 6.0;
            let list = &mut self.store.lists[self.store.list];
            // It may have moved just now.
            if let Some(i) = list.items.iter().position(|x| x.symbol == symbol) {
                self.undo = Some((until, list.name.clone(), i, list.items.remove(i)));
            }
            return false;
        }
        true
    }

    /// Prices of a symbol at which a bell rings: the chart, the drawing and the price.
    fn bells(&self, symbol: &str) -> Vec<(usize, u64, f64)> {
        let all = self.store.work.charts.iter().enumerate();
        all.flat_map(|(k, c)| c.drawings.get(symbol).into_iter().flatten().filter(|d| d.alert && d.tool == Tool::HLine).map(move |d| (k, d.id, d.pts[0].1))).collect()
    }

    /// An alert is a horizontal line with its bell on, like one drawn on the chart.
    pub(crate) fn alert_ui(&mut self, ui: &mut Ui, sym: &SymbolRef, text: &mut String) -> bool {
        let pal = self.pal;
        let s = sym.symbol.as_str();
        let now = self.quotes.get(s).map(|q| q.price);
        for (k, id, level) in self.bells(s) {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{}  {}", ic::BELL_RINGING, fmt_price(s, level))).color(pal.accent));
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if icon_button(ui, ic::TRASH, 20.0, "Remove this alert", false).clicked() {
                        if let Some(l) = self.store.work.charts[k].drawings.get_mut(s) {
                            l.retain(|d| d.id != id);
                        }
                    }
                });
            });
        }
        ui.label(RichText::new(now.map_or("Ring when the price reaches".into(), |p| format!("Ring when the price reaches (now {})", fmt_price(s, p)))).color(pal.muted));
        ui.add(egui::TextEdit::singleline(text).hint_text("Price").font(f(20.0)).desired_width(f32::INFINITY).margin(vec2(12.0, 12.0)));
        if let Some(p) = now {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let w = (ui.available_width() - 30.0) / 6.0;
                for d in [-10.0, -5.0, -2.0, 2.0, 5.0, 10.0] {
                    let t = RichText::new(format!("{d:+}%")).size(13.5).color(self.change_color(d));
                    let b = egui::Button::new(t).corner_radius(10);
                    ui.spacing_mut().button_padding.x = 2.0;
                    if ui.add_sized([w, 42.0], b).clicked() {
                        *text = plain(s, p * (1.0 + d / 100.0));
                    }
                }
            });
        }
        ui.label(RichText::new("Rings once, while HChart is open. The price also shows as a line on the chart.").size(12.5).color(pal.muted));
        let level = price_in(text);
        let b = egui::Button::new(RichText::new("Set alert").size(16.0).color(pal.on_accent)).fill(pal.accent).corner_radius(12);
        let done = ui.add_enabled_ui(level.is_some(), |ui| ui.add_sized([ui.available_width(), 48.0], b).clicked()).inner;
        let Some(level) = level.filter(|_| done) else { return true };
        let look = self.store.settings.look.clone();
        let c = self.chart();
        let id = c.take_id();
        let line = Drawing { id, alert: true, ..Drawing::new(Tool::HLine, look, (crate::data::now() as f64, level)) };
        c.drawings.entry(s.into()).or_default().push(line);
        let ctx = ui.ctx().clone();
        self.toast(&ctx, format!("Alert set: {} at {}", sym.name, fmt_price(s, level)), 4.0);
        false
    }

    /// A row with room for a finger.
    pub(crate) fn phone_item(&mut self, ui: &mut Ui, i: usize, act: &mut Option<WatchAct>) {
        let pal = self.pal;
        let by_name = self.store.settings.watch.by_name;
        let s = self.store.lists[self.store.list].items[i].clone();
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 62.0), Sense::click());
        if resp.is_pointer_button_down_on() {
            ui.painter().rect_filled(r, 10.0, pal.raised);
        }
        let b = Rect::from_center_size(pos2(r.left() + 24.0, r.center().y), vec2(36.0, 36.0));
        self.face(ui, b, &s.symbol);
        self.flag_mark(ui, r, &s.symbol);
        let q = self.quotes.get(&s.symbol).cloned();
        let state = crate::hours::status(&s.symbol, self.infos.get(&s.symbol), q.as_ref(), chrono::Utc::now().timestamp());
        let p = ui.painter();
        let left = r.left() + 54.0;
        let names = p.with_clip_rect(Rect::from_min_max(r.min, pos2(r.right() - 112.0, r.bottom())));
        let tick = ticker(&s.symbol);
        let (top, low) = if by_name { (&s.name, &tick) } else { (&tick, &s.name) };
        names.text(pos2(left, r.top() + 21.0), Align2::LEFT_CENTER, top, f(16.0), pal.text);
        let mut x = left;
        if let Some(st) = &state {
            let c = match st.state {
                State::Open => self.change_color(1.0),
                State::Extended => Color32::from_rgb(255, 170, 40),
                State::Closed => pal.muted.gamma_multiply(0.5),
            };
            p.circle_filled(pos2(x + 3.0, r.top() + 42.0), 3.0, c);
            x += 11.0;
        }
        let g = clip(ui, low, 12.5, r.right() - 112.0 - x, 1, pal.muted);
        p.galley(pos2(x, r.top() + 42.0 - g.size().y / 2.0), g, pal.muted);
        let right = r.right() - 8.0;
        match &q {
            Some(q) => {
                let points = crate::watch::in_points(&s.symbol);
                let d = crate::watch::change(q);
                // The price lights up for a moment when it changes.
                let now = ui.input(|i| i.time);
                let lit = self.flash.get(&s.symbol).filter(|f| now - f.0 < 0.6).map(|f| f.1);
                let c = lit.map_or(pal.text, |up| self.change_color(if up { 1.0 } else { -1.0 }));
                p.text(pos2(right, r.top() + 20.0), Align2::RIGHT_CENTER, fmt_price(&s.symbol, q.price) + if points { "%" } else { "" }, f(16.0), c);
                let t = if points { format!("{d:+.2}") } else { format!("{:+.2}%", crate::watch::percent(q)) };
                self.pill(p, pos2(right, r.top() + 43.0), &t, d);
            }
            None => {
                p.text(pos2(right, r.center().y), Align2::RIGHT_CENTER, "...", f(15.0), pal.muted);
            }
        }
        p.hline(left..=r.right(), r.bottom(), Stroke::new(1.0_f32, pal.border.gamma_multiply(0.6)));
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &s.name));
        self.item_menu(&resp, i, act);
        if resp.clicked() && act.is_none() {
            *act = Some(WatchAct::Open(i));
        }
    }

    /// A change on a tinted background, ending at `right`.
    fn pill(&self, p: &egui::Painter, right: egui::Pos2, text: &str, d: f64) {
        let c = self.change_color(d);
        let g = p.layout_no_wrap(text.into(), f(12.5), c);
        let r = Rect::from_min_max(right - vec2(g.size().x + 14.0, 10.0), right + vec2(0.0, 10.0));
        p.rect_filled(r, 7.0, c.gamma_multiply(0.16));
        p.galley(pos2(r.left() + 7.0, r.center().y - g.size().y / 2.0), g, c);
    }

    // ---- chart ----

    fn chart_head(&mut self, ui: &mut Ui, wide: bool) {
        let pal = self.pal;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if icon_button(ui, ic::ARROW_LEFT, 22.0, "Back", false).clicked() {
                self.page = self.came_from;
            }
            let name = self.chart().sym.name.clone();
            let room = ui.available_width() - if wide { 560.0 } else { 128.0 };
            let mut job = egui::text::LayoutJob::simple_singleline(name, f(17.0), pal.text);
            job.wrap = egui::text::TextWrapping::truncate_at_width(room.max(80.0) - 22.0);
            let g = ui.painter().layout_job(job);
            let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 26.0, 34.0), Sense::click());
            ui.painter().text(pos2(r.right() - 2.0, r.center().y), Align2::RIGHT_CENTER, ic::CARET_DOWN, f(13.0), pal.muted);
            ui.painter().galley(pos2(r.left() + 4.0, r.center().y - g.size().y / 2.0), g, pal.text);
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Change symbol"));
            if resp.clicked() {
                self.open_search(Pick::Symbol, String::new());
            }
            if wide {
                self.timeframes(ui, 40.0);
            }
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                if icon_button(ui, ic::DOTS_THREE_OUTLINE, 22.0, "More", false).clicked() {
                    self.dialog = Some(Dialog::More);
                }
                if icon_button(ui, ic::FUNCTION, 22.0, "Indicators", false).clicked() {
                    self.dialog = Some(Dialog::Indicators);
                }
                if icon_button(ui, ic::PENCIL_SIMPLE_LINE, 22.0, "Drawing tools", self.tools_open).clicked() {
                    self.tools_open = !self.tools_open;
                    self.tool = None;
                }
            });
        });
        if !wide {
            let w = ui.available_width() / Tf::ALL.len() as f32;
            ui.horizontal(|ui| self.timeframes(ui, w));
        }
    }

    fn timeframes(&mut self, ui: &mut Ui, w: f32) {
        let pal = self.pal;
        ui.spacing_mut().item_spacing.x = 0.0;
        for tf in Tf::ALL {
            let (r, resp) = ui.allocate_exact_size(vec2(w, 32.0), Sense::click());
            let on = self.chart().tf == tf;
            if on {
                ui.painter().rect_filled(r.shrink2(vec2(2.0, 2.0)), 8.0, pal.accent);
            }
            ui.painter().text(r.center(), Align2::CENTER_CENTER, tf.label(), f(13.5), if on { pal.on_accent } else { pal.text });
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tf.label()));
            if resp.clicked() {
                self.chart().set_tf(tf);
            }
        }
    }

    /// Everything else a chart can do, as large buttons.
    pub(crate) fn more_ui(&mut self, ui: &mut Ui) -> bool {
        let pal = self.pal;
        let ctx = ui.ctx().clone();
        let mut keep = true;
        let full = ctx.content_rect().size();
        let w = (full.x - 34.0).min(440.0);
        ui.set_min_width(w);
        let tile = |ui: &mut Ui, icon: &str, name: &str, on: bool| {
            let (r, resp) = ui.allocate_exact_size(vec2((w - 20.0) / 4.0, 62.0), Sense::click());
            let c = if on { pal.on_accent } else { pal.text };
            ui.painter().rect_filled(r, 12.0, if on { pal.accent } else { pal.raised });
            gloss(ui.painter(), r.shrink2(vec2(10.0, 0.0)), 0.25);
            ui.painter().text(pos2(r.center().x, r.top() + 23.0), Align2::CENTER_CENTER, icon, f(21.0), c);
            ui.painter().text(pos2(r.center().x, r.top() + 47.0), Align2::CENTER_CENTER, name, f(11.5), c);
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
            resp.clicked()
        };
        let head = |ui: &mut Ui, t: &str| {
            ui.add_space(6.0);
            ui.label(RichText::new(t).size(11.0).color(pal.muted));
        };
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            head(ui, "CHART");
            ui.horizontal_wrapped(|ui| {
                let style = self.chart().style;
                for (s, n) in ChartStyle::ALL {
                    if ui.add(egui::Button::selectable(style == s, n).min_size(vec2(0.0, 32.0))).clicked() {
                        self.chart().style = s;
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                let c = self.chart();
                let (log, hide, fed, draw) = (c.log, c.hide_indicators, c.fed_marks, c.hide_drawings);
                if tile(ui, ic::PLUS_MINUS, "Compare", false) {
                    self.open_search(Pick::Compare, String::new());
                    keep = false;
                }
                if tile(ui, ic::CHART_LINE, "Log scale", log) {
                    self.chart().log = !log;
                }
                if tile(ui, ic::BANK, "Fed rates", fed) {
                    self.chart().fed_marks = !fed;
                }
                if tile(ui, ic::CAMERA, "Picture", false) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::new("picture")));
                    keep = false;
                }
                if tile(ui, if hide { ic::EYE_SLASH } else { ic::EYE }, "Indicators", hide) {
                    self.chart().hide_indicators = !hide;
                }
                if tile(ui, if draw { ic::EYE_SLASH } else { ic::EYE }, "Drawings", draw) {
                    self.chart().hide_drawings = !draw;
                }
                for (icon, name, back) in [(ic::ARROW_U_UP_LEFT, "Undo", true), (ic::ARROW_U_UP_RIGHT, "Redo", false)] {
                    if tile(ui, icon, name, false) {
                        let a = self.store.work.active;
                        if let Some(rt) = self.rts.get_mut(a) {
                            rt.step(&mut self.store.work.charts[a], back);
                        }
                    }
                }
            });
            head(ui, "SAVED CHARTS");
            ui.horizontal_wrapped(|ui| {
                if tile(ui, ic::FLOPPY_DISK, "Save", false) {
                    keep = false;
                    self.save_chart(&ctx, None);
                }
                if tile(ui, ic::COPY, "Save as", false) {
                    keep = false;
                    self.ask_name(NameFor::SaveAs, "");
                }
                if tile(ui, ic::FILE_PLUS, "New", false) {
                    keep = false;
                    self.go(Next::New, true);
                }
                if tile(ui, ic::FOLDER_OPEN, "Open", false) {
                    keep = false;
                    self.dialog = Some(Dialog::Charts);
                }
            });
            ui.checkbox(&mut self.store.settings.autosave, "Save changes to a saved chart by itself");
            head(ui, "CHARTS ON SCREEN");
            self.layout_menu(ui);
            self.pick_menu(ui);
            ui.add_space(4.0);
            if ui.button(format!("{}  About HChart", ic::INFO)).clicked() {
                keep = false;
                self.dialog = Some(Dialog::About);
            }
        });
        keep
    }

    // ---- market ----

    fn market_page(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        ui.label(RichText::new("Market").strong().size(22.0));
        ui.add_space(4.0);
        egui::ScrollArea::horizontal().id_salt("tabs").scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
            ui.horizontal(|ui| {
                for (t, n) in [(Tab::Overview, "Overview"), (Tab::News, "News"), (Tab::Coins, "Coins"), (Tab::Stocks, "Stocks"), (Tab::Calendar, "Calendar")] {
                    if chip(ui, &pal, n, self.market_tab == t).clicked() {
                        self.market_tab = t;
                    }
                }
            });
        });
        ui.add_space(8.0);
        let tab = self.market_tab;
        egui::ScrollArea::vertical().id_salt(("market", tab as u8)).auto_shrink([false, false]).show(ui, |ui| match tab {
            Tab::Overview => self.overview(ui),
            Tab::News => card(ui, &pal, |ui| self.news_rows(ui, 60)),
            Tab::Calendar => card(ui, &pal, |ui| self.event_rows(ui, 100)),
            Tab::Coins | Tab::Stocks => {
                let coins = tab == Tab::Coins;
                if !coins && self.moving == Moving::Trending {
                    self.moving = Moving::Up;
                }
                ui.horizontal(|ui| {
                    for (m, n) in [(Moving::Up, "Gainers"), (Moving::Down, "Losers"), (Moving::Trending, "Trending")] {
                        if (coins || m != Moving::Trending) && ui.add(egui::Button::selectable(self.moving == m, RichText::new(n).size(14.0)).min_size(vec2(84.0, 34.0))).clicked() {
                            self.moving = m;
                        }
                    }
                });
                ui.add_space(4.0);
                let m = self.moving;
                card(ui, &pal, |ui| self.mover_rows(ui, m, coins, 50));
            }
        });
    }

    fn overview(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        card(ui, &pal, |ui| self.mood_phone(ui));
        card(ui, &pal, |ui| {
            heading(ui, &pal, "Main markets", false);
            let w = (ui.available_width() - 8.0) / 2.0;
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            for two in MAIN.chunks(2) {
                ui.horizontal(|ui| {
                    for (s, n) in two {
                        let (r, resp) = ui.allocate_exact_size(vec2(w, 58.0), Sense::click());
                        let p = ui.painter().with_clip_rect(r);
                        p.rect_filled(r, 10.0, pal.raised);
                        gloss(&p, r.shrink2(vec2(10.0, 0.0)), 0.25);
                        p.text(r.min + vec2(10.0, 17.0), Align2::LEFT_CENTER, n, f(12.5), pal.muted);
                        if let Some(q) = self.quotes.get(*s) {
                            p.text(r.min + vec2(10.0, 40.0), Align2::LEFT_CENTER, fmt_price(s, q.price), f(15.0), pal.text);
                            p.text(pos2(r.right() - 10.0, r.top() + 40.0), Align2::RIGHT_CENTER, format!("{:+.2}%", crate::watch::percent(q)), f(12.5), self.change_color(crate::watch::change(q)));
                        }
                        if resp.clicked() {
                            self.open_chart(SymbolRef::new(s, n));
                        }
                    }
                });
            }
        });
        for (which, title) in [(Moving::Up, "Coins that gained most"), (Moving::Down, "Coins that lost most"), (Moving::Trending, "Coins people look up")] {
            card(ui, &pal, |ui| {
                if heading(ui, &pal, title, true) {
                    (self.market_tab, self.moving) = (Tab::Coins, which);
                }
                self.mover_rows(ui, which, true, 3);
            });
        }
        card(ui, &pal, |ui| {
            if heading(ui, &pal, "Next events", true) {
                self.market_tab = Tab::Calendar;
            }
            self.event_rows(ui, 3);
        });
        card(ui, &pal, |ui| {
            if heading(ui, &pal, "Top news", true) {
                self.market_tab = Tab::News;
            }
            self.news_rows(ui, 4);
        });
    }

    fn waiting(&self, ui: &mut Ui, failed: bool) {
        ui.add_space(6.0);
        ui.label(RichText::new(if failed { "Not available right now. Trying again soon." } else { "Loading..." }).color(self.pal.muted));
    }

    fn mood_phone(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        heading(ui, &pal, "Crypto fear & greed", false);
        let m = self.market.mood.clone();
        if m.is_empty() {
            return self.waiting(ui, self.market.failed[0]);
        }
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 126.0), Sense::hover());
        let left = Rect::from_min_max(r.min, pos2(r.left() + r.width() * 0.56, r.bottom()));
        gauge(ui.painter(), left, m[0].1, &pal);
        let (a, b) = (left.right() + 14.0, r.right() - 4.0);
        for (k, (i, n)) in [(1, "Yesterday"), (7, "Last week"), (30, "Last month")].into_iter().enumerate() {
            let y = r.top() + 20.0 + 34.0 * k as f32;
            ui.painter().text(pos2(a, y), Align2::LEFT_CENTER, n, f(13.0), pal.muted);
            if let Some(x) = m.get(i) {
                ui.painter().text(pos2(b, y), Align2::RIGHT_CENTER, x.1, f(15.0), mood_color(x.1 as f32));
            }
        }
        if let Some(q) = self.quotes.get("^VIX") {
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
            let feel = match q.price {
                x if x < 15.0 => "calm",
                x if x < 20.0 => "normal",
                x if x < 30.0 => "nervous",
                _ => "fear",
            };
            ui.painter().hline(r.x_range(), r.top(), Stroke::new(1.0_f32, pal.border));
            ui.painter().text(r.left_center(), Align2::LEFT_CENTER, format!("Stocks (VIX): {feel}"), f(13.0), pal.muted);
            ui.painter().text(r.right_center() - vec2(4.0, 0.0), Align2::RIGHT_CENTER, format!("{:.2}  {:+.1}%  {}", q.price, crate::watch::percent(q), ic::CARET_RIGHT), f(13.5), pal.text);
            if resp.clicked() {
                self.open_chart(SymbolRef::new("^VIX", "Volatility Index (VIX)"));
            }
        }
    }

    fn mover_rows(&mut self, ui: &mut Ui, m: Moving, coins: bool, most: usize) {
        let pal = self.pal;
        let (list, failed): (Vec<Mover>, bool) = match m {
            Moving::Trending => (self.trending_list(), self.market.failed[3]),
            _ if coins => (movers(&self.coins, m == Moving::Up), self.coins_failed),
            _ => (self.market.stocks[(m == Moving::Down) as usize].clone(), self.market.failed[4]),
        };
        if list.is_empty() {
            return self.waiting(ui, failed);
        }
        let mut open = None;
        ui.spacing_mut().item_spacing.y = 0.0;
        for m in list.iter().take(most) {
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 54.0), Sense::click());
            if resp.is_pointer_button_down_on() {
                ui.painter().rect_filled(r, 10.0, pal.raised);
            }
            let b = Rect::from_center_size(pos2(r.left() + 17.0, r.center().y), vec2(30.0, 30.0));
            match m.coin.and_then(|id| self.logo(ui.ctx(), id)) {
                Some(t) => logo(ui, b, &t),
                None => badge(ui.painter(), b, &m.symbol),
            }
            let p = ui.painter();
            let names = p.with_clip_rect(Rect::from_min_max(r.min, pos2(r.right() - 104.0, r.bottom())));
            names.text(pos2(r.left() + 43.0, r.top() + 18.0), Align2::LEFT_CENTER, &m.symbol, f(15.0), pal.text);
            names.text(pos2(r.left() + 43.0, r.top() + 37.0), Align2::LEFT_CENTER, &m.name, f(12.0), pal.muted);
            p.text(pos2(r.right() - 2.0, r.top() + 17.0), Align2::RIGHT_CENTER, fmt_price(&m.symbol, m.price), f(14.5), pal.text);
            self.pill(p, pos2(r.right() - 2.0, r.top() + 38.0), &format!("{:+.2}%", m.change), m.change);
            if resp.clicked() {
                open = Some(m.clone());
            }
        }
        if let Some(m) = open {
            if coins {
                self.feed.find_coin(&m.symbol, &m.name, m.coin, m.price);
                let ctx = ui.ctx().clone();
                self.toast(&ctx, format!("Opening {}...", m.name), 2.0);
            } else {
                self.open_chart(SymbolRef::new(&m.symbol, &m.name));
            }
        }
    }

    fn event_rows(&mut self, ui: &mut Ui, most: usize) {
        let pal = self.pal;
        if self.market.events.is_empty() {
            return self.waiting(ui, self.market.failed[2]);
        }
        let now = crate::data::now();
        let (ahead, past): (Vec<_>, Vec<_>) = self.market.events.iter().partition(|e| e.t > now - 3600);
        if ahead.is_empty() {
            ui.label(RichText::new("Nothing more this week").color(pal.muted));
        }
        // The calendar also lists what has passed, below.
        let past = past.into_iter().rev().take(if most > 10 { most } else { 0 });
        let mut day = String::new();
        for e in ahead.into_iter().take(most).chain(past) {
            let Some(d) = chrono::DateTime::from_timestamp(e.t, 0).map(|d| d.with_timezone(&chrono::Local)) else { continue };
            let this = d.format("%A, %-d %B").to_string();
            if this != day {
                ui.add_space(6.0);
                ui.label(RichText::new(&this).size(12.5).strong().color(pal.muted));
                day = this;
            }
            let dim = if e.t > now - 3600 { 1.0 } else { 0.55 };
            let g = clip(ui, &e.title, 14.5, ui.available_width() - 66.0, 2, pal.text.gamma_multiply(dim));
            let h = g.size().y + 30.0;
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
            let dot = if e.high { Color32::from_rgb(226, 68, 62) } else { Color32::from_rgb(238, 150, 58) };
            let p = ui.painter();
            p.rect_filled(Rect::from_min_size(r.min + vec2(0.0, 6.0), vec2(3.0, h - 12.0)), 1.5, dot.gamma_multiply(dim));
            p.text(pos2(r.left() + 12.0, r.top() + 14.0), Align2::LEFT_CENTER, d.format("%H:%M").to_string(), f(13.5), pal.text.gamma_multiply(dim));
            p.text(pos2(r.left() + 12.0, r.top() + 32.0), Align2::LEFT_CENTER, &e.country, f(12.0), pal.muted);
            let low = pos2(r.left() + 62.0, r.top() + g.size().y + 16.0);
            p.galley(pos2(r.left() + 62.0, r.top() + 5.0), g, pal.text);
            let or = |s: &str| if s.is_empty() { "–".to_string() } else { s.to_string() };
            p.text(low, Align2::LEFT_CENTER, format!("Forecast {}   Previous {}", or(&e.forecast), or(&e.previous)), f(12.0), pal.muted);
        }
    }

    fn news_rows(&mut self, ui: &mut Ui, most: usize) {
        let pal = self.pal;
        if self.market.news.is_empty() {
            return self.waiting(ui, self.market.failed[1]);
        }
        ui.spacing_mut().item_spacing.y = 0.0;
        for (i, n) in self.market.news.iter().take(most).enumerate() {
            let g = clip(ui, &n.title, 15.0, ui.available_width() - 4.0, 3, pal.text);
            let h = g.size().y;
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h + 38.0), Sense::click());
            if resp.is_pointer_button_down_on() {
                ui.painter().rect_filled(r, 8.0, pal.raised);
            }
            if i > 0 {
                ui.painter().hline(r.x_range(), r.top(), Stroke::new(1.0_f32, pal.border));
            }
            ui.painter().galley(r.min + vec2(2.0, 10.0), g, pal.text);
            ui.painter().text(pos2(r.left() + 2.0, r.top() + h + 21.0), Align2::LEFT_CENTER, format!("{}  ·  {}", n.source, ago(n.t)), f(12.0), pal.muted);
            if resp.clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(&n.url));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prices_can_be_typed_and_read_back() {
        assert_eq!(plain("GC=F", 3646.7), "3646.70");
        assert_eq!(price_in(&plain(TOTAL3, 597.83e9)), Some(597.83e9));
        assert_eq!(price_in(" 1,234.5 "), Some(1234.5));
        assert!(["", "0", "-5", "abc", "inf", "NaN"].iter().all(|t| price_in(t).is_none()));
    }
}
