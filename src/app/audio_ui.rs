//! The Audio Mixer's channels (Desktop Audio, Mic/Aux and each application captured on its
//! own), their Audio Filters window (filters, sync offset, monitoring and tracks), the monitor
//! and what keeps the inputs in step with the settings.

use super::icons::Icon;
use super::main_ui::{labelled, title_row};
use super::settings_ui::{mark, setting, small_button, unit};
use super::widgets::{check, combo, decimals, drop_menu, drop_menu_above, icon_button_sized, meter, number, pill_button, select, tool_window, volume_slider};
use super::*;
use crate::audio::{ChannelSettings, InputShared, MonitorMode, Monitor, TRACKS};
use crate::config::Destination;
use crate::dsp::{CompressorConfig, DuckingConfig, EqualizerConfig, SYNC_OFFSET_RANGE};

/// A mixer channel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ChannelId {
    Desktop,
    Mic,
    /// An application captured on its own, by executable.
    App(String),
}

/// One channel's meter: its ballistics and peak hold, per side.
#[derive(Clone, Copy, Debug)]
pub(super) struct ChannelMeter {
    pub level: f32,
    pub db: [f32; 2],
    pub peak_db: [f32; 2],
    pub hold: [f32; 2],
}

impl Default for ChannelMeter {
    fn default() -> Self {
        Self { level: 0.0, db: [-60.0; 2], peak_db: [-60.0; 2], hold: [0.0; 2] }
    }
}

impl ChannelMeter {
    /// Follows `peaks` (linear, after the volume) over `dt` seconds, as OBS's meters do.
    fn update(&mut self, peaks: [f32; 2], dt: f32) {
        const ATTACK_TAU: f32 = 0.045;
        const RELEASE_TAU: f32 = 0.25;
        const PEAK_FALLOFF_DB_PER_SEC: f32 = 23.53;
        let mut active_db = -60.0f32;
        for (ch, &peak) in peaks.iter().enumerate() {
            let target_db = (20.0 * peak.max(1e-6).log10()).clamp(-60.0, 0.0);
            let tau = if target_db >= self.db[ch] { ATTACK_TAU } else { RELEASE_TAU };
            let alpha = 1.0 - (-dt / tau).exp();
            self.db[ch] = (self.db[ch] + (target_db - self.db[ch]) * alpha).clamp(-60.0, 0.0);
            if self.db[ch] < -59.9 && target_db <= -60.0 {
                self.db[ch] = -60.0;
            }
            if target_db >= self.peak_db[ch] {
                self.peak_db[ch] = target_db;
                self.hold[ch] = 1.5;
            } else if self.hold[ch] > 0.0 {
                self.hold[ch] = (self.hold[ch] - dt).max(0.0);
            } else {
                self.peak_db[ch] = (self.peak_db[ch] - PEAK_FALLOFF_DB_PER_SEC * dt).max(self.db[ch]).max(-60.0);
            }
            active_db = active_db.max(self.db[ch]).max(self.peak_db[ch]);
        }
        self.level = if active_db <= -60.0 { 0.0 } else { 10.0f32.powf(active_db / 20.0) };
    }
}

/// What a channel row shows, gathered before drawing it (so drawing borrows nothing).
struct Row {
    id: ChannelId,
    label: String,
    enabled: bool,
    /// The application is not running: nothing to capture yet.
    not_running: bool,
    device: Option<String>,
    devices: Vec<Device>,
    input: Option<Arc<InputShared>>,
    volume: f32,
    muted: bool,
    /// Se oye en vivo y no queda en el VOD.
    live_only: bool,
}

/// Desktop audio leaves out the applications captured on their own, which it would otherwise
/// repeat, or else Mirilla's own monitor output (`exclude_self`), which it would record again
/// (an echo). Windows leaves out one process per stream: with several applications only the first
/// is left out (the mixer says so). Leaving a process out is not tied to an output device, so
/// with a chosen one (`system_device`) desktop audio stays that device's whole output.
pub(super) fn system_kind(apps: &[InputKind], system_device: Option<&str>, exclude_self: bool) -> InputKind {
    if system_device.is_some() {
        return InputKind::System;
    }
    match apps.first() {
        Some(InputKind::Application(pid)) => InputKind::SystemExcept(*pid),
        _ if exclude_self => InputKind::SystemExcept(std::process::id()),
        _ => InputKind::System,
    }
}

/// Whether monitoring on `monitor_device` (None: the default output) plays where desktop audio
/// captures from (`system_device`, None: the default output, whose id is `default_output`).
pub(super) fn same_output(monitor_device: Option<&str>, system_device: Option<&str>, default_output: Option<&str>) -> bool {
    let monitor = monitor_device.or(default_output);
    let desktop = system_device.or(default_output);
    match (monitor_device, system_device) {
        (None, None) => true,
        _ => monitor.is_some() && monitor == desktop,
    }
}

/// Lo que se pidió desde un canal, para hacerlo cuando ya se dibujaron todos.
enum Act {
    /// Otro dispositivo, y si queda prendido.
    Device(Option<String>, bool),
    Filters,
    Remove,
}

/// «Discord», de «discord.exe».
fn program_name(exe: &str) -> String {
    let name = exe.strip_suffix(".exe").or_else(|| exe.strip_suffix(".EXE")).unwrap_or(exe);
    let mut letters = name.chars();
    letters.next().map_or_else(String::new, |first| first.to_uppercase().chain(letters).collect())
}

fn live_only_text() -> &'static str {
    tr!("No dejarlo en el VOD de Twitch", "Keep it out of the Twitch VOD")
}

fn live_only_tip(live_only: bool) -> &'static str {
    if live_only {
        tr!("Se escucha en vivo, pero no queda en el video que guarda Twitch.", "It is heard live, but does not stay in the video Twitch keeps.")
    } else {
        tr!("Se escucha en vivo y queda en el video que guarda Twitch. Un clic lo saca del video.", "It is heard live and stays in the video Twitch keeps. Click to keep it out.")
    }
}

/// El volumen en decibeles, como lo da una consola.
fn volume_text(volume: f32) -> String {
    let gain = channel_gain(volume, false);
    if gain <= 1e-6 {
        return "-∞ dB".to_owned();
    }
    let db = 20.0 * gain.log10();
    // A drag that ends a hair off 100 % is still 0.0 dB, not -0.0.
    if db.abs() < 0.05 { "0.0 dB".to_owned() } else { format!("{db:+.1} dB") }
}

impl App {
    /// The live input of a channel.
    pub(super) fn channel_input(&self, id: &ChannelId) -> Option<&Input> {
        match id {
            ChannelId::Desktop => self.system.as_ref(),
            ChannelId::Mic => self.mic.as_ref(),
            ChannelId::App(exe) => self.app_inputs.iter().find(|(e, _)| e.eq_ignore_ascii_case(exe)).map(|(_, i)| i),
        }
    }

    fn channel_settings(&self, id: &ChannelId) -> Option<ChannelSettings> {
        match id {
            ChannelId::Desktop => Some(self.config.system_channel),
            ChannelId::Mic => Some(self.config.mic_channel),
            ChannelId::App(exe) => self.config.app_audios.iter().find(|a| a.exe.eq_ignore_ascii_case(exe)).map(|a| a.channel),
        }
    }

    fn set_channel_settings(&mut self, id: &ChannelId, settings: ChannelSettings) {
        let now_apart = self.channel_settings(id).is_some_and(|before| before.live_only != settings.live_only);
        match id {
            ChannelId::Desktop => self.config.system_channel = settings,
            ChannelId::Mic => self.config.mic_channel = settings,
            ChannelId::App(exe) => {
                if let Some(app) = self.config.app_audio_mut(exe) {
                    app.channel = settings;
                }
            }
        }
        self.audio_upkeep();
        // In a session too: what is heard only live has to leave desktop audio for the VOD.
        if now_apart && self.config.system_audio && self.system.as_ref().is_some_and(|s| s.kind != self.wanted_system_kind()) {
            self.restart_input(InputKind::System);
        }
    }

    pub(super) fn channel_label(&self, id: &ChannelId) -> String {
        match id {
            ChannelId::Desktop => tr!("Juego", "Game").to_owned(),
            ChannelId::Mic => tr!("Micrófono", "Mic").to_owned(),
            ChannelId::App(exe) => program_name(exe),
        }
    }

    /// The application inputs running, as kinds (for desktop audio's exclusion). First the ones to
    /// keep out of the VOD: desktop audio leaves out one, and would take the others there.
    pub(super) fn app_kinds(&self) -> Vec<InputKind> {
        let mut apps: Vec<&(String, Input)> = self.app_inputs.iter().collect();
        apps.sort_by_key(|(exe, _)| !self.live_only(exe));
        apps.into_iter().map(|(_, i)| i.kind).collect()
    }

    /// Whether the application `exe` is to be heard only live, if Twitch keeps a VOD.
    fn live_only(&self, exe: &str) -> bool {
        self.config.stream.streams_to(Destination::Twitch) && self.config.app_audios.iter().any(|a| a.channel.live_only && a.exe.eq_ignore_ascii_case(exe))
    }

    /// What the user has to know for the VOD to come out as asked, if anything.
    fn vod_note(&self) -> Option<String> {
        if let Some(name) = self.leaks_into_vod() {
            return Some(if self.config.system_device.is_some() {
                tr!(
                    "{} también se oye en «Juego» y quedaría en el VOD. Clic derecho en «Juego» y elegí «Predeterminado».",
                    "{} is also heard in 'Game' and would stay in the VOD. Right-click 'Game' and choose 'Default'.",
                    name
                )
            } else {
                tr!(
                    "{} también se oye en «Juego» y quedaría en el VOD: Windows deja sacar un solo programa de ahí.",
                    "{} is also heard in 'Game' and would stay in the VOD: Windows can leave only one program out of it.",
                    name
                )
            });
        }
        self.vod_audio_waits().then(|| tr!("Lo del VOD vale desde la próxima transmisión.", "The VOD setting counts from the next stream.").to_owned())
    }

    /// The first application to keep out of the VOD that desktop audio takes there anyway: it
    /// records a chosen device, or leaves out another application.
    fn leaks_into_vod(&self) -> Option<String> {
        let c = &self.config;
        if !c.system_audio || c.system_muted || c.system_channel.live_only {
            return None;
        }
        let kind = self.system.as_ref()?.kind;
        let left_out = |input: &Input| matches!((kind, input.kind), (InputKind::SystemExcept(a), InputKind::Application(b)) if a == b);
        self.app_inputs.iter().find(|(exe, input)| self.live_only(exe) && !left_out(input)).map(|(exe, _)| program_name(exe))
    }

    /// Whether desktop audio has to leave Mirilla's own monitor output out: something is
    /// monitored on the output desktop audio records.
    pub(super) fn monitor_echoes(&self) -> bool {
        self.config.monitoring() && same_output(self.config.monitor_device.as_deref(), self.system_device(), self.default_output.as_deref())
    }

    /// Whether Mirilla's own audio output (monitoring or chat sound) plays on the output desktop
    /// audio records, so desktop audio should leave Mirilla out (`SystemExcept(self)`).
    pub(super) fn self_audio_echoes(&self) -> bool {
        (self.config.monitoring() || self.config.chat_sound)
            && same_output(self.config.monitor_device.as_deref(), self.system_device(), self.default_output.as_deref())
    }

    /// The kind desktop audio should run as now.
    pub(super) fn wanted_system_kind(&self) -> InputKind {
        system_kind(&self.app_kinds(), self.system_device(), self.self_audio_echoes())
    }

    /// Monitoring may be heard again by desktop audio: it records the output monitored on and
    /// does not leave Mirilla out (it leaves out an application, or records a chosen device).
    pub(super) fn echo_risk(&self) -> bool {
        self.monitor_echoes()
            && self.config.system_audio
            && self.system.as_ref().is_some_and(|s| s.kind != InputKind::SystemExcept(std::process::id()))
    }

    /// Several applications are captured on their own while desktop audio runs: Windows lets
    /// desktop audio leave out only one, so the others are heard twice.
    pub(super) fn apps_doubled(&self) -> bool {
        self.app_inputs.len() >= 2 && self.config.system_audio && !self.config.system_muted && self.system.is_some()
    }

    /// Keeps the inputs in step with the settings, every frame: each channel's filters,
    /// monitoring and tracks, the monitor, and what desktop audio leaves out.
    pub(super) fn audio_upkeep(&mut self) {
        let pairs: Vec<(Option<Arc<InputShared>>, ChannelSettings)> = [
            (self.system.as_ref().map(|i| i.shared.clone()), self.config.system_channel),
            (self.mic.as_ref().map(|i| i.shared.clone()), self.config.mic_channel),
        ]
        .into_iter()
        .chain(self.app_inputs.iter().filter_map(|(exe, input)| {
            let app = self.config.app_audios.iter().find(|a| a.exe.eq_ignore_ascii_case(exe))?;
            Some((Some(input.shared.clone()), app.channel))
        }))
        .collect();
        for (input, settings) in pairs {
            if let Some(input) = input
                && input.settings() != settings.clamped()
            {
                input.set_settings(settings);
            }
        }
        self.refresh_monitor();
        // A session keeps desktop audio's kind until its applications change (`restart_app_audios`).
        if !self.is_session_active()
            && self.config.system_audio
            && self.system.as_ref().is_some_and(|s| s.kind != self.wanted_system_kind())
        {
            self.restart_input(InputKind::System);
        }
    }

    /// Starts, restarts or stops the monitor for the channels monitored now: no thread while
    /// nothing is.
    pub(super) fn refresh_monitor(&mut self) {
        let wanted: Vec<Arc<InputShared>> = [self.system.as_ref(), self.mic.as_ref()]
            .into_iter()
            .flatten()
            .chain(self.app_inputs.iter().map(|(_, i)| i))
            .filter(|i| i.shared.settings().monitor.monitored())
            .map(|i| i.shared.clone())
            .collect();
        if wanted.is_empty() {
            self.monitor = None;
            return;
        }
        let same = self.monitor.as_ref().is_some_and(|m| {
            m.is_alive()
                && m.device == self.config.monitor_device
                && m.inputs().len() == wanted.len()
                && m.inputs().iter().zip(&wanted).all(|(a, b)| Arc::ptr_eq(a, b))
        });
        if !same {
            let dead = self.monitor.as_ref().is_some_and(|m| !m.is_alive());
            let retry_now = !dead || self.app_audio_checked.elapsed() >= Duration::from_secs(2);
            let mics: Vec<Arc<InputShared>> = self.mic.iter().map(|m| m.shared.clone()).collect();
            if retry_now {
                self.monitor = None;
                self.monitor = Some(Monitor::start(self.config.monitor_device.clone(), wanted, mics));
            }
        }
    }

    /// Adds an application to capture on its own; false if it is there or there are 8.
    pub(super) fn add_app_audio(&mut self, exe: String) -> bool {
        let added = self.config.add_app_audio(exe);
        if added {
            self.restart_app_audios();
        }
        added
    }

    pub(super) fn remove_app_audio(&mut self, exe: &str) {
        self.config.app_audios.retain(|a| !a.exe.eq_ignore_ascii_case(exe));
        if self.audio_filters.as_ref() == Some(&ChannelId::App(exe.to_owned())) {
            self.audio_filters = None;
        }
        self.restart_app_audios();
    }

    /// El menú para sumar el audio de un programa, que abre `button`: el que se eligió.
    fn programs_menu(&mut self, ui: &egui::Ui, button: &egui::Response) -> Option<String> {
        if button.clicked() {
            self.audio_apps = capture::list_audio_apps();
        }
        drop_menu_above(ui, button, 260.0, |ui| {
            let free = |exe: &str| !self.config.app_audios.iter().any(|a| a.exe.eq_ignore_ascii_case(exe));
            let apps: Vec<_> = self.audio_apps.iter().filter(|app| free(&app.exe)).collect();
            if apps.is_empty() {
                ui.label(RichText::new(tr!("No hay otro programa con sonido", "No other program with sound")).color(TEXT_SECONDARY));
            }
            let listed = egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                apps.into_iter().find(|app| ui.add(Button::new(program_name(&app.exe)).truncate()).on_hover_text(&app.title).clicked()).map(|app| app.exe.clone())
            })
            .inner;
            // Un programa que todavía no está abierto se elige por su archivo.
            ui.separator();
            let other = ui.button(tr!("Otro programa…", "Another program…")).clicked();
            if other {
                ui.close();
            }
            listed.or_else(|| {
                other
                    .then(|| rfd::FileDialog::new().add_filter(tr!("Programas", "Programs"), &["exe"]).pick_file())
                    .flatten()
                    .and_then(|path| path.file_name().map(|name| name.to_string_lossy().into_owned()))
            })
        })
        .flatten()
    }

    fn rows(&self) -> Vec<Row> {
        let c = &self.config;
        let mut rows = vec![
            Row {
                id: ChannelId::Desktop,
                label: self.channel_label(&ChannelId::Desktop),
                enabled: c.system_audio,
                not_running: false,
                device: c.system_device.clone(),
                devices: self.system_devices.clone(),
                input: self.system.as_ref().map(|i| i.shared.clone()),
                volume: c.system_volume,
                muted: c.system_muted,
                live_only: c.system_channel.live_only,
            },
            Row {
                id: ChannelId::Mic,
                label: self.channel_label(&ChannelId::Mic),
                enabled: c.mic,
                not_running: false,
                device: c.mic_device.clone(),
                devices: self.mic_devices.clone(),
                input: self.mic.as_ref().map(|i| i.shared.clone()),
                volume: c.mic_volume,
                muted: c.mic_muted,
                live_only: c.mic_channel.live_only,
            },
        ];
        for app in &c.app_audios {
            let id = ChannelId::App(app.exe.clone());
            let input = self.channel_input(&id).map(|i| i.shared.clone());
            rows.push(Row {
                label: program_name(&app.exe),
                enabled: true,
                not_running: input.is_none(),
                device: None,
                devices: Vec::new(),
                input,
                volume: app.volume,
                muted: app.muted,
                live_only: app.channel.live_only,
                id,
            });
        }
        rows
    }

    /// «Audio»: un volumen por canal con scroll interno y el menú «+» abriendo hacia arriba.
    pub(super) fn audio_part(&mut self, ui: &mut egui::Ui, max_height: f32) {
        let k = scale(ui);
        let mut added = None;
        title_row(ui, tr!("Audio", "Audio"), |ui| {
            // Los filtros del micrófono, o del audio de la PC si no hay micrófono.
            if small_button(ui, tr!("Filtros", "Filters")).clicked() {
                self.audio_filters = Some(if self.config.mic { ChannelId::Mic } else { ChannelId::Desktop });
            }
            let room = self.config.app_audios.len() < crate::config::MAX_APP_AUDIO;
            let tip = if room { tr!("Agregar el audio de un programa", "Add a program's audio") } else { tr!("No entran más programas", "No room for more programs") };
            let add = icon_button_sized(ui, Icon::Plus, true, room, tip, 0.78);
            added = self.programs_menu(ui, &add);
        });
        ui.add_space(4.0 * k);

        let list_h = (max_height - 40.0 * k).max(60.0 * k);
        let dt = self.meter_last.elapsed().as_secs_f32().clamp(0.0, 0.1);
        self.meter_last = Instant::now();
        let rows = self.rows();
        self.meters.resize(rows.len(), ChannelMeter::default());
        let mut act = None;
        // Sin Twitch no hay VOD del que sacar nada.
        let twitch = self.config.stream.streams_to(Destination::Twitch);
        let mut live_only = None;
        let waiting_to_talk = self.mic_waiting_to_talk();
        let mic_warning = self.telemetry.mic_warning;
        let mut problems = Vec::new();
        egui::ScrollArea::vertical().id_salt("audio list").max_height(list_h).auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0 * k;
            // Arriba de todo: abajo, con varios canales, quedaría sin verse.
            if let Some(note) = self.vod_note() {
                ui.add(egui::Label::new(RichText::new(note).small().color(ACCENT)).wrap());
            }
            for (i, row) in rows.into_iter().enumerate() {
                // Waiting for the push-to-talk hotkey: shown and mixed as muted, but the mute button
                // keeps saying what it was set to.
                let waiting = row.id == ChannelId::Mic && waiting_to_talk;
                let (mut volume, mut muted) = (row.volume, row.muted);
                let live = row.input.as_ref().filter(|_| row.enabled);
                let state = &mut self.meters[i];
                match live {
                    Some(input) => {
                        let gain = channel_gain(volume, muted || waiting);
                        let (left, right) = input.stereo_peaks();
                        state.update([left * gain, right * gain], dt);
                    }
                    None => *state = ChannelMeter::default(),
                }
                let level = state.db;
                let whole_row = ui.push_id(i, |ui| {
                    labelled(ui, &row.label, |ui, width| {
                        // «Silenciar» está siempre en el micrófono; en los demás, solo para deshacerlo.
                        let text = if muted { tr!("Silenciado", "Muted") } else { tr!("Silenciar", "Mute") };
                        let font = if muted { bold_font(16.0 * k) } else { FontId::proportional(16.0 * k) };
                        let button = if !row.enabled {
                            Some(tr!("Prender", "Turn on"))
                        } else if muted || row.id == ChannelId::Mic {
                            Some(text)
                        } else {
                            None
                        };
                        let button_width = button.map_or(0.0, |text| text_width(ui, text, font) + 32.0 * k);
                        let close = if matches!(row.id, ChannelId::App(_)) { 34.0 * k } else { 0.0 };
                        // La música es lo que más se quiere sacar del VOD: en un programa, a la vista.
                        let vod = (twitch && close > 0.0).then(|| if row.live_only { tr!("Sin VOD", "No VOD") } else { tr!("Con VOD", "In VOD") });
                        let vod_width = vod.map_or(0.0, |_| [tr!("Sin VOD", "No VOD"), tr!("Con VOD", "In VOD")].map(|text| text_width(ui, text, bold_font(16.0 * k))).into_iter().fold(0.0, f32::max) + 28.0 * k);
                        let gaps = 8.0 * k * [button.is_some(), vod.is_some(), close > 0.0].into_iter().filter(|shown| *shown).count() as f32;
                        let width = (width - button_width - vod_width - close - gaps).max(40.0 * k);
                        let silent = muted || waiting || live.is_none();
                        let at = ui.cursor().min;
                        let changed = ui.add_enabled_ui(live.is_some(), |ui| volume_slider(ui, &mut volume, silent, width, &row.label)).inner;
                        let center = ui.max_rect().center().y;
                        meter(ui, Rect::from_min_size(pos2(at.x, center + 12.0 * k), vec2(width, 3.0 * k)), level, silent);
                        let mut toggled = false;
                        if let Some(text) = button {
                            let rounded = pill_button(ui, text, muted && row.enabled, vec2(button_width, 30.0 * k));
                            if row.enabled {
                                toggled = rounded.clicked();
                            } else if rounded.clicked() {
                                act = Some((row.id.clone(), Act::Device(row.device.clone(), true)));
                            }
                        }
                        if let Some(text) = vod
                            && pill_button(ui, text, row.live_only, vec2(vod_width, 30.0 * k)).on_hover_text(live_only_tip(row.live_only)).clicked()
                        {
                            live_only = Some((row.id.clone(), !row.live_only));
                        }
                        if close > 0.0 && icon_button_sized(ui, Icon::Close, false, true, tr!("Quitar", "Remove"), 0.72).clicked() {
                            act = Some((row.id.clone(), Act::Remove));
                        }
                        if toggled {
                            muted = !muted;
                        }
                        if (changed || toggled)
                            && let Some(input) = live
                        {
                            input.set_gain(channel_gain(volume, muted || waiting));
                        }
                    });
                    ui.min_rect()
                });
                // El nombre: con el puntero dice qué es, y con el clic derecho da lo demás.
                let label = Rect::from_min_size(whole_row.inner.min, vec2(78.0 * k, whole_row.inner.height()));
                let label = ui.interact(label, ui.scope_id().with(("channel", i)), Sense::click());
                label.context_menu(|ui| {
                    menu_look(ui, k * 0.86);
                    if row.enabled && menu_check(ui, &mut muted, tr!("Silenciar", "Mute")).clicked() {
                        if let Some(input) = live {
                            input.set_gain(channel_gain(volume, muted || waiting));
                        }
                        ui.close();
                    }
                    if twitch {
                        let mut on = row.live_only;
                        if menu_check(ui, &mut on, live_only_text()).clicked() {
                            live_only = Some((row.id.clone(), on));
                            ui.close();
                        }
                    }
                    if ui.button(tr!("Filtros…", "Filters…")).clicked() {
                        act = Some((row.id.clone(), Act::Filters));
                        ui.close();
                    }
                    if matches!(row.id, ChannelId::App(_)) {
                        return;
                    }
                    ui.separator();
                    if let Some(chosen) = device_menu(ui, &row) {
                        act = Some((row.id.clone(), chosen));
                    }
                });
                let about = match &row.id {
                    ChannelId::Desktop => tr!("Todo lo que suena en la PC", "Everything the PC plays").to_owned(),
                    ChannelId::Mic => tr!("Tu micrófono", "Your microphone").to_owned(),
                    ChannelId::App(exe) => exe.clone(),
                };
                label.on_hover_text(format!("{about} · {}\n{}", volume_text(volume), tr!("Clic derecho para ver sus opciones", "Right-click for its options")));
                // El micrófono abierto: su nombre, y un clic para cambiarlo aunque se esté grabando.
                if row.id == ChannelId::Mic
                    && row.enabled
                    && let Some(name) = row.input.as_ref().and_then(|input| input.device_name())
                {
                    let drawn = ui.add(egui::Label::new(RichText::new(name).small().color(TEXT_SECONDARY)).truncate());
                    let name = ui
                        .interact(drawn.rect, ui.scope_id().with("mic device"), Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(tr!("El micrófono que se está usando. Clic para cambiarlo.", "The microphone in use. Click to change it."));
                    // Al abrirlo se vuelve a preguntar por los dispositivos: lo recién enchufado aparece.
                    if name.clicked() {
                        let ctx = ui.ctx().clone();
                        self.refresh_devices_async(&ctx);
                    }
                    if let Some(chosen) = drop_menu(ui, &name, 260.0, |ui| device_menu(ui, &row)).flatten() {
                        act = Some((row.id.clone(), chosen));
                    }
                }
                if let Some(e) = live.and_then(|input| input.error()) {
                    problems.push((format!("{}: {e}", row.label), RED));
                }
                if row.not_running {
                    problems.push((tr!("{} no está abierto.", "{} is not running.", row.label), TEXT_SECONDARY));
                }
                if row.id == ChannelId::Mic && mic_warning {
                    problems.push((tr!("Estás hablando con el micrófono silenciado.", "You are talking with the microphone muted.").to_owned(), ACCENT));
                }
                self.set_volume(&row.id, volume, muted);
            }
            // El «+» solo no dice que sirve para esto: hasta que haya un programa, va con palabras.
            if self.config.app_audios.is_empty() {
                let text = RichText::new(tr!("+ Agregar un programa, como Spotify", "+ Add a program, like Spotify")).size(14.5 * k);
                let add = ui.link(text).on_hover_text(tr!("Su audio va aparte, con su volumen y sus opciones", "Its audio goes apart, with its own volume and options"));
                added = added.take().or_else(|| self.programs_menu(ui, &add));
            }
            if matches!(&self.rec, RecState::Active { mixer: Some(mixer), .. } if mixer.limiting()) {
                problems.push((tr!("El sonido está al límite: bajá algún volumen.", "The sound is at its limit: lower a volume.").to_owned(), RED));
            }
            if self.echo_risk() {
                problems.push((
                    tr!(
                        "Te estás escuchando por la misma salida que se graba: puede hacer eco. Elegí otra en Ajustes › Audio.",
                        "You are monitoring on the output being recorded: it may echo. Choose another in Settings › Audio."
                    )
                    .to_owned(),
                    ACCENT,
                ));
            }
            if let Some(e) = self.monitor.as_ref().and_then(Monitor::error) {
                problems.push((tr!("No te podés escuchar: {}", "Audio monitoring: {}", e), RED));
            }
            if self.apps_doubled() {
                problems.push((
                    tr!(
                        "Con varios programas aparte, algunos se oyen dos veces. Silenciá «Juego» para que no pase.",
                        "With several programs captured apart, some are heard twice. Mute 'Game' to avoid it."
                    )
                    .to_owned(),
                    ACCENT,
                ));
            }
            for (text, color) in problems {
                ui.add_space(4.0 * k);
                ui.add(egui::Label::new(RichText::new(text).small().color(color)).wrap());
            }
        });
        if let Some(exe) = added {
            self.add_app_audio(exe);
        }
        if let Some((id, on)) = live_only
            && let Some(settings) = self.channel_settings(&id)
        {
            self.set_channel_settings(&id, ChannelSettings { live_only: on, ..settings });
        }
        match act {
            Some((ChannelId::Desktop, Act::Device(device, enabled))) => {
                (self.config.system_audio, self.config.system_device) = (enabled, device);
                self.restart_input(InputKind::System);
            }
            Some((ChannelId::Mic, Act::Device(device, enabled))) => {
                (self.config.mic, self.config.mic_device) = (enabled, device);
                self.restart_input(InputKind::Microphone);
            }
            Some((ChannelId::App(exe), Act::Remove)) => self.remove_app_audio(&exe),
            Some((id, Act::Filters)) => self.audio_filters = Some(id),
            _ => {}
        }
    }

    fn set_volume(&mut self, id: &ChannelId, volume: f32, muted: bool) {
        let c = &mut self.config;
        match id {
            ChannelId::Desktop => (c.system_volume, c.system_muted) = (volume, muted),
            ChannelId::Mic => (c.mic_volume, c.mic_muted) = (volume, muted),
            ChannelId::App(exe) => {
                if let Some(app) = c.app_audio_mut(exe) {
                    (app.volume, app.muted) = (volume, muted);
                }
            }
        }
    }

    /// Los canales que tienen filtros: el audio de la PC, el micrófono y cada programa capturado.
    pub(super) fn filter_channels(&self) -> Vec<ChannelId> {
        [ChannelId::Desktop, ChannelId::Mic].into_iter().chain(self.config.app_audios.iter().map(|a| ChannelId::App(a.exe.clone()))).collect()
    }

    /// El renglón para pasar de un canal a otro en sus filtros: muestra `chosen` y devuelve el que
    /// se eligió, si se eligió otro.
    pub(super) fn channel_row(&self, ui: &mut egui::Ui, chosen: &ChannelId) -> Option<ChannelId> {
        let channels = self.filter_channels();
        let mut n = channels.iter().position(|c| c == chosen).unwrap_or(0);
        let name = |n: usize| self.channel_label(&channels[n]);
        setting(ui, tr!("Canal", "Channel"), |ui, width| {
            let shown = name(n);
            select(ui, "filters channel", width, &shown, |ui| {
                for i in 0..channels.len() {
                    let _ = ui.selectable_value(&mut n, i, name(i));
                }
            });
        });
        (channels[n] != *chosen).then(|| channels[n].clone())
    }

    /// Los filtros del canal elegido con el clic derecho, sin salir de la pantalla grande. Los mismos
    /// están en Ajustes › Audio.
    pub(super) fn audio_filters_window(&mut self, ctx: &egui::Context) {
        let Some(mut id) = self.audio_filters.clone() else { return };
        if self.channel_settings(&id).is_none() {
            self.audio_filters = None;
            return;
        }
        let title = tr!("Filtros: {}", "Filters: {}", self.channel_label(&id));
        let open = tool_window(ctx, "audio filters", &title, 440.0, |ui| {
            // De un canal a otro sin cerrar la ventana.
            if let Some(picked) = self.channel_row(ui, &id) {
                self.audio_filters = Some(picked.clone());
                id = picked;
            }
            if id == ChannelId::Mic {
                let mut denoise = self.config.mic_denoise;
                if mark(ui, &mut denoise, tr!("Quitar el ruido del micrófono", "Remove the microphone's noise")).changed() {
                    self.config.mic_denoise = denoise;
                    if let Some(mic) = &self.mic {
                        mic.shared.set_denoise(denoise);
                    }
                }
            }
            self.channel_filters(ui, &id);
        });
        if !open {
            self.audio_filters = None;
        }
    }

    /// Los filtros de un canal: every change applies at the next block (10 ms), while recording or
    /// live too. Los números de cada uno se ven cuando está prendido.
    pub(super) fn channel_filters(&mut self, ui: &mut egui::Ui, id: &ChannelId) {
        let Some(before) = self.channel_settings(id) else { return };
        let mut s = before;
        let input = self.channel_input(id).map(|i| i.shared.clone());
        let f = &mut s.filters;
        ui.push_id(format!("{id:?}"), |ui| {
            if self.config.stream.streams_to(Destination::Twitch) {
                mark(ui, &mut s.live_only, live_only_text()).on_hover_text(live_only_tip(true));
            }
            mark(ui, &mut f.mono, tr!("Mezclar a mono", "Mix to mono"))
                .on_hover_text(tr!("Para un micrófono de un canal que solo se oye por la izquierda.", "For a one-channel microphone heard only on the left."));
            let gate = mark(ui, &mut f.gate.enabled, tr!("Puerta de ruido", "Noise gate"));
            if f.gate.enabled {
                let open = input.as_ref().is_none_or(|i| i.gate_open());
                gate.on_hover_text(if open { tr!("Ahora está abierta", "Open now") } else { tr!("Ahora está cerrada", "Closed now") });
                numbers(ui, |ui| {
                    amount(ui, tr!("Se cierra a", "Closes at"), &mut f.gate.close_threshold_db, -96.0..=0.0, "dB");
                    amount(ui, tr!("Se abre a", "Opens at"), &mut f.gate.open_threshold_db, -96.0..=0.0, "dB");
                    amount(ui, tr!("Ataque", "Attack"), &mut f.gate.attack_ms, 0.0..=1000.0, "ms");
                    amount(ui, tr!("Retención", "Hold"), &mut f.gate.hold_ms, 0.0..=5000.0, "ms");
                    amount(ui, tr!("Liberación", "Release"), &mut f.gate.release_ms, 0.0..=5000.0, "ms");
                });
            }
            mark(ui, &mut f.equalizer.enabled, tr!("Ecualizador", "Equalizer"));
            if f.equalizer.enabled {
                numbers(ui, |ui| {
                    amount(ui, tr!("Graves", "Lows"), &mut f.equalizer.low_db, EqualizerConfig::GAIN, "dB");
                    amount(ui, tr!("Medios", "Mids"), &mut f.equalizer.mid_db, EqualizerConfig::GAIN, "dB");
                    amount(ui, tr!("Agudos", "Highs"), &mut f.equalizer.high_db, EqualizerConfig::GAIN, "dB");
                });
            }
            let compressor = mark(ui, &mut f.compressor.enabled, tr!("Compresor", "Compressor"));
            if f.compressor.enabled {
                let reduction = input.as_ref().map_or(0.0, |i| i.gain_reduction_db());
                compressor.on_hover_text(tr!("Ahora baja {:.1} dB", "Lowering {:.1} dB now", reduction));
                numbers(ui, |ui| {
                    amount(ui, tr!("Proporción", "Ratio"), &mut f.compressor.ratio, CompressorConfig::RATIO, ": 1");
                    amount(ui, tr!("Umbral", "Threshold"), &mut f.compressor.threshold_db, -60.0..=0.0, "dB");
                    amount(ui, tr!("Ataque", "Attack"), &mut f.compressor.attack_ms, 0.0..=1000.0, "ms");
                    amount(ui, tr!("Liberación", "Release"), &mut f.compressor.release_ms, 0.0..=5000.0, "ms");
                    amount(ui, tr!("Ganancia", "Gain"), &mut f.compressor.output_gain_db, CompressorConfig::OUTPUT_GAIN, "dB");
                });
            }
            if *id != ChannelId::Mic {
                mark(ui, &mut f.ducking.enabled, tr!("Bajar cuando hablo", "Lower while I talk"));
                if f.ducking.enabled {
                    numbers(ui, |ui| {
                        amount(ui, tr!("Cuando el micrófono pasa", "When the microphone goes over"), &mut f.ducking.threshold_db, -96.0..=0.0, "dB");
                        amount(ui, tr!("Bajar", "Lower by"), &mut f.ducking.amount_db, DuckingConfig::AMOUNT, "dB");
                        amount(ui, tr!("Ataque", "Attack"), &mut f.ducking.attack_ms, 0.0..=1000.0, "ms");
                        amount(ui, tr!("Retención", "Hold"), &mut f.ducking.hold_ms, 0.0..=5000.0, "ms");
                        amount(ui, tr!("Liberación", "Release"), &mut f.ducking.release_ms, 0.0..=5000.0, "ms");
                    });
                }
            }
            setting(ui, tr!("Desfase", "Sync offset"), |ui, _| {
                number(ui, &mut f.sync_offset_ms, SYNC_OFFSET_RANGE, 1.0);
                unit(ui, "ms");
            });
            setting(ui, tr!("Escucharlo", "Listen to it"), |ui, width| {
                combo(ui, "monitoring", &mut s.monitor, &MonitorMode::ALL, |m| m.label().to_owned(), width);
            });
            if self.config.multi_track_audio {
                setting(ui, tr!("Pistas", "Tracks"), |ui, _| {
                    for t in 0..TRACKS {
                        let mut on = s.tracks.has(t);
                        if check(ui, &mut on, &(t + 1).to_string()).changed() {
                            s.tracks.set(t, on);
                        }
                    }
                });
            }
        });
        if s != before {
            self.set_channel_settings(id, s.clamped());
        }
    }
}

/// Los dispositivos de un canal: Predeterminado, cada uno y Desactivado. Cierra el menú al elegir.
fn device_menu(ui: &mut egui::Ui, row: &Row) -> Option<Act> {
    let mut chosen = None;
    if ui.selectable_label(row.enabled && row.device.is_none(), tr!("Predeterminado", "Default")).clicked() {
        chosen = Some(Act::Device(None, true));
    }
    for d in &row.devices {
        let selected = row.enabled && row.device.as_deref() == Some(d.id.as_str());
        if ui.selectable_label(selected, &d.name).clicked() {
            chosen = Some(Act::Device(Some(d.id.clone()), true));
        }
    }
    if ui.selectable_label(!row.enabled, tr!("Desactivado", "Disabled")).clicked() {
        chosen = Some(Act::Device(row.device.clone(), false));
    }
    if chosen.is_some() {
        ui.close();
    }
    chosen
}

/// Los números de un filtro prendido, debajo de una raya.
fn numbers(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    let y = ui.cursor().min.y.round() + 0.5;
    ui.painter().hline(ui.max_rect().x_range(), y, Stroke::new(1.0, RAISED));
    add(ui);
}

fn amount(ui: &mut egui::Ui, name: &str, value: &mut f32, range: std::ops::RangeInclusive<f32>, of: &str) {
    setting(ui, name, |ui, _| {
        let speed = f64::from(range.end() - range.start()) / 500.0;
        decimals(ui, value, range, speed, 1, 110.0);
        unit(ui, of);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{AppAudioConfig, MAX_APP_AUDIO};

    #[test]
    fn desktop_audio_leaves_out_one_application_or_else_mirilla_itself() {
        let me = InputKind::SystemExcept(std::process::id());
        assert_eq!(system_kind(&[InputKind::Application(42)], None, false), InputKind::SystemExcept(42));
        assert_eq!(system_kind(&[], None, false), InputKind::System, "no application captured");
        assert_eq!(system_kind(&[InputKind::Application(42)], Some("speakers"), true), InputKind::System, "a chosen output device");
        // Monitoring on the output it records: Mirilla's own sound is left out, no echo.
        assert_eq!(system_kind(&[], None, true), me);
        // Windows leaves out one process: the first application (the mixer warns of the rest).
        assert_eq!(system_kind(&[InputKind::Application(1), InputKind::Application(2)], None, true), InputKind::SystemExcept(1));
    }

    #[test]
    fn the_monitor_echoes_only_on_the_output_desktop_audio_records() {
        assert!(same_output(None, None, Some("speakers")), "both on the default output");
        assert!(same_output(None, None, None));
        assert!(same_output(Some("speakers"), None, Some("speakers")), "the default output, chosen by name");
        assert!(!same_output(Some("headphones"), None, Some("speakers")), "headphones apart: no echo");
        assert!(same_output(Some("usb"), Some("usb"), Some("speakers")));
        assert!(!same_output(None, Some("usb"), Some("speakers")));
    }

    #[test]
    fn desktop_audio_leaves_out_first_what_stays_out_of_the_vod() {
        let mut app = crate::app::tests::test_app();
        app.config.stream.stream_to(Destination::Twitch, true);
        app.config.system_audio = true;
        for (exe, pid) in [("discord.exe", 1), ("spotify.exe", 2), ("vlc.exe", 3)] {
            app.config.add_app_audio(exe.into());
            app.app_inputs.push((exe.into(), Input::idle(InputKind::Application(pid))));
        }
        assert_eq!(app.wanted_system_kind(), InputKind::SystemExcept(1), "nothing marked: the first");
        assert!(!app.config.wants_vod_audio());
        app.config.app_audio_mut("spotify.exe").unwrap().channel.live_only = true;
        assert!(app.config.wants_vod_audio());
        assert_eq!(app.wanted_system_kind(), InputKind::SystemExcept(2), "the music, not to reach the VOD through desktop audio");
        app.system = Some(Input::idle(InputKind::SystemExcept(2)));
        assert_eq!(app.leaks_into_vod(), None);
        // A second one marked: Windows leaves only one out, and that is said.
        app.config.app_audio_mut("vlc.exe").unwrap().channel.live_only = true;
        assert_eq!(app.leaks_into_vod().as_deref(), Some("Vlc"));
        app.config.system_muted = true;
        assert_eq!(app.leaks_into_vod(), None, "desktop audio muted: nothing goes through it");
        app.config.system_muted = false;
        // A chosen output device is recorded whole.
        app.system = Some(Input::idle(InputKind::System));
        assert_eq!(app.leaks_into_vod().as_deref(), Some("Spotify"));
        // Only YouTube: there is no such VOD.
        app.config.stream.stream_to(Destination::Twitch, false);
        assert!(!app.config.wants_vod_audio() && app.leaks_into_vod().is_none());
    }

    #[test]
    fn a_meter_falls_back_to_silence() {
        let mut meter = ChannelMeter::default();
        meter.update([0.5, 0.25], 0.1);
        assert!(meter.level > 0.0 && meter.db[0] > meter.db[1]);
        for _ in 0..200 {
            meter.update([0.0, 0.0], 0.1);
        }
        assert_eq!((meter.level, meter.db), (0.0, [-60.0; 2]));
    }

    #[test]
    fn an_application_added_twice_or_past_eight_is_refused() {
        let mut config = Config::default();
        for n in 0..MAX_APP_AUDIO {
            assert!(config.add_app_audio(format!("app{n}.exe")));
        }
        assert!(!config.add_app_audio("ninth.exe".into()));
        assert!(!config.add_app_audio("APP0.EXE".into()));
        assert_eq!(config.app_audios.len(), MAX_APP_AUDIO);
        assert!(config.app_audios.iter().all(|a| *a == AppAudioConfig { exe: a.exe.clone(), ..AppAudioConfig::default() }));
    }
}
