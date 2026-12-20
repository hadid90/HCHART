//! Prices for the Android home screen widget. It runs without the app's window, so these are plain
//! calls that take and give JSON text.
use crate::data::{self, bytes, Coin, Quote};
use crate::model::*;
use crate::watch::{badge_of, change, in_points, percent};
use serde_json::{json, Map, Value};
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

fn shown(symbol: &str, q: &Quote) -> Value {
    let points = in_points(symbol);
    let d = change(q);
    let move_ = if points { format!("{d:+.2}") } else { format!("{:+.2}%", percent(q)) };
    let way = if d == 0.0 { 0 } else { d.signum() as i32 };
    json!({ "price": fmt_price(symbol, q.price) + if points { "%" } else { "" }, "change": move_, "way": way })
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
                if let Ok((q, _)) = data::fetch_quote(&agent, &s) {
                    let _ = tx.send((s, q));
                }
            }
        });
    }
    drop(tx);
    let mut got = std::collections::HashMap::new();
    while let Ok((s, q)) = rx.recv_timeout(PATIENCE.saturating_sub(start.elapsed())) {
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
            out.insert(s.clone(), shown(&s, &q));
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
        assert_eq!(shown("BTC-USD", &q(46500.0, 46000.0)), json!({"price": "46,500.00", "change": "+1.09%", "way": 1}));
        assert_eq!(shown(FED, &q(4.14, 4.14)), json!({"price": "4.14%", "change": "+0.00", "way": 0}));
        let d: Value = serde_json::from_str(&describe("[\"GC=F\",\"AAPL\"]")).unwrap();
        assert_eq!((d["GC=F"]["ticker"].as_str(), d["AAPL"]["letter"].as_str()), (Some("GOLD"), Some("A")));
        assert_eq!(describe("not json"), "{}");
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
