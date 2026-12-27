//! Controls for fingers: full pages, sheets that rise from the bottom edge, and large rows. Phones
//! use them wherever a computer shows a small window or menu.
use crate::phone::gloss;
use crate::theme::Palette;
use crate::widgets::icon_button;
use eframe::egui::{self, pos2, vec2, Align, Align2, Area, Color32, CornerRadius, FontId, Id, Order, Popup, Rect, RichText, Sense, Shape, Ui, UiBuilder};
use egui_phosphor::regular as ic;
use std::sync::atomic::{AtomicBool, Ordering};

static TOUCH: AtomicBool = AtomicBool::new(false);

/// Whether this frame is laid out for fingers.
pub fn touch() -> bool {
    TOUCH.load(Ordering::Relaxed)
}

/// Called once per frame, with the part of the screen that system bars and the keyboard leave free.
pub fn begin(ctx: &egui::Context, on: bool, room: Rect, pal: Palette) {
    ctx.data_mut(|d| {
        d.insert_temp(Id::new("room"), room);
        d.insert_temp(Id::new("pal"), pal);
    });
    if TOUCH.swap(on, Ordering::Relaxed) != on {
        // A long press answers as fast as elsewhere on Android.
        ctx.options_mut(|o| o.input_options.max_click_duration = if on { 0.45 } else { 0.8 });
    }
}

/// What is known about the on-screen keyboard.
#[derive(Clone, Copy, Default)]
struct Keys {
    /// The text field in use, and when it last said so.
    field: Option<(egui::output::IMEOutput, f64)>,
    tap: Option<(egui::Pos2, f64)>,
    away: bool,
}

/// Keeps the on-screen keyboard in step with the text field in use. egui asks for it only once,
/// when a field is entered, so a keyboard that went away would never come back. Here every tap in
/// the field asks again, and a field that is missing for a moment does not put the keyboard away.
/// Called at the end of a frame.
pub fn keyboard(ctx: &egui::Context, show: impl Fn(bool)) {
    let id = Id::new("keyboard");
    let mut k: Keys = ctx.data(|d| d.get_temp(id)).unwrap_or_default();
    let (now, tap, focused) = ctx.input(|i| (i.time, i.pointer.any_click().then(|| i.pointer.interact_pos()).flatten(), i.focused));
    if let Some(p) = tap {
        k.tap = Some((p, now));
    }
    match (ctx.output(|o| o.ime), k.field) {
        (Some(f), old) => {
            // A tap can count a frame before the field takes it.
            let tapped = k.tap.is_some_and(|(p, t)| now - t < 0.3 && f.rect.expand(14.0).contains(p));
            if old.is_none() || tapped || (k.away && focused) {
                k.tap = None;
                show(true);
            }
            k.field = Some((f, now));
        }
        (None, Some((f, t))) if now - t < 0.25 => {
            ctx.output_mut(|o| o.ime = Some(f));
            ctx.request_repaint_after_secs(0.05);
        }
        (None, Some(_)) => {
            k.field = None;
            show(false);
        }
        (None, None) => {}
    }
    k.away = !focused;
    ctx.data_mut(|d| d.insert_temp(id, k));
}

fn room(ctx: &egui::Context) -> Rect {
    ctx.data(|d| d.get_temp(Id::new("room"))).unwrap_or_else(|| ctx.content_rect())
}

/// The colours, if the app has its glass look.
fn glass(ctx: &egui::Context) -> Option<Palette> {
    ctx.data(|d| d.get_temp::<Palette>(Id::new("pal"))).filter(|p| p.glass)
}

/// `x` on a computer; on a phone the page around it scrolls, so there is no limit.
pub fn tall(x: f32) -> f32 {
    if touch() { f32::INFINITY } else { x }
}

/// Sizes that suit a finger.
fn roomy(ui: &mut Ui) {
    let glass = glass(ui.ctx());
    let s = ui.style_mut();
    if let Some(pal) = glass {
        // Fields and boxes let the backdrop through as well.
        s.visuals.extreme_bg_color = if pal.dark { Color32::from_black_alpha(80) } else { Color32::from_white_alpha(170) };
        s.visuals.widgets.inactive.bg_fill = if pal.dark { Color32::from_white_alpha(45) } else { Color32::from_black_alpha(35) };
    }
    s.spacing.item_spacing = vec2(8.0, 8.0);
    s.spacing.button_padding = vec2(14.0, 10.0);
    s.spacing.interact_size = vec2(44.0, 44.0);
    s.spacing.icon_width = 24.0;
    s.spacing.icon_width_inner = 14.0;
    s.spacing.icon_spacing = 10.0;
    s.spacing.slider_width = 170.0;
    for (k, size) in [(egui::TextStyle::Body, 15.5), (egui::TextStyle::Button, 15.5), (egui::TextStyle::Small, 13.0)] {
        s.text_styles.insert(k, FontId::proportional(size));
    }
}

/// Runs `add` and tells whether it asked to be closed.
fn closable(ui: &mut Ui, add: impl FnOnce(&mut Ui)) -> bool {
    ui.scope_builder(UiBuilder::new().closable(), |ui| {
        roomy(ui);
        add(ui);
        ui.should_close()
    })
    .inner
}

/// A page over everything, with a way back at the top. Returns false once it should go.
pub fn page(ctx: &egui::Context, id: Id, title: &str, scroll: bool, add: impl FnOnce(&mut Ui)) -> bool {
    let (full, room) = (ctx.viewport_rect(), room(ctx));
    let mut open = true;
    Area::new(id).order(Order::Foreground).fixed_pos(full.min).constrain(false).fade_in(false).show(ctx, |ui| {
        ui.allocate_rect(full, Sense::click_and_drag());
        let glass = glass(ctx);
        match glass {
            Some(pal) => pal.backdrop(ui.painter(), full, full, 0.0, false),
            None => _ = ui.painter().rect_filled(full, 0.0, ui.visuals().window_fill.to_opaque()),
        }
        ui.scope_builder(UiBuilder::new().max_rect(room.shrink2(vec2(14.0, 6.0))), |ui| {
            ui.set_clip_rect(room);
            ui.horizontal(|ui| {
                open = !icon_button(ui, ic::ARROW_LEFT, 24.0, "Back", false).clicked();
                ui.add_space(4.0);
                ui.add(egui::Label::new(RichText::new(title).size(20.0).strong()).truncate());
            });
            ui.add_space(6.0);
            if let Some(pal) = glass {
                // One pane of glass holds the page.
                let r = ui.available_rect_before_wrap().expand2(vec2(8.0, 0.0));
                ui.painter().rect(r, 14.0, pal.panel, egui::Stroke::new(1.0_f32, pal.border), egui::StrokeKind::Inside);
                gloss(ui.painter(), r.shrink2(vec2(16.0, 0.0)), 0.35);
                ui.add_space(8.0);
            }
            let close = if scroll {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    let close = closable(ui, add);
                    ui.add_space(20.0);
                    close
                }).inner
            } else {
                closable(ui, add)
            };
            open &= !close;
        });
    });
    open
}

/// A sheet at the bottom edge, above the keyboard. `part` is how much of the height it may take.
/// With `dim`, everything else goes dark and a tap there closes it; without, the rest stays usable.
/// Returns false once it should go.
pub fn sheet(ctx: &egui::Context, id: Id, title: &str, dim: bool, part: f32, add: impl FnOnce(&mut Ui)) -> bool {
    let (full, room) = (ctx.viewport_rect(), room(ctx));
    let width = room.width().min(560.0);
    let left = room.center().x - width / 2.0;
    let known: Option<f32> = ctx.data(|d| d.get_temp(id));
    let most = room.height() * part;
    let height = known.unwrap_or(most).min(most);
    let body = Rect::from_min_max(pos2(left, room.bottom() - height), pos2(left + width, full.bottom()));
    let all = if dim { full } else { body };
    let mut open = true;
    let glass = glass(ctx);
    Area::new(id).order(Order::Foreground).fixed_pos(all.min).constrain(false).show(ctx, |ui| {
        if known.is_none() {
            // The first pass only finds out how high the sheet is.
            ui.set_invisible();
            ctx.request_discard("height of a sheet");
        }
        let back = ui.allocate_rect(all, Sense::click_and_drag());
        if dim {
            ui.painter().rect_filled(full, 0.0, Color32::from_black_alpha(if glass.is_some() { 105 } else { 140 }));
            open &= !back.clicked();
        }
        ui.interact(body, id.with("body"), Sense::click_and_drag());
        let top = CornerRadius { nw: 18, ne: 18, sw: 0, se: 0 };
        let edge = ui.visuals().window_stroke;
        match glass {
            Some(pal) => pal.backdrop(ui.painter(), full, body, 18.0, true),
            None => _ = ui.painter().add(Shape::rect_filled(body, top, ui.visuals().window_fill.to_opaque())),
        }
        ui.painter().rect_stroke(body, top, edge, egui::StrokeKind::Middle);
        if glass.is_some() {
            gloss(ui.painter(), body.shrink2(vec2(18.0, 0.0)), 0.6);
        }
        let inside = Rect::from_min_max(body.min + vec2(14.0, 0.0), pos2(body.right() - 14.0, body.top() + most));
        let used = ui.scope_builder(UiBuilder::new().max_rect(inside), |ui| {
            let (h, _) = ui.allocate_exact_size(vec2(ui.available_width(), 50.0), Sense::hover());
            let x = Rect::from_min_max(pos2(h.right() - 40.0, h.top() + 8.0), pos2(h.right() + 4.0, h.bottom()));
            // Pulling the top down closes the sheet too.
            let grab = ui.interact(h, id.with("grab"), Sense::drag());
            open &= !grab.total_drag_delta().is_some_and(|d| d.y > 50.0);
            let muted = ui.visuals().text_color().gamma_multiply(0.6);
            ui.painter().rect_filled(Rect::from_center_size(pos2(h.center().x, h.top() + 8.0), vec2(36.0, 4.0)), 2.0, muted.gamma_multiply(0.6));
            let g = crate::market::clip(ui, title, 17.0, h.width() - 48.0, 1, ui.visuals().text_color());
            ui.painter().galley(pos2(h.left() + 2.0, h.top() + 30.0 - g.size().y / 2.0), g, muted);
            let resp = ui.interact(x, id.with("x"), Sense::click());
            ui.painter().text(x.center(), Align2::CENTER_CENTER, ic::X, FontId::proportional(20.0), muted);
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Close"));
            open &= !resp.clicked();
            let list = egui::ScrollArea::vertical().id_salt(id.with("scroll")).max_height((most - 62.0).max(60.0)).auto_shrink([false, true]);
            open &= !list.show(ui, |ui| closable(ui, add)).inner;
        });
        let now = (used.response.rect.height() + 12.0).min(most);
        if (now - height).abs() > 0.5 || known.is_none() {
            ctx.data_mut(|d| d.insert_temp(id, now));
            ctx.request_repaint();
        }
    });
    if !open {
        ctx.data_mut(|d| d.remove::<f32>(id));
    }
    open
}

/// What a button opens: a menu, or on a phone a sheet. With `stay`, taps inside leave it open.
pub fn menu(resp: &egui::Response, title: &str, stay: bool, add: impl FnOnce(&mut Ui)) {
    if !touch() {
        let how = if stay { egui::PopupCloseBehavior::CloseOnClickOutside } else { egui::PopupCloseBehavior::CloseOnClick };
        Popup::menu(resp).close_behavior(how).show(add);
        return;
    }
    let (ctx, id) = (&resp.ctx, resp.id.with("sheet"));
    if resp.clicked() {
        Popup::open_id(ctx, id);
    }
    if !Popup::is_id_open(ctx, id) {
        return;
    }
    // It counts as a popup, so that the Back button closes it first.
    #[expect(deprecated)]
    ctx.memory_mut(|m| m.keep_popup_open(id));
    let mut hit = false;
    let open = sheet(ctx, id, title, true, 0.8, |ui| {
        ui.with_layout(egui::Layout::top_down_justified(Align::LEFT), |ui| {
            add(ui);
            hit = ui.input(|i| i.pointer.any_click() && i.pointer.interact_pos().is_some_and(|p| ui.min_rect().contains(p)));
        });
    });
    if !open || (hit && !stay) {
        Popup::close_id(ctx, id);
    }
}

/// A button with a menu behind it.
pub fn menu_button(ui: &mut Ui, text: String, title: &str, add: impl FnOnce(&mut Ui)) {
    if touch() {
        let resp = ui.button(text);
        menu(&resp, title, false, add);
    } else {
        ui.menu_button(text, add);
    }
}

/// A part of a menu that opens on its own: to the side on a computer, below on a phone.
pub fn submenu(ui: &mut Ui, text: String, add: impl FnOnce(&mut Ui)) {
    if touch() {
        ui.label(RichText::new(text).color(ui.visuals().text_color().gamma_multiply(0.7)));
        ui.indent("submenu", |ui| ui.with_layout(egui::Layout::top_down_justified(Align::LEFT), add));
    } else {
        ui.menu_button(text, add);
    }
}

/// One of several names. Returns true when another one was chosen.
pub fn choose(ui: &mut Ui, id: impl std::hash::Hash, title: &str, v: &mut usize, all: &[&str], wide: f32) -> bool {
    let before = *v;
    let now = all.get(*v).copied().unwrap_or("Mixed");
    if touch() {
        ui.push_id(id, |ui| {
            let resp = ui.add(egui::Button::new(format!("{now}  {}", ic::CARET_DOWN)).min_size(vec2(wide, 44.0)));
            menu(&resp, title, false, |ui| {
                for (k, t) in all.iter().enumerate() {
                    if ui.add(egui::Button::selectable(*v == k, *t)).clicked() {
                        *v = k;
                    }
                }
            });
        });
    } else {
        egui::ComboBox::from_id_salt(id).selected_text(now).width(wide).show_ui(ui, |ui| {
            for (k, t) in all.iter().enumerate() {
                ui.selectable_value(v, k, *t);
            }
        });
    }
    before != *v
}

/// A number with a button on each side. A tap on the number itself types a new one. Dragging does
/// nothing, so scrolling past cannot change it.
pub fn number(ui: &mut Ui, v: &mut f64, range: std::ops::RangeInclusive<f64>, step: f64) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let size = vec2(42.0, 42.0);
        if ui.add(egui::Button::new(ic::MINUS).min_size(size)).clicked() {
            *v -= step;
        }
        let digits = if step.fract() == 0.0 { 0 } else { 2 };
        ui.add_sized([62.0, 42.0], egui::DragValue::new(v).range(range.clone()).speed(0.0).max_decimals(digits));
        if ui.add(egui::Button::new(ic::PLUS).min_size(size)).clicked() {
            *v += step;
        }
        *v = v.clamp(*range.start(), *range.end());
    });
}

/// A full-width row of a sheet with an icon.
pub fn row(ui: &mut Ui, icon: &str, text: &str, color: Color32) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 50.0), Sense::click());
    if resp.is_pointer_button_down_on() {
        ui.painter().rect_filled(r, 10.0, ui.visuals().faint_bg_color);
    }
    ui.painter().text(pos2(r.left() + 18.0, r.center().y), Align2::CENTER_CENTER, icon, FontId::proportional(22.0), color);
    ui.painter().text(pos2(r.left() + 46.0, r.center().y), Align2::LEFT_CENTER, text, FontId::proportional(16.0), color);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, text));
    resp.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn the_keyboard_follows_the_text_field() {
        let ctx = egui::Context::default();
        let asked = RefCell::new(Vec::new());
        let mut text = String::new();
        // Time, tap, whether the field is there, whether the app is in front; what is asked for.
        let mut frame = |time: f64, tap: bool, field: bool, front: bool, enter: bool| {
            let at = pos2(40.0, 20.0);
            let mut events = Vec::new();
            for pressed in if tap { &[true, false][..] } else { &[] } {
                events.push(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: *pressed, modifiers: Default::default() });
            }
            let input = egui::RawInput { time: Some(time), events, focused: front, screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(400.0, 800.0))), ..Default::default() };
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    if field {
                        let r = ui.add(egui::TextEdit::singleline(&mut text).id(Id::new("field")).margin(vec2(12.0, 12.0)));
                        if enter {
                            r.request_focus();
                        }
                    }
                });
                keyboard(ctx, |on| asked.borrow_mut().push(on));
            });
            (asked.take(), out.platform_output.ime.is_some())
        };
        frame(0.0, false, true, true, true);
        assert_eq!(frame(0.1, false, true, true, false).1, true);
        assert_eq!(frame(0.2, false, true, true, false), (vec![], true), "asks once");
        assert_eq!(frame(0.3, false, false, true, false), (vec![], true), "a short gap is nothing");
        assert_eq!(frame(0.4, false, true, true, true).0, Vec::<bool>::new());
        frame(0.5, false, true, true, false);
        assert_eq!(frame(1.0, true, true, true, false).0, vec![true], "a tap asks again");
        frame(2.0, false, true, false, false);
        assert_eq!(frame(3.0, false, true, true, false).0, vec![true], "back in the app");
        frame(3.1, false, false, true, false);
        assert_eq!(frame(3.5, false, false, true, false), (vec![false], false), "gone for good");
        assert_eq!(frame(3.6, false, false, true, false), (vec![], false));
    }
}
