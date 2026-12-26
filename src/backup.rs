//! Reads a settings file of any version, older or newer.
//!
//! Old files: settings that did not exist yet get their standard value. `tests/backups` holds a full
//! file from every release, and the tests below check that each one still loads with nothing lost.
//! New files: what this version does not know (a newer drawing tool, say) is left out and counted,
//! and everything else loads.
//!
//! Rules for adding features, which the tests enforce:
//! - A new field needs a standard value (`serde(default)`), and no field or name in an enum goes away.
//! - Indicator settings are saved by position, so new ones go at the end of their list.
//! - If the meaning of something saved has to change, raise `VERSION` and convert in `Store::repair`.
//! - After raising the app version, run `cargo test -- --ignored make_backup`.
use crate::chart::{ChartState, Compare};
use crate::drawings::{Drawing, Look, Tool};
use crate::indicators::{Indicator, Kind};
use crate::model::SymbolRef;
use crate::store::{Layout, Saved, Settings, Store, Watchlist, Workspace};
use serde::{de::DeserializeOwned, Serialize};
use serde_json::Value;

pub struct Read {
    pub store: Store,
    /// How many things this version could not use.
    pub lost: usize,
    /// The app version that wrote the file. Empty before 0.3.1.
    pub from: String,
}

pub fn read(text: &str) -> Result<Read, String> {
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
    if v.get("settings").is_none() && v.get("lists").is_none() {
        return Err("this is not an HChart settings file".into());
    }
    let mut lost = 0;
    let mut store = get::<Store>(&v).unwrap_or_else(|| piece_by_piece(&v, &mut lost));
    let from = std::mem::take(&mut store.app);
    store.repair();
    Ok(Read { store, lost, from })
}

fn get<T: DeserializeOwned>(v: &Value) -> Option<T> {
    T::deserialize(v).ok()
}

/// The field if it is there and readable. Counts it as lost if it is there but not readable.
fn field<T: DeserializeOwned>(v: &Value, key: &str, lost: &mut usize) -> Option<T> {
    let x = v.get(key).filter(|x| !x.is_null())?;
    let t = get(x);
    *lost += usize::from(t.is_none());
    t
}

/// All readable items of a list.
fn items<T>(v: Option<&Value>, lost: &mut usize, mut one: impl FnMut(&Value, &mut usize) -> Option<T>) -> Vec<T> {
    let mut out = vec![];
    for x in v.and_then(Value::as_array).into_iter().flatten() {
        match one(x, lost) {
            Some(t) => out.push(t),
            None => *lost += 1,
        }
    }
    out
}

/// `base` with every readable value of `v` laid over it.
fn over<T: DeserializeOwned + Serialize>(base: T, v: &Value, lost: &mut usize) -> T {
    let Ok(mut root) = serde_json::to_value(&base) else { return base };
    lay::<T>(&mut root, &mut vec![], v, lost);
    get(&root).unwrap_or(base)
}

fn lay<T: DeserializeOwned>(root: &mut Value, path: &mut Vec<String>, new: &Value, lost: &mut usize) {
    let Some(at) = path.iter().try_fold(&mut *root, |v, k| v.get_mut(k)) else { return };
    let old = std::mem::replace(at, new.clone());
    if get::<T>(root).is_some() {
        return;
    }
    let deeper = old.is_object() && new.is_object();
    if let Some(at) = path.iter().try_fold(&mut *root, |v, k| v.get_mut(k)) {
        *at = old;
    }
    match new.as_object() {
        Some(all) if deeper => {
            for (k, x) in all {
                path.push(k.clone());
                lay::<T>(root, path, x, lost);
                path.pop();
            }
        }
        _ => *lost += 1,
    }
}

fn piece_by_piece(v: &Value, lost: &mut usize) -> Store {
    let d = Store::default();
    Store {
        version: field(v, "version", lost).unwrap_or(0),
        app: field(v, "app", lost).unwrap_or_default(),
        settings: v.get("settings").map_or_else(Settings::default, |s| over(Settings::default(), s, lost)),
        lists: items(v.get("lists"), lost, watchlist),
        list: field(v, "list", lost).unwrap_or(0),
        work: v.get("work").and_then(|w| workspace(w, lost)).unwrap_or(d.work),
        saved: items(v.get("saved"), lost, |s, lost| {
            let work = workspace(s.get("work")?, lost)?;
            Some(Saved { name: field(s, "name", lost).unwrap_or_else(|| "Chart".into()), when: field(s, "when", lost).unwrap_or(0), work })
        }),
        open: field(v, "open", lost),
        flags: field(v, "flags", lost).unwrap_or_default(),
    }
}

fn watchlist(v: &Value, lost: &mut usize) -> Option<Watchlist> {
    v.as_object()?;
    Some(Watchlist {
        name: field(v, "name", lost).unwrap_or_else(|| "Watchlist".into()),
        items: items(v.get("items"), lost, |x, _| get::<SymbolRef>(x)),
        closed: items(v.get("closed"), lost, |x, _| get(x)),
    })
}

fn workspace(v: &Value, lost: &mut usize) -> Option<Workspace> {
    let charts = items(Some(v.get("charts")?), lost, chart);
    // A layout from the future: the smallest one that shows every chart.
    let layout = field(v, "layout", lost).unwrap_or_else(|| Layout::ALL.iter().map(|l| l.0).find(|l| l.count() >= charts.len()).unwrap_or(Layout::Sixteen));
    Some(Workspace { layout, charts, active: field(v, "active", lost).unwrap_or(0) })
}

fn chart(v: &Value, lost: &mut usize) -> Option<ChartState> {
    let mut rest = v.as_object()?.clone();
    let indicators = items(rest.remove("indicators").as_ref(), lost, |x, lost| {
        let kind: Kind = get(x.get("kind")?)?;
        Some(over(Indicator::new(kind, 0), x, lost))
    });
    let compare = items(rest.remove("compare").as_ref(), lost, |x, _| get::<Compare>(x));
    let mut drawings = std::collections::BTreeMap::new();
    if let Some(Value::Object(all)) = rest.remove("drawings") {
        for (symbol, list) in &all {
            let list = items(Some(list), lost, |x, lost| {
                let tool: Tool = get(x.get("tool")?)?;
                let pts: Vec<(f64, f64)> = get(x.get("pts")?)?;
                let first = *pts.first()?;
                Some(over(Drawing { pts, ..Drawing::new(tool, Look::default(), first) }, x, lost))
            });
            drawings.insert(symbol.clone(), list);
        }
    }
    let mut c = over(ChartState::default(), &Value::Object(rest), lost);
    (c.indicators, c.compare, c.drawings) = (indicators, compare, drawings);
    Some(c)
}

/// Whether version `a` ("0.3.1") is newer than `b`.
pub fn newer(a: &str, b: &str) -> bool {
    let n = |s: &str| s.split('.').map(|x| x.parse().unwrap_or(0)).collect::<Vec<u32>>();
    n(a) > n(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chart::ChartStyle;
    use crate::drawings::Note;
    use crate::model::Tf;
    use crate::store::{Col, Group};
    use serde_json::json;
    use std::path::PathBuf;

    const NOW: &str = env!("CARGO_PKG_VERSION");

    fn folder() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/backups")
    }

    /// Every file of one sort, such as "0.2.0.json" for `end` ".json".
    fn files(end: &str) -> Vec<(String, Value)> {
        let mut all: Vec<_> = std::fs::read_dir(folder())
            .unwrap()
            .filter_map(|f| Some(f.ok()?.file_name().to_str()?.to_string()))
            .filter(|f| f.strip_suffix(end).is_some_and(|v| v.chars().all(|c| c.is_ascii_digit() || c == '.')))
            .collect();
        all.sort();
        all.into_iter().map(|f| (f.clone(), serde_json::from_str(&std::fs::read_to_string(folder().join(f)).unwrap()).unwrap())).collect()
    }

    /// Where `new` lacks something that `old` has. Lists may have become longer.
    fn missing(old: &Value, new: &Value, at: String, out: &mut Vec<String>) {
        match (old, new) {
            (Value::Object(a), Value::Object(_)) => a.iter().for_each(|(k, x)| missing(x, new.get(k).unwrap_or(&Value::Null), format!("{at}/{k}"), out)),
            (Value::Array(a), Value::Array(b)) => a.iter().enumerate().for_each(|(i, x)| missing(x, b.get(i).unwrap_or(&Value::Null), format!("{at}/{i}"), out)),
            (Value::Number(a), Value::Number(b)) if (a.as_f64().unwrap() - b.as_f64().unwrap()).abs() < 1e-6 => {}
            _ if old == new => {}
            _ => out.push(format!("{at}: {old} became {new}")),
        }
    }

    #[test]
    fn every_released_version_still_loads_completely() {
        let all = files(".json");
        assert!(all.len() >= 4, "run cargo test -- --ignored make_backup");
        for (name, old) in all {
            let r = read(&old.to_string()).unwrap();
            assert_eq!(r.lost, 0, "{name}");
            let mut out = vec![];
            for k in ["settings", "lists", "list", "work", "saved", "open"] {
                missing(&old[k], &serde_json::to_value(&r.store).unwrap()[k], k.into(), &mut out);
            }
            assert!(out.is_empty(), "{name} lost something: {out:#?}");
            // The slow way round must agree.
            let mut lost = 0;
            let mut slow = piece_by_piece(&old, &mut lost);
            slow.repair();
            assert_eq!((lost, &slow), (0, &r.store), "{name}");
        }
    }

    #[test]
    fn this_version_has_its_files() {
        assert!(folder().join(format!("{NOW}.json")).exists() && folder().join(format!("{NOW}-names.json")).exists(), "run cargo test -- --ignored make_backup");
    }

    /// Numbers, switches, choices and colours are saved by position, so new ones only go at the end.
    #[test]
    fn indicator_settings_keep_their_places() {
        let now = names();
        for (file, old) in files("-names.json") {
            for o in old.as_array().unwrap() {
                let n = now.as_array().unwrap().iter().find(|n| n[0] == o[0]).unwrap_or_else(|| panic!("{file}: {} is gone", o[0]));
                let mut out = vec![];
                missing(o, n, o[0].to_string(), &mut out);
                assert!(out.is_empty(), "{file}: {out:#?}");
            }
        }
    }

    #[test]
    fn unknown_things_from_a_newer_version_are_left_out() {
        let mut s = full();
        s.repair();
        let mut v = serde_json::to_value(&s).unwrap();
        v["version"] = json!(99);
        v["app"] = json!("9.0.0");
        v["brand_new"] = json!({"a": 1});
        v["settings"]["mode"] = json!("Sepia");
        v["settings"]["look"]["width"] = json!("thick");
        v["work"]["layout"] = json!("TwentyFive");
        let c = &mut v["work"]["charts"][0];
        c["tf"] = json!("S1");
        c["y"] = json!([null, null]);
        let (inds, draws) = (c["indicators"].as_array().unwrap().len(), c["drawings"]["AAPL"].as_array().unwrap().len());
        c["indicators"].as_array_mut().unwrap().push(json!({"id": 900, "kind": "CrystalBall", "nums": []}));
        c["drawings"]["AAPL"].as_array_mut().unwrap().insert(1, json!({"id": 901, "tool": "Pitchfork", "pts": [[1.0, 2.0]], "look": {}}));
        c["indicators"][0]["flags"] = json!("new kind of flags");
        let r = read(&v.to_string()).unwrap();
        assert_eq!((r.lost, r.from.as_str()), (8, "9.0.0"));
        assert!(newer(&r.from, NOW) && newer("0.10.0", "0.9.9") && !newer(NOW, NOW) && !newer("", NOW));
        let w = &r.store.work;
        assert_eq!((w.charts[0].indicators.len(), w.charts[0].drawings["AAPL"].len()), (inds, draws));
        assert_eq!(w.charts[0].tf, Tf::D1);
        assert_eq!(w.layout.count(), w.charts.len());
        assert_eq!((r.store.settings.look.width, r.store.settings.look.dash, r.store.settings.grid), (2.0, s.settings.look.dash, false));
        assert_eq!((&r.store.saved, &r.store.lists), (&s.saved, &s.lists));
    }

    fn names() -> Value {
        Kind::ALL
            .iter()
            .map(|k| {
                let d = k.def();
                json!([
                    format!("{k:?}"),
                    d.nums.iter().map(|n| n.0).collect::<Vec<_>>(),
                    d.flags.iter().map(|n| n.0).collect::<Vec<_>>(),
                    d.choices.iter().map(|n| (n.0, n.1)).collect::<Vec<_>>(),
                    d.styles.iter().map(|n| n.0).collect::<Vec<_>>()
                ])
            })
            .collect()
    }

    /// A file that uses everything there is, with unusual values.
    fn full() -> Store {
        let mut s = Store::default();
        let t = &mut s.settings;
        (t.mode, t.accent, t.grid, t.magnet, t.up) = (crate::theme::Mode::Light, crate::theme::Accent::Custom([1, 2, 3]), false, true, [9, 8, 7]);
        (t.watch.group, t.watch.sort, t.market.news, t.look.dash) = (Group::Sector, Some((Col::Extended, true)), false, 2);
        (t.glass, t.see_through, t.on_top, t.text_color, t.note.size) = (false, 35.0, true, [4, 3, 2, 1], 30.0);
        (t.autosave, t.phone_table, t.phone_group) = (false, true, Some(Group::Flag));
        s.flags = [("AAPL".to_string(), 3), ("BTC-USD".to_string(), 0)].into();
        s.lists.push(Watchlist { name: "Second".into(), items: vec![SymbolRef::new("AAPL", "Apple"), SymbolRef::new("2222.SR", "Saudi Aramco")], closed: vec!["Stock".into()] });
        s.list = 1;
        for (k, l) in Layout::ALL.iter().enumerate() {
            let mut w = s.work.clone();
            w.layout = l.0;
            w.repair();
            let c = &mut w.charts[0];
            (c.sym, c.tf, c.style, c.log) = (SymbolRef::new("AAPL", "Apple"), Tf::ALL[k % Tf::ALL.len()], ChartStyle::ALL[k % ChartStyle::ALL.len()].0, k % 2 == 0);
            c.compare.push(Compare { sym: SymbolRef::new("MSFT", "Microsoft"), color: [1, 2, 3, 4], visible: false });
            let mut id = 0;
            for kind in Kind::ALL {
                id += 1;
                let mut i = Indicator::new(kind, id);
                i.nums.iter_mut().for_each(|n| *n += 1.0);
                i.flags.iter_mut().for_each(|f| *f = !*f);
                for s in &mut i.styles {
                    (s.color, s.width, s.visible) = ([id as u8, 20, 30, 40], s.width + 1.0, !s.visible);
                }
                for (c, d) in i.choices.iter_mut().zip(kind.def().choices) {
                    *c = (*c + 1) % d.1.len();
                }
                i.repair();
                c.indicators.push(i);
            }
            for tool in Tool::ALL {
                id += 1;
                let mut d = Drawing::new(tool, Look { color: [5, 6, 7, 8], width: 3.0, dash: 1, fill: false }, (1.7e9, 100.5));
                (d.id, d.locked, d.alert) = (id, true, true);
                d.pts = (0..tool.points().clamp(2, 5)).map(|i| (1.7e9 + i as f64 * 86400.0, 100.5 + i as f64)).collect();
                if tool == Tool::Text {
                    d.note = Note { text: "Two\nlines".into(), size: 22.0, bold: true, italic: true, underline: true, strike: true, align: 2, back: Some([1, 2, 3, 4]), border: true };
                }
                c.drawings.entry("AAPL".into()).or_default().push(d);
            }
            s.saved.push(Saved { name: format!("Saved {k}"), when: 1_790_000_000 + k as i64, work: w });
        }
        s.work = s.saved[1].work.clone();
        s.open = Some("Saved 1".into());
        s
    }

    /// Writes the files of this version. Run it once for each release and keep the result.
    #[test]
    #[ignore]
    fn make_backup() {
        let mut s = full();
        s.repair();
        std::fs::write(folder().join(format!("{NOW}.json")), serde_json::to_string(&s).unwrap()).unwrap();
        std::fs::write(folder().join(format!("{NOW}-names.json")), names().to_string()).unwrap();
    }
}
