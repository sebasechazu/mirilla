//! Settings › Output and › Video rows added for codecs, encoders, graphics cards, file names,
//! split recordings, custom resolutions and frame rates.

use std::sync::{Mutex, OnceLock};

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

#[cfg(windows)]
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

/// Elsewhere the encoder is the system's H.264 one, not chosen here.
#[cfg(not(windows))]
fn list_encoders() -> EncoderCatalog {
    let h264 = vec![Encoder { name: "H.264".into(), hardware: false }];
    EncoderCatalog { adapters: Vec::new(), encoders: vec![((VideoCodec::H264, None), h264)] }
}

/// Shared encoder picker row used in both Stream and Recording (same underlying preference).
pub(super) fn encoder_picker_row(ui: &mut egui::Ui, c: &mut Config, id_salt: &str) {
    let catalog = encoder_catalog(ui.ctx());
    ui.label(tr!("Codificador", "Encoder"));
    ui.vertical(|ui| {
        let auto = tr!("Automático (hardware preferido)", "Auto (Hardware preferred)");
        let software = tr!("Procesador (Software)", "CPU (Software)");
        let shown = match &c.video_encoder {
            EncoderPreference::Auto => auto.to_owned(),
            EncoderPreference::Software => software.to_owned(),
            EncoderPreference::Named(name) => name.clone(),
        };
        ComboBox::from_id_salt(id_salt).width(fit(ui, 360.0, 0.0)).selected_text(shown).show_ui(ui, |ui| {
            ui.selectable_value(&mut c.video_encoder, EncoderPreference::Auto, auto);
            match catalog {
                None => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(tr!("Buscando codificadores…", "Looking for encoders…"));
                    });
                }
                Some(catalog) => {
                    for encoder in catalog.encoders(c.video_codec, c.gpu_adapter).iter().filter(|e| e.hardware) {
                        ui.selectable_value(&mut c.video_encoder, EncoderPreference::Named(encoder.name.clone()), &encoder.name);
                    }
                }
            }
            ui.selectable_value(&mut c.video_encoder, EncoderPreference::Software, software);
        });
        if c.video_encoder == EncoderPreference::Software {
            ui.set_max_width(fit(ui, 360.0, 0.0));
            ui.add(
                egui::Label::new(
                    RichText::new(tr!(
                        "Codificar con el procesador gasta más CPU y puede bajar los fps del juego.",
                        "Encoding on the CPU uses more power and may lower game FPS."
                    ))
                    .small()
                    .color(AMBER),
                )
                .wrap(),
            );
        }
    });
    ui.end_row();
}

/// Codec and GPU adapter rows shown under Recording › Advanced.
pub(super) fn codec_and_gpu_rows(ui: &mut egui::Ui, c: &mut Config) {
    let catalog = encoder_catalog(ui.ctx());
    ui.label(tr!("Códec de vídeo", "Video Codec"));
    ui.vertical(|ui| {
        let available = |codec: VideoCodec| catalog.is_none_or(|k| k.available(codec, c.gpu_adapter));
        let label = |codec: VideoCodec| {
            if available(codec) { codec.label().to_owned() } else { format!("{} — {}", codec.label(), tr!("no disponible", "not available")) }
        };
        let before = c.video_codec;
        ComboBox::from_id_salt("video_codec").width(fit(ui, 260.0, 0.0)).selected_text(label(c.video_codec)).show_ui(ui, |ui| {
            for codec in VideoCodec::ALL {
                ui.add_enabled_ui(available(codec), |ui| ui.selectable_value(&mut c.video_codec, codec, label(codec)));
            }
        });
        if c.video_codec != before {
            c.video_encoder = EncoderPreference::Auto;
        }
        if !c.video_codec.streamable() {
            ui.set_max_width(fit(ui, 360.0, 0.0));
            ui.add(
                egui::Label::new(
                    RichText::new(tr!(
                        "HEVC y AV1 solo se usan para grabar y para el búfer de repetición: las transmisiones siempre van en H.264.",
                        "HEVC and AV1 apply to recording and the replay buffer only: streams are always H.264."
                    ))
                    .small()
                    .color(AMBER),
                )
                .wrap(),
            );
        }
    });
    ui.end_row();

    if let Some(catalog) = catalog
        && (catalog.adapters.len() > 1 || c.gpu_adapter.is_some())
    {
        ui.label(tr!("Tarjeta gráfica", "GPU Adapter"));
        let display = tr!("Automática (la de la pantalla)", "Auto (Display GPU)");
        let name = |luid: Option<u64>| match luid {
            None => display.to_owned(),
            Some(luid) => catalog
                .adapters
                .iter()
                .find(|a| a.0 == luid)
                .map_or_else(|| tr!("Tarjeta no conectada", "GPU not connected").to_owned(), |a| a.1.clone()),
        };
        let options: Vec<Option<u64>> = std::iter::once(None).chain(catalog.adapters.iter().map(|a| Some(a.0))).collect();
        let before = c.gpu_adapter;
        combo(ui, "gpu_adapter", &mut c.gpu_adapter, &options, name, 360.0);
        if c.gpu_adapter != before {
            c.video_encoder = EncoderPreference::Auto;
        }
        ui.end_row();
    }
}

/// The file name and split rows of Settings › Output (in its grid).
pub(super) fn file_rows(ui: &mut egui::Ui, c: &mut Config, scene: &str) {
    ui.label(tr!("Formato del nombre", "Filename Format"));
    ui.vertical(|ui| {
        ui.horizontal(|ui| {
            let reset = tr!("Restablecer", "Reset");
            ui.add(egui::TextEdit::singleline(&mut c.filename_template).hint_text(DEFAULT_FILENAME_TEMPLATE).desired_width(fit(ui, 260.0, button_width(ui, reset))))
                .on_hover_text(tr!(
                    "%Y año, %m mes, %d día, %H hora, %M minuto, %S segundo, %s escena",
                    "%Y year, %m month, %d day, %H hour, %M minute, %S second, %s scene"
                ));
            if ui.add_enabled(c.filename_template != DEFAULT_FILENAME_TEMPLATE, Button::new(reset)).clicked() {
                c.filename_template = DEFAULT_FILENAME_TEMPLATE.to_owned();
            }
        });
        let preview = format!("{}.mp4", file_stem(&c.filename_template, crate::platform::sys::local_time(), scene));
        ui.add(egui::Label::new(RichText::new(preview).small().color(TEXT_SECONDARY)).truncate());
    });
    ui.end_row();

    ui.label(tr!("Dividir la grabación", "Split Recording"));
    ui.horizontal(|ui| {
        let label = |mode: SplitMode| match mode {
            SplitMode::Off => tr!("No", "Off").to_owned(),
            SplitMode::ByMinutes(_) => tr!("Por tiempo", "By time").to_owned(),
            SplitMode::BySizeMb(_) => tr!("Por tamaño", "By size").to_owned(),
        };
        let mut kind = c.split_mode;
        let options = [SplitMode::Off, if let SplitMode::ByMinutes(_) = kind { kind } else { SplitMode::BY_MINUTES }, if let SplitMode::BySizeMb(_) = kind { kind } else { SplitMode::BY_SIZE }];
        combo(ui, "split_mode", &mut kind, &options, label, 140.0);
        c.split_mode = kind;
        match &mut c.split_mode {
            SplitMode::Off => {}
            SplitMode::ByMinutes(minutes) => {
                ui.add(egui::DragValue::new(minutes).range(SplitMode::MINUTES).suffix(" min"));
            }
            SplitMode::BySizeMb(mb) => {
                ui.add(egui::DragValue::new(mb).range(SplitMode::SIZE_MB).speed(10).suffix(" MB"));
            }
        }
    })
    .response
    .on_hover_text(tr!(
        "Cada parte empieza en un keyframe y se llama como la primera con _part02, _part03…",
        "Each part starts at a keyframe and is named after the first with _part02, _part03…"
    ));
    ui.end_row();
}

/// The size recordings come out at with `c`, for a `source`-sized capture: a vertical canvas's
/// own size, or the source scaled down to the output resolution (never up).
pub(super) fn actual_output(c: &Config, source: Option<(u32, u32)>) -> Option<(u32, u32)> {
    if let Some(size) = c.canvas.size() {
        return Some(size);
    }
    source.map(|s| c.resolution.clamped().apply(s))
}

/// Settings › Output: the recording's own video bitrate, or the quality's (shown, for what is
/// captured now). With the stream's encoder settings, the stream's bitrate is used instead.
pub(super) fn recording_bitrate_row(ui: &mut egui::Ui, c: &mut Config, source: Option<(u32, u32)>) {
    ui.label(tr!("Bitrate de grabación", "Recording Bitrate"));
    ui.add_enabled_ui(true, |ui| {
        ui.horizontal(|ui| {
            let mut custom = c.recording_bitrate_kbps.is_some();
            if ui.checkbox(&mut custom, tr!("Bitrate personalizado", "Custom bitrate")).changed() {
                let auto = actual_output(c, source).map_or(20_000, |(w, h)| c.quality.bitrate(w, h, c.fps) / 1000);
                c.recording_bitrate_kbps = custom.then(|| auto.clamp(*RECORDING_BITRATE_KBPS.start(), *RECORDING_BITRATE_KBPS.end()));
            }
            match &mut c.recording_bitrate_kbps {
                Some(kbps) => {
                    ui.add(egui::DragValue::new(kbps).range(RECORDING_BITRATE_KBPS).speed(100).suffix(" kbps")).on_hover_text(tr!(
                        "De 15000 a 50000 kbps para juegos rápidos lo más nítidos posible; los archivos crecen con él.",
                        "15000 to 50000 kbps keeps fast games sharpest; files grow with it."
                    ));
                }
                None => {
                    if let Some((w, h)) = actual_output(c, source) {
                        ui.label(RichText::new(tr!("Automático: {} kbps", "Automatic: {} kbps", c.quality.bitrate(w, h, c.fps) / 1000)).small().color(TEXT_SECONDARY));
                    }
                }
            }
        });
    })
    .response
    .on_disabled_hover_text(tr!("Las grabaciones usan el bitrate de vídeo de la transmisión.", "Recordings use the stream's video bitrate."));
    ui.end_row();
}

/// The resolution and frame rate rows of Settings › Video (in its grid).
pub(super) fn video_rows(ui: &mut egui::Ui, c: &mut Config, source: Option<(u32, u32)>) {
    ui.label(tr!("Resolución de salida (Escalada)", "Output (Scaled) Resolution"));
    let vertical = c.canvas.is_vertical();
    ui.add_enabled_ui(!vertical, |ui| {
        ui.vertical(|ui| {
            let options: Vec<Resolution> = Resolution::ALL.into_iter().chain([if c.resolution.is_custom() { c.resolution } else { Resolution::CUSTOM_DEFAULT }]).collect();
            combo(ui, "res", &mut c.resolution, &options, |r| r.label().into(), 200.0);
            if let Resolution::Custom(width, height) = &mut c.resolution {
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(width).range(CUSTOM_WIDTH).speed(2));
                    ui.label("×");
                    ui.add(egui::DragValue::new(height).range(CUSTOM_HEIGHT).speed(2));
                });
            }
            if let Some((w, h)) = actual_output(c, source) {
                ui.label(RichText::new(tr!("Salida real: {}×{}", "Actual output: {}×{}", w, h)).small().color(TEXT_SECONDARY));
            }
            // A preset larger than the source leaves it as it is: say so, and how to get that size.
            let preset_unused = !matches!(c.resolution, Resolution::Native | Resolution::Custom(..))
                && source.is_some_and(|s| c.resolution.apply(s) == (s.0 & !1, s.1 & !1));
            if preset_unused {
                ui.set_max_width(fit(ui, 360.0, 0.0));
                ui.add(
                    egui::Label::new(
                        RichText::new(tr!(
                            "Los preajustes solo reducen: una fuente más pequeña conserva su tamaño. Elige Personalizada para un tamaño exacto como 1920×1080.",
                            "Presets only scale down: a smaller source keeps its size. Choose Custom for an exact size such as 1920×1080."
                        ))
                        .small()
                        .color(TEXT_FAINT),
                    )
                    .wrap(),
                );
            }
        });
    })
    .response
    .on_disabled_hover_text(tr!("El lienzo vertical tiene su propio tamaño.", "A vertical canvas has its own size."));
    ui.end_row();
    ui.label(tr!("Valores comunes de FPS", "Common FPS Values"));
    ui.vertical(|ui| {
        combo(ui, "fps", &mut c.fps, &[24, 30, 60, 120], |f| f.to_string(), 200.0);
        if c.fps >= 120 {
            ui.set_max_width(fit(ui, 360.0, 0.0));
            ui.add(
                egui::Label::new(
                    RichText::new(tr!(
                        "120 FPS necesita una GPU y un codificador rápidos; si se pierden fotogramas, usa 60.",
                        "120 FPS needs a fast GPU and encoder; if frames are dropped, use 60."
                    ))
                    .small()
                    .color(AMBER),
                )
                .wrap(),
            );
        }
    });
    ui.end_row();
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
