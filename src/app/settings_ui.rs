//! Settings dialog types, pages and hotkey/device field helpers.

use eframe::egui::{self, Button, ComboBox, RichText, Stroke, vec2};

use crate::audio::Device;
use std::path::PathBuf;

use crate::config::{Config, HOTKEY_ACTIONS, Quality, RateControl, SECONDS_MOVE_UP, StreamService};
use crate::hotkeys;
use crate::i18n::{Language, tr};
use super::output_ui;
use super::stream_ui;
use super::theme::*;
use super::widgets::{button_width, combo, fit};
use super::{Action, App, hotkey_actions};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum SettingsPage {
    General,
    Stream,
    Output,
    Audio,
    Video,
    Hotkeys,
}

/// The Settings dialog edits a copy; tr!("Aceptar", "OK") applies it, tr!("Cancelar", "Cancel") discards it.
pub(super) struct SettingsDialog {
    pub(super) draft: Config,
    pub(super) page: SettingsPage,
    /// The hotkey row waiting for a key combination.
    pub(super) capturing: Option<usize>,
    pub(super) show_stream_key: bool,
    /// The size of what is captured now, for the actual output size and bitrate the settings
    /// would give.
    pub(super) source: Option<(u32, u32)>,
}


/// Opens a web page in the default browser (only the update check, on Windows, has any).
pub(super) fn open_url(url: &str) {
    crate::platform::sys::open_url(url);
}

pub(super) fn file_dialog(frame: &eframe::Frame) -> rfd::FileDialog {
    let dialog = rfd::FileDialog::new();
    // Windows keeps an owned modal dialog above its owner and disables input to the owner.
    if cfg!(windows) { dialog.set_parent(frame) } else { dialog }
}

/// Whether a settings page is locked while recording or streaming.
pub(super) fn locked_during_session(page: SettingsPage) -> bool {
    matches!(page, SettingsPage::Stream | SettingsPage::Output | SettingsPage::Video)
}

pub(super) fn settings_page(
    ui: &mut egui::Ui,
    dialog: &mut SettingsDialog,
    system: &[Device],
    mic: &[Device],
    frame: &eframe::Frame,
    twitch_auth_code: Option<&(String, String)>,
    start_twitch_auth: &mut bool,
) {
    let SettingsDialog { draft: c, page, capturing, show_stream_key, source } = dialog;
    let source = *source;
    let grid = |id: &str| egui::Grid::new(id).num_columns(2).spacing([16.0, 10.0]);
    match page {
        SettingsPage::General => {
            group_title(ui, "General");
            grid("general").show(ui, |ui| {
                ui.label(tr!("Idioma", "Language"));
                let options: Vec<_> = std::iter::once(None).chain(Language::ALL.map(Some)).collect();
                let name = |l: Option<Language>| match l {
                    None => tr!("Automático (idioma del sistema)", "Automatic (system language)").to_owned(),
                    Some(l) => l.name().to_owned(),
                };
                combo(ui, "language", &mut c.language, &options, name, 260.0);
                ui.end_row();
                ui.label(tr!("Bandeja del sistema", "System Tray"));
                ui.checkbox(&mut c.minimize_to_tray, tr!("Minimizar a la bandeja del sistema", "Minimize to the system tray"));
                ui.end_row();
                ui.label(tr!("Notificaciones", "Notifications"));
                ui.checkbox(&mut c.notifications, tr!("Mostrar notificaciones", "Show notifications"));
                ui.end_row();
                ui.label(tr!("Emisión", "Stream"));
                ui.vertical(|ui| {
                    ui.checkbox(&mut c.confirm_stream_start, tr!("Preguntar antes de iniciar la transmisión", "Ask before starting the stream"));
                    ui.checkbox(&mut c.confirm_stream_stop, tr!("Preguntar antes de detener la transmisión", "Ask before stopping the stream"));
                });
                ui.end_row();
                ui.label(tr!("Salida", "Output"));
                ui.vertical(|ui| {
                    ui.checkbox(&mut c.auto_record_when_streaming, tr!("Grabar automáticamente al transmitir", "Automatically record when streaming"));
                    ui.add_enabled_ui(c.auto_record_when_streaming, |ui| {
                        ui.checkbox(&mut c.keep_recording_when_stream_stops, tr!("Seguir grabando al detener la transmisión", "Keep recording when the stream stops"));
                    });
                });
                ui.end_row();
                ui.label(tr!("Actualizaciones", "Updates"));
                ui.checkbox(&mut c.check_updates, tr!("Buscar versiones nuevas al iniciar", "Check for new versions at startup"));
                ui.end_row();
            });
        }
        SettingsPage::Stream => {
            group_title(ui, tr!("Transmisión", "Stream"));
            grid("stream_service").show(ui, |ui| {
                ui.label(tr!("Servicio", "Service"));
                ui.horizontal(|ui| {
                    let mut selected = c.stream.service;
                    let dash_label = tr!("Panel", "Dashboard");
                    let width = fit(ui, 280.0, button_width(ui, dash_label));
                    combo(ui, "stream_service_combo", &mut selected, &StreamService::ALL, |s| s.label().into(), width);
                    if selected != c.stream.service {
                        c.stream.switch_service(selected);
                    }
                    let dash = c.stream.service.dashboard_url();
                    let btn = ui.add_enabled(dash.is_some(), Button::new(dash_label));
                    if let Some(url) = dash
                        && btn.on_hover_text(url).clicked()
                    {
                        open_url(url);
                    }
                });
                ui.end_row();
                ui.label(tr!("Servidor", "Server"));
                ui.add(
                    egui::TextEdit::singleline(&mut c.stream.server)
                        .hint_text("rtmps://... or rtmp://...")
                        .desired_width(280.0),
                );
                ui.end_row();
                ui.label(tr!("Clave de transmisión", "Stream Key"));
                ui.horizontal(|ui| {
                    let toggle_text = if *show_stream_key { tr!("Ocultar", "Hide") } else { tr!("Mostrar", "Show") };
                    let width = fit(ui, 280.0, button_width(ui, toggle_text));
                    ui.add(
                        egui::TextEdit::singleline(&mut c.stream.key)
                            .password(!*show_stream_key)
                            .desired_width(width),
                    );
                    if ui.button(toggle_text).clicked() {
                        *show_stream_key = !*show_stream_key;
                    }
                });
                ui.end_row();
                output_ui::encoder_picker_row(ui, c, "stream_video_encoder");
                ui.label(tr!("Reconexión", "Reconnect"));
                ui.checkbox(&mut c.stream.auto_reconnect, tr!("Reconectar automáticamente al desconectarse", "Reconnect automatically on disconnect"));
                ui.end_row();
            });
            ui.add_space(8.0);
            group_title(ui, tr!("Chat y alertas de Twitch", "Twitch Chat & Alerts"));
            grid("twitch_chat").show(ui, |ui| {
                ui.label("Client ID");
                ui.add(
                    egui::TextEdit::singleline(&mut c.twitch.client_id)
                        .hint_text(tr!("ID público de app de Twitch", "Public Twitch app Client ID"))
                        .desired_width(280.0),
                );
                ui.end_row();
                ui.label(tr!("Cuenta", "Account"));
                if c.twitch.has_credentials() {
                    let who = if c.twitch.login.is_empty() { c.twitch.user_id.clone() } else { c.twitch.login.clone() };
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(who).color(GREEN));
                        if ui.button(tr!("Desconectar", "Disconnect")).clicked() {
                            c.twitch.login.clear();
                            c.twitch.user_id.clear();
                            c.twitch.access_token.clear();
                            c.twitch.refresh_token.clear();
                        }
                    });
                } else if let Some((code, uri)) = twitch_auth_code {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(tr!("Ingresa este código en tu navegador: {}", "Enter this code in your browser: {}", code)).small().color(ACCENT));
                        ui.hyperlink(uri);
                    });
                } else {
                    let can_connect = !c.twitch.client_id.trim().is_empty();
                    if ui.add_enabled(can_connect, Button::new(tr!("Conectar con Twitch", "Connect Twitch"))).clicked() {
                        *start_twitch_auth = true;
                    }
                }
                ui.end_row();
            });
            ui.add_space(8.0);
            egui::CollapsingHeader::new(tr!("Avanzado", "Advanced"))
                .id_salt("stream_advanced")
                .default_open(false)
                .show(ui, |ui| {
                    grid("stream_encoding").show(ui, |ui| {
                        ui.label(tr!("Bitrate de vídeo", "Video Bitrate"));
                        ui.add(egui::DragValue::new(&mut c.stream.video_bitrate_kbps).range(500..=25_000).speed(50).suffix(" kbps"));
                        ui.end_row();
                        ui.label(tr!("Bitrate de audio", "Audio Bitrate"));
                        combo(ui, "stream_abr", &mut c.stream.audio_bitrate_kbps, &[96, 128, 160, 192], |b| format!("{b} kbps"), 160.0);
                        ui.end_row();
                        ui.label(tr!("Control de tasa", "Rate Control"));
                        combo(ui, "stream_rc", &mut c.stream.rate_control, &RateControl::ALL, |r| r.label().into(), 260.0);
                        ui.end_row();
                        ui.label(tr!("Intervalo de keyframes", "Keyframe Interval"));
                        ui.add(egui::DragValue::new(&mut c.stream.keyframe_interval_secs).range(1..=4).suffix(" s"));
                        ui.end_row();
                        stream_ui::delay_settings(ui, &mut c.stream);
                        ui.label(tr!("Calidad adaptable", "Adaptive bitrate"));
                        ui.checkbox(&mut c.adaptive_bitrate, tr!("Bajar la calidad si la conexión no alcanza (también afecta la grabación)", "Lower bitrate during congestion (also affects recording)"));
                        ui.end_row();
                    });
                    ui.add_space(8.0);
                    stream_ui::multistream_settings(ui, &mut c.stream, *show_stream_key);
                });
        }
        SettingsPage::Output => {
            group_title(ui, tr!("Grabación", "Recording"));
            grid("output").show(ui, |ui| {
                output_ui::encoder_picker_row(ui, c, "rec_video_encoder");
                ui.label(tr!("Ruta de grabación", "Recording Path"));
                ui.horizontal(|ui| {
                    let shown = crate::platform::sys::display_path(&c.output_dir);
                    let mut path = shown.display().to_string();
                    let editable = shown == c.output_dir;
                    let browse = tr!("Examinar", "Browse");
                    let width = fit(ui, 290.0, button_width(ui, browse));
                    let field = egui::TextEdit::singleline(&mut path).desired_width(width).interactive(editable);
                    if ui.add(field).changed() {
                        c.output_dir = PathBuf::from(path);
                    }
                    if ui.button(browse).clicked()
                        && let Some(dir) = file_dialog(frame).set_directory(&c.output_dir).pick_folder()
                    {
                        c.output_dir = dir;
                    }
                });
                ui.end_row();
                ui.label(tr!("Calidad de grabación", "Recording Quality"));
                combo(ui, "quality", &mut c.quality, &Quality::ALL, |q| q.label().into(), 360.0);
                ui.end_row();
                ui.label(tr!("Formato de grabación", "Recording Format"));
                ui.label("MP4");
                ui.end_row();
                ui.label(tr!("Repetición instantánea", "Instant Replay"));
                ui.add(egui::DragValue::new(&mut c.replay_seconds).range(5..=600).suffix(" s"));
                ui.end_row();
            });
            ui.add_space(8.0);
            egui::CollapsingHeader::new(tr!("Avanzado", "Advanced"))
                .id_salt("output_advanced")
                .default_open(false)
                .show(ui, |ui| {
                    grid("output_advanced_grid").show(ui, |ui| {
                        output_ui::codec_and_gpu_rows(ui, c);
                        output_ui::recording_bitrate_row(ui, c, source);
                        let scene = c.scenes.get(c.active_scene).map(|s| s.name.clone()).unwrap_or_default();
                        output_ui::file_rows(ui, c, &scene);
                        ui.label(tr!("Prioridad", "Priority"));
                        ui.checkbox(&mut c.high_priority_recording, tr!("Prioridad alta al grabar o transmitir", "Higher priority while recording or streaming"))
                            .on_hover_text(tr!("Evita perder cuadros cuando el juego usa toda la placa; desactívalo si le saca fps al juego.", "Reduces dropped frames when a game saturates the GPU; turn off if it lowers game FPS."));
                        ui.end_row();
                    });
                });
        }
        SettingsPage::Audio => {
            group_title(ui, tr!("Dispositivos de audio globales", "Global Audio Devices"));
            grid("audio").show(ui, |ui| {
                ui.label(tr!("Audio del escritorio", "Desktop Audio"));
                device_combo(ui, "sysdev", &mut c.system_audio, &mut c.system_device, system);
                ui.end_row();
                ui.label(tr!("Dispositivo de audio Mic/auxiliar", "Mic/Auxiliary Audio"));
                device_combo(ui, "micdev", &mut c.mic, &mut c.mic_device, mic);
                ui.end_row();
                ui.label("");
                ui.checkbox(&mut c.mic_denoise, tr!("Supresión de ruido del micrófono (RNNoise)", "Microphone noise suppression (RNNoise)"));
                ui.end_row();
            });
            ui.add_space(8.0);
            egui::CollapsingHeader::new(tr!("Avanzado", "Advanced"))
                .id_salt("audio_advanced")
                .default_open(false)
                .show(ui, |ui| {
                    grid("audio advanced").show(ui, |ui| {
                        ui.label(tr!("Dispositivo de monitorización", "Monitoring Device"));
                        output_combo(ui, "monitordev", &mut c.monitor_device, system);
                        ui.end_row();
                        ui.label(tr!("Pistas de audio", "Audio Tracks"));
                        ui.checkbox(&mut c.multi_track_audio, tr!("Grabar varias pistas de audio", "Record multiple audio tracks"))
                            .on_hover_text(tr!(
                                "Cada canal va a las pistas marcadas en sus filtros de audio. La pista 1 se transmite.",
                                "Each channel goes to the tracks ticked in its Audio Filters. Track 1 is streamed."
                            ));
                        ui.end_row();
                    });
                });
        }
        SettingsPage::Video => {
            group_title(ui, tr!("Vídeo", "Video"));
            grid("video").show(ui, |ui| {
                output_ui::video_rows(ui, c, source);
            });
            ui.add_space(10.0);
            group_title(ui, tr!("Calidad recomendada (Probar mi PC)", "Recommended Quality (Test My PC)"));
            let catalog = output_ui::encoder_catalog(ui.ctx());
            let upload_id = egui::Id::unique("mirilla_test_upload_kbps");
            let mut upload_kbps = ui.data(|d| d.get_temp::<u32>(upload_id).unwrap_or(0));
            let targets = 1 + c.stream.extra_targets.iter().filter(|t| t.enabled).count();
            inset_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                match catalog {
                    None => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(tr!("Detectando placa de video y codificadores…", "Detecting GPU and encoders…"));
                        });
                    }
                    Some(cat) => {
                        let has_hw = cat
                            .encoders(crate::config::VideoCodec::H264, c.gpu_adapter)
                            .iter()
                            .any(|e| e.hardware);
                        let hw_msg = if has_hw {
                            RichText::new(tr!("Codificador por hardware detectado (GPU).", "Hardware encoder detected (GPU).")).small().color(GREEN)
                        } else {
                            RichText::new(tr!("Sin codificador por hardware: se recomienda 720p a 30 fps.", "No hardware encoder: 720p at 30 fps is recommended.")).small().color(AMBER)
                        };
                        ui.label(hw_msg);
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(tr!("Tu subida (opcional):", "Your upload (optional):"));
                            ui.add(egui::DragValue::new(&mut upload_kbps).range(0..=100_000).speed(100).suffix(" kbps"));
                            if upload_kbps == 0 {
                                ui.label(RichText::new(tr!("(0 = sin límite)", "(0 = omit)")).small().color(TEXT_FAINT));
                            }
                        });
                        ui.data_mut(|d| d.insert_temp(upload_id, upload_kbps));
                        let measured = (upload_kbps > 0).then_some(upload_kbps);
                        if let Some(up) = measured {
                            let check = crate::perf::check_upload_sufficient(up, c.stream.video_bitrate_kbps, targets);
                            let (msg, color) = if check.enough {
                                (
                                    tr!(
                                        "Tu subida ({} kbps) alcanza para {} destino(s) (mínimo {} kbps con margen).",
                                        "Your upload ({} kbps) is enough for {} target(s) (minimum {} kbps with headroom).",
                                        check.measured_kbps,
                                        targets,
                                        check.required_kbps
                                    ),
                                    GREEN,
                                )
                            } else {
                                (
                                    tr!(
                                        "Tu subida ({} kbps) puede quedarse corta para {} destino(s) (se recomiendan {} kbps).",
                                        "Your upload ({} kbps) may be too low for {} target(s) ({} kbps recommended).",
                                        check.measured_kbps,
                                        targets,
                                        check.required_kbps
                                    ),
                                    AMBER,
                                )
                            };
                            ui.label(RichText::new(msg).small().color(color));
                        }
                        let rec = crate::perf::recommend_quality(has_hw, measured, targets);
                        ui.add_space(4.0);
                        let apply_label = tr!(
                            "Aplicar recomendada: {} · {} fps · {} kbps",
                            "Apply recommended: {} · {} fps · {} kbps",
                            rec.resolution.label(),
                            rec.fps,
                            rec.bitrate_kbps
                        );
                        if ui.button(apply_label).clicked() {
                            c.resolution = rec.resolution;
                            c.fps = rec.fps;
                            c.stream.video_bitrate_kbps = rec.bitrate_kbps;
                        }
                    }
                }
            });
            ui.add_space(8.0);
            egui::CollapsingHeader::new(tr!("Avanzado", "Advanced"))
                .id_salt("video_advanced")
                .default_open(false)
                .show(ui, |ui| {
                    grid("video_advanced_grid").show(ui, |ui| {
                        ui.label(tr!("Lienzo", "Canvas"));
                        combo(ui, "canvas", &mut c.canvas, &crate::scene::CanvasMode::ALL, |m| m.label().into(), 200.0);
                        ui.end_row();
                        if c.canvas.is_vertical() {
                            ui.label(tr!("Diseño vertical", "Vertical Layout"));
                            combo(ui, "vertical", &mut c.vertical_layout, &crate::scene::VerticalLayout::ALL, |l| l.label().into(), 200.0);
                            ui.end_row();
                        }
                        ui.label(tr!("FPS de la vista previa", "Preview FPS"));
                        combo(ui, "preview_fps", &mut c.preview_fps, &[5, 10, 15, 30, 60], |f| f.to_string(), 200.0);
                        ui.end_row();
                    });
                });
        }
        SettingsPage::Hotkeys => {
            group_title(ui, tr!("Atajos globales", "Global Hotkeys"));
            let scene_names = App::scene_hotkey_names(&c.scenes);
            let mut scene_keys = std::mem::take(&mut c.hotkeys.scenes);
            scene_keys.resize(scene_names.len(), None);
            let mut slots = c.hotkeys.slots_mut();
            // A second combination moves up when the first is cleared, or taken by another action.
            for (i, [first, second]) in slots.iter_mut().enumerate() {
                if SECONDS_MOVE_UP && first.is_none() && second.is_some() && !matches!(*capturing, Some(row) if row % HOTKEY_ACTIONS == i) {
                    **first = second.take();
                }
            }
            grid("hotkeys").show(ui, |ui| {
                let (mut firsts, mut seconds) = (Vec::new(), Vec::new());
                let mut set = None;
                // Rows 0 to 6 are the first combinations, 7 to 13 the second ones.
                for (i, ((name, action, _), [first, second])) in hotkey_actions().into_iter().zip(slots).enumerate() {
                    // Only push-to-talk can be a key alone: held, it types nothing; a toggle on
                    // Ctrl or Alt would fire with every combination that uses it.
                    let alone = matches!(action, Action::Talk(..));
                    let more = i + HOTKEY_ACTIONS;
                    let shown = second.is_some() || *capturing == Some(more);
                    ui.label(name);
                    let (now_set, add) = hotkey_field(ui, i, first, capturing, alone, first.is_some() && !shown);
                    if now_set {
                        set = Some(i);
                    }
                    if add {
                        wait_for_key(ui, capturing, more);
                    }
                    ui.end_row();
                    if shown || add {
                        ui.label("");
                        if hotkey_field(ui, more, second, capturing, alone, false).0 {
                            set = Some(more);
                        }
                        ui.end_row();
                    }
                    firsts.push(first);
                    seconds.push(second);
                }
                // Then the scenes' (rows from 2 × the actions on), one combination each.
                let mut scenes = Vec::new();
                for (n, (name, key)) in scene_names.iter().zip(scene_keys.iter_mut()).enumerate() {
                    let row = 2 * HOTKEY_ACTIONS + n;
                    ui.label(name);
                    if hotkey_field(ui, row, key, capturing, false, false).0 {
                        set = Some(row);
                    }
                    ui.end_row();
                    scenes.push(key);
                }
                if let Some(row) = set {
                    let mut slots: Vec<&mut Option<String>> = firsts.into_iter().chain(seconds).chain(scenes).collect();
                    take_from_others(&mut slots, row);
                }
            });
            while scene_keys.last().is_some_and(Option::is_none) {
                scene_keys.pop();
            }
            c.hotkeys.scenes = scene_keys;
            ui.add_space(6.0);
            ui.label(RichText::new(tr!("Funcionan aunque Mirilla esté minimizado o en segundo plano.", "They work even when Mirilla is minimized or in the background.")).small().color(TEXT_SECONDARY));
        }
    }
}


/// OBS-style device picker: "(Por defecto)", "Deshabilitado" or a specific device.
pub(super) fn device_combo(ui: &mut egui::Ui, id: &str, enabled: &mut bool, device: &mut Option<String>, devices: &[Device]) {
    let default = tr!("(Por defecto)", "Default");
    let disabled = tr!("Deshabilitado", "Disabled");
    let current = if !*enabled {
        disabled.to_owned()
    } else {
        device
            .as_ref()
            .and_then(|id| devices.iter().find(|d| &d.id == id))
            .map_or(default.to_owned(), |d| d.name.clone())
    };
    ComboBox::from_id_salt(id).width(fit(ui, 330.0, 0.0)).height(360.0).truncate().selected_text(current).show_ui(ui, |ui| {
        if ui.selectable_label(*enabled && device.is_none(), default).clicked() {
            (*enabled, *device) = (true, None);
        }
        if ui.selectable_label(!*enabled, disabled).clicked() {
            *enabled = false;
        }
        for d in devices {
            let selected = *enabled && device.as_deref() == Some(d.id.as_str());
            if ui.selectable_label(selected, &d.name).clicked() {
                (*enabled, *device) = (true, Some(d.id.clone()));
            }
        }
    });
}

/// The output monitored channels are heard on: Windows' default, or a chosen device.
pub(super) fn output_combo(ui: &mut egui::Ui, id: &str, device: &mut Option<String>, devices: &[Device]) {
    let default = tr!("(Por defecto)", "Default");
    let current = device.as_ref().and_then(|id| devices.iter().find(|d| &d.id == id)).map_or(default.to_owned(), |d| d.name.clone());
    ComboBox::from_id_salt(id).width(fit(ui, 330.0, 0.0)).height(360.0).truncate().selected_text(current).show_ui(ui, |ui| {
        if ui.selectable_label(device.is_none(), default).clicked() {
            *device = None;
        }
        for d in devices {
            if ui.selectable_label(device.as_deref() == Some(d.id.as_str()), &d.name).clicked() {
                *device = Some(d.id.clone());
            }
        }
    });
}

/// "(Ctrl+Alt+R)" or "(Ctrl+Alt+R, F9)" for tooltips, or nothing when unassigned.
pub(super) fn hotkey_hint(first: &Option<String>, second: &Option<String>) -> String {
    let set: Vec<&str> = [first, second].into_iter().filter_map(|h| h.as_deref()).collect();
    if set.is_empty() { String::new() } else { format!("({})", set.join(", ")) }
}

/// OBS-style hotkey field: click it, then press the combination; Escape cancels, × clears, and
/// `add` shows a + that asks for a second combination. Whether a new combination was just set,
/// and whether + was clicked.
/// `alone`: a key that can be a hotkey by itself (Ctrl, Alt, Shift, Caps Lock), pressed and let go
/// alone, is taken too (push-to-talk).
pub(super) fn hotkey_field(ui: &mut egui::Ui, row: usize, slot: &mut Option<String>, capturing: &mut Option<usize>, alone: bool, add: bool) -> (bool, bool) {
    let mut set = false;
    let mut added = false;
    ui.horizontal(|ui| {
        let waiting = *capturing == Some(row);
        let waited_on = egui::Id::unique(KEYS_WAITED_ON);
        if !waiting && ui.data(|d| d.get_temp::<KeyWait>(waited_on)).is_some_and(|wait| wait.row == row) {
            ui.data_mut(|d| d.remove::<KeyWait>(waited_on));
        }
        let text = if waiting {
            tr!("Pulsa una combinación…", "Press a combination…").to_owned()
        } else {
            slot.clone().unwrap_or_else(|| tr!("(ninguno)", "(none)").to_owned())
        };
        // Narrow buttons, so that × and + fit beside the longest names.
        ui.spacing_mut().button_padding.x = 5.0;
        // A rare very long combination still shows whole, the dialog growing for it. Room is
        // kept for + in every row, so the fields line up.
        let buttons = button_width(ui, "×") + ui.spacing().item_spacing.x + button_width(ui, "+");
        let width = fit(ui, 220.0, buttons);
        let button = Button::new(RichText::new(text).monospace()).min_size(vec2(width, 24.0));
        let button = if waiting { button.fill(ACCENT_WASH).stroke(Stroke::new(1.0, ACCENT)) } else { button.fill(RAISED) };
        if ui.add(button).clicked() {
            wait_for_key(ui, capturing, row);
        }
        if ui.add_enabled(slot.is_some(), Button::new("×")).on_hover_text(tr!("Quitar", "Clear")).clicked() {
            *slot = None;
        }
        if add && ui.button("+").on_hover_text(tr!("Añadir otra combinación", "Add another combination")).clicked() {
            added = true;
        }
        if waiting {
            let mut wait = match ui.data(|d| d.get_temp::<KeyWait>(waited_on)) {
                Some(wait) if wait.row == row => wait,
                _ => KeyWait { row, ..Default::default() },
            };
            let pressed = ui.input(|i| {
                // The window left: the keys it let go meanwhile (Alt of Alt+Tab, say) go unseen, or
                // are made-up releases that come with leaving. It starts over.
                if i.events.iter().any(|e| matches!(e, egui::Event::WindowFocused(false))) {
                    wait = KeyWait { row, ..Default::default() };
                    return None;
                }
                wait.frame(&i.events, alone)
            });
            if pressed.is_some() {
                ui.data_mut(|d| d.remove::<KeyWait>(waited_on));
            } else {
                ui.data_mut(|d| d.insert_temp(waited_on, wait));
            }
            if let Some(text) = pressed {
                if text.is_some() {
                    *slot = text;
                    set = true;
                }
                *capturing = None;
            }
        }
    });
    (set, added)
}

/// Where the waiting hotkey field keeps its `KeyWait`.
pub(super) const KEYS_WAITED_ON: &str = "keys waited on";

/// Makes the hotkey field of `row` wait for a key, none pressed yet.
pub(super) fn wait_for_key(ui: &egui::Ui, capturing: &mut Option<usize>, row: usize) {
    *capturing = Some(row);
    ui.data_mut(|d| d.remove::<KeyWait>(egui::Id::unique(KEYS_WAITED_ON)));
}

/// The keys a hotkey field has seen while it waits. Ctrl, Alt and Shift arrive as key presses of
/// their own before the actual key, so one let go is a key alone only if no other key was pressed
/// since all were last up: not after a combination that is refused (Shift+T) or that egui turns
/// into Copy, Cut or Paste. A key egui never tells of (Ctrl+V with nothing to paste, one another
/// application registered as a hotkey) counts when it is let go before the modifier or in the same
/// frame, and Windows is asked whether one is still down when the modifier goes first. One that a
/// keyboard hook swallows (AutoHotkey) cannot be seen at all. Keys are told apart by where
/// they are on the keyboard: one let go can be named after other modifiers than when pressed
/// (Shift+1 is "!" pressed and "1" let go if Shift goes first).
#[derive(Clone, Default)]
pub(super) struct KeyWait {
    row: usize,
    /// Pressed during the wait and not let go yet.
    down: Vec<egui::Key>,
    /// Pressed since `down` was last empty; `Copy` for a press egui did not tell.
    pressed: Vec<egui::Key>,
    /// Already held when the wait began (seen as they repeat).
    before: Vec<egui::Key>,
}

impl KeyWait {
    /// What a frame's events end the wait with, if they do. A key alone is not taken when a key
    /// whose press went unseen is let go after it in the same frame: let go after the modifier,
    /// but before Windows could be asked whether it is down.
    fn frame(&mut self, events: &[egui::Event], alone: bool) -> Option<Option<String>> {
        let place = |key: &egui::Key, physical_key: &Option<egui::Key>| physical_key.unwrap_or(*key);
        for (i, event) in events.iter().enumerate() {
            let Some(end) = self.event(event, alone) else { continue };
            let later = &events[i + 1..];
            let pressed_later: Vec<egui::Key> = later
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Key { key, physical_key, pressed: true, .. } => Some(place(key, physical_key)),
                    _ => None,
                })
                .collect();
            let unseen_let_go = later.iter().any(|e| {
                matches!(e, egui::Event::Key { key, physical_key, pressed: false, .. }
                    if !pressed_later.contains(&place(key, physical_key)) && !self.before.contains(&place(key, physical_key)))
            });
            if !(matches!(event, egui::Event::Key { pressed: false, .. }) && unseen_let_go) {
                return Some(end);
            }
        }
        None
    }

    /// What one event ends the wait with, if it does: a combination, a key alone (`alone`), or
    /// none (Escape).
    fn event(&mut self, event: &egui::Event, alone: bool) -> Option<Option<String>> {
        match event {
            egui::Event::Key { key: egui::Key::Escape, pressed: true, .. } => Some(None),
            egui::Event::Key { key, physical_key, pressed: true, repeat, modifiers } => {
                let place = physical_key.unwrap_or(*key);
                if self.down.contains(&place) || self.before.contains(&place) {
                    return None; // held down, repeating
                }
                if *repeat && self.down.is_empty() {
                    // Held since before the wait: egui saw it go down then.
                    self.before.push(place);
                    return None;
                }
                self.down.push(place);
                self.pressed.push(*key);
                hotkeys::format(*modifiers, *key).map(Some)
            }
            egui::Event::Key { key, physical_key, pressed: false, .. } => {
                let place = physical_key.unwrap_or(*key);
                if let Some(i) = self.before.iter().position(|k| *k == place) {
                    self.before.remove(i);
                    return None;
                }
                let Some(i) = self.down.iter().position(|k| *k == place) else {
                    // Its press went elsewhere (Ctrl+V with nothing to paste, another
                    // application's hotkey): another key all the same.
                    if !self.down.is_empty() {
                        self.pressed.push(egui::Key::Copy);
                    }
                    return None;
                };
                self.down.remove(i);
                // A key egui never told of may still be down (see `other_key_down`); not in tests,
                // where the keys are made up.
                let others = || !cfg!(test) && crate::platform::hotkeys::other_key_down();
                let set = if alone { key_alone(&self.pressed, *key).filter(|_| !others()).and_then(hotkeys::format_alone) } else { None };
                if self.down.is_empty() {
                    self.pressed.clear();
                }
                set.map(Some)
            }
            egui::Event::Copy | egui::Event::Cut | egui::Event::Paste(_) | egui::Event::PasteImage(_) => {
                if !self.down.is_empty() {
                    self.pressed.push(egui::Key::Copy);
                }
                None
            }
            _ => None,
        }
    }
}

/// The key alone that letting go of `key` gives, from the keys pressed since all were up: `key`,
/// if it was the only one. AltGr is Right Alt, also when Windows' made-up Left Ctrl that comes with it
/// gets through (a program with a keyboard hook can hold back the Right Alt it is told apart by),
/// as the hotkey then sees it.
pub(super) fn key_alone(pressed: &[egui::Key], key: egui::Key) -> Option<egui::Key> {
    use egui::Key::{AltRight, ControlLeft};
    match pressed {
        [only] if *only == key => Some(key),
        [a, b] if cfg!(windows) && matches!((*a, *b), (ControlLeft, AltRight) | (AltRight, ControlLeft)) && [ControlLeft, AltRight].contains(&key) => Some(AltRight),
        _ => None,
    }
}


/// A combination set for one action is taken from any other that had it: the system would
/// refuse the second registration, and blame another application.
pub(super) fn take_from_others(slots: &mut [&mut Option<String>], row: usize) {
    let taken = slots[row].clone();
    for (i, slot) in slots.iter_mut().enumerate() {
        if i != row && **slot == taken {
            **slot = None;
        }
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_stream_output_and_video_are_locked_during_session() {
        assert!(!locked_during_session(SettingsPage::General));
        assert!(locked_during_session(SettingsPage::Stream));
        assert!(locked_during_session(SettingsPage::Output));
        assert!(!locked_during_session(SettingsPage::Audio));
        assert!(locked_during_session(SettingsPage::Video));
        assert!(!locked_during_session(SettingsPage::Hotkeys));
    }
}
