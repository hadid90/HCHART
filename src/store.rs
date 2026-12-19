//! Everything that is saved between runs, as one readable JSON file.
use crate::chart::ChartState;
use crate::drawings::Look;
use crate::model::*;
use crate::theme::{Accent, Mode};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Layout {
    One,
    Columns,
    Rows,
    Three,
    Four,
}

impl Layout {
    pub const ALL: [(Layout, &'static str); 5] =
        [(Layout::One, "One chart"), (Layout::Columns, "Two side by side"), (Layout::Rows, "Two stacked"), (Layout::Three, "One large, two small"), (Layout::Four, "Four charts")];
    pub fn count(self) -> usize {
        match self {
            Layout::One => 1,
            Layout::Columns | Layout::Rows => 2,
            Layout::Three => 3,
            Layout::Four => 4,
        }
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
    pub items: Vec<SymbolRef>,
}

impl Watchlist {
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
            ],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub mode: Mode,
    pub accent: Accent,
    pub up: [u8; 3],
    pub down: [u8; 3],
    pub grid: bool,
    pub magnet: bool,
    pub keep_tool: bool,
    pub show_watchlist: bool,
    pub look: Look,
    pub size: [f32; 2],
    pub maximized: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            mode: Mode::System,
            accent: Accent::Windows,
            up: [38, 166, 154],
            down: [239, 83, 80],
            grid: true,
            magnet: false,
            keep_tool: false,
            show_watchlist: true,
            look: Look::default(),
            size: [1400.0, 860.0],
            maximized: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Store {
    pub settings: Settings,
    pub lists: Vec<Watchlist>,
    pub list: usize,
    pub work: Workspace,
    pub saved: Vec<Saved>,
    /// Name of the saved chart that is open, if any.
    pub open: Option<String>,
}

impl Default for Store {
    fn default() -> Self {
        Self {
            settings: Settings::default(),
            lists: vec![Watchlist::standard()],
            list: 0,
            work: Workspace { layout: Layout::One, charts: vec![ChartState::new(SymbolRef::new("GC=F", "Gold"))], active: 0 },
            saved: vec![],
            open: None,
        }
    }
}

pub fn dir() -> PathBuf {
    if let Some(d) = std::env::var_os("HCHART_DATA") {
        return d.into();
    }
    let base = std::env::var_os("APPDATA").or(std::env::var_os("XDG_DATA_HOME")).or(std::env::var_os("HOME"));
    PathBuf::from(base.unwrap_or_else(|| ".".into())).join("HChart")
}

impl Store {
    pub fn load() -> (Self, Option<String>) {
        let path = dir().join("hchart.json");
        let Ok(text) = std::fs::read_to_string(&path) else { return (Self::default(), None) };
        match serde_json::from_str::<Self>(&text) {
            Ok(mut s) => {
                s.repair();
                (s, None)
            }
            Err(e) => {
                // Never overwrite a file we could not read.
                let bak = dir().join(format!("hchart-unreadable-{}.json", chrono::Utc::now().timestamp()));
                let _ = std::fs::rename(&path, &bak);
                (Self::default(), Some(format!("Your saved data could not be read ({e}). It was kept as {}", bak.display())))
            }
        }
    }

    pub fn repair(&mut self) {
        if self.lists.is_empty() {
            self.lists.push(Watchlist::standard());
        }
        self.list = self.list.min(self.lists.len() - 1);
        self.work.repair();
        for s in &mut self.saved {
            s.work.repair();
        }
    }

    pub fn save(text: &str) -> std::io::Result<()> {
        std::fs::create_dir_all(dir())?;
        let tmp = dir().join("hchart.json.tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(tmp, dir().join("hchart.json"))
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
        assert_eq!(names, ["GC=F", "BTC-USD", "ETH-USD", "ADA-USD", "BTC.D", "FEDFUNDS"]);
    }
}
