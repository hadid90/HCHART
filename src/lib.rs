//! HChart: a light, native charting app.
pub mod app;
pub mod chart;
pub mod data;
pub mod drawings;
pub mod indicators;
pub mod model;
pub mod store;
pub mod theme;
#[cfg(feature = "uitest")]
pub mod uitest;
pub mod view;
pub mod widgets;

use eframe::egui;

pub fn run() -> eframe::Result {
    let (store, warning) = store::Store::load();
    let s = &store.settings;
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/hchart.png")).expect("icon");
    let size = [s.size[0].clamp(700.0, 8000.0), s.size[1].clamp(450.0, 8000.0)];
    let window = egui::ViewportBuilder::default()
        .with_title("HChart")
        .with_icon(icon)
        .with_inner_size(size)
        .with_min_inner_size([700.0, 450.0])
        .with_maximized(s.maximized);
    let options = eframe::NativeOptions { viewport: window, ..Default::default() };
    eframe::run_native("HChart", options, Box::new(|cc| Ok(Box::new(app::App::new(cc, store, warning)))))
}
