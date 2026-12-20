//! Light/dark/system themes with a choice of accent colours, including the Windows one.
use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Stroke, Theme};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    Light,
    Dark,
    System,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Accent {
    Windows,
    Custom([u8; 3]),
}

pub const ACCENTS: [(&str, [u8; 3]); 8] = [
    ("Blue", [41, 98, 255]),
    ("Teal", [0, 150, 136]),
    ("Green", [56, 142, 60]),
    ("Gold", [200, 138, 4]),
    ("Orange", [230, 92, 0]),
    ("Red", [211, 47, 47]),
    ("Pink", [216, 27, 96]),
    ("Purple", [126, 87, 194]),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub dark: bool,
    /// Panels are see-through cards.
    pub glass: bool,
    /// Covers the whole window, behind everything.
    pub base: Color32,
    /// For menus, dialogs and labels that lie on top of something.
    pub solid: Color32,
    pub bg: Color32,
    pub panel: Color32,
    pub raised: Color32,
    /// Labels on the scales.
    pub tag: Color32,
    pub border: Color32,
    pub grid: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
}

#[cfg(windows)]
fn reg_u32(path: &str, name: &str) -> Option<u32> {
    winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey(path).ok()?.get_value(name).ok()
}

/// The accent colour picked in Windows 10/11 settings.
pub fn windows_accent() -> Option<[u8; 3]> {
    #[cfg(windows)]
    {
        let v = reg_u32(r"Software\Microsoft\Windows\DWM", "AccentColor")?;
        Some([v as u8, (v >> 8) as u8, (v >> 16) as u8])
    }
    #[cfg(not(windows))]
    None
}

pub fn system_dark(ctx: &egui::Context) -> bool {
    #[cfg(windows)]
    if let Some(v) = reg_u32(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "AppsUseLightTheme") {
        return v == 0;
    }
    crate::platform::night().unwrap_or_else(|| ctx.system_theme() != Some(Theme::Light))
}

fn luma(c: [f32; 3]) -> f32 {
    0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]
}

/// Keep an accent readable on the current background.
fn readable(a: [u8; 3], dark: bool) -> Color32 {
    let mut c = a.map(f32::from);
    for _ in 0..20 {
        let l = luma(c);
        if dark && l < 95.0 {
            c = c.map(|x| x + (255.0 - x) * 0.1);
        } else if !dark && l > 150.0 {
            c = c.map(|x| x * 0.92);
        } else {
            break;
        }
    }
    Color32::from_rgb(c[0] as u8, c[1] as u8, c[2] as u8)
}

fn g3(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

impl Palette {
    pub fn new(dark: bool, accent: [u8; 3]) -> Self {
        let g = Color32::from_rgb;
        let accent = readable(accent, dark);
        let on_accent = if luma([accent.r(), accent.g(), accent.b()].map(f32::from)) > 150.0 { Color32::BLACK } else { Color32::WHITE };
        if dark {
            Self { dark, glass: false, base: g(22, 25, 32), solid: g(22, 25, 32), bg: g(15, 17, 22), panel: g(22, 25, 32), raised: g(36, 40, 50), tag: g(52, 55, 66), border: g(44, 48, 59), grid: g(27, 30, 38), text: g(220, 223, 230), muted: g(137, 143, 157), accent, on_accent }
        } else {
            Self { dark, glass: false, base: g(246, 247, 250), solid: g(246, 247, 250), bg: g(255, 255, 255), panel: g(246, 247, 250), raised: g(230, 233, 240), tag: g(220, 224, 232), border: g(216, 220, 229), grid: g(240, 242, 246), text: g(24, 28, 38), muted: g(98, 105, 120), accent, on_accent }
        }
    }

    /// The same colours as thin layers over whatever is behind the window. `see` runs from 0 to 1.
    pub fn glassy(mut self, see: f32) -> Self {
        let a = |c: [u8; 3], a: f32| Color32::from_rgba_unmultiplied(c[0], c[1], c[2], (a * 255.0) as u8);
        let keep = 1.0 - see.clamp(0.0, 1.0);
        self.glass = true;
        if self.dark {
            self.base = a([20, 20, 26], keep * 0.95);
            self.panel = a([255, 255, 255], 0.035);
            self.bg = a([8, 8, 14], 0.12 + keep * 0.3);
            self.border = a([255, 255, 255], 0.11);
            self.grid = a([255, 255, 255], 0.05);
            self.raised = a([255, 255, 255], 0.09);
            self.solid = a([32, 32, 39], 0.97);
            self.muted = g3(158, 162, 174);
        } else {
            self.base = a([240, 242, 247], keep * 0.95);
            self.panel = a([255, 255, 255], 0.45);
            self.bg = a([255, 255, 255], 0.5 + keep * 0.3);
            self.border = a([0, 0, 0], 0.13);
            self.grid = a([0, 0, 0], 0.06);
            self.raised = a([0, 0, 0], 0.07);
            self.solid = a([249, 250, 252], 0.98);
            self.muted = g3(84, 90, 104);
        }
        self
    }

    /// The background of a part of the window.
    pub fn card(&self, x: i8, y: i8) -> egui::Frame {
        let f = egui::Frame::new().fill(self.panel).inner_margin(egui::Margin::symmetric(x, y));
        if self.glass {
            f.stroke(Stroke::new(1.0_f32, self.border)).corner_radius(10).outer_margin(3)
        } else {
            f
        }
    }

    pub fn apply(&self, ctx: &egui::Context) {
        let theme = if self.dark { Theme::Dark } else { Theme::Light };
        ctx.set_theme(theme);
        let mut v = if self.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
        v.override_text_color = None;
        v.panel_fill = self.panel;
        v.window_fill = self.solid;
        v.extreme_bg_color = if !self.glass { self.bg } else if self.dark { g3(20, 20, 25) } else { Color32::WHITE };
        v.faint_bg_color = self.raised;
        v.window_stroke = Stroke::new(1.0_f32, self.border);
        v.window_corner_radius = CornerRadius::same(8);
        v.menu_corner_radius = CornerRadius::same(8);
        v.selection.bg_fill = self.accent;
        v.selection.stroke = Stroke::new(1.0_f32, self.on_accent);
        v.hyperlink_color = self.accent;
        v.slider_trailing_fill = true;
        let r = CornerRadius::same(5);
        let w = &mut v.widgets;
        for (s, fill, line, text) in [
            (&mut w.noninteractive, self.solid, self.border, self.text),
            (&mut w.inactive, self.raised, self.border, self.text),
            (&mut w.hovered, self.raised, self.accent, self.text),
            (&mut w.active, self.raised, self.accent, self.text),
            (&mut w.open, self.raised, self.accent, self.text),
        ] {
            s.bg_fill = fill;
            s.weak_bg_fill = fill;
            s.bg_stroke = Stroke::new(1.0_f32, line);
            s.fg_stroke = Stroke::new(1.0_f32, text);
            s.corner_radius = r;
            s.expansion = 0.0;
        }
        w.inactive.bg_stroke = Stroke::NONE;
        // Checkboxes and slider tracks need to stand out from the panel.
        w.inactive.bg_fill = if self.dark { Color32::from_rgb(62, 68, 84) } else { Color32::from_rgb(200, 206, 218) };
        ctx.set_visuals_of(theme, v);
        ctx.style_mut_of(theme, |s| {
            s.spacing.item_spacing = egui::vec2(6.0, 5.0);
            s.spacing.button_padding = egui::vec2(8.0, 4.0);
            s.spacing.interact_size.y = 24.0;
            s.interaction.selectable_labels = false;
            s.interaction.tooltip_delay = 0.35;
            for (k, size) in [(egui::TextStyle::Body, 13.5), (egui::TextStyle::Button, 13.5), (egui::TextStyle::Small, 11.5), (egui::TextStyle::Heading, 17.0)] {
                s.text_styles.insert(k, egui::FontId::proportional(size));
            }
        });
        let win = if self.dark { egui::SystemTheme::Dark } else { egui::SystemTheme::Light };
        ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(win));
    }
}

/// Use the Windows interface font when it is there, plus an icon font.
pub fn fonts(ctx: &egui::Context) {
    let mut f = FontDefinitions::default();
    egui_phosphor::add_to_fonts(&mut f, egui_phosphor::Variant::Regular);
    #[cfg(windows)]
    for (name, file, at) in [("segoe", "segoeui.ttf", 0), ("segoe-symbols", "seguisym.ttf", usize::MAX)] {
        let dir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
        if let Ok(b) = std::fs::read(format!(r"{dir}\Fonts\{file}")) {
            f.font_data.insert(name.into(), FontData::from_owned(b).into());
            let list = f.families.get_mut(&FontFamily::Proportional).unwrap();
            list.insert(at.min(list.len()), name.into());
        }
    }
    #[cfg(target_os = "android")]
    if let Ok(b) = std::fs::read("/system/fonts/Roboto-Regular.ttf") {
        f.font_data.insert("roboto".into(), FontData::from_owned(b).into());
        f.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "roboto".into());
    }
    f.font_data.insert("icons-fill".into(), egui_phosphor::Variant::Fill.font_data().into());
    f.families.insert(FontFamily::Name("icons-fill".into()), vec!["icons-fill".into()]);
    // Text drawings come in bold, with the normal letters where a system has no bold file.
    #[cfg(windows)]
    let bold = std::env::var("WINDIR").map(|d| format!(r"{d}\Fonts\segoeuib.ttf")).unwrap_or_default();
    #[cfg(not(windows))]
    let bold = "/system/fonts/Roboto-Bold.ttf";
    let mut list = f.families[&FontFamily::Proportional].clone();
    if let Ok(b) = std::fs::read(bold) {
        f.font_data.insert("bold".into(), FontData::from_owned(b).into());
        list.insert(0, "bold".into());
        REAL_BOLD.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    f.families.insert(bold_family(), list);
    ctx.set_fonts(f);
}

/// Whether the bold family really is bold; otherwise letters are painted twice.
pub static REAL_BOLD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn bold_family() -> FontFamily {
    FontFamily::Name("bold".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accents_stay_readable() {
        for a in ACCENTS.iter().map(|a| a.1).chain([[0, 0, 0], [255, 255, 255], [0, 0, 128]]) {
            for dark in [true, false] {
                let c = readable(a, dark);
                let l = luma([c.r(), c.g(), c.b()].map(f32::from));
                assert!(if dark { l > 90.0 } else { l < 155.0 }, "{a:?} {dark} {l}");
            }
        }
    }
}
