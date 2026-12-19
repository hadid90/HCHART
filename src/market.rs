//! The market panels: fear and greed, news, economic events, trending coins, gainers and losers.
use crate::app::App;
use crate::data::{self, get, Coin, Feed, Msg, Res};
use crate::model::*;
use crate::theme::Palette;
use crate::watch::{badge, logo};
use crate::widgets::icon_button;
use eframe::egui::{self, pos2, vec2, Align, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, Ui};
use egui_phosphor::regular as ic;
use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub struct News {
    pub t: i64,
    pub title: String,
    pub url: String,
    pub source: &'static str,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub t: i64,
    pub title: String,
    pub country: String,
    pub high: bool,
    pub forecast: String,
    pub previous: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mover {
    pub symbol: String,
    pub name: String,
    pub price: f64,
    pub change: f64,
    /// CoinMarketCap's number for coins.
    pub coin: Option<u32>,
}

pub enum Part {
    Mood(Res<Vec<(i64, u8)>>),
    News(Res<Vec<News>>),
    Events(Res<Vec<Event>>),
    Trending(Res<Vec<Mover>>),
    Stocks(Res<[Vec<Mover>; 2]>),
}

#[derive(Default)]
pub struct Market {
    /// Newest first, one value per day.
    mood: Vec<(i64, u8)>,
    news: Vec<News>,
    events: Vec<Event>,
    trending: Vec<Mover>,
    stocks: [Vec<Mover>; 2],
    /// When each part was last asked for, and what went wrong.
    asked: [Option<f64>; 5],
    failed: [bool; 5],
}

impl Market {
    pub fn receive(&mut self, p: Part) {
        fn put<T>(to: &mut T, r: Res<T>) -> bool {
            match r {
                Ok(v) => {
                    *to = v;
                    false
                }
                Err(_) => true,
            }
        }
        match p {
            Part::Mood(r) => self.failed[0] = put(&mut self.mood, r),
            Part::News(r) => self.failed[1] = put(&mut self.news, r),
            Part::Events(r) => self.failed[2] = put(&mut self.events, r),
            Part::Trending(r) => self.failed[3] = put(&mut self.trending, r),
            Part::Stocks(r) => self.failed[4] = put(&mut self.stocks, r),
        }
    }

    pub fn poll(&mut self, feed: &Feed, v: &crate::store::MarketView, now: f64) {
        let on = [v.mood, v.news, v.events, v.trending, v.stocks && (v.gainers || v.losers)];
        let every = [1800.0, 180.0, 3600.0, 300.0, 60.0];
        for i in 0..5 {
            let wait = if self.failed[i] { [60.0, 60.0, 400.0, 60.0, 60.0][i] } else { every[i] };
            if on[i] && self.asked[i].is_none_or(|t| now - t >= wait) {
                self.asked[i] = Some(now);
                feed.spawn(move |a, tx| {
                    let part = match i {
                        0 => Part::Mood(mood(a)),
                        1 => Part::News(news(a)),
                        2 => Part::Events(events(a)),
                        3 => Part::Trending(trending(a)),
                        _ => Part::Stocks(stocks(a)),
                    };
                    let _ = tx.send(Msg::Market(part));
                });
            }
        }
    }
}

// ---- sources ----

fn mood(a: &ureq::Agent) -> Res<Vec<(i64, u8)>> {
    let v = get(a, "https://api.alternative.me/fng/?limit=31")?;
    let n = |v: &Value| v.as_str().and_then(|s| s.parse::<i64>().ok());
    let list: Vec<_> = v["data"].as_array().into_iter().flatten().filter_map(|d| Some((n(&d["timestamp"])?, n(&d["value"])?.clamp(0, 100) as u8))).collect();
    if list.is_empty() {
        return Err("No data".into());
    }
    Ok(list)
}

fn news(a: &ureq::Agent) -> Res<Vec<News>> {
    let feeds = [
        ("CNBC", "https://www.cnbc.com/id/20409666/device/rss/rss.html"),
        ("CNBC", "https://www.cnbc.com/id/15839069/device/rss/rss.html"),
        ("CNBC", "https://www.cnbc.com/id/19836768/device/rss/rss.html"),
        ("CNBC", "https://www.cnbc.com/id/10000664/device/rss/rss.html"),
        ("CNBC", "https://www.cnbc.com/id/20910258/device/rss/rss.html"),
        ("Cointelegraph", "https://cointelegraph.com/rss"),
        ("Decrypt", "https://decrypt.co/feed"),
    ];
    // One site that hangs must not hold up the others: after a few seconds, go with what is there.
    let (tx, rx) = std::sync::mpsc::channel();
    for (name, url) in feeds {
        let (a, tx) = (a.clone(), tx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(data::bytes(&a, url).map(|b| rss(&String::from_utf8_lossy(&b), name)).unwrap_or_default());
        });
    }
    drop(tx);
    let start = std::time::Instant::now();
    let mut all: Vec<News> = Vec::new();
    loop {
        let limit = std::time::Duration::from_secs(if all.is_empty() { 25 } else { 5 });
        match rx.recv_timeout(limit.saturating_sub(start.elapsed())) {
            Ok(n) => all.extend(n),
            Err(_) => break,
        }
    }
    all.sort_by_key(|n| -n.t);
    let mut seen = std::collections::HashSet::new();
    // Career and shopping advice does not move markets.
    all.retain(|n| !["/make-it/", "/select/"].iter().any(|x| n.url.contains(x)) && seen.insert(n.title.clone()));
    all.truncate(60);
    if all.is_empty() {
        return Err("No news".into());
    }
    Ok(all)
}

/// Just enough RSS: the title, link and date of every item.
fn rss(text: &str, source: &'static str) -> Vec<News> {
    let field = |item: &str, tag: &str| -> Option<String> {
        let from = item.find(&format!("<{tag}>"))? + tag.len() + 2;
        let s = item[from..].split(&format!("</{tag}>")).next()?.trim();
        let s = s.strip_prefix("<![CDATA[").and_then(|s| s.strip_suffix("]]>")).unwrap_or(s);
        Some(unescape(s.trim()))
    };
    text.split("<item>")
        .skip(1)
        .filter_map(|i| {
            let i = i.split("</item>").next()?;
            let url = field(i, "link")?;
            let t = chrono::DateTime::parse_from_rfc2822(&field(i, "pubDate")?).ok()?.timestamp();
            url.starts_with("https://").then_some(News { t, title: field(i, "title")?, url, source })
        })
        .collect()
}

fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest.char_indices().take(10).find(|c| c.1 == ';').map(|c| c.0);
        let ch = end.and_then(|e| match &rest[1..e] {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            n => n.strip_prefix('#').and_then(|n| n.strip_prefix('x').map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok())).and_then(char::from_u32),
        });
        match (ch, end) {
            (Some(c), Some(e)) => {
                out.push(c);
                rest = &rest[e + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out + rest
}

fn events(a: &ureq::Agent) -> Res<Vec<Event>> {
    // The source only answers a few times per hour, so restarting the app must not ask again.
    let kept = std::env::temp_dir().join("hchart-events.json");
    let age = std::fs::metadata(&kept).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
    let old = || std::fs::read(&kept).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok());
    let fresh = if age.is_some_and(|a| a.as_secs() < 3000) { old() } else { None };
    let v = match fresh {
        Some(v) => v,
        None => match get(a, "https://nfs.faireconomy.media/ff_calendar_thisweek.json") {
            Ok(v) => {
                let _ = std::fs::write(&kept, v.to_string());
                v
            }
            Err(e) => old().filter(|_| age.is_some_and(|a| a.as_secs() < 2 * 86400)).ok_or(e)?,
        },
    };
    let s = |v: &Value| v.as_str().unwrap_or("").to_string();
    let list = v.as_array().ok_or("No calendar")?.iter().filter_map(|e| {
        let high = e["impact"] == "High";
        (high || e["impact"] == "Medium").then_some(())?;
        let t = chrono::DateTime::parse_from_rfc3339(e["date"].as_str()?).ok()?.timestamp();
        Some(Event { t, title: s(&e["title"]), country: s(&e["country"]), high, forecast: s(&e["forecast"]), previous: s(&e["previous"]) })
    });
    Ok(list.collect())
}

fn trending(a: &ureq::Agent) -> Res<Vec<Mover>> {
    let v = get(a, "https://api.coingecko.com/api/v3/search/trending")?;
    let list: Vec<Mover> = v["coins"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| {
            let i = &c["item"];
            Some(Mover {
                symbol: i["symbol"].as_str()?.to_uppercase(),
                name: i["name"].as_str()?.into(),
                price: i["data"]["price"].as_f64()?,
                change: i["data"]["price_change_percentage_24h"]["usd"].as_f64()?,
                coin: None,
            })
        })
        .collect();
    if list.is_empty() {
        return Err("No data".into());
    }
    Ok(list)
}

fn stocks(a: &ureq::Agent) -> Res<[Vec<Mover>; 2]> {
    let one = |kind: &str| -> Res<Vec<Mover>> {
        let v = get(a, &format!("https://query1.finance.yahoo.com/v1/finance/screener/predefined/saved?scrIds={kind}&count=15"))?;
        let q = v["finance"]["result"][0]["quotes"].as_array().ok_or("No data")?;
        let mover = |q: &Value| {
            Some(Mover {
                symbol: q["symbol"].as_str()?.into(),
                name: q["shortName"].as_str().or(q["longName"].as_str())?.into(),
                price: q["regularMarketPrice"].as_f64()?,
                change: q["regularMarketChangePercent"].as_f64()?,
                coin: None,
            })
        };
        Ok(q.iter().filter_map(mover).collect())
    };
    Ok([one("day_gainers")?, one("day_losers")?])
}

/// The biggest moves among well-known coins; tiny ones jump by thousands of percent on no trading.
fn movers(coins: &[Coin], up: bool) -> Vec<Mover> {
    let mut c: Vec<&Coin> = coins.iter().filter(|c| !c.stable && c.volume > 1e6 && (c.change > 0.0) == up).collect();
    c.sort_by(|a, b| b.change.abs().total_cmp(&a.change.abs()));
    c.iter().take(15).map(|c| Mover { symbol: c.symbol.clone(), name: c.name.clone(), price: c.price, change: c.change, coin: Some(c.id) }).collect()
}

// ---- panels ----

fn mood_name(v: u8) -> &'static str {
    match v {
        0..=24 => "Extreme fear",
        25..=45 => "Fear",
        46..=54 => "Neutral",
        55..=75 => "Greed",
        _ => "Extreme greed",
    }
}

fn mood_color(v: f32) -> Color32 {
    let stops = [[226.0, 68.0, 62.0], [238.0, 150.0, 58.0], [226.0, 200.0, 74.0], [132.0, 196.0, 92.0], [38.0, 166.0, 122.0]];
    let x = (v / 25.0).clamp(0.0, 3.999);
    let (a, b, k) = (stops[x as usize], stops[x as usize + 1], x.fract());
    let c = |i: usize| (a[i] + (b[i] - a[i]) * k) as u8;
    Color32::from_rgb(c(0), c(1), c(2))
}

fn gauge(p: &egui::Painter, r: Rect, value: u8, pal: &Palette) {
    let radius = (r.width() / 2.0 - 8.0).min(r.height() - 30.0);
    let c = pos2(r.center().x, r.top() + radius + 8.0);
    let at = |v: f32, k: f32| -> Pos2 {
        let a = std::f32::consts::PI * (1.0 - v / 100.0);
        c + vec2(a.cos(), -a.sin()) * radius * k
    };
    for i in 0..50 {
        let (a, b) = (i as f32 * 2.0, i as f32 * 2.0 + 2.3);
        p.line_segment([at(a, 0.94), at(b.min(100.0), 0.94)], Stroke::new(radius * 0.13, mood_color(a)));
    }
    p.line_segment([c, at(value as f32, 0.78)], Stroke::new(2.5_f32, pal.text));
    p.circle_filled(c, 4.5, pal.text);
    p.text(pos2(c.x, c.y + 13.0), Align2::CENTER_CENTER, format!("{value}  {}", mood_name(value)), FontId::proportional(14.0), mood_color(value as f32));
}

fn ago(t: i64) -> String {
    let m = (data::now() - t).max(0) / 60;
    match m {
        0..=59 => format!("{m}m"),
        60..=1439 => format!("{}h", m / 60),
        _ => format!("{}d", m / 1440),
    }
}

fn clip(ui: &Ui, text: &str, size: f32, width: f32, rows: usize, color: Color32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple(text.into(), FontId::proportional(size), color, width);
    job.wrap.max_rows = rows;
    job.wrap.break_anywhere = false;
    ui.fonts_mut(|f| f.layout_job(job))
}

/// A row that can be clicked, with its background when the mouse is over it.
fn row(ui: &mut Ui, h: f32, pal: &Palette) -> (Rect, egui::Response) {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(r, 4.0, pal.raised);
    }
    (r, resp)
}

#[derive(Clone, Copy, PartialEq)]
enum Card {
    Mood,
    News,
    Events,
    Trending,
    Gainers,
    Losers,
}

impl App {
    fn cards(&self) -> Vec<(Card, f32)> {
        let v = &self.store.settings.market;
        // News and events hold sentences, so they get more room.
        let all = [(Card::Mood, 0.85, v.mood), (Card::News, 1.6, v.news), (Card::Events, 1.25, v.events), (Card::Trending, 1.0, v.trending), (Card::Gainers, 1.0, v.gainers), (Card::Losers, 1.0, v.losers)];
        all.iter().filter(|c| c.2).map(|c| (c.0, c.1)).collect()
    }

    /// The panels side by side, below the charts.
    pub fn market_row(&mut self, ui: &mut Ui) {
        let cards = self.cards();
        let parts: f32 = cards.iter().map(|c| c.1).sum();
        let full = ui.available_rect_before_wrap();
        let unit = ((full.width() - 8.0 * cards.len() as f32) / parts).max(165.0);
        egui::ScrollArea::horizontal().auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.horizontal_top(|ui| {
                for (c, w) in cards {
                    ui.allocate_ui_with_layout(vec2(unit * w, full.height()), egui::Layout::top_down(Align::Min), |ui| {
                        ui.set_min_size(vec2(unit * w, full.height()));
                        self.card(ui, c, false);
                    });
                }
            });
        });
    }

    /// The panels below each other, for a phone.
    pub fn market_page(&mut self, ui: &mut Ui) {
        self.market_menu(ui);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for (c, _) in self.cards() {
                self.card(ui, c, true);
                ui.add_space(10.0);
            }
        });
    }

    /// Which panels are shown.
    pub fn market_menu(&mut self, ui: &mut Ui) {
        let v = &mut self.store.settings.market;
        ui.horizontal_wrapped(|ui| {
            for (on, name) in [(&mut v.mood, "Fear & greed"), (&mut v.news, "News"), (&mut v.events, "Economic events"), (&mut v.trending, "Trending"), (&mut v.gainers, "Gainers"), (&mut v.losers, "Losers")] {
                ui.checkbox(on, name);
            }
        });
    }

    fn card(&mut self, ui: &mut Ui, c: Card, page: bool) {
        let pal = self.pal;
        let title = match c {
            Card::Mood => "Crypto fear & greed",
            Card::News => "News",
            Card::Events => "Economic events this week",
            Card::Trending => "Trending coins",
            Card::Gainers => "Gainers 24h",
            Card::Losers => "Losers 24h",
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new(title).strong().size(12.5));
            if matches!(c, Card::Gainers | Card::Losers) {
                let v = &mut self.store.settings.market;
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().button_padding.x = 5.0;
                    for (on, n) in [(true, "Stocks"), (false, "Coins")] {
                        if ui.add(egui::Button::selectable(v.stocks == on, RichText::new(n).size(11.5))).clicked() {
                            v.stocks = on;
                        }
                    }
                });
            }
        });
        let part = match c {
            Card::Mood => 0,
            Card::News => 1,
            Card::Events => 2,
            Card::Trending => 3,
            _ => 4,
        };
        let coins_only = matches!(c, Card::Gainers | Card::Losers) && !self.store.settings.market.stocks;
        let failed = if coins_only { self.coins_failed } else { self.market.failed[part] };
        let body = |ui: &mut Ui, app: &mut App| {
            ui.spacing_mut().item_spacing.y = 1.0;
            let empty = match c {
                Card::Mood => app.market.mood.is_empty(),
                Card::News => app.market.news.is_empty(),
                Card::Events => app.market.events.is_empty(),
                Card::Trending => app.market.trending.is_empty(),
                _ if coins_only => app.coins.is_empty(),
                _ => app.market.stocks.iter().all(Vec::is_empty),
            };
            if empty {
                ui.label(RichText::new(if failed { "Not available right now. Trying again soon." } else { "Loading..." }).small().color(pal.muted));
                return;
            }
            match c {
                Card::Mood => app.mood_card(ui, page),
                Card::News => app.news_card(ui),
                Card::Events => app.events_card(ui),
                Card::Trending => {
                    let mut l = app.market.trending.clone();
                    for m in &mut l {
                        m.coin = app.coins.iter().find(|c| c.symbol == m.symbol && (c.price / m.price - 1.0).abs() < 0.1).map(|c| c.id);
                    }
                    app.movers_card(ui, l, true);
                }
                Card::Gainers | Card::Losers => {
                    let up = c == Card::Gainers;
                    let l = if coins_only { movers(&app.coins, up) } else { app.market.stocks[!up as usize].clone() };
                    app.movers_card(ui, l, coins_only);
                }
            }
        };
        if page {
            body(ui, self);
        } else {
            egui::ScrollArea::vertical().id_salt(("card", part, title)).auto_shrink([false, false]).show(ui, |ui| body(ui, self));
        }
    }

    fn mood_card(&mut self, ui: &mut Ui, page: bool) {
        let pal = self.pal;
        let m = self.market.mood.clone();
        let w = ui.available_width();
        let h = if page { 150.0 } else { (ui.available_height() - 42.0).clamp(76.0, 170.0) };
        let (r, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
        gauge(ui.painter(), r, m[0].1, &pal);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (i, n) in [(1, "Yesterday"), (7, "Week"), (30, "Month")] {
                if let Some(x) = m.get(i) {
                    ui.label(RichText::new(n).size(11.0).color(pal.muted));
                    ui.label(RichText::new(x.1.to_string()).size(11.0).strong().color(mood_color(x.1 as f32)));
                }
            }
        });
        if let Some(q) = self.quotes.get("^VIX") {
            let text = format!("Stocks: VIX {:.2}  {:+.1}%", q.price, (q.price / q.prev - 1.0) * 100.0);
            if ui.add(egui::Button::new(RichText::new(text).size(11.0)).frame(false)).on_hover_text("The fear index of the US stock market. Above 30 means fear, below 15 calm. Click for the chart.").clicked() {
                self.open_chart(SymbolRef::new("^VIX", "Volatility Index (VIX)"));
            }
        }
    }

    fn news_card(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        for n in &self.market.news {
            let g = clip(ui, &n.title, 12.5, ui.available_width() - 12.0, 2, pal.text);
            let (r, resp) = row(ui, g.size().y + 22.0, &pal);
            let h = g.size().y;
            ui.painter().galley(r.min + vec2(6.0, 3.0), g, pal.text);
            ui.painter().text(pos2(r.left() + 6.0, r.top() + h + 11.0), Align2::LEFT_CENTER, format!("{}  ·  {}", n.source, ago(n.t)), FontId::proportional(10.5), pal.muted);
            if resp.on_hover_text("Open in your browser").clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(&n.url));
            }
        }
    }

    fn events_card(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        let now = data::now();
        let mut day = String::new();
        // Start with what is still to come; what has passed follows below.
        let (ahead, past): (Vec<&Event>, Vec<&Event>) = self.market.events.iter().partition(|e| e.t > now - 3600);
        if ahead.is_empty() {
            ui.label(RichText::new("Nothing more this week").size(11.5).color(pal.muted));
        }
        for e in ahead.iter().copied().chain(past.into_iter().rev()) {
            let Some(d) = chrono::DateTime::from_timestamp(e.t, 0).map(|d| d.with_timezone(&chrono::Local)) else { continue };
            let today = d.format("%a %-d %b").to_string();
            if today != day {
                ui.label(RichText::new(&today).size(11.0).strong().color(pal.muted));
                day = today;
            }
            let dim = if e.t > now - 3600 { 1.0 } else { 0.6 };
            let g = clip(ui, &format!("{} {}", e.country, e.title), 12.0, ui.available_width() - 60.0, 1, pal.text.gamma_multiply(dim));
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
            let dot = if e.high { Color32::from_rgb(226, 68, 62) } else { Color32::from_rgb(238, 150, 58) };
            ui.painter().circle_filled(pos2(r.left() + 6.0, r.top() + 10.0), 3.5, dot.gamma_multiply(dim));
            ui.painter().text(pos2(r.left() + 15.0, r.top() + 10.0), Align2::LEFT_CENTER, d.format("%H:%M").to_string(), FontId::proportional(11.0), pal.muted);
            ui.painter().galley(pos2(r.left() + 52.0, r.top() + 2.0), g, pal.text);
            let or = |s: &str| if s.is_empty() { "–".to_string() } else { s.to_string() };
            ui.painter().text(pos2(r.left() + 52.0, r.top() + 25.0), Align2::LEFT_CENTER, format!("Forecast {}   Previous {}", or(&e.forecast), or(&e.previous)), FontId::proportional(10.5), pal.muted);
            resp.on_hover_text(format!("{}: {} impact", e.title, if e.high { "high" } else { "medium" }));
        }
    }

    fn movers_card(&mut self, ui: &mut Ui, list: Vec<Mover>, coins: bool) {
        let pal = self.pal;
        let mut open = None;
        for m in &list {
            let (r, resp) = row(ui, 30.0, &pal);
            let b = Rect::from_center_size(pos2(r.left() + 14.0, r.center().y), vec2(18.0, 18.0));
            match m.coin.and_then(|id| self.logo(ui.ctx(), id)) {
                Some(t) => logo(ui, b, &t),
                None => badge(ui.painter(), b, &m.symbol),
            }
            let p = ui.painter().with_clip_rect(r);
            let left = ui.painter().with_clip_rect(Rect::from_min_max(r.min, pos2(r.right() - 74.0, r.bottom())));
            left.text(pos2(r.left() + 28.0, r.top() + 9.0), Align2::LEFT_CENTER, &m.symbol, FontId::proportional(12.5), pal.text);
            left.text(pos2(r.left() + 28.0, r.top() + 22.0), Align2::LEFT_CENTER, &m.name, FontId::proportional(10.5), pal.muted);
            p.text(pos2(r.right() - 6.0, r.top() + 9.0), Align2::RIGHT_CENTER, fmt_price(&m.symbol, m.price), FontId::proportional(12.0), pal.text);
            p.text(pos2(r.right() - 6.0, r.top() + 22.0), Align2::RIGHT_CENTER, format!("{:+.2}%", m.change), FontId::proportional(11.0), self.change_color(m.change));
            if resp.on_hover_text("Open the chart").clicked() {
                open = Some(m.clone());
            }
        }
        let Some(m) = open else { return };
        if coins {
            self.feed.find_coin(&m.symbol, &m.name, m.coin, m.price);
        } else {
            self.open_chart(SymbolRef::new(&m.symbol, &m.name));
        }
    }

    /// The header above the panels.
    pub fn market_bar(&mut self, ui: &mut Ui) {
        let mut hide = false;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Market").strong());
            let menu = egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
            egui::containers::menu::MenuButton::new(format!("Panels {}", ic::CARET_DOWN)).config(menu).ui(ui, |ui| {
                ui.set_max_width(150.0);
                self.market_menu(ui);
            });
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                hide = icon_button(ui, ic::X, 14.0, "Hide the market panels", false).clicked();
            });
        });
        if hide {
            self.store.settings.market.show = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_rss() {
        let x = "<rss><item><title>A &amp; B&#39;s &#x2018;x&#x2019; R&D</title><link><![CDATA[https://a.b/c?d=1&e=2]]></link><pubDate>Sat, 19 Dec 2026 15:01:03 +0000</pubDate></item>\
                 <item><title>bad</title><link>javascript:x</link><pubDate>Sat, 19 Dec 2026 15:01:03 GMT</pubDate></item><item><title>no date</title></item></rss>";
        let n = rss(x, "T");
        assert_eq!(n.len(), 1);
        assert_eq!((n[0].title.as_str(), n[0].url.as_str(), n[0].t), ("A & B's \u{2018}x\u{2019} R&D", "https://a.b/c?d=1&e=2", 1797692463));
        assert_eq!(unescape("a & b &unknown; ü&"), "a & b &unknown; ü&");
    }

    #[test]
    fn movers_skip_stable_and_tiny_coins() {
        let c = |symbol: &str, change, volume, stable| Coin { symbol: symbol.into(), change, volume, stable, ..Default::default() };
        let l = [c("A", 5.0, 1e7, false), c("B", 9000.0, 10.0, false), c("C", 7.0, 1e7, false), c("U", 8.0, 1e9, true), c("D", -3.0, 1e7, false)];
        assert_eq!(movers(&l, true).iter().map(|m| m.symbol.as_str()).collect::<Vec<_>>(), ["C", "A"]);
        assert_eq!(movers(&l, false)[0].symbol, "D");
    }

    /// Hits the real services: cargo test --lib market_sources -- --ignored --nocapture
    #[test]
    #[ignore]
    fn market_sources() {
        let (f, _rx) = Feed::new(Default::default());
        let a = f.agent();
        std::thread::scope(|s| {
            s.spawn(|| println!("{:?}", &mood(a).unwrap()[..3]));
            s.spawn(|| println!("{:#?}", &news(a).unwrap()[..6]));
            s.spawn(|| println!("{:?}", events(a).unwrap().last()));
            s.spawn(|| println!("{:?}", &trending(a).unwrap()[..2]));
            s.spawn(|| println!("{:?}", stocks(a).unwrap().map(|l| l[0].clone())));
        });
    }
}
