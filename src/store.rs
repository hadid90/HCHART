//! Everything that is saved between runs, as one readable JSON file. Windows and Android use the
//! same file, so it can be carried from one to the other.
use crate::chart::ChartState;
use crate::drawings::{Look, Note};
use crate::model::*;
use crate::theme::{Accent, Mode};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Layout {
    One,
    Columns,
    Rows,
    Three,
    ThreeColumns,
    Four,
    Six,
    Eight,
    Sixteen,
}

impl Layout {
    pub const ALL: [(Layout, &'static str); 9] = [
        (Layout::One, "1 chart"),
        (Layout::Columns, "2 charts side by side"),
        (Layout::Rows, "2 charts stacked"),
        (Layout::Three, "3 charts, one large"),
        (Layout::ThreeColumns, "3 charts side by side"),
        (Layout::Four, "4 charts"),
        (Layout::Six, "6 charts"),
        (Layout::Eight, "8 charts"),
        (Layout::Sixteen, "16 charts"),
    ];

    /// Where each chart goes: left, top, right and bottom as parts of the whole. An upright screen turns it.
    pub fn cells(self, upright: bool) -> Vec<[f32; 4]> {
        let (cols, rows) = match self {
            Layout::One => (1, 1),
            Layout::Columns => (2, 1),
            Layout::Rows => (1, 2),
            Layout::Three if upright => return vec![[0.0, 0.0, 1.0, 0.6], [0.0, 0.6, 0.5, 1.0], [0.5, 0.6, 1.0, 1.0]],
            Layout::Three => return vec![[0.0, 0.0, 0.62, 1.0], [0.62, 0.0, 1.0, 0.5], [0.62, 0.5, 1.0, 1.0]],
            Layout::ThreeColumns => (3, 1),
            Layout::Four => (2, 2),
            Layout::Six => (3, 2),
            Layout::Eight => (4, 2),
            Layout::Sixteen => (4, 4),
        };
        let (cols, rows) = if upright && cols > rows { (rows, cols) } else { (cols, rows) };
        let (w, h) = (1.0 / cols as f32, 1.0 / rows as f32);
        (0..cols * rows).map(|i| (i % cols, i / cols)).map(|(x, y)| [x as f32 * w, y as f32 * h, (x + 1) as f32 * w, (y + 1) as f32 * h]).collect()
    }

    pub fn count(self) -> usize {
        self.cells(false).len()
    }
}

/// What a saved chart holds: the layout and every chart in it, with indicators and drawings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Workspace {
    pub layout: Layout,
    pub charts: Vec<ChartState>,
    pub active: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Saved {
    pub name: String,
    pub when: i64,
    pub work: Workspace,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Watchlist {
    pub name: String,
    /// Symbols, and section titles whose symbol starts with `SECTION`.
    pub items: Vec<SymbolRef>,
    /// Groups that are folded up.
    #[serde(default)]
    pub closed: Vec<String>,
}

pub const SECTION: &str = "###";

pub const FLAGS: [(&str, [u8; 3]); 7] =
    [("Red", [247, 82, 95]), ("Blue", [41, 98, 255]), ("Green", [102, 187, 106]), ("Yellow", [251, 192, 45]), ("Purple", [171, 71, 188]), ("Cyan", [0, 200, 220]), ("Pink", [244, 143, 177])];

/// What version 2 added to the first watchlist.
fn added_in_2() -> [SymbolRef; 2] {
    [SymbolRef::new(TOTAL3, TOTAL3_NAME), SymbolRef::new("XAUG-USD", "Gold per gram in US dollars")]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Group {
    None,
    Sections,
    Currency,
    Kind,
    Sector,
    Exchange,
    Flag,
}

impl Group {
    pub const ALL: [(Group, &'static str); 7] =
        [(Group::None, "No group"), (Group::Sections, "Custom sections"), (Group::Currency, "Currency"), (Group::Kind, "Symbol type"), (Group::Sector, "Sector"), (Group::Exchange, "Exchange"), (Group::Flag, "Color flag")];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Col {
    Symbol,
    Last,
    Change,
    Percent,
    Volume,
    Extended,
}

/// The watchlist options.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WatchView {
    pub table: bool,
    pub group: Group,
    pub last: bool,
    pub change: bool,
    pub percent: bool,
    pub volume: bool,
    pub extended: bool,
    pub logo: bool,
    pub by_name: bool,
    /// Sorted column, and whether the largest comes first.
    pub sort: Option<(Col, bool)>,
}

impl Default for WatchView {
    fn default() -> Self {
        Self { table: true, group: Group::Sections, last: true, change: true, percent: true, volume: false, extended: false, logo: true, by_name: false, sort: None }
    }
}

/// The market panels below the charts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MarketView {
    pub show: bool,
    pub height: f32,
    pub mood: bool,
    pub news: bool,
    pub events: bool,
    pub trending: bool,
    pub gainers: bool,
    pub losers: bool,
    /// Gainers and losers among US stocks instead of coins.
    pub stocks: bool,
}

impl Default for MarketView {
    fn default() -> Self {
        Self { show: true, height: 220.0, mood: true, news: true, events: true, trending: true, gainers: true, losers: true, stocks: false }
    }
}

impl Watchlist {
    pub fn has_sections(&self) -> bool {
        self.items.iter().any(|i| i.symbol.starts_with(SECTION))
    }

    pub fn standard() -> Self {
        Self {
            name: "Main".into(),
            items: vec![
                SymbolRef::new("GC=F", "Gold"),
                SymbolRef::new("BTC-USD", "Bitcoin"),
                SymbolRef::new("ETH-USD", "Ethereum"),
                SymbolRef::new("ADA-USD", "Cardano"),
                SymbolRef::new(BTC_DOM, "Bitcoin Dominance"),
                SymbolRef::new(FED, "Fed Funds Rate"),
            ]
            .into_iter()
            .chain(added_in_2())
            .collect(),
            closed: vec![],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub mode: Mode,
    pub accent: Accent,
    pub glass: bool,
    /// How much of the desktop shows through, in percent.
    pub see_through: f32,
    pub on_top: bool,
    pub up: [u8; 3],
    pub down: [u8; 3],
    pub grid: bool,
    pub magnet: bool,
    pub keep_tool: bool,
    pub show_watchlist: bool,
    pub watch: WatchView,
    pub watch_width: f32,
    pub market: MarketView,
    pub look: Look,
    /// The format of the last text, without its words.
    pub note: Note,
    pub text_color: [u8; 4],
    pub size: [f32; 2],
    pub maximized: bool,
    /// Changes to a saved chart are kept without pressing Save.
    pub autosave: bool,
    /// The watchlist of a phone as a table; it has its own rows otherwise.
    pub phone_table: bool,
    /// How a phone groups its lists. Without a choice: by asset type, or by the sections of a list that has some.
    pub phone_group: Option<Group>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            mode: Mode::System,
            accent: Accent::Windows,
            glass: true,
            see_through: 60.0,
            on_top: false,
            up: [38, 166, 154],
            down: [239, 83, 80],
            grid: true,
            magnet: false,
            keep_tool: false,
            show_watchlist: true,
            watch: WatchView::default(),
            watch_width: 340.0,
            market: MarketView::default(),
            look: Look::default(),
            note: Note::default(),
            text_color: [255, 152, 0, 255],
            size: [1400.0, 860.0],
            maximized: true,
            autosave: true,
            phone_table: false,
            phone_group: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Store {
    /// Files without a number come from before version 2.
    pub version: u32,
    /// The app version that wrote the file.
    pub app: String,
    pub settings: Settings,
    pub lists: Vec<Watchlist>,
    pub list: usize,
    pub work: Workspace,
    pub saved: Vec<Saved>,
    /// Name of the saved chart that is open, if any.
    pub open: Option<String>,
    /// Colour flags of symbols: places in `FLAGS`.
    pub flags: BTreeMap<String, u8>,
}

impl Default for Store {
    fn default() -> Self {
        Self {
            version: 0,
            app: String::new(),
            settings: Settings::default(),
            lists: vec![Watchlist::standard()],
            list: 0,
            work: Workspace { layout: Layout::One, charts: vec![ChartState::new(SymbolRef::new("GC=F", "Gold"))], active: 0 },
            saved: vec![],
            open: None,
            flags: BTreeMap::new(),
        }
    }
}

/// The number of the file format. See the rules in `backup.rs`.
const VERSION: u32 = 2;
const APP: &str = env!("CARGO_PKG_VERSION");
const FILE: &str = "HChart-settings.json";

/// The folder of the data file: next to the app, so that both can be moved together.
pub fn dir() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        if let Some(d) = std::env::var_os("HCHART_DATA") {
            return d.into();
        }
        #[cfg(target_os = "android")]
        return crate::platform::data_dir();
        #[cfg(not(target_os = "android"))]
        {
            let home = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf));
            home.filter(|h| writable(h)).unwrap_or_else(old_dir)
        }
    })
}

/// Where version 1 kept its file. Still used when the app's own folder is read-only.
fn old_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").or(std::env::var_os("XDG_DATA_HOME")).or(std::env::var_os("HOME"));
    PathBuf::from(base.unwrap_or_else(|| ".".into())).join("HChart")
}

#[cfg(not(target_os = "android"))]
fn writable(d: &Path) -> bool {
    let probe = d.join(format!("hchart-{}.tmp", std::process::id()));
    let ok = std::fs::write(&probe, "").is_ok();
    let _ = std::fs::remove_file(probe);
    ok
}

pub fn path() -> PathBuf {
    dir().join(FILE)
}

/// What to tell when a file has things that this version cannot use.
pub fn left_out(r: &crate::backup::Read) -> String {
    let n = if r.lost == 1 { "1 thing".to_string() } else { format!("{} things", r.lost) };
    if crate::backup::newer(&r.from, APP) {
        format!("This file comes from HChart {}, which is newer than this one. {n} in it cannot be used here until you update HChart.", r.from)
    } else {
        format!("{n} in this file could not be read and will be left out.")
    }
}

impl Store {
    pub fn load() -> (Self, Option<String>) {
        let fresh = || {
            let mut s = Self::default();
            s.repair();
            s
        };
        let path = path();
        // Nothing here yet: take over what version 1 saved. Its file stays where it is.
        let old = old_dir().join("hchart.json");
        let from = if path.exists() || std::env::var_os("HCHART_DATA").is_some() { &path } else { &old };
        let Ok(text) = std::fs::read_to_string(from) else { return (fresh(), None) };
        match crate::backup::read(&text) {
            Ok(r) => {
                if r.lost > 0 {
                    let bak = dir().join(format!("HChart-settings-complete-{}.json", chrono::Utc::now().timestamp()));
                    let _ = std::fs::create_dir_all(dir()).and_then(|()| std::fs::copy(from, &bak));
                    let text = format!("{} The complete file is kept as {}", left_out(&r), bak.display());
                    return (r.store, Some(text));
                }
                // The first start of another version: keep the file as it was.
                if r.from != APP {
                    let _ = std::fs::create_dir_all(dir()).and_then(|()| std::fs::copy(from, dir().join(format!("HChart-settings-before-{APP}.json"))));
                }
                (r.store, None)
            }
            Err(e) => {
                // Never overwrite a file we could not read.
                let bak = dir().join(format!("HChart-unreadable-{}.json", chrono::Utc::now().timestamp()));
                let _ = std::fs::copy(from, &bak);
                (fresh(), Some(format!("Your saved data could not be read ({e}). It was kept as {}", bak.display())))
            }
        }
    }

    #[cfg(test)]
    pub fn parse(text: &str) -> Result<Self, String> {
        crate::backup::read(text).map(|r| r.store)
    }

    /// Replace everything with another device's data, except what only fits this screen.
    pub fn import(&mut self, text: &str) -> Result<(), String> {
        let mut new = crate::backup::read(text)?.store;
        let s = &self.settings;
        (new.settings.size, new.settings.maximized, new.settings.on_top) = (s.size, s.maximized, s.on_top);
        (new.settings.watch_width, new.settings.market.height) = (s.watch_width, s.market.height);
        let keep = serde_json::to_string_pretty(&self).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(dir()).and_then(|()| std::fs::write(dir().join("HChart-settings-before-import.json"), keep)).map_err(|e| format!("your current data could not be kept first: {e}"))?;
        *self = new;
        Ok(())
    }

    pub fn repair(&mut self) {
        if self.lists.is_empty() {
            self.lists.push(Watchlist::standard());
        }
        if self.version < 2 {
            for new in added_in_2() {
                if !self.lists[0].items.iter().any(|i| i.symbol == new.symbol) {
                    self.lists[0].items.push(new);
                }
            }
        }
        self.version = VERSION;
        self.app = APP.into();
        self.flags.retain(|_, f| (*f as usize) < FLAGS.len());
        self.list = self.list.min(self.lists.len() - 1);
        self.work.repair();
        for s in &mut self.saved {
            s.work.repair();
        }
    }

    pub fn save(text: &str) -> std::io::Result<()> {
        std::fs::create_dir_all(dir())?;
        let tmp = dir().join(format!("{FILE}.tmp"));
        std::fs::write(&tmp, text)?;
        std::fs::rename(tmp, path())
    }
}

impl Workspace {
    pub fn repair(&mut self) {
        if self.charts.is_empty() {
            self.charts.push(ChartState::new(SymbolRef::new("GC=F", "Gold")));
        }
        while self.charts.len() < self.layout.count() {
            self.charts.push(self.charts[0].clone());
        }
        self.active = self.active.min(self.layout.count() - 1);
        for c in &mut self.charts {
            c.repair();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawings::{Drawing, Tool};
    use crate::indicators::{Indicator, Kind};

    #[test]
    fn saved_chart_keeps_layout_indicators_and_drawings() {
        let mut s = Store::default();
        s.work.layout = Layout::Four;
        s.work.repair();
        assert_eq!(s.work.charts.len(), 4);
        let c = &mut s.work.charts[2];
        c.indicators.push(Indicator::new(Kind::TrendCloud, 9));
        c.drawings.entry("GC=F".into()).or_default().push(Drawing::new(Tool::Fib, Look::default(), (1.5, 2.5)));
        s.saved.push(Saved { name: "A".into(), when: 1, work: s.work.clone() });
        let back: Store = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back, s);
    }

    #[test]
    fn old_or_partial_files_load() {
        let mut s: Store = serde_json::from_str(r#"{"settings":{"magnet":true},"lists":[]}"#).unwrap();
        s.repair();
        assert!(s.settings.magnet);
        let names: Vec<_> = s.lists[0].items.iter().map(|i| i.symbol.as_str()).collect();
        assert_eq!(names, ["GC=F", "BTC-USD", "ETH-USD", "ADA-USD", "BTC.D", "FEDFUNDS", "TOTAL3", "XAUG-USD"]);
    }

    #[test]
    fn version_1_data_is_taken_over_once() {
        let old = r#"{"lists":[{"name":"Mine","items":[{"symbol":"AAPL","name":"Apple"}]}],"work":{"layout":"Columns","charts":[],"active":0}}"#;
        let mut s = Store::parse(old).unwrap();
        assert_eq!(s.lists[0].items.len(), 3);
        assert_eq!((s.work.layout, s.work.charts.len()), (Layout::Columns, 2));
        // Removing one of the new symbols is respected from then on.
        s.lists[0].items.pop();
        assert_eq!(Store::parse(&serde_json::to_string(&s).unwrap()).unwrap().lists[0].items.len(), 2);
        assert!(Store::parse("{\"a\":1}").is_err() && Store::parse("hello").is_err());
    }

    #[test]
    fn importing_brings_everything_but_the_window() {
        let dir = std::env::temp_dir().join(format!("hchart-test-{}", std::process::id()));
        std::env::set_var("HCHART_DATA", &dir);
        let mut other = Store::default();
        other.repair();
        other.lists.push(Watchlist { name: "Phone".into(), items: vec![SymbolRef::new("###A", "A"), SymbolRef::new("AAPL", "Apple")], closed: vec!["###A".into()] });
        other.settings.grid = false;
        other.settings.watch.volume = true;
        other.settings.size = [1.0, 1.0];
        other.saved.push(Saved { name: "S".into(), when: 5, work: other.work.clone() });
        let mut here = Store::default();
        here.settings.size = [1234.0, 800.0];
        here.import(&serde_json::to_string_pretty(&other).unwrap()).unwrap();
        assert_eq!(here.settings.size, [1234.0, 800.0]);
        other.settings.size = here.settings.size;
        assert_eq!(here, other);
        assert!(dir.join("HChart-settings-before-import.json").exists());
        let before = here.clone();
        assert!(here.import("{}").is_err() && here == before);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn layouts_fill_the_screen() {
        let counts: Vec<_> = Layout::ALL.iter().map(|l| l.0.count()).collect();
        assert_eq!(counts, [1, 2, 2, 3, 3, 4, 6, 8, 16]);
        for (l, _) in Layout::ALL {
            for upright in [false, true] {
                let c = l.cells(upright);
                assert_eq!(c.len(), l.count());
                let area: f32 = c.iter().map(|r| (r[2] - r[0]) * (r[3] - r[1])).sum();
                assert!((area - 1.0).abs() < 1e-4);
            }
        }
    }
}
