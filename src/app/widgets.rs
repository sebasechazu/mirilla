//! Los controles que comparten la pantalla grande, los Ajustes y las ventanas: botones con ícono,
//! casillas, listas, campos y controles deslizantes, como los de la maqueta.
//!
//! Todos miden lo que diga `scale`: 44 de alto en el tamaño de la maqueta.

use eframe::egui::{self, Align2, Color32, ComboBox, Rect, Sense, Shape, Stroke, StrokeKind, pos2, vec2};

use super::icons::{Icon, paint_icon};
use super::theme::*;
use crate::config::MAX_VOLUME;
use crate::i18n::tr;

/// Un botón cuadrado con un ícono; `framed`, con borde, como los «+».
pub(super) fn icon_button(ui: &mut egui::Ui, icon: Icon, framed: bool, enabled: bool, tip: &str) -> egui::Response {
    icon_button_sized(ui, icon, framed, enabled, tip, 1.0)
}

/// `icon_button`, `size` veces más chico o más grande.
pub(super) fn icon_button_sized(ui: &mut egui::Ui, icon: Icon, framed: bool, enabled: bool, tip: &str, size: f32) -> egui::Response {
    let k = scale(ui) * size;
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(egui::Vec2::splat(44.0 * k), sense);
    let rect = crisp(rect);
    let on = enabled && ui.is_enabled();
    if on && (response.hovered() || response.is_pointer_button_down_on()) {
        ui.painter().rect_filled(rect, 12.0 * k, colors().raised);
    }
    if framed {
        ui.painter().rect_stroke(rect, 12.0 * k, Stroke::new(1.0, colors().border), StrokeKind::Inside);
    }
    let color = if on { colors().text } else { colors().card.lerp_to_gamma(colors().text, 0.35) };
    paint_icon(ui.painter(), icon, rect.center(), k, color);
    paint_focus(ui, &response, 12.0 * k);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, on, tip));
    response.on_hover_text(tip)
}

/// Un botón redondeado como los de la maqueta que quedan apretados: amarillo cuando `on`.
pub(super) fn pill_button(ui: &mut egui::Ui, text: &str, on: bool, size: egui::Vec2) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    paint_pill(ui, crisp(rect), &response, text, on);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), on, text));
    response
}

/// Dibuja una pastilla con su texto en el medio.
pub(super) fn paint_pill(ui: &egui::Ui, rect: Rect, response: &egui::Response, text: &str, on: bool) {
    let k = scale(ui);
    let radius = rect.height() / 2.0;
    let (font, color) = if on { (bold_font(16.0 * k), colors().ink) } else { (egui::FontId::proportional(16.0 * k), colors().text) };
    if on {
        ui.painter().rect_filled(rect, radius, colors().accent);
    } else {
        let fill = if response.hovered() { colors().raised } else { Color32::TRANSPARENT };
        ui.painter().rect(rect, radius, fill, Stroke::new(1.0, colors().border), StrokeKind::Inside);
    }
    paint_focus(ui, response, radius);
    let galley = line(ui.painter(), text, font, color, rect.width() - 24.0 * k);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, color);
}

/// Un menú de `width` de ancho (de la maqueta) que se abre con `button`.
pub(super) fn drop_menu<R>(ui: &egui::Ui, button: &egui::Response, width: f32, add: impl FnOnce(&mut egui::Ui) -> R) -> Option<R> {
    let k = scale(ui);
    let shown = egui::Popup::menu(button).width(width * k).show(|ui| {
        menu_look(ui, k * 0.86);
        add(ui)
    });
    shown.map(|shown| shown.inner)
}

/// Igual que `drop_menu`, pero abriendo hacia arriba (para que el «+» de Audio no se corte abajo).
pub(super) fn drop_menu_above<R>(ui: &egui::Ui, button: &egui::Response, width: f32, add: impl FnOnce(&mut egui::Ui) -> R) -> Option<R> {
    let k = scale(ui);
    let shown = egui::Popup::menu(button)
        .align(egui::RectAlign::TOP_END)
        .width(width * k)
        .show(|ui| {
            menu_look(ui, k * 0.86);
            add(ui)
        });
    shown.map(|shown| shown.inner)
}

/// Una opción de un menú que abre otro.
pub(super) fn submenu<R>(ui: &mut egui::Ui, text: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> Option<R> {
    let k = scale(ui);
    ui.menu_button(text, |ui| {
        menu_look(ui, k);
        add(ui)
    })
    .inner
}

/// Una ventana chica encima de la pantalla grande, que se puede mover: su título, su «×» y lo que
/// ponga `add`. Devuelve si sigue abierta.
pub(super) fn tool_window(ctx: &egui::Context, id: &str, title: &str, width: f32, add: impl FnOnce(&mut egui::Ui)) -> bool {
    let mut open = true;
    // Como la pantalla grande, un poco más apretada. `width` es de la maqueta.
    let k = (super::main_ui::main_scale(ctx.content_rect().size()) * 0.86).clamp(0.7, 1.0);
    let width = width * k;
    egui::Window::new(title)
        .id(egui::Id::unique(("mirilla window", id)))
        .title_bar(false)
        .resizable(false)
        .default_height(ctx.content_rect().height() * 0.9)
        .frame(dialog_frame(0))
        .default_pos(ctx.content_rect().center() - vec2(width / 2.0, ctx.content_rect().height() * 0.42))
        .show(ctx, |ui| {
            dress(ui, k);
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.set_width(width);
            let (bar, _) = ui.allocate_exact_size(vec2(width, 58.0 * k), Sense::hover());
            let close = Rect::from_center_size(pos2(bar.right() - 32.0 * k, bar.center().y), egui::Vec2::splat(44.0 * k));
            let name = line(ui.painter(), title, title_font(20.0 * k), colors().title, width - 84.0 * k);
            ui.painter().galley(pos2(bar.left() + 18.0 * k, bar.center().y - name.size().y / 2.0), name, colors().title);
            ui.painter().hline(bar.x_range(), bar.bottom().round() - 0.5, Stroke::new(1.0, colors().line));
            open = !ui.scope_builder(egui::UiBuilder::new().max_rect(close), |ui| icon_button(ui, Icon::Close, false, true, tr!("Cerrar", "Close")).clicked()).inner;
            egui::ScrollArea::vertical().max_height(ctx.content_rect().height() * 0.78).show(ui, |ui| {
                egui::Frame::new().inner_margin(egui::Margin::symmetric(16, 10)).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0 * k;
                    ui.set_width(ui.available_width());
                    add(ui);
                });
            });
        });
    open
}

/// Una casilla con su texto: amarilla con una tilde oscura cuando está marcada.
pub(super) fn check(ui: &mut egui::Ui, on: &mut bool, text: &str) -> egui::Response {
    let k = scale(ui);
    let enabled = ui.is_enabled();
    let font = egui::TextStyle::Body.resolve(ui.style());
    let room = (ui.available_width() - 30.0 * k).max(0.0);
    // Un texto que no entra sigue en otra línea en lugar de cortarse.
    let galley = ui.painter().layout(text.to_owned(), font, colors().text, if text_width(ui, text, egui::TextStyle::Body.resolve(ui.style())) > room { room } else { f32::INFINITY });
    let gap = if text.is_empty() { 0.0 } else { 8.0 * k };
    // En el renglón de una lista, no más alto que él.
    let height = if text.is_empty() { (44.0 * k).min(ui.max_rect().height()) } else { (44.0 * k).max(galley.size().y) };
    let (rect, mut response) = ui.allocate_exact_size(vec2(22.0 * k + gap + galley.size().x, height), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let side = (22.0 * k).round();
    let square = crisp(Rect::from_min_size(pos2(rect.left(), rect.center().y - side / 2.0), vec2(side, side)));
    let lit = enabled && response.hovered();
    if *on {
        ui.painter().rect_filled(square, 3.0 * k, if lit { colors().accent.gamma_multiply(0.9) } else { colors().accent });
        let p = |x: f32, y: f32| square.min + vec2(x, y) * (side / 22.0);
        ui.painter().add(Shape::line(vec![p(4.5, 11.5), p(9.0, 16.0), p(17.5, 6.0)], Stroke::new(3.0 * k, colors().ink)));
    } else {
        ui.painter().rect(square, 3.0 * k, colors().rail, Stroke::new(1.0, if lit { colors().accent } else { colors().rail_border }), StrokeKind::Inside);
    }
    ui.painter().galley(pos2(square.right() + gap, rect.center().y - galley.size().y / 2.0), galley, colors().text);
    paint_focus(ui, &response, 4.0 * k);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, enabled, *on, text));
    response
}

/// El alto de un renglón de las listas de Fuentes y de Audio.
pub(super) const LIST_ROW: f32 = 40.0;

/// Los colores de un campo o una lista, para lo que se dibuje adentro de `add`.
pub(super) fn field_look<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.scope(|ui| {
        let corner = egui::CornerRadius::same(whole(10.0 * scale(ui)));
        let w = &mut ui.visuals_mut().widgets;
        for (w, stroke) in [(&mut w.inactive, colors().border), (&mut w.hovered, colors().text_secondary), (&mut w.active, colors().accent), (&mut w.open, colors().accent)] {
            w.bg_fill = colors().field;
            w.weak_bg_fill = colors().field;
            w.bg_stroke = Stroke::new(1.0, stroke);
            w.corner_radius = corner;
        }
        add(ui)
    })
    .inner
}

/// Una lista para elegir, de `width` de ancho, con las opciones que ponga `options`.
pub(super) fn select<R>(ui: &mut egui::Ui, id: &str, width: f32, shown: &str, options: impl FnOnce(&mut egui::Ui) -> R) -> egui::InnerResponse<Option<R>> {
    select_sized(ui, id, vec2(width, 44.0 * scale(ui)), shown, options)
}

/// `select`, también con su alto.
pub(super) fn select_sized<R>(ui: &mut egui::Ui, id: &str, size: egui::Vec2, shown: &str, options: impl FnOnce(&mut egui::Ui) -> R) -> egui::InnerResponse<Option<R>> {
    let k = scale(ui);
    field_look(ui, |ui| {
        ui.spacing_mut().icon_width = 12.0 * k;
        ui.spacing_mut().interact_size.y = size.y;
        ui.spacing_mut().button_padding.y = 2.0 * k;
        ComboBox::from_id_salt(id)
            .width(size.x)
            .truncate()
            .selected_text(shown)
            .icon(|ui, rect, _, _| {
                let c = rect.center();
                let s = rect.width() * 0.42;
                let points = vec![c + vec2(-s, -s * 0.5), c + vec2(0.0, s * 0.5), c + vec2(s, -s * 0.5)];
                ui.painter().add(Shape::line(points, Stroke::new((rect.width() * 0.16).max(1.5), colors().text)));
            })
            .show_ui(ui, |ui| {
                menu_look(ui, k * 0.86);
                options(ui)
            })
    })
}

/// Un número en su campo.
pub(super) fn number<N: egui::emath::Numeric>(ui: &mut egui::Ui, value: &mut N, range: std::ops::RangeInclusive<N>, speed: f64) -> egui::Response {
    decimals(ui, value, range, speed, 0, 110.0)
}

/// `number`, con hasta `places` decimales y de `width` de ancho en la maqueta.
pub(super) fn decimals<N: egui::emath::Numeric>(ui: &mut egui::Ui, value: &mut N, range: std::ops::RangeInclusive<N>, speed: f64, places: usize, width: f32) -> egui::Response {
    let k = scale(ui);
    field_look(ui, |ui| {
        ui.spacing_mut().interact_size = vec2(width * k, 44.0 * k);
        let shown = move |n: f64, _: std::ops::RangeInclusive<usize>| {
            let text = format!("{n:.places$}");
            if places == 0 { text } else { text.trim_end_matches('0').trim_end_matches('.').to_owned() }
        };
        ui.add_sized(vec2(width * k, 44.0 * k), egui::DragValue::new(value).range(range).speed(speed).max_decimals(places).custom_formatter(shown))
    })
}

/// Un texto en su campo, de `width` de ancho.
pub(super) fn text_field(ui: &mut egui::Ui, text: &mut String, width: f32, hint: &str, with: impl FnOnce(egui::TextEdit<'_>) -> egui::TextEdit<'_>) -> egui::Response {
    text_field_sized(ui, text, vec2(width, 44.0 * scale(ui)), hint, with)
}

/// `text_field`, también con su alto.
pub(super) fn text_field_sized(ui: &mut egui::Ui, text: &mut String, size: egui::Vec2, hint: &str, with: impl FnOnce(egui::TextEdit<'_>) -> egui::TextEdit<'_>) -> egui::Response {
    let k = scale(ui);
    let width = size.x;
    field_look(ui, |ui| {
        let edit = egui::TextEdit::singleline(text)
            .hint_text(hint)
            .margin(egui::Margin::symmetric(whole(12.0 * k) as i8, 0))
            .min_size(vec2(width - 2.0, size.y))
            .desired_width(width - 2.0)
            .align(Align2::LEFT_CENTER);
        // egui dibuja el borde por afuera del ancho que se le pide.
        ui.add_sized(vec2(width - 2.0, size.y), with(edit))
    })
}

/// El riel de un control deslizante, lleno hasta `x`, con su manija.
fn paint_rail(ui: &egui::Ui, rect: Rect, x: f32, muted: bool, lit: bool) {
    let k = scale(ui);
    let painter = ui.painter();
    let rail = crisp(Rect::from_center_size(rect.center(), vec2(rect.width(), 8.0 * k)));
    let radius = rail.height() / 2.0;
    let color = if muted || !ui.is_enabled() { colors().text_faint } else { colors().accent };
    painter.rect(rail, radius, colors().rail, Stroke::new(1.0, colors().rail_border), StrokeKind::Inside);
    painter.rect_filled(Rect::from_min_max(rail.min, pos2(x.max(rail.left() + radius * 2.0), rail.max.y)), radius, color);
    let c = pos2(x, rail.center().y);
    if lit {
        painter.circle_filled(c, 12.0 * k, color.gamma_multiply(0.35));
    }
    painter.circle_filled(c, handle_radius(ui), color);
}

/// El radio de la manija de un control deslizante.
pub(super) fn handle_radius(ui: &egui::Ui) -> f32 {
    8.0 * scale(ui)
}

/// Cómo se mueve un control deslizante.
struct Track {
    range: std::ops::RangeInclusive<f32>,
    /// Cuánto avanza con cada flecha.
    step: f32,
    /// A dónde vuelve con un doble clic, marcado en el riel.
    home: Option<f32>,
}

/// A mixer volume slider `width` wide: 100 % in the middle, up to +12 dB for a quiet source, with
/// a mark at 100 %, where a double click goes back to. Whether it changed.
pub(super) fn volume_slider(ui: &mut egui::Ui, volume: &mut f32, muted: bool, width: f32, name: &str) -> bool {
    drag_slider(ui, volume, &Track { range: 0.0..=MAX_VOLUME, step: 0.05, home: Some(1.0) }, muted, width, name)
}

/// Un control deslizante de `range`, de `width` de ancho; si cambió.
pub(super) fn slider(ui: &mut egui::Ui, value: &mut f32, range: std::ops::RangeInclusive<f32>, width: f32, name: &str) -> bool {
    let step = (range.end() - range.start()) / 50.0;
    drag_slider(ui, value, &Track { range, step, home: None }, false, width, name)
}

/// Drawn here rather than with egui's slider, which jumps to any click: this one moves only when
/// dragged by its handle, so a stray click changes nothing. Only the handle lights up, under the
/// pointer or dragged. With focus (Tab) the arrow keys step it.
fn drag_slider(ui: &mut egui::Ui, value: &mut f32, how: &Track, muted: bool, width: f32, name: &str) -> bool {
    let old = *value;
    let (low, high) = (*how.range.start(), *how.range.end());
    let (rect, mut response) = ui.allocate_exact_size(vec2(width, ui.spacing().interact_size.y), Sense::click_and_drag());
    let radius = handle_radius(ui);
    let track = rect.left() + radius..=rect.right() - radius;
    let handle_x = |v: f32| egui::remap_clamp(v, how.range.clone(), track.clone());

    // Where the handle was taken, from its center, kept for the drag; none if taken beside it.
    let grab_id = response.id.with("grab");
    if response.drag_started() {
        let offset = ui.input(|i| i.pointer.press_origin()).map(|p| p.x - handle_x(old)).filter(|o| o.abs() <= radius + 2.0);
        ui.data_mut(|d| d.insert_temp(grab_id, offset));
    }
    let grab = ui.data(|d| d.get_temp::<Option<f32>>(grab_id)).flatten().filter(|_| response.dragged());
    if let (Some(offset), Some(p)) = (grab, response.interact_pointer_pos()) {
        *value = egui::remap_clamp(p.x - offset, track.clone(), how.range.clone());
    }
    if response.drag_stopped() {
        ui.data_mut(|d| d.remove::<Option<f32>>(grab_id));
    }
    if let Some(home) = how.home.filter(|_| response.double_clicked()) {
        *value = home;
    }
    if response.has_focus() {
        // The arrows step the value instead of moving the focus.
        let filter = egui::EventFilter { horizontal_arrows: true, ..Default::default() };
        ui.memory_mut(|m| m.set_focus_lock_filter(response.id, filter));
        let steps = ui.input(|i| i.num_presses(egui::Key::ArrowRight) as f32 - i.num_presses(egui::Key::ArrowLeft) as f32);
        if steps != 0.0 {
            // On whole steps, so that a volume of 100 % stays exactly 100 %.
            *value = (((*value / how.step).round() + steps) * how.step).clamp(low, high);
        }
    }
    if *value != old {
        response.mark_changed();
    }
    response.widget_info(|| egui::WidgetInfo::slider(ui.is_enabled(), f64::from(*value), name));

    let x = handle_x(*value);
    let on_handle = response.hover_pos().is_some_and(|p| (p.x - x).abs() <= radius + 2.0);
    if ui.is_rect_visible(rect) {
        // La marca asoma arriba y abajo del riel; la manija la tapa.
        if let Some(home) = how.home {
            let y = rect.center().y;
            ui.painter().vline(handle_x(home), y - radius..=y + radius, Stroke::new(1.0, colors().border));
        }
        paint_rail(ui, rect, x, muted, grab.is_some() || on_handle || response.has_focus());
    }
    *value != old
}

/// El nivel de un canal, en una línea fina debajo de su volumen: verde, amarillo cuando está fuerte
/// y rojo cuando satura. En silencio no se ve nada.
pub(super) fn meter(ui: &egui::Ui, rect: Rect, db: [f32; 2], muted: bool) {
    let level = db[0].max(db[1]);
    if level <= -60.0 {
        return;
    }
    let x_of = |db: f32| rect.left() + rect.width() * ((db + 60.0) / 60.0).clamp(0.0, 1.0);
    let radius = rect.height() / 2.0;
    for (from, to, color) in [(-60.0, -20.0, colors().green), (-20.0, -9.0, colors().warn), (-9.0, 0.0, LIVE)] {
        if level > from {
            let part = Rect::from_x_y_ranges(x_of(from)..=x_of(level.min(to)), rect.y_range());
            ui.painter().rect_filled(part, radius, if muted { colors().text_faint } else { color });
        }
    }
}

/// Una lista de valores, de `width` de ancho.
pub(super) fn combo<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    id: &str,
    value: &mut T,
    options: &[T],
    label: impl Fn(T) -> String,
    width: f32,
) {
    select(ui, id, fit(ui, width, 0.0), &label(*value), |ui| {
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

