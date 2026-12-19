//! When markets trade: whether one is open now, and when it opens or closes next.
use crate::data::{Info, Quote};
use crate::model::{always_open, gram_of, FED};
use chrono::{DateTime, Datelike, Local, NaiveDate};

const DAY: i64 = 86400;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Open,
    /// Trading before or after the main hours.
    Extended,
    Closed,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Status {
    pub state: State,
    pub text: String,
    /// When this changes next, if known.
    pub next: Option<i64>,
}

/// Unix time of 00:00 UTC on the nth (1-based, 0 = last) Sunday of a month.
pub fn sunday(year: i32, month: u32, nth: u32) -> i64 {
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

fn year(t: i64) -> i32 {
    DateTime::from_timestamp(t, 0).map_or(2000, |d| d.year())
}

pub fn us_summer(t: i64) -> bool {
    let y = year(t);
    t >= sunday(y, 3, 2) + 7 * 3600 && t < sunday(y, 11, 1) + 6 * 3600
}

pub fn eu_summer(t: i64) -> bool {
    let y = year(t);
    t >= sunday(y, 3, 0) + 3600 && t < sunday(y, 10, 0) + 3600
}

pub fn new_york(t: i64) -> i64 {
    if us_summer(t) { -4 * 3600 } else { -5 * 3600 }
}

/// Offset of an exchange from UTC at `t`, given the one it has now.
fn offset(zone: &str, now: i64, off: i64, t: i64) -> i64 {
    let shift = |f: fn(i64) -> bool| off + 3600 * (i64::from(f(t)) - i64::from(f(now)));
    match zone {
        "America/New_York" | "America/Chicago" | "America/Toronto" => shift(us_summer),
        "Europe/Istanbul" | "Europe/Moscow" => off,
        z if z.starts_with("Europe/") => shift(eu_summer),
        _ => off,
    }
}

/// 0 = Sunday.
fn weekday(local: i64) -> i64 {
    (local.div_euclid(DAY) + 4).rem_euclid(7)
}

fn trades_on(symbol: &str, day: i64) -> bool {
    // Saudi Arabia, Kuwait, Qatar and Egypt trade from Sunday to Thursday.
    let sunday_first = [".SR", ".KW", ".QA", ".CA"].iter().any(|x| symbol.ends_with(x));
    if sunday_first { day <= 4 } else { (1..=5).contains(&day) }
}

/// (open, next change) of markets that run around the clock during the week, in New York time.
fn round_the_clock(futures: bool, now: i64) -> (bool, i64) {
    let open_at = |t: i64| {
        let l = t + new_york(t);
        let h = l.rem_euclid(DAY) / 3600;
        match weekday(l) {
            6 => false,
            0 => h >= if futures { 18 } else { 17 },
            5 => h < 17,
            _ => !(futures && h == 17),
        }
    };
    let open = open_at(now);
    let mut t = now.div_euclid(3600) * 3600;
    while open_at(t) == open {
        t += 3600;
    }
    (open, t)
}

fn clock(t: i64, now: i64) -> String {
    let (Some(d), Some(n)) = (DateTime::from_timestamp(t, 0), DateTime::from_timestamp(now, 0)) else { return String::new() };
    let (d, n) = (d.with_timezone(&Local), n.with_timezone(&Local));
    let days = (d.date_naive() - n.date_naive()).num_days();
    match days {
        0 => d.format("%H:%M").to_string(),
        1 => d.format("tomorrow %H:%M").to_string(),
        2..=6 => d.format("%a %H:%M").to_string(),
        _ => d.format("%-d %b %H:%M").to_string(),
    }
}

/// None when the symbol has no market, such as the Fed rate, or nothing is known yet.
pub fn status(symbol: &str, info: Option<&Info>, quote: Option<&Quote>, now: i64) -> Option<Status> {
    if symbol == FED {
        return None;
    }
    if always_open(symbol) {
        return Some(Status { state: State::Open, text: "Open 24/7".into(), next: None });
    }
    let make = |state, next: Option<i64>| {
        let when = next.map(|t| clock(t, now));
        let text = match (state, when) {
            (State::Open, Some(w)) => format!("Market open, closes {w}"),
            (State::Open, None) => "Market open".into(),
            (State::Extended, Some(w)) => format!("Outside main hours, opens {w}"),
            (State::Extended, None) => "Outside main hours".into(),
            (State::Closed, Some(w)) => format!("Market closed, opens {w}"),
            (State::Closed, None) => "Market closed".into(),
        };
        Some(Status { state, text, next })
    };
    let futures = symbol.ends_with("=F") || gram_of(symbol).is_some() || symbol == "DX-Y.NYB";
    if futures || symbol.ends_with("=X") {
        let (open, next) = round_the_clock(futures, now);
        // No price for hours although it should be open: a holiday.
        let quiet = quote.is_some_and(|q| q.t > 0 && now - q.t > 3 * 3600) && round_the_clock(futures, now - 2 * 3600).0;
        return if open && quiet { make(State::Closed, None) } else { make(if open { State::Open } else { State::Closed }, Some(next)) };
    }
    let i = info?;
    let within = |p: (i64, i64)| p.0 <= now && now < p.1;
    if i.regular.1 <= i.regular.0 {
        return None;
    }
    if within(i.regular) {
        return make(State::Open, Some(i.regular.1));
    }
    // The coming opening, from the usual hours. Holidays further ahead are not known.
    let tod = |t: i64| (t + i.offset).rem_euclid(DAY);
    let (from, to) = (tod(i.regular.0), tod(i.regular.0) + i.regular.1 - i.regular.0);
    let today = (now + i.offset).div_euclid(DAY);
    let mut next = None;
    for d in today..today + 9 {
        let start = d * DAY + from;
        let t = start - offset(&i.zone, now, i.offset, start - i.offset);
        if !trades_on(symbol, weekday(d * DAY)) {
            continue;
        }
        if t > now {
            next = Some(t);
            break;
        }
        // The source may still describe the last trading day although prices already move.
        if now < t + to - from && quote.is_some_and(|q| q.t >= t) {
            return make(State::Open, Some(t + to - from));
        }
    }
    make(if i.extended && (within(i.pre) || within(i.post)) { State::Extended } else { State::Closed }, next)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Saturday 19 December 2026, 00:00 UTC
    const SAT: i64 = 1_797_638_400;

    #[test]
    fn tadawul_rests_on_friday_and_saturday() {
        let thu = SAT - 2 * DAY;
        let i = Info { zone: "Asia/Riyadh".into(), offset: 3 * 3600, regular: (thu + 7 * 3600, thu + 12 * 3600), ..Default::default() };
        let s = |t| status("2222.SR", Some(&i), None, t).unwrap();
        assert_eq!(s(thu + 8 * 3600).state, State::Open);
        for t in [thu + 13 * 3600, SAT - DAY + 8 * 3600, SAT + 8 * 3600] {
            assert_eq!((s(t).state, s(t).next), (State::Closed, Some(SAT + DAY + 7 * 3600)), "{t}");
        }
        // Sunday morning with the old hours still in hand, once a price has come in.
        let q = Quote { t: SAT + DAY + 7 * 3600 + 60, ..Default::default() };
        assert_eq!(status("2222.SR", Some(&i), Some(&q), SAT + DAY + 8 * 3600).unwrap().state, State::Open);
    }

    #[test]
    fn new_york_stocks() {
        let fri = SAT - DAY;
        let i = Info { zone: "America/New_York".into(), offset: -5 * 3600, extended: true, pre: (fri + 9 * 3600, fri + 14 * 3600 + 1800), regular: (fri + 14 * 3600 + 1800, fri + 21 * 3600), post: (fri + 21 * 3600, fri + 25 * 3600), ..Default::default() };
        let s = |t| status("AAPL", Some(&i), None, t).unwrap();
        assert_eq!(s(fri + 10 * 3600).state, State::Extended);
        assert_eq!(s(fri + 15 * 3600).state, State::Open);
        assert_eq!(s(fri + 22 * 3600).state, State::Extended);
        assert_eq!((s(SAT + 3600 * 9).state, s(SAT + 3600 * 9).next), (State::Closed, Some(SAT + 2 * DAY + 14 * 3600 + 1800)));
    }

    #[test]
    fn opening_time_follows_daylight_saving() {
        // Friday 6 March 2026; New York moves its clocks on the 8th.
        let fri = 1_772_755_200;
        let i = Info { zone: "America/New_York".into(), offset: -5 * 3600, regular: (fri + 14 * 3600 + 1800, fri + 21 * 3600), ..Default::default() };
        assert_eq!(status("AAPL", Some(&i), None, fri + 22 * 3600).unwrap().next, Some(fri + 3 * DAY + 13 * 3600 + 1800));
    }

    #[test]
    fn futures_and_currencies_close_for_the_weekend() {
        let s = |sym: &str, t| status(sym, None, None, t).unwrap();
        assert_eq!((s("GC=F", SAT).state, s("GC=F", SAT).next), (State::Closed, Some(SAT + DAY + 23 * 3600)));
        assert_eq!(s("EURUSD=X", SAT).next, Some(SAT + DAY + 22 * 3600));
        let wed = SAT - 3 * DAY;
        assert_eq!((s("GC=F", wed + 22 * 3600).state, s("GC=F", wed + 12 * 3600).state), (State::Closed, State::Open));
        assert_eq!(s("EURUSD=X", wed + 22 * 3600).state, State::Open);
        assert_eq!(s("BTC-USD", SAT).text, "Open 24/7");
        // A weekday without any price for hours is a holiday.
        let q = Quote { t: wed - DAY, ..Default::default() };
        assert_eq!(status("GC=F", None, Some(&q), wed + 12 * 3600).unwrap().state, State::Closed);
        assert!(status(FED, None, None, SAT).is_none());
    }
}
