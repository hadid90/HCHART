//! Plain data types shared by every module.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Candle {
    pub t: i64,
    pub o: f64,
    pub h: f64,
    pub l: f64,
    pub c: f64,
    pub v: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Tf {
    M1,
    M5,
    M15,
    M30,
    H1,
    H4,
    D1,
    W1,
    Mo1,
}

impl Tf {
    pub const ALL: [Tf; 9] = [Tf::M1, Tf::M5, Tf::M15, Tf::M30, Tf::H1, Tf::H4, Tf::D1, Tf::W1, Tf::Mo1];

    pub fn label(self) -> &'static str {
        match self {
            Tf::M1 => "1m",
            Tf::M5 => "5m",
            Tf::M15 => "15m",
            Tf::M30 => "30m",
            Tf::H1 => "1H",
            Tf::H4 => "4H",
            Tf::D1 => "1D",
            Tf::W1 => "1W",
            Tf::Mo1 => "1M",
        }
    }

    pub fn secs(self) -> i64 {
        match self {
            Tf::M1 => 60,
            Tf::M5 => 300,
            Tf::M15 => 900,
            Tf::M30 => 1800,
            Tf::H1 => 3600,
            Tf::H4 => 14400,
            Tf::D1 => 86400,
            Tf::W1 => 7 * 86400,
            Tf::Mo1 => 30 * 86400,
        }
    }

    pub fn intraday(self) -> bool {
        self.secs() < 86400
    }

    /// Start of the bar of this timeframe that contains `t`.
    pub fn bucket(self, t: i64) -> i64 {
        use chrono::{DateTime, Datelike, NaiveDate};
        match self {
            Tf::W1 => ((t.div_euclid(86400) + 3).div_euclid(7) * 7 - 3) * 86400,
            Tf::Mo1 => DateTime::from_timestamp(t, 0)
                .and_then(|d| NaiveDate::from_ymd_opt(d.year(), d.month(), 1))
                .and_then(|d| d.and_hms_opt(0, 0, 0))
                .map_or(t, |d| d.and_utc().timestamp()),
            _ => t.div_euclid(self.secs()) * self.secs(),
        }
    }
}

/// Merge small bars into bars of a larger timeframe.
pub fn aggregate(src: &[Candle], tf: Tf) -> Vec<Candle> {
    let mut out: Vec<Candle> = Vec::new();
    for c in src {
        let t = tf.bucket(c.t);
        match out.last_mut() {
            Some(l) if l.t == t => {
                l.h = l.h.max(c.h);
                l.l = l.l.min(c.l);
                l.c = c.c;
                l.v += c.v;
            }
            _ => out.push(Candle { t, ..*c }),
        }
    }
    out
}

pub fn heikin_ashi(src: &[Candle]) -> Vec<Candle> {
    let mut out: Vec<Candle> = Vec::with_capacity(src.len());
    for c in src {
        let close = (c.o + c.h + c.l + c.c) / 4.0;
        let open = out.last().map_or((c.o + c.c) / 2.0, |p| (p.o + p.c) / 2.0);
        out.push(Candle { t: c.t, o: open, h: c.h.max(open).max(close), l: c.l.min(open).min(close), c: close, v: c.v });
    }
    out
}

/// Append fresh bars to history, replacing any overlapping tail.
pub fn merge_tail(hist: &mut Vec<Candle>, tail: &[Candle]) {
    let Some(first) = tail.first() else { return };
    // The first bar of a tail may be cut off at its start, so keep the stored one if there is one.
    let keep = hist.partition_point(|c| c.t < first.t);
    let overlap = hist.get(keep).is_some_and(|c| c.t == first.t);
    if overlap {
        hist.truncate(keep + 1);
        hist.extend_from_slice(&tail[1..]);
        if tail.len() == 1 {
            let l = hist.last_mut().unwrap();
            l.h = l.h.max(first.h);
            l.l = l.l.min(first.l);
            l.c = first.c;
            l.v = l.v.max(first.v);
        }
    } else {
        hist.truncate(keep);
        hist.extend_from_slice(tail);
    }
}

pub const BTC_DOM: &str = "BTC.D";
pub const FED: &str = "FEDFUNDS";

pub fn decimals(symbol: &str, p: f64) -> usize {
    if symbol == FED || symbol == BTC_DOM {
        return 2;
    }
    let a = p.abs();
    if a >= 20.0 {
        2
    } else if a >= 1.0 {
        4
    } else if a >= 0.01 {
        5
    } else {
        8
    }
}

pub fn fmt_price(symbol: &str, p: f64) -> String {
    fmt_like(symbol, p, p)
}

/// Write `p` with the decimals that suit a price of size `like`, e.g. for price differences.
pub fn fmt_like(symbol: &str, p: f64, like: f64) -> String {
    let d = decimals(symbol, like);
    let s = format!("{:.*}", d, p.abs());
    let (int, frac) = s.split_once('.').unwrap_or((&s, ""));
    let mut g = String::new();
    for (i, ch) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            g.push(',');
        }
        g.push(ch);
    }
    let sign = if p < 0.0 { "-" } else { "" };
    format!("{sign}{g}.{frac}")
}

pub fn fmt_vol(v: f64) -> String {
    let a = v.abs();
    if a >= 1e9 {
        format!("{:.2}B", v / 1e9)
    } else if a >= 1e6 {
        format!("{:.2}M", v / 1e6)
    } else if a >= 1e3 {
        format!("{:.2}K", v / 1e3)
    } else {
        format!("{v:.0}")
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SymbolRef {
    pub symbol: String,
    pub name: String,
}

impl SymbolRef {
    pub fn new(symbol: &str, name: &str) -> Self {
        Self { symbol: symbol.into(), name: name.into() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn c(t: i64, p: f64) -> Candle {
        Candle { t, o: p, h: p + 1.0, l: p - 1.0, c: p, v: 1.0 }
    }

    #[test]
    fn week_starts_monday_and_month_on_first() {
        // 2026-12-19 is a Saturday.
        let t = 1797638400;
        assert_eq!(Tf::W1.bucket(t), t - 5 * 86400);
        assert_eq!(Tf::Mo1.bucket(t), t - 18 * 86400);
    }

    #[test]
    fn aggregate_combines_ohlcv() {
        let a = aggregate(&[c(0, 5.0), c(3600, 9.0), c(14400, 2.0)], Tf::H4);
        assert_eq!(a.len(), 2);
        assert_eq!((a[0].o, a[0].h, a[0].l, a[0].c, a[0].v), (5.0, 10.0, 4.0, 9.0, 2.0));
    }

    #[test]
    fn tail_merge_replaces_overlap_and_appends() {
        let mut h = vec![c(0, 1.0), c(60, 2.0), c(120, 3.0)];
        merge_tail(&mut h, &[c(60, 99.0), c(120, 4.0), c(180, 5.0)]);
        assert_eq!(h.iter().map(|x| x.c).collect::<Vec<_>>(), vec![1.0, 2.0, 4.0, 5.0]);
        merge_tail(&mut h, &[c(180, 7.0)]);
        assert_eq!(h.last().unwrap().c, 7.0);
        assert_eq!(h.len(), 4);
    }

    #[test]
    fn price_format() {
        assert_eq!(fmt_price("X", 1234567.891), "1,234,567.89");
        assert_eq!(fmt_price("X", -0.13403), "-0.13403");
        assert_eq!(fmt_price(FED, 4.14), "4.14");
        assert_eq!(fmt_like("X", 7.0, 4186.7), "7.00");
    }
}
