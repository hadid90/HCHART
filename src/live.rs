//! Live prices over two WebSocket streams: Coinbase for coins, Yahoo Finance for everything else.
//! Bitcoin dominance and TOTAL3 have no stream of their own, so they are worked out every second
//! from the live prices of the largest coins and corrected against CoinMarketCap every minute.
use crate::data::{self, Coin, Msg, Tick};
use crate::model::*;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::ErrorKind;
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tungstenite::{Message, WebSocket};

type Tls = rustls::StreamOwned<rustls::ClientConnection, TcpStream>;
type Ws = WebSocket<Tls>;
type Res<T> = Result<T, String>;

/// Prices reach the screen in batches this far apart.
const FLUSH: Duration = Duration::from_millis(250);

#[derive(Default)]
struct Shared {
    /// Symbols the app wants, in the app's (Yahoo's) spelling.
    want: BTreeSet<String>,
    /// Coinbase's USD markets, e.g. "BTC-USD".
    products: BTreeSet<String>,
    /// Coin tickers by CoinMarketCap number, because Yahoo writes some coins as "SUI20947-USD".
    tickers: HashMap<u32, String>,
    basket: Option<Basket>,
}

/// The largest coins, for working out market totals between two CoinMarketCap updates.
struct Basket {
    /// Market cap of the listed coins other than BTC and ETH when the list was made.
    alts: f64,
    /// Coinbase market, coins in circulation and price when the list was made.
    coins: Vec<(String, f64, f64)>,
    btc: (f64, f64),
    eth: (f64, f64),
    /// CoinMarketCap's own totals compared with what the list adds up to.
    fix_alts: f64,
}

#[derive(Clone)]
pub struct Live {
    s: Arc<Mutex<Shared>>,
}

/// The market on Coinbase that matches a symbol of the app.
fn product(symbol: &str, s: &Shared) -> Option<String> {
    let base = symbol.strip_suffix("-USD")?;
    let digits = base.len() - base.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    let known = base[base.len() - digits..].parse().ok().and_then(|id: u32| s.tickers.get(&id));
    let p = match known {
        Some(t) if base[..base.len() - digits].eq_ignore_ascii_case(t) => format!("{t}-USD"),
        _ => symbol.to_string(),
    };
    s.products.contains(&p).then_some(p)
}

impl Live {
    pub fn start(agent: ureq::Agent, tx: Sender<Msg>, ctx: eframe::egui::Context) -> Self {
        let live = Self { s: Arc::default() };
        for job in [yahoo as fn(&Live, &ureq::Agent, &Out) -> Res<()>, coinbase] {
            let (l, a, o) = (live.clone(), agent.clone(), Out { tx: tx.clone(), ctx: ctx.clone() });
            std::thread::spawn(move || {
                let mut wait = 1;
                loop {
                    let began = Instant::now();
                    let _ = job(&l, &a, &o);
                    wait = if began.elapsed().as_secs() > 60 { 1 } else { (wait * 2).min(30) };
                    std::thread::sleep(Duration::from_secs(wait));
                }
            });
        }
        live
    }

    pub fn want(&self, symbols: BTreeSet<String>) {
        self.s.lock().unwrap().want = symbols;
    }

    /// New coin list and market totals from CoinMarketCap.
    pub fn basket(&self, coins: &[Coin], total: f64, btc_share: f64, eth_share: f64) {
        let mut s = self.s.lock().unwrap();
        s.tickers = coins.iter().map(|c| (c.id, c.symbol.clone())).collect();
        let supply = |sym: &str| coins.iter().find(|c| c.symbol == sym).map(|c| (c.cap / c.price, c.price));
        let (Some(btc), Some(eth)) = (supply("BTC"), supply("ETH")) else { return };
        let rest = || coins.iter().filter(|c| c.symbol != "BTC" && c.symbol != "ETH" && c.price > 0.0);
        let alts: f64 = rest().map(|c| c.cap).sum();
        let fix = total * (1.0 - (btc_share + eth_share) / 100.0) / alts;
        if !fix.is_finite() || alts <= 0.0 {
            return;
        }
        // CoinMarketCap's total is a few minutes older than its list; averaging evens that out.
        let fix_alts = s.basket.as_ref().map_or(fix, |b| b.fix_alts * 0.8 + fix * 0.2);
        let mut seen = BTreeSet::new();
        let big = rest().filter(|c| !c.stable && seen.insert(c.symbol.clone())).take(60);
        let coins = big.map(|c| (format!("{}-USD", c.symbol), c.cap / c.price, c.price)).filter(|c| s.products.is_empty() || s.products.contains(&c.0)).collect();
        s.basket = Some(Basket { alts, coins, btc, eth, fix_alts });
    }
}

impl Basket {
    /// Bitcoin dominance in percent and TOTAL3 in dollars.
    fn totals(&self, live: &HashMap<String, f64>) -> (f64, f64) {
        // A price that is far off belongs to another coin with the same ticker.
        let now = |p: &str, old: f64| live.get(p).copied().filter(|x| (x / old - 1.0).abs() < 0.2).unwrap_or(old);
        let moved: f64 = self.coins.iter().map(|(p, n, old)| n * (now(p, *old) - old)).sum();
        let total3 = self.fix_alts * (self.alts + moved);
        let btc = self.btc.0 * now("BTC-USD", self.btc.1);
        let eth = self.eth.0 * now("ETH-USD", self.eth.1);
        (btc / (btc + eth + total3) * 100.0, total3)
    }
}

struct Out {
    tx: Sender<Msg>,
    ctx: eframe::egui::Context,
}

/// Collects prices and passes them on a few times per second, keeping the highs and lows between.
struct Batch<'a> {
    out: &'a Out,
    ticks: BTreeMap<String, Tick>,
    sent: Instant,
}

impl<'a> Batch<'a> {
    fn new(out: &'a Out) -> Self {
        Self { out, ticks: BTreeMap::new(), sent: Instant::now() }
    }
    fn add(&mut self, t: Tick) {
        match self.ticks.get_mut(&t.symbol) {
            Some(o) if t.ext.is_none() == o.ext.is_none() => {
                let (lo, hi) = (o.lo.min(t.lo), o.hi.max(t.hi));
                *o = Tick { lo, hi, ..t };
            }
            _ => {
                self.ticks.insert(t.symbol.clone(), t);
            }
        }
    }
    fn flush(&mut self) -> Res<()> {
        if self.sent.elapsed() < FLUSH || self.ticks.is_empty() {
            return Ok(());
        }
        self.sent = Instant::now();
        let list = std::mem::take(&mut self.ticks).into_values().collect();
        self.out.tx.send(Msg::Ticks(list)).map_err(|e| e.to_string())?;
        self.out.ctx.request_repaint();
        Ok(())
    }
}

fn tls() -> Res<Arc<rustls::ClientConfig>> {
    // Same library as the plain requests use; it also builds for Android without extra tools.
    #[allow(deprecated)]
    let ring = Arc::new(rustls::crypto::ring::default_provider());
    let b = rustls::ClientConfig::builder_with_provider(ring.clone()).with_safe_default_protocol_versions().map_err(|e| e.to_string())?;
    // The system's own certificate check where there is one, as for all other requests.
    #[cfg(not(target_os = "android"))]
    let c = {
        let v = rustls_platform_verifier::Verifier::new(ring).map_err(|e| e.to_string())?;
        b.dangerous().with_custom_certificate_verifier(Arc::new(v)).with_no_client_auth()
    };
    #[cfg(target_os = "android")]
    let c = b.with_root_certificates(rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() }).with_no_client_auth();
    Ok(Arc::new(c))
}

fn connect(host: &str, path: &str) -> Res<Ws> {
    let mut last = "no address".to_string();
    for addr in (host, 443).to_socket_addrs().map_err(|e| e.to_string())? {
        let tcp = match TcpStream::connect_timeout(&addr, Duration::from_secs(8)) {
            Ok(t) => t,
            Err(e) => {
                last = e.to_string();
                continue;
            }
        };
        let _ = tcp.set_nodelay(true);
        tcp.set_read_timeout(Some(Duration::from_secs(10))).map_err(|e| e.to_string())?;
        tcp.set_write_timeout(Some(Duration::from_secs(10))).map_err(|e| e.to_string())?;
        let name = rustls::pki_types::ServerName::try_from(host.to_string()).map_err(|e| e.to_string())?;
        let c = rustls::ClientConnection::new(tls()?, name).map_err(|e| e.to_string())?;
        let (ws, _) = tungstenite::client(format!("wss://{host}{path}"), rustls::StreamOwned::new(c, tcp)).map_err(|e| e.to_string())?;
        // From here on a read gives up quickly, so that changes to the symbol list get through.
        ws.get_ref().sock.set_read_timeout(Some(Duration::from_millis(200))).map_err(|e| e.to_string())?;
        return Ok(ws);
    }
    Err(last)
}

/// The next text message, or nothing when none came in time.
fn read(ws: &mut Ws) -> Res<Option<Value>> {
    match ws.read() {
        Ok(Message::Text(t)) => Ok(serde_json::from_str(&t).ok()),
        Ok(Message::Close(_)) => Err("closed".into()),
        Ok(_) => Ok(None),
        Err(tungstenite::Error::Io(e)) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

fn send(ws: &mut Ws, v: Value) -> Res<()> {
    ws.send(Message::text(v.to_string())).map_err(|e| e.to_string())
}

// ---- Yahoo ----

fn yahoo(live: &Live, _: &ureq::Agent, out: &Out) -> Res<()> {
    let wanted = || -> BTreeSet<String> {
        let s = live.s.lock().unwrap();
        s.want.iter().filter(|x| ![BTC_DOM, TOTAL3, FED].contains(&x.as_str()) && product(x, &s).is_none()).cloned().collect()
    };
    while wanted().is_empty() {
        std::thread::sleep(Duration::from_millis(300));
    }
    let mut ws = connect("streamer.finance.yahoo.com", "/?version=2")?;
    let mut have = BTreeSet::new();
    let mut asked = Instant::now();
    let mut batch = Batch::new(out);
    loop {
        let want = wanted();
        let gone: Vec<_> = have.difference(&want).cloned().collect();
        if !gone.is_empty() {
            send(&mut ws, json!({ "unsubscribe": gone }))?;
        }
        // Asking again now and then also shows whether the connection is still alive.
        if want != have || asked.elapsed().as_secs() >= 15 {
            send(&mut ws, json!({ "subscribe": want }))?;
            asked = Instant::now();
            have = want;
        }
        if let Some(t) = read(&mut ws)?.and_then(|v| v["message"].as_str().and_then(yahoo_tick)) {
            if have.contains(&t.symbol) {
                batch.add(t);
            }
        }
        batch.flush()?;
    }
}

/// Yahoo packs each price as a base64 protobuf message.
fn yahoo_tick(b64: &str) -> Option<Tick> {
    use base64::Engine;
    let b = base64::engine::general_purpose::STANDARD.decode(b64).ok()?;
    let mut i = 0;
    let varint = |i: &mut usize| -> Option<u64> {
        let mut v = 0u64;
        for shift in (0..64).step_by(7) {
            let x = *b.get(*i)?;
            *i += 1;
            v |= ((x & 127) as u64) << shift;
            if x < 128 {
                return Some(v);
            }
        }
        None
    };
    let zigzag = |v: u64| (v >> 1) as i64 ^ -((v & 1) as i64);
    let mut t = Tick::default();
    let (mut price, mut change, mut session) = (None, None, 1);
    while i < b.len() {
        let tag = varint(&mut i)?;
        let field = tag >> 3;
        match tag & 7 {
            0 => {
                let v = varint(&mut i)?;
                match field {
                    3 => t.t = zigzag(v) / 1000,
                    7 => session = v,
                    9 => t.vol = Some(zigzag(v) as f64).filter(|v| *v > 0.0),
                    _ => {}
                }
            }
            1 => i += 8,
            2 => {
                let n = varint(&mut i)? as usize;
                let s = b.get(i..i.checked_add(n)?)?;
                if field == 1 {
                    t.symbol = String::from_utf8(s.to_vec()).ok()?;
                }
                i += n;
            }
            5 => {
                // Written out and read back, so that 0.1331 does not become 0.13310000300407.
                let v = f32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?).to_string().parse::<f64>().ok()?;
                match field {
                    2 => price = Some(v),
                    12 => change = Some(v),
                    _ => {}
                }
                i += 4;
            }
            _ => return None,
        }
    }
    let price = price.filter(|p| p.is_finite() && *p != 0.0)?;
    (t.price, t.lo, t.hi) = (price, price, price);
    if session == 1 {
        t.prev = change.map(|c| price - c);
    } else {
        // Before the opening or after the close: the regular price stays as it is.
        t.ext = Some(price);
    }
    (!t.symbol.is_empty()).then_some(t)
}

// ---- Coinbase ----

fn coinbase(live: &Live, agent: &ureq::Agent, out: &Out) -> Res<()> {
    if live.s.lock().unwrap().products.is_empty() {
        let list = data::coinbase_products(agent)?;
        live.s.lock().unwrap().products = list.into_iter().collect();
    }
    let totals = |s: &Shared| s.basket.is_some() && s.want.iter().any(|x| x == BTC_DOM || x == TOTAL3);
    // Market on Coinbase to symbol in the app, and the markets needed for the totals.
    let wanted = || -> (HashMap<String, String>, BTreeSet<String>) {
        let s = live.s.lock().unwrap();
        let mine: HashMap<_, _> = s.want.iter().filter_map(|x| Some((product(x, &s)?, x.clone()))).collect();
        let mut all: BTreeSet<String> = mine.keys().cloned().collect();
        if totals(&s) {
            let b = s.basket.as_ref().unwrap();
            let more = b.coins.iter().map(|c| c.0.clone()).chain(["BTC-USD".into(), "ETH-USD".into()]);
            all.extend(more.filter(|p| s.products.contains(p)));
        }
        (mine, all)
    };
    while wanted().1.is_empty() {
        std::thread::sleep(Duration::from_millis(300));
    }
    let mut ws = connect("ws-feed.exchange.coinbase.com", "/")?;
    let mut have = BTreeSet::new();
    let mut prices: HashMap<String, f64> = HashMap::new();
    let mut batch = Batch::new(out);
    let (mut heard, mut summed) = (Instant::now(), Instant::now());
    loop {
        let (mine, all) = wanted();
        for (kind, list) in [("subscribe", all.difference(&have)), ("unsubscribe", have.difference(&all))] {
            let list: Vec<_> = list.cloned().collect();
            if !list.is_empty() {
                send(&mut ws, json!({ "type": kind, "product_ids": list, "channels": ["ticker"] }))?;
            }
        }
        have = all;
        if let Some(v) = read(&mut ws)? {
            heard = Instant::now();
            let num = |k: &str| v[k].as_str().and_then(|x| x.parse::<f64>().ok());
            if let (Some("ticker"), Some(p), Some(price)) = (v["type"].as_str(), v["product_id"].as_str(), num("price")) {
                prices.insert(p.to_string(), price);
                if let Some(sym) = mine.get(p) {
                    let t = v["time"].as_str().and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok()).map_or_else(data::now, |t| t.timestamp());
                    // The volume shown for coins is that of all markets together, which Yahoo has.
                    batch.add(Tick { symbol: sym.clone(), t, price, lo: price, hi: price, ..Default::default() });
                }
            }
        }
        if heard.elapsed().as_secs() > 30 {
            return Err("silent".into());
        }
        if summed.elapsed().as_secs_f32() >= 1.0 {
            summed = Instant::now();
            let s = live.s.lock().unwrap();
            // Wait for most of the coins, or the first totals would jump around.
            if let Some(b) = s.basket.as_ref().filter(|_| totals(&s) && prices.len() * 2 > have.len()) {
                let (dom, t3) = b.totals(&prices);
                for (sym, p) in [(BTC_DOM, dom), (TOTAL3, t3)] {
                    if s.want.contains(sym) {
                        batch.add(Tick { symbol: sym.into(), t: data::now(), price: p, lo: p, hi: p, ..Default::default() });
                    }
                }
            }
        }
        batch.flush()?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_real_yahoo_message() {
        let t = yahoo_tick("CgdCVEMtVVNEFYMhN0cYwLqP+tFoIgNVU0QqA0NDQzApOAFFsd0cQEiAgOLumwFV/Rw5R127hjJHZeAyjER9u4YyR7ABgIDi7psB2AEE4AGAgOLumwHoAYCA4u6bAfIBA0JUQ4ECAAAAQBcwc0GJAgAApv22dWtC9QLgMoxE/QKx3RxA").unwrap();
        assert_eq!(t.symbol, "BTC-USD");
        assert!((t.price - 46881.5).abs() < 0.1, "{t:?}");
        assert!((t.prev.unwrap() - 45760.0).abs() < 5.0, "{t:?}");
        assert_eq!(t.t, 1797706084);
        assert!(yahoo_tick("CgdC").is_none() && yahoo_tick("!").is_none());
    }

    #[test]
    fn finds_the_coinbase_market() {
        let s = Shared {
            products: ["BTC-USD".into(), "SUI-USD".into()].into(),
            tickers: [(20947, "SUI".into())].into(),
            ..Default::default()
        };
        assert_eq!(product("BTC-USD", &s).unwrap(), "BTC-USD");
        assert_eq!(product("SUI20947-USD", &s).unwrap(), "SUI-USD");
        assert!(product("SUI999-USD", &s).is_none() && product("GC=F", &s).is_none() && product("XYZ-USD", &s).is_none());
    }

    #[test]
    fn totals_follow_the_coins() {
        let coin = |id, symbol: &str, price, cap| Coin { id, symbol: symbol.into(), price, cap, ..Default::default() };
        let l = Live { s: Arc::default() };
        l.basket(&[coin(1, "BTC", 100.0, 600.0), coin(2, "ETH", 10.0, 100.0), coin(3, "ADA", 1.0, 200.0)], 1000.0, 60.0, 10.0);
        let s = l.s.lock().unwrap();
        let b = s.basket.as_ref().unwrap();
        let (dom, t3) = b.totals(&HashMap::new());
        assert!((dom - 60.0).abs() < 1e-9 && (t3 - 300.0).abs() < 1e-9);
        let (dom, t3) = b.totals(&[("ADA-USD".to_string(), 1.1)].into());
        assert!(dom < 60.0 && (t3 - 330.0).abs() < 1e-9);
        // Another coin with the same ticker must not count.
        assert_eq!(b.totals(&[("ADA-USD".to_string(), 50.0)].into()).1, t3 / 1.1);
    }
}
