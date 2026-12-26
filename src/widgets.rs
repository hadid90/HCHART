//! Small shared controls.
use crate::drawings::{rgba, Drawing, Tool};
use crate::theme::Palette;
use crate::touch::{self, touch};
use eframe::egui::{self, pos2, vec2, Color32, Id, Popup, PopupCloseBehavior, RichText, Sense, Stroke, Ui};
use egui_phosphor::regular as ic;

pub fn icon_button(ui: &mut Ui, icon: &str, size: f32, tip: &str, on: bool) -> egui::Response {
    let side = if touch() { (size + 12.0).max(36.0) } else { size + 6.0 };
    let (r, resp) = ui.allocate_exact_size(vec2(side, side), Sense::click());
    let v = ui.visuals();
    if on {
        ui.painter().rect_filled(r, 4.0, v.selection.bg_fill);
    } else if resp.hovered() && (!touch() || resp.is_pointer_button_down_on()) {
        ui.painter().rect_filled(r, 4.0, v.faint_bg_color);
    }
    let col = if on {
        v.selection.stroke.color
    } else if resp.hovered() {
        v.text_color()
    } else {
        v.text_color().gamma_multiply(0.7)
    };
    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, icon, egui::FontId::proportional(size), col);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip));
    resp.on_hover_text(tip)
}

#[rustfmt::skip]
const PRESETS: [[u8; 3]; 24] = [
    [255, 255, 255], [178, 181, 190], [120, 123, 134], [54, 58, 69], [19, 23, 34], [0, 0, 0], [121, 85, 72], [96, 125, 139],
    [242, 54, 69], [255, 152, 0], [255, 235, 59], [76, 175, 80], [8, 153, 129], [0, 188, 212], [41, 98, 255], [156, 39, 176],
    [255, 138, 128], [255, 204, 128], [255, 245, 157], [165, 214, 167], [128, 203, 196], [128, 222, 234], [144, 191, 249], [233, 30, 99],
];

/// A swatch that opens preset colours, a full picker and opacity. Returns true when changed.
pub fn color_button(ui: &mut Ui, id: Id, c: &mut [u8; 4]) -> bool {
    let (r, resp) = ui.allocate_exact_size(if touch() { vec2(44.0, 34.0) } else { vec2(22.0, 18.0) }, Sense::click());
    let q = r.shrink2(vec2(1.0, 1.0));
    egui::color_picker::show_color_at(ui.painter(), rgba(*c), q);
    let edge = if resp.hovered() { ui.visuals().selection.bg_fill } else { ui.visuals().window_stroke.color };
    ui.painter().rect_stroke(q, 3.0, Stroke::new(1.0_f32, edge), egui::StrokeKind::Outside);
    let resp = resp.on_hover_text("Color");
    let mut changed = false;
    let side = if touch() { 38.0 } else { 21.0 };
    let pick = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        for row in PRESETS.chunks(8) {
            ui.horizontal(|ui| {
                for p in row {
                    let (r, resp) = ui.allocate_exact_size(vec2(side, side), Sense::click());
                    ui.painter().rect_filled(r, 4.0, Color32::from_rgb(p[0], p[1], p[2]));
                    let s = if c[..3] == p[..] || resp.hovered() {
                        Stroke::new(2.0_f32, ui.visuals().selection.bg_fill)
                    } else {
                        Stroke::new(1.0_f32, ui.visuals().window_stroke.color)
                    };
                    ui.painter().rect_stroke(r, 4.0, s, egui::StrokeKind::Inside);
                    if resp.clicked() {
                        c[..3].copy_from_slice(p);
                        c[3] = c[3].max(20);
                        changed = true;
                    }
                }
            });
        }
        ui.horizontal(|ui| {
            ui.label("Opacity");
            let mut o = c[3] as f32 / 2.55;
            if ui.add(egui::Slider::new(&mut o, 0.0..=100.0).fixed_decimals(0).suffix("%")).changed() {
                c[3] = (o * 2.55).round() as u8;
                changed = true;
            }
        });
        ui.collapsing("More colors", |ui| {
            let mut x = Color32::from_rgb(c[0], c[1], c[2]);
            if egui::color_picker::color_picker_color32(ui, &mut x, egui::color_picker::Alpha::Opaque) {
                c[..3].copy_from_slice(&[x.r(), x.g(), x.b()]);
                changed = true;
            }
        });
    };
    if touch() {
        touch::menu(&resp, "Color", true, |ui| {
            ui.with_layout(egui::Layout::top_down(egui::Align::LEFT), pick);
        });
    } else {
        Popup::from_toggle_button_response(&resp).id(id.with("pop")).close_behavior(PopupCloseBehavior::CloseOnClickOutside).show(pick);
    }
    changed
}

/// A menu of line samples. `draw` paints one sample.
fn sample_menu<T: PartialEq + Copy>(ui: &mut Ui, tip: &str, value: &mut T, all: &[T], draw: impl Fn(&egui::Painter, egui::Rect, T, Color32)) {
    let (r, resp) = ui.allocate_exact_size(if touch() { vec2(48.0, 36.0) } else { vec2(34.0, 22.0) }, Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(r, 4.0, ui.visuals().faint_bg_color);
    }
    draw(ui.painter(), r.shrink2(vec2(6.0, 0.0)), *value, ui.visuals().text_color());
    let resp = resp.on_hover_text(tip);
    touch::menu(&resp, tip, false, |ui| {
        for v in all {
            let size = if touch() { vec2(ui.available_width(), 44.0) } else { vec2(90.0, 22.0) };
            let (r, resp) = ui.allocate_exact_size(size, Sense::click());
            let on = v == value;
            if on || resp.hovered() {
                ui.painter().rect_filled(r, 4.0, if on { ui.visuals().selection.bg_fill } else { ui.visuals().faint_bg_color });
            }
            draw(ui.painter(), r.shrink2(vec2(10.0, 0.0)), *v, if on { ui.visuals().selection.stroke.color } else { ui.visuals().text_color() });
            if resp.clicked() {
                *value = *v;
            }
        }
    });
}

pub fn width_menu(ui: &mut Ui, w: &mut f32) {
    sample_menu(ui, "Thickness", w, &[1.0, 1.5, 2.0, 3.0, 4.0, 6.0, 8.0], |p, r, w, c| {
        p.hline(r.x_range(), r.center().y, Stroke::new(w, c));
    });
}

pub enum BarAction {
    Delete,
    Clone,
    /// Type in the text again.
    Write,
}

fn note_bar(ui: &mut Ui, d: &mut Drawing) {
    let n = &mut d.note;
    if touch() {
        let mut size = n.size as f64;
        touch::number(ui, &mut size, 8.0..=120.0, 2.0);
        n.size = size as f32;
    } else {
        ui.add(egui::DragValue::new(&mut n.size).range(8.0..=120.0).speed(0.3).max_decimals(0)).on_hover_text("Size: drag, or click and type");
    }
    for (on, icon, tip) in [(&mut n.bold, ic::TEXT_B, "Bold"), (&mut n.italic, ic::TEXT_ITALIC, "Italic"), (&mut n.underline, ic::TEXT_UNDERLINE, "Underline"), (&mut n.strike, ic::TEXT_STRIKETHROUGH, "Strikethrough")] {
        if icon_button(ui, icon, 16.0, tip, *on).clicked() {
            *on = !*on;
        }
    }
    let icon = [ic::TEXT_ALIGN_LEFT, ic::TEXT_ALIGN_CENTER, ic::TEXT_ALIGN_RIGHT][n.align.min(2) as usize];
    if icon_button(ui, icon, 16.0, "Align left, center or right", false).clicked() {
        n.align = (n.align + 1) % 3;
    }
    if icon_button(ui, ic::PAINT_BUCKET, 16.0, "Background", n.back.is_some()).clicked() {
        n.back = if n.back.is_some() { None } else { Some([41, 98, 255, 70]) };
    }
    if let Some(c) = &mut n.back {
        color_button(ui, Id::new("note-back"), c);
    }
    if icon_button(ui, ic::SQUARE, 16.0, "Border", n.border).clicked() {
        n.border = !n.border;
    }
}

/// Colour, thickness and the other options of a drawing.
pub fn look_bar(ui: &mut Ui, pal: &Palette, d: &mut Drawing, editing: bool) -> Option<BarAction> {
    let mut act = None;
    let frame = egui::Frame::new().fill(pal.solid).stroke(Stroke::new(1.0_f32, pal.border)).corner_radius(8).inner_margin(egui::Margin::symmetric(8, 5));
    frame.show(ui, |ui| {
        // One row where it fits. Phones leave out the name for that.
        ui.set_max_width((ui.ctx().content_rect().width() - 40.0).min(600.0));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            if !touch() {
                ui.label(RichText::new(d.tool.name()).size(12.0).color(pal.muted));
            }
            color_button(ui, Id::new("look-color"), &mut d.look.color);
            if d.tool == Tool::Text {
                note_bar(ui, d);
                if editing && icon_button(ui, ic::PENCIL_SIMPLE, 16.0, "Edit the words (double-click)", false).clicked() {
                    act = Some(BarAction::Write);
                }
            } else {
                width_menu(ui, &mut d.look.width);
                sample_menu(ui, "Line style", &mut d.look.dash, &[0, 1, 2], |p, r, s, c| {
                crate::drawings::stroke_path(p, &[pos2(r.left(), r.center().y), pos2(r.right(), r.center().y)], Stroke::new(2.0_f32, c), s);
                });
            }
            if d.tool.has_fill() && icon_button(ui, ic::PAINT_BUCKET, 16.0, "Fill", d.look.fill).clicked() {
                d.look.fill = !d.look.fill;
            }
            if !editing {
                return;
            }
            if d.tool == Tool::HLine && icon_button(ui, ic::BELL, 16.0, "Alert me when price crosses this line", d.alert).clicked() {
                d.alert = !d.alert;
            }
            let (icon, tip) = if d.locked { (ic::LOCK, "Unlock") } else { (ic::LOCK_OPEN, "Lock in place") };
            if icon_button(ui, icon, 16.0, tip, d.locked).clicked() {
                d.locked = !d.locked;
            }
            if icon_button(ui, ic::COPY, 16.0, "Duplicate", false).clicked() {
                act = Some(BarAction::Clone);
            }
            if icon_button(ui, ic::TRASH, 16.0, "Delete (Del)", false).clicked() {
                act = Some(BarAction::Delete);
            }
        });
    });
    act
}
