//! Prices for the Android home screen widget. It runs without the app's window, so these are plain
//! calls that take and give JSON text.
use crate::data::{self, bytes, Coin, Quote};
use crate::model::*;
use crate::store::SECTION;
use crate::watch::{badge_of, change, in_points, percent};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::Path;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

const PATIENCE: Duration = Duration::from_secs(20);

fn list(text: &str) -> Vec<String> {
    serde_json::from_str(text).unwrap_or_default()
}

/// What is known about symbols without asking anyone: `{"BTC-USD": {"ticker", "letter", "color"}}`.
pub fn describe(symbols: &str) -> String {
    let all: Map<String, Value> = list(symbols)
        .into_iter()
        .map(|s| {
            let (c, letter) = badge_of(&s);
            let v = json!({ "ticker": ticker(&s), "letter": letter, "color": c });
            (s, v)
        })
        .collect();
    Value::Object(all).to_string()
}

/// The rows of a widget. `items` are those of a list, each with the "kind" that came with its price
/// if there is one; the answer has headings between them. `mode`: 0 for asset types or the list's own
/// sections if it has some, 1 for asset types, 2 for own sections, 3 for no headings.
pub fn arrange(items: &str, mode: i32) -> String {
    let all: Vec<Value> = serde_json::from_str(items).unwrap_or_default();
    let symbol = |v: &Value| v["symbol"].as_str().unwrap_or("").to_string();
    let own = all.iter().any(|v| symbol(v).starts_with(SECTION));
    if mode == 2 || (mode == 0 && own) {
        return Value::Array(all).to_string();
    }
    let plain = all.into_iter().filter(|v| !symbol(v).starts_with(SECTION));
    if mode == 3 {
        return Value::Array(plain.collect()).to_string();
    }
    let mut groups: Vec<(&str, Vec<Value>)> = TYPES.iter().map(|t| (*t, vec![])).collect();
    for v in plain {
        let t = asset_type(&symbol(&v), v["kind"].as_str().unwrap_or(""));
        if let Some(g) = groups.iter_mut().find(|g| g.0 == t) {
            g.1.push(v);
        }
    }
    let rows = groups.into_iter().filter(|g| !g.1.is_empty()).flat_map(|(t, l)| std::iter::once(json!({ "symbol": format!("{SECTION}{t}"), "name": t })).chain(l));
    Value::Array(rows.collect()).to_string()
}

fn shown(symbol: &str, q: &Quote, kind: &str) -> Value {
    let points = in_points(symbol);
    let d = change(q);
    let move_ = if points { format!("{d:+.2}") } else { format!("{:+.2}%", percent(q)) };
    let way = if d == 0.0 { 0 } else { d.signum() as i32 };
    json!({ "price": fmt_price(symbol, q.price) + if points { "%" } else { "" }, "change": move_, "way": way, "kind": kind })
}

/// Prices as the app writes them: `{"BTC-USD": {"price", "change", "way"}}`. Symbols that give no
/// answer in time are left out.
pub fn quotes(symbols: &str) -> String {
    let symbols = list(symbols);
    // Gold per gram needs gold and an exchange rate.
    let mut ask: Vec<String> = vec![];
    for s in &symbols {
        let parts = match gram_of(s) {
            Some((gold, fx)) => fx.into_iter().chain([gold.to_string()]).collect(),
            None => vec![s.clone()],
        };
        for p in parts {
            if !ask.contains(&p) {
                ask.push(p);
            }
        }
    }
    let agent = data::agent(Duration::from_secs(9));
    let (tx, rx) = channel();
    let start = Instant::now();
    for k in 0..6 {
        let (agent, tx) = (agent.clone(), tx.clone());
        let mine: Vec<String> = ask.iter().skip(k).step_by(6).cloned().collect();
        std::thread::spawn(move || {
            for s in mine {
                if start.elapsed() > PATIENCE {
                    break;
                }
                if let Ok((q, info)) = data::fetch_quote(&agent, &s) {
                    let _ = tx.send((s, q, info.map_or(String::new(), |i| i.kind)));
                }
            }
        });
    }
    drop(tx);
    let (mut got, mut kinds) = (HashMap::new(), HashMap::new());
    while let Ok((s, q, kind)) = rx.recv_timeout(PATIENCE.saturating_sub(start.elapsed())) {
        kinds.insert(s.clone(), kind);
        got.insert(s, q);
    }
    let mut out = Map::new();
    for s in symbols {
        let q = match gram_of(&s) {
            Some((gold, fx)) => {
                let one = Quote { price: 1.0, prev: 1.0, ..Default::default() };
                let rate = match &fx {
                    Some(f) => got.get(f),
                    None => Some(&one),
                };
                got.get(gold).zip(rate).map(|(g, r)| Quote { price: g.price * r.price / GRAMS_PER_OUNCE, prev: g.prev * r.prev / GRAMS_PER_OUNCE, ..Default::default() })
            }
            None => got.get(&s).cloned(),
        };
        if let Some(q) = q {
            out.insert(s.clone(), shown(&s, &q, kinds.get(&s).map_or("", String::as_str)));
        }
    }
    Value::Object(out).to_string()
}

/// The coin behind a symbol.
pub fn coin_of(coins: &[Coin], symbol: &str) -> Option<u32> {
    if symbol == BTC_DOM {
        return Some(1);
    }
    let base = symbol.strip_suffix("-USD").filter(|_| !symbol.starts_with(GRAM))?;
    let exact = coins.iter().find(|c| c.symbol.eq_ignore_ascii_case(base));
    exact.or_else(|| coins.iter().find(|c| base.strip_prefix(c.symbol.as_str()).is_some_and(|n| n == c.id.to_string()))).map(|c| c.id)
}

/// Put the logos of coins into `dir` as "SYMBOL.png"; an empty file means that there is none.
/// Returns whether anything new came in.
pub fn logos(symbols: &str, dir: &str) -> bool {
    let dir = Path::new(dir);
    let safe = |s: &String| s.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b)) && !s.starts_with('.');
    let need: Vec<String> = list(symbols).into_iter().filter(|s| (s.ends_with("-USD") && !s.starts_with(GRAM)) || s == BTC_DOM).filter(safe).filter(|s| !dir.join(format!("{s}.png")).exists()).collect();
    if need.is_empty() || std::fs::create_dir_all(dir).is_err() {
        return false;
    }
    let agent = data::agent(Duration::from_secs(9));
    let Ok(coins) = data::fetch_coins(&agent) else { return false };
    let mut any = false;
    for s in need {
        let png = match coin_of(&coins, &s) {
            Some(id) => match bytes(&agent, &data::logo_url(id)) {
                Ok(b) => b,
                Err(_) => continue,
            },
            None => vec![],
        };
        any |= std::fs::write(dir.join(format!("{s}.png")), png).is_ok();
    }
    any
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_prices_like_the_app() {
        let q = |price, prev| Quote { price, prev, ..Default::default() };
        assert_eq!(shown("BTC-USD", &q(46500.0, 46000.0), "Crypto"), json!({"price": "46,500.00", "change": "+1.09%", "way": 1, "kind": "Crypto"}));
        assert_eq!(shown(FED, &q(4.14, 4.14), ""), json!({"price": "4.14%", "change": "+0.00", "way": 0, "kind": ""}));
        let d: Value = serde_json::from_str(&describe("[\"GC=F\",\"AAPL\"]")).unwrap();
        assert_eq!((d["GC=F"]["ticker"].as_str(), d["AAPL"]["letter"].as_str()), (Some("GOLD"), Some("A")));
        assert_eq!(describe("not json"), "{}");
    }

    #[test]
    fn rows_are_grouped_by_type_unless_the_list_has_sections() {
        let rows = |items: Value, mode| -> Vec<String> {
            let v: Vec<Value> = serde_json::from_str(&arrange(&items.to_string(), mode)).unwrap();
            v.iter().map(|v| v["symbol"].as_str().unwrap().to_string()).collect()
        };
        let plain = json!([{"symbol": "GC=F"}, {"symbol": "BTC-USD"}, {"symbol": "SPY", "kind": "Funds"}, {"symbol": "ETH-USD"}]);
        let typed = ["###Crypto", "BTC-USD", "ETH-USD", "###Funds", "SPY", "###Commodities", "GC=F"];
        assert_eq!(rows(plain.clone(), 0), typed);
        assert_eq!(rows(plain, 2), ["GC=F", "BTC-USD", "SPY", "ETH-USD"]);
        let own = json!([{"symbol": "###Mine"}, {"symbol": "GC=F"}, {"symbol": "BTC-USD"}]);
        assert_eq!(rows(own.clone(), 0), ["###Mine", "GC=F", "BTC-USD"]);
        assert_eq!(rows(own.clone(), 1), ["###Crypto", "BTC-USD", "###Commodities", "GC=F"]);
        assert_eq!(rows(own, 3), ["GC=F", "BTC-USD"]);
        assert_eq!(arrange("nonsense", 0), "[]");
    }

    /// Hits the real services: cargo test --lib widget_sources -- --ignored --nocapture
    #[test]
    #[ignore]
    fn widget_sources() {
        let s = json!(["GC=F", "BTC-USD", BTC_DOM, FED, TOTAL3, "XAUG-USD", "XAUG-EUR", "AAPL", "2222.SR"]).to_string();
        println!("{}", quotes(&s));
        let dir = std::env::temp_dir().join("hchart-logo-test");
        println!("{}", logos(&s, dir.to_str().unwrap()));
        println!("{:?}", std::fs::read_dir(dir).unwrap().map(|f| f.unwrap().file_name()).collect::<Vec<_>>());
    }
}
