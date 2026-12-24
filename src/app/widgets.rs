//! Reusable UI widgets shared by the main window, docks, settings and (next) the floating bar.

use eframe::egui::{self, Align2, Button, Color32, ComboBox, CornerRadius, FontId, Rect, RichText, Sense, Stroke, pos2, vec2};

use crate::config::MAX_VOLUME;
use crate::i18n::tr;
use super::theme::*;

pub(super) const VOLUME_HANDLE_RADIUS: f32 = 7.0;

/// A mixer volume slider `width` wide: 100 % in the middle, up to +12 dB for a quiet source, with
/// a mark at 100 %. Drawn here rather than with egui's slider, which jumps to any click: this one
/// moves only when dragged by its handle, so a stray click changes nothing, and a double click
/// goes back to 100 %. Only the handle lights up, under the pointer or dragged; the cursor stays
/// the same. With focus (Tab) the arrow keys step it. Whether it changed.
pub(super) fn volume_slider(ui: &mut egui::Ui, volume: &mut f32, muted: bool, width: f32) -> bool {
    const STEP: f32 = 0.05;
    let old = *volume;
    let (rect, mut response) = ui.allocate_exact_size(vec2(width, ui.spacing().interact_size.y), egui::Sense::click_and_drag());
    let radius = VOLUME_HANDLE_RADIUS;
    let track = rect.left() + radius..=rect.right() - radius;
    let handle_x = |v: f32| egui::remap_clamp(v, 0.0..=MAX_VOLUME, track.clone());

    // Where the handle was taken, from its center, kept for the drag; none if taken beside it.
    let grab_id = response.id.with("grab");
    if response.drag_started() {
        let offset = ui.input(|i| i.pointer.press_origin()).map(|p| p.x - handle_x(old)).filter(|o| o.abs() <= radius + 2.0);
        ui.data_mut(|d| d.insert_temp(grab_id, offset));
    }
    let grab = ui.data(|d| d.get_temp::<Option<f32>>(grab_id)).flatten().filter(|_| response.dragged());
    if let (Some(offset), Some(p)) = (grab, response.interact_pointer_pos()) {
        *volume = egui::remap_clamp(p.x - offset, track.clone(), 0.0..=MAX_VOLUME);
    }
    if response.drag_stopped() {
        ui.data_mut(|d| d.remove::<Option<f32>>(grab_id));
    }
    if response.double_clicked() {
        *volume = 1.0;
    }
    if response.has_focus() {
        // The arrows step the volume instead of moving the focus.
        let filter = egui::EventFilter { horizontal_arrows: true, ..Default::default() };
        ui.memory_mut(|m| m.set_focus_lock_filter(response.id, filter));
        let steps = ui.input(|i| i.num_presses(egui::Key::ArrowRight) as f32 - i.num_presses(egui::Key::ArrowLeft) as f32);
        if steps != 0.0 {
            // On whole steps, so that 100 % stays exactly 100 %.
            *volume = ((*volume / STEP).round() + steps).clamp(0.0, MAX_VOLUME / STEP) * STEP;
        }
    }
    if *volume != old {
        response.mark_changed();
    }
    response.widget_info(|| egui::WidgetInfo::slider(true, f64::from(*volume), ""));

    let x = handle_x(*volume);
    let on_handle = response.hover_pos().is_some_and(|p| (p.x - x).abs() <= radius + 2.0);
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let corner = ui.visuals().widgets.inactive.corner_radius;
        let y = rect.center().y;
        // The mark first, so it shows above and below the rail and the handle covers it.
        painter.line_segment([pos2(rect.center().x, y - radius), pos2(rect.center().x, y + radius)], Stroke::new(1.0, HAIRLINE_STRONG));
        let rail_radius = ui.spacing().slider_rail_height / 2.0;
        let rail = Rect::from_min_max(pos2(rect.left(), y - rail_radius), pos2(rect.right(), y + rail_radius));
        painter.rect_filled(rail, corner, BASE);
        painter.rect_stroke(rail, corner, Stroke::new(1.0, HAIRLINE), egui::StrokeKind::Outside);
        painter.rect_filled(Rect::from_min_max(rail.min, pos2(x, rail.max.y)), corner, if muted { TEXT_FAINT } else { ACCENT });
        let lit = grab.is_some() || on_handle || response.has_focus();
        let (fill, stroke, grow) = if lit { (TEXT, Stroke::new(1.5, ACCENT_BRIGHT), 1.0) } else { (TEXT, Stroke::new(1.0, BASE), 0.0) };
        painter.circle(pos2(x, y), radius + grow, fill, stroke);
    }
    *volume != old
}


/// A page in the Settings sidebar: the open one on the overlay tone with the accent bar.
pub(super) fn settings_nav_item(ui: &mut egui::Ui, name: &str, selected: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(130.0, 28.0), Sense::click());
    if selected {
        ui.painter().rect_filled(rect, 2, SELECTED);
        paint_row(ui, Rect::from_min_size(rect.min, vec2(3.0, rect.height())), true, false);
    } else if response.hovered() {
        ui.painter().rect_filled(rect, 2, RAISED);
    }
    let color = if selected { TEXT } else { TEXT_SECONDARY };
    let galley = ui.painter().layout_no_wrap(name.to_owned(), egui::TextStyle::Button.resolve(ui.style()), color);
    ui.painter().galley(pos2(rect.left() + 12.0, rect.center().y - galley.size().y / 2.0), galley, color);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, selected, name));
    response
}

/// A row of the Sources list that cannot be selected (an application's audio): it only answers
/// right-clicks.
pub(super) fn list_row(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let response = select_row(ui, text, false, 26.0, TEXT);
    response.on_hover_text(format!("{text}\n{}", tr!("Clic derecho para ver sus opciones", "Right-click for its options")))
}

/// Stereo volume meter, read like an instrument: two bars with dimmed colour zones, peak hold,
/// reference marks at -20 and -9 dB and a 0 dB line, and the dB scale under them.
pub(super) fn meter(ui: &mut egui::Ui, db: [f32; 2], peak_db: [f32; 2], muted: bool) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 20.0), Sense::hover());
    let bars_top = rect.top();
    let bar_h = 4.0;
    let gap = 1.0;
    let bars_bottom = bars_top + bar_h * 2.0 + gap;
    let painter = ui.painter();
    let x_of = |db: f32| rect.left() + width * ((db + 60.0) / 60.0).clamp(0.0, 1.0);
    let zones = if muted {
        [(-60.0, -20.0, RAISED, TEXT_FAINT), (-20.0, -9.0, RAISED, TEXT_FAINT), (-9.0, 0.0, RAISED, TEXT_FAINT)]
    } else {
        [(-60.0, -20.0, GREEN_DIM, GREEN), (-20.0, -9.0, AMBER_WASH, AMBER), (-9.0, 0.0, RED_WASH, RED)]
    };
    for ch in 0..2 {
        let y0 = bars_top + ch as f32 * (bar_h + gap);
        let bar = Rect::from_min_size(pos2(rect.left(), y0), vec2(width, bar_h));
        let level = x_of(db[ch]);
        for (from, to, dim, lit) in zones {
            // A pixel between zones, as on a hardware meter's segments.
            let zone = Rect::from_x_y_ranges(x_of(from)..=x_of(to) - 1.0, bar.y_range());
            painter.rect_filled(zone, 1, dim);
            if level > zone.left() {
                painter.rect_filled(Rect::from_x_y_ranges(zone.left()..=level.min(zone.right()), bar.y_range()), 1, lit);
            }
        }
        if !muted && peak_db[ch] > -60.0 {
            let px = x_of(peak_db[ch]).clamp(bar.left() + 1.0, bar.right() - 1.0);
            let peak_color = if peak_db[ch] >= -9.0 {
                RED
            } else if peak_db[ch] >= -20.0 {
                AMBER
            } else {
                GREEN
            };
            painter.line_segment([pos2(px, bar.top()), pos2(px, bar.bottom())], Stroke::new(2.0, peak_color));
        }
    }
    // The zones' edges run through both bars and the scale; 0 dB is the brightest.
    for (mark, color) in [(-20.0, HAIRLINE_STRONG), (-9.0, HAIRLINE_STRONG), (0.0, TEXT_SECONDARY)] {
        let x = x_of(mark) - if mark == 0.0 { 0.5 } else { 0.0 };
        painter.line_segment([pos2(x, bars_top - 1.0), pos2(x, bars_bottom + 3.0)], Stroke::new(1.0, color));
    }
    for tick in [-60, -50, -40, -30, -20, -10, 0] {
        let x = x_of(tick as f32);
        painter.line_segment([pos2(x, bars_bottom + 1.0), pos2(x, bars_bottom + 3.0)], Stroke::new(1.0, TEXT_FAINT));
        let align = match tick {
            -60 => Align2::LEFT_TOP,
            0 => Align2::RIGHT_TOP,
            _ => Align2::CENTER_TOP,
        };
        painter.text(pos2(x, bars_bottom + 3.0), align, tick.to_string(), FontId::monospace(8.5), TEXT_SECONDARY);
    }
}

#[derive(Clone, Copy)]
pub(super) enum Icon {
    Record,
    Pause,
    Play,
    Save,
}

/// Draws an icon centred on `c`; drawn with shapes because the bundled fonts lack these glyphs.
pub(super) fn paint_icon(painter: &egui::Painter, icon: Icon, c: egui::Pos2, s: f32, color: Color32) {
    match icon {
        Icon::Record => {
            painter.circle_filled(c, s * 0.8, color);
        }
        Icon::Pause => {
            let bar = vec2(s * 0.55, s * 1.8);
            painter.rect_filled(Rect::from_center_size(c - vec2(s * 0.45, 0.0), bar), 1.0, color);
            painter.rect_filled(Rect::from_center_size(c + vec2(s * 0.45, 0.0), bar), 1.0, color);
        }
        Icon::Play => {
            let pts = vec![c + vec2(-s * 0.7, -s), c + vec2(-s * 0.7, s), c + vec2(s, 0.0)];
            painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        Icon::Save => {
            // A downward arrow onto a tray.
            let stroke = Stroke::new(1.6, color);
            painter.line_segment([c + vec2(0.0, -s), c + vec2(0.0, s * 0.35)], stroke);
            let head = vec![c + vec2(-s * 0.55, -s * 0.05), c + vec2(s * 0.55, -s * 0.05), c + vec2(0.0, s * 0.55)];
            painter.add(egui::Shape::convex_polygon(head, color, Stroke::NONE));
            painter.line_segment([c + vec2(-s, s), c + vec2(s, s)], stroke);
        }
    }
}

/// Square button with a drawn icon (the pause button next to tr!("Detener Grabación", "Stop Recording")).
pub(super) fn icon_button(ui: &mut egui::Ui, icon: Icon, size: f32, enabled: bool, checked: bool) -> egui::Response {
    let button = Button::new("").min_size(vec2(size, size));
    let response = if checked { toned(ui, Tone::Primary, |ui| ui.add_enabled(enabled, button)) } else { ui.add_enabled(enabled, button) };
    let color = match (enabled, checked) {
        (false, _) => TEXT_FAINT,
        (true, true) => ON_FILL,
        (true, false) => TEXT,
    };
    paint_icon(ui.painter(), icon, response.rect.center(), 6.0, color);
    response
}

/// A dot before a button's centred text, saying what runs (red: recording, teal: the replay
/// buffer); left out when the text leaves it no room.
pub(super) fn status_dot(ui: &egui::Ui, button: &egui::Response, text: &str, color: Color32) {
    let text_width = button_width(ui, text) - 2.0 * ui.spacing().button_padding.x;
    let room = (button.rect.width() - text_width) / 2.0;
    if room >= 22.0 {
        let c = pos2(button.rect.center().x - text_width / 2.0 - 10.0, button.rect.center().y);
        ui.painter().circle_filled(c, 3.5, color);
    }
}

/// Speaker button that turns red with a cross when muted.
pub(super) fn mute_button(ui: &mut egui::Ui, muted: bool) -> egui::Response {
    let button = Button::new("").min_size(vec2(28.0, 22.0)).corner_radius(CornerRadius::same(4));
    // Muted stays red whatever the pointer does: it is a state, not a hover.
    let response = ui.add(if muted { button.fill(RED_WASH).stroke(Stroke::new(1.0, TALLY_RED_PRESSED)) } else { button });
    let c = response.rect.center() - vec2(2.5, 0.0);
    let color = if muted { RED } else { TEXT };
    let painter = ui.painter();

    // Rounded speaker base + tapered cone.
    painter.rect_filled(Rect::from_min_max(c + vec2(-6.5, -2.8), c + vec2(-2.8, 2.8)), CornerRadius::same(1), color);
    let cone = vec![
        c + vec2(-3.2, -2.8),
        c + vec2(1.4, -6.2),
        c + vec2(2.0, -5.8),
        c + vec2(2.0, 5.8),
        c + vec2(1.4, 6.2),
        c + vec2(-3.2, 2.8),
    ];
    painter.add(egui::Shape::convex_polygon(cone, color, Stroke::NONE));

    if muted {
        let stroke = Stroke::new(1.8, color);
        painter.line_segment([c + vec2(5.0, -3.0), c + vec2(10.5, 3.0)], stroke);
        painter.line_segment([c + vec2(10.5, -3.0), c + vec2(5.0, 3.0)], stroke);
    } else {
        let stroke = Stroke::new(1.5, color);
        let arc_origin = c + vec2(2.2, 0.0);
        for (radius, max_angle) in [(3.6f32, 0.72f32), (6.6f32, 0.82f32)] {
            const STEPS: usize = 12;
            let pts: Vec<egui::Pos2> = (0..=STEPS)
                .map(|i| {
                    let t = i as f32 / STEPS as f32;
                    let a = -max_angle + 2.0 * max_angle * t;
                    arc_origin + vec2(a.cos() * radius, a.sin() * radius)
                })
                .collect();
            painter.add(egui::Shape::line(pts, stroke));
        }
    }
    response
}

/// A timer and its icon in the status bar; `None` while nothing runs.
pub(super) fn status_icon(ui: &mut egui::Ui, icon: Icon, color: Option<Color32>, text: &str) {
    ui.label(telemetry(text.to_owned(), if color.is_some() { TEXT } else { TEXT_FAINT }));
    let (rect, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
    paint_icon(ui.painter(), icon, rect.center(), 5.0, color.unwrap_or(TEXT_FAINT));
}

/// A figure that changes (a time, a rate, a percentage): monospaced, so its digits stay put.
pub(super) fn telemetry(text: impl Into<String>, color: Color32) -> RichText {
    RichText::new(text.into()).monospace().color(color)
}

/// The dot between two figures of the status bar.
pub(super) fn separator_dot(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(3.0, 10.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), 1.2, TEXT_FAINT);
}

pub(super) fn combo<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    id: &str,
    value: &mut T,
    options: &[T],
    label: impl Fn(T) -> String,
    width: f32,
) {
    ComboBox::from_id_salt(id).width(fit(ui, width, 0.0)).selected_text(label(*value)).show_ui(ui, |ui| {
        for &option in options {
            ui.selectable_value(value, option, label(option));
        }
    });
}

/// `wanted` wide, or less when the row has no room for it and for `then` after it: a long label
/// in some languages must not widen the Settings dialog.
pub(super) fn fit(ui: &egui::Ui, wanted: f32, then: f32) -> f32 {
    let room = ui.available_width() - if then > 0.0 { then + ui.spacing().item_spacing.x } else { 0.0 };
    wanted.min(room).max(0.0)
}

/// How wide a button with `text` is.
pub(super) fn button_width(ui: &egui::Ui, text: &str) -> f32 {
    let galley = egui::WidgetText::from(text).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Button);
    galley.size().x + 2.0 * ui.spacing().button_padding.x
}

