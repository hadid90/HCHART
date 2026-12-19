//! Drawing tools: geometry, painting and hit testing. Points are stored as (time, price), so a
//! drawing stays in place on every timeframe.
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Tool {
    Trend,
    Ray,
    Extended,
    HLine,
    VLine,
    Rect,
    Triangle,
    Brush,
    Fib,
    Text,
    /// Never saved: it shows a distance and then goes away.
    Measure,
}

impl Tool {
    pub const ALL: [Tool; 11] = [Tool::Trend, Tool::Ray, Tool::Extended, Tool::HLine, Tool::VLine, Tool::Rect, Tool::Triangle, Tool::Brush, Tool::Fib, Tool::Text, Tool::Measure];

    pub fn name(self) -> &'static str {
        match self {
            Tool::Trend => "Trend line",
            Tool::Ray => "Ray",
            Tool::Extended => "Extended line",
            Tool::HLine => "Horizontal line",
            Tool::VLine => "Vertical line",
            Tool::Rect => "Rectangle",
            Tool::Triangle => "Triangle",
            Tool::Brush => "Brush",
            Tool::Fib => "Fibonacci retracement",
            Tool::Text => "Text",
            Tool::Measure => "Measure",
        }
    }

    pub fn key(self) -> Option<(egui::Key, &'static str)> {
        use egui::Key;
        Some(match self {
            Tool::Trend => (Key::T, "Alt+T"),
            Tool::HLine => (Key::H, "Alt+H"),
            Tool::VLine => (Key::V, "Alt+V"),
            Tool::Fib => (Key::F, "Alt+F"),
            Tool::Ray => (Key::R, "Alt+R"),
            Tool::Brush => (Key::B, "Alt+B"),
            Tool::Text => (Key::N, "Alt+N"),
            Tool::Measure => (Key::M, "Shift + click, or Alt+M"),
            _ => return None,
        })
    }

    /// Points needed; the brush takes as many as the stroke has.
    pub fn points(self) -> usize {
        match self {
            Tool::HLine | Tool::VLine | Tool::Text => 1,
            Tool::Triangle => 3,
            Tool::Brush => usize::MAX,
            _ => 2,
        }
    }

    pub fn has_fill(self) -> bool {
        matches!(self, Tool::Rect | Tool::Triangle | Tool::Fib)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Look {
    pub color: [u8; 4],
    pub width: f32,
    /// 0 solid, 1 dashed, 2 dotted
    pub dash: u8,
    pub fill: bool,
}

impl Default for Look {
    fn default() -> Self {
        Self { color: [41, 98, 255, 255], width: 2.0, dash: 0, fill: true }
    }
}

/// Words on the chart and how they look. The colour comes from `Look`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Note {
    pub text: String,
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    /// 0 left, 1 centre, 2 right
    pub align: u8,
    pub back: Option<[u8; 4]>,
    pub border: bool,
}

impl Default for Note {
    fn default() -> Self {
        Self { text: String::new(), size: 16.0, bold: false, italic: false, underline: false, strike: false, align: 0, back: None, border: false }
    }
}

impl Note {
    fn plain(&self) -> bool {
        *self == Self::default()
    }

    pub fn format(&self, col: Color32) -> egui::TextFormat {
        let line = |on: bool| if on { Stroke::new((self.size / 14.0).max(1.0), col) } else { Stroke::NONE };
        egui::TextFormat {
            font_id: FontId::new(self.size, if self.bold { crate::theme::bold_family() } else { egui::FontFamily::Proportional }),
            color: col,
            italics: self.italic,
            underline: line(self.underline),
            strikethrough: line(self.strike),
            ..Default::default()
        }
    }

    pub fn job(&self, text: &str, col: Color32) -> egui::text::LayoutJob {
        let mut j = egui::text::LayoutJob::single_section(text.into(), self.format(col));
        j.halign = [egui::Align::LEFT, egui::Align::Center, egui::Align::RIGHT][self.align.min(2) as usize];
        j
    }

    /// Paint with the top left corner at `at`; returns the space taken.
    pub fn paint(&self, p: &Painter, at: Pos2, col: Color32) -> Rect {
        let g = p.layout_job(self.job(&self.text, col));
        // Centred and right-aligned lines are laid out around zero.
        let text = at + PAD - g.rect.min.to_vec2();
        let b = Rect::from_min_size(at, g.rect.size() + PAD * 2.0);
        if let Some(c) = self.back {
            p.rect_filled(b, 4.0, rgba(c));
        }
        if self.border {
            p.rect_stroke(b, 4.0, Stroke::new(1.0_f32, col), egui::StrokeKind::Inside);
        }
        if self.bold && !crate::theme::REAL_BOLD.load(std::sync::atomic::Ordering::Relaxed) {
            p.galley(text + vec2(self.size * 0.035, 0.0), g.clone(), col);
        }
        p.galley(text, g, col);
        b
    }
}

pub const PAD: egui::Vec2 = vec2(6.0, 3.0);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Drawing {
    pub id: u64,
    pub tool: Tool,
    pub pts: Vec<(f64, f64)>,
    pub look: Look,
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub alert: bool,
    #[serde(default, skip_serializing_if = "Note::plain")]
    pub note: Note,
}

const FIB: [(f64, [u8; 3]); 9] = [
    (0.0, [120, 123, 134]),
    (0.236, [242, 54, 69]),
    (0.382, [255, 152, 0]),
    (0.5, [76, 175, 80]),
    (0.618, [8, 153, 129]),
    (0.786, [0, 188, 212]),
    (1.0, [120, 123, 134]),
    (1.272, [41, 98, 255]),
    (1.618, [156, 39, 176]),
];

pub fn rgba(c: [u8; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
}

pub fn opaque(c: [u8; 4]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// Stretch the line a-b to the edges of `r`, forwards only or both ways.
pub fn extend(a: Pos2, b: Pos2, r: Rect, both: bool) -> Option<[Pos2; 2]> {
    let d = b - a;
    if d.length() < 0.01 {
        return None;
    }
    // Liang-Barsky clipping.
    let (mut t0, mut t1) = (if both { f32::NEG_INFINITY } else { 0.0 }, f32::INFINITY);
    for (p, q0, q1) in [(d.x, r.left() - a.x, r.right() - a.x), (d.y, r.top() - a.y, r.bottom() - a.y)] {
        if p.abs() < 1e-6 {
            if q0 > 0.0 || q1 < 0.0 {
                return None;
            }
            continue;
        }
        let (u, v) = (q0 / p, q1 / p);
        t0 = t0.max(u.min(v));
        t1 = t1.min(u.max(v));
    }
    (t0 < t1).then(|| [a + d * t0, a + d * t1])
}

pub fn stroke_path(p: &Painter, pts: &[Pos2], s: Stroke, dash: u8) {
    if pts.len() < 2 {
        return;
    }
    match dash {
        1 => {
            p.extend(Shape::dashed_line(pts, s, 4.0 + s.width * 2.5, 3.0 + s.width * 1.5));
        }
        2 => {
            p.extend(Shape::dotted_line(pts, s.color, 2.0 + s.width * 2.0, (s.width * 0.6).max(0.8)));
        }
        _ => {
            p.add(Shape::line(pts.to_vec(), s));
        }
    }
}

impl Drawing {
    pub fn new(tool: Tool, look: Look, at: (f64, f64)) -> Self {
        let n = if tool.points() == 1 || tool == Tool::Brush { 1 } else { 2 };
        Self { id: 0, tool, pts: vec![at; n], look, locked: false, alert: false, note: Note::default() }
    }

    /// The straight pieces that make up the outline, in screen space.
    fn segments(&self, s: &[Pos2], r: Rect) -> Vec<[Pos2; 2]> {
        let Some(&a) = s.first() else { return vec![] };
        let b = s.get(1).copied().unwrap_or(a);
        match self.tool {
            Tool::Trend => vec![[a, b]],
            Tool::Ray => extend(a, b, r, false).into_iter().collect(),
            Tool::Extended => extend(a, b, r, true).into_iter().collect(),
            Tool::HLine => vec![[pos2(r.left(), a.y), pos2(r.right(), a.y)]],
            Tool::VLine => vec![[pos2(a.x, r.top()), pos2(a.x, r.bottom())]],
            Tool::Rect => {
                let q = Rect::from_two_pos(a, b);
                vec![[q.left_top(), q.right_top()], [q.right_top(), q.right_bottom()], [q.right_bottom(), q.left_bottom()], [q.left_bottom(), q.left_top()]]
            }
            Tool::Triangle => {
                let c = s.get(2).copied().unwrap_or(b);
                vec![[a, b], [b, c], [c, a]]
            }
            Tool::Brush => s.windows(2).map(|w| [w[0], w[1]]).collect(),
            Tool::Fib => vec![[a, b]],
            Tool::Text | Tool::Measure => vec![],
        }
    }

    fn fib_rows(&self, y: &dyn Fn(f64) -> f32) -> Vec<(f64, f64, f32, [u8; 3])> {
        let (Some(a), Some(b)) = (self.pts.first(), self.pts.get(1)) else { return vec![] };
        // Like TradingView: 0 sits at the second point, 1 at the first.
        FIB.iter()
            .map(|&(l, c)| {
                let p = b.1 + (a.1 - b.1) * l;
                (l, p, y(p), c)
            })
            .collect()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn paint(&self, p: &Painter, s: &[Pos2], r: Rect, y: &dyn Fn(f64) -> f32, fmt: &dyn Fn(f64) -> String, active: bool, bg: Color32) {
        if s.is_empty() {
            return;
        }
        let col = rgba(self.look.color);
        let st = Stroke::new(self.look.width, col);
        let soft = {
            let c = self.look.color;
            Color32::from_rgba_unmultiplied(c[0], c[1], c[2], (c[3] as f32 * 0.18) as u8)
        };
        match self.tool {
            Tool::Fib if s.len() > 1 => {
                let (x0, x1) = (s[0].x.min(s[1].x), s[0].x.max(s[1].x));
                let rows = self.fib_rows(y);
                if self.look.fill {
                    for w in rows.windows(2) {
                        let c = w[1].3;
                        p.rect_filled(Rect::from_two_pos(pos2(x0, w[0].2), pos2(x1, w[1].2)), 0.0, Color32::from_rgba_unmultiplied(c[0], c[1], c[2], 24));
                    }
                }
                for (l, price, ly, c) in rows {
                    let c = Color32::from_rgb(c[0], c[1], c[2]);
                    stroke_path(p, &[pos2(x0, ly), pos2(x1, ly)], Stroke::new(self.look.width.min(3.0) * 0.7, c), self.look.dash);
                    p.text(pos2(x0 - 5.0, ly), Align2::RIGHT_CENTER, format!("{l} ({})", fmt(price)), FontId::proportional(11.0), c);
                }
                stroke_path(p, &[s[0], s[1]], Stroke::new(1.0_f32, col.gamma_multiply(0.7)), 1);
            }
            Tool::Rect if s.len() > 1 => {
                let q = Rect::from_two_pos(s[0], s[1]);
                if self.look.fill {
                    p.rect_filled(q, 0.0, soft);
                }
                stroke_path(p, &[q.left_top(), q.right_top(), q.right_bottom(), q.left_bottom(), q.left_top()], st, self.look.dash);
            }
            Tool::Triangle if s.len() > 2 => {
                if self.look.fill {
                    p.add(Shape::convex_polygon(s[..3].to_vec(), soft, Stroke::NONE));
                }
                stroke_path(p, &[s[0], s[1], s[2], s[0]], st, self.look.dash);
            }
            Tool::Brush => {
                if s.len() == 1 {
                    p.circle_filled(s[0], self.look.width, col);
                }
                stroke_path(p, s, st, self.look.dash);
            }
            _ => {
                for g in self.segments(s, r) {
                    stroke_path(p, &g, st, self.look.dash);
                }
            }
        }
        if self.tool == Tool::HLine && self.alert {
            p.text(pos2(r.right() - 6.0, s[0].y - 3.0), Align2::RIGHT_BOTTOM, egui_phosphor::regular::BELL, FontId::proportional(14.0), col);
        }
        if active {
            for h in self.handles(s, r) {
                p.circle(h, 5.0, bg, Stroke::new(1.5_f32, if self.look.color[3] < 80 { Color32::GRAY } else { opaque(self.look.color) }));
            }
        }
    }

    pub fn handles(&self, s: &[Pos2], r: Rect) -> Vec<Pos2> {
        match self.tool {
            Tool::HLine => s.iter().map(|a| pos2(r.center().x, a.y)).collect(),
            Tool::VLine => s.iter().map(|a| pos2(a.x, r.center().y)).collect(),
            Tool::Brush if s.len() > 1 => vec![s[0], s[s.len() - 1]],
            _ => s.to_vec(),
        }
    }

    /// Distance in pixels from `m` to this drawing.
    pub fn distance(&self, s: &[Pos2], r: Rect, y: &dyn Fn(f64) -> f32, m: Pos2) -> f32 {
        let mut d = self.segments(s, r).iter().map(|g| seg_dist(m, g[0], g[1])).fold(f32::MAX, f32::min);
        if s.len() > 1 {
            let q = Rect::from_two_pos(s[0], s[1]);
            match self.tool {
                Tool::Rect if self.look.fill && q.contains(m) => d = d.min(3.0),
                Tool::Triangle if self.look.fill && s.len() > 2 && in_triangle(m, s[0], s[1], s[2]) => d = d.min(3.0),
                Tool::Fib => {
                    for (_, _, ly, _) in self.fib_rows(y) {
                        d = d.min(seg_dist(m, pos2(q.left(), ly), pos2(q.right(), ly)));
                    }
                }
                _ => {}
            }
        } else if self.tool == Tool::Brush {
            d = d.min(s.first().map_or(f32::MAX, |a| a.distance(m)));
        }
        d
    }
}

fn seg_dist(m: Pos2, a: Pos2, b: Pos2) -> f32 {
    let d = b - a;
    let l = d.length_sq();
    let t = if l < 1e-6 { 0.0 } else { ((m - a).dot(d) / l).clamp(0.0, 1.0) };
    m.distance(a + d * t)
}

fn in_triangle(m: Pos2, a: Pos2, b: Pos2, c: Pos2) -> bool {
    let f = |p: Pos2, q: Pos2| (m.x - q.x) * (p.y - q.y) - (p.x - q.x) * (m.y - q.y);
    let (x, y, z) = (f(a, b), f(b, c), f(c, a));
    !((x < 0.0 || y < 0.0 || z < 0.0) && (x > 0.0 || y > 0.0 || z > 0.0))
}

/// Toolbar icon, drawn by hand so each tool looks like what it makes.
pub fn icon(p: &Painter, tool: Tool, r: Rect, col: Color32) {
    let r = Rect::from_center_size(r.center(), vec2(16.0, 16.0));
    let st = Stroke::new(1.4_f32, col);
    let dot = |a: Pos2| {
        p.circle_filled(a, 2.2, col);
    };
    let (bl, tr) = (r.left_bottom(), r.right_top());
    match tool {
        Tool::Trend => {
            p.line_segment([bl, tr], st);
            dot(bl);
            dot(tr);
        }
        Tool::Ray => {
            p.line_segment([bl, tr], st);
            dot(bl);
            dot(bl.lerp(tr, 0.55));
        }
        Tool::Extended => {
            p.line_segment([bl, tr], st);
            dot(bl.lerp(tr, 0.28));
            dot(bl.lerp(tr, 0.72));
        }
        Tool::HLine => {
            p.hline(r.x_range(), r.center().y, st);
            dot(r.center());
        }
        Tool::VLine => {
            p.vline(r.center().x, r.y_range(), st);
            dot(r.center());
        }
        Tool::Rect => {
            let q = r.shrink2(vec2(0.0, 2.5));
            p.rect_stroke(q, 0.0, st, egui::StrokeKind::Middle);
            dot(q.left_bottom());
            dot(q.right_top());
        }
        Tool::Triangle => {
            let t = [pos2(r.center().x, r.top() + 1.0), r.right_bottom(), r.left_bottom()];
            p.add(Shape::closed_line(t.to_vec(), st));
        }
        Tool::Brush => {
            p.text(r.center(), Align2::CENTER_CENTER, egui_phosphor::regular::PAINT_BRUSH, FontId::proportional(18.0), col);
        }
        Tool::Fib => {
            for f in [0.0, 0.38, 0.62, 1.0] {
                p.hline(r.x_range(), r.top() + r.height() * f, st);
            }
            dot(bl);
            dot(tr);
        }
        Tool::Text => {
            p.text(r.center(), Align2::CENTER_CENTER, egui_phosphor::regular::TEXT_T, FontId::proportional(18.0), col);
        }
        Tool::Measure => {
            p.text(r.center(), Align2::CENTER_CENTER, egui_phosphor::regular::RULER, FontId::proportional(18.0), col);
        }
    }
}

/// Distance between two points of a chart: a shaded box with arrows and the numbers.
pub fn paint_measure(p: &Painter, a: Pos2, b: Pos2, r: Rect, up: bool, lines: &[String]) {
    let c = if up { Color32::from_rgb(41, 98, 255) } else { Color32::from_rgb(242, 54, 69) };
    let q = Rect::from_two_pos(a, b);
    p.rect_filled(q, 0.0, c.gamma_multiply(0.2));
    let st = Stroke::new(1.3_f32, c);
    let arrow = |from: Pos2, to: Pos2| {
        p.line_segment([from, to], st);
        let d = to - from;
        if d.length() > 12.0 {
            let (u, n) = (d.normalized() * 6.0, d.normalized().rot90() * 4.0);
            p.add(Shape::line(vec![to - u + n, to, to - u - n], st));
        }
    };
    arrow(pos2(q.center().x, a.y), pos2(q.center().x, b.y));
    arrow(pos2(a.x, q.center().y), pos2(b.x, q.center().y));
    let mut j = egui::text::LayoutJob::simple(lines.join("\n"), FontId::proportional(12.5), Color32::WHITE, f32::INFINITY);
    j.halign = egui::Align::Center;
    let g = p.layout_job(j);
    let size = g.rect.size() + vec2(20.0, 12.0);
    // Beyond the second point, and always inside the chart.
    let y = if up { q.top() - size.y - 6.0 } else { q.bottom() + 6.0 };
    let min = pos2(
        (q.center().x - size.x / 2.0).min(r.right() - size.x - 4.0).max(r.left() + 4.0),
        y.min(r.bottom() - size.y - 4.0).max(r.top() + 4.0),
    );
    p.rect_filled(Rect::from_min_size(min, size), 6.0, c);
    p.galley(min + vec2(10.0, 6.0) - g.rect.min.to_vec2(), g, Color32::WHITE);
}

#[cfg(test)]
mod tests {
    use super::*;
    const R: Rect = Rect { min: Pos2 { x: 0.0, y: 0.0 }, max: Pos2 { x: 100.0, y: 100.0 } };

    #[test]
    fn ray_goes_forward_only_and_extended_both_ways() {
        let (a, b) = (pos2(50.0, 50.0), pos2(60.0, 50.0));
        assert_eq!(extend(a, b, R, false).unwrap(), [a, pos2(100.0, 50.0)]);
        assert_eq!(extend(a, b, R, true).unwrap(), [pos2(0.0, 50.0), pos2(100.0, 50.0)]);
        // starts right of the view and points away
        assert!(extend(pos2(150.0, 50.0), pos2(160.0, 50.0), R, false).is_none());
        assert!(extend(a, a, R, true).is_none());
    }

    #[test]
    fn hit_testing() {
        let y = |p: f64| p as f32;
        let mut d = Drawing::new(Tool::Trend, Look::default(), (0.0, 0.0));
        d.pts = vec![(0.0, 0.0), (10.0, 10.0)];
        let s = [pos2(0.0, 0.0), pos2(10.0, 10.0)];
        assert!(d.distance(&s, R, &y, pos2(5.0, 5.0)) < 0.01);
        assert!(d.distance(&s, R, &y, pos2(50.0, 50.0)) > 50.0);
        d.tool = Tool::Ray;
        assert!(d.distance(&s, R, &y, pos2(50.0, 50.0)) < 0.01);
        d.tool = Tool::Rect;
        assert!(d.distance(&s, R, &y, pos2(5.0, 6.0)) <= 3.0);
        d.look.fill = false;
        assert!(d.distance(&s, R, &y, pos2(5.0, 5.0)) > 3.0);
    }

    #[test]
    fn fib_levels_run_from_second_point_to_first() {
        let mut d = Drawing::new(Tool::Fib, Look::default(), (0.0, 0.0));
        d.pts = vec![(0.0, 100.0), (1.0, 200.0)];
        let rows = d.fib_rows(&|p| p as f32);
        assert_eq!(rows[0].1, 200.0);
        assert_eq!(rows[6].1, 100.0);
        assert!((rows[4].1 - 138.2).abs() < 1e-9);
    }
}
