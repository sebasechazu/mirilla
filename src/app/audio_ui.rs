//! The Audio Mixer's channels (Desktop Audio, Mic/Aux and each application captured on its
//! own), their properties window (where the sound comes from, filters, sync offset, monitoring and tracks), the monitor
//! and what keeps the inputs in step with the settings.

use super::icons::{Icon, paint_icon};
use super::main_ui::title_row;
use super::scene_ui::dashed_button;
use super::settings_ui::{heading, mark, setting, unit};
use super::widgets::{LIST_ROW, check, combo, decimals, drop_menu_above, icon_button_sized, meter, number, pill_button, select, tool_window, volume_slider};
use super::*;
use crate::audio::{ChannelSettings, InputShared, MonitorMode, Monitor, TRACKS};
use crate::config::{Destination, GAME_AUDIO};
use crate::dsp::{CompressorConfig, DuckingConfig, EqualizerConfig, SYNC_OFFSET_RANGE};

/// A mixer channel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ChannelId {
    Desktop,
    Mic,
    /// An application captured on its own, by executable (or `GAME_AUDIO`, the captured game).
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
    volume: f32,
    muted: bool,
    /// Se oye en vivo y no queda en el VOD.
    live_only: bool,
}

/// Lo que se elige en el «+».
enum Add {
    Program(String),
    Mic,
    System,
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
            ChannelId::Desktop => tr!("Sistema", "System").to_owned(),
            ChannelId::Mic => tr!("Micrófono", "Mic").to_owned(),
            ChannelId::App(key) if key == GAME_AUDIO => tr!("Juego", "Game").to_owned(),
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
                    "{} se oye también en «Sistema» y quedaría en el VOD. Quitá «Sistema», o elegile el dispositivo «Predeterminado».",
                    "{} is also heard in 'System' and would stay in the VOD. Remove 'System', or choose its 'Default' device.",
                    name
                )
            } else {
                tr!(
                    "{} se oye también en «Sistema» y quedaría en el VOD. Quitá «Sistema» para que no pase.",
                    "{} is also heard in 'System' and would stay in the VOD. Remove 'System' to avoid it.",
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
        self.app_inputs.iter().find(|(exe, input)| self.live_only(exe) && !left_out(input)).map(|(exe, _)| self.channel_label(&ChannelId::App(exe.clone())))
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

    /// El menú del «+», abierto desde `opener`: lo que todavía no está en la lista.
    fn add_audio_menu(&mut self, ui: &egui::Ui, opener: &egui::Response) {
        if opener.clicked() {
            self.audio_apps = capture::list_audio_apps();
        }
        let c = &self.config;
        let room = c.app_audios.len() < crate::config::MAX_APP_AUDIO;
        let has = |exe: &str| c.app_audios.iter().any(|a| a.exe.eq_ignore_ascii_case(exe));
        let game = self.game_exe().filter(|exe| room && !has(GAME_AUDIO) && !has(exe));
        let picked = drop_menu_above(ui, opener, 260.0, |ui| {
            let mut picked = None;
            // Primero el juego que se captura: es lo que más se quiere aparte.
            if let Some(exe) = &game
                && ui.add(Button::new(tr!("Juego · {}", "Game · {}", program_name(exe))).truncate()).clicked()
            {
                picked = Some(Add::Program(GAME_AUDIO.to_owned()));
            }
            if !c.mic && ui.button(tr!("Micrófono", "Mic")).clicked() {
                picked = Some(Add::Mic);
            }
            if !c.system_audio && ui.button(tr!("Sistema", "System")).on_hover_text(tr!("Todo lo que suena en la PC", "Everything the PC plays")).clicked() {
                picked = Some(Add::System);
            }
            if !room {
                ui.label(RichText::new(tr!("No entran más programas", "No room for more programs")).color(colors().text_secondary));
                return picked;
            }
            if game.is_some() || !c.mic || !c.system_audio {
                ui.separator();
            }
            picked.or_else(|| self.program_options(ui, None).map(Add::Program))
        });
        match picked.flatten() {
            Some(Add::Program(exe)) => {
                if self.add_app_audio(exe.clone()) {
                    self.audio_selected = Some(ChannelId::App(exe));
                }
            }
            Some(Add::Mic) => {
                self.config.mic = true;
                self.restart_input(InputKind::Microphone);
                self.audio_selected = Some(ChannelId::Mic);
            }
            Some(Add::System) => {
                self.config.system_audio = true;
                self.restart_input(InputKind::System);
                self.audio_selected = Some(ChannelId::Desktop);
            }
            None => {}
        }
    }

    /// Los programas que se pueden elegir, en un menú, y «Otro programa…» para uno que no está
    /// abierto. `current` es el que ya tiene el canal, si se está cambiando.
    fn program_options(&self, ui: &mut egui::Ui, current: Option<&str>) -> Option<String> {
        let game = self.game_exe();
        let taken = |exe: &str| {
            let has = |key: &str| self.config.app_audios.iter().any(|a| a.exe.eq_ignore_ascii_case(key));
            has(exe) || (has(GAME_AUDIO) && game.as_deref().is_some_and(|game| game.eq_ignore_ascii_case(exe)))
        };
        let is_current = |exe: &str| current.is_some_and(|current| current.eq_ignore_ascii_case(exe));
        let apps: Vec<_> = self.audio_apps.iter().filter(|app| is_current(&app.exe) || !taken(&app.exe)).collect();
        if apps.is_empty() {
            ui.label(RichText::new(tr!("No hay otro programa abierto", "No other program is open")).color(colors().text_secondary));
        }
        let listed = egui::ScrollArea::vertical().max_height(300.0 * scale(ui)).show(ui, |ui| {
            let mut listed = None;
            for app in apps {
                if ui.add(Button::selectable(is_current(&app.exe), program_name(&app.exe)).truncate()).on_hover_text(&app.title).clicked() {
                    listed = Some(app.exe.clone());
                }
            }
            listed
        });
        ui.separator();
        // Uno que todavía no está abierto se elige por su archivo.
        let other = ui.button(tr!("Otro programa…", "Another program…")).clicked();
        if other || listed.inner.is_some() {
            ui.close();
        }
        listed.inner.or_else(|| {
            other
                .then(|| rfd::FileDialog::new().add_filter(tr!("Programas", "Programs"), &["exe"]).pick_file())
                .flatten()
                .and_then(|path| path.file_name().map(|name| name.to_string_lossy().into_owned()))
        })
    }

    /// Los canales de la lista: los que están prendidos.
    fn rows(&self) -> Vec<Row> {
        let c = &self.config;
        let mut rows = Vec::new();
        if c.system_audio {
            rows.push(Row { id: ChannelId::Desktop, volume: c.system_volume, muted: c.system_muted, live_only: c.system_channel.live_only });
        }
        if c.mic {
            rows.push(Row { id: ChannelId::Mic, volume: c.mic_volume, muted: c.mic_muted, live_only: c.mic_channel.live_only });
        }
        rows.extend(c.app_audios.iter().map(|app| Row { id: ChannelId::App(app.exe.clone()), volume: app.volume, muted: app.muted, live_only: app.channel.live_only }));
        rows
    }

    /// De dónde sale el sonido de un canal ahora, entero: qué dispositivo o qué programa.
    fn channel_origin(&self, id: &ChannelId) -> String {
        let input = self.channel_input(id);
        match id {
            ChannelId::Desktop => match (input.map(|i| i.kind), input.and_then(|i| i.shared.device_name())) {
                (Some(InputKind::SystemExcept(pid)), _) => {
                    let apart = self.app_inputs.iter().find(|(_, i)| i.kind == InputKind::Application(pid)).map(|(key, _)| self.channel_label(&ChannelId::App(key.clone())));
                    match apart {
                        Some(name) => tr!("Todo lo que suena en la PC, menos {}", "Everything the PC plays, except {}", name),
                        None => tr!("Todo lo que suena en la PC", "Everything the PC plays").to_owned(),
                    }
                }
                (_, Some(device)) => tr!("Todo lo que suena en {}", "Everything {} plays", device),
                _ => tr!("Todo lo que suena en la PC", "Everything the PC plays").to_owned(),
            },
            ChannelId::Mic => input.and_then(|i| i.shared.device_name()).unwrap_or_else(|| tr!("Tu micrófono", "Your microphone").to_owned()),
            ChannelId::App(key) => match self.app_exe(key) {
                Some(exe) if input.is_some() => tr!("Solo {}", "Only {}", exe),
                Some(exe) => tr!("{} no está abierto", "{} is not running", exe),
                None => tr!("Agregá la ventana del juego en Fuentes", "Add the game's window in Sources").to_owned(),
            },
        }
    }

    fn channel_icon(id: &ChannelId) -> Icon {
        match id {
            ChannelId::Desktop => Icon::AudioSystem,
            ChannelId::Mic => Icon::AudioMic,
            ChannelId::App(key) if key == GAME_AUDIO => Icon::SourceWindow,
            ChannelId::App(_) => Icon::AudioProgram,
        }
    }

    /// «Audio»: como «Fuentes», una lista con su «+», y a la derecha lo que se hace con el elegido.
    pub(super) fn audio_part(&mut self, ui: &mut egui::Ui, max_height: f32) {
        let k = scale(ui);
        let rows = self.rows();
        let selected = self.audio_selected.clone().filter(|id| rows.iter().any(|row| row.id == *id));
        let mut opener = None;
        title_row(ui, tr!("Audio", "Audio"), |ui| {
            opener = Some(icon_button_sized(ui, Icon::Plus, true, true, tr!("Agregar un audio", "Add an audio"), 0.78));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon_button_sized(ui, Icon::Trash, false, selected.is_some(), tr!("Quitar el audio", "Remove the audio"), 0.78).clicked()
                    && let Some(id) = &selected
                {
                    self.remove_channel(id);
                }
                if icon_button_sized(ui, Icon::Pencil, false, selected.is_some(), tr!("Propiedades del audio", "Audio properties"), 0.78).clicked()
                    && let Some(id) = &selected
                {
                    self.open_channel(ui.ctx(), id.clone());
                }
            });
        });
        ui.add_space(6.0 * k);
        if let Some(opener) = &opener {
            self.add_audio_menu(ui, opener);
        }
        let list_h = (max_height - 42.0 * k).max(60.0 * k);
        let dt = self.meter_last.elapsed().as_secs_f32().clamp(0.0, 0.1);
        self.meter_last = Instant::now();
        self.meters.resize(rows.len(), ChannelMeter::default());
        egui::Frame::new().fill(colors().list_bg).stroke(Stroke::new(1.0, colors().list_border)).corner_radius(whole(10.0 * k)).inner_margin(egui::Margin::same(0)).show(ui, |ui| {
            ui.set_min_size(vec2(ui.available_width(), list_h));
            ui.set_max_height(list_h);
            egui::ScrollArea::vertical().id_salt("audio list").max_height(list_h).auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                // Arriba de todo: abajo, con varios canales, quedaría sin verse.
                let mut notes = self.audio_notes(&rows);
                notes.truncate(2);
                if !notes.is_empty() {
                    egui::Frame::new().inner_margin(egui::Margin::symmetric(whole(10.0 * k) as i8, whole(6.0 * k) as i8)).show(ui, |ui| {
                        for (text, color) in notes {
                            ui.add(egui::Label::new(RichText::new(text).size(13.0 * k).color(color)).wrap());
                        }
                    });
                }
                if rows.is_empty() {
                    egui::Frame::new().inner_margin(egui::Margin::same(whole(8.0 * k) as i8)).show(ui, |ui| {
                        let first = dashed_button(ui, tr!("Agregar un audio", "Add an audio"), (list_h - 16.0 * k).clamp(48.0 * k, 96.0 * k));
                        self.add_audio_menu(ui, &first);
                    });
                }
                let last = rows.len();
                for (i, row) in rows.into_iter().enumerate() {
                    self.audio_row(ui, &row, i, dt, i + 1 < last);
                }
            });
        });
    }

    /// Un canal: su ícono y su nombre, el volumen con su medidor, y un solo botón, del mismo ancho
    /// en todos para que queden parejos.
    fn audio_row(&mut self, ui: &mut egui::Ui, row: &Row, at: usize, dt: f32, divider: bool) {
        let k = scale(ui);
        // Sin Twitch no hay VOD del que sacar nada.
        let twitch = self.config.stream.streams_to(Destination::Twitch);
        // Waiting for the push-to-talk hotkey: shown and mixed as muted, but the mute button keeps
        // saying what it was set to.
        let waiting = row.id == ChannelId::Mic && self.mic_waiting_to_talk();
        let (mut volume, mut muted, mut live_only) = (row.volume, row.muted, row.live_only);
        let live = self.channel_input(&row.id).map(|i| i.shared.clone());
        let error = live.as_ref().and_then(|input| input.error());
        let state = &mut self.meters[at];
        match &live {
            Some(input) => {
                let gain = channel_gain(volume, muted || waiting);
                let (left, right) = input.stereo_peaks();
                state.update([left * gain, right * gain], dt);
            }
            None => *state = ChannelMeter::default(),
        }
        let level = state.db;
        let selected = self.audio_selected.as_ref() == Some(&row.id);
        let label = self.channel_label(&row.id);

        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), LIST_ROW * k), Sense::click());
        if selected {
            ui.painter().rect_filled(rect, 0.0, colors().list_selected);
            ui.painter().rect_filled(Rect::from_min_size(rect.min, vec2(3.0 * k, rect.height())), 0.0, colors().accent);
        } else if response.hovered() {
            ui.painter().rect_filled(rect, 0.0, colors().list_hover);
        }
        if divider {
            ui.painter().hline(rect.x_range(), rect.bottom().round() - 0.5, Stroke::new(1.0, colors().list_divider));
        }
        paint_focus(ui, &response, 4.0 * k);
        let alpha = if live.is_some() { 1.0 } else { 0.52 };
        let center = rect.center().y;
        paint_icon(ui.painter(), Self::channel_icon(&row.id), pos2(rect.left() + 18.0 * k, center), 0.72 * k, if selected { colors().accent } else { colors().text_secondary }.gamma_multiply(alpha));
        let color = if error.is_some() { if selected { colors().error_ink } else { colors().red } } else { colors().text.gamma_multiply(alpha) };
        let font = if selected { bold_font(15.0 * k) } else { FontId::proportional(15.0 * k) };
        let name = line(ui.painter(), &label, font, color, 78.0 * k);
        ui.painter().galley(pos2(rect.left() + 34.0 * k, center - name.size().y / 2.0), name, color);

        // Un botón por canal: «Silenciar» en el micrófono; en los demás, si va al VOD de Twitch. Lo
        // silenciado lo dice siempre, para poder deshacerlo.
        let vod = twitch && row.id != ChannelId::Mic && !muted;
        let (text, on) = match (vod, muted, live_only) {
            (true, _, true) => (tr!("Sin VOD", "No VOD"), true),
            (true, _, false) => (tr!("Con VOD", "In VOD"), false),
            (false, true, _) => (tr!("Silenciado", "Muted"), true),
            (false, false, _) => (tr!("Silenciar", "Mute"), false),
        };
        let widest = [tr!("Sin VOD", "No VOD"), tr!("Con VOD", "In VOD"), tr!("Silenciado", "Muted"), tr!("Silenciar", "Mute")];
        let pill = widest.map(|text| text_width(ui, text, bold_font(16.0 * k))).into_iter().fold(0.0, f32::max) + 24.0 * k;
        let button = Rect::from_center_size(pos2(rect.right() - 8.0 * k - pill / 2.0, center), vec2(pill, 28.0 * k));
        let slider = Rect::from_min_max(pos2(rect.left() + 122.0 * k, rect.top()), pos2(button.left() - 10.0 * k, rect.bottom()));
        let silent = muted || waiting || live.is_none();
        let mut changed = false;
        let mut pressed = false;
        ui.push_id(("audio", at), |ui| {
            let inside = |rect| egui::UiBuilder::new().max_rect(rect).layout(Layout::left_to_right(Align::Center));
            ui.scope_builder(inside(slider), |ui| {
                ui.spacing_mut().interact_size.y = slider.height();
                changed = ui.add_enabled_ui(live.is_some(), |ui| volume_slider(ui, &mut volume, silent, slider.width(), &label)).inner;
            });
            meter(ui, Rect::from_min_size(pos2(slider.left(), center + 11.0 * k), vec2(slider.width(), 3.0 * k)), level, silent);
            ui.scope_builder(inside(button), |ui| {
                let shown = pill_button(ui, text, on, button.size());
                pressed = if vod { shown.on_hover_text(live_only_tip(live_only)) } else { shown }.clicked();
            });
        });
        if pressed {
            if vod { live_only = !live_only } else { muted = !muted }
        }
        response.context_menu(|ui| {
            menu_look(ui, k * 0.86);
            if ui.button(tr!("Propiedades", "Properties")).clicked() {
                self.open_channel(ui.ctx(), row.id.clone());
                ui.close();
            }
            if menu_check(ui, &mut muted, tr!("Silenciar", "Mute")).clicked() {
                ui.close();
            }
            if twitch && menu_check(ui, &mut live_only, live_only_text()).clicked() {
                ui.close();
            }
            ui.separator();
            if ui.button(tr!("Quitar el audio", "Remove the audio")).clicked() {
                self.remove_channel(&row.id);
                ui.close();
            }
        });
        if response.double_clicked() {
            self.open_channel(ui.ctx(), row.id.clone());
        } else if response.clicked() || response.secondary_clicked() {
            self.audio_selected = Some(row.id.clone());
        }
        let origin = self.channel_origin(&row.id);
        response.on_hover_text(match error {
            Some(e) => format!("{origin}\n{e}"),
            None => format!("{origin} · {}\n{}", volume_text(volume), tr!("Doble clic para ver y cambiar de dónde sale", "Double-click to see and change where it comes from")),
        });
        if (changed || muted != row.muted)
            && let Some(input) = &live
        {
            input.set_gain(channel_gain(volume, muted || waiting));
        }
        self.set_volume(&row.id, volume, muted);
        if live_only != row.live_only
            && let Some(settings) = self.channel_settings(&row.id)
        {
            self.set_channel_settings(&row.id, ChannelSettings { live_only, ..settings });
        }
    }

    /// Lo que hay que saber del audio, lo más importante primero.
    fn audio_notes(&self, rows: &[Row]) -> Vec<(String, Color32)> {
        let mut notes = Vec::new();
        for row in rows {
            if let Some(e) = self.channel_input(&row.id).and_then(|input| input.shared.error()) {
                notes.push((format!("{}: {e}", self.channel_label(&row.id)), colors().red));
            }
        }
        if matches!(&self.rec, RecState::Active { mixer: Some(mixer), .. } if mixer.limiting()) {
            notes.push((tr!("El sonido está al límite: bajá algún volumen.", "The sound is at its limit: lower a volume.").to_owned(), colors().red));
        }
        if let Some(e) = self.monitor.as_ref().and_then(Monitor::error) {
            notes.push((tr!("No te podés escuchar: {}", "Audio monitoring: {}", e), colors().red));
        }
        if self.config.mic && self.telemetry.mic_warning {
            notes.push((tr!("Estás hablando con el micrófono silenciado.", "You are talking with the microphone muted.").to_owned(), colors().warn));
        }
        let vod = self.vod_note();
        if self.apps_doubled() && vod.is_none() {
            notes.push((
                tr!("Con dos programas aparte, uno se oye también en «Sistema». Quitá «Sistema» si no lo necesitás.", "With two programs apart, one is also heard in 'System'. Remove 'System' if you do not need it.").to_owned(),
                colors().warn,
            ));
        }
        notes.extend(vod.map(|note| (note, colors().warn)));
        if self.echo_risk() {
            notes.push((
                tr!(
                    "Te estás escuchando por la misma salida que se graba: puede hacer eco. Elegí otra en Ajustes › Audio.",
                    "You are monitoring on the output being recorded: it may echo. Choose another in Settings › Audio."
                )
                .to_owned(),
                colors().warn,
            ));
        }
        notes
    }

    /// Abre las propiedades de un canal, con los dispositivos y los programas de este momento: lo
    /// recién enchufado o abierto aparece.
    pub(super) fn open_channel(&mut self, ctx: &egui::Context, id: ChannelId) {
        match &id {
            ChannelId::App(_) => self.audio_apps = capture::list_audio_apps(),
            _ => self.refresh_devices_async(ctx),
        }
        self.audio_selected = Some(id.clone());
        self.audio_window = Some(id);
    }

    /// Saca un canal de la lista. El sistema y el micrófono conservan lo que tenían, por si vuelven.
    fn remove_channel(&mut self, id: &ChannelId) {
        match id {
            ChannelId::Desktop => {
                self.config.system_audio = false;
                self.restart_input(InputKind::System);
            }
            ChannelId::Mic => {
                self.config.mic = false;
                self.restart_input(InputKind::Microphone);
            }
            ChannelId::App(key) => {
                self.config.app_audios.retain(|a| !a.exe.eq_ignore_ascii_case(key));
                self.restart_app_audios();
            }
        }
        for open in [&mut self.audio_window, &mut self.audio_selected] {
            if open.as_ref() == Some(id) {
                *open = None;
            }
        }
    }

    /// El canal `key` pasa a captar otro programa, con el volumen y los filtros que tenía.
    fn change_program(&mut self, key: &str, exe: String) {
        if !self.config.replace_app_audio(key, &exe) {
            return;
        }
        let id = Some(ChannelId::App(exe));
        (self.audio_selected, self.audio_window) = (id.clone(), id);
        self.restart_app_audios();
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

    /// Los canales que tienen filtros: los de la lista.
    pub(super) fn filter_channels(&self) -> Vec<ChannelId> {
        self.rows().into_iter().map(|row| row.id).collect()
    }

    /// El renglón para pasar de un canal a otro en sus filtros: muestra `chosen` y devuelve el que
    /// queda elegido; ninguno si no hay canales.
    pub(super) fn channel_row(&self, ui: &mut egui::Ui, chosen: &ChannelId) -> Option<ChannelId> {
        let channels = self.filter_channels();
        let mut n = channels.iter().position(|c| c == chosen).unwrap_or(0);
        let shown = self.channel_label(channels.get(n)?);
        setting(ui, tr!("Canal", "Channel"), |ui, width| {
            select(ui, "filters channel", width, &shown, |ui| {
                for (i, id) in channels.iter().enumerate() {
                    let _ = ui.selectable_value(&mut n, i, self.channel_label(id));
                }
            });
        });
        channels.get(n).cloned()
    }

    /// Las propiedades de un canal, como las de una fuente: de dónde sale el sonido, para verlo y
    /// cambiarlo, y sus filtros. Los filtros están también en Ajustes › Audio.
    pub(super) fn channel_window(&mut self, ctx: &egui::Context) {
        let Some(id) = self.audio_window.clone() else { return };
        if !self.rows().iter().any(|row| row.id == id) {
            self.audio_window = None;
            return;
        }
        let title = tr!("Propiedades: {}", "Properties: {}", self.channel_label(&id));
        let open = tool_window(ctx, "audio channel", &title, 440.0, |ui| {
            let origin = self.channel_origin(&id);
            match &id {
                ChannelId::Desktop => {
                    let mut device = self.config.system_device.clone();
                    setting(ui, tr!("Dispositivo", "Device"), |ui, width| device_select(ui, "system device", width, &mut device, &self.system_devices));
                    if device != self.config.system_device {
                        self.config.system_device = device;
                        self.restart_input(InputKind::System);
                    }
                }
                ChannelId::Mic => {
                    let mut device = self.config.mic_device.clone();
                    setting(ui, tr!("Dispositivo", "Device"), |ui, width| device_select(ui, "mic device", width, &mut device, &self.mic_devices));
                    if device != self.config.mic_device {
                        self.config.mic_device = device;
                        self.restart_input(InputKind::Microphone);
                    }
                }
                ChannelId::App(key) => {
                    let shown = if key == GAME_AUDIO { game_text().to_owned() } else { program_name(key) };
                    let game = self.game_exe().is_some() && key != GAME_AUDIO && !self.config.app_audios.iter().any(|a| a.exe == GAME_AUDIO);
                    let picked = setting(ui, tr!("Programa", "Program"), |ui, width| {
                        select(ui, "program", width, &shown, |ui| {
                            let mut picked = None;
                            if game && ui.selectable_label(false, game_text()).clicked() {
                                picked = Some(GAME_AUDIO.to_owned());
                            }
                            picked.or_else(|| self.program_options(ui, Some(key)))
                        })
                        .inner
                        .flatten()
                    });
                    if let Some(exe) = picked {
                        self.change_program(key, exe);
                    }
                }
            }
            ui.add(egui::Label::new(RichText::new(origin).small().color(colors().text_secondary)).truncate());
            // Al cambiar de programa, el canal ya es otro.
            let Some(id) = self.audio_window.clone() else { return };
            self.vod_choice(ui, &id);
            heading(ui, tr!("Filtros", "Filters"));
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
            self.audio_window = None;
        }
    }

    /// Si el canal queda en el VOD de Twitch; sin Twitch no hay nada que elegir.
    pub(super) fn vod_choice(&mut self, ui: &mut egui::Ui, id: &ChannelId) {
        let Some(mut settings) = self.channel_settings(id).filter(|_| self.config.stream.streams_to(Destination::Twitch)) else { return };
        if mark(ui, &mut settings.live_only, live_only_text()).on_hover_text(live_only_tip(true)).changed() {
            self.set_channel_settings(id, settings);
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

/// La lista de los dispositivos de un canal, con el de Windows primero.
fn device_select(ui: &mut egui::Ui, id: &str, width: f32, device: &mut Option<String>, devices: &[Device]) {
    let default = tr!("Predeterminado", "Default");
    let shown = device.as_ref().and_then(|id| devices.iter().find(|d| &d.id == id)).map_or(default, |d| d.name.as_str());
    select(ui, id, width, shown, |ui| {
        let _ = ui.selectable_value(device, None, default);
        for d in devices {
            let _ = ui.selectable_value(device, Some(d.id.clone()), &d.name);
        }
    });
}

fn game_text() -> &'static str {
    tr!("El juego capturado", "The captured game")
}

/// Los números de un filtro prendido, debajo de una raya.
fn numbers(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    let y = ui.cursor().min.y.round() + 0.5;
    ui.painter().hline(ui.max_rect().x_range(), y, Stroke::new(1.0, colors().raised));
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
    fn the_game_channel_follows_the_window_captured() {
        use crate::scene::{CaptureItem, IdSource, LayerKind, Scene, Transform};
        let mut app = crate::app::tests::test_app();
        let mut ids = IdSource::after(&[]);
        let mut scene = |name: &str, window: Option<&str>| {
            let mut scene = Scene { name: name.into(), items: Vec::new() };
            if let Some(label) = window {
                scene.add(&mut ids, LayerKind::Window(CaptureItem { label: label.into(), ..CaptureItem::default() }), Transform::default());
            }
            scene
        };
        app.config.scenes = vec![scene("Charla", None), scene("Tienda", Some("Tienda — ApplicationFrameHost.exe")), scene("Uno", Some("Uno — uno.exe")), scene("Dos", Some("Dos — — dos.exe"))];
        assert_eq!(app.app_exe(GAME_AUDIO).as_deref(), Some("uno.exe"), "a scene without a game keeps hearing it");
        app.config.active_scene = 3;
        assert_eq!(app.app_exe(GAME_AUDIO).as_deref(), Some("dos.exe"));
        assert_eq!(app.app_exe("Spotify.exe").as_deref(), Some("Spotify.exe"));
        // The same program on a channel of its own is not captured twice.
        app.config.add_app_audio("DOS.exe".into());
        assert_eq!(app.app_exe(GAME_AUDIO), None);
        app.config.scenes.truncate(1);
        app.config.active_scene = 0;
        assert_eq!(app.app_exe(GAME_AUDIO), None, "nothing captured");
    }

    #[test]
    fn system_and_mic_can_be_removed_and_a_program_changed() {
        let mut app = crate::app::tests::test_app();
        (app.config.system_audio, app.config.mic, app.config.system_volume) = (true, true, 0.4);
        app.config.add_app_audio("Spotify.exe".into());
        let spotify = app.config.app_audio_mut("Spotify.exe").unwrap();
        (spotify.volume, spotify.channel.live_only) = (0.3, true);
        let names = |app: &App| app.rows().iter().map(|r| app.channel_label(&r.id)).collect::<Vec<_>>();
        assert_eq!(names(&app).len(), 3);
        app.audio_selected = Some(ChannelId::Desktop);
        app.remove_channel(&ChannelId::Desktop);
        app.remove_channel(&ChannelId::Mic);
        assert_eq!((names(&app), app.audio_selected.clone(), app.config.system_volume), (vec!["Spotify".to_owned()], None, 0.4));
        assert!(app.mixer_inputs().is_empty(), "nothing of the system is captured any more");
        app.change_program("spotify.exe", "vlc.exe".into());
        let changed = app.config.app_audio_mut("vlc.exe").expect("changed");
        assert_eq!((changed.volume, changed.channel.live_only), (0.3, true), "with what it had");
        app.config.add_app_audio("otro.exe".into());
        app.change_program("vlc.exe", "OTRO.exe".into());
        assert_eq!(names(&app), ["Vlc", "Otro"], "not the same program twice");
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
        // Lo único que no es de fábrica: «Bajar cuando hablo», prendido.
        let mut added = AppAudioConfig::default();
        added.channel.filters.ducking.enabled = true;
        assert!(config.app_audios.iter().all(|a| *a == AppAudioConfig { exe: a.exe.clone(), ..added.clone() }));
    }
}
