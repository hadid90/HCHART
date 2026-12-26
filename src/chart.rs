//! One chart: its saved state, layout on screen, mouse handling and legend.
use crate::data::FedMove;
use crate::drawings::{opaque, paint_measure, rgba, stroke_path, Drawing, Look, Note, Tool, PAD};
use crate::hours::{State, Status};
use crate::indicators::{compute, rd, tc, Computed, Indicator, Kind, Plot};
use crate::model::*;
use crate::store::Settings;
use crate::theme::Palette;
use crate::view::*;
use crate::widgets::{color_button, icon_button, look_bar, BarAction};
use crate::touch::touch;
use eframe::egui::{self, pos2, vec2, Align2, Color32, CursorIcon, FontId, Id, Pos2, Rect, RichText, Sense, Stroke, Ui};
use egui_phosphor::regular as ic;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

const AXIS_W: f32 = 74.0;
const AXIS_H: f32 = 24.0;

#[derive(Default)]
pub struct Series {
    pub candles: Vec<Candle>,
    pub rev: u64,
    pub loading: bool,
    pub error: Option<String>,
    /// When it was last asked for, in app seconds.
    pub asked: f64,
}
pub type SeriesMap = HashMap<(String, Tf), Series>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChartStyle {
    Candles,
    HeikinAshi,
    Bars,
    Line,
    Area,
}

impl ChartStyle {
    pub const ALL: [(ChartStyle, &'static str); 5] =
        [(Self::Candles, "Candles"), (Self::HeikinAshi, "Heikin Ashi"), (Self::Bars, "Bars"), (Self::Line, "Line"), (Self::Area, "Area")];
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Compare {
    pub sym: SymbolRef,
    pub color: [u8; 4],
    pub visible: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChartState {
    pub sym: SymbolRef,
    pub tf: Tf,
    pub style: ChartStyle,
    pub log: bool,
    /// Pixels per bar.
    pub spacing: f32,
    /// Empty bars between the newest bar and the right edge.
    pub offset: f64,
    pub auto_y: bool,
    pub y: (f64, f64),
    pub indicators: Vec<Indicator>,
    pub hide_indicators: bool,
    /// Drawings belong to a symbol, so switching symbols keeps each set apart.
    pub drawings: BTreeMap<String, Vec<Drawing>>,
    pub hide_drawings: bool,
    pub compare: Vec<Compare>,
    pub fed_marks: bool,
    pub next_id: u64,
}

impl Default for ChartState {
    fn default() -> Self {
        Self {
            sym: SymbolRef::new("GC=F", "Gold"),
            tf: Tf::D1,
            style: ChartStyle::Candles,
            log: false,
            spacing: 8.0,
            offset: 8.0,
            auto_y: true,
            y: (0.0, 1.0),
            indicators: vec![],
            hide_indicators: false,
            drawings: BTreeMap::new(),
            hide_drawings: false,
            compare: vec![],
            fed_marks: false,
            next_id: 1,
        }
    }
}

impl ChartState {
    pub fn new(sym: SymbolRef) -> Self {
        Self { sym, ..Default::default() }
    }

    pub fn repair(&mut self) {
        self.spacing = if self.spacing.is_finite() { self.spacing.clamp(0.3, 80.0) } else { 8.0 };
        if !self.offset.is_finite() {
            self.offset = 8.0;
        }
        if !(self.y.0.is_finite() && self.y.1.is_finite() && self.y.1 > self.y.0) {
            self.auto_y = true;
            self.y = (0.0, 1.0);
        }
        for i in &mut self.indicators {
            i.repair();
        }
        for list in self.drawings.values_mut() {
            list.retain(|d| !d.pts.is_empty());
        }
        let top = self.indicators.iter().map(|i| i.id).chain(self.drawings.values().flatten().map(|d| d.id)).max();
        self.next_id = self.next_id.max(top.unwrap_or(0) + 1);
    }

    pub fn symbol_is(&self, s: &str) -> bool {
        self.sym.symbol == s
    }

    pub fn data_tf(&self) -> Tf {
        data_tf(&self.sym.symbol, self.tf)
    }

    pub fn set_symbol(&mut self, sym: SymbolRef) {
        if self.sym.symbol != sym.symbol {
            self.auto_y = true;
            self.offset = 8.0;
        }
        self.sym = sym;
    }

    pub fn set_tf(&mut self, tf: Tf) {
        if tf != self.tf {
            self.tf = tf;
            self.auto_y = true;
            self.offset = 8.0;
        }
    }

    pub fn add_indicator(&mut self, kind: Kind) -> u64 {
        let id = self.take_id();
        self.indicators.push(Indicator::new(kind, id));
        self.hide_indicators = false;
        id
    }

    pub fn take_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id - 1
    }

    /// The drawings of the symbol on screen.
    pub fn list(&mut self) -> &mut Vec<Drawing> {
        self.drawings.entry(self.sym.symbol.clone()).or_default()
    }
}

/// The Fed only publishes one rate per day.
pub fn data_tf(symbol: &str, tf: Tf) -> Tf {
    if symbol == FED && tf.intraday() {
        Tf::D1
    } else {
        tf
    }
}

enum Drag {
    Pan,
    Move { id: u64, handle: Option<usize>, from: Pos2, orig: Vec<(f64, f64)>, moved: bool },
}

struct Cached {
    ind: Indicator,
    rev: u64,
    tf: Tf,
    out: Rc<Computed>,
}

type Snapshot = (String, Vec<Drawing>);

/// Things about a chart that are not saved.
#[derive(Default)]
pub struct ChartRt {
    cache: HashMap<u64, Cached>,
    symbol: String,
    ha: (u64, Option<(String, Tf)>, Rc<Vec<Candle>>),
    draft: Option<Drawing>,
    press: Pos2,
    pub selected: Option<u64>,
    drag: Option<Drag>,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    last_edit: f64,
    seen_bar: Option<(String, Tf, i64)>,
    measure: Option<Measure>,
    /// The text that is being typed, and whether the cursor still has to go there.
    typing: Option<(u64, bool)>,
    /// Where each text was painted.
    notes: HashMap<u64, Rect>,
}

struct Measure {
    from: (f64, f64),
    to: (f64, f64),
    /// Still following the mouse.
    live: bool,
}

impl ChartRt {
    /// Remember the drawings as they are now, so the next change can be undone.
    pub fn remember(&mut self, st: &mut ChartState) {
        let sym = st.sym.symbol.clone();
        self.undo.push((sym, st.list().clone()));
        if self.undo.len() > 100 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    pub fn step(&mut self, st: &mut ChartState, back: bool) {
        let (from, to) = if back { (&mut self.undo, &mut self.redo) } else { (&mut self.redo, &mut self.undo) };
        if let Some((sym, list)) = from.pop() {
            let now = std::mem::replace(st.drawings.entry(sym.clone()).or_default(), list);
            to.push((sym, now));
            self.cancel();
        }
    }

    pub fn delete_selected(&mut self, st: &mut ChartState) {
        if let Some(id) = self.selected.take() {
            self.remember(st);
            st.list().retain(|d| d.id != id);
        }
    }

    pub fn cancel(&mut self) {
        self.draft = None;
        self.selected = None;
        self.drag = None;
        self.measure = None;
        self.typing = None;
    }

    pub fn measuring(&self) -> bool {
        self.measure.is_some()
    }
}

pub struct Env<'a> {
    pub pal: &'a Palette,
    pub set: &'a mut Settings,
    pub series: &'a SeriesMap,
    pub fed: &'a [FedMove],
    pub tool: &'a mut Option<Tool>,
    pub active: bool,
    pub many: bool,
    /// Part of a selection of several charts.
    pub picked: bool,
    pub status: Option<Status>,
    /// Alerts to show.
    pub notes: &'a mut Vec<String>,
}

#[derive(Default)]
pub struct Out {
    pub clicked: bool,
    pub edit_indicator: Option<u64>,
    pub search: bool,
    pub retry: bool,
    /// Shift or Ctrl + click: add this chart to the selection or take it out.
    pub pick: bool,
}

/// Width of the price scale in a chart of this width.
pub fn axis_width(full: f32) -> f32 {
    if full < 430.0 { AXIS_W - 12.0 } else { AXIS_W }
}

pub fn show(ui: &mut Ui, full: Rect, id: Id, st: &mut ChartState, rt: &mut ChartRt, env: &mut Env) -> Out {
    let mut out = Out::default();
    let pal = *env.pal;
    let tf = st.data_tf();
    let key = (st.sym.symbol.clone(), tf);
    let empty = Series::default();
    let series = env.series.get(&key).unwrap_or(&empty);
    let raw = &series.candles;
    let sym = st.sym.symbol.clone();
    let fmt = |p: f64| fmt_price(&sym, p);

    // ---- indicator maths, only redone when data or settings change ----
    if rt.symbol != sym {
        rt.cache.clear();
        rt.symbol = sym.clone();
        rt.cancel();
    }
    rt.cache.retain(|id, _| st.indicators.iter().any(|i| i.id == *id));
    let mut computed: HashMap<u64, Rc<Computed>> = HashMap::new();
    for ind in &st.indicators {
        let fresh = rt.cache.get(&ind.id).is_some_and(|c| c.rev == series.rev && c.tf == tf && c.ind == *ind);
        if !fresh {
            let o = Rc::new(compute(ind, raw, tf));
            rt.cache.insert(ind.id, Cached { ind: ind.clone(), rev: series.rev, tf, out: o });
        }
        computed.insert(ind.id, rt.cache[&ind.id].out.clone());
    }
    let mut ha = Rc::default();
    if st.style == ChartStyle::HeikinAshi {
        if rt.ha.0 != series.rev || rt.ha.1.as_ref() != Some(&key) {
            rt.ha = (series.rev, Some(key.clone()), Rc::new(heikin_ashi(raw)));
        }
        ha = rt.ha.2.clone();
    }
    let bars: &[Candle] = if st.style == ChartStyle::HeikinAshi { &ha } else { raw };
    pattern_alerts(st, rt, raw, tf, &computed, env.notes);

    // ---- areas ----
    let painter = ui.painter_at(full);
    let round = if pal.glass { 10.0 } else { 0.0 };
    painter.rect_filled(full, round, pal.bg);
    // Many charts at once, or a phone: less text.
    let small = full.width() < 430.0;
    let axis = axis_width(full.width());
    let inner = Rect::from_min_max(full.min, pos2(full.right() - axis, full.bottom() - AXIS_H));
    let shown = |overlay: bool| -> Vec<usize> {
        let ok = |i: &usize| st.indicators[*i].visible && st.indicators[*i].kind.def().overlay == overlay;
        if st.hide_indicators {
            vec![]
        } else {
            (0..st.indicators.len()).filter(ok).collect()
        }
    };
    let (overlays, panes) = (shown(true), shown(false));
    let want: f32 = panes.iter().map(|&i| st.indicators[i].pane).sum();
    let k = if want > 0.7 { 0.7 / want } else { 1.0 };
    let mut bottom = inner.bottom();
    let mut pane_rects = vec![];
    for &i in panes.iter().rev() {
        let h = inner.height() * st.indicators[i].pane * k;
        pane_rects.push((i, Rect::from_min_max(pos2(inner.left(), bottom - h), pos2(inner.right(), bottom))));
        bottom -= h;
    }
    let main = Rect::from_min_max(inner.min, pos2(inner.right(), bottom));
    if main.width() < 40.0 || main.height() < 40.0 {
        return out;
    }

    // ---- mouse: the areas come first, so buttons added later win the clicks ----
    let resp = ui.interact(main, id.with("main"), Sense::click_and_drag());
    let input = ui.input(|i| DrawInput {
        // A finger has no position any more once it lifts, but that last one ends a drawing.
        mouse: i.pointer.latest_pos().or(i.pointer.interact_pos()),
        pressed: i.pointer.primary_pressed(),
        released: i.pointer.primary_released(),
        down: i.pointer.primary_down(),
        secondary: i.pointer.secondary_pressed(),
        shift: i.modifiers.shift,
        // On the active chart, Shift + click measures.
        pick: i.modifiers.command || (i.modifiers.shift && !env.active && env.tool.is_none()),
        twice: i.pointer.button_double_clicked(egui::PointerButton::Primary),
        main,
    });
    let mouse = input.mouse;
    out.pick = env.many && input.pick && input.pressed && resp.is_pointer_button_down_on();
    let (scroll, zoom) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta()));
    let mut hovering = resp.hovered();
    let mut pan = vec2(0.0, 0.0);
    for (i, r) in &pane_rects {
        let pr = ui.interact(*r, id.with(("pane", st.indicators[*i].id)), Sense::click_and_drag());
        hovering |= pr.hovered();
        pan.x += pr.drag_delta().x;
        out.clicked |= pr.is_pointer_button_down_on();
        out.pick |= env.many && input.pick && input.pressed && pr.is_pointer_button_down_on();
        let edge = Rect::from_min_max(pos2(r.left(), r.top() - 3.0), pos2(full.right(), r.top() + 3.0));
        let er = ui.interact(edge, id.with(("edge", st.indicators[*i].id)), Sense::drag()).on_hover_and_drag_cursor(CursorIcon::ResizeVertical);
        if er.dragged() {
            let p = &mut st.indicators[*i].pane;
            *p = (*p - er.drag_delta().y / inner.height()).clamp(0.06, 0.7);
        }
    }
    let price_axis = Rect::from_min_max(main.right_top(), pos2(full.right(), main.bottom()));
    let time_axis = Rect::from_min_max(inner.left_bottom(), pos2(inner.right(), full.bottom()));
    let py = ui.interact(price_axis, id.with("price"), Sense::click_and_drag()).on_hover_and_drag_cursor(CursorIcon::ResizeVertical);
    let px = ui.interact(time_axis, id.with("time"), Sense::click_and_drag()).on_hover_and_drag_cursor(CursorIcon::ResizeHorizontal);
    out.clicked |= resp.is_pointer_button_down_on() || py.is_pointer_button_down_on() || px.is_pointer_button_down_on();

    let n = raw.len();
    let last = n as f64 - 1.0;
    if hovering && n > 0 {
        let gap = main.right() - mouse.map_or(main.right(), |m| m.x);
        // Wheel zooms around the mouse; with Shift, or sideways, it scrolls through time.
        let factor = if zoom != 1.0 {
            zoom
        } else if input.shift {
            1.0
        } else {
            (scroll.y * 0.0025).exp()
        };
        if factor != 1.0 {
            let under = last + st.offset - (gap / st.spacing) as f64;
            st.spacing = (st.spacing * factor).clamp(0.3, 80.0);
            st.offset = under + (gap / st.spacing) as f64 - last;
        }
        pan.x += scroll.x;
    }
    if px.dragged() {
        st.spacing = (st.spacing * (px.drag_delta().x * -0.005).exp()).clamp(0.3, 80.0);
    }
    if px.double_clicked() {
        st.spacing = 8.0;
        st.offset = 8.0;
    }
    if py.dragged() {
        st.auto_y = false;
        st.y = zoom_y(st.y, (py.drag_delta().y as f64 * 0.005).exp(), st.log);
    }
    if py.double_clicked() {
        st.auto_y = true;
    }
    if matches!(rt.drag, Some(Drag::Pan)) && resp.dragged() {
        pan += resp.drag_delta();
    }
    if n > 0 {
        st.offset -= (pan.x / st.spacing) as f64;
        // Never lose the data off either side.
        let width = (main.width() / st.spacing) as f64;
        let least = (2.0 - last).min(0.0);
        st.offset = st.offset.clamp(least, (width - 2.0).max(least));
    }
    let mut v = View { r: main, c: raw, tf, right: last + st.offset, sp: st.spacing, lo: st.y.0, hi: st.y.1, log: st.log };
    if st.auto_y {
        let (mut lo, mut hi) = bars[v.visible()].iter().fold((f64::MAX, f64::MIN), |a, c| (a.0.min(c.l), a.1.max(c.h)));
        if lo > hi {
            (lo, hi) = (0.0, 1.0);
        }
        // Keep the newest prices clear of the title in low charts.
        let head = (330.0 / main.height() as f64).clamp(1.0, 5.0);
        if st.log && lo > 0.0 {
            let pad = ((hi / lo).ln() * 0.09).max(1e-4);
            (lo, hi) = (lo * (-pad).exp(), hi * (pad * head).exp());
        } else {
            let pad = ((hi - lo) * 0.09).max(hi.abs() * 1e-4).max(1e-9);
            (lo, hi) = (lo - pad, hi + pad * head);
        }
        st.y = (lo, hi);
    } else if pan.y != 0.0 {
        let (a, b) = (v.f(v.lo), v.f(v.hi));
        let s = (b - a) * (pan.y / main.height()) as f64;
        st.y = if st.log { ((a + s).exp(), (b + s).exp()) } else { (a + s, b + s) };
    }
    (v.lo, v.hi) = st.y;
    v.log = st.log && v.lo > 0.0;

    // ---- background ----
    let labels = time_labels(&v);
    if env.set.grid {
        let line = Stroke::new(1.0_f32, pal.grid);
        for (x, _, _) in &labels {
            painter.vline(*x, inner.y_range(), line);
        }
        for p in ticks(&v) {
            painter.hline(main.x_range(), v.y(p), line);
        }
    }
    let mp = ui.painter_at(main);
    let up = Color32::from_rgb(env.set.up[0], env.set.up[1], env.set.up[2]);
    let dn = Color32::from_rgb(env.set.down[0], env.set.down[1], env.set.down[2]);
    let vis = v.visible();
    for &i in &overlays {
        paint_sessions(&mp, &v, &st.indicators[i]);
    }
    if st.fed_marks && n > 0 {
        let mut free = f32::MIN;
        for m in env.fed {
            let i = v.index(m.t as f64);
            let x = v.x(i);
            if i < 0.0 || i > last + 1.0 || x < main.left() {
                continue;
            }
            // Raises are red and cuts green, as in MarketDesk.
            let c = if m.delta > 0.0 { dn } else { up };
            stroke_path(&mp, &[pos2(x, main.top()), pos2(x, main.bottom())], Stroke::new(1.0_f32, c.gamma_multiply(0.5)), 1);
            if x > free {
                tag(&mp, pos2(x, main.bottom() - 4.0), Align2::CENTER_BOTTOM, format!("{}%", m.rate), c, contrast(c));
                free = x + 44.0;
            }
        }
    }

    // ---- prices and overlay indicators ----
    for &i in &overlays {
        paint_plots(&mp, &v, &on_paper(&st.indicators[i], &pal), &computed[&st.indicators[i].id], false);
    }
    paint_price(&mp, &v, bars, st.style, up, dn, &pal);
    for &i in &overlays {
        paint_plots(&mp, &v, &on_paper(&st.indicators[i], &pal), &computed[&st.indicators[i].id], true);
    }

    // ---- compared symbols, each on its own scale ----
    let crosshair = mouse.filter(|m| hovering && inner.contains(*m));
    let under = crosshair.map(|m| v.i(m.x).round()).filter(|i| *i >= 0.0 && *i <= last).map(|i| i as usize);
    let at = under.or(n.checked_sub(1));
    let mut compare_vals = vec![];
    for c in &st.compare {
        let other = env.series.get(&(c.sym.symbol.clone(), data_tf(&c.sym.symbol, tf))).map_or(&[][..], |s| &s.candles);
        let value = |t: i64| other.partition_point(|x| x.t <= t).checked_sub(1).map(|j| other[j].c);
        compare_vals.push(at.and_then(|i| value(raw[i].t)));
        if !c.visible || other.is_empty() {
            continue;
        }
        let mut vals = vec![f64::NAN; n];
        let (mut lo, mut hi) = (f64::MAX, f64::MIN);
        for k in vis.clone() {
            if let Some(x) = value(raw[k].t) {
                vals[k] = x;
                (lo, hi) = (lo.min(x), hi.max(x));
            }
        }
        if hi >= lo {
            let pad = ((hi - lo) * 0.1).max(hi.abs() * 1e-4).max(1e-9);
            let cv = View { r: main, c: raw, tf, right: v.right, sp: v.sp, lo: lo - pad, hi: hi + pad, log: false };
            paint_series(&mp, &cv, &vals, Stroke::new(1.8_f32, rgba(c.color)));
        }
    }

    // ---- drawings ----
    if !out.pick && !take_measure(&v, rt, env, &resp, &input) {
        handle_drawings(ui, &v, st, rt, env, &resp, input);
    }
    if !st.hide_drawings {
        let y = |p: f64| v.y(p);
        for d in st.drawings.get(&sym).into_iter().flatten().chain(rt.draft.iter()) {
            let s: Vec<Pos2> = d.pts.iter().map(|p| v.pos(*p)).collect();
            let handles = rt.selected == Some(d.id) || (d.id == 0 && d.tool != Tool::Brush);
            if d.tool == Tool::Text {
                // Words being typed are shown by the text field instead.
                if rt.typing.is_none_or(|t| t.0 != d.id) {
                    let b = d.note.paint(&mp, s[0], rgba(d.look.color));
                    if handles {
                        stroke_path(&mp, &[b.left_top(), b.right_top(), b.right_bottom(), b.left_bottom(), b.left_top()], Stroke::new(1.0_f32, pal.accent), 1);
                    }
                    rt.notes.insert(d.id, b);
                }
                continue;
            }
            d.paint(&mp, &s, main, &y, &fmt, handles, pal.solid);
        }
    }

    if let Some(m) = &rt.measure {
        let (a, b) = (v.pos(m.from), v.pos(m.to));
        paint_measure(&mp, a, b, main, m.to.1 >= m.from.1, &distance_text(&v, m.from, m.to, &sym));
    }

    // ---- separate panes ----
    for (i, r) in &pane_rects {
        let ind = &on_paper(&st.indicators[*i], &pal);
        let o = &computed[&ind.id];
        let pp = ui.painter_at(*r);
        let (lo, hi) = o.range.unwrap_or_else(|| {
            let (mut lo, mut hi) = (f64::MAX, f64::MIN);
            for p in &o.plots {
                let (Plot::Line { v, .. } | Plot::Hist { v, .. }) = p else { continue };
                for x in v[vis.clone()].iter().filter(|x| x.is_finite()) {
                    (lo, hi) = (lo.min(*x), hi.max(*x));
                }
            }
            let pad = ((hi - lo) * 0.08).max(1e-9);
            if lo > hi {
                (0.0, 1.0)
            } else {
                (lo - pad, hi + pad)
            }
        });
        let pv = View { r: r.shrink2(vec2(0.0, 4.0)), c: raw, tf, right: v.right, sp: v.sp, lo, hi, log: false };
        for l in &o.levels {
            stroke_path(&pp, &[pos2(r.left(), pv.y(*l)), pos2(r.right(), pv.y(*l))], Stroke::new(1.0_f32, pal.muted.gamma_multiply(0.6)), 1);
        }
        paint_plots(&pp, &pv, ind, o, false);
        paint_plots(&pp, &pv, ind, o, true);
        painter.hline(full.x_range(), r.top(), Stroke::new(1.0_f32, pal.border));
        let marks = if o.levels.len() > 1 { o.levels.clone() } else { ticks(&pv) };
        for p in marks {
            let y = pv.y(p);
            if r.shrink(6.0).y_range().contains(y) {
                painter.text(pos2(inner.right() + 8.0, y), Align2::LEFT_CENTER, short(p), FontId::proportional(11.0), pal.muted);
            }
        }
        if let Some(m) = crosshair.filter(|m| r.contains(*m)) {
            tag(&painter, pos2(inner.right() + 2.0, m.y), Align2::LEFT_CENTER, short(pv.price(m.y)), pal.tag, pal.text);
        }
    }

    // ---- axes ----
    painter.vline(inner.right(), full.y_range(), Stroke::new(1.0_f32, pal.border));
    painter.hline(full.x_range(), inner.bottom(), Stroke::new(1.0_f32, pal.border));
    if n > 0 {
        for p in ticks(&v) {
            let y = v.y(p);
            if main.shrink(7.0).y_range().contains(y) {
                painter.text(pos2(inner.right() + 8.0, y), Align2::LEFT_CENTER, fmt(p), FontId::proportional(11.5), pal.muted);
            }
        }
    }
    for (x, t, strong) in labels {
        let c = if strong { pal.text } else { pal.muted };
        painter.text(pos2(x, inner.bottom() + AXIS_H / 2.0), Align2::CENTER_CENTER, t, FontId::proportional(11.5), c);
    }
    for d in st.drawings.get(&sym).into_iter().flatten().filter(|d| d.tool == Tool::HLine && !st.hide_drawings) {
        let y = v.y(d.pts[0].1);
        if main.y_range().contains(y) {
            let c = opaque(d.look.color);
            tag(&painter, pos2(inner.right() + 2.0, y), Align2::LEFT_CENTER, fmt(d.pts[0].1), c, contrast(c));
        }
    }
    if let Some(b) = raw.last() {
        let y = v.y(b.c);
        let c = if b.c >= b.o { up } else { dn };
        if main.y_range().contains(y) {
            stroke_path(&mp, &[pos2(main.left(), y), pos2(main.right(), y)], Stroke::new(1.0_f32, c.gamma_multiply(0.8)), 2);
            tag(&painter, pos2(inner.right() + 2.0, y), Align2::LEFT_CENTER, fmt(b.c), c, contrast(c));
        }
    }
    for &i in &overlays {
        let ind = &st.indicators[i];
        if ind.kind == Kind::TrendCloud && ind.flags[tc::F_RISK] {
            paint_risk(&mp, main, ind, computed[&ind.id].atr, raw.last(), &fmt, &pal, up, dn);
        }
    }

    // ---- crosshair ----
    if let Some(m) = crosshair {
        let x = v.x(v.i(m.x).round());
        let s = Stroke::new(1.0_f32, pal.muted.gamma_multiply(0.8));
        stroke_path(&painter, &[pos2(x, inner.top()), pos2(x, inner.bottom())], s, 1);
        stroke_path(&painter, &[pos2(inner.left(), m.y), pos2(inner.right(), m.y)], s, 1);
        if main.contains(m) {
            tag(&painter, pos2(inner.right() + 2.0, m.y), Align2::LEFT_CENTER, fmt(v.price(m.y)), pal.tag, pal.text);
        }
        if n > 0 {
            let f = if tf.intraday() { "%a %-d %b %Y  %H:%M" } else { "%a %-d %b %Y" };
            let text = when(v.time(v.i(m.x).round()), tf.intraday(), f);
            let x = x.max(inner.left() + 70.0).min(inner.right() - 70.0);
            tag(&painter, pos2(x, inner.bottom() + 3.0), Align2::CENTER_TOP, text, pal.tag, pal.text);
        }
    }

    // ---- messages ----
    if n == 0 {
        if let Some(e) = &series.error {
            let r = Rect::from_center_size(main.center(), vec2(360.0_f32.min(main.width()), 90.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(r).id_salt(id.with("err")), |ui| {
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(e).color(pal.muted));
                    out.retry = ui.button("Try again").clicked();
                });
            });
        } else {
            mp.text(main.center(), Align2::CENTER_CENTER, "Loading...", FontId::proportional(14.0), pal.muted);
        }
    }

    let facts = Facts { small, tight: full.width() < 620.0, bars, at, computed: &computed, compare: &compare_vals, up, dn, status: env.status.as_ref(), active: env.active, many: env.many };
    legend(ui, id, main, &pane_rects, st, &pal, &facts, &mut out);
    type_text(ui, id, &v, st, rt, env);
    drawing_bar(ui, id, main, st, rt, env);
    if env.many && (env.active || env.picked) {
        let w = if env.active { 2.0_f32 } else { 1.2 };
        painter.rect_stroke(full.shrink(0.5), round, Stroke::new(w, pal.accent), egui::StrokeKind::Inside);
        if env.picked && !env.active {
            painter.rect_filled(full, round, pal.accent.gamma_multiply(0.05));
        }
    } else if pal.glass {
        painter.rect_stroke(full, round, Stroke::new(1.0_f32, pal.border), egui::StrokeKind::Inside);
    }
    out
}

/// White lines would vanish on a light chart.
fn on_paper<'a>(ind: &'a Indicator, pal: &Palette) -> std::borrow::Cow<'a, Indicator> {
    if pal.dark || !ind.styles.iter().any(|s| s.color[..3] == [255; 3]) {
        return std::borrow::Cow::Borrowed(ind);
    }
    let mut i = ind.clone();
    i.styles.iter_mut().filter(|s| s.color[..3] == [255; 3]).for_each(|s| s.color[..3].copy_from_slice(&[50, 54, 66]));
    std::borrow::Cow::Owned(i)
}

/// What the measure tool says about the way from one point to another.
fn distance_text(v: &View, a: (f64, f64), b: (f64, f64), sym: &str) -> Vec<String> {
    let d = b.1 - a.1;
    let pct = if a.1 != 0.0 { d / a.1 * 100.0 } else { 0.0 };
    let sign = if d >= 0.0 { "+" } else { "" };
    let (i, j) = (v.index(a.0).round(), v.index(b.0).round());
    let secs = (b.0 - a.0).abs() as i64;
    let (days, h, m) = (secs / 86400, secs % 86400 / 3600, secs % 3600 / 60);
    let time: Vec<String> = [(days, "d"), (h, "h"), (m, "m")].iter().filter(|x| x.0 > 0).map(|x| format!("{}{}", x.0, x.1)).collect();
    let bars = (j - i) as i64;
    let mut out = vec![
        format!("{sign}{} ({pct:+.2}%)", fmt_like(sym, d, b.1)),
        format!("{bars} {}{}", if bars.abs() == 1 { "bar" } else { "bars" }, if time.is_empty() { String::new() } else { format!(", {}{}", if bars < 0 { "-" } else { "" }, time.join(" ")) }),
    ];
    let n = v.c.len() as f64;
    let (from, to) = (i.min(j).clamp(0.0, n) as usize, (i.max(j) + 1.0).clamp(0.0, n) as usize);
    let vol: f64 = v.c[from..to].iter().map(|c| c.v).sum();
    if vol > 0.0 {
        out.push(format!("Vol {}", fmt_vol(vol)));
    }
    out
}

/// The measure tool. Returns true when it used the mouse. Like on TradingView: Shift + click starts,
/// the next click fixes the end, and one more takes it away. Dragging works as well.
fn take_measure(v: &View, rt: &mut ChartRt, env: &mut Env, resp: &egui::Response, i: &DrawInput) -> bool {
    let press = i.pressed && (resp.is_pointer_button_down_on() || resp.clicked());
    let in_hand = *env.tool == Some(Tool::Measure);
    if !env.active && !press {
        rt.measure = None;
    }
    let Some(m) = i.mouse.filter(|_| !v.c.is_empty()) else { return in_hand || rt.measuring() };
    if in_hand && resp.hovered() {
        resp.ctx.set_cursor_icon(CursorIcon::Crosshair);
    }
    if i.secondary && resp.hovered() && (in_hand || rt.measuring()) {
        rt.measure = None;
        *env.tool = None;
        return true;
    }
    let at = v.point(m.clamp(i.main.min, i.main.max), true, env.set.magnet);
    match &mut rt.measure {
        Some(k) if k.live => {
            k.to = at;
            if press || (i.released && m.distance(rt.press) > 6.0) {
                k.live = false;
                if in_hand {
                    *env.tool = None;
                }
            }
            true
        }
        Some(_) if press && !i.shift && !in_hand => {
            rt.measure = None;
            true
        }
        _ if press && (in_hand || (i.shift && env.tool.is_none())) => {
            rt.selected = None;
            rt.typing = None;
            rt.press = m;
            rt.measure = Some(Measure { from: at, to: at, live: true });
            true
        }
        _ => in_hand,
    }
}

/// The field for the words of a text drawing, right where they will stand.
fn type_text(ui: &mut Ui, id: Id, v: &View, st: &mut ChartState, rt: &mut ChartRt, env: &Env) {
    let Some((which, fresh)) = rt.typing else { return };
    let before = st.list().len();
    let Some(d) = st.drawings.get_mut(&st.sym.symbol).and_then(|l| l.iter_mut().find(|d| d.id == which)) else {
        rt.typing = None;
        return;
    };
    let at = v.pos(d.pts[0]);
    let col = rgba(d.look.color);
    let note = d.note.clone();
    let back = note.back.map_or(env.pal.solid.gamma_multiply(0.85), rgba);
    let r = egui::Area::new(id.with("type")).order(egui::Order::Middle).fixed_pos(at).constrain_to(v.r).show(ui.ctx(), |ui| {
        let mut lay = |ui: &Ui, t: &dyn egui::TextBuffer, _: f32| {
            let mut j = note.job(t.as_str(), col);
            j.halign = egui::Align::LEFT;
            ui.fonts_mut(|f| f.layout_job(j))
        };
        let wide = ui.fonts_mut(|f| f.layout_job(note.job(&d.note.text, col))).rect.width();
        ui.add(
            egui::TextEdit::multiline(&mut d.note.text)
                .desired_rows(1)
                .desired_width((wide + note.size).max(note.size * 5.0))
                .margin(PAD)
                .background_color(back)
                .hint_text(RichText::new("Text").size(note.size))
                .layouter(&mut lay),
        )
    });
    if fresh {
        // Letting go of the mouse would take the focus away again, so wait for that.
        r.inner.request_focus();
        let busy = ui.input(|i| i.pointer.any_down() || i.pointer.any_released());
        rt.typing = Some((which, busy));
    } else if r.inner.lost_focus() && !egui::Popup::is_any_open(ui.ctx()) {
        // A click on the format bar is not the end of typing.
        let on_bar = ui.input(|i| i.pointer.interact_pos()).zip(egui::AreaState::load(ui.ctx(), id.with("bar"))).is_some_and(|(m, a)| a.rect().contains(m));
        if on_bar && ui.input(|i| i.pointer.any_down() || i.pointer.any_released()) {
            rt.typing = Some((which, true));
        } else {
            rt.typing = None;
        }
    }
    if rt.typing.is_none() {
        st.list().retain(|d| d.id != which || !d.note.text.trim().is_empty());
        if st.list().len() < before {
            rt.selected = None;
            // A new text that stayed empty never happened.
            if rt.undo.last().is_some_and(|u| !u.1.iter().any(|d| d.id == which)) {
                rt.undo.pop();
            }
        }
    }
}

/// Tell about Trend Cloud patterns and divergences once, when the bar that made them has closed.
fn pattern_alerts(st: &ChartState, rt: &mut ChartRt, c: &[Candle], tf: Tf, computed: &HashMap<u64, Rc<Computed>>, notes: &mut Vec<String>) {
    if c.len() < 2 {
        return;
    }
    let closed = c.len() - 2;
    let key = (st.sym.symbol.clone(), tf, c[closed].t);
    let next_bar = rt.seen_bar.as_ref().is_some_and(|s| s.0 == key.0 && s.1 == key.1 && s.2 < key.2);
    rt.seen_bar = Some(key);
    if !next_bar {
        return;
    }
    for ind in st.indicators.iter().filter(|i| i.kind == Kind::TrendCloud && i.flags[tc::F_ALERT]) {
        for p in &computed[&ind.id].plots {
            let Plot::Marks { m, .. } = p else { continue };
            for k in m.iter().filter(|k| k.i == closed) {
                let side = if k.up { "Bullish" } else { "Bearish" };
                let what = if k.strike { "3-line strike" } else { "engulfing candle" };
                notes.push(format!("{side} {what} on {} {}", st.sym.name, tf.label()));
            }
        }
    }
    for ind in st.indicators.iter().filter(|i| i.kind == Kind::RsiDivergence && i.flags[rd::F_ALERT]) {
        for p in &computed[&ind.id].plots {
            let Plot::Links { l, .. } = p else { continue };
            for k in l.iter().filter(|k| k.known == closed) {
                let (side, kind) = (if k.up { "bullish" } else { "bearish" }, if k.hidden { "Hidden " } else { "" });
                let t = format!("{kind}{side} RSI divergence on {} {}", st.sym.name, tf.label());
                notes.push(t[..1].to_uppercase() + &t[1..]);
            }
        }
    }
}

struct DrawInput {
    mouse: Option<Pos2>,
    pressed: bool,
    released: bool,
    down: bool,
    secondary: bool,
    shift: bool,
    pick: bool,
    twice: bool,
    main: Rect,
}

fn handle_drawings(ui: &Ui, v: &View, st: &mut ChartState, rt: &mut ChartRt, env: &mut Env, resp: &egui::Response, i: DrawInput) {
    // A quick tap can begin and end within one frame.
    let on_main = i.pressed && (resp.is_pointer_button_down_on() || resp.clicked());
    if !i.down {
        if let Some(Drag::Move { moved: false, .. }) = rt.drag {
            rt.undo.pop(); // nothing changed, so there is nothing to undo
        }
        rt.drag = None;
    }
    let Some(m) = i.mouse else { return };
    if v.c.is_empty() {
        return;
    }

    if let Some(tool) = *env.tool {
        if i.secondary && resp.hovered() {
            rt.draft = None;
            *env.tool = None;
            return;
        }
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
        }
        if !env.active && !on_main {
            rt.draft = None;
            return;
        }
        draw_new(v, st, rt, env, tool, m.clamp(i.main.min, i.main.max), on_main, &i);
        return;
    }
    rt.draft = None;
    if rt.typing.is_some() && !on_main {
        return;
    }
    if i.twice && resp.hovered() {
        if let Some(id) = st.list().iter().rev().find(|d| d.tool == Tool::Text && !d.locked && rt.notes.get(&d.id).is_some_and(|b| b.contains(m))).map(|d| d.id) {
            rt.remember(st);
            rt.selected = Some(id);
            rt.typing = Some((id, true));
            rt.drag = None;
            return;
        }
    }

    // Selecting and moving. Fingers need more room than a mouse.
    let reach = if cfg!(target_os = "android") { 2.2 } else { 1.0 };
    let screen = |d: &Drawing| -> Vec<Pos2> { d.pts.iter().map(|p| v.pos(*p)).collect() };
    let y = |p: f64| v.y(p);
    if rt.drag.is_none() && resp.hovered() && !st.hide_drawings {
        let handle = rt.selected.and_then(|id| {
            let d = st.list().iter().find(|d| d.id == id && !d.locked && d.tool != Tool::Text)?;
            let h = d.handles(&screen(d), i.main).iter().position(|h| h.distance(m) < 9.0 * reach)?;
            Some((id, (d.tool != Tool::Brush).then_some(h)))
        });
        let hit = handle.or_else(|| {
            let near = st.list().iter().rev().map(|d| match d.tool {
                Tool::Text => (d.id, rt.notes.get(&d.id).map_or(f32::MAX, |b| b.distance_to_pos(m))),
                _ => (d.id, d.distance(&screen(d), i.main, &y, m) - d.look.width / 2.0),
            });
            near.filter(|x| x.1 < 6.0 * reach).min_by(|a, b| a.1.total_cmp(&b.1)).map(|x| (x.0, None))
        });
        ui.ctx().set_cursor_icon(if hit.is_some() { CursorIcon::PointingHand } else { CursorIcon::Crosshair });
        if on_main {
            rt.selected = hit.map(|h| h.0);
            let free = hit.and_then(|(id, h)| st.list().iter().find(|d| d.id == id && !d.locked).map(|d| (id, h, d.pts.clone())));
            if let Some((id, handle, orig)) = free {
                rt.remember(st);
                rt.drag = Some(Drag::Move { id, handle, from: m, orig, moved: false });
            }
        }
    }
    if on_main && rt.drag.is_none() {
        rt.drag = Some(Drag::Pan);
    }
    match &mut rt.drag {
        Some(Drag::Pan) if resp.dragged() => ui.ctx().set_cursor_icon(CursorIcon::Grabbing),
        Some(Drag::Move { id, handle, from, orig, moved }) => {
            if !*moved && m.distance(*from) < 3.0 {
                return;
            }
            *moved = true;
            let Some(d) = st.drawings.get_mut(&st.sym.symbol).and_then(|l| l.iter_mut().find(|d| d.id == *id)) else { return };
            let snap = d.tool != Tool::Brush;
            match handle {
                Some(h) if *h < d.pts.len() => {
                    let mut p = v.point(m, snap, env.set.magnet);
                    if i.shift && d.pts.len() == 2 && d.tool != Tool::Rect {
                        p.1 = d.pts[1 - *h].1;
                    }
                    d.pts[*h] = p;
                }
                _ => {
                    // Shift by whole bars so that the shape does not change while it moves.
                    let di = v.i(m.x) - v.i(from.x);
                    let di = if snap { di.round() } else { di };
                    for (p, o) in d.pts.iter_mut().zip(orig.iter()) {
                        *p = (v.time(v.index(o.0) + di), v.price(v.y(o.1) + m.y - from.y));
                    }
                }
            }
        }
        _ => {}
    }
}

/// Both ways of drawing work: click each point, or press, drag and let go.
#[allow(clippy::too_many_arguments)]
fn draw_new(v: &View, st: &mut ChartState, rt: &mut ChartRt, env: &mut Env, tool: Tool, m: Pos2, on_main: bool, i: &DrawInput) {
    let brush = tool == Tool::Brush;
    let mut at = v.point(m, !brush, env.set.magnet && !brush);
    if rt.draft.as_ref().is_some_and(|d| d.tool != tool) {
        rt.draft = None;
    }
    let mut done = false;
    if let Some(d) = &mut rt.draft {
        let k = d.pts.len();
        if brush {
            if i.down && v.pos(d.pts[k - 1]).distance(m) > 2.0 {
                d.pts.push(at);
            }
            done = !i.down;
        } else {
            if i.shift && tool != Tool::Rect {
                at.1 = d.pts[k - 2].1; // Shift keeps the line level
            }
            d.pts[k - 1] = at;
            if on_main || (i.released && m.distance(rt.press) > 6.0) {
                let moved = v.pos(d.pts[k - 1]).distance(v.pos(d.pts[k - 2])) > 2.0;
                if moved && k >= tool.points() {
                    done = true;
                } else if moved {
                    d.pts.push(at);
                }
                rt.press = m;
            }
        }
    } else if on_main {
        rt.selected = None;
        rt.press = m;
        rt.draft = Some(fresh(tool, env.set, at));
        done = tool.points() == 1;
    }
    if done {
        let mut d = rt.draft.take().unwrap();
        rt.remember(st);
        d.id = st.take_id();
        // The brush stays in hand, as on TradingView; other tools are put away unless pinned.
        if !brush && (!env.set.keep_tool || tool == Tool::Text) {
            *env.tool = None;
            rt.selected = Some(d.id);
        }
        if tool == Tool::Text {
            rt.typing = Some((d.id, true));
        }
        st.hide_drawings = false;
        st.list().push(d);
    }
}

/// A new drawing in the last used style.
fn fresh(tool: Tool, set: &Settings, at: (f64, f64)) -> Drawing {
    let text = tool == Tool::Text;
    let mut d = Drawing::new(tool, if text { Look { color: set.text_color, ..Default::default() } } else { set.look.clone() }, at);
    if text {
        d.note = set.note.clone();
    }
    d
}

/// The floating bar with colour, thickness and so on, for the selected drawing or the tool in hand.
fn drawing_bar(ui: &mut Ui, id: Id, main: Rect, st: &mut ChartState, rt: &mut ChartRt, env: &mut Env) {
    if !env.active || (st.hide_drawings && env.tool.is_none()) || matches!(rt.drag, Some(Drag::Move { moved: true, .. })) {
        return;
    }
    let mut d = match *env.tool {
        Some(Tool::Measure) => return,
        Some(t) => fresh(t, env.set, (0.0, 0.0)),
        None => match rt.selected.and_then(|s| st.list().iter().find(|d| d.id == s).cloned()) {
            Some(d) => d,
            None => return,
        },
    };
    let editing = env.tool.is_none();
    let before = d.clone();
    let act = egui::Area::new(id.with("bar"))
        .order(egui::Order::Middle)
        .pivot(Align2::CENTER_TOP)
        .fixed_pos(pos2(main.center().x, main.top() + 30.0))
        .constrain(true)
        .default_width((ui.ctx().content_rect().width() - 20.0).min(620.0))
        .show(ui.ctx(), |ui| look_bar(ui, env.pal, &mut d, editing))
        .inner;
    if d != before {
        // The next drawing starts with the same look.
        if d.tool == Tool::Text {
            (env.set.text_color, env.set.note) = (d.look.color, Note { text: String::new(), ..d.note.clone() });
        } else {
            env.set.look = d.look.clone();
        }
        if editing {
            let now = ui.input(|i| i.time);
            if now - rt.last_edit > 1.0 {
                rt.remember(st);
            }
            rt.last_edit = now;
            if let Some(x) = st.list().iter_mut().find(|x| x.id == d.id) {
                *x = d.clone();
            }
        }
    }
    match act {
        Some(BarAction::Write) => {
            rt.remember(st);
            rt.typing = rt.selected.map(|s| (s, true));
        }
        Some(BarAction::Delete) => {
            rt.typing = None;
            rt.delete_selected(st);
        }
        Some(BarAction::Clone) => {
            rt.remember(st);
            let shift = (st.y.1 - st.y.0) * 0.04;
            d.id = st.take_id();
            d.locked = false;
            d.pts.iter_mut().for_each(|p| p.1 -= shift);
            rt.selected = Some(d.id);
            st.list().push(d);
        }
        None => {}
    }
}

/// What the legend reports on.
struct Facts<'a> {
    small: bool,
    tight: bool,
    bars: &'a [Candle],
    at: Option<usize>,
    computed: &'a HashMap<u64, Rc<Computed>>,
    compare: &'a [Option<f64>],
    up: Color32,
    dn: Color32,
    status: Option<&'a Status>,
    active: bool,
    many: bool,
}

impl Facts<'_> {
    fn values(&self, sym: &str, ind: &Indicator, pal: &Palette) -> Vec<(String, Color32)> {
        let (Some(i), Some(o)) = (self.at, self.computed.get(&ind.id)) else { return vec![] };
        let ind = &*on_paper(ind, pal);
        let mut v = vec![];
        for p in &o.plots {
            match p {
                Plot::Line { v: l, style, trend } if ind.styles[*style].visible && l.get(i).is_some_and(|x| x.is_finite()) => {
                    let c = trend.as_ref().map_or(*style, |t| if t.0[i] { t.1 } else { t.2 });
                    let text = if ind.kind.def().overlay { fmt_price(sym, l[i]) } else { short(l[i]) };
                    v.push((*style, text, opaque(ind.styles[c].color)));
                }
                Plot::Heat { v: l, heat, style, colors } if ind.styles[*style].visible && l.get(i).is_some_and(|x| x.is_finite()) => {
                    let c = colors[if heat[i] < 0.4 { 0 } else if heat[i] <= 0.6 { 1 } else { 2 }];
                    v.push((*style, short(l[i]), opaque(ind.styles[c].color)));
                }
                Plot::Volume { .. } => v.push((0, self.bars.get(i).map_or(String::new(), |b| fmt_vol(b.v)), pal.muted)),
                _ => {}
            }
        }
        v.sort_by_key(|x| x.0);
        v.dedup_by_key(|x| x.1.clone());
        v.into_iter().map(|x| (x.1, x.2)).collect()
    }
}

#[derive(Clone, Copy)]
enum RowAct {
    Toggle(u64),
    Edit(u64),
    Remove(u64),
}

fn indicator_row(ui: &mut Ui, ind: &Indicator, on: bool, narrow: bool, vals: Vec<(String, Color32)>, pal: &Palette) -> Option<RowAct> {
    let mut act = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let title = if narrow { ind.kind.def().name.to_string() } else { ind.title() };
        if touch() {
            // One large target; hiding and removing are in the settings.
            let color = if on { pal.text } else { pal.muted.gamma_multiply(0.7) };
            let b = egui::Button::new(RichText::new(format!("{title}  {}", ic::CARET_DOWN)).size(12.5).color(color)).fill(pal.raised).corner_radius(8).min_size(vec2(0.0, 28.0));
            if ui.add(b).clicked() {
                act = Some(RowAct::Edit(ind.id));
            }
            for (t, c) in vals.into_iter().filter(|_| on) {
                ui.label(RichText::new(t).size(12.0).color(c));
            }
            return;
        }
        ui.label(RichText::new(title).size(12.0).color(if on { pal.text } else { pal.muted.gamma_multiply(0.7) }));
        let (eye, tip) = if on { (ic::EYE, "Hide") } else { (ic::EYE_SLASH, "Show") };
        if icon_button(ui, eye, 14.0, tip, false).clicked() {
            act = Some(RowAct::Toggle(ind.id));
        }
        if icon_button(ui, ic::GEAR_SIX, 14.0, "Settings", false).clicked() {
            act = Some(RowAct::Edit(ind.id));
        }
        if icon_button(ui, ic::X, 13.0, "Remove", false).clicked() {
            act = Some(RowAct::Remove(ind.id));
        }
        if on {
            for (t, c) in vals {
                ui.label(RichText::new(t).size(12.0).color(c));
            }
        }
    });
    act
}

#[allow(clippy::too_many_arguments)]
fn legend(ui: &mut Ui, id: Id, main: Rect, panes: &[(usize, Rect)], st: &mut ChartState, pal: &Palette, f: &Facts, out: &mut Out) {
    let sym = st.sym.symbol.clone();
    let mut act = None;
    let mut drop_compare = None;
    // No room for long texts or for the values of indicators.
    let narrow = main.width() < 330.0;
    let values = |ind: &Indicator| if narrow { vec![] } else { f.values(&sym, ind, pal) };
    // The buttons of the window are at the right.
    let r = Rect::from_min_max(main.min + vec2(10.0, 6.0), pos2(main.right() - if f.many { 56.0 } else { 32.0 } + if touch() { 14.0 } else { 0.0 }, main.bottom()));
    ui.scope_builder(egui::UiBuilder::new().max_rect(r).id_salt(id.with("legend")), |ui| {
        ui.set_clip_rect(ui.clip_rect().intersect(main));
        ui.spacing_mut().item_spacing.y = 1.0;
        ui.spacing_mut().interact_size.y = 19.0;
        ui.horizontal_wrapped(|ui| {
            let name = if f.small && st.sym.name.len() > 13 { ticker(&st.sym.symbol) } else { st.sym.name.clone() };
            let t = RichText::new(format!("{name}  ·  {}", st.data_tf().label())).size(if f.small { 13.0 } else { 14.5 }).strong().color(pal.text);
            if ui.add(egui::Button::new(t).frame(false)).on_hover_text("Change symbol").clicked() {
                out.search = true;
            }
            if let Some(s) = f.status {
                let c = match s.state {
                    State::Open => f.up,
                    State::Extended => Color32::from_rgb(255, 170, 40),
                    State::Closed => pal.muted,
                };
                // Small charts show the words only on the chosen one.
                let words = !f.tight || f.active;
                let short = match s.state {
                    State::Open => "Open",
                    State::Extended => "Extended",
                    State::Closed => "Closed",
                };
                let text = if words { format!(" {}", if narrow { short } else { &s.text }) } else { String::new() };
                let g = ui.painter().layout_no_wrap(text, FontId::proportional(12.0), c);
                let (b, resp) = ui.allocate_exact_size(vec2(g.size().x + 12.0, 19.0), Sense::hover());
                ui.painter().circle_filled(pos2(b.left() + 5.0, b.center().y), 3.5, c);
                ui.painter().galley(pos2(b.left() + 8.0, b.center().y - g.size().y / 2.0), g, c);
                resp.on_hover_text(format!("{}\nTimes are in your own time zone. Holidays are only known on the day itself.", s.text));
            }
            if let Some((i, b)) = f.at.and_then(|i| f.bars.get(i).map(|b| (i, b))) {
                let prev = if i > 0 { f.bars[i - 1].c } else { b.o };
                let c = if b.c >= b.o { f.up } else { f.dn };
                ui.spacing_mut().item_spacing.x = 3.0;
                // Small charts only have room for the change; the price is on the scale.
                let all = [("O", b.o), ("H", b.h), ("L", b.l), ("C", b.c)];
                for (k, x) in all.iter().filter(|_| !f.small && main.width() > 480.0 && !(f.tight && f.active)) {
                    ui.label(RichText::new(*k).size(12.0).color(pal.muted));
                    ui.label(RichText::new(fmt_price(&sym, *x)).size(12.0).color(c));
                    ui.add_space(3.0);
                }
                let d = b.c - prev;
                let pct = if prev != 0.0 { d / prev * 100.0 } else { 0.0 };
                let sign = if d >= 0.0 { "+" } else { "" };
                let text = if f.tight { format!("{pct:+.2}%") } else { format!("{sign}{} ({pct:+.2}%)", fmt_like(&sym, d, b.c)) };
                ui.label(RichText::new(text).size(12.0).color(if d >= 0.0 { f.up } else { f.dn }));
            }
            if st.tf != st.data_tf() {
                ui.label(RichText::new("(this rate only has daily data)").size(12.0).color(pal.muted));
            }
        });
        for (k, c) in st.compare.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                color_button(ui, id.with(("cmp", k)), &mut c.color);
                ui.label(RichText::new(&c.sym.name).size(12.0).color(if c.visible { pal.text } else { pal.muted }));
                let (eye, tip) = if c.visible { (ic::EYE, "Hide") } else { (ic::EYE_SLASH, "Show") };
                if icon_button(ui, eye, 14.0, tip, false).clicked() {
                    c.visible = !c.visible;
                }
                if icon_button(ui, ic::X, 13.0, "Remove", false).clicked() {
                    drop_compare = Some(k);
                }
                if let Some(Some(v)) = f.compare.get(k) {
                    ui.label(RichText::new(fmt_price(&c.sym.symbol, *v)).size(12.0).color(opaque(c.color)));
                }
            });
        }
        for (i, ind) in st.indicators.iter().enumerate() {
            // Indicators with their own pane carry the title there while it is on screen.
            if !panes.iter().any(|p| p.0 == i) {
                let on = ind.visible && !st.hide_indicators;
                act = act.or(indicator_row(ui, ind, on, narrow, values(ind), pal));
            }
        }
    });
    for (i, r) in panes {
        let ind = &st.indicators[*i];
        let r = Rect::from_min_max(r.min + vec2(10.0, 4.0), r.max);
        ui.scope_builder(egui::UiBuilder::new().max_rect(r).id_salt(id.with(("pane-legend", ind.id))), |ui| {
            ui.set_clip_rect(ui.clip_rect().intersect(r));
            ui.spacing_mut().interact_size.y = 19.0;
            act = act.or(indicator_row(ui, ind, true, narrow, values(ind), pal));
        });
    }
    if let Some(k) = drop_compare {
        st.compare.remove(k);
    }
    match act {
        Some(RowAct::Toggle(i)) if st.hide_indicators => {
            // Everything was hidden: bring back just this one.
            st.hide_indicators = false;
            st.indicators.iter_mut().for_each(|x| x.visible = x.id == i);
        }
        Some(RowAct::Toggle(i)) => {
            if let Some(x) = st.indicators.iter_mut().find(|x| x.id == i) {
                x.visible = !x.visible;
            }
        }
        Some(RowAct::Edit(i)) => out.edit_indicator = Some(i),
        Some(RowAct::Remove(i)) => st.indicators.retain(|x| x.id != i),
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_and_redo() {
        let mut st = ChartState::default();
        let mut rt = ChartRt::default();
        rt.remember(&mut st);
        st.list().push(Drawing::new(Tool::HLine, Default::default(), (0.0, 1.0)));
        rt.step(&mut st, true);
        assert!(st.list().is_empty());
        rt.step(&mut st, false);
        assert_eq!(st.list().len(), 1);
    }

    #[test]
    fn measuring_counts_price_bars_time_and_volume() {
        let c: Vec<Candle> = (0..50).map(|i| Candle { t: i * 3600, o: 1.0, h: 1.0, l: 1.0, c: 1.0, v: 10.0 }).collect();
        let v = View { r: Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 400.0)), c: &c, tf: Tf::H1, right: 49.0, sp: 8.0, lo: 0.0, hi: 200.0, log: false };
        let t = distance_text(&v, (3600.0 * 10.0, 100.0), (3600.0 * 40.0, 110.0), "AAPL");
        assert_eq!(t, ["+10.00 (+10.00%)", "30 bars, 1d 6h", "Vol 310"]);
        let t = distance_text(&v, (3600.0 * 40.0, 100.0), (3600.0 * 39.0, 75.0), "AAPL");
        assert_eq!(t[..2], ["-25.00 (-25.00%)", "-1 bar, -1h"]);
    }

    #[test]
    fn ids_never_repeat_after_loading() {
        let mut st = ChartState::default();
        st.indicators.push(Indicator::new(Kind::Sma, 41));
        st.repair();
        assert_eq!(st.take_id(), 42);
        assert_eq!(st.take_id(), 43);
    }
}
