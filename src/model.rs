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
pub const TOTAL3: &str = "TOTAL3";
pub const TOTAL3_NAME: &str = "Crypto Total Market Cap Excluding BTC and ETH, $";
/// Gold per gram, followed by a currency: XAUG-USD.
pub const GRAM: &str = "XAUG-";
pub const GRAMS_PER_OUNCE: f64 = 31.1034768;

/// The gold symbol and, unless it is in dollars, the exchange rate behind a per-gram symbol.
pub fn gram_of(symbol: &str) -> Option<(&'static str, Option<String>)> {
    let c = symbol.strip_prefix(GRAM)?;
    Some(("GC=F", (c != "USD").then(|| format!("{c}=X"))))
}

/// A symbol as traders write it: GOLD for GC=F, USDTRY for TRY=X.
pub fn ticker(symbol: &str) -> String {
    let named = [("GC=F", "GOLD"), ("SI=F", "SILVER"), ("CL=F", "USOIL"), ("BZ=F", "UKOIL"), ("DX-Y.NYB", "DXY"), ("^GSPC", "SPX"), ("^NDX", "NDX"), ("^IXIC", "IXIC"), ("^DJI", "DJI"), ("^VIX", "VIX")];
    if let Some(n) = named.iter().find(|n| n.0 == symbol) {
        return n.1.into();
    }
    if let Some(c) = symbol.strip_prefix(GRAM) {
        return format!("GOLDG{c}");
    }
    if let Some(fx) = symbol.strip_suffix("=X") {
        return if fx.len() == 3 { format!("USD{fx}") } else { fx.into() };
    }
    match symbol.rsplit_once('-') {
        Some((coin, money)) if money.len() == 3 => {
            // Yahoo adds a number to some coins: SUI20947-USD.
            let bare = coin.trim_end_matches(|c: char| c.is_ascii_digit());
            let coin = if bare.is_empty() || coin.len() - bare.len() < 3 { coin } else { bare };
            format!("{coin}{money}")
        }
        _ => symbol.into(),
    }
}

/// Asset types in the order in which lists show them.
pub const TYPES: [&str; 8] = ["Crypto", "Stocks", "Funds", "Indices", "Commodities", "Currencies", "Rates", "Other"];

/// The type of an asset. `kind` is what the price source calls it, or empty while that is not known.
pub fn asset_type(symbol: &str, kind: &str) -> &'static str {
    if symbol == BTC_DOM || symbol == TOTAL3 {
        return "Crypto";
    }
    if symbol.starts_with(GRAM) {
        return "Commodities";
    }
    if [FED, "^TNX", "^IRX", "^FVX", "^TYX"].contains(&symbol) {
        return "Rates";
    }
    if let Some(root) = symbol.strip_suffix("=F") {
        return match root {
            "ES" | "NQ" | "YM" | "RTY" | "MES" | "MNQ" | "MYM" | "M2K" => "Indices",
            "BTC" | "ETH" | "MBT" | "MET" | "SOL" | "MSL" | "QSOL" | "XRP" | "MXP" => "Crypto",
            "ZB" | "ZN" | "ZF" | "ZT" | "ZQ" | "UB" | "TN" | "SR1" | "SR3" | "ESR" | "EUS" | "AST" => "Rates",
            "DX" | "6A" | "6B" | "6C" | "6E" | "6J" | "6L" | "6M" | "6N" | "6S" => "Currencies",
            _ => "Commodities",
        };
    }
    if let Some(t) = TYPES.iter().find(|t| **t == kind) {
        return t;
    }
    match symbol.rsplit_once('-') {
        _ if symbol.ends_with("=X") => "Currencies",
        _ if symbol.starts_with('^') || symbol == "DX-Y.NYB" => "Indices",
        Some((_, money)) if money.len() == 3 && money.bytes().all(|b| b.is_ascii_uppercase()) => "Crypto",
        _ => "Stocks",
    }
}

/// Markets that never close, so every new bar can start from a live price.
pub fn always_open(symbol: &str) -> bool {
    symbol == BTC_DOM || symbol == TOTAL3 || (symbol.contains('-') && !symbol.starts_with(GRAM))
}

/// Put a live price into the newest bar, or start the next bar. Returns false when it does not fit.
pub fn live_bar(bars: &mut Vec<Candle>, tf: Tf, open_always: bool, t: i64, price: f64, lo: f64, hi: f64) -> bool {
    let Some(l) = bars.last_mut() else { return false };
    if t < l.t || price <= 0.0 {
        return false;
    }
    let next = if tf == Tf::Mo1 { tf.bucket(t).max(l.t) } else { l.t + (t - l.t).div_euclid(tf.secs()) * tf.secs() };
    if next == l.t {
        l.h = l.h.max(hi);
        l.l = l.l.min(lo);
        l.c = price;
        return true;
    }
    if !tf.intraday() && !open_always {
        // Trading days start at different times, so a new day comes from the source.
        return false;
    }
    if (next - l.t) / tf.secs() > 3 && open_always {
        return false; // a gap that has to be loaded first
    }
    // After a pause, the first price may be far from the last close, so the bar starts fresh.
    bars.push(Candle { t: next, o: price, h: hi.max(price), l: lo.min(price), c: price, v: 0.0 });
    true
}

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
    if symbol == TOTAL3 {
        return fmt_vol(p);
    }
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
    if a >= 1e12 {
        format!("{:.3}T", v / 1e12)
    } else if a >= 1e9 {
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
    fn live_prices_extend_the_chart() {
        let mut h = vec![c(0, 5.0), c(60, 5.0)];
        assert!(live_bar(&mut h, Tf::M1, true, 100, 7.0, 3.0, 8.0));
        assert_eq!((h[1].h, h[1].l, h[1].c), (8.0, 3.0, 7.0));
        assert!(live_bar(&mut h, Tf::M1, true, 125, 9.0, 9.0, 9.0));
        assert_eq!((h.len(), h[2].t, h[2].o), (3, 120, 9.0));
        assert!(!live_bar(&mut h, Tf::M1, true, 60, 1.0, 1.0, 1.0), "old prices are ignored");
        assert!(!live_bar(&mut h, Tf::M1, true, 9000, 1.0, 1.0, 1.0), "gaps are loaded");
        // Hourly stock bars start at half past.
        let mut s = vec![c(1800, 5.0)];
        assert!(live_bar(&mut s, Tf::H1, false, 1800 + 3700, 6.0, 6.0, 6.0));
        assert_eq!(s[1].t, 5400);
        let mut d = vec![c(0, 5.0)];
        assert!(live_bar(&mut d, Tf::D1, false, 80000, 6.0, 6.0, 6.0) && !live_bar(&mut d, Tf::D1, false, 90000, 6.0, 6.0, 6.0));
        assert!(live_bar(&mut d, Tf::D1, true, 90000, 6.0, 6.0, 6.0));
    }

    #[test]
    fn tickers() {
        let all = [("GC=F", "GOLD"), ("BTC-USD", "BTCUSD"), ("SUI20947-USD", "SUIUSD"), ("TRY=X", "USDTRY"), ("EURUSD=X", "EURUSD"), ("XAUG-USD", "GOLDGUSD"), ("BRK-B", "BRK-B"), ("2222.SR", "2222.SR"), ("C98-USD", "C98USD")];
        for (a, b) in all {
            assert_eq!(ticker(a), b);
        }
    }

    #[test]
    fn asset_types() {
        let all = [("BTC-USD", "", "Crypto"), (TOTAL3, "", "Crypto"), ("GC=F", "Futures", "Commodities"), ("XAUG-USD", "", "Commodities"), ("NQ=F", "Futures", "Indices"), ("ZN=F", "Futures", "Rates"), ("TRY=X", "", "Currencies"), ("^GSPC", "", "Indices"), ("DX-Y.NYB", "Indices", "Indices"), ("^TNX", "Indices", "Rates"), (FED, "", "Rates"), ("2222.SR", "", "Stocks"), ("BRK-B", "", "Stocks"), ("SPY", "Funds", "Funds"), ("AAPL", "Stocks", "Stocks"), ("ABC", "Other", "Other")];
        for (symbol, kind, want) in all {
            assert_eq!(asset_type(symbol, kind), want, "{symbol}");
        }
    }

    #[test]
    fn price_format() {
        assert_eq!(fmt_price(TOTAL3, 597.83e9), "597.83B");
        assert_eq!(fmt_price("X", 1234567.891), "1,234,567.89");
        assert_eq!(fmt_price("X", -0.13403), "-0.13403");
        assert_eq!(fmt_price(FED, 4.14), "4.14");
        assert_eq!(fmt_like("X", 7.0, 4186.7), "7.00");
    }
}
