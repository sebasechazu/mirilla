//! Los colores, la letra y las medidas de Mirilla, sacados de la maqueta (`docs/maqueta.html`), y lo
//! que comparten todas las ventanas.
//!
//! Las medidas de la maqueta valen tal cual, en puntos: un control mide 44 de alto. `dress` las
//! achica o agranda todas juntas, para que la pantalla se vea igual en una ventana chica; lo que se
//! dibuja a mano lee ese tamaño con `scale`.

use std::sync::{Arc, OnceLock};

use eframe::egui::epaint::text::{FallbackRequest, FontInsert, FontProvider};
use eframe::egui::{self, Button, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Rect, RichText, Stroke, Vec2, vec2};

// ------------------------------------------------------------------ superficies

/// Alrededor de la pantalla grande, y adentro de los campos y las listas (`--fondo`).
pub(super) const FIELD: Color32 = Color32::from_rgb(0x0F, 0x3B, 0x40);
/// La pantalla grande, la ventanita y los Ajustes.
pub(super) const CARD: Color32 = Color32::from_rgb(0x0B, 0x22, 0x26);
/// Las tarjetas interiores de la pantalla grande (Escena, Fuentes, Audio y Salida).
pub(super) const PANEL_CARD: Color32 = Color32::from_rgb(0x0D, 0x2B, 0x30);
pub(super) const PANEL_BORDER: Color32 = Color32::from_rgb(0x22, 0x4C, 0x52);
pub(super) const PANEL_LINE: Color32 = Color32::from_rgb(0x1E, 0x46, 0x4C);
/// El contenedor oscuro de la lista de fuentes.
pub(super) const LIST_BG: Color32 = Color32::from_rgb(0x08, 0x1C, 0x20);
pub(super) const LIST_BORDER: Color32 = Color32::from_rgb(0x1C, 0x41, 0x47);
pub(super) const LIST_DIVIDER: Color32 = Color32::from_rgb(0x12, 0x31, 0x36);
pub(super) const LIST_SELECTED: Color32 = Color32::from_rgb(0x16, 0x3B, 0x41);
pub(super) const LIST_HOVER: Color32 = Color32::from_rgb(0x0F, 0x2E, 0x33);
/// La píldora de avisos y errores en el encabezado.
pub(super) const PILL_WARN_BG: Color32 = Color32::from_rgb(0x3A, 0x2F, 0x12);
pub(super) const PILL_WARN_HOVER: Color32 = Color32::from_rgb(0x4A, 0x3C, 0x16);
pub(super) const PILL_ERR_BG: Color32 = Color32::from_rgb(0x44, 0x18, 0x1B);
pub(super) const PILL_ERR_HOVER: Color32 = Color32::from_rgb(0x55, 0x1E, 0x22);
pub(super) const PILL_ERR_TEXT: Color32 = Color32::from_rgb(0xFF, 0xD5, 0xD7);
/// Un menú abierto.
pub(super) const MENU: Color32 = Color32::from_rgb(0x14, 0x36, 0x3B);
/// Lo elegido en una lista, los botones de la ventanita y lo que está bajo el puntero.
pub(super) const RAISED: Color32 = Color32::from_rgb(0x1D, 0x45, 0x4B);
/// Una zona abierta de la tirita, y la opción de un menú bajo el puntero.
pub(super) const LIT: Color32 = Color32::from_rgb(0x28, 0x60, 0x6A);
/// La raya que separa dos partes.
pub(super) const LINE: Color32 = Color32::from_rgb(0x2F, 0x5A, 0x60);
/// El borde de botones, campos y listas.
pub(super) const BORDER: Color32 = Color32::from_rgb(0x4F, 0x7D, 0x7F);
/// El riel de los controles deslizantes y las casillas sin marcar.
pub(super) const RAIL: Color32 = Color32::from_rgb(0x3B, 0x3B, 0x3B);
pub(super) const RAIL_BORDER: Color32 = Color32::from_rgb(0x85, 0x85, 0x85);

// ------------------------------------------------------------------ texto

pub(super) const TEXT: Color32 = Color32::from_rgb(0xF4, 0xF8, 0xF5);
pub(super) const TEXT_SECONDARY: Color32 = Color32::from_rgb(0xB9, 0xD0, 0xCC);
/// Lo apagado; nunca algo que haya que leer.
pub(super) const TEXT_FAINT: Color32 = Color32::from_rgb(0x7E, 0x9C, 0x9E);
/// Sobre el amarillo.
pub(super) const INK: Color32 = Color32::from_rgb(0x1B, 0x2A, 0x22);

// ------------------------------------------------------------------ lo que significa algo

/// Lo elegido, el foco, los avisos y el borde de cada ventana de Mirilla.
pub(super) const ACCENT: Color32 = Color32::from_rgb(0xFF, 0xD3, 0x5C);
const ACCENT_HOVER: Color32 = Color32::from_rgb(0xFF, 0xDE, 0x7D);
/// Empezar a transmitir, y lo que está saliendo.
pub(super) const LIVE: Color32 = Color32::from_rgb(0xE5, 0x48, 0x4D);
const LIVE_HOVER: Color32 = Color32::from_rgb(0xEF, 0x5A, 0x5F);
const LIVE_PRESSED: Color32 = Color32::from_rgb(0xC7, 0x36, 0x3B);
/// Un error, sobre las superficies oscuras.
pub(super) const RED: Color32 = Color32::from_rgb(0xFF, 0x8A, 0x8D);
pub(super) const GREEN: Color32 = Color32::from_rgb(0x5F, 0xCF, 0x9B);
/// La marca de Twitch y la de YouTube en el chat.
pub(super) const TWITCH: Color32 = Color32::from_rgb(0xC9, 0xB6, 0xFF);
pub(super) const YOUTUBE: Color32 = Color32::from_rgb(0xFF, 0xB3, 0xA7);

// ------------------------------------------------------------------ letra

/// Cuánto mide un control de la maqueta.
const CONTROL: f32 = 44.0;
/// Las ventanas secundarias (propiedades, filtros, estadísticas) van más apretadas que la maqueta.
const COMPACT: f32 = 0.7;

/// La familia de la negrita: egui no la saca de la común.
pub(super) fn bold_family() -> FontFamily {
    FontFamily::Name("negrita".into())
}

/// Un archivo de la carpeta de letras de Windows.
fn windows_font(name: &str) -> Option<Vec<u8>> {
    let windows = std::env::var_os("SystemRoot").map_or_else(|| r"C:\Windows".into(), std::path::PathBuf::from);
    std::fs::read(windows.join("Fonts").join(name)).ok()
}

/// Los emojis y signos que no tiene ninguna letra de las otras, como los de un título o los del chat:
/// de las dos de Windows que los traen, en un solo color. Cada una se lee recién cuando hace falta.
fn emoji_fonts() -> Vec<Arc<dyn FontProvider>> {
    static SYMBOL: OnceLock<Option<&'static [u8]>> = OnceLock::new();
    static EMOJI: OnceLock<Option<&'static [u8]>> = OnceLock::new();
    let provider = |name: &'static str, file: &'static str, bytes: &'static OnceLock<Option<&'static [u8]>>| -> Arc<dyn FontProvider> {
        Arc::new(move |_: &FallbackRequest<'_>| {
            let bytes = (*bytes.get_or_init(|| windows_font(file).map(|bytes| &*bytes.leak())))?;
            Some(FontInsert::new(name, FontData::from_static(bytes), Vec::new()))
        })
    };
    vec![provider("Segoe UI Symbol", "seguisym.ttf", &SYMBOL), provider("Segoe UI Emoji", "seguiemj.ttf", &EMOJI)]
}

/// Segoe UI, la letra de Windows que usa la maqueta: la común y la negrita, leídas una sola vez.
fn segoe() -> &'static Option<[Arc<FontData>; 2]> {
    static FONTS: OnceLock<Option<[Arc<FontData>; 2]>> = OnceLock::new();
    FONTS.get_or_init(|| {
        let read = |name: &str| windows_font(name).map(|bytes| Arc::new(FontData::from_owned(bytes)));
        Some([read("segoeui.ttf")?, read("segoeuib.ttf")?])
    })
}

/// Segoe UI delante de las letras de egui, que quedan para los signos que le falten. Sin ella (una
/// instalación de Windows recortada), todo se ve con las de egui.
fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let mut common = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mut bold = common.clone();
    if let Some([regular, strong]) = segoe() {
        for (name, data, family) in [("Segoe UI", regular, &mut common), ("Segoe UI Bold", strong, &mut bold)] {
            fonts.font_data.insert(name.to_owned(), data.clone());
            family.insert(0, name.to_owned());
        }
    }
    fonts.families.insert(FontFamily::Proportional, common);
    fonts.families.insert(bold_family(), bold);
    fonts
}

pub(super) fn bold(text: impl Into<String>) -> RichText {
    RichText::new(text).family(bold_family())
}

pub(super) fn bold_font(size: f32) -> FontId {
    FontId::new(size, bold_family())
}

// ------------------------------------------------------------------ medidas

/// El tamaño al que se está dibujando, contra el de la maqueta.
pub(super) fn scale(ui: &egui::Ui) -> f32 {
    ui.spacing().interact_size.y / CONTROL
}

/// Pasa a `ui` y a lo que lleva adentro las medidas de la maqueta, multiplicadas por `k`.
pub(super) fn dress(ui: &mut egui::Ui, k: f32) {
    measures(ui.style_mut(), k);
}

/// Un radio o un margen, que egui guarda en puntos enteros.
pub(super) fn whole(value: f32) -> u8 {
    value.round().clamp(0.0, 127.0) as u8
}

fn measures(style: &mut egui::Style, k: f32) {
    let s = &mut style.spacing;
    s.interact_size = vec2(CONTROL * k, CONTROL * k);
    s.item_spacing = vec2(8.0 * k, 4.0 * k);
    s.button_padding = vec2(12.0 * k, 8.0 * k);
    s.menu_margin = Margin::same(whole(6.0 * k) as i8);
    s.icon_width = 22.0 * k;
    s.icon_width_inner = 13.0 * k;
    s.icon_spacing = 8.0 * k;
    s.slider_rail_height = 8.0 * k;
    s.combo_height = 320.0;
    s.scroll = egui::style::ScrollStyle { bar_width: 8.0 * k, floating: true, ..egui::style::ScrollStyle::thin() };
    use egui::TextStyle::{Body, Button, Heading, Monospace, Small};
    style.text_styles = [
        (Body, FontId::proportional(17.0 * k)),
        (Button, FontId::proportional(16.0 * k)),
        (Small, FontId::proportional((15.0 * k).max(11.0))),
        (Heading, bold_font(20.0 * k)),
        (Monospace, FontId::monospace((14.0 * k).max(11.0))),
    ]
    .into();
    let v = &mut style.visuals;
    v.menu_corner_radius = CornerRadius::same(whole(14.0 * k));
    for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = CornerRadius::same(whole(12.0 * k));
    }
}

const WINDOW_SHADOW: egui::Shadow = egui::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(0x88) };

pub(super) fn apply_theme(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    ctx.set_font_providers(emoji_fonts());
    let mut v = egui::Visuals::dark();
    v.panel_fill = CARD;
    v.window_fill = MENU;
    v.window_stroke = Stroke::new(1.0, ACCENT);
    v.window_corner_radius = CornerRadius::same(14);
    v.window_shadow = WINDOW_SHADOW;
    v.popup_shadow = WINDOW_SHADOW;
    v.extreme_bg_color = FIELD;
    v.text_edit_bg_color = Some(FIELD);
    v.faint_bg_color = RAISED;
    v.selection.bg_fill = RAISED;
    v.selection.stroke = Stroke::new(1.0, ACCENT);
    v.text_cursor.stroke = Stroke::new(2.0, ACCENT);
    v.hyperlink_color = ACCENT;
    v.warn_fg_color = ACCENT;
    v.error_fg_color = RED;
    v.disabled_alpha = 0.55;
    v.slider_trailing_fill = true;
    for (w, fill, stroke) in [
        (&mut v.widgets.noninteractive, CARD, LINE),
        (&mut v.widgets.inactive, Color32::TRANSPARENT, BORDER),
        (&mut v.widgets.hovered, RAISED, BORDER),
        (&mut v.widgets.active, FIELD, ACCENT),
        (&mut v.widgets.open, RAISED, ACCENT),
    ] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = Stroke::new(1.0, stroke);
        w.fg_stroke = Stroke::new(1.5, TEXT);
        w.expansion = 0.0;
    }
    ctx.set_visuals(v);
    ctx.global_style_mut(|style| {
        measures(style, COMPACT);
        style.spacing.item_spacing = vec2(8.0, 5.0);
        style.animation_time = 0.12;
    });
    ctx.set_theme(egui::ThemePreference::Dark);
}

// ------------------------------------------------------------------ marcos

/// El marco de una ventana de Mirilla: oscuro, con el borde amarillo.
pub(super) fn dialog_frame(margin: i8) -> egui::Frame {
    egui::Frame::new().fill(CARD).stroke(Stroke::new(2.0, ACCENT)).corner_radius(14).inner_margin(margin).shadow(WINDOW_SHADOW)
}

/// Una caja adentro de una ventana (un destino, el informe del diagnóstico).
pub(super) fn inset_frame() -> egui::Frame {
    egui::Frame::new().fill(FIELD).stroke(Stroke::new(1.0, LINE)).corner_radius(10).inner_margin(8)
}

/// Los menús que se abren desde un botón o con el clic derecho: opciones anchas, sin borde.
pub(super) fn menu_look(ui: &mut egui::Ui, k: f32) {
    dress(ui, k);
    ui.spacing_mut().item_spacing.y = 0.0;
    let w = &mut ui.visuals_mut().widgets;
    for (w, fill) in [(&mut w.inactive, Color32::TRANSPARENT), (&mut w.hovered, LIT), (&mut w.active, LIT), (&mut w.open, LIT)] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = Stroke::NONE;
        w.corner_radius = CornerRadius::same(whole(10.0 * k));
    }
}

/// Las casillas adentro de un menú necesitan su borde, que `menu_look` quita.
pub(super) fn menu_check(ui: &mut egui::Ui, on: &mut bool, text: &str) -> egui::Response {
    let k = scale(ui);
    let response = ui.button(format!("       {text}"));
    if *on {
        let at = response.rect.left_center() + vec2(20.0, 0.0) * k;
        let mark = [vec2(-7.0, 0.5), vec2(-2.5, 5.0), vec2(6.0, -5.0)].map(|v| at + v * k).to_vec();
        ui.painter().add(egui::Shape::line(mark, Stroke::new(2.5 * k, ACCENT)));
    }
    if response.clicked() {
        *on = !*on;
    }
    response
}

// ------------------------------------------------------------------ botones

/// Lo que dice un botón de sí mismo.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Tone {
    /// La acción que sigue: amarillo.
    Primary,
    /// Empezar a transmitir, y cortar lo que está saliendo: rojo.
    Live,
}

/// Dibuja lo de `add` con los colores de `tone`, también bajo el puntero y apretado.
pub(super) fn toned<R>(ui: &mut egui::Ui, tone: Tone, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.scope(|ui| {
        let (fills, text) = match tone {
            Tone::Primary => ([ACCENT, ACCENT_HOVER, ACCENT], INK),
            Tone::Live => ([LIVE, LIVE_HOVER, LIVE_PRESSED], Color32::WHITE),
        };
        let w = &mut ui.visuals_mut().widgets;
        for (w, fill) in [(&mut w.inactive, fills[0]), (&mut w.hovered, fills[1]), (&mut w.active, fills[2])] {
            w.bg_fill = fill;
            w.weak_bg_fill = fill;
            w.bg_stroke = Stroke::NONE;
            w.fg_stroke = Stroke::new(1.5, text);
        }
        add(ui)
    })
    .inner
}

/// Un botón de `tone` en negrita, de `min` como mínimo.
pub(super) fn toned_button(ui: &mut egui::Ui, tone: Tone, text: &str, min: Vec2) -> egui::Response {
    toned(ui, tone, |ui| ui.add(Button::new(bold(text)).min_size(min)))
}

/// Un título adentro de una ventana secundaria, con una raya debajo.
pub(super) fn group_title(ui: &mut egui::Ui, title: &str) {
    let response = ui.label(bold(title));
    let y = response.rect.bottom() + 3.0;
    ui.painter().hline(response.rect.left()..=ui.max_rect().right(), y, Stroke::new(1.0, LINE));
    ui.add_space(8.0);
}

/// Un texto dibujado a mano en una sola línea, cortado con «…» si pasa de `width`.
pub(super) fn line(painter: &egui::Painter, text: &str, font: FontId, color: Color32, width: f32) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(0.0));
    painter.layout_job(job)
}

/// Lo que mide a lo ancho un texto en una línea.
pub(super) fn text_width(ui: &egui::Ui, text: &str, font: FontId) -> f32 {
    ui.painter().layout_no_wrap(text.to_owned(), font, TEXT).size().x
}

/// El contorno del foco del teclado.
pub(super) fn paint_focus(ui: &egui::Ui, response: &egui::Response, radius: f32) {
    if response.has_focus() {
        ui.painter().rect_stroke(response.rect.expand(2.0), radius + 2.0, Stroke::new(2.0, Color32::WHITE), egui::StrokeKind::Middle);
    }
}

/// Un rectángulo apoyado en puntos enteros, para que los bordes finos no salgan borrosos.
pub(super) fn crisp(rect: Rect) -> Rect {
    Rect::from_min_max(rect.min.round(), rect.max.round())
}
