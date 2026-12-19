//! The main window: toolbars, watchlists, saved charts, dialogs, and keeping data fresh.
use crate::chart::{data_tf, show, ChartRt, ChartState, ChartStyle, Compare, Env, Series, SeriesMap};
use crate::data::{builtin_symbols, Feed, FedMove, Msg, Quote};
use crate::drawings::{self, Tool};
use crate::indicators::{Indicator, Kind};
use crate::model::*;
use crate::store::{Layout, Saved, Store, Watchlist, Workspace};
use crate::theme::{self, Accent, Mode, Palette, ACCENTS};
use crate::widgets::{color_button, icon_button, width_menu};
use eframe::egui::{self, pos2, vec2, Align, Align2, Color32, Id, Key, Modifiers, Popup, Rect, RichText, Sense, Stroke, Ui};
use egui_phosphor::regular as ic;
use std::collections::HashMap;
use std::sync::mpsc::Receiver;

#[derive(Clone, Copy, PartialEq)]
enum Pick {
    Symbol,
    Watch,
    Compare,
}

#[derive(Clone, PartialEq)]
enum NameFor {
    SaveAs,
    RenameSaved(usize),
    NewList,
    RenameList,
}

/// Something that would replace the chart on screen.
#[derive(Clone, Copy, PartialEq)]
enum Next {
    Open(usize),
    New,
}

enum Dialog {
    Search { pick: Pick, text: String, sent: String, typed: f64, found: Vec<SymbolRef>, error: Option<String>, focus: bool },
    Indicators,
    Indicator(u64),
    Charts,
    Name { what: NameFor, text: String, focus: bool },
    Unsaved(Next),
    Confirm { text: String, act: Confirm },
    Settings,
}

#[derive(Clone, Copy)]
enum Confirm {
    DeleteSaved(usize),
    DeleteList,
    ClearDrawings,
}

pub struct App {
    store: Store,
    saved_text: String,
    next_save: f64,
    feed: Feed,
    rx: Receiver<Msg>,
    series: SeriesMap,
    quotes: HashMap<String, Quote>,
    quote_error: Option<String>,
    quotes_busy: bool,
    /// Last request per source: Yahoo, BTC dominance, Fed.
    quotes_asked: [f64; 3],
    fed: Vec<FedMove>,
    fed_asked: bool,
    rts: Vec<ChartRt>,
    tool: Option<Tool>,
    dialog: Option<Dialog>,
    toasts: Vec<(String, f64)>,
    pal: Palette,
    theme_checked: f64,
    charts_rect: Rect,
    #[cfg(feature = "uitest")]
    script: crate::uitest::Script,
}

/// Price levels with the bell on that lie between the old and the new price. Their bells are switched off.
fn crossed(w: &mut Workspace, q: &Quote, old: f64) -> Vec<f64> {
    let mut hits = vec![];
    for c in &mut w.charts {
        for d in c.drawings.get_mut(&q.symbol).into_iter().flatten().filter(|d| d.alert && d.tool == Tool::HLine) {
            let level = d.pts[0].1;
            if (old - level) * (q.price - level) <= 0.0 {
                d.alert = false;
                hits.push(level);
            }
        }
    }
    hits
}

/// The parts of a chart that matter for "unsaved changes"; moving around in it does not.
fn content(w: &Workspace) -> Workspace {
    let mut w = w.clone();
    w.active = 0;
    w.charts.truncate(w.layout.count());
    for c in &mut w.charts {
        let d = ChartState::default();
        (c.spacing, c.offset, c.auto_y, c.y, c.next_id) = (d.spacing, d.offset, d.auto_y, d.y, 0);
        c.drawings.retain(|_, l| !l.is_empty());
    }
    w
}

impl App {
    pub fn new(cc: &eframe::CreationContext, store: Store, warning: Option<String>) -> Self {
        theme::fonts(&cc.egui_ctx);
        let (feed, rx) = Feed::new(cc.egui_ctx.clone());
        let pal = Palette::new(true, [41, 98, 255]);
        let mut app = Self {
            store,
            saved_text: String::new(),
            next_save: 0.0,
            feed,
            rx,
            series: HashMap::new(),
            quotes: HashMap::new(),
            quote_error: None,
            quotes_busy: false,
            quotes_asked: [-1e9; 3],
            fed: vec![],
            fed_asked: false,
            rts: vec![],
            tool: None,
            dialog: None,
            toasts: warning.into_iter().map(|w| (w, 30.0)).collect(),
            pal,
            theme_checked: -1e9,
            charts_rect: Rect::NOTHING,
            #[cfg(feature = "uitest")]
            script: crate::uitest::Script::from_env(),
        };
        app.refresh_theme(&cc.egui_ctx, true);
        app
    }

    fn chart(&mut self) -> &mut ChartState {
        let i = self.store.work.active;
        &mut self.store.work.charts[i]
    }

    fn toast(&mut self, ctx: &egui::Context, text: impl Into<String>, secs: f64) {
        self.toasts.push((text.into(), ctx.input(|i| i.time) + secs));
    }

    fn refresh_theme(&mut self, ctx: &egui::Context, force: bool) {
        let s = &self.store.settings;
        let dark = match s.mode {
            Mode::Light => false,
            Mode::Dark => true,
            Mode::System => theme::system_dark(ctx),
        };
        let accent = match s.accent {
            Accent::Custom(c) => c,
            Accent::Windows => theme::windows_accent().unwrap_or(ACCENTS[0].1),
        };
        let p = Palette::new(dark, accent);
        if force || p != self.pal {
            p.apply(ctx);
            self.pal = p;
        }
    }

    // ---- data ----

    fn receive(&mut self, ctx: &egui::Context) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Candles { symbol, tf, tail, result } => {
                    let s = self.series.entry((symbol, tf)).or_default();
                    s.loading = false;
                    match result {
                        Ok(c) => {
                            if tail {
                                merge_tail(&mut s.candles, &c);
                            } else {
                                s.candles = c;
                            }
                            s.rev += 1;
                            s.error = None;
                        }
                        Err(e) => s.error = Some(e),
                    }
                }
                Msg::Quotes(list) => {
                    for q in list {
                        self.check_alerts(ctx, &q);
                        self.quotes.insert(q.symbol.clone(), q);
                    }
                }
                Msg::QuotesDone { failed } => {
                    self.quotes_busy = false;
                    self.quote_error = failed;
                }
                Msg::Search { query, result } => {
                    if let Some(Dialog::Search { sent, found, error, .. }) = &mut self.dialog {
                        if *sent == query {
                            match result {
                                Ok(r) => (*found, *error) = (r, None),
                                Err(e) => *error = Some(e),
                            }
                        }
                    }
                }
                Msg::FedMoves(m) => self.fed = m,
            }
        }
    }

    /// Price lines with the bell on: tell once when price crosses, then switch the bell off.
    fn check_alerts(&mut self, ctx: &egui::Context, q: &Quote) {
        let Some(old) = self.quotes.get(&q.symbol).map(|o| o.price).filter(|o| *o != q.price) else { return };
        let hits = crossed(&mut self.store.work, q, old);
        for level in hits {
            let up = if q.price > old { "rose" } else { "fell" };
            self.alert(ctx, format!("{} {up} through {}", self.name_of(&q.symbol), fmt_price(&q.symbol, level)));
        }
    }

    fn alert(&mut self, ctx: &egui::Context, text: String) {
        self.toast(ctx, text, 60.0);
        ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(egui::UserAttentionType::Informational));
        #[cfg(windows)]
        // SAFETY: plain Win32 call that only takes a sound number.
        unsafe {
            windows_sys::Win32::System::Diagnostics::Debug::MessageBeep(0x40);
        }
    }

    fn name_of(&self, symbol: &str) -> String {
        let lists = self.store.lists.iter().flat_map(|l| &l.items);
        let charts = self.store.work.charts.iter().map(|c| &c.sym);
        lists.chain(charts).find(|s| s.symbol == symbol).map_or(symbol.into(), |s| s.name.clone())
    }

    fn poll(&mut self, now: f64) {
        let mut need: Vec<(String, Tf)> = vec![];
        let shown = self.store.work.layout.count();
        for c in &self.store.work.charts[..shown] {
            let all = std::iter::once(&c.sym.symbol).chain(c.compare.iter().map(|x| &x.sym.symbol));
            need.extend(all.map(|s| (s.clone(), data_tf(s, c.tf))));
        }
        if !self.fed_asked && self.store.work.charts[..shown].iter().any(|c| c.fed_marks) {
            self.fed_asked = true;
            self.feed.fed_moves();
        }
        for key in need {
            let s = self.series.entry(key.clone()).or_insert_with(|| Series { asked: -1e9, ..Default::default() });
            let every = match key.0.as_str() {
                FED => 900.0,
                BTC_DOM => 60.0,
                _ if s.candles.is_empty() => 30.0,
                _ if key.1.intraday() => 10.0,
                _ => 20.0,
            };
            let age = now - s.asked;
            if !s.loading && age >= every {
                // After a long pause a short update could leave a gap, so load everything again.
                let tail = !s.candles.is_empty() && age < 4.0 * 3600.0;
                s.asked = now;
                s.loading = true;
                self.feed.candles(&key.0, key.1, tail);
            }
        }

        if !self.quotes_busy {
            let mut want: Vec<String> = self.store.lists[self.store.list].items.iter().map(|s| s.symbol.clone()).collect();
            for c in &self.store.work.charts {
                let belled = c.drawings.iter().filter(|(_, l)| l.iter().any(|d| d.alert));
                want.extend(belled.map(|(s, _)| s.clone()));
            }
            want.sort();
            want.dedup();
            let source = |s: &str| match s {
                BTC_DOM => 1,
                FED => 2,
                _ => 0,
            };
            let due: Vec<bool> = (0..3).map(|k| now - self.quotes_asked[k] >= [10.0, 60.0, 900.0][k]).collect();
            let quotes = &self.quotes;
            let asked = &self.quotes_asked;
            // Symbols without a price yet do not wait for the slow sources' turn.
            want.retain(|s| due[source(s)] || (!quotes.contains_key(s) && now - asked[source(s)] > 5.0));
            if !want.is_empty() {
                for s in &want {
                    self.quotes_asked[source(s)] = now;
                }
                self.quotes_busy = true;
                self.feed.quotes(want);
            }
        }
    }

    fn save_if_changed(&mut self, ctx: &egui::Context) {
        let Ok(text) = serde_json::to_string(&self.store) else { return };
        if text != self.saved_text {
            match Store::save(&text) {
                Ok(()) => self.saved_text = text,
                Err(e) => self.toast(ctx, format!("Could not save your settings: {e}"), 10.0),
            }
        }
    }

    // ---- saved charts ----

    fn changed(&self) -> bool {
        let now = content(&self.store.work);
        match self.store.open.as_ref().and_then(|n| self.store.saved.iter().find(|s| s.name == *n)) {
            Some(s) => content(&s.work) != now,
            None => now.charts.iter().any(|c| !c.indicators.is_empty() || !c.drawings.is_empty() || !c.compare.is_empty()),
        }
    }

    fn save_chart(&mut self, ctx: &egui::Context, name: Option<String>) {
        let Some(name) = name.or_else(|| self.store.open.clone()) else {
            self.dialog = Some(Dialog::Name { what: NameFor::SaveAs, text: String::new(), focus: true });
            return;
        };
        let item = Saved { name: name.clone(), when: chrono::Utc::now().timestamp(), work: self.store.work.clone() };
        match self.store.saved.iter_mut().find(|s| s.name == name) {
            Some(s) => *s = item,
            None => self.store.saved.push(item),
        }
        self.toast(ctx, format!("Saved \"{name}\""), 3.0);
        self.store.open = Some(name);
        self.save_if_changed(ctx);
    }

    fn go(&mut self, next: Next, ask: bool) {
        if ask && self.changed() {
            self.dialog = Some(Dialog::Unsaved(next));
            return;
        }
        match next {
            Next::Open(i) => {
                let s = &self.store.saved[i];
                self.store.work = s.work.clone();
                self.store.open = Some(s.name.clone());
                self.store.work.repair();
            }
            Next::New => {
                let mut c = ChartState::new(self.chart().sym.clone());
                c.tf = self.chart().tf;
                self.store.work = Workspace { layout: Layout::One, charts: vec![c], active: 0 };
                self.store.open = None;
            }
        }
        self.rts.clear();
        self.tool = None;
        self.dialog = None;
    }

    fn set_layout(&mut self, l: Layout) {
        let w = &mut self.store.work;
        w.layout = l;
        // New charts start on the next watchlist symbols, which is more useful than copies.
        let mut fresh = self.store.lists[self.store.list].items.iter();
        while w.charts.len() < l.count() {
            let sym = fresh.find(|s| !w.charts.iter().any(|c| c.sym.symbol == s.symbol)).cloned();
            let mut c = ChartState::new(sym.unwrap_or_else(|| w.charts[0].sym.clone()));
            c.tf = w.charts[0].tf;
            w.charts.push(c);
        }
        w.active = w.active.min(l.count() - 1);
    }

    fn open_search(&mut self, pick: Pick, text: String) {
        self.dialog = Some(Dialog::Search { pick, text, sent: String::new(), typed: 0.0, found: vec![], error: None, focus: true });
    }

    // ---- keyboard ----

    fn keys(&mut self, ctx: &egui::Context) {
        let esc = ctx.input(|i| i.key_pressed(Key::Escape));
        if self.dialog.is_some() {
            if esc && !Popup::is_any_open(ctx) {
                self.dialog = None;
            }
            return;
        }
        if ctx.wants_keyboard_input() || Popup::is_any_open(ctx) {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::S)) {
            self.dialog = Some(Dialog::Name { what: NameFor::SaveAs, text: String::new(), focus: true });
            return;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::S)) {
            self.save_chart(ctx, None);
            return;
        }
        let a = self.store.work.active;
        let redo = ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) || i.consume_key(Modifiers::COMMAND, Key::Y));
        let undo = !redo && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Z));
        if let Some(rt) = self.rts.get_mut(a) {
            let st = &mut self.store.work.charts[a];
            if undo || redo {
                rt.step(st, undo);
            }
            if esc {
                rt.cancel();
                self.tool = None;
            }
            if ctx.input(|i| i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace)) {
                rt.delete_selected(st);
            }
        }
        for t in Tool::ALL {
            if t.key().is_some_and(|(k, _)| ctx.input_mut(|i| i.consume_key(Modifiers::ALT, k))) {
                self.tool = Some(t);
                return;
            }
        }
        // Typing a name starts a symbol search, as on TradingView.
        let typed = ctx.input(|i| {
            let plain = !i.modifiers.alt && !i.modifiers.command;
            i.events.iter().find_map(|e| match e {
                egui::Event::Text(t) if plain && t.chars().all(char::is_alphanumeric) => Some(t.clone()),
                _ => None,
            })
        });
        if let Some(t) = typed {
            self.open_search(Pick::Symbol, t);
        }
    }

    // ---- panels ----

    fn top_bar(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        let ctx = ui.ctx().clone();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let name = self.chart().sym.name.clone();
            if ui.button(RichText::new(format!("{}  {name}", ic::MAGNIFYING_GLASS)).strong()).on_hover_text("Change symbol (or just start typing)").clicked() {
                self.open_search(Pick::Symbol, String::new());
            }
            ui.separator();
            for tf in Tf::ALL {
                let on = self.chart().tf == tf;
                if ui.add(egui::Button::selectable(on, tf.label())).clicked() {
                    self.chart().set_tf(tf);
                }
            }
            ui.separator();
            let style = self.chart().style;
            let label = ChartStyle::ALL.iter().find(|s| s.0 == style).map_or("", |s| s.1);
            ui.menu_button(format!("{label} {}", ic::CARET_DOWN), |ui| {
                for (s, n) in ChartStyle::ALL {
                    if ui.add(egui::Button::selectable(style == s, n)).clicked() {
                        self.chart().style = s;
                    }
                }
                ui.separator();
                ui.checkbox(&mut self.chart().log, "Logarithmic price scale");
            });
            if ui.button(format!("{} Indicators", ic::FUNCTION)).clicked() {
                self.dialog = Some(Dialog::Indicators);
            }
            let hidden = self.chart().hide_indicators;
            let (icon, tip) = if hidden { (ic::EYE_SLASH, "Show all indicators") } else { (ic::EYE, "Hide all indicators") };
            if icon_button(ui, icon, 17.0, tip, hidden).clicked() {
                self.chart().hide_indicators = !hidden;
            }
            if ui.button(format!("{} Compare", ic::PLUS)).on_hover_text("Draw another symbol on this chart").clicked() {
                self.open_search(Pick::Compare, String::new());
            }
            let fed = self.chart().fed_marks;
            if ui.add(egui::Button::selectable(fed, "Fed")).on_hover_text("Mark every Fed rate decision: red for raises, green for cuts").clicked() {
                self.chart().fed_marks = !fed;
            }
            ui.separator();
            let a = self.store.work.active;
            for (icon, tip, back) in [(ic::ARROW_U_UP_LEFT, "Undo drawing (Ctrl+Z)", true), (ic::ARROW_U_UP_RIGHT, "Redo drawing (Ctrl+Y)", false)] {
                if icon_button(ui, icon, 17.0, tip, false).clicked() {
                    if let Some(rt) = self.rts.get_mut(a) {
                        rt.step(&mut self.store.work.charts[a], back);
                    }
                }
            }
            ui.separator();
            let now = self.store.work.layout;
            ui.menu_button(format!("{} Layout", ic::SQUARES_FOUR), |ui| {
                for (l, n) in Layout::ALL {
                    if ui.add(egui::Button::selectable(now == l, n)).clicked() {
                        self.set_layout(l);
                    }
                }
            });
            let title = self.store.open.clone().unwrap_or_else(|| "Unsaved chart".into());
            let star = if self.changed() { "*" } else { "" };
            ui.menu_button(format!("{} {title}{star} {}", ic::FLOPPY_DISK, ic::CARET_DOWN), |ui| {
                ui.set_min_width(190.0);
                if ui.button("Save (Ctrl+S)").clicked() {
                    self.save_chart(&ctx, None);
                }
                if ui.button("Save as...").clicked() {
                    self.dialog = Some(Dialog::Name { what: NameFor::SaveAs, text: String::new(), focus: true });
                }
                if ui.button("New chart").clicked() {
                    self.go(Next::New, true);
                }
                ui.separator();
                let mut recent: Vec<(i64, usize, String)> = self.store.saved.iter().enumerate().map(|(i, s)| (-s.when, i, s.name.clone())).collect();
                recent.sort();
                for (_, i, n) in recent.into_iter().take(8) {
                    if ui.add(egui::Button::selectable(self.store.open.as_ref() == Some(&n), &n)).clicked() {
                        self.go(Next::Open(i), true);
                    }
                }
                if self.store.saved.is_empty() {
                    ui.label(RichText::new("No saved charts yet").color(pal.muted));
                } else if ui.button("Manage saved charts...").clicked() {
                    self.dialog = Some(Dialog::Charts);
                }
            });
            if icon_button(ui, ic::CAMERA, 17.0, "Save a picture of the chart", false).clicked() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::new("picture")));
            }
            let w = self.store.settings.show_watchlist;
            if icon_button(ui, ic::LIST_BULLETS, 17.0, "Watchlist", w).clicked() {
                self.store.settings.show_watchlist = !w;
            }
            if icon_button(ui, ic::GEAR_SIX, 17.0, "Settings and theme", false).clicked() {
                self.dialog = Some(Dialog::Settings);
            }
        });
    }

    fn tool_bar(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        ui.spacing_mut().item_spacing.y = 3.0;
        ui.vertical_centered(|ui| {
            let button = |ui: &mut Ui, on: bool, tip: String, draw: &dyn Fn(&egui::Painter, Rect, Color32)| {
                let (r, resp) = ui.allocate_exact_size(vec2(34.0, 32.0), Sense::click());
                if on || resp.hovered() {
                    ui.painter().rect_filled(r, 5.0, if on { pal.accent } else { pal.raised });
                }
                draw(ui.painter(), r, if on { pal.on_accent } else { pal.text });
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &tip));
                resp.on_hover_text(tip).clicked()
            };
            let glyph = |g: &'static str| move |p: &egui::Painter, r: Rect, c: Color32| {
                p.text(r.center(), Align2::CENTER_CENTER, g, egui::FontId::proportional(19.0), c);
            };
            if button(ui, self.tool.is_none(), "Select and move (Esc)".into(), &glyph(ic::CURSOR)) {
                self.tool = None;
            }
            for t in Tool::ALL {
                let tip = t.key().map_or(t.name().to_string(), |k| format!("{} ({})", t.name(), k.1));
                if button(ui, self.tool == Some(t), tip, &|p, r, c| drawings::icon(p, t, r, c)) {
                    self.tool = if self.tool == Some(t) { None } else { Some(t) };
                }
            }
            ui.separator();
            let s = &mut self.store.settings;
            if button(ui, s.magnet, "Magnet: snap to open, high, low and close".into(), &glyph(ic::MAGNET)) {
                s.magnet = !s.magnet;
            }
            if button(ui, s.keep_tool, "Keep drawing: stay on the same tool".into(), &glyph(ic::PUSH_PIN)) {
                s.keep_tool = !s.keep_tool;
            }
            let hidden = self.chart().hide_drawings;
            let (icon, tip) = if hidden { (ic::EYE_SLASH, "Show drawings") } else { (ic::EYE, "Hide drawings") };
            if button(ui, hidden, tip.into(), &glyph(icon)) {
                self.chart().hide_drawings = !hidden;
            }
            if button(ui, false, "Delete all drawings on this symbol".into(), &glyph(ic::TRASH)) && !self.chart().list().is_empty() {
                let text = format!("Delete all {} drawings on {}?", self.chart().list().len(), self.chart().sym.name);
                self.dialog = Some(Dialog::Confirm { text, act: Confirm::ClearDrawings });
            }
        });
    }

    fn watchlist(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        let current = self.chart().sym.symbol.clone();
        ui.horizontal(|ui| {
            let name = self.store.lists[self.store.list].name.clone();
            ui.menu_button(RichText::new(format!("{name} {}", ic::CARET_DOWN)).strong().size(14.5), |ui| {
                ui.set_min_width(170.0);
                for i in 0..self.store.lists.len() {
                    let n = self.store.lists[i].name.clone();
                    if ui.add(egui::Button::selectable(i == self.store.list, n)).clicked() {
                        self.store.list = i;
                    }
                }
                ui.separator();
                if ui.button(format!("{} New watchlist...", ic::PLUS)).clicked() {
                    self.dialog = Some(Dialog::Name { what: NameFor::NewList, text: String::new(), focus: true });
                }
                if ui.button(format!("{} Rename...", ic::PENCIL_SIMPLE)).clicked() {
                    self.dialog = Some(Dialog::Name { what: NameFor::RenameList, text: name.clone(), focus: true });
                }
                if ui.add_enabled(self.store.lists.len() > 1, egui::Button::new(format!("{} Delete...", ic::TRASH))).clicked() {
                    self.dialog = Some(Dialog::Confirm { text: format!("Delete the watchlist \"{name}\"?"), act: Confirm::DeleteList });
                }
            });
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                if icon_button(ui, ic::PLUS, 17.0, "Add a symbol", false).clicked() {
                    self.open_search(Pick::Watch, String::new());
                }
            });
        });
        ui.add_space(2.0);
        let up = Color32::from_rgb(self.store.settings.up[0], self.store.settings.up[1], self.store.settings.up[2]);
        let dn = Color32::from_rgb(self.store.settings.down[0], self.store.settings.down[1], self.store.settings.down[2]);
        let items = self.store.lists[self.store.list].items.clone();
        let mut open = None;
        let mut remove = None;
        let mut shift = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            for (i, s) in items.iter().enumerate() {
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::click());
                let over = ui.rect_contains_pointer(r);
                if s.symbol == current || over {
                    ui.painter().rect_filled(r, 5.0, pal.raised);
                }
                if s.symbol == current {
                    ui.painter().rect_filled(Rect::from_min_size(r.min + vec2(0.0, 9.0), vec2(3.0, 24.0)), 2.0, pal.accent);
                }
                let f = egui::FontId::proportional;
                let left = ui.painter().with_clip_rect(Rect::from_min_max(r.min, pos2(r.right() - 92.0, r.bottom())));
                left.text(pos2(r.left() + 10.0, r.top() + 13.0), Align2::LEFT_CENTER, &s.name, f(13.5), pal.text);
                left.text(pos2(r.left() + 10.0, r.top() + 30.0), Align2::LEFT_CENTER, &s.symbol, f(11.0), pal.muted);
                let x = r.right() - if over { 28.0 } else { 8.0 };
                match self.quotes.get(&s.symbol) {
                    Some(q) => {
                        // For rates and shares of a whole, points say more than percent of percent.
                        let points = s.symbol == FED || s.symbol == BTC_DOM;
                        let d = q.price - q.prev;
                        let (c, t) = if points { (d, format!("{d:+.2}")) } else { (d, format!("{:+.2}%", if q.prev != 0.0 { d / q.prev * 100.0 } else { 0.0 })) };
                        let unit = if points { "%" } else { "" };
                        ui.painter().text(pos2(x, r.top() + 13.0), Align2::RIGHT_CENTER, fmt_price(&s.symbol, q.price) + unit, f(13.5), pal.text);
                        let col = if c > 0.0 { up } else if c < 0.0 { dn } else { pal.muted };
                        ui.painter().text(pos2(x, r.top() + 30.0), Align2::RIGHT_CENTER, t, f(11.5), col);
                    }
                    None => {
                        ui.painter().text(pos2(x, r.center().y), Align2::RIGHT_CENTER, "...", f(13.0), pal.muted);
                    }
                }
                if over {
                    let b = Rect::from_center_size(pos2(r.right() - 13.0, r.center().y), vec2(20.0, 20.0));
                    let xr = ui.interact(b, ui.id().with(("remove", &s.symbol)), Sense::click()).on_hover_text("Remove from watchlist");
                    ui.painter().text(b.center(), Align2::CENTER_CENTER, ic::X, f(13.0), if xr.hovered() { dn } else { pal.muted });
                    if xr.clicked() {
                        remove = Some(i);
                    }
                }
                resp.context_menu(|ui| {
                    if ui.add_enabled(i > 0, egui::Button::new("Move up")).clicked() {
                        shift = Some((i, i - 1));
                    }
                    if ui.add_enabled(i + 1 < items.len(), egui::Button::new("Move down")).clicked() {
                        shift = Some((i, i + 1));
                    }
                    if ui.button("Remove").clicked() {
                        remove = Some(i);
                    }
                });
                if resp.clicked() && remove.is_none() {
                    open = Some(s.clone());
                }
            }
            if items.is_empty() {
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
        let list = &mut self.store.lists[self.store.list].items;
        if let Some((a, b)) = shift {
            list.swap(a, b);
        }
        if let Some(i) = remove {
            list.remove(i);
        }
        if let Some(s) = open {
            self.chart().set_symbol(s);
        }
    }

    fn charts(&mut self, ui: &mut Ui) {
        let full = ui.max_rect();
        self.charts_rect = full;
        let w = &self.store.work;
        let (n, active) = (w.layout.count(), w.active);
        let g = 2.0;
        let (hx, hy) = (full.center().x, full.center().y);
        let (l, r, t, b) = (full.left(), full.right(), full.top(), full.bottom());
        let cell = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(pos2(x0, y0), pos2(x1, y1));
        let rects = match w.layout {
            Layout::One => vec![full],
            Layout::Columns => vec![cell(l, t, hx - g, b), cell(hx + g, t, r, b)],
            Layout::Rows => vec![cell(l, t, r, hy - g), cell(l, hy + g, r, b)],
            Layout::Three => {
                let x = l + full.width() * 0.62;
                vec![cell(l, t, x - g, b), cell(x + g, t, r, hy - g), cell(x + g, hy + g, r, b)]
            }
            Layout::Four => vec![cell(l, t, hx - g, hy - g), cell(hx + g, t, r, hy - g), cell(l, hy + g, hx - g, b), cell(hx + g, hy + g, r, b)],
        };
        ui.painter().rect_filled(full, 0.0, self.pal.border);
        self.rts.resize_with(self.store.work.charts.len(), ChartRt::default);
        let mut notes = vec![];
        let mut edit = None;
        let mut search = None;
        for i in 0..n {
            let mut env = Env {
                pal: &self.pal,
                set: &mut self.store.settings,
                series: &self.series,
                fed: &self.fed,
                tool: &mut self.tool,
                active: i == active,
                many: n > 1,
                notes: &mut notes,
            };
            let st = &mut self.store.work.charts[i];
            let o = show(ui, rects[i], Id::new(("chart", i)), st, &mut self.rts[i], &mut env);
            if o.clicked || o.edit_indicator.is_some() || o.search {
                self.store.work.active = i;
            }
            edit = edit.or(o.edit_indicator);
            search = search.or(o.search.then_some(()));
            if o.retry {
                let key = (st.sym.symbol.clone(), st.data_tf());
                if let Some(s) = self.series.get_mut(&key) {
                    (s.asked, s.error) = (-1e9, None);
                }
            }
        }
        if self.store.work.active != active {
            // Only one chart has a selection at a time.
            for (i, rt) in self.rts.iter_mut().enumerate() {
                if i != self.store.work.active {
                    rt.cancel();
                }
            }
        }
        if let Some(id) = edit {
            self.dialog = Some(Dialog::Indicator(id));
        }
        if search.is_some() {
            self.open_search(Pick::Symbol, String::new());
        }
        for t in notes {
            self.alert(ui.ctx(), t);
        }
    }

    // ---- dialogs ----

    fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.dialog.take() else { return };
        let mut open = true;
        let mut keep = true;
        let title = match &d {
            Dialog::Search { pick: Pick::Symbol, .. } => "Change symbol".to_string(),
            Dialog::Search { pick: Pick::Watch, .. } => format!("Add to \"{}\"", self.store.lists[self.store.list].name),
            Dialog::Search { pick: Pick::Compare, .. } => "Compare with".into(),
            Dialog::Indicators => "Indicators".into(),
            Dialog::Indicator(id) => match self.chart().indicators.iter().find(|i| i.id == *id) {
                Some(i) => format!("{} settings", i.kind.def().name),
                None => return,
            },
            Dialog::Charts => "Saved charts".into(),
            Dialog::Name { what, .. } => match what {
                NameFor::SaveAs => "Save chart as".into(),
                NameFor::RenameSaved(_) => "Rename chart".into(),
                NameFor::NewList => "New watchlist".into(),
                NameFor::RenameList => "Rename watchlist".into(),
            },
            Dialog::Unsaved(_) => "Save your changes?".into(),
            Dialog::Confirm { .. } => "Please confirm".into(),
            Dialog::Settings => "Settings".into(),
        };
        // The settings of an indicator stay off centre, so its effect can be seen while changing it.
        let side = matches!(d, Dialog::Indicator(_));
        let mut w = egui::Window::new(title).id(Id::new(("dialog", std::mem::discriminant(&d)))).open(&mut open).collapsible(false).resizable(false);
        w = if side {
            w.default_pos(ctx.content_rect().left_top() + vec2(90.0, 130.0))
        } else {
            w.anchor(Align2::CENTER_CENTER, vec2(0.0, -30.0))
        };
        w.show(ctx, |ui| {
            ui.set_min_width(300.0);
            keep = match &mut d {
                Dialog::Search { .. } => self.search_ui(ui, &mut d),
                Dialog::Indicators => self.indicators_ui(ui),
                Dialog::Indicator(id) => self.indicator_ui(ui, *id),
                Dialog::Charts => self.saved_ui(ui),
                Dialog::Name { what, text, focus } => self.name_ui(ui, what, text, focus),
                Dialog::Unsaved(next) => self.unsaved_ui(ui, *next),
                Dialog::Confirm { text, act } => self.confirm_ui(ui, text, *act),
                Dialog::Settings => self.settings_ui(ui),
            };
        });
        // A dialog may have opened another one; that one wins.
        if open && keep && self.dialog.is_none() {
            self.dialog = Some(d);
        }
    }

    fn search_ui(&mut self, ui: &mut Ui, d: &mut Dialog) -> bool {
        let Dialog::Search { pick, text, sent, typed, found, error, focus } = d else { return false };
        let pal = self.pal;
        ui.set_min_size(vec2(440.0, 420.0));
        let now = ui.input(|i| i.time);
        let hint = "Gold, AAPL, EURUSD, 2222.SR ...";
        let edit = egui::TextEdit::singleline(text).hint_text(hint).desired_width(f32::INFINITY).margin(vec2(8.0, 7.0)).show(ui);
        if *focus {
            edit.response.request_focus();
            // Keep typing after a first letter that opened this window.
            let mut st = edit.state;
            st.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(text.chars().count()))));
            st.store(ui.ctx(), edit.response.id);
            *focus = false;
            *typed = now;
        }
        if edit.response.changed() {
            *typed = now;
        }
        let q = text.trim().to_string();
        if q != *sent {
            if now - *typed > 0.25 {
                *sent = q.clone();
                if q.is_empty() {
                    found.clear();
                } else {
                    self.feed.search(&q);
                }
            } else {
                ui.ctx().request_repaint_after_secs(0.1);
            }
        }
        let low = q.to_lowercase();
        let hit = |s: &SymbolRef| s.name.to_lowercase().contains(&low) || s.symbol.to_lowercase().contains(&low);
        let mut rows: Vec<SymbolRef> = self.store.lists.iter().flat_map(|l| l.items.clone()).chain(Watchlist::standard().items).chain(builtin_symbols()).filter(hit).collect();
        rows.extend(found.iter().cloned());
        let mut seen = std::collections::HashSet::new();
        rows.retain(|r| seen.insert(r.symbol.clone()));
        let enter = ui.input(|i| i.key_pressed(Key::Enter));
        let mut chosen = None;
        egui::ScrollArea::vertical().max_height(370.0).auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            for (i, s) in rows.iter().enumerate() {
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
                if resp.hovered() || (i == 0 && !q.is_empty()) {
                    ui.painter().rect_filled(r, 5.0, pal.raised);
                }
                let p = ui.painter().with_clip_rect(r);
                p.text(pos2(r.left() + 10.0, r.center().y), Align2::LEFT_CENTER, &s.symbol, egui::FontId::proportional(13.5), pal.text);
                p.text(pos2(r.left() + 120.0, r.center().y), Align2::LEFT_CENTER, &s.name, egui::FontId::proportional(13.0), pal.muted);
                if *pick == Pick::Watch {
                    let have = self.store.lists[self.store.list].items.iter().any(|x| x.symbol == s.symbol);
                    let (g, c) = if have { (ic::CHECK, pal.accent) } else { (ic::PLUS, pal.muted) };
                    p.text(pos2(r.right() - 14.0, r.center().y), Align2::CENTER_CENTER, g, egui::FontId::proportional(15.0), c);
                }
                if resp.clicked() || (enter && i == 0 && !q.is_empty()) {
                    chosen = Some(s.clone());
                }
            }
            if rows.is_empty() {
                let t = match error {
                    Some(e) => e.as_str(),
                    None if *sent != q => "Searching...",
                    None => "Nothing found yet",
                };
                ui.add_space(10.0);
                ui.label(RichText::new(t).color(pal.muted));
            }
        });
        let Some(s) = chosen else { return true };
        let s = if s.name.is_empty() { SymbolRef::new(&s.symbol, &s.symbol) } else { s };
        match pick {
            Pick::Symbol => self.chart().set_symbol(s),
            Pick::Compare => {
                let c = self.chart();
                let col = [[255, 152, 0, 255], [156, 39, 176, 255], [0, 188, 212, 255], [233, 30, 99, 255]][c.compare.len() % 4];
                if c.sym.symbol != s.symbol && !c.compare.iter().any(|x| x.sym.symbol == s.symbol) {
                    c.compare.push(Compare { sym: s, color: col, visible: true });
                }
            }
            Pick::Watch => {
                let l = &mut self.store.lists[self.store.list].items;
                match l.iter().position(|x| x.symbol == s.symbol) {
                    Some(i) => {
                        l.remove(i);
                    }
                    None => l.push(s),
                }
                return true; // stay open to add more
            }
        }
        false
    }

    fn indicators_ui(&mut self, ui: &mut Ui) -> bool {
        let pal = self.pal;
        ui.set_min_width(430.0);
        for k in Kind::ALL {
            let d = k.def();
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
            if resp.hovered() {
                ui.painter().rect_filled(r, 5.0, pal.raised);
            }
            let p = ui.painter().with_clip_rect(r);
            p.text(pos2(r.left() + 10.0, r.top() + 12.0), Align2::LEFT_CENTER, d.name, egui::FontId::proportional(13.5), pal.text);
            p.text(pos2(r.left() + 10.0, r.top() + 29.0), Align2::LEFT_CENTER, d.about, egui::FontId::proportional(11.5), pal.muted);
            let count = self.chart().indicators.iter().filter(|i| i.kind == k).count();
            if count > 0 {
                p.text(pos2(r.right() - 12.0, r.center().y), Align2::RIGHT_CENTER, format!("{} on chart", count), egui::FontId::proportional(11.5), pal.accent);
            }
            if resp.clicked() {
                self.chart().add_indicator(k);
                return false;
            }
        }
        true
    }

    fn indicator_ui(&mut self, ui: &mut Ui, id: u64) -> bool {
        let pal = self.pal;
        let Some(ind) = self.chart().indicators.iter_mut().find(|i| i.id == id) else { return false };
        let d = ind.kind.def();
        let head = |ui: &mut Ui, t: &str| {
            ui.add_space(4.0);
            ui.label(RichText::new(t).small().strong().color(pal.muted));
        };
        egui::ScrollArea::vertical().max_height((ui.ctx().content_rect().height() - 260.0).max(200.0)).auto_shrink([false, true]).show(ui, |ui| {
            egui::Grid::new("inputs").num_columns(2).spacing([24.0, 6.0]).show(ui, |ui| {
                for (v, n) in ind.nums.iter_mut().zip(d.nums) {
                    ui.label(n.0);
                    let whole = n.1.fract() == 0.0 && n.2 >= 1.0;
                    let w = egui::DragValue::new(v).range(n.2..=n.3).speed(if whole { 0.3 } else { 0.05 }).max_decimals(if whole { 0 } else { 2 });
                    ui.add_sized([80.0, 22.0], w);
                    ui.end_row();
                }
                for (i, (v, c)) in ind.choices.iter_mut().zip(d.choices).enumerate() {
                    ui.label(c.0);
                    egui::ComboBox::from_id_salt(("choice", i)).selected_text(c.1[*v]).width(120.0).show_ui(ui, |ui| {
                        for (k, t) in c.1.iter().enumerate() {
                            ui.selectable_value(v, k, *t);
                        }
                    });
                    ui.end_row();
                }
            });
            if !d.flags.is_empty() {
                head(ui, "OPTIONS");
                for (v, f) in ind.flags.iter_mut().zip(d.flags) {
                    ui.checkbox(v, f.0);
                }
            }
            head(ui, "COLORS");
            egui::Grid::new("styles").num_columns(3).spacing([14.0, 6.0]).show(ui, |ui| {
                for (i, (s, sd)) in ind.styles.iter_mut().zip(d.styles).enumerate() {
                    ui.checkbox(&mut s.visible, sd.0);
                    color_button(ui, Id::new(("style", id, i)), &mut s.color);
                    if sd.2 > 0.0 {
                        width_menu(ui, &mut s.width);
                    }
                    ui.end_row();
                }
            });
        });
        ui.separator();
        let mut keep = true;
        ui.horizontal(|ui| {
            if ui.button("Reset to defaults").clicked() {
                let (pane, visible) = (ind.pane, ind.visible);
                *ind = Indicator { pane, visible, ..Indicator::new(ind.kind, id) };
            }
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| keep = !ui.button("Done").clicked());
        });
        keep
    }

    fn saved_ui(&mut self, ui: &mut Ui) -> bool {
        let pal = self.pal;
        ui.set_min_width(420.0);
        let mut open = None;
        egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
            for i in 0..self.store.saved.len() {
                let s = &self.store.saved[i];
                let (name, n) = (s.name.clone(), s.work.layout.count());
                let when = chrono::DateTime::from_timestamp(s.when, 0).map(|d| d.with_timezone(&chrono::Local).format("%-d %b %Y %H:%M").to_string()).unwrap_or_default();
                let syms: Vec<&str> = s.work.charts[..n].iter().map(|c| c.sym.name.as_str()).collect();
                let about = format!("{}  ·  {when}", syms.join(", "));
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(290.0);
                        ui.label(RichText::new(&name).strong());
                        ui.add(egui::Label::new(RichText::new(about).small().color(pal.muted)).truncate());
                    });
                    if ui.button("Open").clicked() {
                        open = Some(i);
                    }
                    if icon_button(ui, ic::PENCIL_SIMPLE, 16.0, "Rename", false).clicked() {
                        self.dialog = Some(Dialog::Name { what: NameFor::RenameSaved(i), text: name.clone(), focus: true });
                    }
                    if icon_button(ui, ic::TRASH, 16.0, "Delete", false).clicked() {
                        self.dialog = Some(Dialog::Confirm { text: format!("Delete the saved chart \"{name}\"? This cannot be undone."), act: Confirm::DeleteSaved(i) });
                    }
                });
                ui.separator();
            }
            if self.store.saved.is_empty() {
                ui.label(RichText::new("No saved charts yet").color(pal.muted));
            }
        });
        if let Some(i) = open {
            self.go(Next::Open(i), true);
            return false;
        }
        true
    }

    fn name_ui(&mut self, ui: &mut Ui, what: &NameFor, text: &mut String, focus: &mut bool) -> bool {
        let edit = ui.add(egui::TextEdit::singleline(text).hint_text("Name").desired_width(f32::INFINITY).margin(vec2(8.0, 7.0)));
        if std::mem::take(focus) {
            edit.request_focus();
        }
        let name = text.trim().to_string();
        let saved = |n: &str| self.store.saved.iter().position(|s| s.name == n);
        let clash = match what {
            NameFor::SaveAs => None,
            NameFor::RenameSaved(i) => saved(&name).filter(|k| k != i).map(|_| "Another chart already has this name"),
            NameFor::NewList => self.store.lists.iter().any(|l| l.name == name).then_some("You already have a list with this name"),
            NameFor::RenameList => self.store.lists.iter().enumerate().any(|(i, l)| l.name == name && i != self.store.list).then_some("You already have a list with this name"),
        };
        let replaces = *what == NameFor::SaveAs && saved(&name).is_some();
        if let Some(c) = clash {
            ui.label(RichText::new(c).color(self.pal.muted));
        } else if replaces {
            ui.label(RichText::new("This replaces the chart already saved under this name").color(self.pal.muted));
        }
        let ok = !name.is_empty() && clash.is_none();
        let mut keep = true;
        let ctx = ui.ctx().clone();
        ui.horizontal(|ui| {
            let go = ui.add_enabled(ok, egui::Button::new(if replaces { "Replace" } else { "Save" })).clicked();
            keep = !ui.button("Cancel").clicked();
            // Enter never replaces an existing chart by accident.
            if go || (ok && !replaces && ui.input(|i| i.key_pressed(Key::Enter))) {
                keep = false;
                match what {
                    NameFor::SaveAs => self.save_chart(&ctx, Some(name.clone())),
                    NameFor::RenameSaved(i) => {
                        let s = &mut self.store.saved[*i];
                        if self.store.open.as_ref() == Some(&s.name) {
                            self.store.open = Some(name.clone());
                        }
                        s.name = name.clone();
                    }
                    NameFor::NewList => {
                        self.store.lists.push(Watchlist { name: name.clone(), items: vec![] });
                        self.store.list = self.store.lists.len() - 1;
                        self.open_search(Pick::Watch, String::new());
                    }
                    NameFor::RenameList => self.store.lists[self.store.list].name = name.clone(),
                }
            }
        });
        keep
    }

    fn unsaved_ui(&mut self, ui: &mut Ui, next: Next) -> bool {
        let named = self.store.open.clone();
        ui.label(match &named {
            Some(n) => format!("\"{n}\" has changes that are not saved."),
            None => "This chart has not been saved.".into(),
        });
        ui.add_space(6.0);
        let mut keep = true;
        let ctx = ui.ctx().clone();
        ui.horizontal(|ui| {
            if ui.button(if named.is_some() { "Save and continue" } else { "Save as..." }).clicked() {
                keep = false;
                self.save_chart(&ctx, None);
                if named.is_some() {
                    self.go(next, false);
                }
            }
            if ui.button("Don't save").clicked() {
                keep = false;
                self.go(next, false);
            }
            if ui.button("Cancel").clicked() {
                keep = false;
            }
        });
        keep
    }

    fn confirm_ui(&mut self, ui: &mut Ui, text: &str, act: Confirm) -> bool {
        ui.label(text);
        ui.add_space(6.0);
        let mut keep = true;
        ui.horizontal(|ui| {
            if ui.button("Delete").clicked() {
                keep = false;
                match act {
                    Confirm::DeleteSaved(i) => {
                        let s = self.store.saved.remove(i);
                        if self.store.open == Some(s.name) {
                            self.store.open = None;
                        }
                        self.dialog = Some(Dialog::Charts);
                    }
                    Confirm::DeleteList => {
                        self.store.lists.remove(self.store.list);
                        self.store.list = 0;
                    }
                    Confirm::ClearDrawings => {
                        let a = self.store.work.active;
                        let st = &mut self.store.work.charts[a];
                        self.rts[a].remember(st);
                        st.list().clear();
                    }
                }
            }
            if ui.button("Cancel").clicked() {
                keep = false;
            }
        });
        keep
    }

    fn settings_ui(&mut self, ui: &mut Ui) -> bool {
        let pal = self.pal;
        let s = &mut self.store.settings;
        ui.set_min_width(380.0);
        ui.label(RichText::new("Theme").strong());
        ui.horizontal(|ui| {
            for (m, g, n) in [(Mode::Light, ic::SUN, "Light"), (Mode::Dark, ic::MOON, "Dark"), (Mode::System, ic::DESKTOP, "System")] {
                if ui.add_sized([110.0, 30.0], egui::Button::selectable(s.mode == m, format!("{g}  {n}"))).clicked() {
                    s.mode = m;
                }
            }
        });
        ui.add_space(8.0);
        ui.label(RichText::new("Color").strong());
        ui.horizontal(|ui| {
            for (n, c) in ACCENTS {
                let (r, resp) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
                ui.painter().circle_filled(r.center(), 11.0, Color32::from_rgb(c[0], c[1], c[2]));
                if s.accent == Accent::Custom(c) || resp.hovered() {
                    ui.painter().circle_stroke(r.center(), 14.0, Stroke::new(2.0_f32, pal.text));
                }
                if resp.on_hover_text(n).clicked() {
                    s.accent = Accent::Custom(c);
                }
            }
        });
        ui.horizontal(|ui| {
            if let Some(c) = theme::windows_accent() {
                let (r, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 8.0, Color32::from_rgb(c[0], c[1], c[2]));
                if ui.add(egui::Button::selectable(s.accent == Accent::Windows, "Follow the Windows color")).clicked() {
                    s.accent = Accent::Windows;
                }
            }
            let mut c = match s.accent {
                Accent::Custom([r, g, b]) => [r, g, b, 255],
                Accent::Windows => [pal.accent.r(), pal.accent.g(), pal.accent.b(), 255],
            };
            ui.label("Other");
            if color_button(ui, Id::new("accent"), &mut c) {
                s.accent = Accent::Custom([c[0], c[1], c[2]]);
            }
        });
        ui.add_space(8.0);
        ui.label(RichText::new("Chart").strong());
        ui.horizontal(|ui| {
            for (n, c) in [("Rising", &mut s.up), ("Falling", &mut s.down)] {
                let mut x = [c[0], c[1], c[2], 255];
                ui.label(n);
                if color_button(ui, Id::new(n), &mut x) {
                    *c = [x[0], x[1], x[2]];
                }
            }
            ui.checkbox(&mut s.grid, "Grid lines");
        });
        ui.add_space(8.0);
        ui.separator();
        ui.label(RichText::new(format!("HChart {}. Prices from Yahoo Finance, BTC dominance from CoinMarketCap, Fed rate from the New York Fed. Futures and indices can be 10 to 15 minutes late.", env!("CARGO_PKG_VERSION"))).small().color(pal.muted));
        self.refresh_theme(ui.ctx(), false);
        true
    }

    fn toasts(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        self.toasts.retain(|t| t.1 > now);
        if self.toasts.is_empty() {
            return;
        }
        let pal = self.pal;
        let mut close = None;
        egui::Area::new(Id::new("toasts")).anchor(Align2::CENTER_BOTTOM, vec2(0.0, -46.0)).order(egui::Order::Foreground).show(ctx, |ui| {
            for (i, (t, _)) in self.toasts.iter().enumerate() {
                egui::Frame::new().fill(pal.raised).stroke(Stroke::new(1.0_f32, pal.accent)).corner_radius(8).inner_margin(egui::Margin::symmetric(14, 8)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(t).color(pal.text));
                        if icon_button(ui, ic::X, 13.0, "Dismiss", false).clicked() {
                            close = Some(i);
                        }
                    });
                });
            }
        });
        if let Some(i) = close {
            self.toasts.remove(i);
        }
    }

    fn pictures(&mut self, ctx: &egui::Context) {
        let shot = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, user_data, .. } => Some((image.clone(), user_data.clone())),
                _ => None,
            })
        });
        let Some((img, data)) = shot else { return };
        #[cfg(feature = "uitest")]
        if let Some(path) = data.data.as_ref().and_then(|d| d.downcast_ref::<std::path::PathBuf>()) {
            write_png(&img, path).expect("test screenshot");
            return;
        }
        let _ = data;
        let part = img.region(&self.charts_rect, Some(ctx.pixels_per_point()));
        let home = std::env::var_os("USERPROFILE").or(std::env::var_os("HOME")).unwrap_or_default();
        let dir = std::path::PathBuf::from(home).join("Pictures").join("HChart");
        let sym: String = self.chart().sym.symbol.chars().map(|c| if c.is_alphanumeric() || c == '-' { c } else { '_' }).collect();
        let path = dir.join(format!("{sym} {}.png", chrono::Local::now().format("%Y-%m-%d %H-%M-%S")));
        let done = std::fs::create_dir_all(&dir).map_err(|e| e.to_string()).and_then(|()| write_png(&part, &path));
        let text = match done {
            Ok(()) => format!("Picture saved to {}", path.display()),
            Err(e) => format!("Could not save the picture: {e}"),
        };
        self.toast(ctx, text, 6.0);
    }
}

fn write_png(img: &egui::ColorImage, path: &std::path::Path) -> Result<(), String> {
    let raw: Vec<u8> = img.pixels.iter().flat_map(|p| [p.r(), p.g(), p.b()]).collect();
    image::save_buffer(path, &raw, img.size[0] as u32, img.size[1] as u32, image::ColorType::Rgb8).map_err(|e| e.to_string())
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        let now = ctx.input(|i| i.time);
        self.receive(ctx);
        self.poll(now);
        if now - self.theme_checked > 2.0 {
            self.theme_checked = now;
            self.refresh_theme(ctx, false);
        }
        self.pictures(ctx);
        self.keys(ctx);

        let pal = self.pal;
        let bar = |x: i8, y: i8| egui::Frame::new().fill(pal.panel).inner_margin(egui::Margin::symmetric(x, y));
        egui::TopBottomPanel::top("top").frame(bar(8, 5)).show(ctx, |ui| self.top_bar(ui));
        egui::SidePanel::left("tools").frame(bar(4, 6)).exact_width(44.0).resizable(false).show(ctx, |ui| self.tool_bar(ui));
        if self.store.settings.show_watchlist {
            egui::SidePanel::right("watch").frame(bar(8, 6)).default_width(250.0).width_range(190.0..=420.0).show(ctx, |ui| self.watchlist(ui));
        }
        egui::CentralPanel::default().frame(egui::Frame::new()).show(ctx, |ui| self.charts(ui));
        self.dialogs(ctx);
        self.toasts(ctx);

        if now >= self.next_save {
            self.next_save = now + 3.0;
            ctx.input(|i| {
                let v = i.viewport();
                self.store.settings.maximized = v.maximized.unwrap_or(self.store.settings.maximized);
                if let (Some(r), false) = (v.inner_rect, self.store.settings.maximized || v.minimized == Some(true)) {
                    self.store.settings.size = [r.width().round(), r.height().round()];
                }
            });
            self.save_if_changed(ctx);
        }
        // Enough to keep prices moving; the mouse and new data trigger their own repaints.
        ctx.request_repaint_after_secs(2.0);
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        if let Ok(t) = serde_json::to_string(&self.store) {
            let _ = Store::save(&t);
        }
    }

    #[cfg(feature = "uitest")]
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        self.script.step(ctx, raw);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moving_around_is_not_a_change_but_drawing_is() {
        let a = Store::default().work;
        let mut b = a.clone();
        b.charts[0].offset = 99.0;
        b.charts[0].y = (5.0, 6.0);
        b.charts[0].list();
        assert!(content(&a) == content(&b));
        b.charts[0].add_indicator(Kind::Rsi);
        assert!(content(&a) != content(&b));
    }

    #[test]
    fn price_alert_rings_once_and_only_when_crossed() {
        let mut w = Store::default().work;
        for p in [100.0, 110.0] {
            let mut d = drawings::Drawing::new(Tool::HLine, Default::default(), (0.0, p));
            d.alert = true;
            w.charts[0].list().push(d);
        }
        let q = |price| Quote { symbol: "GC=F".into(), price, prev: 0.0 };
        assert!(crossed(&mut w, &q(99.0), 95.0).is_empty());
        assert_eq!(crossed(&mut w, &q(101.0), 99.0), [100.0]);
        assert!(crossed(&mut w, &q(99.0), 101.0).is_empty());
        assert_eq!(crossed(&mut w, &q(110.0), 109.0), [110.0]);
    }
}
