//! HChart: a light, native charting app.
pub mod app;
pub mod backup;
pub mod chart;
pub mod data;
pub mod drawings;
#[cfg(windows)]
pub mod glass;
pub mod hours;
pub mod indicators;
pub mod live;
pub mod market;
pub mod model;
pub mod multi;
pub mod phone;
pub mod platform;
pub mod store;
pub mod theme;
pub mod touch;
#[cfg(feature = "uitest")]
pub mod uitest;
pub mod view;
pub mod watch;
pub mod widget;
pub mod widgets;

use eframe::egui;

#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(app: winit::platform::android::activity::AndroidApp) {
    platform::init(app.clone());
    let (store, warning) = store::Store::load();
    let options = eframe::NativeOptions { android_app: Some(app), ..Default::default() };
    eprintln!("HChart {} starts", env!("CARGO_PKG_VERSION"));
    let r = eframe::run_native("HChart", options, Box::new(|cc| {
        eprintln!("window ready");
        Ok(Box::new(app::App::new(cc, store, warning)))
    }));
    eprintln!("HChart ends: {r:?}");
    // The window system can only start once per process, and the widget may keep this one alive.
    std::process::exit(0);
}

pub fn run() -> eframe::Result {
    let (store, warning) = store::Store::load();
    let s = &store.settings;
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/hchart.png")).expect("icon");
    let size = [s.size[0].clamp(360.0, 8000.0), s.size[1].clamp(450.0, 8000.0)];
    let window = egui::ViewportBuilder::default()
        .with_title("HChart")
        .with_icon(icon)
        .with_inner_size(size)
        .with_min_inner_size([360.0, 450.0])
        .with_maximized(s.maximized)
        // The app draws its own title bar, and its background may let the desktop through.
        .with_decorations(false)
        .with_transparent(true)
        .with_window_level(if s.on_top { egui::WindowLevel::AlwaysOnTop } else { egui::WindowLevel::Normal });
    let options = eframe::NativeOptions { viewport: window, ..Default::default() };
    eframe::run_native("HChart", options, Box::new(|cc| Ok(Box::new(app::App::new(cc, store, warning)))))
}
