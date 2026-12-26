//! Several chart windows at once: the buttons on each one, swapping them, changing a selection of
//! them together, and taking drawings along from one to another.
use crate::app::{App, Pick};
use crate::chart::{axis_width, ChartState, ChartStyle};
use crate::drawings::Drawing;
use crate::indicators::Indicator;
use crate::model::Tf;
use crate::store::SECTION;
use crate::widgets::icon_button;
use crate::touch::{self, touch};
use eframe::egui::{self, pos2, vec2, Align2, CursorIcon, Id, Rect, RichText, Sense, Stroke, Ui};
use egui_phosphor::regular as ic;
use std::collections::BTreeSet;

/// Where drawings can be taken from, and the drawings.
type Source = (String, Vec<Drawing>);

fn same(a: &Drawing, b: &Drawing) -> bool {
    *a == Drawing { id: a.id, alert: a.alert, ..b.clone() }
}

/// Add copies of `list` to the drawings of the symbol on screen. Returns how many were new.
fn add_drawings(st: &mut ChartState, list: &[Drawing]) -> usize {
    let new: Vec<Drawing> = list.iter().filter(|d| !st.list().iter().any(|x| same(x, d))).cloned().collect();
    for d in &new {
        let id = st.take_id();
        // The bell stays with the original, or it would ring twice.
        st.list().push(Drawing { id, alert: false, ..d.clone() });
    }
    if !new.is_empty() {
        st.hide_drawings = false;
    }
    new.len()
}

impl App {
    /// Exchange two chart windows with everything in them.
    pub(crate) fn swap(&mut self, a: usize, b: usize) {
        let w = &mut self.store.work;
        if a == b || a.max(b) >= w.charts.len() {
            return;
        }
        w.charts.swap(a, b);
        let moved = |i: usize| if i == a { b } else if i == b { a } else { i };
        w.active = moved(w.active);
        self.picked = self.picked.iter().map(|i| moved(*i)).collect();
        if a.max(b) < self.rts.len() {
            self.rts.swap(a, b);
        }
        self.apart = true;
    }

    /// Other places with drawings on the symbol of chart `i`.
    fn sources(&self, i: usize) -> Vec<Source> {
        let w = &self.store.work;
        let sym = &w.charts[i].sym.symbol;
        let mut all = vec![];
        for (k, c) in w.charts.iter().enumerate().filter(|(k, _)| *k != i) {
            if let Some(l) = c.drawings.get(sym).filter(|l| !l.is_empty()) {
                let now = if k >= w.layout.count() {
                    " (not on screen)".to_string()
                } else if c.sym.symbol == *sym {
                    String::new()
                } else {
                    format!(" (now on {})", c.sym.name)
                };
                all.push((format!("Window {}{now}", k + 1), l.clone()));
            }
        }
        for s in self.store.saved.iter().filter(|s| self.store.open.as_ref() != Some(&s.name)) {
            let l: Vec<Drawing> = s.work.charts.iter().filter_map(|c| c.drawings.get(sym)).flatten().cloned().collect();
            if !l.is_empty() {
                all.push((format!("Saved chart \"{}\"", s.name), l));
            }
        }
        all
    }

    fn load_drawings(&mut self, ctx: &egui::Context, to: &[usize], list: &[Drawing]) {
        let mut n = 0;
        for &i in to {
            let st = &mut self.store.work.charts[i];
            if let Some(rt) = self.rts.get_mut(i) {
                rt.remember(st);
            }
            n += add_drawings(st, list);
        }
        let text = match n {
            0 => "These drawings are already there".to_string(),
            1 => "1 drawing added. Undo takes it away again".into(),
            _ => format!("{n} drawings added. Undo takes them away again"),
        };
        self.toast(ctx, text, 4.0);
    }

    /// The grip and the menu at the top right of a chart window.
    pub(crate) fn window_buttons(&mut self, ui: &mut Ui, rects: &[Rect], i: usize, many: bool) {
        let full = rects[i];
        let right = full.right() - axis_width(full.width()) - 5.0;
        if full.width() < 110.0 || full.height() < 60.0 {
            return;
        }
        let size = if touch() { vec2(34.0, 32.0) } else { vec2(24.0, 22.0) };
        let b = Rect::from_min_size(pos2(right - size.x, full.top() + 5.0), size);
        let pal = self.pal;
        let hot = self.phone || ui.rect_contains_pointer(full);
        let fade = if hot { 1.0 } else { 0.45 };
        let paint = |ui: &Ui, b: Rect, g: &str, over: bool| {
            if over {
                ui.painter().rect_filled(b, 5.0, pal.raised);
            }
            ui.painter().text(b.center(), Align2::CENTER_CENTER, g, egui::FontId::proportional(17.0), if over { pal.text } else { pal.muted.gamma_multiply(fade) });
        };
        let menu = ui.interact(b, Id::new(("window-menu", i)), Sense::click());
        paint(ui, b, ic::DOTS_THREE_VERTICAL, menu.hovered());
        menu.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Chart window menu"));
        let menu = menu.on_hover_text("This chart window: load drawings, swap, show it alone");
        if menu.clicked() {
            self.store.work.active = i;
        }
        touch::menu(&menu, "This chart", false, |ui| self.window_menu(ui, i, many));
        if !many {
            return;
        }
        let g = b.translate(vec2(-size.x - 1.0, 0.0));
        if self.solo.is_some() {
            let all = ui.interact(g, Id::new("window-all"), Sense::click());
            paint(ui, g, ic::ARROWS_IN, all.hovered());
            if all.on_hover_text("Show all windows again (Esc)").clicked() {
                self.solo = None;
            }
            return;
        }
        let grip = ui.interact(g, Id::new(("window-grip", i)), Sense::drag()).on_hover_and_drag_cursor(CursorIcon::Grabbing);
        paint(ui, g, ic::ARROWS_OUT_CARDINAL, grip.hovered() || grip.dragged());
        let at = ui.input(|x| x.pointer.latest_pos());
        let over = at.and_then(|m| rects.iter().position(|r| r.contains(m))).filter(|k| *k != i);
        if grip.dragged() {
            let p = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::new("swap")));
            p.rect_filled(full, 8.0, pal.accent.gamma_multiply(0.08));
            if let Some(k) = over {
                p.rect_filled(rects[k], 8.0, pal.accent.gamma_multiply(0.22));
                p.rect_stroke(rects[k].shrink(1.0), 8.0, Stroke::new(2.0_f32, pal.accent), egui::StrokeKind::Inside);
            }
            if let Some(m) = at {
                let t = match over {
                    Some(k) => format!("Swap with {}", self.store.work.charts[k].sym.name),
                    None => format!("{}: drop it on another chart", self.store.work.charts[i].sym.name),
                };
                let g = p.layout_no_wrap(t, egui::FontId::proportional(13.0), pal.on_accent);
                let r = Rect::from_min_size(m + vec2(12.0, 12.0), g.size() + vec2(16.0, 10.0));
                p.rect_filled(r, 6.0, pal.accent);
                p.galley(r.min + vec2(8.0, 5.0), g, pal.on_accent);
            }
        }
        if grip.drag_stopped() {
            if let Some(k) = over {
                self.swap(i, k);
            }
        }
        grip.on_hover_text("Drag onto another chart to swap the two");
    }

    fn window_menu(&mut self, ui: &mut Ui, i: usize, many: bool) {
        ui.set_min_width(220.0);
        let pal = self.pal;
        let n = self.store.work.layout.count();
        let (name, sym) = (self.store.work.charts[i].sym.name.clone(), self.store.work.charts[i].sym.symbol.clone());
        ui.label(RichText::new(if many { format!("Window {}  ·  {name}", i + 1) } else { name.clone() }).strong());
        ui.separator();
        if ui.button(format!("{}  Change symbol...", ic::MAGNIFYING_GLASS)).clicked() {
            self.open_search(Pick::Symbol, String::new());
        }
        if many {
            let solo = self.solo == Some(i);
            let (g, t) = if solo { (ic::ARROWS_IN, "Show all windows again") } else { (ic::ARROWS_OUT, "Show only this window") };
            if ui.button(format!("{g}  {t}")).clicked() {
                self.solo = if solo { None } else { Some(i) };
            }
            touch::submenu(ui, format!("{}  Swap with", ic::SWAP), |ui| {
                for k in (0..n).filter(|k| *k != i) {
                    if ui.button(format!("Window {}  ·  {}", k + 1, self.store.work.charts[k].sym.name)).clicked() {
                        self.swap(i, k);
                        ui.close();
                    }
                }
            });
            let on = self.picked.contains(&i) && self.picked.len() > 1;
            if ui.button(format!("{}  {}", ic::SELECTION_ALL, if on { "Take out of the selection" } else { if touch() { "Select, to change several at once" } else { "Select (Shift + click)" } })).clicked() {
                self.pick(i);
            }
        }
        ui.separator();
        ui.label(RichText::new(format!("DRAWINGS ON {}", name.to_uppercase())).size(10.5).color(pal.muted));
        let from = self.sources(i);
        if from.is_empty() {
            ui.label(RichText::new("No other window or saved chart has any").size(11.5).color(pal.muted));
        } else {
            touch::submenu(ui, format!("{}  Load from", ic::DOWNLOAD_SIMPLE), |ui| {
                for (t, l) in &from {
                    let n = l.len();
                    if ui.button(format!("{t}  ·  {n} {}", if n == 1 { "drawing" } else { "drawings" })).clicked() {
                        self.load_drawings(&ui.ctx().clone(), &[i], l);
                        ui.close();
                    }
                }
            });
        }
        let mine = self.store.work.charts[i].drawings.get(&sym).cloned().unwrap_or_default();
        let others: Vec<usize> = (0..n).filter(|k| *k != i && self.store.work.charts[*k].sym.symbol == sym).collect();
        if !mine.is_empty() && !others.is_empty() {
            let t = if others.len() == 1 { format!("Copy to window {}", others[0] + 1) } else { format!("Copy to the other {} windows on it", others.len()) };
            if ui.button(format!("{}  {t}", ic::COPY)).clicked() {
                self.load_drawings(&ui.ctx().clone(), &others, &mine);
            }
        }
    }

    /// A row of the watchlist that is dropped on a chart opens there.
    pub(crate) fn drop_symbol(&mut self, ui: &Ui, rects: &[Rect]) {
        let Some(from) = egui::DragAndDrop::payload::<usize>(ui.ctx()) else { return };
        let Some(k) = ui.input(|i| i.pointer.latest_pos()).and_then(|m| rects.iter().position(|r| r.contains(m))) else { return };
        let Some(s) = self.store.lists[self.store.list].items.get(*from).filter(|s| !s.symbol.starts_with(SECTION)).cloned() else { return };
        let r = rects[k];
        ui.painter().rect_filled(r, 8.0, self.pal.accent.gamma_multiply(0.15));
        ui.painter().rect_stroke(r.shrink(1.0), 8.0, Stroke::new(2.0_f32, self.pal.accent), egui::StrokeKind::Inside);
        let g = ui.painter().layout_no_wrap(format!("Open {} here", s.name), egui::FontId::proportional(14.0), self.pal.on_accent);
        let b = Rect::from_center_size(r.center(), g.size() + vec2(22.0, 14.0));
        ui.painter().rect_filled(b, 8.0, self.pal.accent);
        ui.painter().galley(b.min + vec2(11.0, 7.0), g, self.pal.on_accent);
        if ui.input(|i| i.pointer.any_released()) {
            self.store.work.active = k;
            self.store.work.charts[k].set_symbol(s);
            egui::DragAndDrop::clear_payload(ui.ctx());
        }
    }

    /// Give the other selected charts the indicators, timeframe, style and zoom of the active one.
    pub(crate) fn match_active(&mut self) {
        let from = self.chart().clone();
        for i in self.group().into_iter().filter(|i| *i != self.store.work.active) {
            let c = &mut self.store.work.charts[i];
            c.set_tf(from.tf);
            (c.style, c.log, c.spacing, c.offset, c.auto_y) = (from.style, from.log, from.spacing, from.offset, true);
            (c.hide_indicators, c.fed_marks) = (from.hide_indicators, from.fed_marks);
            c.indicators.clear();
            for ind in &from.indicators {
                let id = c.take_id();
                c.indicators.push(Indicator { id, ..ind.clone() });
            }
        }
        self.apart = true;
    }

    /// The settings of all selected charts, floating over them while there is a selection.
    pub(crate) fn group_bar(&mut self, ctx: &egui::Context) {
        let g = self.group();
        if g.is_empty() || self.solo.is_some() {
            return;
        }
        let n = self.store.work.layout.count();
        let pal = self.pal;
        let full = self.charts_rect;
        let frame = egui::Frame::new().fill(pal.solid).stroke(Stroke::new(1.5_f32, pal.accent)).corner_radius(10).inner_margin(egui::Margin::symmetric(10, 7)).shadow(egui::Shadow { offset: [0, 4], blur: 18, spread: 0, color: egui::Color32::from_black_alpha(110) });
        let area = egui::Area::new(Id::new("group-bar")).order(egui::Order::Middle).pivot(Align2::CENTER_BOTTOM).fixed_pos(pos2(full.center().x, full.bottom() - 36.0)).constrain(true);
        area.default_width((full.width() - 24.0).min(760.0)).show(ctx, |ui| {
            frame.show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
                    ui.label(RichText::new(format!("{} {} charts", ic::SELECTION_ALL, g.len())).strong().color(pal.accent)).on_hover_text("What you change here, or on one of them, happens on all selected charts");
                    ui.separator();
                    let tf = self.chart().tf;
                    touch::menu_button(ui, format!("{} {}", tf.label(), ic::CARET_DOWN), "Timeframe", |ui| {
                        for t in Tf::ALL {
                            if ui.add(egui::Button::selectable(tf == t, t.label())).clicked() {
                                self.chart().set_tf(t);
                            }
                        }
                    });
                    let style = self.chart().style;
                    let label = ChartStyle::ALL.iter().find(|s| s.0 == style).map_or("", |s| s.1);
                    touch::menu_button(ui, format!("{label} {}", ic::CARET_DOWN), "Chart style", |ui| {
                        for (s, name) in ChartStyle::ALL {
                            if ui.add(egui::Button::selectable(style == s, name)).clicked() {
                                self.chart().style = s;
                            }
                        }
                    });
                    if ui.button(format!("{} Indicators", ic::FUNCTION)).clicked() {
                        self.dialog = Some(crate::app::Dialog::Indicators);
                    }
                    let hidden = self.chart().hide_indicators;
                    let (icon, tip) = if hidden { (ic::EYE_SLASH, "Show the indicators") } else { (ic::EYE, "Hide the indicators") };
                    if icon_button(ui, icon, 17.0, tip, hidden).clicked() {
                        self.chart().hide_indicators = !hidden;
                    }
                    let log = self.chart().log;
                    if ui.add(egui::Button::selectable(log, "Log")).on_hover_text("Logarithmic price scale").clicked() {
                        self.chart().log = !log;
                    }
                    if ui.button("Fit").on_hover_text("Back to the normal zoom, with prices filling the height").clicked() {
                        for i in &g {
                            let c = &mut self.store.work.charts[*i];
                            (c.auto_y, c.spacing, c.offset) = (true, 8.0, 8.0);
                        }
                        self.apart = true;
                    }
                    if ui.button("Same as active").on_hover_text("Give all selected charts the indicators, timeframe, style and zoom of the active chart, the one with the thick border").clicked() {
                        self.match_active();
                    }
                    if g.len() == 2 && ui.button(format!("{} Swap", ic::SWAP)).on_hover_text("Exchange the places of these two charts").clicked() {
                        self.swap(g[0], g[1]);
                    }
                    ui.separator();
                    if g.len() < n && ui.button("All").on_hover_text("Select every chart").clicked() {
                        self.picked = (0..n).collect();
                    }
                    if icon_button(ui, ic::X, 15.0, "End the selection (Esc)", false).clicked() {
                        self.picked = BTreeSet::new();
                    }
                });
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawings::{Look, Tool};
    use crate::model::SymbolRef;

    #[test]
    fn drawings_stay_with_their_symbol_and_can_be_loaded_elsewhere() {
        let mut a = ChartState::new(SymbolRef::new("BTC-USD", "Bitcoin"));
        let id = a.take_id();
        let mut d = Drawing::new(Tool::HLine, Look::default(), (1.0, 2.0));
        (d.id, d.alert) = (id, true);
        a.list().push(d);
        a.add_indicator(crate::indicators::Kind::Ema);
        a.set_symbol(SymbolRef::new("GC=F", "Gold"));
        assert!(a.list().is_empty());
        assert_eq!(a.indicators.len(), 1);
        a.set_symbol(SymbolRef::new("BTC-USD", "Bitcoin"));
        assert_eq!(a.list().len(), 1);
        let mut b = ChartState::new(SymbolRef::new("BTC-USD", "Bitcoin"));
        assert!(b.list().is_empty());
        let from = a.list().clone();
        assert_eq!(add_drawings(&mut b, &from), 1);
        assert!(!b.list()[0].alert);
        assert_eq!(add_drawings(&mut b, &from), 0, "not twice");
    }
}
