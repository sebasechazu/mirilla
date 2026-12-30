//! UI and recording lifecycle.
//!
//! The layout follows OBS Studio (preview on top; Scenes, Sources, Audio Mixer and Controls
//! docks below; status bar; Settings dialog) and its Spanish wording, so OBS users find
//! everything where they expect it. Its look is its own ("The Control Room", in `theme` and
//! DESIGN.md). Scenes and their layers are in `scene_ui`.

mod audio_ui;
#[cfg(test)]
mod captura;
mod icons;
mod main_ui;
mod output_ui;
mod overlay_ui;
mod scene_ui;
mod settings_ui;
mod stream_ui;
mod theme;
mod title_ui;
mod widgets;

use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, Button, Color32, FontId, Layout, Rect, RichText, Sense,
    Stroke, TextureHandle, TextureOptions, Vec2, pos2, vec2,
};

use crate::audio::{self, Device, Input, InputKind, InputShared, METER_FLOOR, Mixer};
use crate::camera::{self, Camera, CameraConfig, CameraDevice, Place};
use crate::capture::{self, EncodingProfile, RecordConfig, Session, SessionOptions, Source, SourceId, VideoChoice};
use crate::platform::encoder::{Encoder, PendingFile};
use crate::config::{Config, HOTKEY_ACTIONS, Hotkeys, RateControl, Region, Resolution, StreamConfig, VideoCodec, WindowPlace};
use crate::hotkeys::{self, Binding, GlobalHotkeys};
use crate::i18n::{self, Language, tr};
use crate::rtmp::{StreamClient, StreamConnectionState, StreamMeta, parse_rtmp_url};
use crate::tray::{Tray, TrayCommand, TrayState};
use crate::update::{self, Release};
use audio_ui::{ChannelId, ChannelMeter};
use crate::capture::Programs;
use scene_ui::{SCENE_HOTKEY_IDS, SceneUi};
use stream_ui::{LiveTarget, StreamUi};
use overlay_ui::{BarView, OverlayAction, OverlayMode, OverlayState, PrepareGeometry, Shape, Signs};
use settings_ui::{SettingsDialog, SettingsPage, file_dialog, hotkey_hint, open_url};
#[cfg(test)]
use settings_ui::take_from_others;
#[cfg(test)]
use crate::config::{MAX_VOLUME, Quality};
use theme::*;
/// Lo más chica que puede ser la pantalla grande.
pub const MIN_WINDOW: Vec2 = vec2(900.0, 620.0);

/// Si en 10 segundos se perdió más del 1 % de los cuadros que tocaban, y al menos 3: un
/// cuadro suelto, o un juego a 30 fps, no es una placa al límite.
fn too_many_lost(lost: u64, fps: u32) -> bool {
    lost > (u64::from(fps) * 10 / 100).max(3)
}

/// Widest the update dialog gets, in points; its texts wrap within it.
const MAX_DIALOG_WIDTH: f32 = 440.0;

#[derive(Clone, Copy)]
enum Action {
    ToggleRecording,
    TogglePause,
    ToggleReplay,
    SaveReplay,
    Screenshot,
    ToggleMicMute,
    /// A push-to-talk hotkey (the first or second combination) went down (`true`) or up.
    Talk(usize, bool),
    ToggleStream,
    /// Expand to the full window or collapse back to the floating bar.
    ToggleOverlay,
    /// Open or close the chat panel on the floating bar.
    ToggleChat,
    /// Open or close the controls panel on the floating bar.
    ToggleControls,
    /// Switch to scene n (from 0).
    Scene(usize),
}

/// What each action with hotkeys is, in the order of `Hotkeys::slots`: its name, what it does,
/// and the ids of its first and second combination (the Linux desktop keeps shortcuts by id).
fn hotkey_actions() -> [(&'static str, Action, [&'static str; 2]); HOTKEY_ACTIONS] {
    [
        (tr!("Empezar o terminar de grabar", "Start or stop recording"), Action::ToggleRecording, ["record", "record-2"]),
        (tr!("Pausar o seguir grabando", "Pause or resume recording"), Action::TogglePause, ["pause", "pause-2"]),
        (tr!("Prender la repetición instantánea", "Turn instant replay on or off"), Action::ToggleReplay, ["replay", "replay-2"]),
        (tr!("Guardar la repetición", "Save the replay"), Action::SaveReplay, ["save-replay", "save-replay-2"]),
        (tr!("Sacar una foto", "Take a screenshot"), Action::Screenshot, ["screenshot", "screenshot-2"]),
        (tr!("Silenciar el micrófono", "Mute the microphone"), Action::ToggleMicMute, ["mute-mic", "mute-mic-2"]),
        (tr!("Pulsar para hablar", "Push to talk"), Action::Talk(0, false), [hotkeys::PUSH_TO_TALK, hotkeys::PUSH_TO_TALK_2]),
        (tr!("Empezar o terminar de transmitir", "Start or stop streaming"), Action::ToggleStream, ["stream", "stream-2"]),
        (tr!("Agrandar o volver a la ventanita", "Expand or go back to the floating bar"), Action::ToggleOverlay, ["toggle-overlay", "toggle-overlay-2"]),
        (tr!("Abrir o cerrar el chat", "Open or close the chat"), Action::ToggleChat, ["toggle-chat", "toggle-chat-2"]),
        (tr!("Abrir o cerrar los controles", "Open or close the controls"), Action::ToggleControls, ["toggle-controls", "toggle-controls-2"]),
    ]
}

/// The hotkeys to register, and what each does. A combination given twice (by hand in
/// settings.json) is registered once: the second registration would fail.
fn hotkey_bindings(hotkeys: &Hotkeys) -> (Vec<Binding>, Vec<Action>) {
    let mut bindings: Vec<Binding> = Vec::new();
    let mut actions = Vec::new();
    for ((name, action, ids), texts) in hotkey_actions().into_iter().zip(hotkeys.slots()) {
        for (n, text) in texts.into_iter().enumerate() {
            let Some(text) = text.clone() else { continue };
            if bindings.iter().any(|b| b.text == text) {
                continue;
            }
            let description = if n == 0 { name.to_owned() } else { format!("{name} (2)") };
            bindings.push(Binding { id: ids[n], description, text });
            actions.push(match action {
                Action::Talk(_, down) => Action::Talk(n, down),
                action => action,
            });
        }
    }
    for (n, text) in hotkeys.scenes.iter().take(SCENE_HOTKEY_IDS.len()).enumerate() {
        let Some(text) = text.clone() else { continue };
        if bindings.iter().any(|b| b.text == text) {
            continue;
        }
        let description = tr!("Cambiar a la escena {}", "Switch to Scene {}", n + 1);
        bindings.push(Binding { id: SCENE_HOTKEY_IDS[n], description, text });
        actions.push(Action::Scene(n));
    }
    (bindings, actions)
}

/// The indexes of the push-to-talk hotkeys that were registered. With none, push-to-talk stays off:
/// it would keep Mic/Aux silent for good.
fn registered_talks(bindings: &[Binding], actions: &[Action], failed: &[String]) -> Vec<usize> {
    let talks = bindings.iter().zip(actions).enumerate();
    talks.filter(|(_, (binding, action))| matches!(action, Action::Talk(..)) && !failed.contains(&binding.text)).map(|(i, _)| i).collect()
}

/// The notice for a hotkey that started or stopped the recording or the replay buffer, from
/// whether each ran before and after it: its text, and whether something started.
fn hotkey_notice(before: (bool, bool), after: (bool, bool)) -> Option<(&'static str, bool)> {
    match (before, after) {
        ((false, _), (true, _)) => Some((tr!("Grabación iniciada", "Recording started"), true)),
        ((true, _), (false, _)) => Some((tr!("Grabación detenida", "Recording stopped"), false)),
        ((_, false), (_, true)) => Some((tr!("Búfer de repetición iniciado", "Replay buffer started"), true)),
        ((_, true), (_, false)) => Some((tr!("Búfer de repetición detenido", "Replay buffer stopped"), false)),
        _ => None,
    }
}

/// What a bound hotkey asks for when it goes down or up: push-to-talk acts on both, the others
/// only when pressed.
fn hotkey_action(bound: Action, down: bool) -> Option<Action> {
    match bound {
        Action::Talk(n, _) => Some(Action::Talk(n, down)),
        action => down.then_some(action),
    }
}

enum RecState {
    Idle,
    /// Capturing and encoding, for a recording, the replay buffer, a live stream, or any combination.
    Active {
        /// Boxed: the session is large, and `RecState` is mostly `Idle`.
        session: Box<Session>,
        mixer: Option<Mixer>,
        recording: Option<Recording>,
        replay: bool,
        stream: Option<StreamClient>,
        /// The other stream targets of this live (multistreaming), each failing on its own.
        extras: Vec<LiveTarget>,
        /// The encoder settings the session runs with, whichever output started it.
        encoding: EncodingProfile,
    },
    /// The last output was stopped and the recording is being written out.
    Saving(Receiver<Result<PathBuf, String>>),
}

/// A recording in progress (the session may also be running for the replay buffer).
struct Recording;

/// Updating this copy with the new release's installer (Windows, installed copies only).
#[cfg_attr(not(windows), allow(dead_code))]
enum Updating {
    No,
    /// The installer is being downloaded and checked; then Mirilla closes to run it.
    Downloading(Receiver<Result<PathBuf, String>>),
    /// The download finished while a session was active: kept installable once idle.
    WaitingForIdle(PathBuf),
    /// Why it could not be done; the dialog then links to the website instead.
    Failed(String),
}

struct UpdateCheck {
    result: Receiver<Result<Option<Release>, String>>,
    /// A requested check reports its outcome and ignores “Don't remind me”.
    manual: bool,
}

static NEXT_STATUS: AtomicU64 = AtomicU64::new(1);

struct Status {
    seq: u64,
    text: String,
    file: Option<PathBuf>,
    error: bool,
}

impl Status {
    fn new(text: String, file: Option<PathBuf>, error: bool) -> Self {
        Self { seq: NEXT_STATUS.fetch_add(1, Ordering::Relaxed), text, file, error }
    }
}

/// The video bitrate a session is set to instead of its quality's, bits a second: the stream's
/// with its settings, else the recording's own if one is set.
fn recording_bitrate(config: &Config, stream_settings: bool) -> Option<u32> {
    if stream_settings { Some(config.stream.video_bitrate_kbps * 1000) } else { config.recording_bitrate_kbps.map(|k| k * 1000) }
}

/// Process CPU usage as a share of all cores, like the OBS status bar.
struct CpuMeter {
    last: Option<(Instant, u64)>,
    percent: f64,
}

/// A running session's encoder settings that a stream must not be sent with as they are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct StreamConflict {
    video_kbps: u32,
    cbr: bool,
    keyframe_secs: u32,
    /// The session's codec: anything but H.264 cannot be streamed at all.
    codec: VideoCodec,
    /// It has no audio of its own for the Twitch VOD, and something is to be left out of it.
    no_vod_audio: bool,
}

impl StreamConflict {
    /// What a session with `profile` runs with at `output` size.
    fn of(profile: &EncodingProfile, output: (u32, u32)) -> Self {
        Self {
            video_kbps: profile.video_bitrate(output) / 1000,
            cbr: profile.cbr,
            keyframe_secs: profile.keyframe_secs,
            codec: profile.codec,
            no_vod_audio: false,
        }
    }
}

/// A question asked before acting on Start / Stop Streaming.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Confirm {
    StartStream,
    StopStream,
    /// The recording or replay buffer runs with settings unfit for streaming: restart them with
    /// the stream's?
    StreamConflict(StreamConflict),
}

/// How often the programs captured on their own are looked for.
const APP_AUDIO_CHECK: Duration = Duration::from_secs(2);
/// Peaks of Mic/Aux above this (-30 dBFS), before its gain, are taken for speech.
const TALK_PEAK: f32 = 0.0316;
/// Speech for this long while muted shows the warning...
const TALK_FOR: Duration = Duration::from_millis(300);
/// ...counting pauses between words up to this long as part of it...
const TALK_GAP: Duration = Duration::from_millis(400);
/// ...and the warning stays this long after the last of it.
const TALK_HOLD: Duration = Duration::from_secs(2);

/// Tells when Mic/Aux, muted by hand, keeps picking up a voice: the user forgot to unmute.
#[derive(Default)]
struct TalkWhileMuted {
    since: Option<Instant>,
    last_loud: Option<Instant>,
    shown_until: Option<Instant>,
}

impl TalkWhileMuted {
    /// With the mic muted and watched (`eligible`) and its raw `peak` now, whether to warn.
    fn update(&mut self, eligible: bool, peak: f32, now: Instant) -> bool {
        if !eligible {
            *self = Self::default();
            return false;
        }
        if peak >= TALK_PEAK {
            self.since.get_or_insert(now);
            self.last_loud = Some(now);
        } else if self.last_loud.is_none_or(|at| now.duration_since(at) > TALK_GAP) {
            self.since = None;
        }
        if let (Some(since), Some(last)) = (self.since, self.last_loud)
            && last.duration_since(since) >= TALK_FOR
        {
            self.shown_until = Some(last + TALK_HOLD);
        }
        self.shown_until.is_some_and(|until| now < until)
    }
}

/// How often the free space of the recording path is looked at.
const DISK_POLL: Duration = Duration::from_secs(7);

/// Figures for the status bar, taken in `poll` at their own pace rather than at every frame.
#[derive(Default)]
struct Telemetry {
    /// Frames encoded when last counted, and the output rate since.
    fps_sample: Option<(Instant, u64)>,
    fps: Option<f64>,
    encoder: Option<String>,
    /// Free space where recordings go, found on another thread (a network drive may be slow).
    disk_free: Arc<Mutex<Option<u64>>>,
    disk_busy: Arc<AtomicBool>,
    disk_checked: Option<(Instant, PathBuf)>,
    talk: TalkWhileMuted,
    mic_warning: bool,
    /// Memory this process uses, looked at once a second.
    memory: Option<u64>,
}

type DeviceList = (Vec<Device>, Vec<Device>, Option<String>);

pub struct App {
    config: Config,
    sources: Vec<Source>,
    selected: Option<SourceId>,
    system_devices: Vec<Device>,
    mic_devices: Vec<Device>,
    /// Background WASAPI device enumeration in flight (keeps UI responsive).
    devices_rx: Option<Receiver<DeviceList>>,
    preview: Option<Session>,
    rec: RecState,
    system: Option<Input>,
    mic: Option<Input>,
    /// Application Audio Capture, when its application is running.
    /// The applications captured on their own that are running, by executable.
    app_inputs: Vec<(String, Input)>,
    /// Plays the monitored channels; only while some channel is monitored.
    monitor: Option<audio::Monitor>,
    /// Windows' default output device, to tell whether monitoring plays where desktop audio
    /// records (refreshed with the devices).
    default_output: Option<String>,
    /// The channel whose properties are open, and the one chosen in the list.
    audio_window: Option<ChannelId>,
    audio_selected: Option<ChannelId>,
    audio_apps: Vec<capture::AudioApp>,
    cameras: Vec<CameraDevice>,
    camera: Option<Camera>,
    /// The settings as last saved, and when they were last compared with them.
    saved_settings: String,
    settings_checked: Instant,
    /// The error OK in Settings showed when the file could not be written, until a retry saves it.
    settings_error: Option<String>,
    /// The camera stopping by itself has been dealt with (see `camera_ended`).
    camera_ended_shown: bool,
    /// The mixer's meters, one per channel row (Desktop, Mic/Aux, then the applications).
    meters: Vec<ChannelMeter>,
    meter_last: Instant,
    /// For audio inputs to wake the UI when they start to make sound.
    ctx: egui::Context,
    /// When the window was last drawn, to tell when it is not shown (see `preview_hidden`).
    last_drawn: Instant,
    texture: Option<TextureHandle>,
    texture_seq: Option<u64>,
    /// The selected window was closed: until when a new one of the same name is looked for, and
    /// when next.
    window_gone: Option<(Instant, Instant)>,
    /// When the applications' captures were last compared with the processes running.
    app_audio_checked: Instant,
    /// When a window the scene waits for was last looked for.
    source_waited: Instant,
    /// Choosing a region on the preview, and the drag in progress (start, end).
    picking_region: bool,
    /// Whether the last pass made no preview pictures (window hidden or preview disabled).
    preview_was_off: bool,
    region_drag: Option<(egui::Pos2, egui::Pos2)>,
    status: Option<Status>,
    settings: Option<SettingsDialog>,
    /// La última página que se vio de los Ajustes.
    settings_page: SettingsPage,
    /// «Probar mi PC».
    pc_test: main_ui::PcTest,
    /// El último mensaje que vio la ventanita (su secuencia), y desde cuándo.
    bar_status: Option<(u64, Instant)>,
    /// Error de captura/codificador que detuvo la sesión mientras se terminaba de guardar el archivo.
    saving_stop_error: Option<String>,
    /// Los cuadros perdidos de los últimos 10 segundos, por la PC y por la conexión, con cuándo
    /// se leyó cada muestra: un cuadro suelto no es una placa al límite.
    losses: VecDeque<(Instant, [u64; 2])>,
    cpu: CpuMeter,
    actions: Arc<Mutex<Vec<Action>>>,
    hotkeys: Option<GlobalHotkeys>,
    /// The global hotkeys are registered (see `sync_hotkeys`).
    hotkeys_bound: bool,
    /// The action of each bound hotkey, by index, shared with the hotkey handler.
    bound_actions: Arc<Mutex<Vec<Action>>>,
    /// A push-to-talk hotkey is registered: Mic/Aux is heard only while it is held.
    push_to_talk: bool,
    /// Each push-to-talk hotkey (first and second combination) is held.
    talking: [bool; 2],
    /// The indexes, among the bound hotkeys, of the push-to-talk ones that were registered.
    talk_bindings: Vec<usize>,
    /// The main window, for excluding it from capture.
    native_window: Option<isize>,
    /// Whether the window is currently kept out of screen captures: the setting is on and a
    /// recording, the replay buffer or a stream is running. While idle it is left in captures,
    /// so screenshots of Mirilla show the window instead of a see-through hole.
    capture_excluded: bool,
    /// The two moments (prepare vs live/recording) and the floating bar ("la tirita").
    overlay: OverlayState,
    /// Last time we checked for an exclusive fullscreen game in prepare mode.
    last_fullscreen_check: Instant,
    /// Hotkeys that Windows refused to register (shown in prepare mode).
    hotkey_warning: Option<String>,
    /// Twitch EventSub chat and native alerts.
    twitch_state: crate::twitch::TwitchState,
    twitch_worker: Option<crate::twitch::TwitchWorker>,
    /// While the account is being connected, besides the one that reads the chat.
    twitch_sign_in: Option<crate::twitch::TwitchWorker>,
    /// The request about the channel (title or category) in flight, one at a time.
    twitch_channel: Option<crate::twitch::TwitchWorker>,
    title: title_ui::TitleField,
    /// YouTube Live Chat read-only connection.
    youtube_state: crate::youtube::YouTubeState,
    youtube_worker: Option<crate::youtube::YouTubeWorker>,
    youtube_sign_in: Option<crate::youtube::YouTubeWorker>,
    youtube_title: title_ui::YouTubeTitle,
    /// Local named-pipe control server for Stream Deck (only when `config.stream_deck` is enabled).
    control: Option<crate::control::ControlServer>,
    adaptive: Option<crate::perf::AdaptiveBitrate>,
    last_stream_drops: u64,
    /// In-memory sanitized diagnostic log and performance report.
    diag: crate::diag::DiagLog,
    diag_open: bool,
    /// Where the window is, kept as it moves and saved when Mirilla closes.
    window_place: Option<WindowPlace>,
    tray: Option<Tray>,
    tray_commands: Arc<Mutex<Vec<TrayCommand>>>,
    /// Minimized to the tray.
    hidden: bool,
    /// A newer release, once an update check has answered.
    update: Option<Release>,
    update_check: Option<UpdateCheck>,
    /// The dialog telling of `update` is open.
    update_dialog: bool,
    updating: Updating,
    /// Files being written in the background (a stopped recording, a replay).
    jobs: Vec<JoinHandle<Status>>,
    /// Output files named this run, which may not exist yet.
    named: HashSet<PathBuf>,
    /// The question open about Start / Stop Streaming.
    confirm: Option<Confirm>,
    /// After a restart for streaming: whether to start the recording and the replay buffer
    /// again (with the stream's settings), once the old session is saved.
    restart_outputs: Option<(bool, bool)>,
    telemetry: Telemetry,
    scene_ui: SceneUi,
    /// Multistreaming, the stream delay, auto-record and the Stats window.
    stream_ui: StreamUi,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, config: Config) -> Self {
        let bar_place = config.bar_place;
        // In the background: otherwise the first recording would start more than a second late.
        #[cfg(windows)]
        crate::platform::encoder::list_hardware_encoders_early();
        // Fonts downloaded or imported for text layers, private to this process, before any text
        // is drawn.
        if let Some(window) = crate::platform::sys::window_handle(cc) {
            theme::title_bar_of(window);
        }
        theme::set_theme(&cc.egui_ctx, config.theme);
        apply_theme(&cc.egui_ctx);
        i18n::set(config.language.unwrap_or_else(Language::system));
        let actions = Arc::new(Mutex::new(Vec::new()));
        let bound_actions: Arc<Mutex<Vec<Action>>> = Arc::default();
        let on_key = {
            let (actions, bound, ctx) = (actions.clone(), bound_actions.clone(), cc.egui_ctx.clone());
            move |index: usize, down: bool| {
                if let Some(action) = bound.lock().unwrap().get(index).and_then(|&bound| hotkey_action(bound, down)) {
                    actions.lock().unwrap().push(action);
                    ctx.request_repaint();
                }
            }
        };
        let (hotkeys, hotkey_error) = match GlobalHotkeys::new(on_key) {
            Ok(hotkeys) => (Some(hotkeys), None),
            Err(e) => (None, Some(e)),
        };

        let mut app = Self {
            system: None,
            mic: None,
            app_inputs: Vec::new(),
            monitor: None,
            default_output: None,
            audio_window: None,
            audio_selected: None,
            audio_apps: Vec::new(),
            cameras: Vec::new(),
            camera: None,
            saved_settings: serde_json::to_string(&config).unwrap_or_default(),
            settings_checked: Instant::now(),
            settings_error: None,
            camera_ended_shown: false,
            config,
            sources: Vec::new(),
            selected: None,
            system_devices: Vec::new(),
            mic_devices: Vec::new(),
            devices_rx: None,
            preview: None,
            rec: RecState::Idle,
            meters: Vec::new(),
            meter_last: Instant::now(),
            ctx: cc.egui_ctx.clone(),
            last_drawn: Instant::now(),
            texture: None,
            texture_seq: None,
            window_gone: None,
            app_audio_checked: Instant::now(),
            source_waited: Instant::now(),
            picking_region: false,
            preview_was_off: false,
            region_drag: None,
            status: None,
            settings: None,
            settings_page: SettingsPage::General,
            pc_test: main_ui::PcTest::default(),
            bar_status: None,
            saving_stop_error: None,
            losses: VecDeque::new(),
            cpu: CpuMeter { last: None, percent: 0.0 },
            actions,
            hotkeys,
            hotkeys_bound: false,
            bound_actions,
            push_to_talk: false,
            talking: [false; 2],
            talk_bindings: Vec::new(),
            native_window: crate::platform::sys::window_handle(cc),
            capture_excluded: false,
            overlay: OverlayState::new(bar_place),
            last_fullscreen_check: Instant::now() - Duration::from_secs(10),
            hotkey_warning: None,
            twitch_state: Default::default(),
            twitch_worker: None,
            twitch_sign_in: None,
            twitch_channel: None,
            title: Default::default(),
            youtube_state: crate::youtube::YouTubeState::default(),
            youtube_worker: None,
            youtube_sign_in: None,
            youtube_title: Default::default(),
            control: None,
            adaptive: None,
            last_stream_drops: 0,
            diag: crate::diag::DiagLog::new(),
            diag_open: false,
            window_place: None,
            tray: None,
            tray_commands: Arc::new(Mutex::new(Vec::new())),
            hidden: false,
            update: None,
            update_check: None,
            update_dialog: false,
            updating: Updating::No,
            jobs: Vec::new(),
            named: HashSet::new(),
            confirm: None,
            restart_outputs: None,
            telemetry: Telemetry::default(),
            scene_ui: SceneUi::default(),
            stream_ui: StreamUi::default(),
        };
        // Still hidden: shown where it was, not first where the system puts a new window.
        #[cfg(windows)]
        if let (Some(window), Some(place)) = (app.native_window, app.config.window)
            && let Some(position) = place.position
        {
            crate::platform::sys::move_window(window, position, place.maximized);
        }
        // Check if a previous update completed, or warn if we are still on the older version.
        #[cfg(windows)]
        if let Some(expected) = update::check_pending_install() {
            app.set_status(
                tr!(
                    "La actualización a Mirilla {} no se completó (o falta reiniciar Windows).",
                    "The update to Mirilla {} did not complete (or a Windows restart is required).",
                    expected
                ),
                None,
                true,
            );
        }
        // The Flatpak has no network access, for privacy; Linux users follow the Releases page.
        if cfg!(windows) && app.config.check_updates {
            app.check_for_updates(&cc.egui_ctx, false);
        }
        let commands = app.tray_commands.clone();
        match Tray::new(&cc.egui_ctx, [crate::TRAY_ICON_RGBA, crate::LIVE_TRAY_ICON_RGBA], 32, move |c| commands.lock().unwrap().push(c)) {
            Ok(tray) => app.tray = Some(tray),
            Err(e) => app.set_status(tr!("Icono de la bandeja no disponible: {}", "Tray icon unavailable: {}", e), None, true),
        }
        // Mirilla started again: as if its tray icon were clicked.
        #[cfg(windows)]
        {
            let (commands, ctx) = (app.tray_commands.clone(), cc.egui_ctx.clone());
            crate::platform::sys::on_show_request(move || {
                commands.lock().unwrap().push(TrayCommand::Show);
                ctx.request_repaint();
            });
        }
        app.apply_capture_visibility();
        app.refresh_devices();
        // The application first: desktop audio leaves it out.
        app.restart_app_audios();
        app.restart_input(InputKind::System);
        app.restart_input(InputKind::Microphone);
        app.config.migrate_to_scenes();
        // The first scene may have been named before the language was known.
        crate::scene::localize_default_names(&mut app.config.scenes);
        app.load_scene_into_legacy();
        crate::art::ensure_files(&mut app.config.scenes);
        app.pick_saved_source();
        app.restart_preview(&cc.egui_ctx);
        app.restart_camera(&cc.egui_ctx);
        app.bind_hotkeys();
        if let Some(e) = hotkey_error {
            app.set_status(tr!("Atajos globales no disponibles: {}", "Global hotkeys unavailable: {}", e), None, true);
        }
        if let Some(err) = app.config.load_error.clone() {
            let text = tr!(
                "No se pudieron leer los ajustes guardados ({}): no se van a sobrescribir hasta reiniciar.",
                "Could not read saved settings ({}): they will not be overwritten until restart.",
                err
            );
            app.settings_error = Some(text.clone());
            app.set_status(text, None, true);
        }
        // Keys from an older version, in plain text: written encrypted now, not at the next change.
        if app.config.secrets_in_plain_text && app.config.load_error.is_none() {
            let _ = app.config.save();
        }
        if app.config.secrets_lost {
            app.set_status(
                tr!(
                    "No se pudieron descifrar las claves de transmisión de los ajustes (¿copiados de otro equipo o usuario de Windows?) y se vaciaron. Vuelve a escribirlas en Ajustes › Emisión.",
                    "Stream keys in the settings could not be decrypted (copied from another computer or Windows user?) and were cleared. Enter them again in Settings › Stream."
                ),
                None,
                true,
            );
        }
        // Another Mirilla may still be writing that recording.
        if crate::config::first_instance() {
            app.recover_last_recording();
        }
        app
    }

    /// A recording Mirilla was writing when it stopped (a crash, a power cut) is still a
    /// fragmented MP4: make it a regular one. A finished recording is left as it is.
    fn recover_last_recording(&mut self) {
        let Some(path) = self.config.last_recording.take() else { return };
        // Saved before the repair: a file that crashed it would otherwise crash every start.
        let _ = self.config.save();
        match crate::mp4::repair(&path) {
            Ok(true) => {
                let shown = crate::platform::sys::display_path(&path);
                self.set_status(tr!("Se recuperó la grabación interrumpida '{}'", "Recovered the interrupted recording '{}'", shown.display()), Some(path), false);
            }
            // Another Mirilla is still writing it: kept, in case that one stops before finishing it.
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => self.config.last_recording = Some(path),
            // File deleted by the user: nothing left to recover or report.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            // Damaged beyond repair: warn once without restoring, so the notice does not loop every start.
            Err(e) if matches!(e.kind(), std::io::ErrorKind::InvalidData | std::io::ErrorKind::UnexpectedEof) => {
                let shown = crate::platform::sys::display_path(&path);
                self.set_status(
                    tr!("No se pudo recuperar la grabación '{}': {}", "Could not recover recording '{}': {}", shown.display(), e),
                    None,
                    true,
                );
            }
            // Other I/O errors (permissions, temporary lock): restore pending and tell the user.
            Err(e) => {
                let shown = crate::platform::sys::display_path(&path);
                self.config.last_recording = Some(path);
                self.set_status(
                    tr!("No se pudo recuperar la grabación '{}': {}", "Could not recover recording '{}': {}", shown.display(), e),
                    None,
                    true,
                );
            }
            Ok(false) => {}
        }
    }

    /// `path` was finished whole: there is nothing to repair at the next start. Saved with the
    /// settings on exit; if Mirilla stops before that, the repair finds a regular file.
    fn recording_finished(&mut self, path: &Path) {
        if self.config.last_recording.as_deref() == Some(path) {
            self.config.last_recording = None;
        }
    }

    fn is_recording(&self) -> bool {
        matches!(self.rec, RecState::Active { recording: Some(_), .. })
    }

    fn is_replaying(&self) -> bool {
        matches!(self.rec, RecState::Active { replay: true, .. })
    }

    fn is_streaming(&self) -> bool {
        matches!(self.rec, RecState::Active { stream: Some(_), .. })
    }

    fn is_session_active(&self) -> bool {
        matches!(self.rec, RecState::Active { .. })
    }

    /// The capture session of a recording or the replay buffer.
    fn active_session(&self) -> Option<&Session> {
        match &self.rec {
            RecState::Active { session, .. } => Some(session),
            _ => None,
        }
    }

    fn is_paused(&self) -> bool {
        self.is_recording() && self.active_session().is_some_and(|s| s.shared.outputs.lock().unwrap().file_paused())
    }

    /// Recording and the encoder clock is running (pausing before that would be lost).
    fn is_live(&self) -> bool {
        self.is_recording() && self.active_session().is_some_and(|s| s.shared.encoder_ready.load(Ordering::Acquire))
    }

    /// Lists the sources again (windows come and go). The selection is left as it is: only the
    /// user changes it, and a source that went away is noticed when its capture ends.
    fn refresh_source_list(&mut self) {
        self.sources = capture::list_sources();
    }

    /// At start-up: selects the saved source, or else the first one.
    fn pick_saved_source(&mut self) {
        self.refresh_source_list();
        let saved = self.config.source_label.as_deref().and_then(|label| saved_source(&self.sources, label));
        match saved.map(|s| (s.id, s.label.clone())) {
            Some((id, label)) => {
                self.selected = Some(id);
                // A window found by its application has another title now: follow_window looks
                // for that one if the window closes and opens again.
                self.config.source_label = Some(label);
            }
            // A window whose program is known and is not open yet: the scene waits for it
            // (`follow_saved_window`) instead of taking another source.
            None if self.waited_window().is_some() => self.selected = None,
            // A scene without a screen (a "Be right back" one) captures none.
            // La de juego hecha espera una pantalla: la recibe como una escena vacía.
            None if self.config.source_label.is_none()
                && !self.config.scenes_migrated
                && !self.config.scene().items.is_empty()
                && self.config.scene().art() != Some(crate::art::SceneArt::Gameplay) => self.selected = None,
            None => {
                self.selected = self.sources.first().map(|s| s.id);
                // A region belongs to the source it was drawn on.
                self.config.region = None;
                if let Some(id) = self.selected
                    && self.config.scene().capture().is_none()
                {
                    self.set_scene_capture(id);
                }
            }
        }
    }

    fn refresh_devices(&mut self) {
        self.system_devices = audio::list_devices(InputKind::System);
        self.mic_devices = audio::list_devices(InputKind::Microphone);
        self.default_output = audio::default_output();
    }

    fn refresh_devices_async(&mut self, ctx: &egui::Context) {
        if self.devices_rx.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        thread::Builder::new()
            .name("audio-devices".into())
            .spawn(move || {
                let sys = audio::list_devices(InputKind::System);
                let mic = audio::list_devices(InputKind::Microphone);
                let out = audio::default_output();
                let _ = tx.send((sys, mic, out));
                ctx.request_repaint();
            })
            .ok();
        self.devices_rx = Some(rx);
    }

    /// The chosen desktop audio device, if it is connected. One that is not (unplugged, a dock not
    /// seen yet) stays chosen, to be used again once it is back; the default device is used
    /// meanwhile.
    fn system_device(&self) -> Option<&str> {
        connected(&self.config.system_device, &self.system_devices)
    }

    fn selected_source(&self) -> Option<&Source> {
        self.selected.and_then(|id| self.sources.iter().find(|s| s.id == id))
    }

    /// Makes `id` the scene's screen or window. While recording or live (on Windows), the
    /// session captures it from now on without stopping.
    fn select_source(&mut self, ctx: &egui::Context, id: SourceId) {
        self.selected = Some(id);
        // A region belongs to the source it was drawn on.
        self.config.region = None;
        self.config.source_label = self.selected_source().map(|s| s.label.clone());
        self.set_scene_capture(id);
        self.apply_source_change(ctx, true, None);
    }

    fn set_status(&mut self, text: impl Into<String>, file: Option<PathBuf>, error: bool) {
        let text = text.into();
        if error {
            self.diag.log(format!("Error: {text}"));
        }
        self.status = Some(Status::new(text, file, error));
    }

    fn channel(&self, kind: InputKind) -> (bool, Option<String>, f32) {
        let c = &self.config;
        match kind {
            InputKind::System | InputKind::SystemExcept(_) => {
                (c.system_audio, self.system_device().map(str::to_owned), channel_gain(c.system_volume, c.system_muted))
            }
            InputKind::Microphone => (c.mic, connected(&c.mic_device, &self.mic_devices).map(str::to_owned), self.mic_gain()),
            // Applications start in `start_app_audios`, each with its own volume.
            InputKind::Application(_) => (false, None, 0.0),
        }
    }

    /// The executable of the game (or window) captured in the scene shown or, when that one has
    /// none, in another: its sound goes on while a scene without it is shown.
    fn game_exe(&self) -> Option<String> {
        let scenes = std::iter::once(self.config.scene()).chain(&self.config.scenes);
        let windows = scenes.flat_map(|scene| &scene.items).filter_map(|item| match &item.kind {
            crate::scene::LayerKind::Window(c) => window_app(&c.label),
            _ => None,
        });
        windows.into_iter().find(|exe| !shared_host(exe)).map(str::to_owned)
    }

    /// The executable an application's channel captures now; none for the game when no scene
    /// captures one, or when it has a channel of its own.
    fn app_exe(&self, key: &str) -> Option<String> {
        if key != crate::config::GAME_AUDIO {
            return Some(key.to_owned());
        }
        self.game_exe().filter(|exe| !self.config.app_audios.iter().any(|a| a.exe.eq_ignore_ascii_case(exe)))
    }

    /// Captures each configured application that is running now (each its own channel); one
    /// already captured from the same process keeps going.
    fn start_app_audios(&mut self) {
        let running = Programs::now();
        let mut old = std::mem::take(&mut self.app_inputs);
        for app in self.config.app_audios.clone() {
            let captured = captured_process(&old, &app.exe);
            let Some(pid) = self.app_exe(&app.exe).and_then(|exe| running.find(&exe, captured)) else { continue };
            let kind = InputKind::Application(pid);
            let kept = old.iter().position(|(exe, input)| exe.eq_ignore_ascii_case(&app.exe) && input.kind == kind && input.shared.error().is_none());
            let input = match kept {
                Some(i) => old.remove(i).1,
                None => {
                    let input = Input::start(kind, None, channel_gain(app.volume, app.muted), Some(self.ctx.clone()));
                    input.shared.set_settings(app.channel);
                    input
                }
            };
            self.app_inputs.push((app.exe.clone(), input));
        }
    }

    /// An application may have started, restarted or exited since, and a capture that failed may
    /// be back (`retry_failed`): when one did, the applications' captures start again. All of them
    /// do, so one that keeps failing is not retried in the middle of a stream.
    fn follow_app_audios(&mut self, retry_failed: bool) {
        if self.config.app_audios.is_empty() {
            return;
        }
        let running = Programs::now();
        let stale = self.config.app_audios.iter().any(|app| {
            let captured = captured_process(&self.app_inputs, &app.exe);
            let pid = self.app_exe(&app.exe).and_then(|exe| running.find(&exe, captured));
            let input = self.app_inputs.iter().find(|(e, _)| e.eq_ignore_ascii_case(&app.exe)).map(|(_, i)| i);
            app_audio_stale(captured, pid, retry_failed && input.is_some_and(|i| i.shared.error().is_some()))
        });
        if stale {
            self.restart_app_audios();
        }
    }

    /// Restarts the applications' captures and, when that changes what desktop audio has to
    /// leave out, desktop audio too.
    fn restart_app_audios(&mut self) {
        self.start_app_audios();
        if self.system.as_ref().is_some_and(|s| s.kind != self.wanted_system_kind()) {
            self.restart_input(InputKind::System);
        }
        self.refresh_monitor();
        self.sync_mixer();
    }

    fn restart_input(&mut self, kind: InputKind) {
        let kind = match kind {
            InputKind::System | InputKind::SystemExcept(_) => self.wanted_system_kind(),
            other => other,
        };
        let (enabled, device, gain) = self.channel(kind);
        let settings = match kind {
            InputKind::Microphone => self.config.mic_channel,
            _ => self.config.system_channel,
        };
        let slot = match kind {
            InputKind::Microphone => &mut self.mic,
            _ => &mut self.system,
        };
        *slot = None; // release the device before reopening it
        *slot = enabled.then(|| Input::start(kind, device, gain, Some(self.ctx.clone())));
        if let Some(input) = slot {
            input.shared.set_settings(settings);
        }
        if kind == InputKind::Microphone
            && let Some(mic) = &self.mic
        {
            mic.shared.set_denoise(self.config.mic_denoise);
        }
        self.refresh_monitor();
        self.sync_mixer();
    }

    /// What the mixer mixes: desktop audio, the microphone and each application captured.
    fn mixer_inputs(&self) -> Vec<Arc<InputShared>> {
        [self.system.as_ref(), self.mic.as_ref()]
            .into_iter()
            .flatten()
            .chain(self.app_inputs.iter().map(|(_, i)| i))
            .map(|i| i.shared.clone())
            .collect()
    }

    /// A session follows its inputs: one restarted while it runs (a microphone changed, an
    /// application added) is swapped in the mixer without stopping it.
    fn sync_mixer(&mut self) {
        let inputs = self.mixer_inputs();
        if let RecState::Active { mixer: Some(mixer), .. } = &self.rec {
            mixer.set_inputs(inputs);
            return;
        }
        // Started without any input there is no audio track to add one to.
        if matches!(&self.rec, RecState::Active { mixer: None, .. }) && !inputs.is_empty() {
            self.set_status(tr!("Esta sesión empezó sin audio: se va a oír desde la próxima.", "This session started without audio: it will be heard from the next one."), None, false);
        }
    }

    fn restart_camera(&mut self, ctx: &egui::Context) {
        (self.camera, self.camera_ended_shown) = (None, false);
        if let Some(session) = self.shown_session() {
            session.clear_camera();
        }
        if let Some(c) = &self.config.camera {
            self.camera = Some(Camera::start(c.device.clone(), Some(ctx.clone())));
        }
        self.connect_camera();
    }

    /// The camera overlay, when a camera is configured and running.
    #[cfg(test)]
    fn overlay(&self) -> Option<Place> {
        self.camera.as_ref().filter(|c| !c.shared.ended()).and(self.config.camera.as_ref()).map(|c| c.place)
    }

    /// A camera that stops sending pictures without an error leaves its last one frozen: it is
    /// opened again, and after a few times in vain it counts as stopped.
    fn watch_camera(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        let Some(camera) = &mut self.camera else { return };
        if camera.tries > 0 {
            let last = *camera.shared.last.lock().unwrap();
            match last {
                Some(at) if now.saturating_duration_since(at) <= Duration::from_secs(1) => {
                    let since = *camera.recovered_since.get_or_insert(now);
                    if now.saturating_duration_since(since) >= Duration::from_secs(5) {
                        camera.tries = 0;
                        camera.recovered_since = None;
                        self.diag.log("La cámara volvió a mandar imágenes");
                    }
                }
                _ => camera.recovered_since = None,
            }
        }
        if !camera.stuck(now) {
            return;
        }
        if camera.tries >= camera::TRIES {
            if !camera.shared.ended() {
                camera.give_up();
            }
            return;
        }
        let Some(device) = self.config.camera.as_ref().map(|c| c.device.clone()) else { return };
        let Some(old) = self.camera.take() else { return };
        self.diag.log(format!("La cámara dejó de mandar imágenes: se abre de nuevo ({} de {})", old.tries + 1, camera::TRIES));
        self.camera = Some(Camera::reopen(old, device, Some(ctx.clone())));
        self.connect_camera();
    }

    /// A camera that stopped by itself (unplugged, say): its picture leaves a recording going on,
    /// and the user is told once.
    fn camera_ended(&mut self) {
        let Some(camera) = &self.camera else { return };
        if !camera.shared.ended() || camera.retrying() || self.camera_ended_shown {
            return;
        }
        self.camera_ended_shown = true;
        *camera.shared.sink.lock().unwrap() = None;
        let error = camera.shared.error.lock().unwrap().clone().unwrap_or_default();
        if let Some(session) = self.shown_session() {
            session.clear_camera();
        }
        self.set_status(tr!("La cámara se detuvo: {}", "The camera stopped: {}", error), None, true);
    }

    fn restart_preview(&mut self, ctx: &egui::Context) {
        self.preview = None;
        self.texture_seq = None;
        if self.active_session().is_some() {
            return;
        }
        #[cfg(windows)]
        if let Some(SourceId::Window(w)) = self.selected
            && !capture::window_open(w)
            && !self.follow_window(ctx)
        {
            return;
        }
        self.window_gone = None;
        // Without a screen, a scene's images, texts and webcam are still shown (Windows draws them).
        let layers = cfg!(windows) && self.config.scene().items.iter().any(|i| i.visible && !i.kind.is_capture());
        if self.selected.is_none() && !layers {
            return;
        }
        let composition = self.build_composition();
        let opts = SessionOptions {
            source: self.selected,
            fps: preview_capture_fps(self.config.preview_fps),
            cursor: self.config.cursor,
            preview_fps: self.config.preview_fps,
            record: None,
            canvas: self.canvas_setup(),
            composition: composition.clone(),
        };
        match Session::start(opts, Some(ctx.clone())) {
            Ok(s) => {
                self.preview = Some(s);
                self.scene_ui.pushed = Some(composition);
                self.connect_camera();
            }
            Err(e) => self.source_lost(tr!("No se pudo capturar la fuente: {}", "Could not capture the source: {}", e)),
        }
    }

    /// The selected window was closed. A game switching between full screen and a window closes
    /// its window and opens a new one with the same name, maybe a moment later: that one is
    /// selected instead. It is looked for every 250 ms for 2 s; then the source is lost.
    #[cfg(windows)]
    fn follow_window(&mut self, ctx: &egui::Context) -> bool {
        // Only a window that was not there before: not another one already open with that name.
        let known: Vec<SourceId> = self.sources.iter().map(|s| s.id).collect();
        self.refresh_source_list();
        let label = self.config.source_label.as_deref();
        let new = self.sources.iter().find(|s| matches!(s.id, SourceId::Window(_)) && !known.contains(&s.id) && Some(s.label.as_str()) == label);
        if let Some(new) = new {
            self.selected = Some(new.id);
            return true;
        }
        let now = Instant::now();
        let (until, next) = self.window_gone.get_or_insert((now + Duration::from_secs(2), now));
        if now < *until {
            *next = now + Duration::from_millis(250);
            ctx.request_repaint_after(Duration::from_millis(250));
        } else {
            self.window_gone = None;
            // Its program may open a window again later: the scene waits for it
            // (`follow_saved_window`) instead of saying that the source is gone.
            if self.waited_window().is_some() {
                (self.selected, self.texture, self.texture_seq) = (None, None, None);
                return false;
            }
            // A message shown meanwhile, such as where the recording of that window went, stays.
            let shown = self.status.take().filter(|s| !s.error);
            self.source_lost(
                tr!("La fuente ya no está disponible. Añade otra con el botón +.", "The source is no longer available. Add another one with the + button.").into(),
            );
            if shown.is_some() {
                self.status = shown;
            }
        }
        false
    }

    /// The window the scene waits for: the label of its capture, when that is a window whose
    /// program is known. A Store app or a folder shares its executable with unrelated windows.
    fn waited_window(&self) -> Option<String> {
        let label = self.config.scene().capture().and_then(|i| i.kind.capture())?.label.as_str();
        let app = window_app(label)?;
        (!shared_host(app)).then(|| label.to_owned())
    }

    /// A window the scene expects is not open: every 2 s the windows are listed again, and when
    /// it is there it becomes the source. One the user took out of the scene is not waited for.
    fn follow_saved_window(&mut self, ctx: &egui::Context) {
        if self.selected.is_some() || self.window_gone.is_some() || self.waited_window().is_none() {
            return;
        }
        ctx.request_repaint_after(Duration::from_secs(2));
        if self.source_waited.elapsed() < Duration::from_secs(2) {
            return;
        }
        self.source_waited = Instant::now();
        self.refresh_source_list();
        if self.take_waited_window() {
            self.apply_source_change(ctx, true, None);
        }
    }

    /// The window the scene waits for is among the sources listed now: it becomes the source, as
    /// if the user had chosen it, but the region drawn on the program stays.
    fn take_waited_window(&mut self) -> bool {
        let Some(label) = self.waited_window() else { return false };
        let Some((id, found)) = saved_source(&self.sources, &label).map(|s| (s.id, s.label.clone())) else { return false };
        self.selected = Some(id);
        // The window found has its own title now: the scene keeps that label.
        self.config.source_label = Some(found.clone());
        self.set_scene_capture_label(found);
        true
    }

    /// The selected source cannot be captured (e.g. its window was closed): stop showing
    /// it as the source and drop its last frame from the preview.
    fn source_lost(&mut self, message: String) {
        self.preview = None;
        self.selected = None;
        self.texture = None;
        self.texture_seq = None;
        self.set_status(message, None, true);
    }

    fn handle(&mut self, ctx: &egui::Context, action: Action) {
        match action {
            Action::ToggleRecording => match self.rec {
                RecState::Saving(_) => {}
                RecState::Active { recording: Some(_), .. } => self.stop_recording(ctx),
                _ => self.start_recording(ctx),
            },
            Action::ToggleReplay => match self.rec {
                RecState::Saving(_) => {}
                RecState::Active { replay: true, .. } => self.stop_replay(ctx),
                _ => self.start_replay(ctx),
            },
            Action::SaveReplay => self.save_replay(ctx),
            Action::TogglePause => {
                if self.is_live()
                    && let Some(session) = self.active_session()
                {
                    let mut outputs = session.shared.outputs.lock().unwrap();
                    let paused = outputs.file_paused();
                    outputs.set_file_paused(!paused);
                }
            }
            Action::Screenshot => self.take_screenshot(ctx),
            Action::ToggleMicMute => {
                self.config.mic_muted = !self.config.mic_muted;
                self.apply_mic_gain();
            }
            Action::Talk(n, down) => {
                self.talking[n] = down;
                self.apply_mic_gain();
            }
            Action::ToggleStream => self.request_toggle_stream(ctx),
            Action::ToggleOverlay => self.toggle_overlay_mode(ctx),
            Action::ToggleChat => {
                if self.is_streaming() {
                    self.overlay.toggle_chat(true);
                    self.apply_overlay_mode(ctx);
                }
            }
            Action::ToggleControls => {
                if self.is_session_active() {
                    self.overlay.toggle_controls();
                    self.apply_overlay_mode(ctx);
                }
            }
            Action::Scene(n) => self.switch_scene(ctx, n),
        }
    }

    /// Start / Stop Streaming from the button, the tray or a hotkey: asks first if set to.
    fn request_toggle_stream(&mut self, ctx: &egui::Context) {
        if matches!(self.rec, RecState::Saving(_)) {
            return;
        }
        // A second Stop while the delay is flushed cuts it short.
        if self.stream_ui.flushing {
            return self.discard_delay_and_stop(ctx);
        }
        let streaming = self.is_streaming();
        match stream_confirmation(streaming, &self.config) {
            Some(confirm) => self.ask(ctx, confirm),
            None if streaming => self.stop_streaming(ctx),
            None => self.start_streaming(ctx),
        }
    }

    /// Opens a question; a hotkey or the tray may have asked with the window out of sight.
    fn ask(&mut self, ctx: &egui::Context, confirm: Confirm) {
        // En la ventanita, terminar se pregunta ahí mismo; lo demás necesita la pantalla grande.
        if self.overlay.applied_mode == OverlayMode::Bar {
            if confirm == Confirm::StopStream {
                (self.overlay.controls_open, self.overlay.asking_to_end) = (true, true);
                if self.hidden || ctx.input(|i| i.viewport().minimized) == Some(true) {
                    self.show_window(ctx);
                }
                ctx.request_repaint();
                return;
            }
            if !self.overlay.try_expand() {
                return;
            }
        }
        self.confirm = Some(confirm);
        if self.hidden || ctx.input(|i| i.viewport().minimized) == Some(true) {
            self.show_window(ctx);
        }
    }

    /// What the answered question asked for.
    fn confirmed(&mut self, ctx: &egui::Context, confirm: Confirm) {
        match confirm {
            Confirm::StartStream if !self.is_streaming() => self.start_streaming(ctx),
            Confirm::StopStream if self.is_streaming() => self.stop_streaming(ctx),
            Confirm::StreamConflict(_) => self.restart_for_stream(ctx),
            _ => {}
        }
    }

    /// Stops the running session (its recording is saved) and starts it again with the stream's
    /// settings, the stream with it.
    fn restart_for_stream(&mut self, ctx: &egui::Context) {
        let RecState::Active { recording, replay, .. } = &self.rec else { return self.start_streaming(ctx) };
        self.restart_outputs = Some((recording.is_some(), *replay));
        self.stop_session(ctx, StopReason::User);
        // Only the replay buffer: nothing to save, so it starts again now.
        if matches!(self.rec, RecState::Idle) {
            self.resume_outputs(ctx);
        }
    }

    /// The second half of `restart_for_stream`, once the old session is saved.
    fn resume_outputs(&mut self, ctx: &egui::Context) {
        let Some((record, replay)) = self.restart_outputs.take() else { return };
        // Where the recording was saved stays on the status line unless starting fails.
        let saved = self.status.take();
        self.start_streaming(ctx);
        if self.is_streaming() {
            // Auto-record may have started it with the stream already.
            if record && !self.is_recording() {
                self.start_recording(ctx);
            }
            if replay {
                self.start_replay(ctx);
            }
        }
        if !self.status.as_ref().is_some_and(|s| s.error) && saved.is_some() {
            self.status = saved;
        }
    }

    /// Why a stream must not join the running session as it is, if it must not.
    fn active_stream_conflict(&self) -> Option<StreamConflict> {
        let RecState::Active { session, mixer, encoding, .. } = &self.rec else { return None };
        let output = self.output_size(session);
        // Started before something was to be left out of the VOD: its audio cannot be added now.
        let no_vod_audio = mixer.is_some() && self.config.wants_vod_audio() && !encoding.vod_audio;
        // Una grabación en 2K corta en otro archivo antes de transmitir: el vivo va con otra
        // calidad. Se mira antes que lo demás, que da por buena a una sesión de transmisión.
        let too_big = self.config.records_2k_only() && !encoding.stream_settings && {
            let (resolution, fps) = self.config.session_quality(true);
            resolution.apply(output) != output || fps != encoding.fps
        };
        too_big
            .then(|| StreamConflict::of(encoding, output))
            .or_else(|| stream_conflict(encoding, output, &self.config.stream))
            .or_else(|| no_vod_audio.then(|| StreamConflict { no_vod_audio, ..StreamConflict::of(encoding, output) }))
    }

    /// Something was told to stay out of the VOD while live, and this stream has no audio apart
    /// for it: it counts from the next one.
    fn vod_audio_waits(&self) -> bool {
        let RecState::Active { encoding, .. } = &self.rec else { return false };
        self.streaming_to_twitch() && self.config.wants_vod_audio() && !encoding.vod_audio
    }

    /// The size the session encodes at: known once its encoder exists, guessed until then.
    fn output_size(&self, session: &Session) -> (u32, u32) {
        // A vertical canvas is its own resolution.
        let vertical = if cfg!(windows) { self.config.canvas.size() } else { None };
        session.shared.sizes.lock().unwrap().map(|(_, out)| out).or(vertical).unwrap_or_else(|| {
            let fallback = self.texture.as_ref().map_or((1920, 1080), |t| {
                let s = t.resolution();
                (s[0] as u32, s[1] as u32)
            });
            self.config.resolution.apply(fallback)
        })
    }

    /// Mic/Aux is silent while push-to-talk is set up and its hotkey is not held.
    fn mic_waiting_to_talk(&self) -> bool {
        self.push_to_talk && !self.talking.contains(&true)
    }

    fn mic_gain(&self) -> f32 {
        channel_gain(self.config.mic_volume, self.config.mic_muted || self.mic_waiting_to_talk())
    }

    fn apply_mic_gain(&self) {
        if let Some(mic) = &self.mic {
            mic.shared.set_gain(self.mic_gain());
        }
    }

    fn start_recording(&mut self, ctx: &egui::Context) {
        if let Some(problem) = self.output_dir_problem() {
            return self.set_status(problem, None, true);
        }
        if let Err(e) = std::fs::create_dir_all(&self.config.output_dir) {
            return self.set_status(tr!("No se puede usar la ruta de grabación: {}", "Cannot use the recording path: {}", e), None, true);
        }
        let joins_stream = self.is_streaming();
        if !self.start_session(ctx, false) {
            return;
        }
        // Named by the template (the time, by default) and the scene on air.
        let stem = crate::config::file_stem(&self.config.filename_template, crate::platform::sys::local_time(), &self.config.scene().name);
        let split = self.config.split_mode;
        let RecState::Active { session, recording, .. } = &mut self.rec else { return };
        let path = unused_name(&self.config.output_dir, &stem, "mp4", &mut self.named);
        {
            let mut outputs = session.shared.outputs.lock().unwrap();
            outputs.set_split(split);
            outputs.start_file(path.clone());
        }
        *recording = Some(Recording);
        self.status = None;
        // Saved now, so the next start can repair the file if Mirilla stops while writing it.
        self.config.last_recording = Some(path);
        let _ = self.config.save();
        // One encoder for both: the recording is made at the stream's bitrate.
        if joins_stream && let RecState::Active { session, encoding, .. } = &self.rec {
            let kbps = encoding.video_bitrate(self.output_size(session)) / 1000;
            let text = tr!("La grabación comparte el codificador de la transmisión ({} kbps, {}).", "Recording shares the stream encoder ({} kbps, {}).", kbps, rate_label(encoding.cbr));
            self.set_status(text, None, false);
        }
    }

    fn start_replay(&mut self, ctx: &egui::Context) {
        if !self.start_session(ctx, false) {
            return;
        }
        let RecState::Active { session, replay, .. } = &mut self.rec else { return };
        session.shared.outputs.lock().unwrap().set_replay(Some(self.config.replay_seconds));
        *replay = true;
    }

    fn start_streaming(&mut self, ctx: &egui::Context) {
        if !self.config.stream.primary_enabled {
            return self.set_status(tr!("Elegí Twitch o YouTube antes de empezar.", "Choose Twitch or YouTube first."), None, true);
        }
        let stream = &self.config.stream;
        let server = stream.effective_server();
        // Cada lugar y cuenta marcada necesita su clave: mejor saberlo antes de salir en vivo.
        let missing = stream
            .destinations()
            .into_iter()
            .find(|to| {
                let key = if to.is(stream.service) { Some(&stream.key) } else { stream.extra_of(*to).map(|n| &stream.extra_targets[n].key) };
                key.is_none_or(|key| key.trim().is_empty())
            })
            .map(|to| to.name().to_owned())
            .or_else(|| {
                stream
                    .extra_targets
                    .iter()
                    .find(|t| t.enabled && t.key.trim().is_empty())
                    .map(|t| t.label())
            });
        let target = match missing {
            Some(name) => Err(tr!("Falta la clave de {}: pegala en Ajustes › Transmisión.", "The {} key is missing: paste it in Settings › Stream.", name)),
            None => parse_rtmp_url(&server, &stream.key),
        };
        let target = match target {
            Ok(target) => target,
            Err(e) => {
                self.set_status(e, None, true);
                if self.settings.is_none() {
                    self.open_settings_page(SettingsPage::Stream);
                }
                return;
            }
        };
        // A recording or replay buffer running with its own settings (VBR at 24 Mbps, say) would
        // be sent to the server as it is: never silently.
        if let Some(conflict) = self.active_stream_conflict() {
            return self.ask(ctx, Confirm::StreamConflict(conflict));
        }
        if !self.start_session(ctx, true) {
            return;
        }
        if !self.config.records_2k_only() {
            self.config.stream_quality = Some((self.config.resolution, self.config.fps));
        }
        let Some(meta) = self.stream_meta(self.config.stream.service) else { return };
        let delay = self.config.stream.delay();
        let RecState::Active { session, stream, .. } = &mut self.rec else { return };
        let (client, sink) = StreamClient::start(target, meta, self.config.stream.auto_reconnect, Some(ctx.clone()));
        let added = {
            let mut outputs = session.shared.outputs.lock().unwrap();
            // Before the first target joins: one delay for every target.
            outputs.set_stream_delay(delay);
            outputs.add_stream(0, sink)
        };
        if !added {
            // HEVC or AV1 never goes into FLV (`stream_conflict` keeps sessions from getting here).
            thread::spawn(move || client.stop());
            return self.set_status(stream_ui::not_streamable(), None, true);
        }
        *stream = Some(client);
        self.status = None;
        self.stream_ui.primary_error = None;
        if self.config.adaptive_bitrate {
            let target = self.config.stream.video_bitrate_kbps;
            self.adaptive = Some(crate::perf::AdaptiveBitrate::new(target));
            self.last_stream_drops = 0;
            if let Some(s) = &mut self.diag.session {
                s.adaptive_target_kbps = Some(target);
            }
        }
        // The other targets of the live, each on its own connection.
        self.start_extra_targets(ctx);
        if stream_ui::auto_record_on_stream_start(self.config.auto_record_when_streaming, self.is_recording()) {
            self.start_recording(ctx);
            self.stream_ui.auto_recording = self.is_recording();
        }
    }

    /// What the stream is described with: what the encoder really runs with, which a session
    /// started for a recording sets. Only Twitch takes the VOD's audio.
    fn stream_meta(&self, service: crate::config::StreamService) -> Option<StreamMeta> {
        let RecState::Active { session, encoding, .. } = &self.rec else { return None };
        let (width, height) = self.output_size(session);
        let has_audio = self.system.is_some() || self.mic.is_some() || !self.app_inputs.is_empty();
        Some(StreamMeta {
            width,
            height,
            fps: encoding.fps,
            video_kbps: encoding.video_bitrate((width, height)) / 1000,
            audio_kbps: encoding.audio_bitrate / 1000,
            has_audio,
            vod_audio: encoding.vod_audio && service == crate::config::StreamService::Twitch,
        })
    }

    /// Stop Streaming: with a stream delay holding something, it is still sent at its pace (the
    /// end of the live is not cut off for viewers), and the streams stop once it is out; a second
    /// Stop cuts it short. Otherwise everything stops now.
    fn stop_streaming(&mut self, ctx: &egui::Context) {
        if self.stream_ui.flushing {
            return self.discard_delay_and_stop(ctx);
        }
        let RecState::Active { session, stream: Some(_), .. } = &self.rec else { return };
        if session.shared.outputs.lock().unwrap().start_delay_flush() {
            self.stream_ui.flushing = true;
            ctx.request_repaint();
            return;
        }
        self.finish_stop_streaming(ctx);
    }

    /// Discard Delay & Stop Now.
    fn discard_delay_and_stop(&mut self, ctx: &egui::Context) {
        if let RecState::Active { session, .. } = &self.rec {
            session.shared.outputs.lock().unwrap().discard_delay();
        }
        self.finish_stop_streaming(ctx);
    }

    /// Stops every stream target now, and the recording that
    /// auto-record started with the stream unless it is to go on.
    fn finish_stop_streaming(&mut self, ctx: &egui::Context) {
        let stop_recording = stream_ui::auto_record_stops_with_stream(self.stream_ui.auto_recording, self.config.keep_recording_when_stream_stops, self.is_recording());
        (self.stream_ui.flushing, self.stream_ui.auto_recording, self.stream_ui.primary_error) = (false, false, None);
        self.overlay.asking_to_end = false;
        self.adaptive = None;
        self.last_stream_drops = 0;
        let RecState::Active { session, recording, replay, stream, extras, .. } = &mut self.rec else { return };
        let Some(client) = stream.take() else { return };
        session.shared.outputs.lock().unwrap().clear_streams();
        let others: Vec<StreamClient> = extras.drain(..).filter_map(|t| t.client).collect();
        thread::spawn(move || {
            client.stop();
            others.into_iter().for_each(StreamClient::stop);
        });
        let last_output = recording.is_none() && !*replay;
        if last_output {
            self.stop_session(ctx, StopReason::User);
        } else if stop_recording {
            self.stop_recording(ctx);
        }
    }

    /// Why files cannot go to the recordings folder, if they cannot.
    fn output_dir_problem(&self) -> Option<String> {
        crate::platform::sys::volatile(&self.config.output_dir).then(|| {
            tr!(
                "La ruta de grabación no está compartida con Mirilla: lo que se guardara ahí se perdería al cerrarlo. Elige la carpeta con Examinar.",
                "The recording path is not shared with Mirilla: anything saved there would be lost when it closes. Choose the folder with Browse."
            )
            .to_owned()
        })
    }

    /// Saves the replay buffer as a new file, in the background.
    fn save_replay(&mut self, ctx: &egui::Context) {
        let Some(session) = self.active_session().filter(|_| self.is_replaying()) else {
            return self.set_status(tr!("Inicia el búfer de repetición para poder guardar repeticiones.", "Start the replay buffer to save replays."), None, true);
        };
        if let Some(problem) = self.output_dir_problem() {
            return self.set_status(problem, None, true);
        }
        let replay = session.shared.outputs.lock().unwrap().replay();
        let replay = match replay {
            Ok(replay) => replay,
            Err(e) => return self.set_status(tr!("No se pudo guardar la repetición: {}", "Could not save the replay: {}", e), None, true),
        };
        let path = new_output(&self.config.output_dir, Some(tr!("Repetición", "Replay")), "mp4", &mut self.named);
        self.spawn_job(ctx, move || match std::fs::create_dir_all(path.parent().unwrap_or(&path)).map_err(|e| e.to_string()).and_then(|()| replay.save(path)) {
            Ok(path) => saved(tr!("Repetición guardada en '{}'", "Replay saved to '{}'", crate::platform::sys::display_path(&path).display()), path),
            Err(e) => failed(tr!("No se pudo guardar la repetición: {}", "Could not save the replay: {}", e)),
        });
    }

    /// Runs `job` on another thread; its status is shown when it ends, and exit waits for it.
    /// A recording cut into parts: each part done is finished in the background (the encoder
    /// goes on with the next), and the part being written is the one to repair after a crash.
    fn split_upkeep(&mut self, ctx: &egui::Context) {
        let RecState::Active { session, recording: Some(_), .. } = &self.rec else { return };
        let (done, current) = {
            let mut outputs = session.shared.outputs.lock().unwrap();
            (outputs.take_done_parts(), outputs.current_path().map(Path::to_owned))
        };
        for part in done {
            self.spawn_job(ctx, move || match part.finish() {
                Ok(path) => saved(tr!("Parte guardada en '{}'", "Part saved to '{}'", crate::platform::sys::display_path(&path).display()), path),
                Err(e) => failed(tr!("Error al guardar la grabación: {}", "Error saving the recording: {}", e)),
            });
        }
        if let Some(current) = current
            && self.config.last_recording.as_ref() != Some(&current)
        {
            self.named.insert(current.clone());
            self.config.last_recording = Some(current);
            let _ = self.config.save();
        }
    }

    fn spawn_job(&mut self, ctx: &egui::Context, job: impl FnOnce() -> Status + Send + 'static) {
        let ctx = ctx.clone();
        self.jobs.push(thread::spawn(move || {
            let status = job();
            ctx.request_repaint();
            status
        }));
    }

    /// Starts capturing and encoding for a recording, stream or the replay buffer, unless already
    /// doing so. Returns whether the session is running.
    fn start_session(&mut self, ctx: &egui::Context, for_stream: bool) -> bool {
        match self.rec {
            RecState::Active { .. } => return true,
            RecState::Saving(_) => return false,
            RecState::Idle => {}
        }
        // On Windows a scene of images, texts or a webcam alone can be recorded too.
        let layers = cfg!(windows) && self.config.scene().items.iter().any(|i| i.visible);
        if self.selected.is_none() && !layers {
            self.set_status(tr!("Añade una fuente con el botón + del panel Fuentes.", "Add a source with the + button in the Sources dock."), None, true);
            return false;
        }
        let source = self.selected;
        // One capture session at a time: the recording session also feeds the preview.
        self.preview = None;
        // A menu left open (the session started from a hotkey) would still change the sources.
        egui::Popup::close_all(ctx);

        // The application may have started, restarted or exited since, and a device that failed
        // (unplugged) may be back.
        self.follow_app_audios(true);
        if input_failed(&self.system) {
            self.restart_input(InputKind::System);
        }
        if input_failed(&self.mic) {
            self.restart_input(InputKind::Microphone);
        }
        // A camera that stopped (unplugged, say) may be back.
        if self.camera.as_ref().is_some_and(|c| c.shared.ended()) {
            self.restart_camera(ctx);
        }
        let inputs = self.mixer_inputs();
        // The tracks recorded: Track 1 alone, or each one a channel is sent to.
        let settings: Vec<audio::ChannelSettings> = inputs.iter().map(|i| i.settings()).collect();
        let mut tracks = audio::output_tracks(self.config.multi_track_audio, &settings);
        // The stream's encoder settings for a stream, and for recordings if asked: a stream can
        // then join the session at any time.
        let stream_settings = for_stream;
        let (resolution, fps) = self.config.session_quality(for_stream);
        let record = RecordConfig {
            quality: self.config.quality,
            resolution,
            audio: !inputs.is_empty(),
            audio_tracks: tracks.len().max(1),
            vod_audio: !inputs.is_empty() && self.config.wants_vod_audio(),
            bitrate_override: recording_bitrate(&self.config, stream_settings),
            cbr: stream_settings && self.config.stream.rate_control == RateControl::Cbr,
            keyframe_secs: if stream_settings { self.config.stream.keyframe_interval_secs } else { 2 },
            audio_bitrate: if stream_settings { self.config.stream.audio_bitrate_bps() } else { 192_000 },
            // A session a stream may join is H.264, the only codec FLV carries; HEVC and AV1 are
            // for recordings and the replay buffer.
            video: VideoChoice {
                codec: if stream_settings { VideoCodec::H264 } else { self.config.video_codec },
                encoder: self.config.video_encoder.clone(),
                adapter: self.config.gpu_adapter,
            },
        };
        if record.vod_audio {
            tracks.push(audio::VOD_TRACK);
        }
        let encoding = EncodingProfile::new(&record, fps, stream_settings);
        let composition = self.build_composition();
        let opts = SessionOptions {
            source,
            fps,
            cursor: self.config.cursor,
            preview_fps: self.config.preview_fps,
            record: Some(record),
            canvas: self.canvas_setup(),
            composition: composition.clone(),
        };
        let session = match Session::start(opts, Some(ctx.clone())) {
            Ok(s) => s,
            Err(e) => {
                self.restart_preview(ctx);
                let msg = if for_stream {
                    tr!("No se pudo iniciar la transmisión: {}", "Could not start streaming: {}", e)
                } else {
                    tr!("No se pudo iniciar la sesión: {}", "Could not start the session: {}", e)
                };
                self.set_status(msg, None, true);
                return false;
            }
        };
        let mixer = (!inputs.is_empty()).then(|| {
            let shared = session.shared.clone();
            Mixer::start(inputs, tracks, self.config.multi_track_audio, shared.encoder_ready.clone(), shared.clock.clone(), move |pcm| {
                if let Some(enc) = shared.encoder.lock().unwrap().as_ref() {
                    enc.push_audio(pcm);
                }
            })
        });
        self.rec = RecState::Active { session: Box::new(session), mixer, recording: None, replay: false, stream: None, extras: Vec::new(), encoding };
        self.scene_ui.pushed = Some(composition);
        self.connect_camera();
        self.apply_capture_visibility();
        true
    }

    fn stop_recording(&mut self, ctx: &egui::Context) {
        // Stopped by hand (or failed): no longer the stream's to stop.
        self.stream_ui.auto_recording = false;
        let RecState::Active { session, recording, replay, stream, .. } = &mut self.rec else { return };
        if recording.is_none() {
            return;
        }
        if !*replay && stream.is_none() {
            return self.stop_session(ctx, StopReason::User);
        }
        *recording = None;
        // Another output keeps the session going: only the file ends.
        let file = session.shared.outputs.lock().unwrap().take_file();
        self.set_status(tr!("Guardando grabación…", "Saving recording…"), None, false);
        self.spawn_job(ctx, move || match file.map(PendingFile::finish) {
            Some(Ok(path)) => saved(tr!("Grabación guardada en '{}'", "Recording saved to '{}'", crate::platform::sys::display_path(&path).display()), path),
            Some(Err(e)) => failed(tr!("Error al guardar la grabación: {}", "Error saving the recording: {}", e)),
            None => failed(tr!("no se capturó ningún fotograma", "no frames were captured").into()),
        });
    }

    fn stop_replay(&mut self, ctx: &egui::Context) {
        let RecState::Active { session, recording, replay, stream, .. } = &mut self.rec else { return };
        *replay = false;
        if recording.is_none() && stream.is_none() {
            return self.stop_session(ctx, StopReason::User);
        }
        session.shared.outputs.lock().unwrap().set_replay(None);
    }

    /// Ends capture and encoding, writing out the recording if there is one.
    fn stop_session(&mut self, ctx: &egui::Context, why: StopReason) {
        let RecState::Active { session, mixer, recording, stream, extras, .. } = std::mem::replace(&mut self.rec, RecState::Idle) else {
            return;
        };
        (self.stream_ui.flushing, self.stream_ui.auto_recording, self.stream_ui.primary_error) = (false, false, None);
        session.shared.outputs.lock().unwrap().clear_streams();
        let clients: Vec<StreamClient> = stream.into_iter().chain(extras.into_iter().filter_map(|t| t.client)).collect();
        if !clients.is_empty() {
            thread::spawn(move || clients.into_iter().for_each(StreamClient::stop));
        }
        drop(mixer);
        if let Some(camera) = &self.camera {
            *camera.shared.sink.lock().unwrap() = None;
        }
        let (encoder, stop_error) = session.stop();
        let reason = stop_message(&why, stop_error.as_deref(), recording.is_some());
        if let Some(err) = &stop_error {
            self.diag.log(format!("Error al detener la captura: {err}"));
        } else if let StopReason::EncoderFailed(err) = &why {
            self.diag.log(format!("Error del codificador: {err}"));
        }
        if recording.is_none() {
            // Only the replay buffer: nothing to write; let the encoder wind down elsewhere.
            if let Some(encoder) = encoder {
                thread::spawn(move || encoder.finish().map(PendingFile::finish));
            }
            self.restart_preview(ctx);
            if let Some(reason) = reason {
                self.set_status(reason, None, true);
            }
            return;
        }
        self.saving_stop_error = stop_error.clone().or_else(|| match &why {
            StopReason::EncoderFailed(err) => Some(err.clone()),
            _ => None,
        });
        let (tx, rx) = mpsc::channel();
        let ctx2 = ctx.clone();
        // Finalizing the MP4 can take a moment; keep the UI responsive.
        thread::spawn(move || {
            let result = match encoder.map(Encoder::finish) {
                Some(Some(file)) => file.finish(),
                _ => Err(stop_error.unwrap_or_else(|| tr!("no se capturó ningún fotograma", "no frames were captured").into())),
            };
            let _ = tx.send(result);
            ctx2.request_repaint();
        });
        self.rec = RecState::Saving(rx);
        self.set_status(reason.unwrap_or_else(|| tr!("Guardando grabación…", "Saving recording…").into()), None, false);
    }

    fn show_window(&mut self, ctx: &egui::Context) {
        if std::mem::take(&mut self.hidden) {
            self.set_taskbar_button(true);
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }

    /// Keeps where the window is and how big, for `on_exit` to save. Minimized or full screen it
    /// is not where it should open again; maximized, its size and place are the ones from before.
    fn track_window_place(&mut self, ctx: &egui::Context) {
        if self.overlay.applied_mode != OverlayMode::Prepare {
            return;
        }
        let zoom = ctx.zoom_factor();
        // The size from the area egui draws in, known everywhere: the window's own rectangles
        // need its position, which Wayland does not tell.
        let (minimized, maximized, fullscreen, outer, size, scale) = ctx.input(|i| {
            let v = i.viewport();
            (v.minimized, v.maximized, v.fullscreen, v.outer_rect, i.viewport_rect().size(), v.native_pixels_per_point)
        });
        if minimized == Some(true) || fullscreen == Some(true) {
            return;
        }
        let maximized = maximized == Some(true);
        let mut place = self.window_place.or(self.config.window).unwrap_or(WindowPlace { position: None, size: [1201.0, 753.0], maximized });
        place.maximized = maximized;
        if !maximized && size.x > 0.0 && size.y > 0.0 {
            place.size = [size.x * zoom, size.y * zoom];
            // egui's points are the desktop's pixels divided by the screen's scale and the zoom.
            let pixels = outer.zip(scale).map(|(outer, scale)| outer.min * scale * zoom);
            place.position = if cfg!(windows) { pixels.map(|p| [p.x.round() as i32, p.y.round() as i32]) } else { None };
        }
        self.window_place = Some(place);
    }

    fn set_taskbar_button(&self, visible: bool) {
        if let Some(window) = self.native_window {
            crate::platform::sys::set_taskbar_button(window, visible);
        }
    }

    fn take_screenshot(&mut self, ctx: &egui::Context) {
        if matches!(self.rec, RecState::Saving(_)) {
            return self.set_status(tr!("Espera a que se guarde la grabación.", "Wait until the recording is saved."), None, true);
        }
        let Some(session) = self.active_session().or(self.preview.as_ref()) else {
            return self.set_status(tr!("Añade una fuente con el botón + del panel Fuentes.", "Add a source with the + button in the Sources dock."), None, true);
        };
        if let Some(problem) = self.output_dir_problem() {
            return self.set_status(problem, None, true);
        }
        #[cfg_attr(windows, allow(unused_mut))]
        let (mut width, mut height, mut rgba) = match session.snapshot() {
            Ok(image) => image,
            Err(e) => return self.set_status(tr!("No se pudo hacer la captura: {}", "Could not take the screenshot: {}", e), None, true),
        };
        // The canvas as recorded: every layer drawn, at the canvas size.
        self.save_screenshot(ctx, width, height, rgba);
    }

    /// Writes the picture as a PNG in the recordings folder. PNG encoding of a large frame takes
    /// a moment, so it happens on another thread; exit waits for it, or the file would be left
    /// cut short.
    fn save_screenshot(&mut self, ctx: &egui::Context, width: u32, height: u32, rgba: Vec<u8>) {
        let path = new_output(&self.config.output_dir, Some(tr!("Captura", "Screenshot")), "png", &mut self.named);
        self.spawn_job(ctx, move || {
            match std::fs::create_dir_all(path.parent().unwrap_or(&path)).map_err(|e| e.to_string()).and_then(|()| capture::write_png(&path, width, height, &rgba)) {
                Ok(()) => saved(tr!("Captura guardada en '{}'", "Screenshot saved to '{}'", crate::platform::sys::display_path(&path).display()), path),
                Err(e) => failed(tr!("No se pudo guardar la captura: {}", "Could not save the screenshot: {}", e)),
            }
        });
    }

    /// Checks in the background, including when the automatic start-up check is disabled.
    fn check_for_updates(&mut self, ctx: &egui::Context, manual: bool) {
        if manual {
            self.set_status(tr!("Buscando actualizaciones…", "Checking for updates…"), None, false);
        }
        if let Some(check) = &mut self.update_check {
            // Reuse a pending start-up request instead of making a second GitHub request.
            check.manual |= manual;
            return;
        }
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let _ = tx.send(update::newer_release());
            ctx.request_repaint();
        });
        self.update_check = Some(UpdateCheck { result: rx, manual });
    }

    /// Background bookkeeping; runs even while the window is minimized.
    fn poll(&mut self, ctx: &egui::Context) {
        let actions: Vec<Action> = self.actions.lock().unwrap().drain(..).collect();
        for action in actions {
            let before = (self.is_recording(), self.is_replaying());
            let was_streaming = self.is_streaming();
            self.handle(ctx, action);
            // Said for hotkeys, which work while the window is out of sight.
            if self.config.notifications {
                if let Some((text, on)) = hotkey_notice(before, (self.is_recording(), self.is_replaying())) {
                    crate::platform::sys::flash(text, on);
                } else if !was_streaming && self.is_streaming() {
                    crate::platform::sys::flash(tr!("Transmisión iniciada", "Streaming started"), true);
                } else if was_streaming && !self.is_streaming() {
                    crate::platform::sys::flash(tr!("Transmisión detenida", "Streaming stopped"), false);
                }
            }
        }
        self.split_upkeep(ctx);
        if let Some(rx) = &self.devices_rx {
            match rx.try_recv() {
                Ok((sys, mic, out)) => {
                    self.system_devices = sys;
                    self.mic_devices = mic;
                    self.default_output = out;
                    self.devices_rx = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => self.devices_rx = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(e) = self.hotkeys.as_ref().and_then(GlobalHotkeys::take_error) {
            // The desktop took none of them: push-to-talk would keep Mic/Aux silent for good.
            self.set_push_to_talk(false);
            self.set_status(tr!("Atajos globales no disponibles: {}", "Global hotkeys unavailable: {}", e), None, true);
        }
        let unassigned = self.hotkeys.as_ref().map(GlobalHotkeys::take_unassigned).unwrap_or_default();
        let talks = &self.talk_bindings;
        if self.push_to_talk && !talks.is_empty() && talks.iter().all(|talk| unassigned.contains(talk)) {
            // The desktop gave them no key: nothing could ever let Mic/Aux through.
            self.set_push_to_talk(false);
            self.set_status(tr!("Pulsar para hablar no tiene tecla en el escritorio: Mic/Aux se oye siempre", "Push-to-Talk has no key on the desktop: Mic/Aux is always heard"), None, true);
        }
        if let Some(check) = &self.update_check {
            let result = match check.result.try_recv() {
                Ok(result) => Some(result),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => Some(Err(tr!("La búsqueda de actualizaciones se detuvo.", "The update check stopped.").to_owned())),
            };
            if let Some(result) = result {
                let manual = self.update_check.take().unwrap().manual;
                match result {
                    // The release being downloaded is the one installed; a check meanwhile changes nothing.
                    Ok(_) if matches!(self.updating, Updating::Downloading(_)) => {}
                    Ok(mut release) => {
                        // Only a copy where the installer put it can be updated by the installer.
                        if let Some(release) = &mut release
                            && !update::installed()
                        {
                            release.installer = None;
                        }
                        self.update_dialog = release.as_ref().is_some_and(|r| manual || self.config.skipped_version.as_ref() != Some(&r.version));
                        if manual && release.is_none() {
                            self.set_status(tr!("Mirilla está actualizado.", "Mirilla is up to date."), None, false);
                        } else if manual && self.status.as_ref().is_some_and(|s| s.text == tr!("Buscando actualizaciones…", "Checking for updates…")) {
                            // The dialog opens, and the status bar's link names the new version.
                            self.status = None;
                        }
                        self.update = release;
                        if matches!(self.updating, Updating::Failed(_) | Updating::WaitingForIdle(_)) {
                            self.updating = Updating::No;
                        }
                    }
                    Err(e) if manual => self.set_status(tr!("No se pudieron buscar actualizaciones: {}", "Could not check for updates: {}", e), None, true),
                    Err(_) => {} // An offline start-up check stays quiet.
                }
            }
        }
        if let Updating::Downloading(rx) = &self.updating {
            let recv = match rx.try_recv() {
                Ok(r) => Some(r),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => Some(Err(tr!("La descarga se interrumpió.", "The download was interrupted.").to_owned())),
            };
            if let Some(result) = recv {
                self.updating = match result {
                    // Started from a hotkey or the tray while downloading: closing would end it.
                    Ok(msi) if self.is_session_active() => Updating::WaitingForIdle(msi),
                    Ok(msi) => {
                        #[cfg(windows)]
                        update::install_on_exit(msi);
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        Updating::No
                    }
                    Err(e) => Updating::Failed(tr!("No se pudo descargar la actualización: {}", "Could not download the update: {}", e)),
                };
            }
        }
        let commands: Vec<TrayCommand> = self.tray_commands.lock().unwrap().drain(..).collect();
        for command in commands {
            match command {
                // Settings applies a copy of the config taken when it opened, which a session started
                // now would not be in; stopping is fine.
                TrayCommand::ToggleRecording | TrayCommand::ToggleReplay | TrayCommand::ToggleStream if self.settings.is_some() && !self.is_session_active() => {
                    self.set_status(tr!("Cierra los ajustes para empezar.", "Close Settings to start."), None, true);
                }
                TrayCommand::ToggleStream => self.handle(ctx, Action::ToggleStream),
                TrayCommand::ToggleRecording => self.handle(ctx, Action::ToggleRecording),
                TrayCommand::TogglePause => self.handle(ctx, Action::TogglePause),
                TrayCommand::ToggleReplay => self.handle(ctx, Action::ToggleReplay),
                TrayCommand::SaveReplay => self.handle(ctx, Action::SaveReplay),
                TrayCommand::Screenshot => self.handle(ctx, Action::Screenshot),
                TrayCommand::Show => self.show_window(ctx),
                TrayCommand::Exit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            }
        }
        self.track_window_place(ctx);
        // Minimize to tray: the window stays minimized (a hidden window would stop eframe from
        // handling hotkeys and tray clicks) and only loses its taskbar button.
        let minimized = ctx.input(|i| i.viewport().minimized);
        // If creating the tray icon failed, the taskbar must still offer a way back.
        let minimize_to_tray = self.config.minimize_to_tray && self.tray.is_some();
        if minimize_to_tray && !self.hidden && minimized == Some(true) {
            self.set_taskbar_button(false);
            self.hidden = true;
        } else if self.hidden && (!minimize_to_tray || minimized == Some(false)) {
            // Restored some other way (e.g. Alt+Tab), or no longer minimizing to the tray.
            self.set_taskbar_button(true);
            self.hidden = false;
        }
        let stream_states: Vec<StreamConnectionState> = match &self.rec {
            RecState::Active { stream, extras, .. } => stream
                .iter()
                .chain(extras.iter().filter_map(|t| t.client.as_ref()))
                .map(|c| c.status().state)
                .collect(),
            _ => Vec::new(),
        };
        let streaming = stream_states.iter().any(|s| !matches!(s, StreamConnectionState::Stopped | StreamConnectionState::Failed(_)));
        let stream_connecting = streaming
            && !stream_states.iter().any(|s| matches!(s, StreamConnectionState::Live))
            && stream_states.iter().any(|s| matches!(s, StreamConnectionState::Connecting | StreamConnectionState::Reconnecting(_)));
        let state = TrayState {
            recording: self.is_recording(),
            paused: self.is_paused(),
            replay: self.is_replaying(),
            streaming,
            stream_connecting,
            language: i18n::current(),
        };
        if let Some(tray) = &mut self.tray {
            tray.update(state);
        }
        // La luz de Bolita, también en la barra de tareas.
        let lit = state.recording || state.streaming;
        let id = egui::Id::unique("mirilla window icon lit");
        if ctx.data_mut(|d| std::mem::replace(d.get_temp_mut_or(id, false), lit)) != lit {
            let rgba = if lit { crate::LIVE_ICON_RGBA } else { crate::ICON_RGBA };
            let icon = egui::IconData { rgba: rgba.to_vec(), width: 64, height: 64 };
            ctx.send_viewport_cmd(egui::ViewportCommand::Icon(Some(icon.into())));
        }

        if let RecState::Saving(rx) = &self.rec {
            let recv = match rx.try_recv() {
                Ok(r) => Some(r),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => Some(Err(tr!("El guardado se interrumpió.", "Saving was interrupted.").to_owned())),
            };
            if let Some(result) = recv {
                self.rec = RecState::Idle;
                let stop_err = self.saving_stop_error.take();
                // Before the status: if the source is gone, its error must not hide where the file went.
                self.restart_preview(ctx);
                match result {
                    Ok(path) => {
                        self.recording_finished(&path);
                        let display = crate::platform::sys::display_path(&path);
                        let (msg, is_err) = match stop_err {
                            Some(err) => (
                                tr!(
                                    "Grabación guardada en '{}' (se detuvo por error: {})",
                                    "Recording saved to '{}' (stopped due to error: {})",
                                    display.display(),
                                    err
                                ),
                                true,
                            ),
                            None => (tr!("Grabación guardada en '{}'", "Recording saved to '{}'", display.display()), false),
                        };
                        if self.config.notifications {
                            crate::platform::sys::notify(&msg);
                        }
                        self.set_status(msg, Some(path), is_err)
                    }
                    Err(e) => self.set_status(tr!("Error al guardar la grabación: {}", "Error saving the recording: {}", e), None, true),
                }
                // Restarting with the stream's settings: the old recording is saved, start again.
                self.resume_outputs(ctx);
            }
        }

        let (done, running) = std::mem::take(&mut self.jobs).into_iter().partition(JoinHandle::is_finished);
        self.jobs = running;
        for job in done {
            if let Ok(status) = job.join() {
                // A recording saved while the replay buffer goes on, a replay or a screenshot.
                if let (false, Some(path)) = (status.error, &status.file) {
                    self.recording_finished(path);
                    if self.config.notifications {
                        crate::platform::sys::notify(&status.text);
                    }
                }
                self.status = Some(status);
            }
        }

        // An encoder that failed ends the session, replay buffer included: nothing more would be
        // encoded. A recording that cannot be written (its folder, a full disk) is stopped now,
        // not when the user stops it, so the error shows right away.
        if let RecState::Active { session, recording, .. } = &self.rec {
            let outputs = session.shared.outputs.lock().unwrap();
            if let Some(e) = outputs.encoder_error().map(str::to_owned) {
                drop(outputs);
                return self.stop_session(ctx, StopReason::EncoderFailed(e));
            }
            if recording.is_some() && outputs.failed() {
                drop(outputs);
                return self.stop_recording(ctx);
            }
            drop(outputs);
            // Each stream target fails on its own, and the delay is flushed after Stop.
            if self.stream_upkeep(ctx) {
                return;
            }
        }
        if self.active_session().is_some_and(Session::is_finished) {
            return self.stop_session(ctx, StopReason::Ended);
        }
        if self.preview.as_ref().is_some_and(Session::is_finished) {
            let (_, error) = self.preview.take().expect("checked").stop();
            match error {
                Some(e) => self.source_lost(tr!("No se pudo capturar la fuente: {}", "Could not capture the source: {}", e)),
                #[cfg(windows)]
                None if matches!(self.selected, Some(SourceId::Window(w)) if capture::window_open(w)) => self.source_lost(
                    tr!("Windows dejó de capturar esta ventana. Usa Captura de pantalla.", "Windows stopped capturing this window. Use Display Capture instead.").into(),
                ),
                // Its window was closed: a new one of the same name is looked for.
                #[cfg(windows)]
                None if matches!(self.selected, Some(SourceId::Window(_))) => self.restart_preview(ctx),
                None => self.source_lost(
                    tr!("La fuente ya no está disponible. Añade otra con el botón +.", "The source is no longer available. Add another one with the + button.").into(),
                ),
            }
        }
        if self.window_gone.is_some_and(|(_, next)| Instant::now() >= next) && self.preview.is_none() {
            self.restart_preview(ctx);
        }
        // Un programa elegido sin estar abierto se empieza a capturar cuando se abre. Seguido: hasta
        // entonces suena por el sistema, y de ahí iría al VOD.
        if self.app_audio_checked.elapsed() >= APP_AUDIO_CHECK {
            self.app_audio_checked = Instant::now();
            self.follow_app_audios(false);
        }
        if !self.config.app_audios.is_empty() {
            ctx.request_repaint_after(APP_AUDIO_CHECK);
        }
        self.follow_saved_window(ctx);
        self.sync_legacy_into_scene();
        if cfg!(windows) {
            self.push_composition(ctx);
        }
        self.watch_camera(ctx);
        self.camera_ended();
        self.cpu.update();
        self.update_telemetry();
    }

    /// The status bar's output rate, encoder, free disk space and microphone warning.
    fn update_telemetry(&mut self) {
        let now = Instant::now();
        if self.telemetry.fps_sample.is_none_or(|(at, _)| now.duration_since(at) >= Duration::from_secs(1)) {
            let encoder = self.active_session().and_then(|s| s.shared.encoder.lock().unwrap().as_ref().map(|e| (e.stats().0, e.name().to_owned())));
            let t = &mut self.telemetry;
            match encoder {
                Some((frames, name)) => {
                    if let Some((at, before)) = t.fps_sample {
                        t.fps = Some(output_fps(frames.saturating_sub(before), now.duration_since(at)));
                    }
                    (t.fps_sample, t.encoder) = (Some((now, frames)), Some(name));
                }
                None => (t.fps_sample, t.fps, t.encoder) = (None, None, None),
            }
            self.telemetry.memory = crate::platform::sys::process_memory_bytes();
        }
        let dir = &self.config.output_dir;
        let t = &mut self.telemetry;
        let due = t.disk_checked.as_ref().is_none_or(|(at, checked)| now.duration_since(*at) >= DISK_POLL || checked != dir);
        if due && !t.disk_busy.swap(true, Ordering::AcqRel) {
            t.disk_checked = Some((now, dir.clone()));
            let (dir, free, busy) = (dir.clone(), t.disk_free.clone(), t.disk_busy.clone());
            thread::spawn(move || {
                *free.lock().unwrap() = crate::platform::sys::free_disk_bytes(&dir);
                busy.store(false, Ordering::Release);
            });
        }
        // Muted by hand (not waiting for push-to-talk), while something is recorded or streamed.
        let eligible = self.config.mic && self.config.mic_muted && !self.mic_waiting_to_talk() && self.is_session_active() && self.mic.is_some() && !input_failed(&self.mic);
        // Before the gate, the compressor and the volume: a closed gate or a mute must not hide
        // the voice it warns about.
        let peak = self.mic.as_ref().map_or(0.0, |mic| mic.shared.raw_peak());
        self.telemetry.mic_warning = self.telemetry.talk.update(eligible, peak, now);
    }

    fn update_texture(&mut self, ctx: &egui::Context) {
        let Some(session) = self.active_session().or(self.preview.as_ref()) else { return };
        let (seq, image) = {
            let guard = session.shared.preview.lock().unwrap();
            let Some(frame) = guard.as_ref() else { return };
            if self.texture_seq == Some(frame.seq) && self.texture.is_some() {
                return;
            }
            (frame.seq, egui::ColorImage::from_rgba_unmultiplied(frame.size, &frame.rgba))
        };
        self.texture_seq = Some(seq);
        match &mut self.texture {
            Some(t) => t.set(image, TextureOptions::LINEAR),
            None => self.texture = Some(ctx.load_texture("preview", image, TextureOptions::LINEAR)),
        }
    }

    fn open_settings(&mut self) {
        self.open_settings_page(self.settings_page);
    }

    fn open_settings_page(&mut self, page: SettingsPage) {
        if self.is_session_active() && !self.overlay.capture_hidden_ok {
            self.overlay.try_expand();
            return;
        }
        let ctx = self.ctx.clone();
        self.refresh_devices_async(&ctx);
        self.settings = Some(SettingsDialog {
            draft: self.config.clone(),
            page,
            capturing: None,
            shown_keys: [false; 2],
            source: self.shown_session().and_then(Session::capture_size),
        });
        self.sync_hotkeys();
    }

    fn apply_settings(&mut self, new: Config) {
        let old = self.config.clone();
        // Only Settings' fields come from its draft. Hotkeys and completed jobs can change
        // the live mute and recording state while the dialog is open.
        let c = &mut self.config;
        c.output_dir = typed_output_dir(new.output_dir, &c.output_dir);
        c.language = new.language;
        c.minimize_to_tray = new.minimize_to_tray;
        c.notifications = new.notifications;
        c.chat_sound = new.chat_sound;
        c.stream_deck = new.stream_deck;
        c.confirm_stream_start = new.confirm_stream_start;
        c.confirm_stream_stop = new.confirm_stream_stop;
        c.auto_record_when_streaming = new.auto_record_when_streaming;
        c.keep_recording_when_stream_stops = new.keep_recording_when_stream_stops;
        c.check_updates = new.check_updates;
        c.adaptive_bitrate = new.adaptive_bitrate;
        c.high_priority_recording = new.high_priority_recording;
        c.quality = new.quality;
        c.recording_bitrate_kbps = new.recording_bitrate_kbps;
        c.replay_seconds = new.replay_seconds;
        c.stream = new.stream;
        c.twitch = new.twitch;
        c.youtube = new.youtube;
        c.system_audio = new.system_audio;
        c.system_device = new.system_device;
        c.mic = new.mic;
        c.mic_device = new.mic_device;
        c.mic_denoise = new.mic_denoise;
        c.monitor_device = new.monitor_device;
        // Turned on: the usual track layout, unless the tracks were set by hand already.
        if new.multi_track_audio && !c.multi_track_audio {
            c.apply_track_preset();
        }
        c.multi_track_audio = new.multi_track_audio;
        c.resolution = new.resolution.clamped();
        c.fps = new.fps;
        c.video_codec = new.video_codec;
        c.video_encoder = new.video_encoder;
        c.gpu_adapter = new.gpu_adapter;
        c.filename_template = new.filename_template;
        c.split_mode = new.split_mode.clamped();
        c.preview_fps = new.preview_fps;
        c.hotkeys = new.hotkeys;
        c.hotkeys.move_seconds_up();
        // A recording keeps its canvas until it stops.
        let canvas_changed = (c.canvas, c.vertical_layout) != (new.canvas, new.vertical_layout) && !matches!(self.rec, RecState::Active { .. });
        if canvas_changed {
            (c.canvas, c.vertical_layout) = (new.canvas, new.vertical_layout);
            for scene in &mut c.scenes {
                scene.apply_canvas(new.canvas, new.vertical_layout);
            }
        }
        let c = &self.config;
        if !c.twitch.has_credentials() {
            self.twitch_worker = None;
            self.twitch_state.connected = false;
        }
        if !c.youtube.has_credentials() {
            self.youtube_worker = None;
            self.youtube_state.connected = false;
        }
        // Also when a chosen device was plugged in or out since its input started.
        let on_other = |input: &Option<Input>, wanted: Option<&str>| input.as_ref().is_some_and(|i| i.device.as_deref() != wanted);
        let system_changed = (old.system_audio, &old.system_device) != (c.system_audio, &c.system_device) || on_other(&self.system, self.system_device());
        let mic_changed = (old.mic, &old.mic_device) != (c.mic, &c.mic_device) || on_other(&self.mic, connected(&c.mic_device, &self.mic_devices));
        if old.language != c.language {
            i18n::set(c.language.unwrap_or_else(Language::system));
            crate::scene::localize_default_names(&mut self.config.scenes);
            // Source names are translated ("Pantalla 1" / "Display 1").
            self.refresh_source_list();
            self.config.source_label = self.selected_source().map(|s| s.label.clone());
        }
        // OK also tries again a device that failed (unplugged, then plugged back in); the
        // session, if any, follows the input it restarts.
        if system_changed || input_failed(&self.system) {
            self.restart_input(InputKind::System);
        }
        if mic_changed || input_failed(&self.mic) {
            self.restart_input(InputKind::Microphone);
        }
        if let Some(mic) = &self.mic {
            mic.shared.set_denoise(self.config.mic_denoise);
        }
        self.apply_capture_visibility();
        // A recording keeps its preview rate until it stops.
        if old.preview_fps != self.config.preview_fps || canvas_changed {
            self.load_scene_into_legacy();
            let ctx = self.ctx.clone();
            self.restart_preview(&ctx);
        }
        let hotkeys_changed = old.hotkeys != self.config.hotkeys;
        if hotkeys_changed && self.hotkeys_bound {
            self.bind_hotkeys();
        }
        if let Err(e) = self.config.save() {
            let text = tr!("No se pudieron guardar los ajustes: {}", "Could not save the settings: {}", e);
            self.settings_error = Some(text.clone());
            self.set_status(text, None, true);
        } else if let Ok(saved) = serde_json::to_string(&self.config) {
            self.saved_settings = saved;
        }
    }

    /// Saves the settings once a second when they changed (a volume, a mute, the region…):
    /// signing out or shutting down Windows ends Mirilla without its exit, which saved them.
    fn save_changed_settings(&mut self) {
        if self.settings_checked.elapsed() < Duration::from_secs(1) {
            return;
        }
        self.settings_checked = Instant::now();
        let Ok(now) = serde_json::to_string(&self.config) else { return };
        if now != self.saved_settings && self.config.save().is_ok() {
            self.saved_settings = serde_json::to_string(&self.config).unwrap_or(now);
            // The error is no longer true; another message shown since stays.
            if let Some(text) = self.settings_error.take()
                && self.status.as_ref().is_some_and(|status| status.text == text)
            {
                self.status = None;
            }
        }
    }

    /// Registers the configured hotkeys, reporting the ones another application already uses.
    fn bind_hotkeys(&mut self) {
        self.hotkeys_bound = true;
        let Some(hotkeys) = &mut self.hotkeys else { return };
        let (bindings, actions) = hotkey_bindings(&self.config.hotkeys);
        // Before they are registered: a press of a new one must not be read as the old list's.
        *self.bound_actions.lock().unwrap() = actions.clone();
        let failed = hotkeys.bind(&bindings);
        self.talk_bindings = registered_talks(&bindings, &actions, &failed);
        self.set_push_to_talk(!self.talk_bindings.is_empty());
        if !failed.is_empty() {
            let list = failed.join(", ");
            let msg = tr!("Atajos no disponibles (¿los usa otra aplicación?): {}", "Hotkeys unavailable (used by another application?): {}", list);
            self.hotkey_warning = Some(msg.clone());
            self.set_status(msg, None, true);
        } else {
            self.hotkey_warning = None;
        }
    }

    fn unbind_hotkeys(&mut self) {
        self.hotkeys_bound = false;
        if let Some(hotkeys) = &mut self.hotkeys {
            hotkeys.unbind();
        }
        self.set_push_to_talk(false);
    }

    /// Turns push-to-talk on or off; either way it starts with its hotkey up, as a release
    /// after the hotkeys changed is never told.
    fn set_push_to_talk(&mut self, on: bool) {
        self.push_to_talk = on;
        self.talking = [false; 2];
        self.apply_mic_gain();
    }

    /// While Settings is open the global hotkeys are let go: registered combinations never reach
    /// the window, so they could not be typed again. But not while a recording or the replay
    /// buffer runs, which locks every setting: Stop and Pause must still work from a game.
    fn sync_hotkeys(&mut self) {
        let wanted = hotkeys_wanted(self.settings.is_some(), self.is_session_active());
        if wanted != self.hotkeys_bound {
            if wanted {
                self.bind_hotkeys();
            } else {
                self.unbind_hotkeys();
            }
        }
    }

    /// Keeps the window out of captures while a session is running; idle, it stays visible so
    /// screenshots (Snipping Tool, Print Screen, another app) show the window rather than a hole.
    fn apply_capture_visibility(&mut self) {
        let exclude = self.is_session_active();
        if self.capture_excluded == exclude {
            return;
        }
        crate::platform::sys::hide_new_windows(exclude);
        if let Some(window) = self.native_window {
            let ok = crate::platform::sys::exclude_from_capture(window, exclude);
            self.capture_excluded = if exclude { ok } else { false };
            if exclude {
                self.overlay.capture_hidden_ok = ok;
                if !ok {
                    self.set_status(
                        tr!(
                            "Windows no pudo ocultar Mirilla de la captura: el público podría ver la ventanita.",
                            "Windows could not hide Mirilla from capture: viewers may see the floating bar."
                        ),
                        None,
                        true,
                    );
                }
            }
        } else {
            self.capture_excluded = exclude;
        }
    }

    /// Whether the active stream includes a Twitch destination (primary or multistream target).
    fn streaming_to_twitch(&self) -> bool {
        if !self.is_streaming() {
            return false;
        }
        self.config.stream.service == crate::config::StreamService::Twitch
            || self.config.stream.extra_targets.iter().any(|t| t.enabled && t.service == crate::config::StreamService::Twitch)
    }

    /// Whether the active stream includes a YouTube destination (primary or multistream target).
    fn streaming_to_youtube(&self) -> bool {
        if !self.is_streaming() {
            return false;
        }
        crate::config::Destination::YouTube.is(self.config.stream.service)
            || self.config.stream.extra_targets.iter().any(|t| t.enabled && crate::config::Destination::YouTube.is(t.service))
    }

    /// Steps adaptive bitrate down on new stream drops and recovers once delivery is stable.
    fn tick_adaptive_bitrate(&mut self) {
        if !self.config.adaptive_bitrate || !self.is_streaming() {
            return;
        }
        let Some(ab) = &mut self.adaptive else { return };
        let current_drops = match &self.rec {
            RecState::Active { stream: Some(client), .. } => client.status().dropped_frames,
            _ => return,
        };
        let new_drops = current_drops > self.last_stream_drops;
        self.last_stream_drops = current_drops;
        let now = Instant::now();
        let next_kbps = if new_drops { ab.on_congestion(now) } else { ab.on_stable(now) };
        if let Some(kbps) = next_kbps {
            let applied = if let Some(session) = self.active_session()
                && let Some(enc) = session.shared.encoder.lock().unwrap().as_ref()
            {
                enc.set_bitrate(kbps.saturating_mul(1000));
                true
            } else {
                false
            };
            if applied {
                self.diag.log(format!("Bitrate adaptable -> {kbps} kbps"));
                if let Some(s) = &mut self.diag.session {
                    s.record_adaptive_change(kbps);
                }
            }
        }
    }

    /// Samples session performance metrics once per second into the in-memory diagnostic report.
    fn tick_diag(&mut self) {
        if !self.is_session_active() || self.diag.last_sample_at.elapsed() < Duration::from_secs(1) {
            return;
        }
        self.diag.last_sample_at = Instant::now();
        let (elapsed_secs, _) = self.session_clocks();
        let dropped = match &self.rec {
            RecState::Active { stream: Some(client), .. } => client.status().dropped_frames,
            _ => 0,
        };
        let (captured, encoded, lagged, enc_name) = match self.active_session() {
            Some(session) => {
                let cap = session.shared.frames.load(Ordering::Relaxed);
                let (enc_f, lag_f, name) = session
                    .shared
                    .encoder
                    .lock()
                    .unwrap()
                    .as_ref()
                    .map_or((0, 0, None), |e| {
                        let (ef, lf) = e.stats();
                        (ef, lf, Some(e.name().to_owned()))
                    });
                (cap, enc_f, lag_f, name)
            }
            None => (0, 0, 0, None),
        };
        let (notes, capture) = self.active_session().map(|s| s.shared.capture_notes()).unwrap_or_default();
        for note in notes {
            self.diag.log(note);
        }
        let cpu = self.cpu.percent;
        let mem = self.telemetry.memory;
        let fps = self.telemetry.fps;
        if let Some(s) = &mut self.diag.session {
            s.duration_secs = elapsed_secs;
            s.captured_frames = captured;
            s.encoded_frames = encoded;
            s.lagged_frames = lagged;
            s.dropped_frames = dropped;
            s.capture = capture;
            s.last_output_fps = fps.map(|f| f as f32);
            if let Some(name) = enc_name {
                s.is_software_encoder = crate::perf::is_software_encoder(&name);
                s.encoder = Some(name);
            }
            s.record_sample(cpu as f32, mem);
        }
    }

    /// Builds a sanitized diagnostic report ready to copy or save.
    fn build_diag_report(&self, ctx: &egui::Context) -> String {
        let catalog = output_ui::encoder_catalog(ctx);
        let adapters = catalog.map_or_else(Vec::new, |cat| cat.adapters.iter().map(|(_, n)| n.clone()).collect());
        let hw_h264_encoders = catalog.map_or_else(Vec::new, |cat| {
            cat.encoders(VideoCodec::H264, self.config.gpu_adapter)
                .iter()
                .filter(|e| e.hardware)
                .map(|e| e.name.clone())
                .collect()
        });
        let env = crate::diag::EnvSnapshot {
            version: env!("CARGO_PKG_VERSION"),
            windows_version: crate::platform::sys::windows_version(),
            installed: crate::update::installed(),
            language: self.config.language.unwrap_or_else(Language::system).name(),
            adapters,
            hw_h264_encoders,
            capture_hidden_ok: self.overlay.capture_hidden_ok,
            fullscreen_warning: self.overlay.fullscreen_warning,
            hotkey_warning: self.hotkey_warning.clone(),
            screens: self.diag.screens.clone(),
        };
        let c = &self.config;
        let targets = 1 + c.stream.extra_targets.iter().filter(|t| t.enabled).count();
        let active_scene_sources = c
            .scene()
            .items
            .iter()
            .filter(|i| i.visible)
            .map(|i| i.kind.label().to_owned())
            .collect();
        let encoder_pref = match &c.video_encoder {
            crate::config::EncoderPreference::Auto => "Auto".to_owned(),
            crate::config::EncoderPreference::Software => "Software (CPU)".to_owned(),
            crate::config::EncoderPreference::Named(n) => n.clone(),
        };
        let cfg = crate::diag::ConfigSnapshot {
            resolution: c.resolution.label().to_owned(),
            fps: c.fps,
            codec: c.video_codec.label().to_owned(),
            encoder_pref,
            quality: c.quality.label().to_owned(),
            stream_service: c.stream.service.label().to_owned(),
            stream_targets: targets,
            stream_bitrate_kbps: c.stream.video_bitrate_kbps,
            adaptive_bitrate: c.adaptive_bitrate,
            high_priority_recording: c.high_priority_recording,
            multi_track_audio: c.multi_track_audio,
            vod_audio: c.wants_vod_audio(),
            mic_denoise: c.mic_denoise,
            canvas: c.canvas.label().to_owned(),
            preview_fps: c.preview_fps,
            scene_count: c.scenes.len(),
            active_scene_sources,
        };
        self.diag.render_report(&env, &cfg)
    }

    /// Floating Diagnostics window (View › Diagnostics): sanitized metrics, event log, Copy & Save.
    fn diag_window(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        if !self.diag_open {
            return;
        }
        let report = self.build_diag_report(ctx);
        let mut copy_clicked = false;
        let mut save_clicked = false;
        let mut clear_clicked = false;
        let open = widgets::tool_window(ctx, "diagnostics", tr!("Diagnóstico", "Diagnostics"), 580.0, |ui| {
            let text = tr!("No lleva claves ni rutas tuyas: lo podés compartir para buscar un problema.", "It holds no keys or paths of yours: you can share it to look into a problem.");
            ui.add(egui::Label::new(RichText::new(text).small().color(colors().text_secondary)).wrap());
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                copy_clicked = toned_button(ui, Tone::Primary, tr!("Copiar", "Copy"), Vec2::ZERO).clicked();
                save_clicked = ui.button(tr!("Guardar…", "Save…")).clicked();
                clear_clicked = ui.button(tr!("Vaciar", "Clear")).clicked();
            });
            ui.add_space(6.0);
            inset_frame().show(ui, |ui| {
                egui::ScrollArea::vertical().max_height(310.0).show(ui, |ui| {
                    ui.add(egui::TextEdit::multiline(&mut report.as_str()).font(egui::TextStyle::Monospace).desired_width(f32::INFINITY).frame(egui::Frame::NONE));
                });
            });
        });
        self.diag_open = open;
        if copy_clicked {
            ctx.copy_text(report.clone());
            self.set_status(
                tr!("Informe de diagnóstico copiado al portapapeles.", "Diagnostic report copied to clipboard."),
                None,
                false,
            );
        }
        if save_clicked
            && let Some(path) = file_dialog(frame)
                .set_file_name("mirilla-diagnostico.txt")
                .add_filter("Text", &["txt", "md"])
                .save_file()
        {
            match std::fs::write(&path, report.as_bytes()) {
                Ok(()) => self.set_status(
                    tr!("Informe guardado en '{}'", "Report saved to '{}'", path.display()),
                    Some(path),
                    false,
                ),
                Err(e) => self.set_status(
                    tr!("No se pudo guardar el informe: {}", "Could not save report: {}", e),
                    None,
                    true,
                ),
            }
        }
        if clear_clicked {
            self.diag.clear();
        }
    }

    fn poll_twitch(&mut self) {
        use crate::twitch::{SignIn, TwitchEvent};
        let events: Vec<TwitchEvent> = [&self.twitch_worker, &self.twitch_sign_in, &self.twitch_channel]
            .into_iter()
            .flatten()
            .flat_map(|w| w.rx.try_iter())
            .collect();
        let mut answered = false;
        for event in events {
            match event {
                TwitchEvent::Connected => {
                    self.twitch_state.connected = true;
                    self.diag.log("Twitch EventSub conectado");
                }
                TwitchEvent::Reconnecting(why) => {
                    self.twitch_state.connected = false;
                    self.diag.log(format!("Twitch EventSub reconectando: {why}"));
                }
                TwitchEvent::Note(text) => self.diag.log(text),
                TwitchEvent::Chat(msg) => {
                    self.overlay.message_arrived(&msg.user, &msg.text);
                    if self.config.chat_sound {
                        crate::audio::play_chat_chime(self.config.monitor_device.clone());
                    }
                    self.twitch_state.push_message(msg);
                }
                TwitchEvent::Alert(alert) => self.twitch_state.push_alert(alert),
                TwitchEvent::Renewed { access_token, refresh_token } => self.change_twitch(|t| {
                    t.access_token.clone_from(&access_token);
                    t.refresh_token.clone_from(&refresh_token);
                }),
                TwitchEvent::SignedOut => {
                    self.disconnect_twitch();
                    let text = tr!("Twitch cerró la sesión del chat. Conectá tu cuenta de nuevo.", "Twitch ended the chat session. Connect your account again.");
                    self.twitch_state.sign_in = SignIn::Failed(text.to_owned());
                    self.diag.log("Twitch cerró la sesión");
                    self.set_status(text, None, true);
                }
                TwitchEvent::AuthCode { user_code, page } => self.twitch_state.sign_in = SignIn::Waiting { code: user_code, page },
                TwitchEvent::AuthReady { login, user_id, access_token, refresh_token } => {
                    self.change_twitch(|t| {
                        t.login.clone_from(&login);
                        t.user_id.clone_from(&user_id);
                        t.access_token.clone_from(&access_token);
                        t.refresh_token.clone_from(&refresh_token);
                        t.can_set_category = true;
                    });
                    self.twitch_state.sign_in = SignIn::Idle;
                    // Another account: its channel is not known yet.
                    self.forget_channel();
                    // In a stream already, the chat starts again with this account.
                    (self.twitch_sign_in, self.twitch_worker) = (None, None);
                }
                TwitchEvent::AuthError(text) => {
                    self.twitch_state.sign_in = SignIn::Failed(text);
                    self.twitch_sign_in = None;
                }
                TwitchEvent::Channel(channel) => {
                    self.twitch_state.category = Some(channel.category);
                    self.twitch_state.category_error = None;
                    if !self.title.just_saved() {
                        self.twitch_state.title = Some(channel.title);
                    }
                    answered = true;
                }
                TwitchEvent::Found(found) => {
                    self.twitch_state.found = found;
                    answered = true;
                }
                TwitchEvent::CategoryError(text) => {
                    self.twitch_state.category_error = Some(text);
                    answered = true;
                }
                TwitchEvent::TitleSaved(title) => {
                    self.title.saved(&title);
                    self.queue_youtube_title(&title);
                    self.twitch_state.title = Some(title);
                    answered = true;
                }
                TwitchEvent::TitleChanged(now) => {
                    self.title_failed(title_ui::TitleTrouble::Changed(now.clone()));
                    self.twitch_state.title = Some(now);
                    answered = true;
                }
                TwitchEvent::TitleError(text) => {
                    self.title_failed(title_ui::TitleTrouble::NotSent(text));
                    answered = true;
                }
            }
        }
        // One request at a time: the next one can be sent when this one answered.
        if answered {
            self.twitch_state.category_busy = false;
            self.twitch_channel = None;
        }
    }

    /// Changes the saved Twitch account, also in the copy that Settings may have open.
    fn change_twitch(&mut self, change: impl Fn(&mut crate::twitch::TwitchConfig)) {
        change(&mut self.config.twitch);
        if let Some(dialog) = &mut self.settings {
            change(&mut dialog.draft.twitch);
        }
        let _ = self.config.save();
    }

    /// Asks Twitch for a code to connect the account with.
    fn connect_twitch(&mut self, ctx: &egui::Context) {
        self.twitch_state.sign_in = crate::twitch::SignIn::Asking;
        self.twitch_sign_in = Some(crate::twitch::TwitchWorker::start_device_auth(&self.config.twitch, ctx.clone()));
    }

    fn cancel_twitch(&mut self) {
        self.twitch_state.sign_in = crate::twitch::SignIn::Idle;
        self.twitch_sign_in = None;
    }

    fn disconnect_twitch(&mut self) {
        self.cancel_twitch();
        self.twitch_worker = None;
        self.twitch_state.connected = false;
        self.forget_channel();
        self.change_twitch(crate::twitch::TwitchConfig::sign_out);
    }

    /// Lo que se sabía del canal, y lo que se estaba escribiendo para él.
    fn forget_channel(&mut self) {
        let state = &mut self.twitch_state;
        (state.category, state.category_error, state.category_busy, state.title) = (None, None, false, None);
        state.found.clear();
        self.title = Default::default();
        // Lo que conteste sobre la otra cuenta ya no importa.
        self.twitch_channel = None;
    }

    fn poll_youtube(&mut self) {
        use crate::youtube::{YouTubeEvent, YouTubeSignIn};
        let events: Vec<YouTubeEvent> = [&self.youtube_worker, &self.youtube_sign_in, &self.youtube_title.job]
            .into_iter()
            .flatten()
            .flat_map(|w| w.rx.try_iter())
            .collect();
        for event in events {
            match event {
                YouTubeEvent::Connected => {
                    self.youtube_state.connected = true;
                    self.diag.log("Chat de YouTube conectado");
                    // Ya hay transmisión: el título que esperaba.
                    self.youtube_title.retry();
                }
                YouTubeEvent::Reconnecting(why) => {
                    self.youtube_state.connected = false;
                    self.diag.log(format!("Chat de YouTube reconectando: {why}"));
                }
                YouTubeEvent::Note(text) => self.diag.log(text),
                YouTubeEvent::Chat(msg) => {
                    self.overlay.message_arrived(&msg.user, &msg.text);
                    if self.config.chat_sound {
                        crate::audio::play_chat_chime(self.config.monitor_device.clone());
                    }
                    self.twitch_state.push_message(msg);
                }
                YouTubeEvent::Renewed { access_token, refresh_token } => self.change_youtube(|y| {
                    y.access_token.clone_from(&access_token);
                    if !refresh_token.is_empty() {
                        y.refresh_token.clone_from(&refresh_token);
                    }
                }),
                YouTubeEvent::SignedOut => {
                    self.disconnect_youtube();
                    let text = tr!("YouTube cerró la sesión del chat. Conectá tu cuenta de nuevo.", "YouTube ended the chat session. Connect your account again.");
                    self.youtube_state.sign_in = YouTubeSignIn::Failed(text.to_owned());
                    self.diag.log("YouTube cerró la sesión");
                    self.set_status(text, None, true);
                }
                YouTubeEvent::TitleSaved(title) => self.youtube_title_saved(&title),
                YouTubeEvent::TitleWaiting => self.youtube_title_waits(),
                YouTubeEvent::TitleError(why) => self.youtube_title_failed(&why),
                YouTubeEvent::AuthReady { channel_title, channel_id, access_token, refresh_token } => {
                    self.change_youtube(|y| {
                        y.channel_title.clone_from(&channel_title);
                        y.channel_id.clone_from(&channel_id);
                        y.can_set_title = true;
                        y.access_token.clone_from(&access_token);
                        if !refresh_token.is_empty() {
                            y.refresh_token.clone_from(&refresh_token);
                        }
                    });
                    self.youtube_state.sign_in = YouTubeSignIn::Idle;
                    (self.youtube_sign_in, self.youtube_worker) = (None, None);
                }
                YouTubeEvent::AuthError(text) => {
                    self.youtube_state.sign_in = YouTubeSignIn::Failed(text);
                    self.youtube_sign_in = None;
                }
            }
        }
    }

    fn change_youtube(&mut self, change: impl Fn(&mut crate::youtube::YouTubeConfig)) {
        change(&mut self.config.youtube);
        if let Some(dialog) = &mut self.settings {
            change(&mut dialog.draft.youtube);
        }
        let _ = self.config.save();
    }

    fn connect_youtube(&mut self, ctx: &egui::Context) {
        self.youtube_state.sign_in = crate::youtube::YouTubeSignIn::Waiting;
        self.youtube_sign_in = Some(crate::youtube::YouTubeWorker::start_sign_in(
            self.config.youtube.client_id.clone(),
            self.config.youtube.client_secret.clone(),
            Some(ctx.clone()),
        ));
    }

    fn cancel_youtube(&mut self) {
        self.youtube_state.sign_in = crate::youtube::YouTubeSignIn::Idle;
        self.youtube_sign_in = None;
    }

    fn disconnect_youtube(&mut self) {
        self.cancel_youtube();
        self.youtube_title = Default::default();
        self.youtube_worker = None;
        self.youtube_state.connected = false;
        self.change_youtube(crate::youtube::YouTubeConfig::sign_out);
    }

    fn control_state(&self) -> crate::control::ControlState {
        crate::control::ControlState {
            recording: self.is_recording(),
            streaming: self.is_streaming(),
            paused: self.is_paused(),
            mic_muted: self.config.mic_muted,
            replaying: self.is_replaying(),
            active_scene: self.config.active_scene,
            scenes: self.config.scenes.iter().map(|s| s.name.clone()).collect(),
        }
    }

    fn poll_control(&mut self, ctx: &egui::Context) {
        if !self.config.stream_deck {
            self.control = None;
            return;
        }
        let state = self.control_state();
        let server = self.control.get_or_insert_with(|| crate::control::ControlServer::start(state.clone(), Some(ctx.clone())));
        server.update_state(state);
        let commands: Vec<_> = server.rx.try_iter().collect();
        for cmd in commands {
            use crate::control::ControlCommand;
            let action = match cmd {
                ControlCommand::ToggleRecording => Some(Action::ToggleRecording),
                ControlCommand::TogglePause => Some(Action::TogglePause),
                ControlCommand::ToggleStream => Some(Action::ToggleStream),
                ControlCommand::ToggleMicMute => Some(Action::ToggleMicMute),
                ControlCommand::ToggleReplay => Some(Action::ToggleReplay),
                ControlCommand::SaveReplay => Some(Action::SaveReplay),
                ControlCommand::Screenshot => Some(Action::Screenshot),
                ControlCommand::ToggleOverlay => Some(Action::ToggleOverlay),
                ControlCommand::ToggleChat => Some(Action::ToggleChat),
                ControlCommand::ToggleControls => Some(Action::ToggleControls),
                ControlCommand::SceneIndex(i) => Some(Action::Scene(i)),
                ControlCommand::SceneName(name) => self.config.scenes.iter().position(|s| s.name.eq_ignore_ascii_case(&name)).map(Action::Scene),
                ControlCommand::Status => None,
            };
            if let Some(action) = action {
                self.handle(ctx, action);
            }
        }
        if let Some(server) = &self.control {
            server.update_state(self.control_state());
        }
    }

    /// Pide algo del canal a Twitch, un pedido por vez, y dice si lo pidió. Uno en curso no se corta:
    /// puede estar renovando la sesión, y se perdería.
    fn ask_channel(&mut self, ctx: &egui::Context, ask: crate::twitch::ChannelAsk) -> bool {
        use crate::twitch::{ChannelAsk, TwitchWorker};
        if self.twitch_channel.is_some() {
            return false;
        }
        self.twitch_state.category_busy = match &ask {
            ChannelAsk::Current => self.twitch_state.category.is_none(),
            ask => matches!(ask, ChannelAsk::SetCategory(_)),
        };
        // With the chat running it is the chat that renews: the refresh token works only once.
        let may_renew = self.twitch_worker.is_none();
        self.twitch_channel = Some(TwitchWorker::start_channel(self.config.twitch.clone(), may_renew, ask, ctx.clone()));
        true
    }

    fn toggle_overlay_mode(&mut self, ctx: &egui::Context) {
        if !self.is_session_active() {
            return;
        }
        if self.overlay.expanded_during_session {
            self.overlay.collapse_to_bar();
        } else {
            self.overlay.try_expand();
        }
        self.apply_overlay_mode(ctx);
    }

    /// Lo que va de transmisión o, si solo se graba, de grabación, en segundos; y lo que va grabado.
    fn session_clocks(&self) -> (u64, u64) {
        let recorded = match (self.active_session(), self.is_recording()) {
            (Some(session), true) => session.shared.outputs.lock().unwrap().recorded().as_secs(),
            _ => 0,
        };
        match &self.rec {
            RecState::Active { stream: Some(client), .. } => (client.status().live_since.map_or(0, |t| t.elapsed().as_secs()), recorded),
            _ => (recorded, recorded),
        }
    }

    /// Qué anda mal ahora, y qué hacer con eso. Lo que se perdió hace rato ya no cuenta.
    fn session_troubles(&mut self) -> (Signs, Option<String>) {
        const RECENT: Duration = Duration::from_secs(10);
        let RecState::Active { session, stream, .. } = &self.rec else { return (Signs::default(), None) };
        let lagged = session.shared.encoder.lock().unwrap().as_ref().map_or(0, |e| e.stats().1);
        let status = stream.as_ref().map(StreamClient::status);
        let dropped = status.as_ref().map_or(0, |s| s.dropped_frames);
        let now = Instant::now();
        let sample = [lagged, dropped];
        // Un contador que baja es otra sesión: las muestras viejas ya no valen.
        if self.losses.back().is_some_and(|(_, last)| sample[0] < last[0] || sample[1] < last[1]) {
            self.losses.clear();
        }
        // Sin cambios y hace nada, la muestra no aporta.
        if self.losses.back().is_none_or(|(at, last)| *last != sample || now.duration_since(*at) >= Duration::from_millis(200)) {
            self.losses.push_back((now, sample));
        }
        // Las de hace más de 10 segundos se van, pero siempre queda una con qué comparar.
        while self.losses.len() > 1 && now.duration_since(self.losses[0].0) > RECENT {
            self.losses.pop_front();
        }
        let recent = |n: usize| self.losses.back().map_or(0, |(_, s)| s[n]) - self.losses.front().map_or(0, |(_, s)| s[n]);
        let reconnecting = status.as_ref().is_some_and(|s| matches!(s.state, StreamConnectionState::Reconnecting(_)));
        let failed = status.as_ref().is_some_and(|s| matches!(s.state, StreamConnectionState::Failed(_)));
        let cut = reconnecting || failed;
        let free = *self.telemetry.disk_free.lock().unwrap();
        let low = free.filter(|&free| self.is_recording() && disk_level(free) != DiskLevel::Ok);
        let signs = Signs { mic_muted: self.config.mic && self.config.mic_muted, paused: self.is_paused(), load: too_many_lost(recent(0), self.config.fps), network: cut || too_many_lost(recent(1), self.config.fps), low_disk: low.is_some() };
        let notice = if reconnecting {
            Some(tr!("Se cortó la conexión: reconectando…", "The connection dropped: reconnecting…").to_owned())
        } else if failed {
            Some(tr!("Se cortó la conexión con el destino principal", "Connection to the primary destination failed").to_owned())
        } else if let Some(free) = low {
            Some(tr!("Queda poco lugar en el disco: {}", "The disk is running low: {}", format_bytes(free)))
        } else if signs.load && self.telemetry.encoder.as_deref().is_some_and(crate::perf::is_software_encoder) {
            Some(tr!("El procesador no llega: bajá la calidad", "The CPU cannot keep up: lower the quality").to_owned())
        } else if signs.load {
            Some(tr!("Placa al límite: bajale los gráficos al juego", "Graphics card at its limit: lower the game's graphics").to_owned())
        } else if signs.network {
            Some(tr!("La conexión no alcanza: se pierden cuadros", "The connection falls short: frames are lost").to_owned())
        } else if self.telemetry.mic_warning {
            Some(tr!("Estás hablando con el micrófono silenciado", "You are talking with the microphone muted").to_owned())
        } else {
            None
        };
        (signs, notice)
    }

    /// La ventanita: lo que muestra, dónde va, y lo que se pide desde ella.
    fn floating_bar(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let scene_names: Vec<String> = self.config.scenes.iter().map(|s| s.name.clone()).collect();
        let (elapsed_secs, recorded_secs) = self.session_clocks();
        let (signs, mut notice) = self.session_troubles();
        // Lo último que pasó: un error queda a la vista; una foto, unos segundos.
        if self.bar_status.as_ref().map(|(seq, _)| *seq) != self.status.as_ref().map(|s| s.seq) {
            self.bar_status = self.status.as_ref().map(|s| (s.seq, Instant::now()));
        }
        let mut figures = self.figures();
        if let (Some(status), Some((_, at))) = (&self.status, &self.bar_status) {
            let picture = status.file.as_ref().is_some_and(|f| f.extension().is_some_and(|e| e == "png"));
            if status.error {
                notice = notice.or(Some(status.text.clone()));
            } else if picture && at.elapsed() < Duration::from_secs(3) {
                figures = tr!("Foto guardada", "Photo saved").to_owned();
            }
        }
        let current_alert = self.twitch_state.current_alert(Instant::now()).cloned();
        let chat_hint = if self.twitch_state.connected {
            tr!("El chat de Twitch está conectado.", "The Twitch chat is connected.")
        } else if self.config.twitch.has_credentials() {
            tr!("Conectando con el chat de Twitch…", "Connecting to the Twitch chat…")
        } else {
            tr!("El chat de Twitch no está conectado", "The Twitch chat is not connected")
        };
        let view = BarView {
            streaming: self.is_streaming(),
            recording: self.is_recording(),
            paused: self.is_paused(),
            mic_muted: self.config.mic_muted,
            elapsed_secs,
            recorded_secs,
            ask_to_end: self.is_streaming() && self.config.confirm_stream_stop && !self.stream_ui.flushing,
            signs,
            notice,
            figures,
            scene_names: &scene_names,
            active_scene: self.config.active_scene,
            chat_messages: &self.twitch_state.messages,
            chat_hint,
            chat_missing: !self.config.twitch.has_credentials() && !self.config.youtube.has_credentials(),
            current_alert: current_alert.as_ref(),
        };
        let ppp = ctx.pixels_per_point();
        self.overlay.tick_toast(Instant::now());
        let shape = self.overlay.shape(&view);
        if let Some(window) = self.native_window {
            crate::platform::sys::set_floating(window, true);
        }
        place_bar(self.native_window, &mut self.overlay, &shape);
        let action = overlay_ui::draw_overlay(ui, &mut self.overlay, &view, &shape, ppp);
        // Se la lleva el puntero: la ventana se mueve ya, sin esperar al próximo cuadro.
        if let (Some([dx, dy]), Some([x, y]), Some(window)) = (self.overlay.grab, crate::platform::sys::pointer(), self.native_window) {
            if let Some(area) = crate::platform::sys::monitor_area(window, Some([x, y])) {
                self.overlay.monitor = Some(area);
                self.overlay.unit = OverlayState::unit_for(area[2] - area[0], ppp);
            }
            self.overlay.move_to([x - dx, y - dy], shape.strip.size());
            self.config.bar_place = self.overlay.place;
        }
        // Lo que se abrió o se cerró recién cambia de lugar en este mismo cuadro.
        let after = self.overlay.shape(&view);
        if after != shape {
            place_bar(self.native_window, &mut self.overlay, &after);
            ctx.request_repaint();
        }
        match action {
            Some(OverlayAction::Stop) if self.stream_ui.flushing => self.discard_delay_and_stop(&ctx),
            Some(OverlayAction::Stop) if self.is_streaming() => self.stop_streaming(&ctx),
            Some(OverlayAction::Stop) => self.end_session(&ctx),
            Some(OverlayAction::TogglePause) => self.handle(&ctx, Action::TogglePause),
            Some(OverlayAction::ToggleMicMute) => self.handle(&ctx, Action::ToggleMicMute),
            Some(OverlayAction::Screenshot) => self.handle(&ctx, Action::Screenshot),
            Some(OverlayAction::SwitchScene(n)) => self.switch_scene(&ctx, n),
            Some(OverlayAction::Expand) => {
                self.overlay.try_expand();
                self.apply_overlay_mode(&ctx);
            }
            Some(OverlayAction::ConnectChat) => {
                if self.overlay.try_expand() {
                    self.open_settings_page(SettingsPage::Stream);
                }
                self.apply_overlay_mode(&ctx);
            }
            None => {}
        }
    }

    /// La ventana pasa a ser la ventanita: sin marco, encima de todo y fuera de la captura. Su lugar
    /// y su forma se los da `floating_bar`.
    fn become_bar(&mut self, ctx: &egui::Context) {
        if let Some(window) = self.native_window {
            let ok = crate::platform::sys::exclude_from_capture(window, true);
            self.capture_excluded = true;
            self.overlay.capture_hidden_ok = ok;
            crate::platform::sys::set_floating(window, true);
            self.overlay.monitor = crate::platform::sys::monitor_area(window, None);
            self.overlay.animated = crate::platform::sys::animations_enabled();
        }
        if let Some([left, _, right, _]) = self.overlay.monitor {
            self.overlay.unit = OverlayState::unit_for(right - left, ctx.pixels_per_point());
        }
        self.overlay.applied = None;
        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Resizable(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
        ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(vec2(40.0, 20.0)));
        ctx.request_repaint();
    }

    /// La ventanita vuelve a ser la pantalla grande, donde estaba y como estaba.
    fn become_big(&mut self, ctx: &egui::Context, geometry: Option<PrepareGeometry>) {
        if let Some(window) = self.native_window {
            crate::platform::sys::whole_window(window);
            crate::platform::sys::set_floating(window, false);
        }
        self.overlay.applied = None;
        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(egui::WindowLevel::Normal));
        ctx.send_viewport_cmd(egui::ViewportCommand::Resizable(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(MIN_WINDOW));
        if let Some(g) = geometry {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(g.size));
            if let Some(pos) = g.pos {
                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos));
            }
            if g.maximized {
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
            }
        }
    }

    /// Synchronizes OS window flags, decorations, always-on-top and size with `OverlayMode`.
    fn apply_overlay_mode(&mut self, ctx: &egui::Context) {
        let target = self.overlay.mode(self.is_session_active());
        let prev = self.overlay.applied_mode;
        if target == prev {
            return;
        }
        if prev != OverlayMode::Bar {
            let info = ctx.input(|i| i.viewport().clone());
            let size = info.inner_rect.map_or(vec2(1201.0, 753.0), |r| r.size());
            self.overlay.saved_prepare = Some(PrepareGeometry { pos: info.outer_rect.map(|r| r.min), size, maximized: info.maximized.unwrap_or(false) });
        }
        match (prev, target) {
            (OverlayMode::Prepare, OverlayMode::Bar) => {
                self.overlay.on_session_start();
                self.losses.clear();
                let kind = match (self.is_streaming(), self.is_recording()) {
                    (true, true) => "Transmisión + Grabación",
                    (true, false) => "Transmisión",
                    _ => "Grabación",
                };
                let adaptive_target = (self.config.adaptive_bitrate && self.is_streaming()).then_some(self.config.stream.video_bitrate_kbps);
                self.diag.start_session(kind, adaptive_target);
                self.diag.screens = crate::platform::capture::screens();
                if self.config.high_priority_recording {
                    crate::platform::sys::set_recording_priority(true);
                }
                if self.config.adaptive_bitrate && self.is_streaming() && self.adaptive.is_none() {
                    self.adaptive = Some(crate::perf::AdaptiveBitrate::new(self.config.stream.video_bitrate_kbps));
                    self.last_stream_drops = 0;
                }
                if self.settings.is_some() {
                    self.close_settings();
                }
                self.become_bar(ctx);
            }
            (OverlayMode::Bar, OverlayMode::ExpandedInSession) => {
                self.diag.log("Modo: Tirita -> Pantalla grande (en sesión)");
                self.become_big(ctx, self.overlay.saved_prepare);
            }
            (OverlayMode::ExpandedInSession, OverlayMode::Bar) => {
                self.diag.log("Modo: Pantalla grande -> Tirita");
                if self.settings.is_some() {
                    self.close_settings();
                }
                self.become_bar(ctx);
            }
            (_, OverlayMode::Prepare) => {
                self.diag.log("Sesión finalizada -> Preparar");
                self.overlay.on_session_end();
                crate::platform::sys::set_recording_priority(false);
                self.adaptive = None;
                self.last_stream_drops = 0;
                // Agrandada, la ventana ya está donde la dejaron.
                let geometry = self.overlay.saved_prepare.take();
                if prev == OverlayMode::Bar {
                    self.become_big(ctx, geometry);
                }
            }
            _ => {}
        }
        self.overlay.applied_mode = target;
    }

    // ------------------------------------------------------------------ main window

    /// La vista previa, de `size`: lo que se graba o se transmite, y donde se acomodan las fuentes.
    fn preview_area(&mut self, ui: &mut egui::Ui, size: Vec2) {
        let k = scale(ui);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let rect = crisp(rect);
        let source = {
            let session = self.active_session().or(self.preview.as_ref());
            let source = session.and_then(Session::source_size);
            #[cfg(test)]
            let source = source.or(self.texture.as_ref().map(|_| (1920, 1080)));
            source
        };
        let preview_source = source;
        let mut screenshot = false;
        response.context_menu(|ui| {
            menu_look(ui, k * 0.86);
            if ui.button(tr!("Sacar una foto", "Take a screenshot")).clicked() {
                screenshot = true;
                ui.close();
            }
            // The layer right-clicked (selected by it), as in OBS's Transform menu.
            if let Some(id) = self.scene_ui.selected.filter(|&id| self.config.scene().find(id).is_some_and(|i| !i.locked)) {
                ui.separator();
                self.arrange_menu(ui, id);
            }
        });
        if screenshot {
            self.take_screenshot(ui.ctx());
        }
        // Un poco más grande que la vista previa: la mitad de cada manija de lo que toca el borde
        // queda afuera.
        let painter = ui.painter_at(rect.expand(8.0));
        let picture = self.texture.as_ref().map(|t| t.resolution());
        let (canvas, _) = preview_canvas(rect, ui.ctx().pixels_per_point(), preview_source, picture);
        // The capture thread makes the preview from the raw frame, so ask for the width the
        // source is drawn at, not the stretched width: for a narrow source the stretched
        // width asks it to read back and downscale up to three times more pixels than are
        // drawn. (Without Stretch the two widths are the same.)
        let (_, source_pixels) = preview_canvas(rect, ui.ctx().pixels_per_point(), source, picture);
        if let Some(session) = self.active_session().or(self.preview.as_ref()) {
            session.shared.preview_width.store(source_pixels, Ordering::Relaxed);
        }
        let radius = 6.0 * k;
        painter.rect_filled(rect, radius, Color32::BLACK);
        let say = |text: &str| {
            painter.text(rect.center(), Align2::CENTER_CENTER, text, FontId::proportional(16.0 * k), colors().text_secondary);
        };
        if !self.config.preview && !self.picking_region && self.selected.is_some() {
            if response.clicked() {
                self.config.preview = true;
            }
            return say(tr!("Vista previa apagada. Clic para prenderla.", "Preview off. Click to turn it on."));
        }
        match &self.texture {
            Some(texture) => {
                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                painter.add(egui::epaint::RectShape::filled(canvas, radius, Color32::WHITE).with_texture(texture.id(), uv));
            }
            None if self.selected.is_none() => say(tr!("Acá se ve lo que va a salir", "What goes out is shown here")),
            None => {}
        }
        let Some(source) = source.filter(|_| self.texture.is_some()) else { return };
        // The canvas shows every layer, the region cut out already: the layers can be picked,
        // moved and resized on it.
        if self.picking_region {
            self.pick_region(ui, &response, &painter, canvas, source);
        } else {
            self.scene_preview(ui, &response, &painter, canvas, source);
        }
    }

    /// Drag on the preview to choose the region to record; Escape cancels.
    fn pick_region(&mut self, ui: &egui::Ui, response: &egui::Response, painter: &egui::Painter, canvas: Rect, source: (u32, u32)) {
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            (self.picking_region, self.region_drag) = (false, None);
            return;
        }
        let pointer = response.interact_pointer_pos();
        if response.drag_started()
            && let Some(p) = pointer
        {
            self.region_drag = Some((p, p));
        }
        if let (Some(drag), Some(p)) = (&mut self.region_drag, pointer) {
            drag.1 = p;
        }
        match self.region_drag {
            Some((start, end)) => {
                let selection = Rect::from_two_pos(start, end).intersect(canvas);
                outline_region(painter, canvas, selection);
                if response.drag_stopped() {
                    self.config.region = picked_region(self.config.region, selection, canvas, source);
                    (self.picking_region, self.region_drag) = (false, None);
                }
            }
            None => {
                painter.rect_filled(canvas, 0.0, Color32::from_black_alpha(90));
                let hint = tr!("Arrastrá para elegir la región que se graba. Escape cancela.", "Drag to choose the region to record. Escape cancels.");
                painter.text(canvas.center(), Align2::CENTER_CENTER, hint, FontId::proportional(15.0), Color32::WHITE);
            }
        }
    }

    /// The question about Start / Stop Streaming, if one is open: Confirm or Cancel (Escape).
    fn confirm_dialog(&mut self, ctx: &egui::Context) {
        let Some(confirm) = self.confirm else { return };
        let (question, why, ok) = match confirm {
            Confirm::StartStream => (tr!("¿Empezar a transmitir?", "Go live?"), None, tr!("Empezar", "Go live")),
            Confirm::StopStream => (tr!("¿Terminar la transmisión?", "End the stream?"), None, tr!("Terminar", "End")),
            Confirm::StreamConflict(c) => {
                let target_kbps = self.config.stream.video_bitrate_kbps;
                let why = if c.no_vod_audio {
                    tr!(
                        "La grabación empezó sin el audio aparte para el VOD de Twitch: el video se empieza de nuevo para sumarlo.",
                        "The recording started without the Twitch VOD's own audio: the video starts over to add it."
                    )
                    .to_owned()
                } else if !c.codec.streamable() {
                    tr!(
                        "Se está grabando en {}, y las transmisiones van en H.264: el video se empieza de nuevo con los ajustes de la transmisión.",
                        "It is recording in {} and streams go in H.264: the video starts over with the stream's settings.",
                        c.codec.label()
                    )
                } else if c.video_kbps > target_kbps + target_kbps / 10 {
                    tr!(
                        "Se está grabando a {} kbps, y la transmisión va a {}: el video se empieza de nuevo con los ajustes de la transmisión.",
                        "It is recording at {} kbps and the stream goes at {}: the video starts over with the stream's settings.",
                        c.video_kbps,
                        target_kbps
                    )
                } else if self.config.stream.rate_control == RateControl::Cbr && !c.cbr {
                    tr!(
                        "Se está grabando en {} y la transmisión pide CBR: el video se empieza de nuevo con los ajustes de la transmisión.",
                        "It is recording in {} and the stream requires CBR: the video starts over with the stream's settings.",
                        rate_label(c.cbr)
                    )
                } else {
                    tr!(
                        "Se está grabando con fotogramas clave cada {} s y la transmisión admite hasta 4 s: el video se empieza de nuevo con los ajustes de la transmisión.",
                        "It is recording with keyframes every {} s and the stream allows up to 4 s: the video starts over with the stream's settings.",
                        c.keyframe_secs
                    )
                };
                (tr!("La grabación sigue en otro archivo. ¿Empezar a transmitir?", "The recording goes on in another file. Go live?"), Some(why), tr!("Empezar", "Go live"))
            }
        };
        let mut decision = None;
        let k = main_ui::main_scale(ctx.content_rect().size()).max(0.8);
        let response = egui::Modal::new(egui::Id::unique("confirm_stream")).frame(dialog_frame(whole(20.0 * k) as i8)).show(ctx, |ui| {
            dress(ui, k);
            ui.set_width(320.0 * k);
            ui.add(egui::Label::new(bold(question).size(19.0 * k)).wrap());
            if let Some(why) = &why {
                ui.add_space(8.0 * k);
                ui.add(egui::Label::new(RichText::new(why).size(15.0 * k).color(colors().text_secondary)).wrap());
            }
            ui.add_space(16.0 * k);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0 * k;
                let half = vec2((ui.available_width() - 10.0 * k) / 2.0, 44.0 * k);
                if ui.add_sized(half, Button::new(tr!("Cancelar", "Cancel"))).clicked() {
                    decision = Some(false);
                }
                if toned(ui, Tone::Live, |ui| ui.add_sized(half, Button::new(bold(ok)))).clicked() {
                    decision = Some(true);
                }
            });
        });
        // Escape or a click outside cancels.
        if response.should_close() && decision.is_none() {
            decision = Some(false);
        }
        match decision {
            Some(true) => {
                self.confirm = None;
                self.confirmed(ctx, confirm);
            }
            Some(false) => self.confirm = None,
            None => {}
        }
    }

    /// Waits for the settings dialog to close: OK there would save its older copy of the config.
    fn update_dialog(&mut self, ctx: &egui::Context) {
        let Some(release) = self.update.as_ref().filter(|_| self.update_dialog && self.settings.is_none()) else { return };
        // An installed copy can update itself; a portable one, or after a failure, gets the website.
        let installer = release.installer.as_ref();
        let downloading = matches!(self.updating, Updating::Downloading(_));
        let busy = self.is_session_active();
        let mut skip = false;
        let mut start = None;
        let mut install_ready = false;
        let waiting_msi = matches!(self.updating, Updating::WaitingForIdle(_));
        let response = egui::Modal::new(egui::Id::unique("update"))
            .frame(dialog_frame(16))
            .show(ctx, |ui| {
                // Long texts (an error from Windows) wrap instead of widening the dialog.
                ui.set_max_width(MAX_DIALOG_WIDTH);
                ui.heading(tr!("Hay una versión nueva", "New version available"));
                ui.add_space(8.0);
                ui.label(tr!(
                    "Ya está Mirilla {}. Tenés la {}.",
                    "Mirilla {} is available. You have {}.",
                    release.version,
                    env!("CARGO_PKG_VERSION")
                ));
                match &self.updating {
                    Updating::Failed(e) => {
                        ui.add_space(6.0);
                        ui.label(RichText::new(e).color(colors().red));
                    }
                    Updating::WaitingForIdle(_) if busy => {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(tr!("Terminá la grabación y la repetición primero.", "Stop the recording and the replay buffer first.")).color(colors().red),
                        );
                    }
                    Updating::WaitingForIdle(_) => {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(tr!("La actualización ya se descargó y está lista para instalar.", "The update is downloaded and ready to install."))
                                .color(colors().text_secondary),
                        );
                    }
                    _ if installer.is_some() => {
                        ui.add_space(6.0);
                        ui.label(RichText::new(tr!("Mirilla se cierra, se actualiza y se vuelve a abrir.", "Mirilla closes, updates and opens again.")).color(colors().text_secondary));
                    }
                    _ => {}
                }
                ui.add_space(14.0);
                // The buttons, the widest row, set the dialog's width (it differs by language).
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(!downloading, |ui| {
                        if ui.add(Button::new(tr!("No avisar más", "Don't remind me")).min_size(vec2(0.0, 26.0))).clicked() {
                            skip = true;
                            ui.close();
                        }
                        if ui.add(Button::new(tr!("Cerrar", "Close")).min_size(vec2(90.0, 26.0))).clicked() {
                            ui.close();
                        }
                    });
                    match installer.filter(|_| !matches!(self.updating, Updating::Failed(_))) {
                        Some(installer) => {
                            let text = if downloading { tr!("Descargando…", "Downloading…") } else { tr!("Actualizar ahora", "Update now") };
                            let button = Button::new(text).min_size(vec2(90.0, 26.0));
                            let mut response = toned(ui, Tone::Primary, |ui| ui.add_enabled(!downloading && !busy, button));
                            if busy {
                                response = response.on_disabled_hover_text(tr!(
                                    "Terminá la grabación y la repetición primero.",
                                    "Stop the recording and the replay buffer first."
                                ));
                            }
                            if response.clicked() {
                                if waiting_msi {
                                    install_ready = true;
                                } else {
                                    start = Some(installer.clone());
                                }
                            }
                            // For whoever prefers to download it themselves.
                            let web = ui.add_enabled(!downloading, Button::new(tr!("Web", "Web")).min_size(vec2(0.0, 26.0)));
                            if web.on_hover_text(update::download_page()).clicked() {
                                open_url(update::download_page());
                                ui.close();
                            }
                        }
                        None => {
                            if toned_button(ui, Tone::Primary, tr!("Descargar", "Download"), vec2(90.0, 26.0)).on_hover_text(update::download_page()).clicked() {
                                open_url(update::download_page());
                                ui.close();
                            }
                        }
                    }
                });
            });
        if skip {
            self.config.skipped_version = Some(release.version.clone());
            let _ = self.config.save();
        }
        if install_ready
            && !self.is_session_active()
            && let Updating::WaitingForIdle(msi) = std::mem::replace(&mut self.updating, Updating::No)
        {
            #[cfg(windows)]
            update::install_on_exit(msi);
            #[cfg(not(windows))]
            let _ = msi;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        #[cfg(windows)]
        if let Some(installer) = start {
            let (tx, rx) = mpsc::channel();
            let ctx = ctx.clone();
            thread::spawn(move || {
                let _ = tx.send(update::download(&installer));
                ctx.request_repaint();
            });
            self.updating = Updating::Downloading(rx);
        }
        // While downloading, Escape or a click outside does not close it: it closes Mirilla.
        if response.should_close() && !downloading {
            self.update_dialog = false;
        }
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll(ctx);
        self.poll_twitch();
        self.send_title(ctx);
        self.poll_youtube();
        self.start_youtube_title(ctx);
        self.poll_control(ctx);
        self.audio_upkeep();
        self.save_changed_settings();
        // A session that ended puts the window back into captures; one that started takes it out.
        self.apply_capture_visibility();
        let hidden = preview_hidden(ctx.input(|i| i.viewport().visible()), self.last_drawn.elapsed());
        // A disabled preview makes no pictures either, except while a region is being picked on it.
        let no_preview = hidden || (!self.config.preview && !self.picking_region);
        if let Some(session) = self.active_session().or(self.preview.as_ref()) {
            let bar_mode = self.overlay.applied_mode == OverlayMode::Bar;
            session.shared.preview_hidden.store(no_preview || bar_mode, Ordering::Release);
        }
        if let Some(camera) = &self.camera {
            camera.shared.hidden.store(no_preview, Ordering::Relaxed);
        }
        // Shown again without a picture, as when the source was changed with the preview off: a
        // still source sends no new frame, so its capture starts again, which sends one.
        if self.preview_was_off && !no_preview && self.texture.is_none() {
            self.restart_preview(ctx);
        }
        self.preview_was_off = no_preview;
        // The meters fall only while drawn: hidden, they would keep the window waking 15 times a
        // second. They start again from silence when it shows.
        if hidden {
            self.meters.clear();
        }
        let interval = if self.overlay.applied_mode == OverlayMode::Bar {
            Duration::from_secs(1)
        } else {
            repaint_interval(self.active_session().is_some(), &self.meters.iter().map(|m| m.level).collect::<Vec<_>>())
        };
        ctx.request_repaint_after(interval);
        // The gate's light and the compressor's reduction move with the sound.
        if self.audio_window.is_some() && !hidden {
            ctx.request_repaint_after(Duration::from_millis(66));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.last_drawn = Instant::now();
        let ctx = ui.ctx().clone();
        self.apply_overlay_mode(&ctx);
        if self.streaming_to_twitch() {
            // Not while a request about the channel runs: both would spend the same refresh token.
            if self.twitch_worker.is_none() && self.twitch_channel.is_none() && self.config.twitch.has_credentials() {
                self.twitch_worker = Some(crate::twitch::TwitchWorker::start_eventsub(self.config.twitch.clone(), ctx.clone()));
            }
        } else if self.twitch_worker.is_some() {
            self.twitch_worker = None;
            self.twitch_state.connected = false;
        }
        if self.streaming_to_youtube() {
            if self.youtube_worker.is_none() && self.config.youtube.has_credentials() {
                self.youtube_worker = Some(crate::youtube::YouTubeWorker::start_chat(self.config.youtube.clone(), Some(ctx.clone())));
            }
        } else if self.youtube_worker.is_some() {
            self.youtube_worker = None;
            self.youtube_state.connected = false;
        }
        self.tick_adaptive_bitrate();
        self.tick_diag();
        if self.overlay.mode(self.is_session_active()) == OverlayMode::Bar {
            self.leave_title(&ctx);
            self.floating_bar(ui);
            return;
        }
        // Al volver de la ventanita, la ventana tarda un cuadro en agrandarse: ahí no hay lugar.
        let room = ui.max_rect().size();
        if room.x < MIN_WINDOW.x / 2.0 || room.y < MIN_WINDOW.y / 2.0 {
            ctx.request_repaint();
            return;
        }
        if !self.is_session_active() && self.last_fullscreen_check.elapsed() >= Duration::from_secs(2) {
            self.last_fullscreen_check = Instant::now();
            self.overlay.fullscreen_warning = crate::platform::sys::exclusive_fullscreen_running(self.native_window);
        }
        self.update_texture(&ctx);
        self.main_screen(ui);
        self.properties_window(&ctx);
        self.channel_window(&ctx);
        self.stats_window(&ctx);
        self.category_window(&ctx);
        self.diag_window(&ctx, frame);
        self.settings_dialog(&ctx, frame);
        self.confirm_dialog(&ctx);
        self.update_dialog(&ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        #[cfg(windows)]
        crate::platform::sys::stop_show_requests();
        if self.window_place.is_some() {
            self.config.window = self.window_place;
        }
        // Lo que se cambió en los Ajustes vale al cerrarlos, también así.
        if self.settings.is_some() {
            self.close_settings();
        }
        // Saved first, in case finishing the recording hangs.
        let _ = self.config.save();
        if let Some(path) = finish_on_exit(std::mem::replace(&mut self.rec, RecState::Idle)) {
            self.recording_finished(&path);
            let _ = self.config.save();
        }
        for job in self.jobs.drain(..) {
            let _ = job.join();
        }
    }
}

fn saved(text: String, file: PathBuf) -> Status {
    Status::new(text, Some(file), false)
}

fn failed(text: String) -> Status {
    Status::new(text, None, true)
}

/// Never leaves the MP4 half-written when the app closes mid-recording or mid-save. Returns the
/// recording if it was finished whole.
fn finish_on_exit(rec: RecState) -> Option<PathBuf> {
    match rec {
        RecState::Active { session, mixer, stream, extras, .. } => {
            session.shared.outputs.lock().unwrap().clear_streams();
            // Each client says goodbye to its server in a thread of its own, so a network down
            // does not hold the file up for 10 s a client.
            let (done, finished) = mpsc::channel();
            for client in stream.into_iter().chain(extras.into_iter().filter_map(|t| t.client)) {
                let done = done.clone();
                thread::spawn(move || {
                    client.stop();
                    let _ = done.send(());
                });
            }
            drop(done);
            drop(mixer);
            let (encoder, _) = session.stop();
            let file = encoder?.finish()?.finish().ok();
            // They get 5 s in all to be done, the file being finished already.
            let until = Instant::now() + Duration::from_secs(5);
            while finished.recv_timeout(until.saturating_duration_since(Instant::now())).is_ok() {}
            file
        }
        RecState::Saving(rx) => rx.recv_timeout(Duration::from_secs(10)).ok()?.ok(),
        RecState::Idle => None,
    }
}

impl CpuMeter {
    fn update(&mut self) {
        let now = Instant::now();
        if self.last.is_some_and(|(at, _)| now.duration_since(at) < Duration::from_secs(1)) {
            return;
        }
        let Some(cpu) = crate::platform::sys::process_cpu_time() else { return };
        if let Some((at, before)) = self.last {
            let cores = thread::available_parallelism().map_or(1, |n| n.get()) as f64;
            let wall = now.duration_since(at).as_secs_f64() * 1e7; // 100 ns units
            self.percent = (cpu.saturating_sub(before)) as f64 / wall / cores * 100.0;
        }
        self.last = Some((now, cpu));
    }
}

/// Whether the window is not shown, so the capture need not make preview pictures. Windows says
/// when the window is minimized (`visible`); Wayland never does, but there the compositor stops
/// asking for frames, so the window is not drawn. A shown window draws at least once a second
/// (`repaint_interval`).
fn preview_hidden(visible: Option<bool>, since_drawn: Duration) -> bool {
    visible == Some(false) || since_drawn > Duration::from_secs(3)
}

/// Le pide a Windows el lugar y la forma de la ventanita, si cambiaron o si algo la movió (sacarle
/// el marco, o pasar a una pantalla con otra escala, la agranda sola).
fn place_bar(window: Option<isize>, overlay: &mut OverlayState, shape: &Shape) {
    let there = window.is_none_or(|w| crate::platform::sys::window_rect(w) == Some(shape.window));
    if there && overlay.applied.as_ref() == Some(shape) {
        return;
    }
    overlay.applied = Some(*shape);
    if let Some(window) = window {
        let parts: Vec<[i32; 4]> = shape.parts().map(|r| [r.min.x, r.min.y, r.max.x, r.max.y].map(|v| v as i32)).collect();
        crate::platform::sys::place_overlay(window, shape.window, &parts, shape.radius as i32);
    }
}

/// How soon to draw again. Meters move at 15 fps while there is sound; the recording timer
/// counts whole seconds, so a quarter of a second keeps it on time; a silent, idle window only
/// needs the CPU figure, once a second (an input that starts to make sound wakes it at once, and
/// the preview and camera wake it for new pictures).
fn repaint_interval(active: bool, meters: &[f32]) -> Duration {
    if meters.iter().any(|m| *m > METER_FLOOR) {
        Duration::from_millis(66)
    } else if active {
        Duration::from_millis(250)
    } else {
        Duration::from_secs(1)
    }
}

/// A file in `dir` named after the current time (after `prefix`): never one that exists or was
/// named before this run, since two saves can come in the same second and files are written
/// in the background.
fn new_output(dir: &Path, prefix: Option<&str>, ext: &str, named: &mut HashSet<PathBuf>) -> PathBuf {
    let time = time_stamp(crate::platform::sys::local_time());
    let stem = prefix.map_or_else(|| time.clone(), |p| format!("{p} {time}"));
    unused_name(dir, &stem, ext, named)
}

/// A local time (year, month, day, hour, minute, second) as file names show it:
/// `2026-10-18 17-43-13`.
fn time_stamp([year, month, day, hour, minute, second]: [u32; 6]) -> String {
    format!("{year:04}-{month:02}-{day:02} {hour:02}-{minute:02}-{second:02}")
}

/// `dir/stem.ext`, or `dir/stem (2).ext` and so on if that is taken.
fn unused_name(dir: &Path, stem: &str, ext: &str, named: &mut HashSet<PathBuf>) -> PathBuf {
    let path = (1..)
        .map(|n| dir.join(if n == 1 { format!("{stem}.{ext}") } else { format!("{stem} ({n}).{ext}") }))
        .find(|p| !named.contains(p) && !p.exists())
        .expect("an unused name");
    named.insert(path.clone());
    path
}

/// A typed recording path that is empty or relative would put recordings wherever Mirilla was
/// started from: the previous folder is kept instead.
fn typed_output_dir(typed: PathBuf, previous: &Path) -> PathBuf {
    if typed.is_absolute() { typed } else { previous.to_owned() }
}

/// The volume sliders' handle, a little smaller than egui's (9.6 at this height).
/// Slider position (0..MAX_VOLUME) to linear gain; squared for a more natural loudness curve.
fn channel_gain(volume: f32, muted: bool) -> f32 {
    if muted { 0.0 } else { volume * volume }
}

/// The saved source: the one with the saved name, or else the only window of the same
/// application, as a window's title changes (Discord's shows the channel). With several, which
/// one was meant is not known. Store apps (ApplicationFrameHost.exe) and folders (explorer.exe)
/// share their executable with unrelated windows, so they need the same name.
fn saved_source<'a>(sources: &'a [Source], label: &str) -> Option<&'a Source> {
    sources.iter().find(|s| s.label == label).or_else(|| {
        let app = window_app(label).filter(|app| !["ApplicationFrameHost.exe", "explorer.exe"].iter().any(|h| app.eq_ignore_ascii_case(h)))?;
        let mut same = sources
            .iter()
            .filter(|s| matches!(s.id, SourceId::Window(_)) && window_app(&s.label).is_some_and(|a| a.eq_ignore_ascii_case(app)));
        let only = same.next()?;
        same.next().is_none().then_some(only)
    })
}

/// The executable at the end of a window's name ("title — app.exe"); the title may contain " — ".
fn window_app(label: &str) -> Option<&str> {
    label.rsplit_once(" — ").map(|(_, app)| app).filter(|app| !app.is_empty())
}

/// A process that has the windows of many programs: its name does not say which one.
fn shared_host(app: &str) -> bool {
    ["ApplicationFrameHost.exe", "explorer.exe"].iter().any(|host| app.eq_ignore_ascii_case(host))
}

/// The process `inputs` captures for the application `key`.
fn captured_process(inputs: &[(String, Input)], key: &str) -> Option<u32> {
    inputs.iter().find(|(e, _)| e.eq_ignore_ascii_case(key)).and_then(|(_, i)| match i.kind {
        InputKind::Application(pid) => Some(pid),
        _ => None,
    })
}

/// `id` if it is one of `devices`.
fn connected<'a>(id: &'a Option<String>, devices: &[Device]) -> Option<&'a str> {
    id.as_deref().filter(|id| devices.iter().any(|d| d.id == *id))
}

/// The region a drag over the preview picked; one too short for a region (a mis-click) leaves
/// `previous` as it was.
fn picked_region(previous: Option<Region>, selection: Rect, canvas: Rect, source: (u32, u32)) -> Option<Region> {
    region_from_rect(selection, canvas, source).or(previous)
}

/// The source region under `selection` on the preview `canvas`.
fn region_from_rect(selection: Rect, canvas: Rect, source: (u32, u32)) -> Option<Region> {
    let scale = vec2(source.0 as f32 / canvas.width(), source.1 as f32 / canvas.height());
    let min = (selection.min - canvas.min) * scale;
    let size = selection.size() * scale;
    let px = |v: f32| v.round().max(0.0) as u32;
    Region { x: px(min.x), y: px(min.y), width: px(size.x), height: px(size.y) }.fit(source)
}

/// Dims the preview outside `inner` and outlines it.
fn outline_region(painter: &egui::Painter, canvas: Rect, inner: Rect) {
    let shade = Color32::from_black_alpha(140);
    for part in [
        Rect::from_min_max(canvas.min, pos2(canvas.max.x, inner.min.y)),
        Rect::from_min_max(pos2(canvas.min.x, inner.max.y), canvas.max),
        Rect::from_min_max(pos2(canvas.min.x, inner.min.y), pos2(inner.min.x, inner.max.y)),
        Rect::from_min_max(pos2(inner.max.x, inner.min.y), pos2(canvas.max.x, inner.max.y)),
    ] {
        if part.is_positive() {
            painter.rect_filled(part, 0.0, shade);
        }
    }
    painter.rect_stroke(inner, 0.0, Stroke::new(1.5, colors().accent), egui::StrokeKind::Inside);
}

/// How often an idle preview captures: a little more often than it shows pictures (up to
/// 60), so a capture out of step with the preview never leaves it a picture short.
fn preview_capture_fps(preview_fps: u32) -> u32 {
    (preview_fps + preview_fps / 2).clamp(preview_fps.max(1), 60.max(preview_fps))
}

/// Where the preview picture goes in `rect`, with `ppp` pixels per point, and how many pixels
/// wide to ask for it. Its shape is the source's (`source`; before it is known, the `picture`'s,
/// else 16:9), never the picture's: that one's height is rounded down, so the width asked from its
/// shape changed the next picture's, which changed the width again, and the preview went back
/// and forth between two sizes, never drawn pixel for pixel. A picture as wide as asked is drawn
/// pixel for pixel, on whole pixels; another (the window was just resized, or the source is
/// smaller than the preview) is scaled to fit.
fn preview_canvas(rect: Rect, ppp: f32, source: Option<(u32, u32)>, picture: Option<[usize; 2]>) -> (Rect, usize) {
    let aspect = match (source, picture) {
        (Some((w, h)), _) if w > 0 && h > 0 => w as f32 / h as f32,
        (_, Some([w, h])) if w > 0 && h > 0 => w as f32 / h as f32,
        _ => 16.0 / 9.0,
    };
    let fitted = if rect.width() / rect.height() > aspect {
        vec2(rect.height() * aspect, rect.height())
    } else {
        vec2(rect.width(), rect.width() / aspect)
    };
    // Rounded down, so that it is never wider than drawn.
    let pixels = (fitted.x * ppp + 0.001).floor().max(1.0) as usize;
    match picture {
        Some([w, h]) if w == pixels && h as f32 <= fitted.y * ppp + 1.0 => {
            let size = vec2(w as f32, h as f32);
            let min = (rect.center() * ppp - size / 2.0).round() / ppp;
            (Rect::from_min_size(min, size / ppp), pixels)
        }
        _ => (Rect::from_center_size(rect.center(), fitted), pixels),
    }
}

/// What Start / Stop Streaming asks first, as set in Settings › General.
fn stream_confirmation(streaming: bool, config: &Config) -> Option<Confirm> {
    if streaming {
        config.confirm_stream_stop.then_some(Confirm::StopStream)
    } else {
        config.confirm_stream_start.then_some(Confirm::StartStream)
    }
}

/// Why a stream must not join a session running with `profile` at `output` size, if it must not:
/// a bitrate well above the stream's, VBR where the stream asks for CBR, or keyframes further
/// apart than ingest servers take (4 s). A session made with the stream settings always fits.
fn stream_conflict(profile: &EncodingProfile, output: (u32, u32), stream: &StreamConfig) -> Option<StreamConflict> {
    // HEVC or AV1 (a recording's codec) never reaches an RTMP server, which takes H.264 only.
    let wrong_codec = !profile.codec.streamable();
    if profile.stream_settings && !wrong_codec {
        return None;
    }
    let video_kbps = profile.video_bitrate(output) / 1000;
    let too_high = video_kbps > stream.video_bitrate_kbps + stream.video_bitrate_kbps / 10;
    let not_cbr = stream.rate_control == RateControl::Cbr && !profile.cbr;
    let keyframes_too_far = profile.keyframe_secs > 4;
    (wrong_codec || too_high || not_cbr || keyframes_too_far).then(|| StreamConflict::of(profile, output))
}

fn rate_label(cbr: bool) -> &'static str {
    if cbr { "CBR" } else { "VBR" }
}

/// Frames a second from `frames` encoded in `elapsed`.
fn output_fps(frames: u64, elapsed: Duration) -> f64 {
    frames as f64 / elapsed.as_secs_f64().max(1e-3)
}

const GIB: u64 = 1024 * 1024 * 1024;

/// A size as the status bar shows it: "42.3 GB", "1.2 TB", "512 MB" (binary units, as Windows does).
fn format_bytes(bytes: u64) -> String {
    let b = bytes as f64;
    if bytes >= 1024 * GIB {
        format!("{:.1} TB", b / (1024.0 * GIB as f64))
    } else if bytes >= GIB {
        format!("{:.1} GB", b / GIB as f64)
    } else {
        format!("{:.0} MB", b / (1024.0 * 1024.0))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DiskLevel {
    Ok,
    /// Under 5 GB: shown in yellow.
    Low,
    /// Under 1 GB: shown in red.
    Critical,
}

fn disk_level(free: u64) -> DiskLevel {
    if free < GIB {
        DiskLevel::Critical
    } else if free < 5 * GIB {
        DiskLevel::Low
    } else {
        DiskLevel::Ok
    }
}

fn input_failed(input: &Option<Input>) -> bool {
    input.as_ref().is_some_and(|i| i.shared.error().is_some())
}

/// Whether the global hotkeys should be registered (see `App::sync_hotkeys`).
fn hotkeys_wanted(settings_open: bool, session_active: bool) -> bool {
    !settings_open || session_active
}

/// Whether the application's audio has to be captured again: the process captured is not the
/// one running now (the application started, restarted or exited since), or its capture failed.
fn app_audio_stale(captured: Option<u32>, running: Option<u32>, failed: bool) -> bool {
    captured != running || failed
}

/// Why a recording session is stopped.
enum StopReason {
    /// The user stopped it.
    User,
    /// The capture ended by itself: the source went away, or it failed.
    Ended,
    /// The encoder failed.
    EncoderFailed(String),
}

/// What the status line says when a session stops, given the error the capture ended with
/// (if any) and whether a recording is being saved; `None` keeps the usual messages.
fn stop_message(why: &StopReason, capture_error: Option<&str>, recording: bool) -> Option<String> {
    match (why, capture_error) {
        // A recording being saved says what went wrong once it is saved.
        (StopReason::User, _) | (StopReason::EncoderFailed(_), _) if recording => None,
        (StopReason::User, _) => None,
        (StopReason::EncoderFailed(e), _) => Some(tr!("Búfer de repetición detenido: {}", "Replay buffer stopped: {}", e)),
        // E.g. the encoder could not be made for the first frame.
        (StopReason::Ended, Some(e)) if recording => Some(tr!("La captura se detuvo: {}; guardando…", "Capture stopped: {}; saving…", e)),
        (StopReason::Ended, Some(e)) => {
            Some(tr!("La captura se detuvo: {}; búfer de repetición detenido.", "Capture stopped: {}; replay buffer stopped.", e))
        }
        (StopReason::Ended, None) if recording => {
            Some(tr!("La fuente dejó de estar disponible; guardando…", "The source is no longer available; saving…").into())
        }
        (StopReason::Ended, None) => Some(
            tr!("La fuente dejó de estar disponible; búfer de repetición detenido.", "The source is no longer available; replay buffer stopped.")
                .into(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;

    use super::*;

    /// The interface language is global; tests that depend on it take this lock.
    use crate::i18n::TEST_LOCK as LANGUAGE;

    /// Con la letra y las medidas que ve quien usa el programa.
    fn themed() -> egui::Context {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        ctx
    }

    pub(super) fn test_app() -> App {
        App {
            config: Config::default(),
            sources: Vec::new(),
            selected: None,
            system_devices: Vec::new(),
            mic_devices: Vec::new(),
            devices_rx: None,
            preview: None,
            rec: RecState::Idle,
            system: None,
            mic: None,
            app_inputs: Vec::new(),
            monitor: None,
            default_output: None,
            audio_window: None,
            audio_selected: None,
            audio_apps: Vec::new(),
            cameras: Vec::new(),
            camera: None,
            saved_settings: String::new(),
            settings_checked: Instant::now(),
            settings_error: None,
            camera_ended_shown: false,
            meters: Vec::new(),
            meter_last: Instant::now(),
            ctx: egui::Context::default(),
            last_drawn: Instant::now(),
            texture: None,
            texture_seq: None,
            window_gone: None,
            app_audio_checked: Instant::now(),
            source_waited: Instant::now(),
            picking_region: false,
            preview_was_off: false,
            region_drag: None,
            status: None,
            settings: None,
            settings_page: SettingsPage::General,
            pc_test: main_ui::PcTest::default(),
            bar_status: None,
            saving_stop_error: None,
            losses: VecDeque::new(),
            cpu: CpuMeter { last: None, percent: 0.0 },
            actions: Arc::new(Mutex::new(Vec::new())),
            hotkeys: None,
            hotkeys_bound: false,
            bound_actions: Arc::default(),
            push_to_talk: false,
            talking: [false; 2],
            talk_bindings: Vec::new(),
            native_window: None,
            capture_excluded: false,
            overlay: OverlayState::new([1.0, 0.0]),
            last_fullscreen_check: Instant::now() - Duration::from_secs(10),
            hotkey_warning: None,
            twitch_state: Default::default(),
            twitch_worker: None,
            twitch_sign_in: None,
            twitch_channel: None,
            title: Default::default(),
            youtube_state: crate::youtube::YouTubeState::default(),
            youtube_worker: None,
            youtube_sign_in: None,
            youtube_title: Default::default(),
            control: None,
            adaptive: None,
            last_stream_drops: 0,
            diag: crate::diag::DiagLog::new(),
            diag_open: false,
            window_place: None,
            tray: None,
            tray_commands: Arc::new(Mutex::new(Vec::new())),
            hidden: false,
            update: None,
            update_check: None,
            update_dialog: false,
            updating: Updating::No,
            jobs: Vec::new(),
            named: HashSet::new(),
            confirm: None,
            restart_outputs: None,
            telemetry: Telemetry::default(),
            scene_ui: SceneUi::default(),
            stream_ui: StreamUi::default(),
        }
    }

    #[test]
    fn a_selection_on_the_preview_maps_to_source_pixels() {
        // A 200×100 preview of a 1920×960 source.
        let canvas = Rect::from_min_size(pos2(100.0, 50.0), vec2(200.0, 100.0));
        let selection = Rect::from_min_max(pos2(150.0, 75.0), pos2(250.0, 125.0));
        let region = region_from_rect(selection, canvas, (1920, 960)).unwrap();
        assert_eq!(region, Region { x: 480, y: 240, width: 960, height: 480 });
        // A click without a drag selects nothing.
        let click = Rect::from_min_max(pos2(150.0, 75.0), pos2(150.5, 75.5));
        assert_eq!(region_from_rect(click, canvas, (1920, 960)), None);
    }

    #[test]
    fn a_drag_too_short_for_a_region_keeps_the_one_there_was() {
        let canvas = Rect::from_min_size(pos2(100.0, 50.0), vec2(200.0, 100.0));
        let previous = Some(Region { x: 0, y: 0, width: 800, height: 600 });
        // A mis-click while choosing another region lost it, and nothing said so.
        let click = Rect::from_min_max(pos2(150.0, 75.0), pos2(150.5, 75.5));
        assert_eq!(picked_region(previous, click, canvas, (1920, 960)), previous);
        let drag = Rect::from_min_max(pos2(150.0, 75.0), pos2(250.0, 125.0));
        assert_eq!(picked_region(previous, drag, canvas, (1920, 960)), Some(Region { x: 480, y: 240, width: 960, height: 480 }));
    }

    #[test]
    fn exit_waits_for_the_screenshot_being_written() {
        let dir = std::env::temp_dir().join(format!("mirilla-shot-{}", std::process::id()));
        let mut app = test_app();
        app.config.output_dir = dir.clone();
        app.save_screenshot(&egui::Context::default(), 2, 2, vec![255; 2 * 2 * 4]);
        // Exiting right after taking a screenshot left a PNG cut short: the thread writing it
        // was not one exit waits for.
        assert_eq!(app.jobs.len(), 1, "not a job exit waits for");
        let status = app.jobs.pop().unwrap().join().unwrap();
        let png = std::fs::read_dir(&dir).unwrap().next().expect("a screenshot").unwrap().path();
        let decoded = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&png).unwrap())).read_info();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(!status.error, "{}", status.text);
        assert_eq!(status.file.as_deref(), Some(png.as_path()));
        assert_eq!(decoded.unwrap().info().width, 2);
    }

    #[test]
    fn exit_waits_for_the_recording_being_saved() {
        let (tx, rx) = mpsc::channel();
        let saved = Arc::new(AtomicBool::new(false));
        let saver = thread::spawn({
            let saved = saved.clone();
            move || {
                thread::sleep(Duration::from_millis(100));
                saved.store(true, Ordering::SeqCst);
                let _ = tx.send(Ok(PathBuf::from("rec.mp4")));
            }
        });
        assert_eq!(finish_on_exit(RecState::Saving(rx)), Some(PathBuf::from("rec.mp4")));
        assert!(saved.load(Ordering::SeqCst), "exited before the recording was finalized");
        saver.join().unwrap();
    }

    #[test]
    fn a_volume_or_mute_change_is_saved_without_waiting_for_exit() {
        let _settings = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        let mut app = test_app();
        app.saved_settings = serde_json::to_string(&app.config).unwrap();
        // Signing out or shutting down Windows ends Mirilla without its exit, which saved them.
        app.config.mic_muted = true;
        app.config.system_volume = 0.25;
        app.settings_checked -= Duration::from_secs(2);
        app.save_changed_settings();
        let saved = Config::load();
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join(format!("mirilla-test-{}", std::process::id())));
        assert!(saved.mic_muted && saved.system_volume == 0.25, "not saved");
    }

    #[test]
    fn a_failed_background_save_is_retried_without_another_edit() {
        let _settings = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("mirilla-test-{}", std::process::id()));
        let path = dir.join("settings.json");
        let mut app = test_app();
        app.config.save().unwrap();
        app.saved_settings = serde_json::to_string(&app.config).unwrap();
        app.config.system_volume = 0.25;
        // The settings disk is temporarily unwritable. Its old contents must remain.
        let blocked = path.with_extension(format!("{}.new", std::process::id()));
        std::fs::create_dir(&blocked).unwrap();
        app.settings_checked -= Duration::from_secs(2);
        app.save_changed_settings();
        let during_failure = Config::load().system_volume;
        std::fs::remove_dir(&blocked).unwrap();
        // No further slider movement: the once-a-second save must still try again.
        app.settings_checked -= Duration::from_secs(2);
        app.save_changed_settings();
        let after_retry = Config::load().system_volume;
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(during_failure, 1.0);
        assert_eq!(after_retry, 0.25, "the failed write was marked saved and never retried");
    }

    #[test]
    fn applying_settings_reports_a_failed_write_and_the_new_choice_can_be_saved_later() {
        let _settings = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("mirilla-test-{}", std::process::id()));
        let path = dir.join("settings.json");
        let mut app = test_app();
        app.config.save().unwrap();
        let before = app.config.replay_seconds;
        app.saved_settings = serde_json::to_string(&app.config).unwrap();
        let blocked = path.with_extension(format!("{}.new", std::process::id()));
        std::fs::create_dir(&blocked).unwrap();

        let mut draft = app.config.clone();
        draft.replay_seconds = before + 5;
        app.apply_settings(draft);
        let reported = app.status.as_ref().is_some_and(|status| status.error);
        let during_failure = Config::load().replay_seconds;
        std::fs::remove_dir(&blocked).unwrap();

        app.settings_checked -= Duration::from_secs(2);
        app.save_changed_settings();
        let saved_later = Config::load().replay_seconds;
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(during_failure, before, "the previous file should still be readable");
        assert_eq!(saved_later, before + 5, "the draft should still be retried after a failure");
        assert!(reported, "applying settings did not report the write failure");
        assert!(app.status.is_none(), "the error stayed after the retry saved the settings");
    }

    #[test]
    fn ok_in_settings_keeps_a_microphone_mute_changed_since_it_opened() {
        let _settings = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        let mut app = test_app();
        // The dialog holds a copy while recording hotkeys remain active.
        let mut draft = app.config.clone();
        draft.notifications = true;
        app.handle(&egui::Context::default(), Action::ToggleMicMute);
        assert!(app.config.mic_muted);
        app.apply_settings(draft);
        assert!(app.config.mic_muted, "OK restored the old mute state");
        assert!(app.config.notifications, "the edited setting was not applied");
    }

    #[test]
    fn ok_in_settings_applies_the_preview_rate() {
        let _settings = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        let mut app = test_app();
        assert_eq!(app.config.preview_fps, 30, "the default");
        // Restarting the preview forgets the picture shown.
        app.texture_seq = Some(1);
        app.apply_settings(app.config.clone());
        assert_eq!(app.texture_seq, Some(1), "restarted with the rate unchanged");
        let mut draft = app.config.clone();
        draft.preview_fps = 60;
        app.apply_settings(draft);
        assert_eq!((app.config.preview_fps, app.texture_seq), (60, None));
    }

    #[test]
    fn a_hotkey_that_starts_or_stops_something_says_so() {
        let _language = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        i18n::set(Language::English);
        // (recording, replay buffer) before and after the hotkey.
        assert_eq!(hotkey_notice((false, false), (true, false)), Some(("Recording started", true)));
        assert_eq!(hotkey_notice((true, true), (false, true)), Some(("Recording stopped", false)));
        assert_eq!(hotkey_notice((true, false), (true, true)), Some(("Replay buffer started", true)));
        assert_eq!(hotkey_notice((false, true), (false, false)), Some(("Replay buffer stopped", false)));
        // Nothing changed (a pause, a screenshot, a start that failed): nothing to say.
        assert_eq!(hotkey_notice((true, false), (true, false)), None);
        assert_eq!(hotkey_notice((false, false), (false, false)), None);
        i18n::set(Language::Spanish);
    }

    #[test]
    fn push_to_talk_acts_on_press_and_release_the_others_on_press() {
        assert!(matches!(hotkey_action(Action::Talk(0, false), true), Some(Action::Talk(0, true))));
        assert!(matches!(hotkey_action(Action::Talk(1, true), false), Some(Action::Talk(1, false))));
        assert!(matches!(hotkey_action(Action::ToggleRecording, true), Some(Action::ToggleRecording)));
        // Letting go of Start / Stop must not stop the recording it just started.
        assert!(hotkey_action(Action::ToggleRecording, false).is_none());
        assert!(hotkey_action(Action::ToggleMicMute, false).is_none());
    }

    #[test]
    fn push_to_talk_lets_the_mic_through_only_while_held() {
        let ctx = themed();
        let mut app = test_app();
        app.config.mic_volume = 0.5;
        app.mic = Some(Input::idle(InputKind::Microphone));
        // What the mixer takes from the running input, and what a restarted input starts with.
        let mic_gain = |app: &App| {
            let live = app.mic.as_ref().unwrap().shared.gain();
            assert_eq!(live, app.channel(InputKind::Microphone).2);
            live
        };
        app.apply_mic_gain();
        assert_eq!(mic_gain(&app), 0.25, "without push-to-talk the mic is heard");
        app.set_push_to_talk(true);
        assert_eq!(mic_gain(&app), 0.0, "push-to-talk set and not held");
        app.handle(&ctx, Action::Talk(0, true));
        assert_eq!(mic_gain(&app), 0.25, "held");
        app.handle(&ctx, Action::Talk(0, false));
        assert_eq!(mic_gain(&app), 0.0, "let go");
        // Both combinations held: let go of one, the other still lets the mic through.
        app.handle(&ctx, Action::Talk(0, true));
        app.handle(&ctx, Action::Talk(1, true));
        app.handle(&ctx, Action::Talk(0, false));
        assert_eq!(mic_gain(&app), 0.25, "the second still held");
        app.handle(&ctx, Action::Talk(1, false));
        assert_eq!(mic_gain(&app), 0.0, "both let go");
        // Muted stays muted while held.
        app.config.mic_muted = true;
        app.handle(&ctx, Action::Talk(0, true));
        assert_eq!(mic_gain(&app), 0.0, "muted and held");
        app.config.mic_muted = false;
        // Hotkeys let go (Settings open) while held: the release never comes, so it is not
        // waited for, and push-to-talk starts again with the hotkey up.
        app.unbind_hotkeys();
        assert_eq!(mic_gain(&app), 0.25, "push-to-talk off while its hotkey is not registered");
        app.set_push_to_talk(true);
        assert_eq!(mic_gain(&app), 0.0, "on again, not held");
    }

    #[test]
    fn push_to_talk_that_cannot_be_registered_does_not_silence_the_mic() {
        let registered = |first: Option<&str>, second: Option<&str>, failed: &[&str]| {
            let second = crate::config::SecondHotkeys { push_to_talk: second.map(Into::into), ..Default::default() };
            let hotkeys = Hotkeys { push_to_talk: first.map(Into::into), second, ..Default::default() };
            let (bindings, actions) = hotkey_bindings(&hotkeys);
            let failed: Vec<String> = failed.iter().map(|&f| f.into()).collect();
            !registered_talks(&bindings, &actions, &failed).is_empty()
        };
        assert!(registered(Some("F9"), None, &[]));
        assert!(registered(Some("F9"), None, &["Ctrl+Alt+R"]));
        // Taken by another application: nothing could ever let the mic through.
        assert!(!registered(Some("F9"), None, &["F9"]));
        assert!(!registered(None, None, &[]));
        // One of two taken: the other still works.
        assert!(registered(Some("F9"), Some("F10"), &["F9"]));
        assert!(!registered(Some("F9"), Some("F10"), &["F9", "F10"]));
        // The same as another action's: registered once, for that action.
        assert!(!registered(Some("Ctrl+Alt+R"), None, &[]));
        // Only the registered one counts, so a desktop that gives it no key turns push-to-talk off.
        let second = crate::config::SecondHotkeys { push_to_talk: Some("F10".into()), ..Default::default() };
        let hotkeys = Hotkeys { push_to_talk: Some("F9".into()), second, ..Default::default() };
        let (bindings, actions) = hotkey_bindings(&hotkeys);
        assert_eq!(registered_talks(&bindings, &actions, &["F9".into()]), [5], "Start / Stop, Pause, Screenshot, Mute, F9, F10");
        // Global hotkeys unavailable on this desktop.
        let mut app = test_app();
        app.config.hotkeys.push_to_talk = Some("F9".into());
        assert!(app.hotkeys.is_none());
        app.bind_hotkeys();
        assert_eq!(app.channel(InputKind::Microphone).2, 1.0);
    }

    #[test]
    fn hotkeys_stay_registered_while_settings_are_locked() {
        // Settings open while recording: everything there is locked, and Stop and Pause must
        // still work from a game.
        assert!(hotkeys_wanted(true, true));
        // Settings open otherwise: let go, so a combination can be typed there.
        assert!(!hotkeys_wanted(true, false));
        assert!(hotkeys_wanted(false, false));
        let mut app = test_app();
        app.settings = Some(SettingsDialog { draft: Config::default(), page: SettingsPage::General, capturing: None, shown_keys: [false; 2], source: None });
        app.sync_hotkeys();
        assert!(!app.hotkeys_bound);
        app.settings = None;
        app.sync_hotkeys();
        assert!(app.hotkeys_bound);
    }

    #[test]
    fn a_camera_that_stopped_is_left_out_and_the_user_told() {
        let _language = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        let ctx = themed();
        let mut app = test_app();
        app.config.camera = Some(CameraConfig { device: "cam".into(), name: "Cam".into(), place: Place { x: 1.0, y: 1.0, width: 0.2 } });
        app.camera = Some(Camera::start_with(|_, _| Err("unplugged".into()), true, None));
        let start = Instant::now();
        while !app.camera.as_ref().unwrap().shared.ended() && start.elapsed() < Duration::from_secs(1) {
            thread::sleep(Duration::from_millis(5));
        }
        app.poll(&ctx);
        assert!(app.overlay().is_none(), "screenshots and new recordings would still get the camera");
        let status = app.status.as_ref().expect("a status");
        assert!(status.text.contains("unplugged"), "status: {}", status.text);
    }

    #[test]
    fn application_audio_follows_the_application_to_its_new_process() {
        // (process captured, process of that application running now, capture failed)
        assert!(app_audio_stale(None, Some(2), false), "started after mirilla");
        assert!(app_audio_stale(Some(1), Some(2), false), "restarted: a new process");
        assert!(app_audio_stale(Some(1), None, false), "exited: desktop audio must take it back");
        assert!(app_audio_stale(Some(1), Some(1), true), "its capture failed");
        assert!(!app_audio_stale(Some(1), Some(1), false));
        assert!(!app_audio_stale(None, None, false));
    }

    #[test]
    fn opening_the_add_menu_does_not_pick_a_source() {
        let _language = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        let mut app = test_app();
        app.config.region = Some(Region { x: 100, y: 100, width: 800, height: 600 });
        app.source_lost("gone".into());
        // The + menu lists the sources again: the region drawn on the window that went away
        // must not end up recording another source the user never chose.
        app.refresh_source_list();
        assert!(app.selected.is_none(), "{:?} chosen without the user", app.selected);
    }

    #[test]
    fn a_recording_saved_whole_is_not_repaired_at_the_next_start() {
        let _language = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        let ctx = themed();
        for (result, kept) in [(Ok(PathBuf::from("rec.mp4")), false), (Err("disk full".to_owned()), true)] {
            let mut app = test_app();
            app.config.last_recording = Some(PathBuf::from("rec.mp4"));
            let (tx, rx) = mpsc::channel();
            tx.send(result).unwrap();
            app.rec = RecState::Saving(rx);
            app.poll(&ctx);
            assert_eq!(app.config.last_recording.is_some(), kept);
        }
    }

    #[test]
    fn a_session_that_ended_says_why() {
        let _language = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        let encoder = "could not start the H.264 encoder";
        for recording in [false, true] {
            // Without an error the source went away; with one, that error is what is shown.
            let gone = stop_message(&StopReason::Ended, None, recording).unwrap();
            let message = stop_message(&StopReason::Ended, Some(encoder), recording).unwrap();
            assert!(message.contains(encoder) && !message.contains(&gone[..gone.find(';').unwrap()]), "{message}");
        }
        let message = stop_message(&StopReason::EncoderFailed(encoder.into()), None, false).unwrap();
        assert!(message.contains(encoder), "{message}");
        assert!(stop_message(&StopReason::User, None, false).is_none());
    }

    #[test]
    fn a_saved_window_is_found_again_when_its_title_changed() {
        let window = |id, label: &str| Source { id: SourceId::Window(id), label: label.into() };
        let sources = vec![
            Source { id: SourceId::Monitor(1), label: "Display 1 (1920×1080)".into() },
            window(2, "#general | Server - Discord — Discord.exe"),
            window(3, "Page — Mozilla Firefox — firefox.exe"),
            window(4, "Mail — Mozilla Firefox — firefox.exe"),
            window(5, "Settings — ApplicationFrameHost.exe"),
            window(6, "Downloads — explorer.exe"),
            window(7, "Untitled — "),
        ];
        let found = |label| saved_source(&sources, label).map(|s| s.id);
        // The same name first, also with other windows of the application.
        assert_eq!(found("Mail — Mozilla Firefox — firefox.exe"), Some(SourceId::Window(4)));
        assert_eq!(found("Display 1 (1920×1080)"), Some(SourceId::Monitor(1)));
        // Its title changed: the only window of the application.
        assert_eq!(found("#old | Server - Discord — discord.exe"), Some(SourceId::Window(2)));
        // Not which of several, nor a Store app or a folder (other applications): none.
        assert_eq!(found("Other — Mozilla Firefox — firefox.exe"), None);
        assert_eq!(found("Calculator — ApplicationFrameHost.exe"), None);
        assert_eq!(found("Pictures — explorer.exe"), None);
        // Not open, an application whose name could not be read, a display that is gone: none.
        assert_eq!(found("Chat — Slack.exe"), None);
        assert_eq!(found("Other — "), None);
        assert_eq!(found("Display 2 (1920×1080)"), None);
    }

    #[test]
    fn a_program_not_open_yet_is_waited_for() {
        let _language = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        let mut app = test_app();
        app.set_scene_capture_label("juego — juego.exe".into());
        app.sources = vec![Source { id: SourceId::Monitor(1), label: "Display 1".into() }];
        assert!(!app.take_waited_window() && app.selected.is_none(), "a program that is not open is not chosen");
        app.sources.push(Source { id: SourceId::Window(2), label: "Mi juego 2 — juego.exe".into() });
        assert!(app.take_waited_window(), "the window of the program is there now");
        assert_eq!(app.selected, Some(SourceId::Window(2)), "the window of the program is the one chosen");
        let label = app.config.scene().capture().and_then(|i| i.kind.capture()).map(|c| c.label.as_str());
        assert_eq!(label, Some("Mi juego 2 — juego.exe"), "the scene keeps the label of the window found");
    }

    #[test]
    fn saved_message_survives_a_source_that_is_gone() {
        let _language = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        i18n::set(Language::Spanish);
        let ctx = themed();
        let mut app = test_app();
        // The recorded window was closed: its handle no longer exists.
        app.selected = Some(SourceId::Window(0));
        let (tx, rx) = mpsc::channel();
        tx.send(Ok(PathBuf::from("rec.mp4"))).unwrap();
        app.rec = RecState::Saving(rx);
        app.poll(&ctx);
        let status = app.status.as_ref().expect("status");
        assert!(status.text.starts_with("Grabación guardada"), "status: {}", status.text);
        assert_eq!(status.file.as_deref(), Some(std::path::Path::new("rec.mp4")));
        // A new window of the same name is looked for a moment (a game switching to full screen
        // opens one), then the closed window is no longer the source.
        #[cfg(windows)]
        {
            assert!(app.window_gone.is_some(), "a new window is not looked for");
            let now = Instant::now();
            app.window_gone = Some((now, now));
            app.restart_preview(&ctx);
        }
        assert!(app.selected.is_none(), "the closed window is still shown as the source");
        let status = app.status.as_ref().expect("status");
        assert!(status.text.starts_with("Grabación guardada"), "status: {}", status.text);
    }

    #[test]
    fn a_new_release_opens_the_dialog_unless_skipped() {
        let ctx = themed();
        let release = Release { version: "9.0.0".into(), installer: None };
        for (skipped, dialog) in [(None, true), (Some("8.0.0"), true), (Some("9.0.0"), false)] {
            let mut app = test_app();
            app.config.skipped_version = skipped.map(str::to_owned);
            let (tx, rx) = mpsc::channel();
            tx.send(Ok(Some(release.clone()))).unwrap();
            app.update_check = Some(UpdateCheck { result: rx, manual: false });
            app.poll(&ctx);
            assert_eq!(app.update_dialog, dialog, "skipped version: {skipped:?}");
            assert_eq!(app.update.as_ref(), Some(&release), "the status bar link is always shown");
        }
        let mut app = test_app();
        let (tx, rx) = mpsc::channel();
        tx.send(Ok(None)).unwrap();
        app.update_check = Some(UpdateCheck { result: rx, manual: false });
        app.poll(&ctx);
        assert!(!app.update_dialog, "no newer release");
    }

    #[test]
    fn a_requested_update_check_reuses_a_pending_check_and_shows_a_skipped_release() {
        let _language = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        let ctx = themed();
        let mut app = test_app();
        app.config.check_updates = false;
        app.updating = Updating::Failed("previous download failed".into());
        app.config.skipped_version = Some("9.0.0".into());
        let (tx, rx) = mpsc::channel();
        app.update_check = Some(UpdateCheck { result: rx, manual: false });
        app.check_for_updates(&ctx, true);
        tx.send(Ok(Some(Release { version: "9.0.0".into(), installer: None }))).unwrap();
        app.poll(&ctx);
        assert!(app.update_dialog, "an explicit check shows even a skipped release");
        assert_eq!(app.update.unwrap().version, "9.0.0", "the pending request was reused");
        assert!(!app.config.check_updates, "the start-up preference is unchanged");
        assert_eq!(app.config.skipped_version.as_deref(), Some("9.0.0"));
        assert!(app.update_check.is_none());
        assert!(matches!(app.updating, Updating::No), "a fresh result clears an earlier download failure");
        assert!(app.status.is_none(), "the dialog and the status bar's link name the release, not the status too");
    }

    #[test]
    fn an_update_check_answering_during_a_download_keeps_the_release_being_installed() {
        let ctx = themed();
        let mut app = test_app();
        let installing = Release { version: "9.0.0".into(), installer: None };
        (app.update, app.update_dialog) = (Some(installing.clone()), true);
        let (_download, downloading) = mpsc::channel();
        app.updating = Updating::Downloading(downloading);
        let (tx, rx) = mpsc::channel();
        tx.send(Ok(None)).unwrap();
        app.update_check = Some(UpdateCheck { result: rx, manual: true });
        app.poll(&ctx);
        assert_eq!(app.update.as_ref(), Some(&installing));
        assert!(app.update_dialog, "the dialog shows the download");
        assert!(app.update_check.is_none(), "another check can be requested later");
    }

    #[test]
    fn a_requested_update_check_reports_success_failure_and_a_stopped_worker() {
        let _language = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        i18n::set(Language::English);
        let ctx = themed();
        for (result, expected, error) in [
            (Some(Ok(None)), "Mirilla is up to date.", false),
            (Some(Err("offline".into())), "Could not check for updates: offline", true),
            (None, "Could not check for updates: The update check stopped.", true),
        ] {
            let mut app = test_app();
            app.update = Some(Release { version: "9.0.0".into(), installer: None });
            let (tx, rx) = mpsc::channel();
            app.update_check = Some(UpdateCheck { result: rx, manual: true });
            app.poll(&ctx);
            assert!(app.status.is_none(), "a pending check has no result yet");
            if let Some(result) = result {
                tx.send(result).unwrap();
            }
            drop(tx);
            app.poll(&ctx);
            let status = app.status.unwrap();
            assert_eq!(status.text, expected);
            assert_eq!(status.error, error);
            assert_eq!(app.update.is_some(), error, "a failed check keeps the known release; an up-to-date result clears it");
            assert!(app.update_check.is_none(), "another check can now be requested");
        }
        let mut app = test_app();
        let (tx, rx) = mpsc::channel();
        tx.send(Err("offline".into())).unwrap();
        app.update_check = Some(UpdateCheck { result: rx, manual: false });
        app.poll(&ctx);
        assert!(app.status.is_none(), "automatic checks remain quiet on failure");
        i18n::set(Language::Spanish);
    }

    #[test]
    fn a_failed_update_download_is_told() {
        let _language = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        i18n::set(Language::English);
        let ctx = themed();
        let mut app = test_app();
        let (tx, rx) = mpsc::channel();
        tx.send(Err("the file does not match its SHA-256".into())).unwrap();
        app.updating = Updating::Downloading(rx);
        app.poll(&ctx);
        match &app.updating {
            Updating::Failed(e) => assert_eq!(e, "Could not download the update: the file does not match its SHA-256"),
            _ => panic!("not failed"),
        }
        i18n::set(Language::Spanish);
    }

    #[test]
    fn the_window_place_is_kept_while_shown_normally_and_not_while_minimized() {
        let mut app = test_app();
        let ctx = themed();
        // A 1.5 screen scale: egui's points are the desktop's pixels / 1.5.
        // `outer` is None where the desktop does not tell where the window is (Wayland).
        let pass = |app: &mut App, minimized: bool, maximized: bool, outer: Option<Rect>, inner: Rect| {
            let info = egui::ViewportInfo {
                native_pixels_per_point: Some(1.5),
                outer_rect: outer,
                inner_rect: outer.map(|_| inner),
                minimized: Some(minimized),
                maximized: Some(maximized),
                fullscreen: Some(false),
                ..Default::default()
            };
            let mut input = egui::RawInput { screen_rect: Some(inner), ..Default::default() };
            input.viewports.insert(egui::ViewportId::ROOT, info);
            let mut output = ctx.run_ui(input, |ui| app.track_window_place(ui.ctx()));
            output.textures_delta.clear(); // no renderer
        };
        let normal = Rect::from_min_size(egui::pos2(200.0, 100.0), vec2(1000.0, 700.0));
        pass(&mut app, false, false, Some(normal), normal.shrink(5.0));
        let kept = WindowPlace { position: cfg!(windows).then_some([300, 150]), size: [990.0, 690.0], maximized: false };
        assert_eq!(app.window_place, Some(kept));
        // Maximized: the size and place to restore to stay.
        let screen = Rect::from_min_size(egui::Pos2::ZERO, vec2(1280.0, 720.0));
        pass(&mut app, false, true, Some(screen), screen);
        assert_eq!(app.window_place, Some(WindowPlace { maximized: true, ..kept }));
        // Minimized (to the tray, say) it is not where it should open again.
        pass(&mut app, true, false, None, Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::ZERO));
        assert_eq!(app.window_place, Some(WindowPlace { maximized: true, ..kept }));
        // Where the window's position is not known, its size still is.
        pass(&mut app, false, false, None, Rect::from_min_size(egui::Pos2::ZERO, vec2(1100.0, 750.0)));
        assert_eq!(app.window_place.map(|w| (w.size, w.maximized)), Some(([1100.0, 750.0], false)));
    }

    /// Every symbol the window draws is in its fonts: a missing one shows as an empty box (as
    /// "✕" did on the multistream rows). Comments are left out; CJK text gets a system font at
    /// run time and lives in the translation tables, not here.
    #[test]
    fn every_symbol_in_the_window_has_a_glyph() {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = vec![src.join("app.rs")];
        files.extend(std::fs::read_dir(src.join("app")).unwrap().map(|e| e.unwrap().path()));
        let sources: Vec<String> = files.iter().map(|f| std::fs::read_to_string(f).unwrap()).collect();
        assert!(sources.len() >= 2, "app.rs and its modules");
        let mut chars: Vec<char> = sources
            .iter()
            .flat_map(|s| s.lines())
            .filter(|line| !line.trim_start().starts_with("//"))
            .map(|line| line.split(" // ").next().unwrap_or(line))
            .flat_map(str::chars)
            .filter(|c| !c.is_ascii())
            .collect();
        chars.sort_unstable();
        chars.dedup();
        let ctx = themed();
        ctx.run_ui(egui::RawInput::default(), |_| {}).textures_delta.clear();
        let missing: Vec<char> = ctx.fonts_mut(|fonts| {
            let font = egui::FontId::proportional(14.0);
            chars.iter().copied().filter(|&c| !fonts.has_glyph(&font, c)).collect()
        });
        assert!(missing.is_empty(), "no glyph for {missing:?}");
        assert!(chars.contains(&'×'), "the sizes' sign is checked");
    }

    #[test]
    fn the_settings_dialog_keeps_its_width_on_every_page_in_every_language() {
        let _language = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        let pages = [SettingsPage::General, SettingsPage::Stream, SettingsPage::Output, SettingsPage::Audio, SettingsPage::Video, SettingsPage::Hotkeys];
        // The Hotkeys page also while its first and push-to-talk rows wait for a key, and while a second
        // combination is being added (push-to-talk's).
        // The Output and Video pages with HEVC, a split, a custom size and 120 fps (their notes).
        let cases = pages.map(|page| (page, None, false)).into_iter().chain([
            (SettingsPage::Hotkeys, Some(0), false),
            (SettingsPage::Hotkeys, Some(6), false),
            (SettingsPage::Hotkeys, Some(6 + HOTKEY_ACTIONS), false),
            (SettingsPage::Stream, None, true),
            (SettingsPage::Output, None, true),
            (SettingsPage::Video, None, true),
        ]);
        let cases: Vec<_> = cases.collect();
        let mut other = Config::default();
        (other.video_codec, other.split_mode, other.resolution, other.fps) = (VideoCodec::Hevc, crate::config::SplitMode::BY_SIZE, Resolution::CUSTOM_DEFAULT, 120);
        other.recording_bitrate_kbps = Some(30_000);
        for language in Language::ALL {
            i18n::set(language);
            let mut widths = Vec::new();
            for &(page, capturing, variant) in &cases {
                let mut app = test_app();
                let draft = if variant { other.clone() } else { Config::default() };
                app.settings = Some(SettingsDialog { draft, page, capturing, shown_keys: [false; 2], source: Some((1366, 768)) });
                let ctx = themed();
                let frame = eframe::Frame::_new_kittest();
                let mut shapes = Vec::new();
                // The first passes size the dialog.
                for _ in 0..4 {
                    let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1280.0, 720.0))), ..Default::default() };
                    let mut output = ctx.run_ui(input, |ui| app.settings_dialog(ui.ctx(), &frame));
                    output.textures_delta.clear(); // no renderer
                    shapes = output.shapes;
                }
                let rect = ctx.memory(|m| m.area_rect(egui::Id::unique("settings"))).expect("the dialog was shown");
                widths.push(rect.width());
                let mut pending: Vec<egui::Shape> = shapes.into_iter().map(|c| c.shape).collect();
                while let Some(shape) = pending.pop() {
                    match shape {
                        egui::Shape::Vec(inner) => pending.extend(inner),
                        egui::Shape::Text(t) => assert!(!t.galley.elided, "{language:?} {page:?}: {:?} is cut", t.galley.text()),
                        _ => {}
                    }
                }
            }
            assert!(widths.iter().all(|&w| w == widths[0]), "{language:?}: {widths:?}");
        }
        i18n::set(Language::Spanish);
    }

    #[test]
    fn the_big_screen_fits_a_small_window_in_every_language() {
        let _language = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        for language in Language::ALL {
            i18n::set(language);
            let mut app = test_app();
            app.config.migrate_to_scenes();
            let ctx = themed();
            for size in [MIN_WINDOW, vec2(1180.0, 800.0), vec2(1920.0, 1000.0)] {
                let mut shapes = Vec::new();
                for _ in 0..4 {
                    let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, size)), ..Default::default() };
                    let mut output = ctx.run_ui(input, |ui| app.main_screen(ui));
                    output.textures_delta.clear();
                    shapes = output.shapes;
                }
                let mut seen = HashSet::new();
                let mut pending: Vec<egui::Shape> = shapes.into_iter().map(|c| c.shape).collect();
                while let Some(shape) = pending.pop() {
                    match shape {
                        egui::Shape::Vec(inner) => pending.extend(inner),
                        egui::Shape::Text(t) => {
                            let text = t.galley.text().to_owned();
                            if text.trim().is_empty() {
                                continue;
                            }
                            let rect = t.visual_bounding_rect();
                            // A glyph may overhang its box by a fraction of a pixel.
                            assert!(rect.left() >= -1.0 && rect.right() <= size.x + 1.0 && rect.bottom() <= size.y + 1.0, "{language:?}: {text:?} leaves the window at {rect:?}");
                            assert!(!t.galley.elided, "{language:?}: {text:?} is cut");
                            seen.insert(text);
                        }
                        _ => {}
                    }
                }
                for part in [tr!("Escena", "Scene"), tr!("Fuentes", "Sources"), "Audio", tr!("Empezar a transmitir", "Go live"), tr!("Probar mi PC", "Test my PC")] {
                    assert!(seen.contains(part), "{language:?}: {part:?} is not drawn");
                }
            }
        }
        i18n::set(Language::Spanish);
    }

    #[test]
    fn scenes_are_switched_with_their_source_and_webcam() {
        let _language = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        let mut app = test_app();
        app.config.source_label = Some("Display 1".into());
        app.config.camera = Some(CameraConfig { device: "cam".into(), name: "Cam".into(), place: Place::default() });
        app.config.migrate_to_scenes();
        let mut ids = crate::scene::IdSource::after(&app.config.scenes);
        app.config.scenes.push(crate::scene::Scene::preset(crate::scene::Preset::Brb, None, None, &mut ids));
        let ctx = themed();
        app.switch_scene(&ctx, 1);
        assert_eq!(app.config.active_scene, 1);
        assert_eq!((app.config.source_label.as_ref(), app.config.camera.as_ref(), app.selected), (None, None, None), "the BRB scene has neither");
        app.switch_scene(&ctx, 0);
        assert_eq!(app.config.source_label.as_deref(), Some("Display 1"));
        assert_eq!(app.config.camera.as_ref().map(|c| c.device.as_str()), Some("cam"));
        // A change made the old way (the region picked on the preview) reaches the scene.
        app.config.region = Some(Region { x: 0, y: 0, width: 640, height: 360 });
        app.sync_legacy_into_scene();
        assert_eq!(app.config.scene().capture().and_then(|i| i.kind.capture()).and_then(|c| c.region).map(|r| r.width), Some(640));
        // A scene hotkey switches too.
        app.config.hotkeys.scenes = vec![None, Some("Ctrl+Alt+2".into())];
        let (bindings, actions) = hotkey_bindings(&app.config.hotkeys);
        let at = bindings.iter().position(|b| b.id == "scene-2").expect("the scene hotkey is registered");
        assert!(matches!(actions[at], Action::Scene(1)));
        app.handle(&ctx, actions[at]);
        assert_eq!(app.config.active_scene, 1);
    }

    #[test]
    fn update_dialog_buttons_stay_inside_it_in_every_language() {
        let _language = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        let installer = crate::update::Installer { url: "https://example.com".into(), sha256: String::new() };
        let error = "Could not download the update: ".to_owned() + &"a long message from Windows ".repeat(8);
        let cases = |l| [(l, None, false), (l, Some(installer.clone()), false), (l, Some(installer.clone()), true)];
        for (language, installer, failed) in Language::ALL.into_iter().flat_map(cases) {
            i18n::set(language);
            let mut app = test_app();
            if failed {
                app.updating = Updating::Failed(error.clone());
            }
            let can_update = installer.is_some() && !failed;
            app.update = Some(Release { version: "10.10.10".into(), installer });
            app.update_dialog = true;
            let ctx = themed();
            let input = || egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1280.0, 720.0))),
                ..Default::default()
            };
            // The first passes size the dialog.
            let mut shapes = Vec::new();
            for _ in 0..3 {
                let mut output = ctx.run_ui(input(), |ui| app.update_dialog(ui.ctx()));
                output.textures_delta.clear(); // no renderer
                shapes = output.shapes;
            }
            let mut flat = Vec::new();
            let mut pending: Vec<egui::Shape> = shapes.into_iter().map(|c| c.shape).collect();
            while let Some(shape) = pending.pop() {
                match shape {
                    egui::Shape::Vec(inner) => pending.extend(inner),
                    shape => flat.push(shape),
                }
            }
            let title = tr!("Hay una versión nueva", "New version available");
            let title_pos = flat
                .iter()
                .find_map(|s| match s {
                    egui::Shape::Text(t) if t.galley.text() == title => Some(t.pos),
                    _ => None,
                })
                .expect("dialog title drawn");
            // All but the backdrop and the frame, the shapes around the title.
            let left = flat
                .iter()
                .map(egui::Shape::visual_bounding_rect)
                .filter(|r| r.is_positive() && !r.contains(title_pos))
                .map(|r| r.min.x)
                .fold(f32::INFINITY, f32::min);
            assert!(left >= title_pos.x - 0.5, "{language:?}: something starts at x = {left}, left of the title at {}", title_pos.x);
            let update_now = tr!("Actualizar ahora", "Update now");
            let drawn = flat.iter().any(|s| matches!(s, egui::Shape::Text(t) if t.galley.text() == update_now));
            assert_eq!(drawn, can_update, "{language:?}: Update now is offered only with an installer, and not after a failure");
            // Nor does anything stick out of the width the dialog is kept to.
            let right = flat
                .iter()
                .map(egui::Shape::visual_bounding_rect)
                .filter(|r| r.is_positive() && !r.contains(title_pos))
                .map(|r| r.max.x)
                .fold(f32::NEG_INFINITY, f32::max);
            let width = right - title_pos.x;
            assert!(width <= MAX_DIALOG_WIDTH + 0.5, "{language:?}: the dialog content is {width} wide");
        }
        i18n::set(Language::Spanish);
    }

    #[test]
    fn a_recording_cut_short_is_repaired_at_start_up() {
        let _language = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("mirilla-recover-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("cut.mp4");
        // Writing stopped inside the last fragment's data.
        let (mut file, _, _) = crate::mp4::tests::fragmented();
        file.truncate(file.len() - 42);
        std::fs::write(&path, file).unwrap();

        let mut app = test_app();
        app.config.last_recording = Some(path.clone());
        app.config.save().unwrap();
        app.recover_last_recording();
        // Cleared on disk at once, not at exit: a file that crashed the repair would crash every start.
        let on_disk = Config::load().last_recording;
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join(format!("mirilla-test-{}", std::process::id())));
        assert!(on_disk.is_none(), "still on disk: {on_disk:?}");
        let status = app.status.as_ref().expect("a status");
        assert!(status.text.starts_with("Se recuperó la grabación interrumpida"), "status: {}", status.text);
        assert_eq!(status.file.as_deref(), Some(path.as_path()));
        assert!(app.config.last_recording.is_none(), "repaired once");
        assert!(!crate::mp4::repair(&path).unwrap(), "now a regular MP4");

        // A recording that finished (so is regular), or that is gone: nothing to say.
        for last in [path.clone(), dir.join("gone.mp4")] {
            let mut app = test_app();
            app.config.last_recording = Some(last);
            app.recover_last_recording();
            assert!(app.status.is_none());
            assert!(app.config.last_recording.is_none());
        }
        std::fs::remove_dir_all(&dir).unwrap();
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join(format!("mirilla-test-{}", std::process::id())));
    }

    /// One pass of the settings dialog with `events` as input.
    fn settings_pass(ctx: &egui::Context, app: &mut App, events: Vec<egui::Event>) {
        let frame = eframe::Frame::_new_kittest();
        let mut output = ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| app.settings_dialog(ui.ctx(), &frame));
        output.textures_delta.clear();
    }

    /// One pass of the Sources dock with `events` as input; the texts drawn, and where.
    fn sources_pass(ctx: &egui::Context, app: &mut App, events: Vec<egui::Event>) -> Vec<(String, egui::Pos2)> {
        let input = egui::RawInput { events, screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(400.0, 700.0))), ..Default::default() };
        let mut output = ctx.run_ui(input, |ui| app.sources_part(ui, 600.0));
        output.textures_delta.clear();
        let mut texts = Vec::new();
        let mut pending: Vec<egui::Shape> = output.shapes.into_iter().map(|c| c.shape).collect();
        while let Some(shape) = pending.pop() {
            match shape {
                egui::Shape::Vec(inner) => pending.extend(inner),
                egui::Shape::Text(t) => texts.push((t.galley.text().to_owned(), t.visual_bounding_rect().center())),
                _ => {}
            }
        }
        texts
    }

    /// A click of `button` at `at`: pressed in one pass, released in the next.
    fn click(ctx: &egui::Context, app: &mut App, at: egui::Pos2, button: egui::PointerButton) -> Vec<(String, egui::Pos2)> {
        let event = |pressed| egui::Event::PointerButton { pos: at, button, pressed, modifiers: egui::Modifiers::NONE };
        sources_pass(ctx, app, vec![egui::Event::PointerMoved(at), event(true)]);
        sources_pass(ctx, app, vec![event(false)]);
        sources_pass(ctx, app, Vec::new())
    }

    #[test]
    fn a_source_is_changed_by_right_clicking_it() {
        let _language = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        let mut app = test_app();
        app.sources = vec![Source { id: SourceId::Monitor(1), label: "Display 1".into() }];
        app.selected = Some(SourceId::Monitor(1));
        app.config.source_label = Some("Display 1".into());
        app.config.camera = Some(CameraConfig { device: "cam".into(), name: "Cam".into(), place: Place::default() });
        // Settings from before scenes: the screen and the camera become the scene's layers.
        app.config.migrate_to_scenes();
        let ctx = themed();
        sources_pass(&ctx, &mut app, Vec::new());
        let texts = sources_pass(&ctx, &mut app, Vec::new());
        let find = |texts: &[(String, egui::Pos2)], start: &str| texts.iter().find(|(t, _)| t.starts_with(start)).map(|(_, at)| *at);
        let remove = tr!("Eliminar la fuente", "Delete the source");
        assert!(find(&texts, remove).is_none(), "no options before the right click");
        // Right-click the camera's row, then its option.
        let row = find(&texts, tr!("Cámara", "Camera")).expect("camera row drawn");
        let texts = click(&ctx, &mut app, row, egui::PointerButton::Secondary);
        let option = find(&texts, remove).expect("the camera's options open on a right click");
        assert!(find(&texts, tr!("Seleccionar región…", "Select Region…")).is_none(), "only the camera's options");
        click(&ctx, &mut app, option, egui::PointerButton::Primary);
        assert!(app.config.camera.is_none(), "the camera was not removed");
        assert!(app.config.scene().webcam().is_none(), "nor its layer");
        // The screen's row has its own.
        let texts = sources_pass(&ctx, &mut app, Vec::new());
        let row = find(&texts, tr!("Pantalla", "Screen")).expect("source row drawn");
        let texts = click(&ctx, &mut app, row, egui::PointerButton::Secondary);
        assert!(find(&texts, tr!("Seleccionar región…", "Select Region…")).is_some());
    }

    #[test]
    fn escape_while_waiting_for_a_hotkey_keeps_the_dialog_open() {
        let _language = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        let mut app = test_app();
        app.settings = Some(SettingsDialog { draft: Config::default(), page: SettingsPage::Hotkeys, capturing: Some(0), shown_keys: [false; 2], source: None });
        let escape = egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
        let ctx = themed();
        settings_pass(&ctx, &mut app, Vec::new());
        settings_pass(&ctx, &mut app, vec![escape.clone()]);
        let dialog = app.settings.as_ref().expect("still open");
        assert!(dialog.capturing.is_none(), "the wait for a hotkey ended");
        // Another Escape, with no wait, closes it.
        settings_pass(&ctx, &mut app, vec![escape]);
        assert!(app.settings.is_none());
    }

    #[test]
    fn a_key_alone_is_taken_only_for_push_to_talk() {
        let _language = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        let ctx = themed();
        // Rows: Start / Stop Recording is the first, push-to-talk the last (6).
        // Each row's hotkey before, and the one wanted after.
        for (lone, row, before, wanted) in [
            (egui::Key::AltRight, 0, Some("Ctrl+Alt+R"), None),
            (egui::Key::ControlLeft, 0, Some("Ctrl+Alt+R"), None),
            (egui::Key::AltRight, 6, None, cfg!(windows).then_some("AltRight")),
            (egui::Key::ControlLeft, 6, None, cfg!(windows).then_some("ControlLeft")),
            (egui::Key::CapsLock, 6, None, cfg!(windows).then_some("CapsLock")),
        ] {
            let key = |pressed| egui::Event::Key { key: lone, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE };
            let mut app = test_app();
            app.settings = Some(SettingsDialog { draft: Config::default(), page: SettingsPage::Hotkeys, capturing: Some(row), shown_keys: [false; 2], source: None });
            settings_pass(&ctx, &mut app, Vec::new());
            settings_pass(&ctx, &mut app, vec![key(true)]);
            settings_pass(&ctx, &mut app, vec![key(false)]);
            let dialog = app.settings.as_ref().unwrap();
            let hotkeys = &dialog.draft.hotkeys;
            let set = if row == 0 { hotkeys.record.as_deref() } else { hotkeys.push_to_talk.as_deref() };
            if wanted.is_some() {
                assert_eq!(set, wanted);
                assert!(dialog.capturing.is_none(), "the wait ended");
            } else {
                assert_eq!(set, before, "a key alone was taken");
                assert_eq!(dialog.capturing, Some(row), "still waiting for a combination");
            }
        }
    }

    #[test]
    fn a_key_alone_is_one_let_go_with_no_other_pressed_since_the_wait_began() {
        let _language = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        use egui::Key::{AltLeft, AltRight, C, ControlLeft, Exclamationmark, Num1, ShiftLeft, T, V};
        let key = |key, pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE };
        // The key on the 1 key, named after the modifiers held.
        let one = |key, pressed| egui::Event::Key { key, physical_key: Some(Num1), pressed, repeat: false, modifiers: egui::Modifiers::NONE };
        let shift_one = || vec![vec![key(ShiftLeft, true)], vec![one(Exclamationmark, true)], vec![key(ShiftLeft, false)], vec![one(Num1, false)]];
        let ctrl_alone = [vec![key(ControlLeft, true)], vec![key(ControlLeft, false)]];
        // Push-to-talk's hotkey (row 6) waits; each frame's keys, and what is set.
        for (frames, wanted) in [
            // Shift+T is refused: letting go of Shift afterwards does not make Shift alone.
            (vec![vec![key(ShiftLeft, true)], vec![key(T, true), key(T, false)], vec![key(ShiftLeft, false)]], None),
            // AltGr, with Windows' made-up Left Ctrl let go before Right Alt.
            (vec![vec![key(ControlLeft, true), key(AltRight, true)], vec![key(ControlLeft, false)], vec![key(AltRight, false)]], cfg!(windows).then_some("AltRight")),
            // A key held before the wait began, let go during it, then pressed and let go alone.
            (vec![vec![key(ShiftLeft, false)], vec![key(ShiftLeft, true)], vec![key(ShiftLeft, false)]], cfg!(windows).then_some("ShiftLeft")),
            // A refused key let go first, then a key alone.
            (vec![vec![key(T, true)], vec![key(T, false)], vec![key(ControlLeft, true)], vec![key(ControlLeft, false)]], cfg!(windows).then_some("ControlLeft")),
            // The window left with Alt down (Alt+Tab): the made-up release that comes with leaving
            // is not Alt alone; a key alone once back is.
            (vec![vec![key(AltLeft, true)], vec![key(AltLeft, false), egui::Event::WindowFocused(false)], vec![egui::Event::WindowFocused(true), key(ControlLeft, true)], vec![key(ControlLeft, false)]], cfg!(windows).then_some("ControlLeft")),
            // Ctrl+C, which egui turns into Copy, with Ctrl let go first.
            (vec![vec![key(ControlLeft, true)], vec![egui::Event::Copy], vec![key(ControlLeft, false)], vec![key(C, false)]], None),
            // Ctrl+V with nothing to paste: egui tells only the V let go.
            (vec![vec![key(ControlLeft, true)], vec![key(V, false)], vec![key(ControlLeft, false)]], None),
            // The same with Ctrl let go just before V, in one frame; then Shift alone is taken.
            (vec![vec![key(ControlLeft, true)], vec![key(ControlLeft, false), key(V, false)], vec![key(ShiftLeft, true)], vec![key(ShiftLeft, false)]], cfg!(windows).then_some("ShiftLeft")),
            // Ctrl alone, then T pressed and let go, all in one frame: Ctrl alone.
            (vec![vec![key(ControlLeft, true)], vec![key(ControlLeft, false), key(T, true), key(T, false)]], cfg!(windows).then_some("ControlLeft")),
            // Shift+1 with Shift let go first, so the key goes down as "!" and up as "1", twice
            // (egui then still thinks "!" is held), and then a key alone.
            (
                [shift_one(), shift_one(), ctrl_alone.to_vec()].concat(),
                cfg!(windows).then_some("ControlLeft"),
            ),
        ] {
            let ctx = themed();
            let mut app = test_app();
            app.settings = Some(SettingsDialog { draft: Config::default(), page: SettingsPage::Hotkeys, capturing: Some(6), shown_keys: [false; 2], source: None });
            settings_pass(&ctx, &mut app, Vec::new());
            for events in frames {
                settings_pass(&ctx, &mut app, events);
            }
            let dialog = app.settings.as_ref().unwrap();
            assert_eq!(dialog.draft.hotkeys.push_to_talk.as_deref(), wanted);
            assert_eq!(dialog.capturing, if wanted.is_some() { None } else { Some(6) });
        }
        // Shift pressed before the wait began, held until it repeats, then let go: not taken.
        let ctx = themed();
        let mut app = test_app();
        app.settings = Some(SettingsDialog { draft: Config::default(), page: SettingsPage::Hotkeys, capturing: None, shown_keys: [false; 2], source: None });
        settings_pass(&ctx, &mut app, vec![key(ShiftLeft, true)]);
        app.settings.as_mut().unwrap().capturing = Some(6);
        settings_pass(&ctx, &mut app, vec![key(ShiftLeft, true)]);
        settings_pass(&ctx, &mut app, vec![key(ShiftLeft, false)]);
        let dialog = app.settings.as_ref().unwrap();
        assert_eq!((dialog.draft.hotkeys.push_to_talk.as_deref(), dialog.capturing), (None, Some(6)));
        // Pressed again during the wait and let go alone: taken.
        settings_pass(&ctx, &mut app, vec![key(ShiftLeft, true)]);
        settings_pass(&ctx, &mut app, vec![key(ShiftLeft, false)]);
        assert_eq!(app.settings.as_ref().unwrap().draft.hotkeys.push_to_talk.as_deref(), cfg!(windows).then_some("ShiftLeft"));
    }

    #[test]
    fn the_preview_keeps_one_size_and_is_drawn_pixel_for_pixel() {
        // The capture's picture for a width asked (`preview_pixels`, `preview_due`).
        let picture = |(w, h): (u32, u32), asked: usize| {
            let (w, h) = (w as usize, h as usize);
            let pw = asked.clamp(64.min(w), w);
            [pw, (h * pw / w).max(1)]
        };
        for source in [(1920, 1080), (2560, 1440), (1366, 768), (1280, 1024)] {
            for ppp in [1.0, 1.25, 1.5] {
                for height in (300..700).step_by(7) {
                    // 490 points high in a 1168 point wide area went back and forth before.
                    for width in [1168.0, height as f32 * 1.2] {
                        let rect = Rect::from_min_size(pos2(4.0, 60.0), vec2(width, height as f32));
                        let (_, first) = preview_canvas(rect, ppp, Some(source), None);
                        let shown = picture(source, first);
                        let (canvas, again) = preview_canvas(rect, ppp, Some(source), Some(shown));
                        assert_eq!(again, first, "{source:?} at {ppp} in {width}x{height}");
                        assert!(rect.expand(0.01).contains_rect(canvas), "{source:?} at {ppp} in {width}x{height}: {canvas:?}");
                        if shown[0] == first {
                            // Pixel for pixel, on whole pixels.
                            let px = canvas.size() * ppp;
                            assert!((px.x - shown[0] as f32).abs() < 0.01 && (px.y - shown[1] as f32).abs() < 0.01, "{px:?} for {shown:?}");
                            let min = canvas.min * ppp;
                            assert!((min.x - min.x.round()).abs() < 0.01 && (min.y - min.y.round()).abs() < 0.01, "{min:?}");
                        }
                    }
                }
            }
        }
        // A source smaller than the preview: scaled up to fill it.
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(1168.0, 490.0));
        let (canvas, asked) = preview_canvas(rect, 1.0, Some((640, 360)), Some([640, 360]));
        assert_eq!((asked, canvas.height()), (871, 490.0));
    }

    #[test]
    fn both_combinations_of_an_action_are_registered_once_each() {
        let _language = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        i18n::set(Language::English);
        let mut hotkeys = Hotkeys {
            record: Some("Ctrl+Alt+R".into()),
            pause: Some("Ctrl+Alt+P".into()),
            screenshot: None,
            mute_mic: None,
            push_to_talk: None,
            replay: None,
            save_replay: None,
            stream: None,
            toggle_overlay: None,
            toggle_chat: None,
            toggle_controls: None,
            second: Default::default(),
            scenes: Vec::new(),
        };
        hotkeys.second.record = Some("F9".into());
        hotkeys.push_to_talk = Some("F10".into());
        hotkeys.second.push_to_talk = Some("ControlLeft".into());
        // Given twice by hand: registered for the first action only.
        hotkeys.second.pause = Some("Ctrl+Alt+R".into());
        let (bindings, actions) = hotkey_bindings(&hotkeys);
        let seen: Vec<(&str, &str, &str)> = bindings.iter().map(|b| (b.id, b.description.as_str(), b.text.as_str())).collect();
        assert_eq!(
            seen,
            [
                ("record", "Start or stop recording", "Ctrl+Alt+R"),
                ("record-2", "Start or stop recording (2)", "F9"),
                ("pause", "Pause or resume recording", "Ctrl+Alt+P"),
                ("push-to-talk", "Push to talk", "F10"),
                ("push-to-talk-2", "Push to talk (2)", "ControlLeft"),
            ]
        );
        assert!(matches!(actions[..], [Action::ToggleRecording, Action::ToggleRecording, Action::TogglePause, Action::Talk(0, _), Action::Talk(1, _)]));
        i18n::set(Language::Spanish);
    }

    #[test]
    fn a_second_combination_is_added_and_moves_up_when_the_first_is_cleared() {
        let _language = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        let key = |key, pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE };
        let ctx = themed();
        let mut app = test_app();
        // + was clicked on the first row: its second combination waits for a key (row 8).
        app.settings = Some(SettingsDialog { draft: Config::default(), page: SettingsPage::Hotkeys, capturing: Some(HOTKEY_ACTIONS), shown_keys: [false; 2], source: None });
        settings_pass(&ctx, &mut app, Vec::new());
        settings_pass(&ctx, &mut app, vec![key(egui::Key::F9, true)]);
        let dialog = app.settings.as_ref().unwrap();
        assert_eq!((dialog.draft.hotkeys.record.as_deref(), dialog.draft.hotkeys.second.record.as_deref()), (Some("Ctrl+Alt+R"), Some("F9")));
        assert_eq!(dialog.capturing, None);
        // Pause's first combination given to Start / Stop's second: taken from Pause.
        app.settings.as_mut().unwrap().capturing = Some(HOTKEY_ACTIONS);
        settings_pass(&ctx, &mut app, Vec::new());
        let ctrl_alt = egui::Modifiers { alt: true, ctrl: true, ..Default::default() };
        settings_pass(&ctx, &mut app, vec![egui::Event::Key { key: egui::Key::P, physical_key: None, pressed: true, repeat: false, modifiers: ctrl_alt }]);
        let hotkeys = &app.settings.as_ref().unwrap().draft.hotkeys;
        assert_eq!((hotkeys.second.record.as_deref(), hotkeys.pause.as_deref()), (Some("Ctrl+Alt+P"), None));
        // The first cleared: the second moves up.
        app.settings.as_mut().unwrap().draft.hotkeys.record = None;
        settings_pass(&ctx, &mut app, Vec::new());
        let hotkeys = &app.settings.as_ref().unwrap().draft.hotkeys;
        assert_eq!((hotkeys.record.as_deref(), hotkeys.second.record.as_deref()), (Some("Ctrl+Alt+P"), None));
        // Adding one, then Escape: nothing changes.
        app.settings.as_mut().unwrap().capturing = Some(14);
        settings_pass(&ctx, &mut app, Vec::new());
        settings_pass(&ctx, &mut app, vec![key(egui::Key::Escape, true)]);
        let dialog = app.settings.as_ref().unwrap();
        assert_eq!((dialog.capturing, dialog.draft.hotkeys.second.push_to_talk.as_deref()), (None, None));
    }

    #[test]
    fn a_hotkey_set_for_one_action_is_taken_from_another() {
        // F9 was just set for the first action, and the second had it.
        let (mut a, mut b, mut c) = (Some("F9".to_owned()), Some("F9".to_owned()), None);
        take_from_others(&mut [&mut a, &mut b, &mut c], 0);
        assert_eq!((a.as_deref(), b, c), (Some("F9"), None, None));
    }

    #[test]
    fn the_tray_does_not_start_a_session_while_settings_is_open() {
        let _language = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        for command in [TrayCommand::ToggleRecording, TrayCommand::ToggleStream] {
            let mut app = test_app();
            app.settings = Some(SettingsDialog { draft: Config::default(), page: SettingsPage::General, capturing: None, shown_keys: [false; 2], source: None });
            app.tray_commands.lock().unwrap().push(command);
            app.poll(&egui::Context::default());
            let status = app.status.as_ref().expect("a status");
            assert!(status.text.contains("ajustes"), "{command:?} status: {}", status.text);
            assert!(matches!(app.rec, RecState::Idle));
            assert_eq!(app.confirm, None);
        }
    }

    #[test]
    fn start_and_stop_streaming_ask_first_only_when_set_to() {
        let mut config = Config::default();
        assert_eq!(stream_confirmation(false, &config), None, "starting goes live at once by default");
        assert_eq!(stream_confirmation(true, &config), Some(Confirm::StopStream), "stopping asks by default");
        (config.confirm_stream_start, config.confirm_stream_stop) = (true, false);
        assert_eq!(stream_confirmation(false, &config), Some(Confirm::StartStream));
        assert_eq!(stream_confirmation(true, &config), None);
        // From the tray, with starting set to ask: the question opens and nothing starts.
        let mut app = test_app();
        app.config.confirm_stream_start = true;
        app.tray_commands.lock().unwrap().push(TrayCommand::ToggleStream);
        app.poll(&egui::Context::default());
        assert_eq!(app.confirm, Some(Confirm::StartStream));
        assert!(matches!(app.rec, RecState::Idle));
    }

    #[test]
    fn escape_cancels_the_stream_question() {
        let mut app = test_app();
        app.confirm = Some(Confirm::StopStream);
        let ctx = themed();
        let pass = |app: &mut App, events: Vec<egui::Event>| {
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1280.0, 720.0))), events, ..Default::default() };
            let mut output = ctx.run_ui(input, |ui| app.confirm_dialog(ui.ctx()));
            output.textures_delta.clear(); // no renderer
        };
        pass(&mut app, Vec::new());
        assert_eq!(app.confirm, Some(Confirm::StopStream), "stays open until answered");
        let escape = egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
        pass(&mut app, vec![escape]);
        assert_eq!(app.confirm, None);
    }

    fn profile(quality: Quality, stream: Option<&StreamConfig>) -> EncodingProfile {
        EncodingProfile {
            quality,
            bitrate_override: stream.map(|s| s.video_bitrate_kbps * 1000),
            cbr: stream.is_some_and(|s| s.rate_control == RateControl::Cbr),
            keyframe_secs: stream.map_or(2, |s| s.keyframe_interval_secs),
            audio_bitrate: stream.map_or(192_000, StreamConfig::audio_bitrate_bps),
            vod_audio: false,
            fps: 60,
            codec: VideoCodec::H264,
            stream_settings: stream.is_some(),
        }
    }

    #[test]
    fn a_stream_does_not_join_a_recording_encoded_for_files() {
        let stream = StreamConfig::default(); // 4500 kbps CBR, keyframe every 2 s
        let hd = (1920, 1080);
        // Started by Start Recording at High quality: VBR at 28 Mbps.
        let conflict = stream_conflict(&profile(Quality::High, None), hd, &stream).expect("28 Mbps VBR must not reach the server");
        assert_eq!(conflict, StreamConflict { video_kbps: 28_000, cbr: false, keyframe_secs: 2, codec: VideoCodec::H264, no_vod_audio: false });
        // Even at a low bitrate, VBR where the stream asks for CBR.
        assert!(stream_conflict(&profile(Quality::Low, None), (1280, 720), &stream).is_some());
        // A VBR stream setting takes a recording within its bitrate, but not one far above it.
        let vbr = StreamConfig { rate_control: RateControl::Vbr, video_bitrate_kbps: 8000, ..StreamConfig::default() };
        assert_eq!(stream_conflict(&profile(Quality::Low, None), (1280, 720), &vbr), None, "5 Mbps VBR (the floor at 60 FPS)");
        assert!(stream_conflict(&profile(Quality::Medium, None), hd, &vbr).is_some(), "15 Mbps");
        // Keyframes further apart than ingest servers take.
        let far = EncodingProfile { keyframe_secs: 8, ..profile(Quality::Low, None) };
        assert!(stream_conflict(&far, (1280, 720), &vbr).is_some());
        // Started for a stream, or with "record with the stream's settings": always fits.
        assert_eq!(stream_conflict(&profile(Quality::High, Some(&stream)), hd, &stream), None);
        // A recording in HEVC or AV1 never: FLV carries H.264 only, whatever the bitrate.
        for codec in [VideoCodec::Hevc, VideoCodec::Av1] {
            let hevc = EncodingProfile { codec, ..profile(Quality::Low, Some(&stream)) };
            assert_eq!(stream_conflict(&hevc, hd, &stream).map(|c| c.codec), Some(codec));
        }
    }

    #[test]
    fn the_stream_metadata_follows_the_encoder_that_runs() {
        let stream = StreamConfig { video_bitrate_kbps: 6000, audio_bitrate_kbps: 128, ..StreamConfig::default() };
        let p = profile(Quality::High, Some(&stream));
        if cfg!(windows) {
            assert_eq!(p.video_bitrate((1920, 1080)) / 1000, 6000);
        }
        assert_eq!(p.audio_bitrate / 1000, 128);
        assert_eq!(profile(Quality::Medium, None).video_bitrate((1920, 1080)) / 1000, 15_000);
    }

    #[test]
    fn a_recording_bitrate_of_its_own_is_used_unless_the_stream_settings_are() {
        let mut config = Config::default();
        assert_eq!(recording_bitrate(&config, false), None, "the quality's bitrate");
        config.recording_bitrate_kbps = Some(30_000);
        assert_eq!(recording_bitrate(&config, false), Some(30_000_000));
        assert_eq!(recording_bitrate(&config, true), Some(config.stream.video_bitrate_kbps * 1000), "the stream's settings win");
        let custom = EncodingProfile { bitrate_override: recording_bitrate(&config, false), ..profile(Quality::Low, None) };
        assert_eq!(custom.video_bitrate((1366, 768)), 30_000_000);
        assert_eq!(profile(Quality::High, None).video_bitrate((1366, 768)), 16_797_000, "1366 x 768 at 60 FPS");
    }

    #[test]
    fn apply_settings_copies_custom_recording_bitrate() {
        let mut app = test_app();
        let mut draft = app.config.clone();
        draft.recording_bitrate_kbps = Some(18_500);
        app.apply_settings(draft);
        assert_eq!(app.config.recording_bitrate_kbps, Some(18_500));
    }

    #[test]
    fn free_space_is_shown_readably_with_warning_levels() {
        assert_eq!(format_bytes(45_419_644_928), "42.3 GB");
        assert_eq!(format_bytes(512 * 1024 * 1024), "512 MB");
        assert_eq!(format_bytes(1_319_413_953_331), "1.2 TB");
        assert_eq!(disk_level(42 * GIB), DiskLevel::Ok);
        assert_eq!(disk_level(4 * GIB), DiskLevel::Low);
        assert_eq!(disk_level(GIB - 1), DiskLevel::Critical);
        assert!((output_fps(599, Duration::from_millis(10_000)) - 59.9).abs() < 1e-9);
    }

    #[test]
    fn talking_into_a_muted_mic_warns_after_a_moment_and_for_a_while() {
        let t0 = Instant::now();
        let at = |ms| t0 + Duration::from_millis(ms);
        let mut talk = TalkWhileMuted::default();
        // A cough is not talking.
        assert!(!talk.update(true, 0.2, at(0)));
        assert!(!talk.update(true, 0.0, at(500)));
        // Speech held for 300 ms, short pauses between words included.
        assert!(!talk.update(true, 0.1, at(1000)));
        assert!(!talk.update(true, 0.01, at(1150)), "a pause between words");
        assert!(talk.update(true, 0.1, at(1300)));
        // Shown about 2 s after the voice stops, then gone.
        assert!(talk.update(true, 0.0, at(2500)));
        assert!(!talk.update(true, 0.0, at(3400)));
        // Quiet room noise below -30 dB never warns.
        let mut quiet = TalkWhileMuted::default();
        assert!((0..20).all(|n| !quiet.update(true, 0.02, at(n * 100))));
        // Unmuted (or waiting for push-to-talk, or nothing recorded): no warning, at once.
        let mut talk = TalkWhileMuted::default();
        talk.update(true, 0.5, at(0));
        assert!(talk.update(true, 0.5, at(400)));
        assert!(!talk.update(false, 0.5, at(450)));
    }

    #[test]
    fn the_mic_warning_needs_a_manual_mute_and_a_session() {
        let mut app = test_app();
        app.config.mic_muted = true;
        // No session and no microphone: nothing to watch, whatever the input says.
        app.update_telemetry();
        assert!(!app.telemetry.mic_warning);
        // Waiting for push-to-talk counts as meant to be silent.
        app.push_to_talk = true;
        assert!(app.mic_waiting_to_talk());
        app.update_telemetry();
        assert!(!app.telemetry.mic_warning);
    }

    #[test]
    fn a_missing_tray_keeps_the_minimized_window_on_the_taskbar() {
        let ctx = themed();
        let mut app = test_app();
        app.config.minimize_to_tray = true;
        let mut input = egui::RawInput::default();
        input.viewports.get_mut(&egui::ViewportId::ROOT).unwrap().minimized = Some(true);
        let mut output = ctx.run_ui(input, |ui| app.poll(ui.ctx()));
        output.textures_delta.clear(); // No renderer in this test.
        assert!(!app.hidden, "without a tray icon, minimizing must keep the taskbar button");
    }

    #[test]
    fn turning_off_minimize_to_tray_restores_a_hidden_taskbar_button() {
        let ctx = themed();
        let mut app = test_app();
        app.config.minimize_to_tray = false;
        app.hidden = true;
        let mut input = egui::RawInput::default();
        input.viewports.get_mut(&egui::ViewportId::ROOT).unwrap().minimized = Some(true);
        let mut output = ctx.run_ui(input, |ui| app.poll(ui.ctx()));
        output.textures_delta.clear(); // No renderer in this test.
        assert!(!app.hidden, "the taskbar button stays hidden after the option is turned off");
    }

    #[test]
    fn outputs_named_in_the_same_second_get_different_names() {
        let dir = std::env::temp_dir().join(format!("mirilla-names-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let name = |n: &str| dir.join(n);
        let mut named = HashSet::new();
        assert_eq!(unused_name(&dir, "Replay 1", "mp4", &mut named), name("Replay 1.mp4"));
        // The first is still being written in the background: its name is taken anyway.
        assert_eq!(unused_name(&dir, "Replay 1", "mp4", &mut named), name("Replay 1 (2).mp4"));
        // Files from another run.
        std::fs::write(name("Replay 1.mp4"), b"").unwrap();
        std::fs::write(name("Replay 1 (2).mp4"), b"").unwrap();
        assert_eq!(unused_name(&dir, "Replay 1", "mp4", &mut HashSet::new()), name("Replay 1 (3).mp4"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_typed_recording_path_must_be_absolute() {
        let previous = Config::default().output_dir;
        assert_eq!(typed_output_dir(PathBuf::new(), &previous), previous);
        assert_eq!(typed_output_dir(PathBuf::from("Videos"), &previous), previous);
        let typed = std::env::temp_dir().join("recordings");
        assert_eq!(typed_output_dir(typed.clone(), &previous), typed);
    }

    #[test]
    fn mute_silences_regardless_of_volume() {
        assert_eq!(channel_gain(1.0, true), 0.0);
        assert_eq!(channel_gain(0.5, true), 0.0);
    }

    #[test]
    fn no_preview_pictures_for_a_window_that_is_not_shown() {
        let just = Duration::from_millis(200);
        assert!(!preview_hidden(Some(true), just));
        assert!(!preview_hidden(None, just), "Wayland: drawn recently, so shown");
        assert!(preview_hidden(Some(false), just), "minimized");
        assert!(preview_hidden(None, Duration::from_secs(4)), "Wayland: no frames asked for");
        assert!(!preview_hidden(None, Duration::from_millis(1500)), "an idle window draws once a second");
    }

    #[test]
    fn a_silent_idle_window_repaints_rarely() {
        let fast = Duration::from_millis(66);
        assert_eq!(repaint_interval(false, &[0.0, 0.0, 0.0]), Duration::from_secs(1));
        assert_eq!(repaint_interval(false, &[0.0, 0.2, 0.0]), fast, "a meter is moving");
        assert_eq!(repaint_interval(false, &[0.002, 0.0, 0.0]), fast, "a meter is still falling");
        assert_eq!(repaint_interval(true, &[0.0; 3]), Duration::from_millis(250), "the recording timer counts whole seconds");
        assert_eq!(repaint_interval(true, &[0.2, 0.0, 0.0]), fast, "a meter moves while recording");
    }

    #[test]
    fn the_volume_slider_moves_only_when_dragged_by_its_handle() {
        let ctx = themed();
        let mut time = 0.0;
        let mut volume = 1.0;
        // One frame with these events; returns where the slider is.
        let mut frame = |events: Vec<egui::Event>, volume: &mut f32| {
            time += 0.05;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(400.0, 100.0))),
                time: Some(time),
                events,
                ..Default::default()
            };
            let (mut rect, mut radius) = (Rect::NOTHING, 0.0);
            let mut output = ctx.run_ui(input, |ui| {
                widgets::volume_slider(ui, volume, false, 200.0, "volume");
                (rect, radius) = (ui.min_rect(), widgets::handle_radius(ui));
            });
            output.textures_delta.clear(); // no renderer
            // Where the handle is drawn.
            let handle = output.shapes.iter().find_map(|c| match &c.shape {
                egui::Shape::Circle(circle) => Some(circle.center.x),
                _ => None,
            });
            (rect.shrink2(vec2(radius, 0.0)), handle.unwrap_or(f32::NAN))
        };
        fn button(pos: egui::Pos2, pressed: bool) -> egui::Event {
            egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }
        }
        fn click(frame: &mut impl FnMut(Vec<egui::Event>, &mut f32) -> (Rect, f32), pos: egui::Pos2, volume: &mut f32) {
            frame(vec![egui::Event::PointerMoved(pos)], volume);
            frame(vec![button(pos, true)], volume);
            frame(vec![button(pos, false)], volume);
        }

        let (rect, at_100) = frame(vec![], &mut volume);
        assert!((at_100 - rect.center().x).abs() < 0.5, "100 % is drawn in the middle");
        // A click on the rail beside the handle changes nothing, not even for a frame while held.
        let beside = pos2(rect.left() + rect.width() * 0.85, rect.center().y);
        frame(vec![egui::Event::PointerMoved(beside)], &mut volume);
        for (events, when) in [(vec![button(beside, true)], "pressed"), (vec![], "held"), (vec![button(beside, false)], "released")] {
            let (_, drawn) = frame(events, &mut volume);
            assert_eq!(volume, 1.0, "{when} beside the handle");
            assert_eq!(drawn, at_100, "{when} beside the handle, the handle is drawn where it was");
        }

        // Taken a little right of its center and dragged 50 points: it moves 50 points, no jump.
        let handle = rect.center() + vec2(3.0, 0.0);
        frame(vec![egui::Event::PointerMoved(handle)], &mut volume);
        frame(vec![button(handle, true)], &mut volume);
        frame(vec![egui::Event::PointerMoved(handle + vec2(20.0, 0.0))], &mut volume);
        frame(vec![egui::Event::PointerMoved(handle + vec2(50.0, 0.0))], &mut volume);
        frame(vec![button(handle + vec2(50.0, 0.0), false)], &mut volume);
        let track = rect.width();
        let dragged = 1.0 + 50.0 / track * MAX_VOLUME;
        assert!((volume - dragged).abs() < 0.01, "dragged to {volume}, expected {dragged}");

        // Pressed beside the handle and dragged: nothing either.
        let start = pos2(rect.left() + rect.width() * 0.1, rect.center().y);
        frame(vec![egui::Event::PointerMoved(start)], &mut volume);
        frame(vec![button(start, true)], &mut volume);
        frame(vec![egui::Event::PointerMoved(start + vec2(40.0, 0.0))], &mut volume);
        frame(vec![button(start + vec2(40.0, 0.0), false)], &mut volume);
        assert!((volume - dragged).abs() < 0.01, "a drag from beside the handle moved it to {volume}");

        // A double click anywhere on it goes back to 100 %.
        click(&mut frame, start, &mut volume);
        click(&mut frame, start, &mut volume);
        assert_eq!(volume, 1.0, "a double click goes back to 100 %");

        // Reached with Tab, the right arrow steps it up.
        let key = |key| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
        let right = key(egui::Key::ArrowRight);
        frame(vec![key(egui::Key::Tab)], &mut volume);
        frame(vec![right.clone()], &mut volume);
        frame(vec![right], &mut volume);
        assert!((volume - 1.1).abs() < 1e-4, "two steps up: {volume}");
        let left = key(egui::Key::ArrowLeft);
        frame(vec![left.clone()], &mut volume);
        frame(vec![left], &mut volume);
        assert_eq!(volume, 1.0, "two steps down again: exactly 100 %");
    }

    #[test]
    fn volume_uses_a_squared_curve() {
        assert_eq!(channel_gain(1.0, false), 1.0);
        assert_eq!(channel_gain(0.5, false), 0.25);
        assert_eq!(channel_gain(0.0, false), 0.0);
        // The slider's end boosts a quiet source by 12 dB.
        assert!((20.0 * channel_gain(MAX_VOLUME, false).log10() - 12.04).abs() < 0.01);
    }

    #[test]
    fn files_are_named_after_the_local_time() {
        assert_eq!(time_stamp([2026, 1, 2, 3, 4, 5]), "2026-01-02 03-04-05");
        assert_eq!(time_stamp([2026, 12, 31, 23, 59, 59]), "2026-12-31 23-59-59");
        let [year, month, day, hour, minute, second] = crate::platform::sys::local_time();
        assert!(year >= 2026, "{year}");
        assert!((1..=12).contains(&month) && (1..=31).contains(&day), "{month}-{day}");
        assert!(hour < 24 && minute < 60 && second <= 60, "{hour}:{minute}:{second}");
    }

    #[test]
    fn a_chosen_device_that_is_not_connected_stays_chosen() {
        let mut app = test_app();
        app.config.mic_device = Some("usb-mic".into());
        app.refresh_devices();
        assert_eq!(app.config.mic_device.as_deref(), Some("usb-mic"), "the choice was forgotten");
        assert_eq!(app.channel(InputKind::Microphone).1, None, "the default microphone is used meanwhile");
        // Plugged in again.
        app.mic_devices.push(Device { id: "usb-mic".into(), name: "USB".into() });
        assert_eq!(app.channel(InputKind::Microphone).1.as_deref(), Some("usb-mic"));
    }

    #[test]
    fn connecting_twitch_saves_the_account_and_losing_it_asks_again() {
        use crate::twitch::{SignIn, TwitchEvent, TwitchWorker};
        let _language = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        let mut app = test_app();
        let (worker, says) = TwitchWorker::pretend();
        app.twitch_sign_in = Some(worker);
        app.settings = Some(SettingsDialog { draft: Config::default(), page: SettingsPage::Stream, capturing: None, shown_keys: [false; 2], source: None });
        let code = |app: &App| app.twitch_state.sign_in.clone();
        says.send(TwitchEvent::AuthCode { user_code: "ABCD".into(), page: "p".into() }).unwrap();
        app.poll_twitch();
        assert_eq!(code(&app), SignIn::Waiting { code: "ABCD".into(), page: "p".into() });
        assert!(app.twitch_sign_in.is_some(), "still waiting for the user");
        says.send(TwitchEvent::AuthReady { login: "sol".into(), user_id: "7".into(), access_token: "a".into(), refresh_token: "r".into() }).unwrap();
        app.poll_twitch();
        assert!(app.twitch_sign_in.is_none() && code(&app) == SignIn::Idle);
        assert!(app.config.twitch.has_credentials());
        assert_eq!(app.settings.as_ref().unwrap().draft.twitch, app.config.twitch, "closing Settings must not undo it");

        let (worker, says) = TwitchWorker::pretend();
        app.twitch_worker = Some(worker);
        says.send(TwitchEvent::Renewed { access_token: "b".into(), refresh_token: "s".into() }).unwrap();
        app.poll_twitch();
        assert_eq!((app.config.twitch.access_token.as_str(), app.config.twitch.login.as_str()), ("b", "sol"));
        says.send(TwitchEvent::SignedOut).unwrap();
        app.poll_twitch();
        assert!(app.twitch_worker.is_none() && !app.config.twitch.has_credentials());
        assert!(matches!(code(&app), SignIn::Failed(_)));
    }

    #[test]
    fn a_silent_camera_is_opened_again_before_giving_up() {
        let _language = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        let mut app = test_app();
        app.config.camera = Some(CameraConfig { device: "none".into(), name: "none".into(), place: Place::default() });
        // A camera that runs until it is removed, without sending a picture.
        app.camera = Some(Camera::start_with(
            |shared: &crate::camera::CameraShared, _| {
                while !shared.stopped() {
                    thread::sleep(Duration::from_millis(1));
                }
                Ok(())
            },
            true,
            None,
        ));
        let ago = || Instant::now().checked_sub(Duration::from_secs(4)).unwrap();
        *app.camera.as_ref().unwrap().shared.last.lock().unwrap() = Some(ago());
        let ctx = egui::Context::default();
        app.watch_camera(&ctx);
        app.camera_ended();
        assert_eq!(app.camera.as_ref().unwrap().tries, 1);
        assert!(app.status.is_none(), "failing once is not the end yet");

        // It could not be opened again: once it has ended, a while later it is tried once more.
        for expected in [2, 3] {
            let at = Instant::now();
            while !app.camera.as_ref().unwrap().shared.ended() && at.elapsed() < Duration::from_secs(5) {
                thread::sleep(Duration::from_millis(5));
            }
            app.camera.as_mut().unwrap().started = ago();
            app.watch_camera(&ctx);
            app.camera_ended();
            assert_eq!(app.camera.as_ref().unwrap().tries, expected);
            assert!(app.status.is_none(), "still trying ({expected})");
        }

        let at = Instant::now();
        while !app.camera.as_ref().unwrap().shared.ended() && at.elapsed() < Duration::from_secs(5) {
            thread::sleep(Duration::from_millis(5));
        }
        app.watch_camera(&ctx);
        app.camera_ended();
        assert!(app.camera_ended_shown, "the user is not told");
        assert!(app.status.as_ref().is_some_and(|s| s.error), "no error is shown");
        // Nothing more is tried.
        app.watch_camera(&ctx);
        app.camera_ended();
        assert_eq!(app.camera.as_ref().unwrap().tries, 3);
    }

    #[test]
    fn un_cuadro_perdido_no_alcanza_para_avisar() {
        // 39 cuadros en 8 minutos: uno cada 10 segundos.
        assert!(!too_many_lost(1, 60));
        assert!(!too_many_lost(6, 60) && too_many_lost(7, 60), "a 60 fps: el 1 % de 10 s");
        assert!(!too_many_lost(3, 30) && too_many_lost(4, 30), "a 30 fps: el mínimo de 3");
    }
}
