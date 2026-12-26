//! The watchlist: a table or a simple list, with groups, columns, logos and sorting.
use crate::app::{App, Confirm, Dialog, NameFor, Pick};
use crate::data::Quote;
use crate::model::*;
use crate::store::{Col, Group, WatchView, FLAGS, SECTION};
use crate::touch::{self, touch};
use crate::widgets::icon_button;
use eframe::egui::{self, pos2, vec2, Align, Align2, Color32, FontId, Id, Rect, RichText, Sense, Stroke, Ui};
use egui_phosphor::regular as ic;

/// Some rows of a list under one heading.
struct Part {
    title: String,
    /// What folding remembers.
    key: String,
    /// The place of a custom section in the list.
    at: Option<usize>,
    members: Vec<usize>,
}

/// Where a row can go within its part of the list.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum To {
    Top,
    Up,
    Down,
    Bottom,
}

/// The place in front of which row `i` has to go. `members` is its part of the list; with `n`, the
/// length of the whole list, it may also step over the edge into the next part.
fn target(members: &[usize], i: usize, n: Option<usize>, to: To) -> Option<usize> {
    let k = members.iter().position(|m| *m == i)?;
    let last = members.len() - 1;
    match to {
        To::Top | To::Up if k > 0 => Some(if to == To::Top { members[0] } else { members[k - 1] }),
        To::Bottom | To::Down if k < last => Some(if to == To::Bottom { members[last] } else { members[k + 1] } + 1),
        To::Up if n.is_some() && i > 0 => Some(i - 1),
        To::Down if n.is_some_and(|n| i + 1 < n) => Some(i + 2),
        _ => None,
    }
}

/// Put row `a` in front of row `b`.
fn put(items: &mut Vec<SymbolRef>, a: usize, b: usize) {
    if a < items.len() {
        let s = items.remove(a);
        let b = if b > a { b - 1 } else { b };
        items.insert(b.min(items.len()), s);
    }
}

pub fn flag_color(f: u8) -> Option<Color32> {
    FLAGS.get(f as usize).map(|f| Color32::from_rgb(f.1[0], f.1[1], f.1[2]))
}

enum Row {
    /// Title, key for folding, number of symbols, and the place of a custom section in the list.
    Head(String, String, usize, Option<usize>),
    Item(usize),
}

/// Colour and letter of the badge of a symbol without a logo.
pub fn badge_of(symbol: &str) -> ([u8; 3], String) {
    const COLORS: [[u8; 3]; 8] = [[41, 98, 255], [0, 137, 123], [124, 77, 255], [216, 67, 21], [194, 24, 91], [2, 119, 189], [85, 139, 47], [109, 76, 65]];
    match symbol {
        s if s.starts_with(GRAM) => ([201, 150, 20], "g".to_string()),
        "GC=F" => ([201, 150, 20], "Au".into()),
        "SI=F" => ([120, 130, 145], "Ag".into()),
        TOTAL3 => ([57, 73, 171], "T3".into()),
        FED => ([46, 92, 60], "%".into()),
        s => {
            let t = s.trim_start_matches(|c: char| !c.is_alphanumeric());
            let n = t.bytes().fold(7usize, |h, b| h.wrapping_mul(31).wrapping_add(b as usize));
            (COLORS[n % 8], t.chars().take(1).collect())
        }
    }
}

pub fn badge(p: &egui::Painter, r: Rect, symbol: &str) {
    let (c, t) = badge_of(symbol);
    p.circle_filled(r.center(), r.width() / 2.0, Color32::from_rgb(c[0], c[1], c[2]));
    let size = r.width() * if t.len() > 1 { 0.5 } else { 0.6 };
    p.text(r.center(), Align2::CENTER_CENTER, t, FontId::proportional(size), Color32::WHITE);
}

pub fn logo(ui: &Ui, r: Rect, t: &egui::TextureHandle) {
    // Some logos are dark shapes on nothing, which would vanish on a dark background.
    ui.painter().circle_filled(r.center(), r.width() / 2.0, Color32::from_gray(245));
    egui::Image::new(t).corner_radius((r.width() / 2.0) as u8).paint_at(ui, r);
}

pub(crate) fn change(q: &Quote) -> f64 {
    q.price - q.prev
}

pub(crate) fn percent(q: &Quote) -> f64 {
    if q.prev != 0.0 {
        change(q) / q.prev * 100.0
    } else {
        0.0
    }
}

/// Rates and shares of a whole: points say more than percent of percent.
pub(crate) fn in_points(symbol: &str) -> bool {
    symbol == FED || symbol == BTC_DOM
}

fn columns(v: &WatchView) -> Vec<(Col, &'static str, f32)> {
    let all = [(v.last, Col::Last, "Last", 76.0), (v.change, Col::Change, "Chg", 66.0), (v.percent, Col::Percent, "Chg%", 58.0), (v.volume, Col::Volume, "Vol", 62.0), (v.extended, Col::Extended, "Ext", 72.0)];
    all.into_iter().filter(|c| c.0).map(|c| (c.1, c.2, c.3)).collect()
}

/// Width below which the table would cut off prices.
pub fn least_width(v: &WatchView) -> f32 {
    if v.table {
        132.0 + columns(v).iter().map(|c| c.2).sum::<f32>()
    } else {
        190.0
    }
}

impl App {
    pub fn change_color(&self, d: f64) -> Color32 {
        let s = &self.store.settings;
        let c = if d > 0.0 { s.up } else { s.down };
        if d == 0.0 {
            self.pal.muted
        } else {
            Color32::from_rgb(c[0], c[1], c[2])
        }
    }

    /// The coin logo, once it has arrived.
    pub fn logo(&mut self, ctx: &egui::Context, id: u32) -> Option<egui::TextureHandle> {
        let _ = ctx;
        match self.logos.get(&id) {
            Some(t) => t.clone(),
            None => {
                self.logos.insert(id, None);
                self.feed.logo(id);
                None
            }
        }
    }

    /// CoinMarketCap's number of the coin behind a symbol.
    pub(crate) fn coin_id(&self, symbol: &str) -> Option<u32> {
        crate::widget::coin_of(&self.coins, symbol)
    }

    fn group_of(&self, symbol: &str) -> String {
        let info = self.infos.get(symbol);
        let own = |x: &str| Some(x.to_string());
        let s = match self.grouping() {
            Group::Flag => self.store.flags.get(symbol).and_then(|f| FLAGS.get(*f as usize)).map(|f| f.0.to_string()),
            Group::Currency if symbol.starts_with(GRAM) => own(&symbol[GRAM.len()..]),
            Group::Currency if symbol == TOTAL3 => own("USD"),
            Group::Currency => info.map(|i| i.currency.clone()),
            Group::Kind => own(asset_type(symbol, info.map_or("", |i| &i.kind))),
            Group::Exchange if symbol == BTC_DOM || symbol == TOTAL3 => own("CoinMarketCap"),
            Group::Exchange if symbol == FED => own("New York Fed"),
            Group::Exchange if symbol.starts_with(GRAM) => own("COMEX"),
            Group::Exchange => info.map(|i| i.exchange.clone()),
            _ => self.sectors.get(symbol).cloned(),
        };
        s.filter(|s| !s.is_empty()).unwrap_or_else(|| "Other".into())
    }

    /// What the open list is grouped by.
    pub(crate) fn grouping(&self) -> Group {
        let s = &self.store.settings;
        if !self.phone {
            return s.watch.group;
        }
        let own = self.store.lists[self.store.list].has_sections();
        s.phone_group.unwrap_or(if own { Group::Sections } else { Group::Kind })
    }

    /// The open list with its groups in the order of the screen, folded ones included.
    fn parts(&self) -> Vec<Part> {
        let v = &self.store.settings.watch;
        let by = self.grouping();
        let list = &self.store.lists[self.store.list];
        let items = &list.items;
        let part = |title: &str, key: &str, at| Part { title: title.into(), key: key.into(), at, members: vec![] };
        let mut groups = vec![part("", "", None)];
        for (i, s) in items.iter().enumerate() {
            let head = s.symbol.strip_prefix(SECTION);
            match (by, head) {
                (Group::Sections, Some(t)) => groups.push(part(t, &s.symbol, Some(i))),
                (_, Some(_)) => {}
                (Group::None | Group::Sections, None) => groups.last_mut().unwrap().members.push(i),
                _ => {
                    let g = self.group_of(&s.symbol);
                    match groups.iter_mut().find(|x| x.title == g) {
                        Some(x) => x.members.push(i),
                        None => groups.push(Part { members: vec![i], ..part(&g, &g, None) }),
                    }
                }
            }
        }
        if !matches!(by, Group::None | Group::Sections) {
            let known = |t: &str| match by {
                Group::Flag => FLAGS.iter().position(|f| f.0 == t),
                Group::Kind => TYPES.iter().position(|x| *x == t),
                _ => None,
            };
            groups.sort_by_key(|g| (g.title == "Other", known(&g.title), g.title.to_lowercase()));
        }
        for Part { members, .. } in &mut groups {
            if let Some((col, desc)) = v.sort {
                let label = |i: usize| if v.by_name { items[i].name.to_lowercase() } else { ticker(&items[i].symbol).to_lowercase() };
                let num = |i: usize| -> Option<f64> {
                    let q = self.quotes.get(&items[i].symbol)?;
                    match col {
                        Col::Last => Some(q.price),
                        Col::Change => Some(change(q)),
                        Col::Percent => Some(percent(q)),
                        Col::Volume => q.vol,
                        _ => q.ext,
                    }
                };
                members.sort_by(|&a, &b| {
                    if col == Col::Symbol {
                        let o = label(a).cmp(&label(b));
                        return if desc { o.reverse() } else { o };
                    }
                    // Rows without a value stay at the end either way.
                    match (num(a), num(b)) {
                        (Some(x), Some(y)) if desc => y.total_cmp(&x),
                        (Some(x), Some(y)) => x.total_cmp(&y),
                        (x, y) => y.is_some().cmp(&x.is_some()),
                    }
                });
            }
        }
        groups
    }

    fn rows(&mut self) -> Vec<Row> {
        let mut rows = vec![];
        let list = &self.store.lists[self.store.list];
        for Part { title, key, at, members } in self.parts() {
            if !title.is_empty() {
                rows.push(Row::Head(title, key.clone(), members.len(), at));
            }
            if key.is_empty() || !list.closed.contains(&key) {
                rows.extend(members.into_iter().map(Row::Item));
            }
        }
        if self.grouping() == Group::Sector {
            let items = &list.items;
            // Only companies have a sector, and it is not part of the price data.
            let ask: Vec<String> = items.iter().filter(|s| self.infos.get(&s.symbol).is_some_and(|i| i.kind == "Stocks") && !self.sectors.contains_key(&s.symbol)).map(|s| s.symbol.clone()).collect();
            for s in ask {
                self.feed.sector(&s);
                self.sectors.insert(s, String::new());
            }
        }
        rows
    }

    /// The open list as it looks on screen, with its headings turned into sections. Nothing when it
    /// has sections of its own already.
    pub(crate) fn arranged(&self) -> Option<Vec<SymbolRef>> {
        let list = &self.store.lists[self.store.list];
        // On a computer, a list without groups keeps its order.
        if list.has_sections() || (!self.phone && matches!(self.grouping(), Group::None | Group::Sections)) {
            return None;
        }
        let head = |p: &Part| (!p.title.is_empty()).then(|| SymbolRef::new(&format!("{SECTION}{}", p.title), &p.title));
        Some(self.parts().iter().flat_map(|p| head(p).into_iter().chain(p.members.iter().map(|i| list.items[*i].clone()))).collect())
    }

    /// Where a symbol of the open list would go, if it can.
    pub(crate) fn way(&self, i: usize, to: To) -> Option<usize> {
        if self.store.settings.watch.sort.is_some() {
            return None;
        }
        let n = matches!(self.grouping(), Group::Sections).then(|| self.store.lists[self.store.list].items.len());
        self.parts().iter().find(|p| p.members.contains(&i)).and_then(|p| target(&p.members, i, n, to))
    }

    pub(crate) fn go_to(&mut self, i: usize, to: To) {
        if let Some(b) = self.way(i, to) {
            put(&mut self.store.lists[self.store.list].items, i, b);
        }
    }

    pub(crate) fn watch_menu(&mut self, ui: &mut Ui) {
        let head = |ui: &mut Ui, t: &str| {
            ui.separator();
            ui.label(RichText::new(t).size(10.5).color(self.pal.muted));
        };
        ui.set_min_width(190.0);
        ui.checkbox(&mut self.store.settings.watch.table, "Table view");
        let table = self.store.settings.watch.table;
        let v = &mut self.store.settings.watch;
        head(ui, "GROUP BY");
        ui.with_layout(egui::Layout::top_down_justified(Align::LEFT), |ui| {
            for (g, n) in Group::ALL {
                if ui.add(egui::Button::selectable(v.group == g, n)).clicked() {
                    v.group = g;
                }
            }
        });
        head(ui, "CUSTOMIZE COLUMNS");
        for (on, n) in [(&mut v.last, "Last"), (&mut v.change, "Change"), (&mut v.percent, "Change %"), (&mut v.volume, "Volume"), (&mut v.extended, "Extended hours")] {
            ui.add_enabled(table, egui::Checkbox::new(on, n));
        }
        head(ui, "SYMBOL DISPLAY");
        ui.checkbox(&mut v.logo, "Logo");
        ui.radio_value(&mut v.by_name, false, "Symbol");
        ui.radio_value(&mut v.by_name, true, "Name");
        if v.sort.is_some() {
            ui.separator();
            if ui.button("Back to my own order").clicked() {
                v.sort = None;
            }
        }
    }

    pub fn watchlist(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if icon_button(ui, ic::CARET_RIGHT, 14.0, "Hide the watchlist", false).clicked() {
                self.store.settings.show_watchlist = false;
            }
            let name = self.store.lists[self.store.list].name.clone();
            let open = ui.button(RichText::new(format!("{name} {}", ic::CARET_DOWN)).strong().size(14.5));
            touch::menu(&open, &name, false, |ui| {
                ui.set_min_width(170.0);
                for i in 0..self.store.lists.len() {
                    let n = self.store.lists[i].name.clone();
                    if ui.add(egui::Button::selectable(i == self.store.list, n)).clicked() {
                        self.store.list = i;
                    }
                }
                ui.separator();
                if ui.button(format!("{} New watchlist...", ic::PLUS)).clicked() {
                    self.ask_name(NameFor::NewList, "");
                }
                if ui.button(format!("{} Rename...", ic::PENCIL_SIMPLE)).clicked() {
                    self.ask_name(NameFor::RenameList, &name);
                }
                if ui.button(format!("{} Add section...", ic::ROWS)).clicked() {
                    self.ask_name(NameFor::Section(usize::MAX, true), "");
                }
                if ui.add_enabled(self.store.lists.len() > 1, egui::Button::new(format!("{} Delete...", ic::TRASH))).clicked() {
                    self.dialog = Some(Dialog::Confirm { text: format!("Delete the watchlist \"{name}\"?"), act: Confirm::DeleteList });
                }
            });
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                let resp = icon_button(ui, ic::DOTS_THREE, 19.0, "Watchlist options", false);
                touch::menu(&resp, "Watchlist options", true, |ui| self.watch_menu(ui));
                if icon_button(ui, ic::PLUS, 17.0, "Add a symbol", false).clicked() {
                    self.open_search(Pick::Watch, String::new());
                }
            });
        });
        ui.add_space(2.0);
        self.watch_rows(ui);
    }

    /// The list that is open.
    pub(crate) fn watch_rows(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        let rich = self.phone && !self.store.settings.phone_table;
        if !rich && self.store.settings.watch.table {
            self.watch_header(ui);
        }
        let rows = self.rows();
        let mut act = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            for r in &rows {
                match r {
                    Row::Head(title, key, n, at) => self.watch_head(ui, title, key, *n, *at, &mut act),
                    Row::Item(i) if rich => self.phone_item(ui, *i, &mut act),
                    Row::Item(i) => self.watch_item(ui, *i, &mut act),
                }
            }
            if rows.is_empty() {
                ui.add_space(12.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("This watchlist is empty").color(pal.muted));
                    if ui.button("Add a symbol").clicked() {
                        self.open_search(Pick::Watch, String::new());
                    }
                });
            }
            if let Some(e) = &self.quote_error {
                ui.add_space(8.0);
                ui.label(RichText::new(e).small().color(pal.muted));
            }
        });
        let list = &mut self.store.lists[self.store.list];
        match act {
            Some(WatchAct::Move(a, b)) => put(&mut list.items, a, b),
            Some(WatchAct::Menu(i)) => {
                self.dialog = Some(Dialog::Asset(list.items[i].symbol.clone()));
                crate::platform::buzz();
            }
            Some(WatchAct::Remove(i)) if list.items[i].symbol.starts_with(SECTION) => {
                list.items.remove(i);
            }
            Some(WatchAct::Remove(i)) => self.take_out(i, ui.input(|x| x.time)),
            Some(WatchAct::Alert(i)) => {
                let s = list.items[i].clone();
                self.ask_alert(s);
            }
            Some(WatchAct::Below(i)) => {
                let s = list.items[i].symbol.clone();
                self.open_search(Pick::Watch, String::new());
                self.add_after = Some(s);
            }
            Some(WatchAct::Go(i, to)) => self.go_to(i, to),
            Some(WatchAct::Flag(i, f)) => {
                let s = list.items[i].symbol.clone();
                match f {
                    Some(f) => self.store.flags.insert(s, f),
                    None => self.store.flags.remove(&s),
                };
            }
            Some(WatchAct::Fold(k)) => match list.closed.iter().position(|c| *c == k) {
                Some(i) => {
                    list.closed.remove(i);
                }
                None => list.closed.push(k),
            },
            Some(WatchAct::Section(i, new)) => {
                let old = if new { String::new() } else { list.items[i].symbol[SECTION.len()..].to_string() };
                self.ask_name(NameFor::Section(i, new), &old);
            }
            Some(WatchAct::Open(i)) => {
                let s = list.items[i].clone();
                self.open_chart(s);
            }
            None => {}
        }
    }

    /// Take a symbol off the open list, with a few seconds to undo it.
    pub(crate) fn take_out(&mut self, i: usize, now: f64) {
        let list = &mut self.store.lists[self.store.list];
        self.undo = Some((now + 6.0, list.name.clone(), i, list.items.remove(i)));
    }

    pub(crate) fn ask_alert(&mut self, sym: SymbolRef) {
        let text = self.quotes.get(&sym.symbol).map_or(String::new(), |q| crate::phone::plain(&sym.symbol, q.price));
        self.dialog = Some(Dialog::Alert { sym, text });
    }

    fn watch_header(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
        let v = &mut self.store.settings.watch;
        let mut x = r.right() - 8.0;
        let mut cells = vec![];
        for (col, name, w) in columns(v).into_iter().rev() {
            cells.push((col, name, Rect::from_min_max(pos2(x - w, r.top()), pos2(x, r.bottom())), Align2::RIGHT_CENTER));
            x -= w;
        }
        cells.push((Col::Symbol, if v.by_name { "Name" } else { "Symbol" }, Rect::from_min_max(r.min + vec2(8.0, 0.0), pos2(x, r.bottom())), Align2::LEFT_CENTER));
        for (col, name, c, align) in cells {
            let resp = ui.interact(c, ui.id().with(("sort", name)), Sense::click()).on_hover_text("Sort");
            let on = v.sort.filter(|s| s.0 == col);
            let text = match on {
                Some((_, true)) => format!("{name} {}", ic::ARROW_DOWN),
                Some(_) => format!("{name} {}", ic::ARROW_UP),
                None => name.to_string(),
            };
            let at = if align == Align2::RIGHT_CENTER { c.right_center() } else { c.left_center() };
            ui.painter().text(at, align, text, FontId::proportional(11.0), if on.is_some() || resp.hovered() { pal.text } else { pal.muted });
            if resp.clicked() {
                // Numbers start with the largest, names with A; a third click brings back the own order.
                let first = col != Col::Symbol;
                v.sort = match on {
                    None => Some((col, first)),
                    Some((_, d)) if d == first => Some((col, !first)),
                    Some(_) => None,
                };
            }
        }
        ui.painter().hline(r.x_range(), r.bottom(), Stroke::new(1.0_f32, pal.border));
    }

    fn watch_head(&mut self, ui: &mut Ui, title: &str, key: &str, n: usize, at: Option<usize>, act: &mut Option<WatchAct>) {
        let pal = self.pal;
        let closed = self.store.lists[self.store.list].closed.iter().any(|c| c == key);
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), if touch() { 38.0 } else { 26.0 }), Sense::click());
        if resp.hovered() && !touch() {
            ui.painter().rect_filled(r, 4.0, pal.raised);
        }
        let arrow = if closed { ic::CARET_RIGHT } else { ic::CARET_DOWN };
        ui.painter().text(r.left_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER, arrow, FontId::proportional(12.0), pal.muted);
        let t = if closed { format!("{}  ({n})", title.to_uppercase()) } else { title.to_uppercase() };
        ui.painter().with_clip_rect(r).text(r.left_center() + vec2(26.0, 0.0), Align2::LEFT_CENTER, t, FontId::proportional(11.0), pal.muted);
        if resp.clicked() {
            *act = Some(WatchAct::Fold(key.into()));
        }
        if let Some(i) = at {
            self.drop_here(ui, r, i + 1, act);
            if touch() {
                if resp.long_touched() || resp.secondary_clicked() {
                    *act = Some(WatchAct::Menu(i));
                }
                return;
            }
            resp.context_menu(|ui| {
                if ui.button("Rename section...").clicked() {
                    *act = Some(WatchAct::Section(i, false));
                }
                if ui.button("Remove section").on_hover_text("Its symbols stay in the list").clicked() {
                    *act = Some(WatchAct::Remove(i));
                }
            });
        }
    }

    /// The order only matters, and can only be changed, when nothing else decides it.
    fn own_order(&self) -> bool {
        let v = &self.store.settings.watch;
        v.sort.is_none() && matches!(v.group, Group::None | Group::Sections)
    }

    fn drop_here(&self, ui: &Ui, r: Rect, at: usize, act: &mut Option<WatchAct>) {
        let held = egui::DragAndDrop::payload::<usize>(ui.ctx());
        let Some((from, m)) = held.zip(ui.input(|i| i.pointer.latest_pos())).filter(|x| r.expand2(vec2(0.0, 0.5)).contains(x.1)) else { return };
        let below = m.y > r.center().y;
        let y = if below { r.bottom() } else { r.top() };
        ui.painter().hline(r.x_range(), y, Stroke::new(2.0_f32, self.pal.accent));
        if ui.input(|i| i.pointer.any_released()) {
            *act = Some(WatchAct::Move(*from, if below { at } else { at - 1 }));
            egui::DragAndDrop::clear_payload(ui.ctx());
        }
    }

    fn watch_item(&mut self, ui: &mut Ui, i: usize, act: &mut Option<WatchAct>) {
        let pal = self.pal;
        let v = self.store.settings.watch.clone();
        let s = self.store.lists[self.store.list].items[i].clone();
        let current = self.chart().sym.symbol == s.symbol;
        let drag = self.own_order() && !cfg!(target_os = "android");
        let h = if v.table && cfg!(target_os = "android") { 38.0 } else if v.table { 28.0 } else { 42.0 };
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), if drag { Sense::click_and_drag() } else { Sense::click() });
        let over = ui.rect_contains_pointer(r) && !self.phone;
        if current || over {
            ui.painter().rect_filled(r, 5.0, pal.raised);
        }
        if current {
            ui.painter().rect_filled(Rect::from_min_size(r.min + vec2(0.0, 6.0), vec2(3.0, h - 12.0)), 2.0, pal.accent);
        }
        if drag {
            resp.dnd_set_drag_payload(i);
            self.drop_here(ui, r, i + 1, act);
        }
        let mut left = r.left() + 8.0;
        if v.logo {
            let d = if v.table { 18.0 } else { 26.0 };
            let b = Rect::from_center_size(pos2(left + d / 2.0 + 1.0, r.center().y), vec2(d, d));
            match self.coin_id(&s.symbol).and_then(|id| self.logo(ui.ctx(), id)) {
                Some(t) => logo(ui, b, &t),
                None => badge(ui.painter(), b, &s.symbol),
            }
            left += d + 8.0;
        }
        let f = FontId::proportional;
        let q = self.quotes.get(&s.symbol).cloned();
        let points = in_points(&s.symbol);
        let unit = if points { "%" } else { "" };
        // The price lights up for a moment when it changes.
        let now = ui.input(|i| i.time);
        let lit = self.flash.get(&s.symbol).filter(|f| now - f.0 < 0.6).map(|f| f.1);
        let price_color = lit.map_or(pal.text, |up| self.change_color(if up { 1.0 } else { -1.0 }));
        let p = ui.painter();
        let tick = ticker(&s.symbol);
        let label = if v.by_name { &s.name } else { &tick };
        let mut right = r.right() - 8.0;
        if v.table {
            for (col, _, w) in columns(&v).into_iter().rev() {
                let (text, color) = match &q {
                    None => (if col == Col::Last { "...".into() } else { String::new() }, pal.muted),
                    Some(q) => {
                        let d = change(q);
                        match col {
                            Col::Last => (fmt_price(&s.symbol, q.price) + unit, price_color),
                            Col::Change => (fmt_like(&s.symbol, d, q.price), self.change_color(d)),
                            Col::Percent if points => (String::new(), pal.muted),
                            Col::Percent => (format!("{:.2}%", percent(q)), self.change_color(d)),
                            Col::Volume => (q.vol.map_or(String::new(), fmt_vol), pal.muted),
                            _ => (q.ext.map_or(String::new(), |e| fmt_price(&s.symbol, e)), q.ext.map_or(pal.muted, |e| self.change_color(e - q.price))),
                        }
                    }
                };
                p.text(pos2(right, r.center().y), Align2::RIGHT_CENTER, text, f(12.5), color);
                right -= w;
            }
            let c = p.with_clip_rect(Rect::from_min_max(r.min, pos2(right - 2.0, r.bottom())));
            c.text(pos2(left, r.center().y), Align2::LEFT_CENTER, label, f(13.0), pal.text);
        } else {
            let c = p.with_clip_rect(Rect::from_min_max(r.min, pos2(r.right() - 92.0, r.bottom())));
            let other = if v.by_name { &tick } else { &s.name };
            c.text(pos2(left, r.top() + 13.0), Align2::LEFT_CENTER, label, f(13.5), pal.text);
            c.text(pos2(left, r.top() + 30.0), Align2::LEFT_CENTER, other, f(11.0), pal.muted);
            match &q {
                Some(q) => {
                    let d = change(q);
                    let t = if points { format!("{d:+.2}") } else { format!("{:+.2}%", percent(q)) };
                    p.text(pos2(right, r.top() + 13.0), Align2::RIGHT_CENTER, fmt_price(&s.symbol, q.price) + unit, f(13.5), price_color);
                    p.text(pos2(right, r.top() + 30.0), Align2::RIGHT_CENTER, t, f(11.5), self.change_color(d));
                }
                None => {
                    p.text(pos2(right, r.center().y), Align2::RIGHT_CENTER, "...", f(13.0), pal.muted);
                }
            }
        }
        let state = crate::hours::status(&s.symbol, self.infos.get(&s.symbol), self.quotes.get(&s.symbol), chrono::Utc::now().timestamp());
        if let Some(st) = &state {
            use crate::hours::State;
            let c = match st.state {
                State::Open => self.change_color(1.0),
                State::Extended => Color32::from_rgb(255, 170, 40),
                State::Closed => pal.muted.gamma_multiply(0.45),
            };
            ui.painter().circle_filled(pos2(r.left() + 3.5, r.center().y), if current { 0.0 } else { 2.0 }, c);
        }
        self.flag_mark(ui, r, &s.symbol);
        let when = state.map_or(String::new(), |s| format!("\n{}", s.text));
        let resp = resp.on_hover_text(if s.name.is_empty() { s.symbol.clone() } else { format!("{}\n{}", s.name, s.symbol) } + &when);
        if over {
            let b = Rect::from_center_size(pos2(r.right() - 11.0, r.center().y), vec2(20.0, 20.0));
            ui.painter().rect_filled(b.expand(1.0), 4.0, pal.solid);
            let xr = ui.interact(b, Id::new(("unwatch", i)), Sense::click()).on_hover_text("Remove from watchlist");
            ui.painter().text(b.center(), Align2::CENTER_CENTER, ic::X, f(13.0), if xr.hovered() { self.change_color(-1.0) } else { pal.muted });
            if xr.clicked() {
                *act = Some(WatchAct::Remove(i));
            }
        }
        self.item_menu(&resp, i, act);
        if resp.clicked() && act.is_none() {
            *act = Some(WatchAct::Open(i));
        }
    }

    /// The colour flag of a symbol at the left edge of its row.
    pub(crate) fn flag_mark(&self, ui: &Ui, r: Rect, symbol: &str) {
        let Some(c) = self.store.flags.get(symbol).and_then(|f| flag_color(*f)) else { return };
        // The list has a margin of its own at the left, so the flag reaches into it.
        let (x, y) = (r.left() - 7.0, r.center().y);
        let mut m = egui::Mesh::default();
        for p in [pos2(x, y - 8.0), pos2(x + 11.0, y - 8.0), pos2(x + 7.0, y), pos2(x + 11.0, y + 8.0), pos2(x, y + 8.0)] {
            m.colored_vertex(p, c);
        }
        for k in [[0, 1, 2], [0, 2, 4], [2, 3, 4]] {
            m.add_triangle(k[0], k[1], k[2]);
        }
        ui.painter().with_clip_rect(ui.clip_rect().expand2(vec2(8.0, 0.0))).add(egui::Shape::mesh(m));
    }

    /// Right-click on a row, or a long press.
    pub(crate) fn item_menu(&self, resp: &egui::Response, i: usize, act: &mut Option<WatchAct>) {
        if touch() {
            if resp.long_touched() || resp.secondary_clicked() {
                *act = Some(WatchAct::Menu(i));
            }
            return;
        }
        resp.context_menu(|ui| {
            ui.set_min_width(190.0);
            let mut item = |ui: &mut Ui, on: bool, icon: &str, text: &str, what: WatchAct| {
                if ui.add_enabled(on, egui::Button::new(format!("{icon}  {text}"))).clicked() {
                    *act = Some(what);
                }
            };
            item(ui, true, ic::CHART_LINE_UP, "Open chart", WatchAct::Open(i));
            item(ui, true, ic::BELL, "Add price alert...", WatchAct::Alert(i));
            item(ui, true, ic::PLUS_CIRCLE, "Add symbol below...", WatchAct::Below(i));
            item(ui, true, ic::ROWS_PLUS_TOP, "Add section above...", WatchAct::Section(i, true));
            ui.separator();
            for (to, icon, text) in [(To::Top, ic::ARROW_LINE_UP, "Move to top"), (To::Up, ic::ARROW_UP, "Move up"), (To::Down, ic::ARROW_DOWN, "Move down"), (To::Bottom, ic::ARROW_LINE_DOWN, "Move to bottom")] {
                item(ui, self.way(i, to).is_some(), icon, text, WatchAct::Go(i, to));
            }
            ui.separator();
            let symbol = &self.store.lists[self.store.list].items[i].symbol;
            let now = self.store.flags.get(symbol).copied();
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (k, (name, _)) in FLAGS.iter().enumerate() {
                    let k = k as u8;
                    let (r, resp) = ui.allocate_exact_size(vec2(25.0, 26.0), Sense::click());
                    let c = flag_color(k).unwrap_or(self.pal.text);
                    ui.painter().circle_filled(r.center(), if resp.hovered() { 9.0 } else { 8.0 }, c);
                    if now == Some(k) {
                        ui.painter().circle_stroke(r.center(), 11.0, Stroke::new(1.5_f32, c));
                    }
                    // The same colour again takes the flag away.
                    if resp.on_hover_text(if now == Some(k) { "Remove the flag".into() } else { format!("{name} flag") }).clicked() {
                        *act = Some(WatchAct::Flag(i, (now != Some(k)).then_some(k)));
                        ui.close();
                    }
                }
            });
            ui.separator();
            if ui.button(format!("{}  Remove", ic::TRASH)).clicked() {
                *act = Some(WatchAct::Remove(i));
            }
        });
    }
}

pub(crate) enum WatchAct {
    Open(usize),
    /// Everything that can be done with a row, as a sheet.
    Menu(usize),
    /// Put a row in front of another one.
    Move(usize, usize),
    Remove(usize),
    Alert(usize),
    /// Add a symbol after this row.
    Below(usize),
    Go(usize, To),
    /// Give a row a colour flag, or none.
    Flag(usize, Option<u8>),
    Fold(String),
    /// Name a section: at this place, and whether it is a new one.
    Section(usize, bool),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_move_within_their_part_of_the_list() {
        let go = |members: &[usize], i, n, to| {
            let mut l: Vec<_> = ["a", "b", "c", "d", "e"].map(|s| SymbolRef::new(s, s)).into();
            let b = target(members, i, n, to)?;
            put(&mut l, i, b);
            Some(l.iter().map(|s| s.symbol.as_str()).collect::<String>())
        };
        // Coins at places 0, 2 and 4, with other things between them.
        let coins = [0, 2, 4];
        assert_eq!(go(&coins, 4, None, To::Top).unwrap(), "eabcd");
        assert_eq!(go(&coins, 4, None, To::Up).unwrap(), "abecd");
        assert_eq!(go(&coins, 0, None, To::Down).unwrap(), "bcade");
        assert_eq!(go(&coins, 0, None, To::Bottom).unwrap(), "bcdea");
        assert!(go(&coins, 0, None, To::Up).is_none() && go(&coins, 4, None, To::Bottom).is_none());
        // Own sections: a step can lead over the heading into the next one.
        assert_eq!(go(&[2, 3], 2, Some(5), To::Up).unwrap(), "acbde");
        assert_eq!(go(&[2, 3], 3, Some(5), To::Down).unwrap(), "abced");
        assert!(go(&[2, 3], 2, Some(5), To::Top).is_none() && go(&[4], 4, Some(5), To::Down).is_none());
    }
}
