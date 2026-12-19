//! Market data: Yahoo Finance, CoinMarketCap (BTC dominance) and the New York Fed.
//! Every request runs on its own short-lived thread and reports back over a channel.
use crate::model::*;
use serde_json::Value;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;

pub enum Msg {
    Candles { symbol: String, tf: Tf, tail: bool, result: Result<Vec<Candle>, String> },
    Quotes(Vec<Quote>),
    QuotesDone { failed: Option<String> },
    Search { query: String, result: Result<Vec<SymbolRef>, String> },
    FedMoves(Vec<FedMove>),
}

#[derive(Clone, Debug)]
pub struct Quote {
    pub symbol: String,
    pub price: f64,
    pub prev: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FedMove {
    pub t: i64,
    pub rate: f64,
    pub delta: f64,
}

pub struct Feed {
    agent: ureq::Agent,
    tx: Sender<Msg>,
    ctx: eframe::egui::Context,
}

type Res<T> = Result<T, String>;
const YAHOO: &str = "https://query1.finance.yahoo.com";

impl Feed {
    pub fn new(ctx: eframe::egui::Context) -> (Self, Receiver<Msg>) {
        let (tx, rx) = channel();
        let tls = ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(25)))
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
            .tls_config(tls)
            .build()
            .new_agent();
        (Self { agent, tx, ctx }, rx)
    }

    fn spawn(&self, f: impl FnOnce(&ureq::Agent, &Sender<Msg>) + Send + 'static) {
        let (agent, tx, ctx) = (self.agent.clone(), self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            f(&agent, &tx);
            ctx.request_repaint();
        });
    }

    pub fn candles(&self, symbol: &str, tf: Tf, tail: bool) {
        let symbol = symbol.to_string();
        self.spawn(move |a, tx| {
            let result = fetch_candles(a, &symbol, tf, tail);
            let _ = tx.send(Msg::Candles { symbol, tf, tail, result });
        });
    }

    pub fn quotes(&self, symbols: Vec<String>) {
        let ctx = self.ctx.clone();
        self.spawn(move |a, tx| {
            let mut failed = None;
            let mut send = |r: Res<Vec<Quote>>| match r {
                Ok(q) => {
                    let _ = tx.send(Msg::Quotes(q));
                    ctx.request_repaint();
                }
                Err(e) => failed = Some(e),
            };
            let yahoo: Vec<&String> = symbols.iter().filter(|s| *s != BTC_DOM && *s != FED).collect();
            for part in yahoo.chunks(15) {
                send(yahoo_quotes(a, part));
            }
            if symbols.iter().any(|s| s == BTC_DOM) {
                send(dominance_quote(a));
            }
            if symbols.iter().any(|s| s == FED) {
                send(fed_quote(a));
            }
            let _ = tx.send(Msg::QuotesDone { failed });
        });
    }

    pub fn search(&self, query: &str) {
        let query = query.to_string();
        self.spawn(move |a, tx| {
            let result = search(a, &query);
            let _ = tx.send(Msg::Search { query, result });
        });
    }

    pub fn fed_moves(&self) {
        self.spawn(move |a, tx| {
            if let Ok(rows) = fed_rows(a, None) {
                let _ = tx.send(Msg::FedMoves(fed_changes(&rows)));
            }
        });
    }
}

fn get(a: &ureq::Agent, url: &str) -> Res<Value> {
    let mut last = String::new();
    for attempt in 0..2 {
        if attempt > 0 {
            std::thread::sleep(Duration::from_millis(600));
        }
        match a.get(url).call() {
            Ok(mut r) => {
                let body = r.body_mut().with_config().limit(40_000_000).read_to_string().map_err(|e| e.to_string())?;
                return serde_json::from_str(&body).map_err(|_| "The data source sent an unreadable reply".to_string());
            }
            Err(ureq::Error::StatusCode(404)) => return Err("No data for this symbol".into()),
            Err(ureq::Error::StatusCode(429)) => last = "The data source is limiting requests, will retry".into(),
            Err(e) => last = format!("Can't reach the data source ({e})"),
        }
    }
    Err(last)
}

fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

fn fetch_candles(a: &ureq::Agent, symbol: &str, tf: Tf, tail: bool) -> Res<Vec<Candle>> {
    // Higher timeframes are built from their base so that weeks and months line up everywhere.
    let base = match tf {
        Tf::H4 => Tf::H1,
        Tf::W1 | Tf::Mo1 => Tf::D1,
        t => t,
    };
    let bars = match symbol {
        FED => fed_candles(&fed_rows(a, tail.then_some(60))?),
        BTC_DOM => dominance(a, base, tail, tf)?,
        _ => yahoo_candles(a, symbol, base, tail, tf)?,
    };
    if bars.is_empty() {
        return Err("No data for this symbol and timeframe".into());
    }
    let finer = base != tf || (symbol == FED && tf.secs() > Tf::D1.secs());
    Ok(if finer { aggregate(&bars, tf) } else { bars })
}

fn yahoo_candles(a: &ureq::Agent, symbol: &str, base: Tf, tail: bool, want: Tf) -> Res<Vec<Candle>> {
    let interval = match base {
        Tf::M1 => "1m",
        Tf::M5 => "5m",
        Tf::M15 => "15m",
        Tf::M30 => "30m",
        Tf::H1 => "1h",
        _ => "1d",
    };
    let range = match (tail, want) {
        (false, Tf::M1) => "range=7d".to_string(),
        (false, Tf::M5 | Tf::M15 | Tf::M30) => "range=60d".into(),
        (false, Tf::H1 | Tf::H4) => "range=730d".into(),
        (false, _) => format!("period1=0&period2={}", now() + 86400),
        (true, Tf::M1 | Tf::M5 | Tf::M15 | Tf::M30) => "range=1d".into(),
        (true, Tf::H1 | Tf::H4) => "range=5d".into(),
        (true, Tf::D1) => "range=5d".into(),
        (true, _) => "range=3mo".into(),
    };
    let v = get(a, &format!("{YAHOO}/v8/finance/chart/{}?interval={interval}&{range}", enc(symbol)))?;
    parse_yahoo(&v, base)
}

fn parse_yahoo(v: &Value, tf: Tf) -> Res<Vec<Candle>> {
    let r = &v["chart"]["result"][0];
    let q = &r["indicators"]["quote"][0];
    let off = r["meta"]["gmtoffset"].as_i64().unwrap_or(0);
    let Some(ts) = r["timestamp"].as_array() else {
        return Err("No data for this symbol and timeframe".into());
    };
    let mut out: Vec<Candle> = Vec::with_capacity(ts.len());
    for (i, t) in ts.iter().enumerate() {
        let f = |k: &str| q[k][i].as_f64();
        let (Some(mut t), Some(o), Some(h), Some(l), Some(c)) = (t.as_i64(), f("open"), f("high"), f("low"), f("close")) else {
            continue;
        };
        if c <= 0.0 && o <= 0.0 && h <= 0.0 {
            continue;
        }
        if tf == Tf::D1 {
            // Daily stamps are exchange-local session starts. One spare hour absorbs daylight saving.
            t = (t + off + 3600).div_euclid(86400) * 86400;
        }
        let v = f("volume").unwrap_or(0.0);
        match out.last_mut() {
            // Yahoo ends with a "live" row stamped with the current second; fold it into its bar.
            Some(p) if t - p.t < tf.secs() => {
                p.h = p.h.max(h);
                p.l = p.l.min(l);
                p.c = c;
                p.v = p.v.max(v);
            }
            _ => out.push(Candle { t, o, h: h.max(o).max(c), l: l.min(o).min(c), c, v }),
        }
    }
    Ok(out)
}

fn yahoo_quotes(a: &ureq::Agent, symbols: &[&String]) -> Res<Vec<Quote>> {
    let list: Vec<String> = symbols.iter().map(|s| enc(s)).collect();
    let v = get(a, &format!("{YAHOO}/v8/finance/spark?symbols={}&range=1d&interval=5m", list.join(",")))?;
    let mut out = Vec::new();
    for s in symbols {
        let r = &v[s.as_str()];
        let price = r["close"].as_array().and_then(|c| c.iter().rev().find_map(Value::as_f64));
        let prev = r["chartPreviousClose"].as_f64().or(r["previousClose"].as_f64());
        if let Some(price) = price {
            out.push(Quote { symbol: s.to_string(), price, prev: prev.unwrap_or(price) });
        }
    }
    Ok(out)
}

// ---- BTC dominance ----

fn cmc(a: &ureq::Agent, interval: &str, start: i64, end: i64) -> Res<Vec<(i64, f64)>> {
    let v = get(
        a,
        &format!("https://api.coinmarketcap.com/data-api/v3/global-metrics/quotes/historical?format=chart&interval={interval}&timeStart={start}&timeEnd={end}"),
    )?;
    let rows = v["data"]["quotes"].as_array().ok_or("BTC dominance is unavailable right now")?;
    Ok(rows
        .iter()
        .filter_map(|r| {
            let t = chrono::DateTime::parse_from_rfc3339(r["timestamp"].as_str()?).ok()?.timestamp();
            Some((t, r["btcDominance"].as_f64().filter(|d| *d > 0.0)?))
        })
        .collect())
}

fn dominance(a: &ureq::Agent, base: Tf, tail: bool, want: Tf) -> Res<Vec<Candle>> {
    let end = now();
    // The source allows at most 2,200 points per call, so long histories come in pieces.
    let (interval, secs, pieces) = match base {
        Tf::M1 | Tf::M5 => ("5m", 300, 2),
        Tf::M15 => ("15m", 900, 3),
        Tf::M30 => ("15m", 900, 3),
        Tf::H1 => ("1h", 3600, 5),
        _ => ("1d", 86400, 3),
    };
    let mut pts = Vec::new();
    if tail {
        let bars = if want == Tf::Mo1 { 70 } else { 12.max(want.secs() * 2 / secs) };
        pts = cmc(a, interval, end - bars * secs, end)?;
    } else {
        let span = secs * 2100;
        for i in (0..pieces).rev() {
            pts.extend(cmc(a, interval, (end - (i + 1) * span).max(1367107200), end - i * span)?);
        }
    }
    if base == Tf::D1 {
        // Daily rows lag, so finish with the newest intraday value.
        if let Ok(live) = cmc(a, "5m", end - 3600, end) {
            pts.extend(live.last());
        }
    }
    pts.sort_by_key(|p| p.0);
    Ok(points_to_candles(&pts, base))
}

/// The source only gives one value per moment, so each bar opens where the last one closed.
fn points_to_candles(pts: &[(i64, f64)], tf: Tf) -> Vec<Candle> {
    let mut out: Vec<Candle> = Vec::new();
    for &(t, p) in pts {
        let t = tf.bucket(t);
        match out.last_mut() {
            Some(l) if l.t == t => {
                l.h = l.h.max(p);
                l.l = l.l.min(p);
                l.c = p;
            }
            last => {
                let o = last.map_or(p, |l| l.c);
                out.push(Candle { t, o, h: o.max(p), l: o.min(p), c: p, v: 0.0 });
            }
        }
    }
    out
}

fn dominance_quote(a: &ureq::Agent) -> Res<Vec<Quote>> {
    let end = now();
    let pts = cmc(a, "15m", end - 86400, end)?;
    let (Some(f), Some(l)) = (pts.first(), pts.last()) else {
        return Err("BTC dominance is unavailable right now".into());
    };
    Ok(vec![Quote { symbol: BTC_DOM.into(), price: l.1, prev: f.1 }])
}

// ---- New York Fed ----

struct FedRow {
    t: i64,
    rate: f64,
    target: Option<f64>,
}

fn fed_rows(a: &ureq::Agent, last_days: Option<i64>) -> Res<Vec<FedRow>> {
    let today = chrono::Utc::now().date_naive();
    let start = last_days.map_or("2000-01-01".to_string(), |d| (today - chrono::Duration::days(d)).to_string());
    let v = get(
        a,
        &format!("https://markets.newyorkfed.org/api/rates/unsecured/effr/search.json?startDate={start}&endDate={today}"),
    )?;
    let mut rows: Vec<FedRow> = v["refRates"]
        .as_array()
        .ok_or("The New York Fed is unavailable right now")?
        .iter()
        .filter_map(|r| {
            let d = chrono::NaiveDate::parse_from_str(r["effectiveDate"].as_str()?, "%Y-%m-%d").ok()?;
            Some(FedRow {
                t: d.and_hms_opt(0, 0, 0)?.and_utc().timestamp(),
                rate: r["percentRate"].as_f64()?,
                target: r["targetRateTo"].as_f64().or(r["targetRateFrom"].as_f64()),
            })
        })
        .collect();
    rows.sort_by_key(|r| r.t);
    rows.dedup_by_key(|r| r.t);
    Ok(rows)
}

fn fed_candles(rows: &[FedRow]) -> Vec<Candle> {
    let pts: Vec<_> = rows.iter().map(|r| (r.t, r.rate)).collect();
    points_to_candles(&pts, Tf::D1)
}

fn fed_changes(rows: &[FedRow]) -> Vec<FedMove> {
    let mut out = Vec::new();
    let mut last: Option<f64> = None;
    for r in rows {
        let Some(t) = r.target else { continue };
        if let Some(p) = last {
            if (t - p).abs() > 1e-9 {
                out.push(FedMove { t: r.t, rate: t, delta: t - p });
            }
        }
        last = Some(t);
    }
    out
}

fn fed_quote(a: &ureq::Agent) -> Res<Vec<Quote>> {
    let rows = fed_rows(a, Some(14))?;
    match rows.as_slice() {
        [.., p, l] => Ok(vec![Quote { symbol: FED.into(), price: l.rate, prev: p.rate }]),
        _ => Err("The New York Fed is unavailable right now".into()),
    }
}

// ---- Search ----

pub fn builtin_symbols() -> Vec<SymbolRef> {
    vec![SymbolRef::new(BTC_DOM, "Bitcoin Dominance"), SymbolRef::new(FED, "Fed Funds Rate")]
}

fn search(a: &ureq::Agent, query: &str) -> Res<Vec<SymbolRef>> {
    let v = get(a, &format!("{YAHOO}/v1/finance/search?q={}&quotesCount=20&newsCount=0", enc(query)))?;
    Ok(v["quotes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|q| {
            let name = q["longname"].as_str().or(q["shortname"].as_str()).unwrap_or("");
            Some(SymbolRef::new(q["symbol"].as_str()?, name))
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn yahoo_daily_dates_survive_dst_and_live_row_is_folded() {
        let v = json!({"chart":{"result":[{"meta":{"gmtoffset":-18000},
            // 2000-08-30 04:00Z (summer), 2026-12-18 05:00Z (winter), then a live row later that day
            "timestamp":[967608000,1797570000,1797600000],
            "indicators":{"quote":[{"open":[1.0,2.0,2.0],"high":[1.0,2.0,3.0],"low":[1.0,2.0,2.0],"close":[1.0,2.0,2.5],"volume":[1,2,null]}]}}]}});
        let c = parse_yahoo(&v, Tf::D1).unwrap();
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].t % 86400, 0);
        assert_eq!(c[0].t, 967593600);
        assert_eq!((c[1].h, c[1].c), (3.0, 2.5));
    }

    #[test]
    fn fed_moves_only_on_change() {
        let r = |t, x| FedRow { t, rate: x, target: Some(x) };
        let m = fed_changes(&[r(1, 4.0), r(2, 4.0), r(3, 4.25), r(4, 4.0)]);
        assert_eq!(m.len(), 2);
        assert_eq!((m[0].t, m[0].delta), (3, 0.25));
    }

    /// Hits the real services: cargo test --lib -- --ignored
    #[test]
    #[ignore]
    fn live_sources() {
        let (f, _rx) = Feed::new(Default::default());
        std::thread::scope(|s| {
            for sym in ["GC=F", "BTC-USD", "ETH-USD", "ADA-USD", BTC_DOM, FED] {
                let a = f.agent.clone();
                s.spawn(move || {
                    for tf in Tf::ALL {
                        let c = fetch_candles(&a, sym, tf, false).unwrap_or_else(|e| panic!("{sym} {tf:?}: {e}"));
                        let t = fetch_candles(&a, sym, tf, true).unwrap_or_else(|e| panic!("{sym} {tf:?} tail: {e}"));
                        assert!(c.windows(2).all(|w| w[0].t < w[1].t), "{sym} {tf:?} order");
                        println!("{sym:8} {:>3} bars {:6} tail {:4} last {}", tf.label(), c.len(), t.len(), c.last().unwrap().c);
                    }
                });
            }
        });
        println!("{:?}", yahoo_quotes(&f.agent, &[&"GC=F".to_string(), &"ADA-USD".to_string()]));
        println!("{:?} {:?}", dominance_quote(&f.agent), fed_quote(&f.agent));
    }
}
