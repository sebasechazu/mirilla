//! Los colores, la letra y las medidas de Mirilla, sacados de la maqueta (`docs/maqueta.html`), y lo
//! que comparten todas las ventanas.
//!
//! Las medidas de la maqueta valen tal cual, en puntos: un control mide 44 de alto. `dress` las
//! achica o agranda todas juntas, para que la pantalla se vea igual en una ventana chica; lo que se
//! dibuja a mano lee ese tamaño con `scale`.

use std::sync::atomic::{AtomicIsize, AtomicU8, Ordering};
use std::sync::{Arc, OnceLock};

use crate::config::ColorTheme;

use eframe::egui::epaint::text::{FallbackRequest, FontInsert, FontProvider};
use eframe::egui::{self, Button, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Rect, RichText, Stroke, Vec2, vec2};

// ------------------------------------------------------------------ colores

/// Los colores de un tema: los de la maqueta, con sus mismos nombres en castellano entre paréntesis.
pub(super) struct Palette {
    /// Alrededor de la pantalla grande y la barra de título. (`--fondo`)
    pub(super) back: Color32,
    /// Adentro de los campos. (`--campo`)
    pub(super) field: Color32,
    /// La pantalla grande, la ventanita y los Ajustes. (`--tarjeta`)
    pub(super) card: Color32,
    /// Las tarjetas interiores de la pantalla grande (Escena, Fuentes, Audio y Salida). (`--panel`)
    pub(super) panel_card: Color32,
    /// (`--panel-borde`)
    pub(super) panel_border: Color32,
    /// (`--panel-raya`)
    pub(super) panel_line: Color32,
    /// El contenedor de la lista de fuentes. (`--lista`)
    pub(super) list_bg: Color32,
    /// (`--panel-raya`)
    pub(super) list_border: Color32,
    /// (`--lista-raya`)
    pub(super) list_divider: Color32,
    /// (`--elegida`)
    pub(super) list_selected: Color32,
    /// (`--lista-raya`)
    pub(super) list_hover: Color32,
    /// La píldora de avisos y errores en el encabezado. (`--aviso-fondo`)
    pub(super) pill_warn_bg: Color32,
    /// (`--aviso-alto`)
    pub(super) pill_warn_hover: Color32,
    /// (`--error-fondo`)
    pub(super) pill_err_bg: Color32,
    /// (`--error-alto`)
    pub(super) pill_err_hover: Color32,
    /// Un error sobre su píldora o sobre lo elegido. (`--error-tinta`)
    pub(super) error_ink: Color32,
    /// Un menú abierto. (`--menu`)
    pub(super) menu: Color32,
    /// Lo elegido en una lista, los botones de la ventanita y lo que está bajo el puntero. (`--alto`)
    pub(super) raised: Color32,
    /// Una zona abierta de la tirita, y la opción de un menú bajo el puntero. (`--claro`)
    pub(super) lit: Color32,
    /// La raya que separa dos partes. (`--raya`)
    pub(super) line: Color32,
    /// El borde de botones, campos y listas. (`--borde`)
    pub(super) border: Color32,
    /// El riel de los controles deslizantes y las casillas sin marcar. (`--alto`)
    pub(super) rail: Color32,
    /// (`--borde`)
    pub(super) rail_border: Color32,
    /// El borde de cada ventana de Mirilla. (`--marco`)
    pub(super) frame: Color32,
    /// El segundo color de la marca: la sombra de los títulos. (`--marca`)
    pub(super) brand: Color32,
    /// Los títulos con la letra de píxeles. (`--titulo`)
    pub(super) title: Color32,
    /// (`--tinta`)
    pub(super) text: Color32,
    /// (`--suave`)
    pub(super) text_secondary: Color32,
    /// Lo apagado; nunca algo que haya que leer. 
    pub(super) text_faint: Color32,
    /// Sobre el acento. (`--sobre-acento`)
    pub(super) ink: Color32,
    /// Lo elegido y el foco. (`--acento`)
    pub(super) accent: Color32,
    pub(super) accent_hover: Color32,
    /// Un aviso. (`--aviso`)
    pub(super) warn: Color32,
    /// Un error, sobre las superficies. (`--error`)
    pub(super) red: Color32,
    /// (`--bien`)
    pub(super) green: Color32,
    /// La marca de Twitch y la de YouTube en el chat. (`--twitch`)
    pub(super) twitch: Color32,
    /// (`--youtube`)
    pub(super) youtube: Color32,
    /// El contorno del foco del teclado. (`--foco`)
    pub(super) focus: Color32,
    /// Lo que tapa la pantalla detrás de los Ajustes.
    pub(super) backdrop: Color32,
    light: bool,
}

const BOLITA: Palette = Palette {
    back: Color32::from_rgb(0x21, 0x16, 0x50),
    field: Color32::from_rgb(0x10, 0x0B, 0x34),
    card: Color32::from_rgb(0x14, 0x0D, 0x33),
    panel_card: Color32::from_rgb(0x1A, 0x11, 0x40),
    panel_border: Color32::from_rgb(0x49, 0x37, 0x8F),
    panel_line: Color32::from_rgb(0x33, 0x24, 0x6F),
    list_bg: Color32::from_rgb(0x0D, 0x07, 0x26),
    list_border: Color32::from_rgb(0x33, 0x24, 0x6F),
    list_divider: Color32::from_rgb(0x21, 0x16, 0x50),
    list_selected: Color32::from_rgb(0x33, 0x24, 0x6F),
    list_hover: Color32::from_rgb(0x21, 0x16, 0x50),
    pill_warn_bg: Color32::from_rgb(0x3A, 0x2A, 0x14),
    pill_warn_hover: Color32::from_rgb(0x4C, 0x37, 0x18),
    pill_err_bg: Color32::from_rgb(0x4A, 0x0F, 0x1C),
    pill_err_hover: Color32::from_rgb(0x5E, 0x14, 0x24),
    error_ink: Color32::from_rgb(0xFF, 0xD9, 0xD2),
    menu: Color32::from_rgb(0x24, 0x13, 0x52),
    raised: Color32::from_rgb(0x33, 0x24, 0x6F),
    lit: Color32::from_rgb(0x55, 0x31, 0xA6),
    line: Color32::from_rgb(0x49, 0x37, 0x8F),
    border: Color32::from_rgb(0x7D, 0x63, 0xC8),
    rail: Color32::from_rgb(0x33, 0x24, 0x6F),
    rail_border: Color32::from_rgb(0x7D, 0x63, 0xC8),
    frame: Color32::from_rgb(0x9A, 0x70, 0xEA),
    brand: Color32::from_rgb(0xE8, 0x35, 0x9A),
    title: Color32::from_rgb(0xC0, 0xF7, 0xFF),
    text: Color32::from_rgb(0xF4, 0xFF, 0xFF),
    text_secondary: Color32::from_rgb(0xC3, 0xB2, 0xEE),
    text_faint: Color32::from_rgb(0x8B, 0x7D, 0xB2),
    ink: Color32::from_rgb(0x0D, 0x07, 0x26),
    accent: Color32::from_rgb(0x7B, 0xE3, 0xF8),
    accent_hover: Color32::from_rgb(0x99, 0xEA, 0xFA),
    warn: Color32::from_rgb(0xFF, 0xC9, 0x6B),
    red: Color32::from_rgb(0xFF, 0x8F, 0x80),
    green: Color32::from_rgb(0x5F, 0xCF, 0x9B),
    twitch: Color32::from_rgb(0xC9, 0xB6, 0xFF),
    youtube: Color32::from_rgb(0xFF, 0xB3, 0xA7),
    focus: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    backdrop: Color32::from_rgba_unmultiplied_const(13, 7, 38, 204),
    light: false,
};

const ARCADE: Palette = Palette {
    back: Color32::from_rgb(0x12, 0x15, 0x0F),
    field: Color32::from_rgb(0x0B, 0x0E, 0x09),
    card: Color32::from_rgb(0x06, 0x07, 0x05),
    panel_card: Color32::from_rgb(0x0F, 0x13, 0x0C),
    panel_border: Color32::from_rgb(0x3D, 0x4D, 0x2A),
    panel_line: Color32::from_rgb(0x28, 0x33, 0x19),
    list_bg: Color32::from_rgb(0x00, 0x00, 0x00),
    list_border: Color32::from_rgb(0x28, 0x33, 0x19),
    list_divider: Color32::from_rgb(0x17, 0x1D, 0x11),
    list_selected: Color32::from_rgb(0x26, 0x36, 0x13),
    list_hover: Color32::from_rgb(0x17, 0x1D, 0x11),
    pill_warn_bg: Color32::from_rgb(0x3A, 0x2A, 0x14),
    pill_warn_hover: Color32::from_rgb(0x4C, 0x37, 0x18),
    pill_err_bg: Color32::from_rgb(0x4A, 0x0F, 0x1C),
    pill_err_hover: Color32::from_rgb(0x5E, 0x14, 0x24),
    error_ink: Color32::from_rgb(0xFF, 0xD9, 0xD2),
    menu: Color32::from_rgb(0x16, 0x1D, 0x10),
    raised: Color32::from_rgb(0x26, 0x36, 0x13),
    lit: Color32::from_rgb(0x3C, 0x5A, 0x16),
    line: Color32::from_rgb(0x3A, 0x4B, 0x25),
    border: Color32::from_rgb(0x6F, 0x8D, 0x3D),
    rail: Color32::from_rgb(0x26, 0x36, 0x13),
    rail_border: Color32::from_rgb(0x6F, 0x8D, 0x3D),
    frame: Color32::from_rgb(0xA6, 0xE2, 0x2E),
    brand: Color32::from_rgb(0xFF, 0x8C, 0x1A),
    title: Color32::from_rgb(0xD9, 0xFF, 0x85),
    text: Color32::from_rgb(0xF6, 0xFF, 0xF0),
    text_secondary: Color32::from_rgb(0xB9, 0xCA, 0xA5),
    text_faint: Color32::from_rgb(0x80, 0x8C, 0x72),
    ink: Color32::from_rgb(0x0A, 0x0F, 0x02),
    accent: Color32::from_rgb(0xB6, 0xF2, 0x3A),
    accent_hover: Color32::from_rgb(0xC6, 0xF5, 0x68),
    warn: Color32::from_rgb(0xFF, 0xC9, 0x6B),
    red: Color32::from_rgb(0xFF, 0x8F, 0x80),
    green: Color32::from_rgb(0x5F, 0xCF, 0x9B),
    twitch: Color32::from_rgb(0xC9, 0xB6, 0xFF),
    youtube: Color32::from_rgb(0xFF, 0xB3, 0xA7),
    focus: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    backdrop: Color32::from_rgba_unmultiplied_const(0, 0, 0, 204),
    light: false,
};

const PORTATIL: Palette = Palette {
    back: Color32::from_rgb(0x22, 0x38, 0x2A),
    field: Color32::from_rgb(0x12, 0x20, 0x1A),
    card: Color32::from_rgb(0x14, 0x23, 0x1A),
    panel_card: Color32::from_rgb(0x15, 0x26, 0x1A),
    panel_border: Color32::from_rgb(0x44, 0x68, 0x4E),
    panel_line: Color32::from_rgb(0x2D, 0x47, 0x35),
    list_bg: Color32::from_rgb(0x0E, 0x1A, 0x13),
    list_border: Color32::from_rgb(0x2D, 0x47, 0x35),
    list_divider: Color32::from_rgb(0x1F, 0x34, 0x27),
    list_selected: Color32::from_rgb(0x30, 0x50, 0x3B),
    list_hover: Color32::from_rgb(0x1F, 0x34, 0x27),
    pill_warn_bg: Color32::from_rgb(0x3A, 0x2A, 0x14),
    pill_warn_hover: Color32::from_rgb(0x4C, 0x37, 0x18),
    pill_err_bg: Color32::from_rgb(0x4A, 0x0F, 0x1C),
    pill_err_hover: Color32::from_rgb(0x5E, 0x14, 0x24),
    error_ink: Color32::from_rgb(0xFF, 0xD9, 0xD2),
    menu: Color32::from_rgb(0x1E, 0x34, 0x26),
    raised: Color32::from_rgb(0x30, 0x50, 0x3B),
    lit: Color32::from_rgb(0x41, 0x69, 0x4E),
    line: Color32::from_rgb(0x3F, 0x60, 0x49),
    border: Color32::from_rgb(0x6F, 0x9A, 0x78),
    rail: Color32::from_rgb(0x30, 0x50, 0x3B),
    rail_border: Color32::from_rgb(0x6F, 0x9A, 0x78),
    frame: Color32::from_rgb(0x8F, 0xBF, 0x8A),
    brand: Color32::from_rgb(0x4F, 0x8A, 0x5B),
    title: Color32::from_rgb(0xD6, 0xF0, 0xC2),
    text: Color32::from_rgb(0xF0, 0xF8, 0xEA),
    text_secondary: Color32::from_rgb(0xB7, 0xCF, 0xAE),
    text_faint: Color32::from_rgb(0x83, 0x98, 0x7F),
    ink: Color32::from_rgb(0x0F, 0x1F, 0x14),
    accent: Color32::from_rgb(0xB9, 0xDF, 0xA0),
    accent_hover: Color32::from_rgb(0xC7, 0xE5, 0xB2),
    warn: Color32::from_rgb(0xFF, 0xD2, 0x7A),
    red: Color32::from_rgb(0xFF, 0x8F, 0x80),
    green: Color32::from_rgb(0x86, 0xE0, 0xA8),
    twitch: Color32::from_rgb(0xC9, 0xB6, 0xFF),
    youtube: Color32::from_rgb(0xFF, 0xB3, 0xA7),
    focus: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    backdrop: Color32::from_rgba_unmultiplied_const(14, 26, 19, 204),
    light: false,
};

const ATARDECER: Palette = Palette {
    back: Color32::from_rgb(0x1D, 0x24, 0x52),
    field: Color32::from_rgb(0x0D, 0x12, 0x30),
    card: Color32::from_rgb(0x10, 0x15, 0x35),
    panel_card: Color32::from_rgb(0x17, 0x1D, 0x45),
    panel_border: Color32::from_rgb(0x47, 0x4F, 0x94),
    panel_line: Color32::from_rgb(0x2D, 0x35, 0x70),
    list_bg: Color32::from_rgb(0x0A, 0x0E, 0x27),
    list_border: Color32::from_rgb(0x2D, 0x35, 0x70),
    list_divider: Color32::from_rgb(0x1C, 0x23, 0x50),
    list_selected: Color32::from_rgb(0x33, 0x3B, 0x7A),
    list_hover: Color32::from_rgb(0x1C, 0x23, 0x50),
    pill_warn_bg: Color32::from_rgb(0x3A, 0x2A, 0x14),
    pill_warn_hover: Color32::from_rgb(0x4C, 0x37, 0x18),
    pill_err_bg: Color32::from_rgb(0x4A, 0x0F, 0x1C),
    pill_err_hover: Color32::from_rgb(0x5E, 0x14, 0x24),
    error_ink: Color32::from_rgb(0xFF, 0xD9, 0xD2),
    menu: Color32::from_rgb(0x1D, 0x24, 0x54),
    raised: Color32::from_rgb(0x33, 0x3B, 0x7A),
    lit: Color32::from_rgb(0x4A, 0x4D, 0x9A),
    line: Color32::from_rgb(0x44, 0x4C, 0x90),
    border: Color32::from_rgb(0x7B, 0x80, 0xC4),
    rail: Color32::from_rgb(0x33, 0x3B, 0x7A),
    rail_border: Color32::from_rgb(0x7B, 0x80, 0xC4),
    frame: Color32::from_rgb(0xFF, 0x9A, 0x6B),
    brand: Color32::from_rgb(0xFF, 0x6F, 0xA5),
    title: Color32::from_rgb(0xFF, 0xD9, 0xA8),
    text: Color32::from_rgb(0xFF, 0xF6, 0xEE),
    text_secondary: Color32::from_rgb(0xC6, 0xC6, 0xEA),
    text_faint: Color32::from_rgb(0x8C, 0x8D, 0xB0),
    ink: Color32::from_rgb(0x2A, 0x12, 0x06),
    accent: Color32::from_rgb(0xFF, 0xB0, 0x66),
    accent_hover: Color32::from_rgb(0xFF, 0xC2, 0x88),
    warn: Color32::from_rgb(0xFF, 0xE0, 0x8A),
    red: Color32::from_rgb(0xFF, 0x8F, 0x80),
    green: Color32::from_rgb(0x5F, 0xCF, 0x9B),
    twitch: Color32::from_rgb(0xC9, 0xB6, 0xFF),
    youtube: Color32::from_rgb(0xFF, 0xB3, 0xA7),
    focus: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    backdrop: Color32::from_rgba_unmultiplied_const(10, 14, 39, 204),
    light: false,
};

const CLARA: Palette = Palette {
    back: Color32::from_rgb(0xC9, 0xCA, 0xD3),
    field: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    card: Color32::from_rgb(0xE4, 0xE4, 0xEA),
    panel_card: Color32::from_rgb(0xEF, 0xEF, 0xF4),
    panel_border: Color32::from_rgb(0xA5, 0xA5, 0xB8),
    panel_line: Color32::from_rgb(0xCB, 0xCB, 0xD6),
    list_bg: Color32::from_rgb(0xFA, 0xFA, 0xFC),
    list_border: Color32::from_rgb(0xCB, 0xCB, 0xD6),
    list_divider: Color32::from_rgb(0xDD, 0xDD, 0xE6),
    list_selected: Color32::from_rgb(0xD9, 0xD0, 0xF0),
    list_hover: Color32::from_rgb(0xDD, 0xDD, 0xE6),
    pill_warn_bg: Color32::from_rgb(0xFF, 0xE9, 0xB8),
    pill_warn_hover: Color32::from_rgb(0xFF, 0xDF, 0x99),
    pill_err_bg: Color32::from_rgb(0xFF, 0xDC, 0xD8),
    pill_err_hover: Color32::from_rgb(0xFF, 0xCD, 0xC7),
    error_ink: Color32::from_rgb(0x7D, 0x0D, 0x18),
    menu: Color32::from_rgb(0xF6, 0xF5, 0xFB),
    raised: Color32::from_rgb(0xD5, 0xCF, 0xE8),
    lit: Color32::from_rgb(0xBC, 0xAE, 0xE6),
    line: Color32::from_rgb(0xAD, 0xAD, 0xC0),
    border: Color32::from_rgb(0x6C, 0x6B, 0x81),
    rail: Color32::from_rgb(0xD5, 0xCF, 0xE8),
    rail_border: Color32::from_rgb(0x6C, 0x6B, 0x81),
    frame: Color32::from_rgb(0x6A, 0x4F, 0xC0),
    brand: Color32::from_rgb(0xA3, 0x38, 0x4A),
    title: Color32::from_rgb(0x3F, 0x2A, 0x86),
    text: Color32::from_rgb(0x1D, 0x1A, 0x2B),
    text_secondary: Color32::from_rgb(0x4A, 0x47, 0x61),
    text_faint: Color32::from_rgb(0x7B, 0x79, 0x8D),
    ink: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    accent: Color32::from_rgb(0x5A, 0x3D, 0xB0),
    accent_hover: Color32::from_rgb(0x4B, 0x34, 0x8F),
    warn: Color32::from_rgb(0x74, 0x46, 0x00),
    red: Color32::from_rgb(0xA3, 0x12, 0x1F),
    green: Color32::from_rgb(0x17, 0x62, 0x3C),
    twitch: Color32::from_rgb(0x5B, 0x34, 0xB5),
    youtube: Color32::from_rgb(0x93, 0x31, 0x0F),
    focus: Color32::from_rgb(0x1D, 0x1A, 0x2B),
    backdrop: Color32::from_rgba_unmultiplied_const(29, 26, 43, 204),
    light: true,
};

/// El tema elegido y la ventana a la que hay que pintarle la barra de título.
static THEME: AtomicU8 = AtomicU8::new(0);
static WINDOW: AtomicIsize = AtomicIsize::new(0);

/// Los colores del tema elegido.
pub(super) fn colors() -> &'static Palette {
    palette(THEME.load(Ordering::Relaxed))
}

fn palette(theme: u8) -> &'static Palette {
    [&BOLITA, &ARCADE, &PORTATIL, &ATARDECER, &CLARA][usize::from(theme) % 5]
}

/// El fondo y los tres colores con que se reconoce `theme` en Ajustes.
pub(super) fn swatches(theme: ColorTheme) -> (Color32, [Color32; 3], Color32) {
    let p = palette(theme as u8);
    (p.card, [p.accent, p.brand, p.lit], p.text)
}

/// Pasa a `theme` todo lo que se dibuje desde ahora.
pub(super) fn set_theme(ctx: &egui::Context, theme: ColorTheme) {
    THEME.store(theme as u8, Ordering::Relaxed);
    paint_theme(ctx);
    ctx.request_repaint();
}

/// La ventana de Mirilla, para que su barra de título siga al tema.
pub(super) fn title_bar_of(window: isize) {
    WINDOW.store(window, Ordering::Relaxed);
}

/// Empezar a transmitir, y lo que está saliendo: el mismo rojo en todos los temas.
pub(super) const LIVE: Color32 = Color32::from_rgb(0xD9, 0x14, 0x2F);
const LIVE_HOVER: Color32 = Color32::from_rgb(0xE8, 0x2B, 0x45);
const LIVE_PRESSED: Color32 = Color32::from_rgb(0xB5, 0x10, 0x27);

// ------------------------------------------------------------------ letra

/// Cuánto mide un control de la maqueta.
const CONTROL: f32 = 44.0;
/// Las ventanas secundarias (propiedades, filtros, estadísticas) van más apretadas que la maqueta.
const COMPACT: f32 = 0.7;

/// La familia de la negrita: egui no la saca de la común.
pub(super) fn bold_family() -> FontFamily {
    FontFamily::Name("negrita".into())
}

/// La letra de píxeles de los títulos.
fn title_family() -> FontFamily {
    FontFamily::Name("titulo".into())
}

/// Jersey se ve más chica que Segoe al mismo tamaño: `size` es el de la letra común.
pub(super) fn title_font(size: f32) -> FontId {
    FontId::new(size * 1.35, title_family())
}

pub(super) fn title_text(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).font(title_font(size)).color(colors().title)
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
    let mut title = common.clone();
    if let Some([regular, strong]) = segoe() {
        for (name, data, family) in [("Segoe UI", regular, &mut common), ("Segoe UI Bold", strong, &mut bold)] {
            fonts.font_data.insert(name.to_owned(), data.clone());
            family.insert(0, name.to_owned());
        }
    }
    fonts.families.insert(FontFamily::Proportional, common);
    // Sin Segoe, los signos que no tiene Jersey salen de las letras de egui.
    if let Some([_, _]) = segoe() {
        title.insert(0, "Segoe UI Bold".to_owned());
    }
    fonts.font_data.insert(crate::art::TITLE_FONT.to_owned(), Arc::new(FontData::from_static(crate::art::TITLE_FONT_FILE)));
    title.insert(0, crate::art::TITLE_FONT.to_owned());
    fonts.families.insert(title_family(), title);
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
    paint_theme(ctx);
}

/// Los colores del tema elegido, en todo lo que dibuja egui y en la barra de título.
fn paint_theme(ctx: &egui::Context) {
    let light = colors().light;
    // Primero: egui guarda un estilo para cada uno, y lo que sigue cambia el que está puesto.
    ctx.set_theme(if light { egui::ThemePreference::Light } else { egui::ThemePreference::Dark });
    let mut v = if light { egui::Visuals::light() } else { egui::Visuals::dark() };
    v.panel_fill = colors().card;
    v.window_fill = colors().menu;
    v.window_stroke = Stroke::new(1.0, colors().accent);
    v.window_corner_radius = CornerRadius::same(14);
    v.window_shadow = WINDOW_SHADOW;
    v.popup_shadow = WINDOW_SHADOW;
    v.extreme_bg_color = colors().field;
    v.text_edit_bg_color = Some(colors().field);
    v.faint_bg_color = colors().raised;
    v.selection.bg_fill = colors().raised;
    v.selection.stroke = Stroke::new(1.0, colors().accent);
    v.text_cursor.stroke = Stroke::new(2.0, colors().accent);
    v.hyperlink_color = colors().accent;
    v.warn_fg_color = colors().warn;
    v.error_fg_color = colors().red;
    v.disabled_alpha = 0.55;
    v.slider_trailing_fill = true;
    for (w, fill, stroke) in [
        (&mut v.widgets.noninteractive, colors().card, colors().line),
        (&mut v.widgets.inactive, Color32::TRANSPARENT, colors().border),
        (&mut v.widgets.hovered, colors().raised, colors().border),
        (&mut v.widgets.active, colors().field, colors().accent),
        (&mut v.widgets.open, colors().raised, colors().accent),
    ] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = Stroke::new(1.0, stroke);
        w.fg_stroke = Stroke::new(1.5, colors().text);
        w.expansion = 0.0;
    }
    ctx.set_visuals(v);
    ctx.global_style_mut(|style| {
        measures(style, COMPACT);
        style.spacing.item_spacing = vec2(8.0, 5.0);
        style.animation_time = 0.12;
    });
    let window = WINDOW.load(Ordering::Relaxed);
    if window != 0 {
        let rgb = |c: Color32| [c.r(), c.g(), c.b()];
        crate::platform::sys::color_title_bar(window, rgb(colors().back), rgb(colors().text));
    }
}

// ------------------------------------------------------------------ marcos

/// El marco de una ventana de Mirilla, con el borde del tema.
pub(super) fn dialog_frame(margin: i8) -> egui::Frame {
    egui::Frame::new().fill(colors().card).stroke(Stroke::new(2.0, colors().frame)).corner_radius(14).inner_margin(margin).shadow(WINDOW_SHADOW)
}

/// Una caja adentro de una ventana (un destino, el informe del diagnóstico).
pub(super) fn inset_frame() -> egui::Frame {
    egui::Frame::new().fill(colors().field).stroke(Stroke::new(1.0, colors().line)).corner_radius(10).inner_margin(8)
}

/// Los menús que se abren desde un botón o con el clic derecho: opciones anchas, sin borde.
pub(super) fn menu_look(ui: &mut egui::Ui, k: f32) {
    dress(ui, k);
    ui.spacing_mut().item_spacing.y = 0.0;
    let w = &mut ui.visuals_mut().widgets;
    for (w, fill) in [(&mut w.inactive, Color32::TRANSPARENT), (&mut w.hovered, colors().lit), (&mut w.active, colors().lit), (&mut w.open, colors().lit)] {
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
        ui.painter().add(egui::Shape::line(mark, Stroke::new(2.5 * k, colors().accent)));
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
    /// La acción que sigue: el acento.
    Primary,
    /// Empezar a transmitir, y cortar lo que está saliendo: rojo.
    Live,
}

/// Dibuja lo de `add` con los colores de `tone`, también bajo el puntero y apretado.
pub(super) fn toned<R>(ui: &mut egui::Ui, tone: Tone, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.scope(|ui| {
        let (fills, text) = match tone {
            Tone::Primary => ([colors().accent, colors().accent_hover, colors().accent], colors().ink),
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
    ui.painter().hline(response.rect.left()..=ui.max_rect().right(), y, Stroke::new(1.0, colors().line));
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
    ui.painter().layout_no_wrap(text.to_owned(), font, colors().text).size().x
}

/// El contorno del foco del teclado.
pub(super) fn paint_focus(ui: &egui::Ui, response: &egui::Response, radius: f32) {
    if response.has_focus() {
        ui.painter().rect_stroke(response.rect.expand(2.0), radius + 2.0, Stroke::new(2.0, colors().focus), egui::StrokeKind::Middle);
    }
}

/// Un rectángulo apoyado en puntos enteros, para que los bordes finos no salgan borrosos.
pub(super) fn crisp(rect: Rect) -> Rect {
    Rect::from_min_max(rect.min.round(), rect.max.round())
}
