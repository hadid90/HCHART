//! Turning bars and prices into pixels, and painting prices and indicators.
use crate::drawings::rgba;
use crate::indicators::{in_session, tc, Computed, Indicator, Kind, Plot};
use crate::model::*;
use crate::theme::Palette;
use crate::chart::ChartStyle;
use chrono::{DateTime, Datelike, Local, TimeZone, Timelike, Utc};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Mesh, Painter, Pos2, Rect, Shape, Stroke};

pub struct View<'a> {
    pub r: Rect,
    pub c: &'a [Candle],
    pub tf: Tf,
    /// Bar position at the right edge.
    pub right: f64,
    /// Pixels per bar.
    pub sp: f32,
    pub lo: f64,
    pub hi: f64,
    pub log: bool,
}

impl View<'_> {
    pub fn x(&self, i: f64) -> f32 {
        self.r.right() - ((self.right - i) * self.sp as f64) as f32
    }
    pub fn i(&self, x: f32) -> f64 {
        self.right - ((self.r.right() - x) / self.sp) as f64
    }
    pub fn f(&self, p: f64) -> f64 {
        if self.log {
            p.max(1e-12).ln()
        } else {
            p
        }
    }
    pub fn y(&self, p: f64) -> f32 {
        let (lo, hi) = (self.f(self.lo), self.f(self.hi));
        // Far-off values are capped so that the painter never sees absurd coordinates.
        self.r.bottom() - (((self.f(p) - lo) / (hi - lo)).clamp(-50.0, 50.0) as f32) * self.r.height()
    }
    pub fn price(&self, y: f32) -> f64 {
        let (lo, hi) = (self.f(self.lo), self.f(self.hi));
        let v = lo + (hi - lo) * ((self.r.bottom() - y) / self.r.height()) as f64;
        if self.log {
            v.exp()
        } else {
            v
        }
    }
    pub fn time(&self, i: f64) -> f64 {
        let n = self.c.len();
        if n == 0 {
            return 0.0;
        }
        if i <= 0.0 {
            return self.c[0].t as f64 + i * self.tf.secs() as f64;
        }
        if i >= (n - 1) as f64 {
            return self.c[n - 1].t as f64 + (i - (n - 1) as f64) * self.tf.secs() as f64;
        }
        let k = i as usize;
        let (a, b) = (self.c[k].t as f64, self.c[k + 1].t as f64);
        a + (b - a) * (i - k as f64)
    }
    pub fn index(&self, t: f64) -> f64 {
        let n = self.c.len();
        if n == 0 {
            return 0.0;
        }
        let k = self.c.partition_point(|c| c.t as f64 <= t);
        if k == 0 {
            return (t - self.c[0].t as f64) / self.tf.secs() as f64;
        }
        let a = self.c[k - 1].t as f64;
        if k == n {
            return (n - 1) as f64 + (t - a) / self.tf.secs() as f64;
        }
        (k - 1) as f64 + (t - a) / (self.c[k].t as f64 - a)
    }
    pub fn pos(&self, p: (f64, f64)) -> Pos2 {
        pos2(self.x(self.index(p.0)).clamp(-1e5, 1e5), self.y(p.1))
    }
    /// Screen position to (time, price). Everything but the brush lands on a bar.
    pub fn point(&self, m: Pos2, snap: bool, magnet: bool) -> (f64, f64) {
        let i = self.i(m.x);
        let i = if snap { i.round() } else { i };
        let mut p = self.price(m.y);
        if magnet && i >= 0.0 {
            if let Some(c) = self.c.get(i as usize) {
                let gap = |a: f64| (self.y(a) - m.y).abs();
                let near = [c.o, c.h, c.l, c.c].into_iter().min_by(|a, b| gap(*a).total_cmp(&gap(*b)));
                p = near.filter(|n| gap(*n) < 24.0).unwrap_or(p);
            }
        }
        (self.time(i), p)
    }
    pub fn visible(&self) -> std::ops::Range<usize> {
        let n = self.c.len();
        let a = (self.i(self.r.left()) - 1.0).floor().max(0.0) as usize;
        let b = (self.right + 2.0).ceil().max(0.0) as usize;
        a.min(n)..b.min(n).max(a.min(n))
    }
}

pub fn when(t: f64, intraday: bool, fmt: &str) -> String {
    let t = t as i64;
    if intraday {
        Local.timestamp_opt(t, 0).single().map(|d| d.format(fmt).to_string())
    } else {
        Utc.timestamp_opt(t, 0).single().map(|d| d.format(fmt).to_string())
    }
    .unwrap_or_default()
}

pub fn ticks(v: &View) -> Vec<f64> {
    let mut out = vec![];
    if v.hi <= v.lo || v.r.height() < 20.0 {
        return out;
    }
    if v.log && v.hi / v.lo.max(1e-12) > 1.5 {
        let mut y = v.r.bottom() - 15.0;
        while y > v.r.top() + 8.0 {
            let p = v.price(y);
            let m = 10f64.powf(p.log10().floor() - 1.0);
            let p = (p / m).round() * m;
            if out.last() != Some(&p) {
                out.push(p);
            }
            y -= 52.0;
        }
        return out;
    }
    let raw = (v.hi - v.lo) / (v.r.height() as f64 / 48.0).max(1.0);
    let mag = 10f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 2.5, 5.0, 10.0].iter().map(|k| k * mag).find(|s| *s >= raw).unwrap_or(mag * 10.0);
    let mut k = (v.lo / step).ceil();
    while k * step <= v.hi && out.len() < 60 {
        out.push(k * step);
        k += 1.0;
    }
    out
}

/// Bars that get a time label, most significant dates first, evenly thinned.
pub fn time_labels(v: &View) -> Vec<(f32, String, bool)> {
    let intra = v.tf.intraday();
    let part = |t: i64| {
        if intra {
            let d = Local.timestamp_opt(t, 0).single().unwrap_or_default();
            (d.year(), d.month(), d.day(), d.hour(), d.minute())
        } else {
            let d: DateTime<Utc> = DateTime::from_timestamp(t, 0).unwrap_or_default();
            (d.year(), d.month(), d.day(), 0, 0)
        }
    };
    let vis = v.visible();
    let mut all: Vec<(u8, u32, usize)> = Vec::with_capacity(vis.len());
    let mut prev = vis.start.checked_sub(1).map(|i| part(v.c[i].t));
    for i in vis {
        let d = part(v.c[i].t);
        let w = match prev {
            None => 0,
            Some(p) if p.0 != d.0 => 6,
            Some(p) if p.1 != d.1 => 5,
            Some(p) if p.2 != d.2 => 4,
            _ if d.4 == 0 && d.3 % 6 == 0 => 3,
            _ if d.4 == 0 => 2,
            _ if d.4 % 15 == 0 => 1,
            _ => 0,
        };
        prev = Some(d);
        all.push((w, (i as u32).trailing_zeros(), i));
    }
    all.sort_unstable_by(|a, b| b.cmp(a));
    let mut out: Vec<(f32, String, bool)> = vec![];
    let room = (v.r.width() / 80.0) as usize + 1;
    for (w, _, i) in all {
        let x = v.x(i as f64);
        if x < v.r.left() + 14.0 || x > v.r.right() - 8.0 || out.iter().any(|o| (o.0 - x).abs() < 72.0) {
            continue;
        }
        let f = match (w, v.tf) {
            (6, _) => "%Y",
            (5, _) | (_, Tf::Mo1) => "%b",
            (4, _) | (_, Tf::D1 | Tf::W1) => "%-d",
            _ => "%H:%M",
        };
        out.push((x, when(v.c[i].t as f64, intra, f), w >= 5));
        if out.len() >= room {
            break;
        }
    }
    out
}

pub fn paint_series(p: &Painter, v: &View, vals: &[f64], st: Stroke) {
    let mut run: Vec<Pos2> = vec![];
    for i in v.visible() {
        let y = vals.get(i).copied().unwrap_or(f64::NAN);
        if y.is_finite() {
            run.push(pos2(v.x(i as f64), v.y(y)));
        } else if !run.is_empty() {
            p.add(Shape::line(std::mem::take(&mut run), st));
        }
    }
    if run.len() > 1 {
        p.add(Shape::line(run, st));
    }
}

/// A line whose colour follows the trend flag of each bar: `c` is [up, down].
fn paint_trend(p: &Painter, v: &View, vals: &[f64], up: &[bool], width: f32, c: [Color32; 2]) {
    let mut run: Vec<Pos2> = vec![];
    let mut side = true;
    for i in v.visible() {
        if !vals[i].is_finite() {
            continue;
        }
        let at = pos2(v.x(i as f64), v.y(vals[i]));
        // The piece that ends at this bar takes this bar's colour.
        if up[i] != side {
            if run.len() > 1 {
                p.add(Shape::line(run.clone(), Stroke::new(width, c[usize::from(!side)])));
            }
            run = run.last().copied().into_iter().collect();
            side = up[i];
        }
        run.push(at);
    }
    if run.len() > 1 {
        p.add(Shape::line(run, Stroke::new(width, c[usize::from(!side)])));
    }
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Color32::from_rgba_premultiplied(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()), f(a.a(), b.a()))
}

/// A line that changes colour along the way; `c` is [falling, turning, rising].
fn paint_heat(p: &Painter, v: &View, vals: &[f64], heat: &[f32], width: f32, c: [Color32; 3]) {
    let shade = |t: f32| {
        // A few steps are enough, and let neighbours with one colour share a line.
        let t = (t * 10.0).round() / 10.0;
        if t < 0.5 { mix(c[0], c[1], t * 2.0) } else { mix(c[1], c[2], t * 2.0 - 1.0) }
    };
    let mut run: Vec<Pos2> = vec![];
    let mut col = c[1];
    for i in v.visible() {
        if !vals[i].is_finite() {
            continue;
        }
        let now = shade(heat[i]);
        if now != col {
            if run.len() > 1 {
                p.add(Shape::line(run.clone(), Stroke::new(width, col)));
            }
            run = run.last().copied().into_iter().collect();
            col = now;
        }
        run.push(pos2(v.x(i as f64), v.y(vals[i])));
    }
    if run.len() > 1 {
        p.add(Shape::line(run, Stroke::new(width, col)));
    }
}

/// Area between two lines; `c` is [a on top, b on top].
fn paint_fill(p: &Painter, v: &View, a: &[f64], b: &[f64], c: [Color32; 2]) {
    let mut m = Mesh::default();
    let mut quad = |pts: [Pos2; 4], col: Color32| {
        let k = m.vertices.len() as u32;
        for q in pts {
            m.colored_vertex(q, col);
        }
        m.add_triangle(k, k + 1, k + 2);
        m.add_triangle(k, k + 2, k + 3);
    };
    let vis = v.visible();
    for i in vis.start + 1..vis.end {
        let (a0, b0, a1, b1) = (a[i - 1], b[i - 1], a[i], b[i]);
        if !(a0.is_finite() && b0.is_finite() && a1.is_finite() && b1.is_finite()) {
            continue;
        }
        let (x0, x1) = (v.x((i - 1) as f64), v.x(i as f64));
        let (ya0, yb0, ya1, yb1) = (v.y(a0), v.y(b0), v.y(a1), v.y(b1));
        let (d0, d1) = (a0 - b0, a1 - b1);
        let col = |d: f64| c[usize::from(d < 0.0)];
        if d0 * d1 < 0.0 {
            // The two lines cross inside this bar: one triangle for each side.
            let t = (d0 / (d0 - d1)) as f32;
            let mid = pos2(x0 + (x1 - x0) * t, ya0 + (ya1 - ya0) * t);
            quad([pos2(x0, ya0), mid, mid, pos2(x0, yb0)], col(d0));
            quad([mid, pos2(x1, ya1), pos2(x1, yb1), mid], col(d1));
        } else {
            quad([pos2(x0, ya0), pos2(x1, ya1), pos2(x1, yb1), pos2(x0, yb0)], col(if d1 != 0.0 { d1 } else { d0 }));
        }
    }
    if !m.is_empty() {
        p.add(Shape::mesh(m));
    }
}

/// A small label with a solid background.
pub fn tag(p: &Painter, at: Pos2, align: Align2, text: String, bg: Color32, fg: Color32) {
    let g = p.layout_no_wrap(text, FontId::proportional(11.5), fg);
    let r = align.anchor_size(at, g.size() + vec2(10.0, 4.0));
    p.rect_filled(r, 3.0, bg);
    p.galley(r.min + vec2(5.0, 2.0), g, fg);
}

pub fn contrast(c: Color32) -> Color32 {
    if 0.299 * c.r() as f32 + 0.587 * c.g() as f32 + 0.114 * c.b() as f32 > 160.0 {
        Color32::BLACK
    } else {
        Color32::WHITE
    }
}

/// Scale a price range around its middle (or the log of it).
pub fn zoom_y(y: (f64, f64), k: f64, log: bool) -> (f64, f64) {
    let (a, b) = if log { (y.0.max(1e-12).ln(), y.1.max(1e-12).ln()) } else { y };
    let (m, h) = ((a + b) / 2.0, ((b - a) / 2.0 * k).max(1e-9));
    if log {
        ((m - h).exp(), (m + h).exp())
    } else {
        (m - h, m + h)
    }
}

pub fn short(p: f64) -> String {
    let a = p.abs();
    if a >= 1e4 {
        fmt_vol(p)
    } else if a >= 10.0 || a == 0.0 {
        format!("{p:.1}")
    } else {
        format!("{p:.4}")
    }
}

/// Shade the trading sessions that are switched on.
pub fn paint_sessions(p: &Painter, v: &View, ind: &Indicator) {
    if ind.kind != Kind::TrendCloud || !v.tf.intraday() {
        return;
    }
    const COL: [[u8; 3]; 4] = [[33, 150, 243], [233, 30, 99], [255, 193, 7], [76, 175, 80]];
    let today = Local::now().date_naive();
    for (s, c) in COL.iter().enumerate().filter(|(s, _)| ind.flags[tc::F_SESSIONS + s]) {
        let col = Color32::from_rgba_unmultiplied(c[0], c[1], c[2], 20);
        let mut start: Option<f32> = None;
        let vis = v.visible();
        for i in vis.start..=vis.end {
            let is_today = |t| Local.timestamp_opt(t, 0).single().is_some_and(|d| d.date_naive() == today);
            let on = i < vis.end && in_session(s, v.c[i].t) && (!ind.flags[tc::F_TODAY] || is_today(v.c[i].t));
            let x = v.x(i as f64 - 0.5);
            match (on, start) {
                (true, None) => start = Some(x),
                (false, Some(a)) => {
                    p.rect_filled(Rect::from_x_y_ranges(a..=x, v.r.y_range()), 0.0, col);
                    start = None;
                }
                _ => {}
            }
        }
    }
}

pub fn paint_price(p: &Painter, v: &View, bars: &[Candle], style: ChartStyle, up: Color32, dn: Color32, pal: &Palette) {
    let vis = v.visible();
    if matches!(style, ChartStyle::Line | ChartStyle::Area) {
        let pts: Vec<Pos2> = vis.map(|i| pos2(v.x(i as f64), v.y(bars[i].c))).collect();
        if style == ChartStyle::Area && pts.len() > 1 {
            let mut m = Mesh::default();
            // Strength depends only on height, so neighbouring columns always blend.
            let shade = |y: f32| pal.accent.gamma_multiply(0.03 + 0.3 * ((v.r.bottom() - y) / v.r.height()).clamp(0.0, 1.0));
            for (k, q) in pts.iter().enumerate() {
                m.colored_vertex(*q, shade(q.y));
                m.colored_vertex(pos2(q.x, v.r.bottom()), shade(v.r.bottom()));
                if k > 0 {
                    let j = k as u32 * 2;
                    m.add_triangle(j - 2, j - 1, j);
                    m.add_triangle(j - 1, j, j + 1);
                }
            }
            p.add(Shape::mesh(m));
        }
        p.add(Shape::line(pts, Stroke::new(1.8_f32, pal.accent)));
        return;
    }
    let ppp = p.ctx().pixels_per_point();
    let px = |x: f32| (x * ppp).round() / ppp;
    let thin = ppp.round().max(1.0) / ppp;
    let w = (v.sp * 0.72 * ppp).floor().max(1.0) / ppp;
    let mut m = Mesh::default();
    for i in vis {
        let c = &bars[i];
        let col = if c.c >= c.o { up } else { dn };
        let x = v.x(i as f64);
        let (yh, yl, yo, yc) = (v.y(c.h), v.y(c.l), v.y(c.o), v.y(c.c));
        let wx = px(x - thin / 2.0);
        m.add_colored_rect(Rect::from_min_max(pos2(wx, yh), pos2(wx + thin, yl.max(yh + thin))), col);
        if v.sp < 2.0 {
            continue;
        }
        if style == ChartStyle::Bars {
            m.add_colored_rect(Rect::from_min_max(pos2(px(x - w / 2.0), px(yo)), pos2(wx, px(yo) + thin)), col);
            m.add_colored_rect(Rect::from_min_max(pos2(wx, px(yc)), pos2(px(x + w / 2.0), px(yc) + thin)), col);
        } else {
            let half = ((w - thin) / 2.0 * ppp).round().max(0.0) / ppp;
            let (a, b) = (px(yo.min(yc)), px(yo.max(yc)));
            m.add_colored_rect(Rect::from_min_max(pos2(wx - half, a), pos2(wx + thin + half, b.max(a + thin))), col);
        }
    }
    p.add(Shape::mesh(m));
}

/// `front` paints lines and signals, otherwise the fills that belong behind the candles.
pub fn paint_plots(p: &Painter, v: &View, ind: &Indicator, o: &Computed, front: bool) {
    let col = |i: usize| rgba(ind.styles[i].color);
    for plot in &o.plots {
        match plot {
            Plot::Line { v: vals, style, trend } if front && ind.styles[*style].visible => match trend {
                Some((up, a, b)) => paint_trend(p, v, vals, up, ind.styles[*style].width, [col(*a), col(*b)]),
                None => paint_series(p, v, vals, Stroke::new(ind.styles[*style].width, col(*style))),
            },
            Plot::Heat { v: vals, heat, style, colors } if front && ind.styles[*style].visible => {
                paint_heat(p, v, vals, heat, ind.styles[*style].width, colors.map(col));
            }
            Plot::Dots { d, up, down } if !front => {
                let vis = v.visible();
                let a = d.partition_point(|k| k.0 < vis.start);
                for (i, rise) in d[a..].iter().take_while(|k| k.0 < vis.end) {
                    let s = if *rise { *up } else { *down };
                    if ind.styles[s].visible {
                        p.circle_filled(pos2(v.x(*i as f64), v.y(if *rise { 0.0 } else { 100.0 })), 1.6, col(s));
                    }
                }
            }
            Plot::Links { l, up, down } if front => {
                let vis = v.visible();
                for k in l.iter().filter(|k| k.b.0 >= vis.start && k.a.0 < vis.end) {
                    let s = if k.up { *up } else { *down };
                    if !ind.styles[s].visible {
                        continue;
                    }
                    let at = |q: (usize, f64)| pos2(v.x(q.0 as f64), v.y(q.1));
                    let (a, b) = (at(k.a), at(k.b));
                    p.line_segment([a, b], Stroke::new(ind.styles[s].width, if k.hidden { col(s).gamma_multiply(0.55) } else { col(s) }));
                    // Labels only where there is room for them.
                    if v.sp * 20.0 > 34.0 && v.r.height() > 75.0 {
                        let c = col(s).to_opaque();
                        let (y, align) = if k.up { (b.y + 5.0, Align2::CENTER_TOP) } else { (b.y - 5.0, Align2::CENTER_BOTTOM) };
                        let y = if k.up { y.min(v.r.bottom() - 17.0) } else { y.max(v.r.top() + 17.0) };
                        tag(p, pos2(b.x, y), align, k.label().into(), c, Color32::WHITE);
                    }
                }
            }
            Plot::Fill { a, b, up, down, alpha } if !front => {
                let c = [*up, *down].map(|i| {
                    let mut c = ind.styles[i].color;
                    if let Some(x) = alpha {
                        c[3] = (c[3] as u32 * *x as u32 / 255) as u8;
                    }
                    if ind.styles[i].visible {
                        rgba(c)
                    } else {
                        Color32::TRANSPARENT
                    }
                });
                paint_fill(p, v, a, b, c);
            }
            Plot::Hist { v: vals, up, down } if !front => {
                let w = (v.sp * 0.7).max(1.0);
                let mut m = Mesh::default();
                for i in v.visible() {
                    let s = if vals[i] >= 0.0 { *up } else { *down };
                    if vals[i].is_finite() && ind.styles[s].visible {
                        // Bars that shrink towards zero are paler.
                        let weak = i > 0 && vals[i].abs() < vals[i - 1].abs();
                        let c = if weak { col(s).gamma_multiply(0.5) } else { col(s) };
                        let x = v.x(i as f64);
                        m.add_colored_rect(Rect::from_two_pos(pos2(x - w / 2.0, v.y(0.0)), pos2(x + w / 2.0, v.y(vals[i]))), c);
                    }
                }
                p.add(Shape::mesh(m));
            }
            Plot::Volume { up, down } if !front => {
                let top = v.c[v.visible()].iter().map(|c| c.v).fold(0.0, f64::max);
                if top <= 0.0 {
                    continue;
                }
                let w = (v.sp * 0.72).max(1.0);
                let mut m = Mesh::default();
                for i in v.visible() {
                    let c = &v.c[i];
                    let s = if c.c >= c.o { *up } else { *down };
                    if ind.styles[s].visible {
                        let h = (c.v / top) as f32 * v.r.height() * 0.2;
                        let x = v.x(i as f64);
                        m.add_colored_rect(Rect::from_min_max(pos2(x - w / 2.0, v.r.bottom() - h), pos2(x + w / 2.0, v.r.bottom())), col(s));
                    }
                }
                p.add(Shape::mesh(m));
            }
            Plot::Marks { m, up, down } if front => {
                let vis = v.visible();
                let a = m.partition_point(|k| k.i < vis.start);
                let size = (v.sp * 0.45).clamp(2.0, 6.0);
                for k in m[a..].iter().take_while(|k| k.i < vis.end) {
                    let s = if k.up { *up } else { *down };
                    if !ind.styles[s].visible {
                        continue;
                    }
                    let c = &v.c[k.i];
                    let gap = size + if k.strike { 6.0 + size * 2.0 } else { 5.0 };
                    let q = pos2(v.x(k.i as f64), if k.up { v.y(c.l) + gap } else { v.y(c.h) - gap });
                    let d = if k.up { -1.0 } else { 1.0 };
                    let pts = if k.strike {
                        vec![q + vec2(0.0, -size), q + vec2(size, 0.0), q + vec2(0.0, size), q + vec2(-size, 0.0)]
                    } else {
                        vec![q + vec2(0.0, size * d), q + vec2(size, -size * d * 0.7), q + vec2(-size, -size * d * 0.7)]
                    };
                    p.add(Shape::convex_polygon(pts, col(s), Stroke::NONE));
                }
            }
            _ => {}
        }
    }
}

/// Stop, break-even and target prices for a trade opened at the last price.
#[allow(clippy::too_many_arguments)]
pub fn paint_risk(p: &Painter, r: Rect, ind: &Indicator, atr: Option<f64>, last: Option<&Candle>, fmt: &dyn Fn(f64) -> String, pal: &Palette, up: Color32, dn: Color32) {
    let (Some(atr), Some(c)) = (atr, last) else { return };
    let (s, t) = (ind.nums[tc::STOP] * atr, ind.nums[tc::TARGET] * atr);
    // Break even: once price has moved as far as the stop distance, the stop can go to the entry.
    let rows = [
        ("", "Long".to_string(), "Short".to_string(), pal.muted),
        ("Target", fmt(c.c + t), fmt(c.c - t), up),
        ("Break even at", fmt(c.c + s), fmt(c.c - s), pal.text),
        ("Stop", fmt(c.c - s), fmt(c.c + s), dn),
    ];
    let b = Rect::from_min_size(r.right_bottom() - vec2(262.0, 98.0), vec2(252.0, 88.0));
    p.rect(b, 6.0, pal.solid, Stroke::new(1.0_f32, pal.border), egui::StrokeKind::Inside);
    for (k, (a, l, s, col)) in rows.into_iter().enumerate() {
        let y = b.top() + 13.0 + k as f32 * 20.5;
        let f = FontId::proportional(12.0);
        p.text(pos2(b.left() + 9.0, y), Align2::LEFT_CENTER, a, f.clone(), pal.muted);
        p.text(pos2(b.left() + 168.0, y), Align2::RIGHT_CENTER, l, f.clone(), col);
        p.text(pos2(b.right() - 9.0, y), Align2::RIGHT_CENTER, s, f, col);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bars(step: i64, n: i64) -> Vec<Candle> {
        (0..n).map(|i| Candle { t: i * step, o: 10.0, h: 11.0, l: 9.0, c: 10.0, v: 0.0 }).collect()
    }
    fn view(c: &[Candle], tf: Tf, log: bool) -> View<'_> {
        View { r: Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 400.0)), c, tf, right: 99.0, sp: 8.0, lo: 5.0, hi: 20.0, log }
    }

    #[test]
    fn screen_and_data_round_trip() {
        let c = bars(3600, 100);
        for log in [false, true] {
            let v = view(&c, Tf::H1, log);
            for p in [(3600.0 * 40.0, 12.0), (3600.0 * 130.0, 6.0), (-7200.0, 19.0), (3600.0 * 10.5, 8.0)] {
                let q = v.pos(p);
                assert!((v.time(v.i(q.x)) - p.0).abs() < 2.0, "{p:?}");
                assert!((v.price(q.y) - p.1).abs() < 1e-3, "{p:?}");
            }
        }
    }

    #[test]
    fn drawing_keeps_its_date_across_timeframes() {
        let h = bars(3600, 2400);
        let d = aggregate(&h, Tf::D1);
        let t = 86400.0 * 50.0;
        assert_eq!(view(&h, Tf::H1, false).index(t), 1200.0);
        assert_eq!(view(&d, Tf::D1, false).index(t), 50.0);
    }

    #[test]
    fn visible_range_is_always_valid() {
        let c = bars(3600, 10);
        for right in [-500.0, -1.0, 0.0, 9.0, 50.0, 500.0] {
            let v = View { right, ..view(&c, Tf::H1, false) };
            let r = v.visible();
            assert!(r.start <= r.end && r.end <= 10, "{right} {r:?}");
        }
    }
}
