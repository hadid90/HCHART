//! Indicator definitions and maths. Every indicator is described by a small table (numbers,
//! switches, choices, colours), so the settings window and the save format are the same for all.
use crate::model::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    TrendCloud,
    Sma,
    Ema,
    Smma,
    Bollinger,
    Vwap,
    Volume,
    Rsi,
    Macd,
    Stochastic,
    Atr,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Style {
    pub color: [u8; 4],
    pub width: f32,
    pub visible: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Indicator {
    pub id: u64,
    pub kind: Kind,
    pub visible: bool,
    pub nums: Vec<f64>,
    pub flags: Vec<bool>,
    pub choices: Vec<usize>,
    pub styles: Vec<Style>,
    /// Height of the separate pane as a share of the chart.
    pub pane: f32,
}

pub struct Num(pub &'static str, pub f64, pub f64, pub f64);
pub struct Choice(pub &'static str, pub &'static [&'static str], pub usize);
/// label, colour, width, visible. A width of 0 means "colour only".
pub struct StyleDef(pub &'static str, pub [u8; 4], pub f32, pub bool);

pub struct Def {
    pub name: &'static str,
    pub about: &'static str,
    pub overlay: bool,
    pub nums: &'static [Num],
    pub flags: &'static [(&'static str, bool)],
    pub choices: &'static [Choice],
    pub styles: &'static [StyleDef],
}

const UP: [u8; 4] = [38, 166, 154, 255];
const DOWN: [u8; 4] = [239, 83, 80, 255];
const BLUE: [u8; 4] = [41, 98, 255, 255];
const ORANGE: [u8; 4] = [255, 152, 0, 255];
const PURPLE: [u8; 4] = [156, 39, 176, 255];
const MA_TF: &[&str] = &["Chart", "15m", "1H", "4H", "1D", "1W"];
const SIDES: &[&str] = &["Off", "Bullish only", "Bearish only", "Both"];

pub mod tc {
    //! Positions inside the Trend Cloud settings lists.
    pub const ATR_LEN: usize = 4;
    pub const STOP: usize = 5;
    pub const TARGET: usize = 6;
    pub const F_DYN: usize = 0;
    pub const F_STRICT_ENG: usize = 4;
    pub const F_STRICT_STRIKE: usize = 5;
    pub const F_ALERT: usize = 6;
    pub const F_RISK: usize = 7;
    pub const F_SESSIONS: usize = 8;
    pub const F_TODAY: usize = 12;
    pub const C_SMALL: usize = 0;
    pub const C_LARGE: usize = 1;
    pub const C_ENG: usize = 2;
    pub const C_STRIKE: usize = 3;
    pub const C_TF: usize = 4;
    pub const S_UP: usize = 4;
    pub const S_DOWN: usize = 5;
    pub const S_SMALL: usize = 6;
    pub const S_LARGE_UP: usize = 7;
    pub const S_LARGE_DOWN: usize = 8;
    pub const S_MARK_UP: usize = 9;
    pub const S_MARK_DOWN: usize = 10;
}

impl Kind {
    pub const ALL: [Kind; 11] = [
        Kind::TrendCloud,
        Kind::Sma,
        Kind::Ema,
        Kind::Smma,
        Kind::Bollinger,
        Kind::Vwap,
        Kind::Volume,
        Kind::Rsi,
        Kind::Macd,
        Kind::Stochastic,
        Kind::Atr,
    ];

    pub fn def(self) -> Def {
        let none = Def { name: "", about: "", overlay: true, nums: &[], flags: &[], choices: &[], styles: &[] };
        match self {
            Kind::TrendCloud => Def {
                name: "Trend Cloud",
                about: "Four smoothed averages with trend clouds, candle patterns, stop/target levels and sessions",
                nums: &[
                    Num("Average 1 length", 21.0, 1.0, 1000.0),
                    Num("Average 2 length", 50.0, 1.0, 1000.0),
                    Num("Average 3 length", 100.0, 1.0, 1000.0),
                    Num("Average 4 length", 200.0, 1.0, 1000.0),
                    Num("ATR length", 14.0, 1.0, 200.0),
                    Num("Stop distance (x ATR)", 1.5, 0.1, 20.0),
                    Num("Target distance (x ATR)", 3.0, 0.1, 50.0),
                ],
                flags: &[
                    ("Average 1 changes color with trend", false),
                    ("Average 2 changes color with trend", false),
                    ("Average 3 changes color with trend", false),
                    ("Average 4 changes color with trend", true),
                    ("Strict engulfing", false),
                    ("Strict 3-line strike", false),
                    ("Alert me on new patterns", false),
                    ("Show stop and target levels", false),
                    ("Shade Sydney session", false),
                    ("Shade Tokyo session", false),
                    ("Shade London session", false),
                    ("Shade New York session", false),
                    ("Sessions for today only", false),
                ],
                choices: &[
                    Choice("Small cloud (1 to 2)", &["Off", "Solid", "Trend colors"], 2),
                    Choice("Large cloud (4 to price)", &["Off", "On"], 1),
                    Choice("Engulfing candles", SIDES, 3),
                    Choice("3-line strike", SIDES, 3),
                    Choice("Average 1 timeframe", MA_TF, 0),
                    Choice("Average 2 timeframe", MA_TF, 0),
                    Choice("Average 3 timeframe", MA_TF, 0),
                    Choice("Average 4 timeframe", MA_TF, 0),
                ],
                styles: &[
                    StyleDef("Average 1", [120, 144, 180, 255], 1.5, true),
                    StyleDef("Average 2", [106, 255, 0, 255], 1.5, true),
                    StyleDef("Average 3", [255, 193, 7, 255], 1.5, false),
                    StyleDef("Average 4", [255, 5, 0, 255], 2.0, true),
                    StyleDef("Bullish", [16, 185, 129, 255], 0.0, true),
                    StyleDef("Bearish", [244, 63, 94, 255], 0.0, true),
                    StyleDef("Small cloud (solid)", [120, 144, 180, 60], 0.0, true),
                    StyleDef("Large cloud up", [16, 185, 129, 22], 0.0, true),
                    StyleDef("Large cloud down", [244, 63, 94, 22], 0.0, true),
                    StyleDef("Bullish signals", [16, 185, 129, 255], 0.0, true),
                    StyleDef("Bearish signals", [244, 63, 94, 255], 0.0, true),
                ],
                ..none
            },
            Kind::Sma => Def { name: "SMA", about: "Simple moving average", nums: &[Num("Length", 20.0, 1.0, 1000.0)], styles: &[StyleDef("Line", BLUE, 1.5, true)], ..none },
            Kind::Ema => Def { name: "EMA", about: "Exponential moving average", nums: &[Num("Length", 21.0, 1.0, 1000.0)], styles: &[StyleDef("Line", ORANGE, 1.5, true)], ..none },
            Kind::Smma => Def { name: "SMMA", about: "Smoothed moving average", nums: &[Num("Length", 50.0, 1.0, 1000.0)], styles: &[StyleDef("Line", PURPLE, 1.5, true)], ..none },
            Kind::Bollinger => Def {
                name: "Bollinger Bands",
                about: "Average with bands at a set number of deviations",
                nums: &[Num("Length", 20.0, 1.0, 1000.0), Num("Deviations", 2.0, 0.1, 10.0)],
                styles: &[StyleDef("Middle", ORANGE, 1.0, true), StyleDef("Bands", BLUE, 1.0, true), StyleDef("Fill", [41, 98, 255, 18], 0.0, true)],
                ..none
            },
            Kind::Vwap => Def { name: "VWAP", about: "Volume-weighted average price, restarting each day", styles: &[StyleDef("Line", [233, 30, 99, 255], 1.5, true)], ..none },
            Kind::Volume => Def { name: "Volume", about: "Traded volume at the bottom of the chart", styles: &[StyleDef("Up", [38, 166, 154, 110], 0.0, true), StyleDef("Down", [239, 83, 80, 110], 0.0, true)], ..none },
            Kind::Rsi => Def {
                name: "RSI",
                about: "Relative strength index",
                overlay: false,
                nums: &[Num("Length", 14.0, 1.0, 500.0), Num("Upper level", 70.0, 50.0, 100.0), Num("Lower level", 30.0, 0.0, 50.0)],
                styles: &[StyleDef("RSI", [126, 87, 194, 255], 1.5, true)],
                ..none
            },
            Kind::Macd => Def {
                name: "MACD",
                about: "Moving average convergence/divergence",
                overlay: false,
                nums: &[Num("Fast", 12.0, 1.0, 500.0), Num("Slow", 26.0, 1.0, 500.0), Num("Signal", 9.0, 1.0, 500.0)],
                styles: &[StyleDef("MACD", BLUE, 1.5, true), StyleDef("Signal", ORANGE, 1.5, true), StyleDef("Histogram up", UP, 0.0, true), StyleDef("Histogram down", DOWN, 0.0, true)],
                ..none
            },
            Kind::Stochastic => Def {
                name: "Stochastic",
                about: "Where price closed inside its recent range",
                overlay: false,
                nums: &[Num("%K length", 14.0, 1.0, 500.0), Num("%K smoothing", 3.0, 1.0, 100.0), Num("%D length", 3.0, 1.0, 100.0)],
                styles: &[StyleDef("%K", BLUE, 1.5, true), StyleDef("%D", ORANGE, 1.5, true)],
                ..none
            },
            Kind::Atr => Def { name: "ATR", about: "Average true range", overlay: false, nums: &[Num("Length", 14.0, 1.0, 500.0)], styles: &[StyleDef("ATR", DOWN, 1.5, true)], ..none },
        }
    }
}

impl Indicator {
    pub fn new(kind: Kind, id: u64) -> Self {
        let mut i = Self { id, kind, visible: true, nums: vec![], flags: vec![], choices: vec![], styles: vec![], pane: 0.22 };
        i.repair();
        i
    }

    /// Fill in settings that a file from an older version does not have yet.
    pub fn repair(&mut self) {
        let d = self.kind.def();
        for n in &d.nums[self.nums.len().min(d.nums.len())..] {
            self.nums.push(n.1);
        }
        for f in &d.flags[self.flags.len().min(d.flags.len())..] {
            self.flags.push(f.1);
        }
        for c in &d.choices[self.choices.len().min(d.choices.len())..] {
            self.choices.push(c.2);
        }
        for s in &d.styles[self.styles.len().min(d.styles.len())..] {
            self.styles.push(Style { color: s.1, width: s.2, visible: s.3 });
        }
        for (v, n) in self.nums.iter_mut().zip(d.nums) {
            *v = if v.is_finite() { v.clamp(n.2, n.3) } else { n.1 };
        }
        for (v, c) in self.choices.iter_mut().zip(d.choices) {
            *v = (*v).min(c.1.len() - 1);
        }
        self.pane = if self.pane.is_finite() { self.pane.clamp(0.06, 0.7) } else { 0.22 };
    }

    pub fn title(&self) -> String {
        let d = self.kind.def();
        let n = if self.kind == Kind::TrendCloud { 4 } else { d.nums.len() };
        let p: Vec<String> = self.nums.iter().take(n).map(|x| format!("{x}")).collect();
        if p.is_empty() {
            d.name.into()
        } else {
            format!("{} {}", d.name, p.join(" "))
        }
    }

    fn len(&self, i: usize) -> usize {
        self.nums[i].round().max(1.0) as usize
    }
}

#[derive(Clone, Debug)]
pub struct Mark {
    pub i: usize,
    pub up: bool,
    /// Engulfing marks are triangles, 3-line strikes are diamonds.
    pub strike: bool,
}

#[derive(Clone, Debug)]
pub enum Plot {
    /// `trend`: per-bar up/down, recolours the line with the two given styles.
    Line { v: Vec<f64>, style: usize, trend: Option<(Vec<bool>, usize, usize)> },
    Hist { v: Vec<f64>, up: usize, down: usize },
    /// Area between two series; `up`/`down` pick the colour by which one is on top.
    Fill { a: Vec<f64>, b: Vec<f64>, up: usize, down: usize, alpha: Option<u8> },
    Volume { up: usize, down: usize },
    Marks { m: Vec<Mark>, up: usize, down: usize },
}

#[derive(Clone, Debug, Default)]
pub struct Computed {
    pub plots: Vec<Plot>,
    pub levels: Vec<f64>,
    pub range: Option<(f64, f64)>,
    /// Latest ATR, for the stop/target panel.
    pub atr: Option<f64>,
}

pub fn compute(ind: &Indicator, c: &[Candle], tf: Tf) -> Computed {
    let close: Vec<f64> = c.iter().map(|x| x.c).collect();
    let line = |v, style| Plot::Line { v, style, trend: None };
    let mut out = Computed::default();
    match ind.kind {
        Kind::Sma => out.plots.push(line(sma(&close, ind.len(0)), 0)),
        Kind::Ema => out.plots.push(line(ema(&close, ind.len(0)), 0)),
        Kind::Smma => out.plots.push(line(smma(&close, ind.len(0)), 0)),
        Kind::Bollinger => {
            let n = ind.len(0);
            let mid = sma(&close, n);
            let mut hi = vec![f64::NAN; c.len()];
            let mut lo = hi.clone();
            for i in n.saturating_sub(1)..c.len() {
                let m = mid[i];
                let var = close[i + 1 - n..=i].iter().map(|x| (x - m).powi(2)).sum::<f64>() / n as f64;
                let d = var.sqrt() * ind.nums[1];
                hi[i] = m + d;
                lo[i] = m - d;
            }
            out.plots.push(Plot::Fill { a: hi.clone(), b: lo.clone(), up: 2, down: 2, alpha: None });
            out.plots.push(line(mid, 0));
            out.plots.push(line(hi, 1));
            out.plots.push(line(lo, 1));
        }
        Kind::Vwap => {
            let (mut pv, mut vol, mut day) = (0.0, 0.0, i64::MIN);
            let v = c
                .iter()
                .map(|x| {
                    // On daily bars and up a daily restart means nothing, so restart each year instead.
                    let d = if tf.intraday() { x.t.div_euclid(86400) } else { x.t.div_euclid(31556952) };
                    if d != day {
                        (pv, vol, day) = (0.0, 0.0, d);
                    }
                    pv += (x.h + x.l + x.c) / 3.0 * x.v;
                    vol += x.v;
                    if vol > 0.0 { pv / vol } else { f64::NAN }
                })
                .collect();
            out.plots.push(line(v, 0));
        }
        Kind::Volume => out.plots.push(Plot::Volume { up: 0, down: 1 }),
        Kind::Rsi => {
            out.plots.push(line(rsi(&close, ind.len(0)), 0));
            out.levels = vec![ind.nums[1], ind.nums[2]];
            out.range = Some((0.0, 100.0));
        }
        Kind::Macd => {
            let (f, s) = (ema(&close, ind.len(0)), ema(&close, ind.len(1)));
            let m: Vec<f64> = f.iter().zip(&s).map(|(a, b)| a - b).collect();
            let sig = ema(&m, ind.len(2));
            let h = m.iter().zip(&sig).map(|(a, b)| a - b).collect();
            out.plots.push(Plot::Hist { v: h, up: 2, down: 3 });
            out.plots.push(line(m, 0));
            out.plots.push(line(sig, 1));
            out.levels = vec![0.0];
        }
        Kind::Stochastic => {
            let n = ind.len(0);
            let raw: Vec<f64> = (0..c.len())
                .map(|i| {
                    if i + 1 < n {
                        return f64::NAN;
                    }
                    let w = &c[i + 1 - n..=i];
                    let hi = w.iter().map(|x| x.h).fold(f64::MIN, f64::max);
                    let lo = w.iter().map(|x| x.l).fold(f64::MAX, f64::min);
                    if hi > lo { (c[i].c - lo) / (hi - lo) * 100.0 } else { 50.0 }
                })
                .collect();
            let k = sma(&raw, ind.len(1));
            let d = sma(&k, ind.len(2));
            out.plots.push(line(k, 0));
            out.plots.push(line(d, 1));
            out.levels = vec![80.0, 20.0];
            out.range = Some((0.0, 100.0));
        }
        Kind::Atr => out.plots.push(line(atr(c, ind.len(0)), 0)),
        Kind::TrendCloud => trend_cloud(ind, c, tf, &close, &mut out),
    }
    out
}

fn trend_cloud(ind: &Indicator, c: &[Candle], tf: Tf, close: &[f64], out: &mut Computed) {
    let ma: Vec<Vec<f64>> = (0..4)
        .map(|i| {
            let want = [None, Some(Tf::M15), Some(Tf::H1), Some(Tf::H4), Some(Tf::D1), Some(Tf::W1)][ind.choices[tc::C_TF + i]];
            match want {
                Some(w) if w.secs() > tf.secs() => smma_higher(c, ind.len(i), w),
                _ => smma(close, ind.len(i)),
            }
        })
        .collect();
    if ind.choices[tc::C_LARGE] == 1 {
        out.plots.push(Plot::Fill { a: close.to_vec(), b: ma[3].clone(), up: tc::S_LARGE_UP, down: tc::S_LARGE_DOWN, alpha: None });
    }
    match ind.choices[tc::C_SMALL] {
        1 => out.plots.push(Plot::Fill { a: ma[0].clone(), b: ma[1].clone(), up: tc::S_SMALL, down: tc::S_SMALL, alpha: None }),
        2 => out.plots.push(Plot::Fill { a: ma[0].clone(), b: ma[1].clone(), up: tc::S_UP, down: tc::S_DOWN, alpha: Some(60) }),
        _ => {}
    }
    for (i, v) in ma.into_iter().enumerate().rev() {
        let trend = ind.flags[tc::F_DYN + i].then(|| (v.iter().zip(close).map(|(m, c)| c >= m).collect(), tc::S_UP, tc::S_DOWN));
        out.plots.push(Plot::Line { v, style: i, trend });
    }
    let mut m = patterns(c, ind.choices[tc::C_ENG], ind.flags[tc::F_STRICT_ENG], false);
    m.extend(patterns(c, ind.choices[tc::C_STRIKE], ind.flags[tc::F_STRICT_STRIKE], true));
    m.sort_by_key(|x| x.i);
    out.plots.push(Plot::Marks { m, up: tc::S_MARK_UP, down: tc::S_MARK_DOWN });
    out.atr = atr(c, ind.len(tc::ATR_LEN)).last().copied().filter(|a| a.is_finite());
}

/// `side` follows SIDES: off, bullish, bearish, both.
pub fn patterns(c: &[Candle], side: usize, strict: bool, strike: bool) -> Vec<Mark> {
    let (want_up, want_down) = (side == 1 || side == 3, side == 2 || side == 3);
    let need = if strike { 3 } else { 1 };
    let mut out = Vec::new();
    for i in need..c.len() {
        let (b, p) = (&c[i], &c[i - 1]);
        let (up, down) = if strike {
            let w = &c[i - 3..i];
            let red = w.iter().all(|x| x.c < x.o);
            let green = w.iter().all(|x| x.c > x.o);
            // Loose: take out the last candle. Strict: take out all three.
            let line = if strict { w[0].o } else { p.o };
            (red && b.c > line && b.c > b.o, green && b.c < line && b.c < b.o)
        } else {
            let up = p.c < p.o && b.c > b.o && b.o <= p.c && b.c >= p.o;
            let down = p.c > p.o && b.c < b.o && b.o >= p.c && b.c <= p.o;
            (up && (!strict || b.c > p.h), down && (!strict || b.c < p.l))
        };
        if (up && want_up) || (down && want_down) {
            out.push(Mark { i, up, strike });
        }
    }
    out
}

pub fn sma(v: &[f64], n: usize) -> Vec<f64> {
    let mut out = vec![f64::NAN; v.len()];
    let Some(s) = v.iter().position(|x| x.is_finite()) else { return out };
    let mut sum = 0.0;
    for i in s..v.len() {
        sum += v[i];
        if i >= s + n {
            sum -= v[i - n];
        }
        if i + 1 >= s + n {
            out[i] = sum / n as f64;
        }
    }
    out
}

fn recursive(v: &[f64], n: usize, k: f64) -> Vec<f64> {
    let mut out = vec![f64::NAN; v.len()];
    let Some(s) = v.iter().position(|x| x.is_finite()) else { return out };
    if v.len() < s + n {
        return out;
    }
    let mut p = v[s..s + n].iter().sum::<f64>() / n as f64;
    out[s + n - 1] = p;
    for i in s + n..v.len() {
        p += (v[i] - p) * k;
        out[i] = p;
    }
    out
}

pub fn ema(v: &[f64], n: usize) -> Vec<f64> {
    recursive(v, n, 2.0 / (n as f64 + 1.0))
}

pub fn smma(v: &[f64], n: usize) -> Vec<f64> {
    recursive(v, n, 1.0 / n as f64)
}

/// Smoothed average of a higher timeframe, drawn on lower bars. Each bar only uses higher bars that
/// had already closed plus its own close, so past values never change later.
fn smma_higher(c: &[Candle], n: usize, tf: Tf) -> Vec<f64> {
    let big = aggregate(c, tf);
    let avg = smma(&big.iter().map(|x| x.c).collect::<Vec<_>>(), n);
    let mut j = 0;
    c.iter()
        .map(|x| {
            let b = tf.bucket(x.t);
            while j + 1 < big.len() && big[j].t < b {
                j += 1;
            }
            if j == 0 { f64::NAN } else { avg[j - 1] + (x.c - avg[j - 1]) / n as f64 }
        })
        .collect()
}

pub fn rsi(v: &[f64], n: usize) -> Vec<f64> {
    let mut g = vec![f64::NAN; v.len()];
    let mut l = g.clone();
    for i in 1..v.len() {
        let d = v[i] - v[i - 1];
        g[i] = d.max(0.0);
        l[i] = (-d).max(0.0);
    }
    let (g, l) = (smma(&g, n), smma(&l, n));
    g.iter().zip(&l).map(|(g, l)| if g + l == 0.0 { 50.0 } else { 100.0 * g / (g + l) }).collect()
}

pub fn atr(c: &[Candle], n: usize) -> Vec<f64> {
    let tr: Vec<f64> = (0..c.len())
        .map(|i| {
            let r = c[i].h - c[i].l;
            if i == 0 { r } else { r.max((c[i].h - c[i - 1].c).abs()).max((c[i].l - c[i - 1].c).abs()) }
        })
        .collect();
    smma(&tr, n)
}

// ---- Trading sessions ----

/// Unix time of 00:00 UTC on the nth (1-based, 0 = last) Sunday of a month.
fn sunday(year: i32, month: u32, nth: u32) -> i64 {
    use chrono::{Datelike, NaiveDate};
    let first = NaiveDate::from_ymd_opt(year, month, 1).unwrap();
    let s1 = 1 + (7 - first.weekday().num_days_from_sunday()) % 7;
    let mut d = s1 + 7 * (nth.max(1) - 1);
    if nth == 0 {
        while NaiveDate::from_ymd_opt(year, month, d + 7).is_some() {
            d += 7;
        }
    }
    NaiveDate::from_ymd_opt(year, month, d).unwrap().and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp()
}

/// Whether `t` falls in a session: 0 Sydney, 1 Tokyo, 2 London, 3 New York (local business hours).
pub fn in_session(which: usize, t: i64) -> bool {
    use chrono::{DateTime, Datelike};
    let y = DateTime::from_timestamp(t, 0).map_or(2000, |d| d.year());
    let (off, open, close) = match which {
        0 => {
            let winter = t >= sunday(y, 4, 1) - 8 * 3600 && t < sunday(y, 10, 1) - 8 * 3600;
            (if winter { 10 } else { 11 }, 7, 16)
        }
        1 => (9, 9, 18),
        2 => {
            let summer = t >= sunday(y, 3, 0) + 3600 && t < sunday(y, 10, 0) + 3600;
            (i64::from(summer), 8, 17)
        }
        _ => {
            let summer = t >= sunday(y, 3, 2) + 7 * 3600 && t < sunday(y, 11, 1) + 6 * 3600;
            (if summer { -4 } else { -5 }, 8, 17)
        }
    };
    let l = t + off * 3600;
    let dow = (l.div_euclid(86400) + 4).rem_euclid(7); // 0 = Sunday
    let h = l.rem_euclid(86400) / 3600;
    (1..=5).contains(&dow) && h >= open && h < close
}

#[cfg(test)]
mod tests {
    use super::*;
    fn k(o: f64, c: f64) -> Candle {
        Candle { t: 0, o, h: o.max(c) + 0.5, l: o.min(c) - 0.5, c, v: 1.0 }
    }
    fn series(n: usize, step: i64) -> Vec<Candle> {
        (0..n)
            .map(|i| {
                let p = 100.0 + (i as f64 / 7.0).sin() * 10.0 + i as f64 * 0.01;
                Candle { t: 1_700_000_000 / step * step + i as i64 * step, ..k(p, p + (i as f64).cos()) }
            })
            .collect()
    }

    #[test]
    fn averages() {
        let v = [1.0, 2.0, 3.0, 4.0, 5.0];
        assert_eq!(&sma(&v, 3)[2..], &[2.0, 3.0, 4.0]);
        assert_eq!(&ema(&v, 3)[2..], &[2.0, 3.0, 4.0]);
        // smma: 2, (2*2+4)/3, ...
        let s = smma(&v, 3);
        assert!(s[1].is_nan() && (s[3] - 8.0 / 3.0).abs() < 1e-12);
        assert!((s[4] - (2.0 * s[3] + 5.0) / 3.0).abs() < 1e-12);
    }

    #[test]
    fn rsi_extremes() {
        let up: Vec<f64> = (0..30).map(f64::from).collect();
        assert_eq!(*rsi(&up, 14).last().unwrap(), 100.0);
        let flat = vec![5.0; 30];
        assert_eq!(*rsi(&flat, 14).last().unwrap(), 50.0);
    }

    #[test]
    fn engulfing_loose_strict_and_sides() {
        let loose = [k(10.0, 9.0), k(9.0, 10.2)]; // previous high is 10.5
        assert_eq!(patterns(&loose, 3, false, false).len(), 1);
        assert_eq!(patterns(&loose, 3, true, false).len(), 0);
        assert_eq!(patterns(&loose, 2, false, false).len(), 0);
        let bear = [k(9.0, 10.0), k(10.0, 8.0)];
        let m = patterns(&bear, 3, true, false);
        assert!(m.len() == 1 && !m[0].up);
    }

    #[test]
    fn three_line_strike() {
        let mut c = vec![k(10.0, 9.0), k(9.0, 8.0), k(8.0, 7.0), k(7.0, 8.5)];
        assert_eq!(patterns(&c, 3, false, true).len(), 1);
        assert_eq!(patterns(&c, 3, true, true).len(), 0);
        c[3] = k(7.0, 10.5);
        assert!(patterns(&c, 1, true, true)[0].up);
        assert_eq!(patterns(&c, 2, true, true).len(), 0);
    }

    #[test]
    fn every_indicator_handles_any_length() {
        for kind in Kind::ALL {
            for n in [0, 1, 2, 30, 500] {
                let c = series(n, 3600);
                let mut ind = Indicator::new(kind, 1);
                if kind == Kind::TrendCloud {
                    ind.choices[tc::C_TF] = 4;
                }
                for p in compute(&ind, &c, Tf::H1).plots {
                    if let Plot::Line { v, .. } | Plot::Hist { v, .. } = p {
                        assert_eq!(v.len(), n, "{kind:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn higher_timeframe_average_does_not_repaint() {
        let c = series(2000, 3600);
        let full = smma_higher(&c, 20, Tf::D1);
        let part = smma_higher(&c[..1500], 20, Tf::D1);
        assert!(full[1499].is_finite());
        for i in 0..1500 {
            assert!(full[i] == part[i] || (full[i].is_nan() && part[i].is_nan()), "{i}");
        }
        // The last bar of a day equals the plain daily average.
        let big = aggregate(&c, Tf::D1);
        let d = smma(&big.iter().map(|x| x.c).collect::<Vec<_>>(), 20);
        let i = c.iter().rposition(|x| Tf::D1.bucket(x.t) == big[50].t).unwrap();
        assert!((full[i] - d[50]).abs() < 1e-9);
    }

    #[test]
    fn sessions_follow_daylight_saving() {
        // 2026-01-14 (Wed) and 2026-07-15 (Wed), 13:00 and 12:00 UTC
        let (jan, jul) = (1768348800, 1784073600);
        assert!(in_session(3, jan + 13 * 3600) && !in_session(3, jan + 12 * 3600));
        assert!(in_session(3, jul + 12 * 3600));
        assert!(in_session(2, jul + 7 * 3600) && !in_session(2, jan + 7 * 3600));
        assert!(!in_session(2, jan + 3 * 86400 + 12 * 3600)); // Saturday
    }

    #[test]
    fn repair_fills_missing_settings() {
        let mut i = Indicator::new(Kind::TrendCloud, 1);
        i.nums.truncate(2);
        i.choices[0] = 99;
        i.styles.clear();
        i.repair();
        assert_eq!(i.nums.len(), 7);
        assert_eq!(i.styles.len(), 11);
        assert_eq!(i.choices[0], 2);
    }
}
