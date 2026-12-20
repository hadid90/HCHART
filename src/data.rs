//! Market data: Yahoo Finance, CoinMarketCap (market totals, coin list) and the New York Fed.
//! Live prices come from `live.rs`. Every request runs on its own short-lived thread and reports back over a channel.
use crate::live::Live;
use crate::model::*;
use eframe::egui;
use serde_json::Value;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;

pub enum Msg {
    Candles { symbol: String, tf: Tf, tail: bool, result: Result<Vec<Candle>, String> },
    Quote { symbol: String, result: Result<(Quote, Option<Info>), String> },
    /// Live prices.
    Ticks(Vec<Tick>),
    Sector { symbol: String, sector: String },
    Search { query: String, result: Result<Vec<SymbolRef>, String> },
    FedMoves(Vec<FedMove>),
    Coins(Result<Vec<Coin>, String>),
    Logo { id: u32, image: Option<egui::ColorImage> },
    Market(crate::market::Part),
    /// A coin from the market panels, found under its name at Yahoo.
    Found(Result<SymbolRef, String>),
    /// The text of a settings file the user picked.
    Import(Result<String, String>),
    /// Something to tell the user.
    Note(String),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Quote {
    pub symbol: String,
    pub price: f64,
    pub prev: f64,
    pub t: i64,
    pub vol: Option<f64>,
    /// Price before the opening or after the close.
    pub ext: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tick {
    pub symbol: String,
    pub t: i64,
    pub price: f64,
    /// Lowest and highest price since the last tick that was passed on.
    pub lo: f64,
    pub hi: f64,
    pub prev: Option<f64>,
    pub vol: Option<f64>,
    pub ext: Option<f64>,
}

/// What the watchlist can group by.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Info {
    pub currency: String,
    pub kind: String,
    pub exchange: String,
    /// The exchange's time zone and its distance from UTC in seconds.
    pub zone: String,
    pub offset: i64,
    /// The latest trading day: before, during and after the main hours.
    pub pre: (i64, i64),
    pub regular: (i64, i64),
    pub post: (i64, i64),
    pub extended: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Coin {
    /// CoinMarketCap's number, also used for the logo.
    pub id: u32,
    pub symbol: String,
    pub name: String,
    pub price: f64,
    pub cap: f64,
    pub volume: f64,
    pub change: f64,
    pub stable: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FedMove {
    pub t: i64,
    pub rate: f64,
    pub delta: f64,
}

pub struct Feed {
    agent: ureq::Agent,
    pub tx: Sender<Msg>,
    ctx: egui::Context,
    pub live: Live,
}

pub type Res<T> = Result<T, String>;
const YAHOO: &str = "https://query1.finance.yahoo.com";

pub fn agent(patience: Duration) -> ureq::Agent {
    // Android's own certificate check needs a Java helper, so the built-in list is used there.
    let roots = if cfg!(target_os = "android") { ureq::tls::RootCerts::WebPki } else { ureq::tls::RootCerts::PlatformVerifier };
    let tls = ureq::tls::TlsConfig::builder().root_certs(roots).build();
    let c = ureq::Agent::config_builder().timeout_global(Some(patience)).user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64)").tls_config(tls);
    c.build().new_agent()
}

pub fn logo_url(id: u32) -> String {
    format!("https://s2.coinmarketcap.com/static/img/coins/64x64/{id}.png")
}

impl Feed {
    pub fn new(ctx: egui::Context) -> (Self, Receiver<Msg>) {
        let (tx, rx) = channel();
        let agent = agent(Duration::from_secs(25));
        let live = Live::start(agent.clone(), tx.clone(), ctx.clone());
        (Self { agent, tx, ctx, live }, rx)
    }

    #[cfg(test)]
    pub fn agent(&self) -> &ureq::Agent {
        &self.agent
    }

    pub fn spawn(&self, f: impl FnOnce(&ureq::Agent, &Sender<Msg>) + Send + 'static) {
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

    pub fn quote(&self, symbol: &str) {
        let symbol = symbol.to_string();
        self.spawn(move |a, tx| {
            let result = fetch_quote(a, &symbol);
            let _ = tx.send(Msg::Quote { symbol, result });
        });
    }

    pub fn sector(&self, symbol: &str) {
        let symbol = symbol.to_string();
        self.spawn(move |a, tx| {
            let v = get(a, &format!("{YAHOO}/v1/finance/search?q={}&quotesCount=8&newsCount=0", enc(&symbol))).unwrap_or_default();
            let hit = v["quotes"].as_array().into_iter().flatten().find(|q| q["symbol"] == symbol.as_str());
            let sector = hit.and_then(|q| q["sectorDisp"].as_str()).unwrap_or("").to_string();
            let _ = tx.send(Msg::Sector { symbol, sector });
        });
    }

    /// The largest coins, which the totals, the market panels and the logos all use.
    pub fn coins(&self) {
        let live = self.live.clone();
        self.spawn(move |a, tx| {
            let r = fetch_coins(a);
            if let (Ok(coins), Ok(v)) = (&r, get(a, &format!("{CMC}/global-metrics/quotes/latest"))) {
                let d = &v["data"];
                let f = |v: &Value| v.as_f64().unwrap_or(f64::NAN);
                live.basket(coins, f(&d["quotes"][0]["totalMarketCap"]), f(&d["btcDominance"]), f(&d["ethDominance"]));
            }
            let _ = tx.send(Msg::Coins(r));
        });
    }

    pub fn logo(&self, id: u32) {
        self.spawn(move |a, tx| {
            let image = bytes(a, &logo_url(id)).ok().and_then(|b| {
                let i = image::load_from_memory_with_format(&b, image::ImageFormat::Png).ok()?.to_rgba8();
                let size = [i.width() as usize, i.height() as usize];
                (size[0] <= 256 && size[1] <= 256).then(|| egui::ColorImage::from_rgba_unmultiplied(size, &i))
            });
            let _ = tx.send(Msg::Logo { id, image });
        });
    }

    /// Find the Yahoo symbol of a coin. Tickers are not unique, so the price has to match too.
    pub fn find_coin(&self, symbol: &str, name: &str, id: Option<u32>, price: f64) {
        let (symbol, name) = (symbol.to_uppercase(), name.to_string());
        self.spawn(move |a, tx| {
            let mut tries: Vec<String> = id.map(|i| format!("{symbol}{i}-USD")).into_iter().collect();
            tries.insert(0, format!("{symbol}-USD"));
            let fits = |s: &String| fetch_quote(a, s).is_ok_and(|(q, _)| (q.price / price - 1.0).abs() < 0.1);
            let mut hit = tries.iter().find(|s| fits(s)).cloned();
            if hit.is_none() {
                let more = search(a, &name).unwrap_or_default();
                hit = more.into_iter().map(|s| s.symbol).filter(|s| s.ends_with("-USD") && !tries.contains(s)).take(3).find(|s| fits(s));
            }
            let r = hit.map(|s| SymbolRef::new(&s, &name)).ok_or(format!("There is no price history for {name} ({symbol})"));
            let _ = tx.send(Msg::Found(r));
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

pub fn get(a: &ureq::Agent, url: &str) -> Res<Value> {
    serde_json::from_slice(&bytes(a, url)?).map_err(|_| "The data source sent an unreadable reply".to_string())
}

pub fn bytes(a: &ureq::Agent, url: &str) -> Res<Vec<u8>> {
    let mut last = String::new();
    for attempt in 0..2 {
        if attempt > 0 {
            std::thread::sleep(Duration::from_millis(600));
        }
        match a.get(url).call() {
            Ok(mut r) => {
                return r.body_mut().with_config().limit(40_000_000).read_to_vec().map_err(|e| e.to_string());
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

pub fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

fn fetch_candles(a: &ureq::Agent, symbol: &str, tf: Tf, tail: bool) -> Res<Vec<Candle>> {
    if let Some((base, fx)) = gram_of(symbol) {
        let gold = fetch_candles(a, base, tf, tail)?;
        let Some(fx) = fx else { return Ok(per_gram(&gold, &[])) };
        return Ok(per_gram(&gold, &fetch_candles(a, &fx, tf, tail)?));
    }
    // Higher timeframes are built from their base so that weeks and months line up everywhere.
    let base = match tf {
        Tf::H4 => Tf::H1,
        Tf::W1 | Tf::Mo1 => Tf::D1,
        t => t,
    };
    let bars = match symbol {
        FED => fed_candles(&fed_rows(a, tail.then_some(60))?),
        BTC_DOM | TOTAL3 => totals(a, symbol, base, tail, tf)?,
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

/// Gold is priced per troy ounce. `fx` holds units of the other currency per dollar.
fn per_gram(gold: &[Candle], fx: &[Candle]) -> Vec<Candle> {
    let rate = |t: i64| match fx {
        [] => 1.0,
        [first, ..] => fx.partition_point(|c| c.t <= t).checked_sub(1).map_or(first.c, |i| fx[i].c),
    };
    gold.iter()
        .map(|c| {
            let k = rate(c.t) / GRAMS_PER_OUNCE;
            Candle { o: c.o * k, h: c.h * k, l: c.l * k, c: c.c * k, ..*c }
        })
        .collect()
}

pub fn fetch_quote(a: &ureq::Agent, symbol: &str) -> Res<(Quote, Option<Info>)> {
    match symbol {
        FED => Ok((fed_quote(a)?, None)),
        BTC_DOM | TOTAL3 => Ok((totals_quote(a, symbol)?, None)),
        _ => {
            let v = get(a, &format!("{YAHOO}/v8/finance/chart/{}?interval=1d&range=1d", enc(symbol)))?;
            parse_meta(symbol, &v["chart"]["result"][0]["meta"]).ok_or("No price for this symbol".into())
        }
    }
}

fn parse_meta(symbol: &str, m: &Value) -> Option<(Quote, Option<Info>)> {
    let price = m["regularMarketPrice"].as_f64()?;
    let q = Quote {
        symbol: symbol.into(),
        price,
        prev: m["chartPreviousClose"].as_f64().or(m["previousClose"].as_f64()).unwrap_or(price),
        t: m["regularMarketTime"].as_i64().unwrap_or(0),
        vol: m["regularMarketVolume"].as_f64().filter(|v| *v > 0.0),
        // Yahoo adds the last price outside regular hours to the day's change.
        ext: m["hasPrePostMarketData"].as_bool().filter(|b| *b).and_then(|_| m["fulldayPrice"].as_f64()).filter(|p| (p - price).abs() > 1e-9),
    };
    let kind = match m["instrumentType"].as_str().unwrap_or("") {
        "EQUITY" => "Stocks",
        "CRYPTOCURRENCY" => "Crypto",
        "FUTURE" => "Futures",
        "CURRENCY" => "Currencies",
        "INDEX" => "Indices",
        "ETF" | "MUTUALFUND" => "Funds",
        _ => "Other",
    };
    let exchange = match m["fullExchangeName"].as_str().unwrap_or("") {
        "CCC" => "Crypto",
        "CCY" => "Currency market",
        x => x,
    };
    let part = |p: &str| {
        let p = &m["currentTradingPeriod"][p];
        (p["start"].as_i64().unwrap_or(0), p["end"].as_i64().unwrap_or(0))
    };
    let info = Info { currency: m["currency"].as_str().unwrap_or("").into(), kind: kind.into(), exchange: exchange.into(), zone: m["exchangeTimezoneName"].as_str().unwrap_or("").into(), offset: m["gmtoffset"].as_i64().unwrap_or(0), pre: part("pre"), regular: part("regular"), post: part("post"), extended: m["hasPrePostMarketData"] == true };
    Some((q, Some(info)))
}

// ---- Coins ----

const CMC: &str = "https://api.coinmarketcap.com/data-api/v3";

pub fn coinbase_products(a: &ureq::Agent) -> Res<Vec<String>> {
    let v = get(a, "https://api.exchange.coinbase.com/products")?;
    let online = v.as_array().into_iter().flatten().filter(|p| p["quote_currency"] == "USD" && p["status"] == "online" && p["trading_disabled"] != true);
    Ok(online.filter_map(|p| p["id"].as_str().map(String::from)).collect())
}

pub fn fetch_coins(a: &ureq::Agent) -> Res<Vec<Coin>> {
    let v = get(a, &format!("{CMC}/cryptocurrency/listing?start=1&limit=300&sortBy=market_cap&sortType=desc&convert=USD&cryptoType=all&tagType=all"))?;
    let list = v["data"]["cryptoCurrencyList"].as_array().ok_or("The coin list is unavailable right now")?;
    Ok(list
        .iter()
        .filter_map(|c| {
            let q = &c["quotes"][0];
            Some(Coin {
                id: c["id"].as_u64()? as u32,
                symbol: c["symbol"].as_str()?.into(),
                name: c["name"].as_str()?.into(),
                price: q["price"].as_f64().filter(|p| *p > 0.0)?,
                cap: q["marketCap"].as_f64().unwrap_or(0.0),
                volume: q["volume24h"].as_f64().unwrap_or(0.0),
                change: q["percentChange24h"].as_f64()?,
                stable: c["tags"].as_array().is_some_and(|t| t.iter().any(|x| x == "stablecoin")),
            })
        })
        .collect())
}

// ---- BTC dominance and TOTAL3 ----

fn cmc(a: &ureq::Agent, symbol: &str, interval: &str, start: i64, end: i64) -> Res<Vec<(i64, f64)>> {
    let v = get(
        a,
        &format!("{CMC}/global-metrics/quotes/historical?format=chart&interval={interval}&timeStart={start}&timeEnd={end}"),
    )?;
    let rows = v["data"]["quotes"].as_array().ok_or("Crypto market totals are unavailable right now")?;
    Ok(rows
        .iter()
        .filter_map(|r| {
            let t = chrono::DateTime::parse_from_rfc3339(r["timestamp"].as_str()?).ok()?.timestamp();
            let btc = r["btcDominance"].as_f64().filter(|d| *d > 0.0)?;
            if symbol == BTC_DOM {
                return Some((t, btc));
            }
            let total = r["quote"][0]["totalMarketCap"].as_f64().filter(|t| *t > 0.0)?;
            Some((t, total * (1.0 - (btc + r["ethDominance"].as_f64()?) / 100.0)))
        })
        .collect())
}

fn totals(a: &ureq::Agent, symbol: &str, base: Tf, tail: bool, want: Tf) -> Res<Vec<Candle>> {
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
        pts = cmc(a, symbol, interval, end - bars * secs, end)?;
    } else {
        let span = secs * 2100;
        for i in (0..pieces).rev() {
            pts.extend(cmc(a, symbol, interval, (end - (i + 1) * span).max(1367107200), end - i * span)?);
        }
    }
    if base == Tf::D1 {
        // Daily rows lag, so finish with the newest intraday value.
        if let Ok(live) = cmc(a, symbol, "5m", end - 3600, end) {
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

/// Today's change counts from midnight UTC, as for single coins.
fn totals_quote(a: &ureq::Agent, symbol: &str) -> Res<Quote> {
    let end = now();
    let pts = cmc(a, symbol, "5m", end.div_euclid(86400) * 86400 - 900, end)?;
    let Some(l) = pts.last() else { return Err("Crypto market totals are unavailable right now".into()) };
    let first = pts.iter().find(|p| p.0 >= end.div_euclid(86400) * 86400).unwrap_or(l);
    Ok(Quote { symbol: symbol.into(), price: l.1, prev: first.1, t: l.0, ..Default::default() })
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

fn fed_quote(a: &ureq::Agent) -> Res<Quote> {
    let rows = fed_rows(a, Some(14))?;
    match rows.as_slice() {
        [.., p, l] => Ok(Quote { symbol: FED.into(), price: l.rate, prev: p.rate, t: l.t, ..Default::default() }),
        _ => Err("The New York Fed is unavailable right now".into()),
    }
}

// ---- Search ----

pub fn builtin_symbols() -> Vec<SymbolRef> {
    let mut v = vec![SymbolRef::new(BTC_DOM, "Bitcoin Dominance"), SymbolRef::new(TOTAL3, TOTAL3_NAME), SymbolRef::new(FED, "Fed Funds Rate")];
    for (c, n) in [("USD", "US dollars"), ("EUR", "euros"), ("GBP", "British pounds"), ("TRY", "Turkish lira"), ("SAR", "Saudi riyals"), ("AED", "UAE dirhams"), ("EGP", "Egyptian pounds"), ("INR", "Indian rupees")] {
        v.push(SymbolRef::new(&format!("{GRAM}{c}"), &format!("Gold per gram in {n}")));
    }
    v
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
            for sym in ["GC=F", "BTC-USD", "AAPL", "XAUG-USD", "XAUG-TRY", BTC_DOM, TOTAL3, FED] {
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
        for sym in ["GC=F", "2222.SR", "AAPL", BTC_DOM, TOTAL3, FED] {
            println!("{:?}", fetch_quote(&f.agent, sym).unwrap());
        }
        let (f2, rx) = Feed::new(Default::default());
        f2.sector("AAPL");
        match rx.recv_timeout(Duration::from_secs(20)) {
            Ok(Msg::Sector { symbol, sector }) => assert_eq!((symbol.as_str(), sector.as_str()), ("AAPL", "Technology")),
            _ => panic!("no sector"),
        }
        assert!(fetch_coins(&f.agent).unwrap().len() > 250);
        assert!(coinbase_products(&f.agent).unwrap().len() > 100);
    }

    /// Watches the streams for a while: cargo test --lib live_stream -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_stream() {
        let (f, rx) = Feed::new(Default::default());
        f.coins();
        f.live.want(["BTC-USD", "ETH-USD", "ADA-USD", "SUI20947-USD", BTC_DOM, TOTAL3].map(String::from).into());
        let end = std::time::Instant::now() + Duration::from_secs(25);
        let mut n: std::collections::BTreeMap<String, (usize, f64, f64)> = Default::default();
        while let Ok(m) = rx.recv_timeout(end.saturating_duration_since(std::time::Instant::now())) {
            for t in if let Msg::Ticks(l) = m { l } else { vec![] } {
                let e = n.entry(t.symbol).or_insert((0, t.price, 0.0));
                (e.0, e.2) = (e.0 + 1, t.price);
            }
        }
        println!("{n:#?}");
        assert_eq!(n.len(), 6);
        assert!(n["BTC-USD"].0 >= 10 && n[TOTAL3].0 >= 10);
    }

    #[test]
    fn gold_per_gram_uses_the_rate_of_the_day() {
        let c = |t, p| Candle { t, o: p, h: p, l: p, c: p, v: 5.0 };
        let g = per_gram(&[c(0, GRAMS_PER_OUNCE), c(10, GRAMS_PER_OUNCE * 2.0)], &[c(5, 3.0), c(9, 4.0)]);
        assert!((g[0].c - 3.0).abs() < 1e-9 && (g[1].h - 8.0).abs() < 1e-9 && g[1].v == 5.0);
        assert_eq!(gram_of("XAUG-USD"), Some(("GC=F", None)));
        assert_eq!(gram_of("XAUG-TRY"), Some(("GC=F", Some("TRY=X".into()))));
        assert_eq!(gram_of("GC=F"), None);
    }
}
