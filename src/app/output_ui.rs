//! Settings › Output and › Video rows added for codecs, encoders, graphics cards, file names,
//! split recordings, custom resolutions and frame rates.

use std::sync::{Mutex, OnceLock};

use super::icons::Icon;
use super::settings_ui::{aside, setting, unit};
use super::widgets::{check, combo, icon_button, number, select, text_field};
use super::*;
use crate::config::{CUSTOM_HEIGHT, CUSTOM_WIDTH, DEFAULT_FILENAME_TEMPLATE, EncoderPreference, RECORDING_BITRATE_KBPS, SplitMode, file_stem};

/// One encoder Windows lists for a codec on a card.
#[derive(Clone, Debug)]
pub(super) struct Encoder {
    pub name: String,
    pub hardware: bool,
}

/// A codec on a card (`None`: the display's card).
pub(super) type EncoderKey = (VideoCodec, Option<u64>);

/// The graphics cards and the encoders each has for each codec, found once in the background
/// (Media Foundation takes a moment to list them) the first time Settings › Output is shown.
#[derive(Default)]
pub(super) struct EncoderCatalog {
    /// (LUID, name), the display's card first.
    pub adapters: Vec<(u64, String)>,
    /// For (codec, card; `None` for the display's): its encoders, hardware first.
    pub encoders: Vec<(EncoderKey, Vec<Encoder>)>,
}

impl EncoderCatalog {
    pub fn encoders(&self, codec: VideoCodec, adapter: Option<u64>) -> &[Encoder] {
        self.encoders.iter().find(|(k, _)| *k == (codec, adapter)).map_or(&[], |(_, e)| e.as_slice())
    }

    /// Whether the card can make `codec` at all (in hardware or Windows' software).
    pub fn available(&self, codec: VideoCodec, adapter: Option<u64>) -> bool {
        !self.encoders(codec, adapter).is_empty()
    }
}

/// `None` while the encoders are still being listed (a repaint follows when they are).
pub(super) fn encoder_catalog(ctx: &egui::Context) -> Option<&'static EncoderCatalog> {
    static CATALOG: OnceLock<EncoderCatalog> = OnceLock::new();
    static STARTED: Mutex<bool> = Mutex::new(false);
    if let Some(catalog) = CATALOG.get() {
        return Some(catalog);
    }
    let mut started = STARTED.lock().unwrap_or_else(|e| e.into_inner());
    if !*started {
        *started = true;
        let ctx = ctx.clone();
        let _ = std::thread::Builder::new().name("list-encoders".into()).spawn(move || {
            let _ = CATALOG.set(list_encoders());
            ctx.request_repaint();
        });
    }
    None
}

fn list_encoders() -> EncoderCatalog {
    use crate::platform::mf;
    let adapters = mf::list_gpu_adapters();
    let mut encoders = Vec::new();
    for codec in VideoCodec::ALL {
        for adapter in std::iter::once(None).chain(adapters.iter().map(|a| Some(a.0))) {
            let list = mf::list_video_encoders(codec, adapter).into_iter().map(|e| Encoder { name: e.name, hardware: e.hardware }).collect();
            encoders.push(((codec, adapter), list));
        }
    }
    EncoderCatalog { adapters, encoders }
}

/// El nombre corto de un codificador: el de la marca de la placa.
pub(super) fn encoder_name(name: &str) -> &str {
    let lower = name.to_lowercase();
    if lower.contains("nvidia") || lower.contains("nvenc") {
        "NVIDIA (NVENC)"
    } else if lower.contains("amd") || lower.contains("amf") {
        "AMD (AMF)"
    } else if lower.contains("intel") || lower.contains("quick sync") {
        "Intel (Quick Sync)"
    } else {
        name
    }
}

/// «Codificador», el mismo en Transmisión y en Grabación.
pub(super) fn encoder_row(ui: &mut egui::Ui, c: &mut Config, id: &str) {
    encoder_row_for_codec(ui, c, id, c.video_codec);
}

pub(super) fn encoder_row_for_codec(ui: &mut egui::Ui, c: &mut Config, id: &str, codec: VideoCodec) {
    let catalog = encoder_catalog(ui.ctx());
    let auto = tr!("Automático", "Automatic");
    let software = tr!("Procesador", "CPU");
    setting(ui, tr!("Codificador", "Encoder"), |ui, width| {
        let shown = match &c.video_encoder {
            EncoderPreference::Auto => auto.to_owned(),
            EncoderPreference::Software => software.to_owned(),
            EncoderPreference::Named(name) => encoder_name(name).to_owned(),
        };
        select(ui, id, width, &shown, |ui| {
            ui.selectable_value(&mut c.video_encoder, EncoderPreference::Auto, auto);
            match catalog {
                None => {
                    ui.label(RichText::new(tr!("Buscando codificadores…", "Looking for encoders…")).color(colors().text_secondary));
                }
                Some(catalog) => {
                    for encoder in catalog.encoders(codec, c.gpu_adapter).iter().filter(|e| e.hardware) {
                        ui.selectable_value(&mut c.video_encoder, EncoderPreference::Named(encoder.name.clone()), encoder_name(&encoder.name)).on_hover_text(&encoder.name);
                    }
                }
            }
            ui.selectable_value(&mut c.video_encoder, EncoderPreference::Software, software);
        });
    });
    if c.video_encoder == EncoderPreference::Software {
        aside(ui, tr!("Con el procesador, el juego puede andar más lento.", "With the CPU, the game may run slower."), true);
    }
}

/// El códec y la placa, en Grabación › Avanzado.
pub(super) fn codec_and_gpu_rows(ui: &mut egui::Ui, c: &mut Config) {
    let catalog = encoder_catalog(ui.ctx());
    setting(ui, tr!("Códec", "Codec"), |ui, width| {
        let available = |codec: VideoCodec| catalog.is_none_or(|k| k.available(codec, c.gpu_adapter));
        let label = |codec: VideoCodec| {
            if available(codec) { codec.label().to_owned() } else { format!("{} ({})", codec.label(), tr!("no disponible", "not available")) }
        };
        let before = c.video_codec;
        select(ui, "video_codec", width, &label(c.video_codec), |ui| {
            for codec in VideoCodec::ALL {
                ui.add_enabled_ui(available(codec), |ui| ui.selectable_value(&mut c.video_codec, codec, label(codec)));
            }
        });
        if c.video_codec != before {
            c.video_encoder = EncoderPreference::Auto;
        }
    });
    if !c.video_codec.streamable() {
        aside(ui, tr!("Solo para grabar: las transmisiones van siempre en H.264.", "For recording only: streams are always H.264."), true);
    }

    if let Some(catalog) = catalog
        && (catalog.adapters.len() > 1 || c.gpu_adapter.is_some())
    {
        let name = |luid: Option<u64>| match luid {
            None => tr!("Automática", "Automatic").to_owned(),
            Some(luid) => catalog
                .adapters
                .iter()
                .find(|a| a.0 == luid)
                .map_or_else(|| tr!("Placa no conectada", "Card not connected").to_owned(), |a| a.1.clone()),
        };
        let options: Vec<Option<u64>> = std::iter::once(None).chain(catalog.adapters.iter().map(|a| Some(a.0))).collect();
        let before = c.gpu_adapter;
        setting(ui, tr!("Placa de video", "Graphics card"), |ui, width| combo(ui, "gpu_adapter", &mut c.gpu_adapter, &options, name, width));
        if c.gpu_adapter != before {
            c.video_encoder = EncoderPreference::Auto;
        }
    }
}

/// El nombre de los archivos y cómo se dividen, en Grabación › Avanzado.
pub(super) fn file_rows(ui: &mut egui::Ui, c: &mut Config, scene: &str) {
    let k = scale(ui);
    setting(ui, tr!("Nombre del archivo", "File name"), |ui, width| {
        let custom = c.filename_template != DEFAULT_FILENAME_TEMPLATE;
        let reset = if custom { 52.0 * k } else { 0.0 };
        text_field(ui, &mut c.filename_template, width - reset, DEFAULT_FILENAME_TEMPLATE, |edit| edit).on_hover_text(tr!(
            "%Y año, %m mes, %d día, %H hora, %M minuto, %S segundo, %s escena",
            "%Y year, %m month, %d day, %H hour, %M minute, %S second, %s scene"
        ));
        if custom && icon_button(ui, Icon::Close, false, true, tr!("Volver al de fábrica", "Back to the default")).clicked() {
            c.filename_template = DEFAULT_FILENAME_TEMPLATE.to_owned();
        }
    });
    aside(ui, &format!("{}.mp4", file_stem(&c.filename_template, crate::platform::sys::local_time(), scene)), false);

    setting(ui, tr!("Dividir el archivo", "Split the file"), |ui, width| {
        let label = |mode: SplitMode| match mode {
            SplitMode::Off => tr!("No", "No").to_owned(),
            SplitMode::ByMinutes(_) => tr!("Por tiempo", "By time").to_owned(),
            SplitMode::BySizeMb(_) => tr!("Por tamaño", "By size").to_owned(),
        };
        let mut kind = c.split_mode;
        let options = [SplitMode::Off, if let SplitMode::ByMinutes(_) = kind { kind } else { SplitMode::BY_MINUTES }, if let SplitMode::BySizeMb(_) = kind { kind } else { SplitMode::BY_SIZE }];
        combo(ui, "split_mode", &mut kind, &options, label, width - 170.0 * k);
        c.split_mode = kind;
        match &mut c.split_mode {
            SplitMode::Off => {
                ui.add_enabled_ui(false, |ui| number(ui, &mut 30, 0..=100, 0.0));
                unit(ui, "min");
            }
            SplitMode::ByMinutes(minutes) => {
                number(ui, minutes, SplitMode::MINUTES, 0.2);
                unit(ui, "min");
            }
            SplitMode::BySizeMb(mb) => {
                number(ui, mb, SplitMode::SIZE_MB, 10.0);
                unit(ui, "MB");
            }
        }
    });
}

/// The size recordings come out at with `c`, for a `source`-sized capture: a vertical canvas's
/// own size, or the source scaled down to the output resolution (never up).
pub(super) fn actual_output(c: &Config, source: Option<(u32, u32)>) -> Option<(u32, u32)> {
    if let Some(size) = c.canvas.size() {
        return Some(size);
    }
    source.map(|s| c.resolution.clamped().apply(s))
}

/// El bitrate de la grabación: propio, o el que da la calidad para lo que se captura ahora.
pub(super) fn recording_bitrate_row(ui: &mut egui::Ui, c: &mut Config, source: Option<(u32, u32)>) {
    let auto = actual_output(c, source).map_or(15_000, |(w, h)| c.quality.bitrate(w, h, c.fps) / 1000);
    setting(ui, tr!("Bitrate", "Bitrate"), |ui, _| {
        let mut custom = c.recording_bitrate_kbps.is_some();
        if check(ui, &mut custom, tr!("Propio", "Custom")).changed() {
            c.recording_bitrate_kbps = custom.then(|| auto.clamp(*RECORDING_BITRATE_KBPS.start(), *RECORDING_BITRATE_KBPS.end()));
        }
        match &mut c.recording_bitrate_kbps {
            Some(kbps) => number(ui, kbps, RECORDING_BITRATE_KBPS, 50.0),
            None => ui.add_enabled_ui(false, |ui| number(ui, &mut { auto }, 0..=auto.max(1), 0.0)).inner,
        };
        unit(ui, "kbps");
    });
}

/// La resolución y los cuadros por segundo, en Video.
pub(super) fn video_rows(ui: &mut egui::Ui, c: &mut Config, source: Option<(u32, u32)>) {
    ui.add_enabled_ui(!c.canvas.is_vertical(), |ui| {
        setting(ui, tr!("Resolución", "Resolution"), |ui, width| {
            let options: Vec<Resolution> = Resolution::ALL.into_iter().chain([if c.resolution.is_custom() { c.resolution } else { Resolution::CUSTOM_DEFAULT }]).collect();
            combo(ui, "res", &mut c.resolution, &options, |r| r.label().into(), width);
        });
        if let Resolution::Custom(width, height) = &mut c.resolution {
            setting(ui, tr!("Medida", "Size"), |ui, _| {
                number(ui, width, CUSTOM_WIDTH, 2.0);
                unit(ui, "×");
                number(ui, height, CUSTOM_HEIGHT, 2.0);
            });
        }
    });
    // A preset larger than the source leaves it as it is: say so.
    if !matches!(c.resolution, Resolution::Native | Resolution::Custom(..))
        && !c.canvas.is_vertical()
        && let Some((w, h)) = source.filter(|s| s.1 < c.resolution.apply((9999, 9999)).1)
    {
        aside(ui, &tr!("Sale en {}×{}: lo que se captura es más chico.", "It comes out at {}×{}: what is captured is smaller.", w & !1, h & !1), false);
    }
    setting(ui, tr!("Cuadros por segundo", "Frames per second"), |ui, width| {
        combo(ui, "fps", &mut c.fps, &[24, 30, 60, 120], |f| f.to_string(), width);
    });
    if c.fps >= 120 {
        aside(ui, tr!("120 pide una placa rápida. Si se pierden cuadros, usá 60.", "120 needs a fast card. If frames are lost, use 60."), true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_actual_output_is_the_source_scaled_down_never_up() {
        let mut c = Config::default();
        c.resolution = Resolution::P1080;
        assert_eq!(actual_output(&c, Some((1366, 768))), Some((1366, 768)), "1080p on a 1366 x 768 screen stays 1366 x 768");
        assert_eq!(actual_output(&c, Some((2560, 1440))), Some((1920, 1080)));
        assert_eq!(actual_output(&c, None), None);
        c.resolution = Resolution::Custom(1920, 1080);
        assert_eq!(actual_output(&c, Some((1366, 768))), Some((1920, 1080)), "Custom gives the exact size");
        c.canvas = crate::scene::CanvasMode::Vertical1080;
        assert_eq!(actual_output(&c, Some((1366, 768))), Some((1080, 1920)), "a vertical canvas has its own size");
    }

    #[test]
    fn the_catalog_answers_for_codecs_and_cards_it_has_not_listed() {
        let catalog = EncoderCatalog {
            adapters: vec![(7, "GPU".into())],
            encoders: vec![((VideoCodec::H264, None), vec![Encoder { name: "H264 Encoder MFT".into(), hardware: false }])],
        };
        assert!(catalog.available(VideoCodec::H264, None));
        assert!(!catalog.available(VideoCodec::Av1, None));
        assert!(catalog.encoders(VideoCodec::H264, Some(7)).is_empty());
    }
}
