//! Los dos momentos (preparar, y grabar o transmitir) y la ventanita: la tirita con el tiempo y la
//! campanita, los controles y el chat, con las medidas de `docs/maqueta.html`.
//!
//! Al empezar, la ventana de Mirilla se achica hasta ser la ventanita: queda encima del juego sin
//! sacarle el foco (`WS_EX_NOACTIVATE`) y fuera de la captura (`WDA_EXCLUDEFROMCAPTURE`). Cada parte
//! es una tarjeta suelta; entre una y otra no hay ventana (`sys::place_overlay`), así que ahí los
//! clics le llegan al juego. La tirita no se mueve cuando se abre o se cierra algo.

use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, Color32, FontId, Rect, RichText, Sense, Stroke, StrokeKind, Vec2, pos2, vec2};

use super::icons::{Icon, paint_bell, paint_heart, paint_icon};
use super::main_ui::clock;
use super::theme::*;
use crate::i18n::tr;

// Las medidas de la maqueta, en sus píxeles.
const STRIP: f32 = 44.0;
const GAP: f32 = 8.0;
const PANEL: f32 = 420.0;
const MARGIN: f32 = 32.0;
/// La zona de los controles sin señales, y lo que suma cada una.
const TIME_ZONE: f32 = 144.0;
const SIGN: f32 = 30.0;
const CHAT_ZONE: f32 = 90.0;
const CONTROLS: f32 = 142.0;
const NOTICE: f32 = 40.0;
const MESSAGE: f32 = 66.0;
/// Lo que baja el chat cuando hay una alerta arriba.
const ALERT_HEIGHT: f32 = 60.0;
const MESSAGES: usize = 4;
/// Segundos sin el puntero encima hasta que los controles se cierran solos.
const IDLE: f64 = 5.0;
/// Las escenas que se ven juntas en la lista, y lo que ocupa cada renglón de dos.
const CELLS: usize = 6;
const CELL: f32 = 52.0;
/// Lo que tarda la campanita en quedarse quieta.
const SWING: Duration = Duration::from_millis(650);
/// Aviso compacto de chat (1 línea) cuando llega un mensaje con el chat cerrado.
const TOAST_WIDTH: f32 = 270.0;
const TOAST_HEIGHT: f32 = 36.0;
const TOAST_SHOW: Duration = Duration::from_secs(4);
const TOAST_COOLDOWN: Duration = Duration::from_secs(8);

/// Aviso breve de 1 línea para un mensaje nuevo de chat con el panel cerrado.
#[derive(Clone, Debug)]
pub(super) struct ChatToast {
    pub text: String,
    pub until: Instant,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum OverlayMode {
    #[default]
    Prepare,
    /// La ventanita, encima del juego.
    Bar,
    /// Full window opened during a live/recording session without cutting it.
    ExpandedInSession,
}

/// Saved prepare-mode window geometry, restored when returning to the full window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct PrepareGeometry {
    pub pos: Option<egui::Pos2>,
    pub size: Vec2,
    pub maximized: bool,
}

/// Lo que anda mal: cada cosa es una señal en la tirita, del lado de los controles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Signs {
    pub mic_muted: bool,
    pub paused: bool,
    /// La placa o el procesador no llegan a armar todos los cuadros.
    pub load: bool,
    /// La conexión no llega a mandarlos, o se cortó.
    pub network: bool,
    pub low_disk: bool,
}

impl Signs {
    fn icons(self) -> impl Iterator<Item = Icon> {
        [
            (self.mic_muted, Icon::SignMic),
            (self.paused, Icon::SignPause),
            (self.load, Icon::SignLoad),
            (self.network, Icon::SignNetwork),
            (self.low_disk, Icon::SignDisk),
        ]
        .into_iter()
        .filter(|(on, _)| *on)
        .map(|(_, icon)| icon)
    }

    fn count(self) -> usize {
        self.icons().count()
    }

    fn summary(self) -> String {
        let all = [
            (self.mic_muted, tr!("micrófono silenciado", "microphone muted")),
            (self.paused, tr!("grabación en pausa", "recording paused")),
            (self.load, tr!("placa al límite", "graphics card at its limit")),
            (self.network, tr!("problemas de conexión", "connection trouble")),
            (self.low_disk, tr!("poco lugar en el disco", "low disk space")),
        ];
        let on: Vec<&str> = all.into_iter().filter(|(on, _)| *on).map(|(_, text)| text).collect();
        on.join(", ")
    }
}

/// What the user asked for from the floating bar's buttons during this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OverlayAction {
    Stop,
    TogglePause,
    ToggleMicMute,
    Screenshot,
    SwitchScene(usize),
    Expand,
    /// Conectar la cuenta de Twitch, desde el chat vacío.
    ConnectChat,
}

/// State of the floating bar and session view transitions.
#[derive(Debug, Default)]
pub(super) struct OverlayState {
    pub controls_open: bool,
    pub chat_open: bool,
    /// La lista de escenas, adentro de los controles, y qué página de ella.
    pub scenes_open: bool,
    pub scenes_page: usize,
    /// «¿Terminar la transmisión?», adentro de los controles.
    pub asking_to_end: bool,
    pub unread_chat: u32,
    /// Windows muestra animaciones.
    pub animated: bool,
    /// Cuándo empezó a moverse la campanita.
    pub swing: Option<Instant>,
    /// Aviso compacto de chat visible (dura 4 s) y enfriamiento mínimo de 8 s antes del próximo.
    pub toast: Option<ChatToast>,
    pub toast_cooldown_until: Option<Instant>,
    /// True when the user asked to see the full window without ending the session.
    pub expanded_during_session: bool,
    /// Whether Windows allowed hiding the window from screen captures.
    /// Defaults to `true` until checked before collapsing.
    pub capture_hidden_ok: bool,
    /// True if an exclusive fullscreen game was detected before starting.
    pub fullscreen_warning: bool,
    /// Message shown when expanding/Settings is blocked because the window cannot be hidden.
    pub blocked_notice: Option<String>,
    /// El aviso que se cerró con la «×»: no vuelve hasta que sea otro.
    pub closed_notice: Option<String>,
    /// Saved prepare window size/position.
    pub saved_prepare: Option<PrepareGeometry>,
    /// Last mode applied to the OS viewport so commands are only sent on transitions.
    pub applied_mode: OverlayMode,
    /// Desde cuándo los controles están abiertos sin el puntero encima, en la hora de egui.
    pub idle_since: Option<f64>,
    /// La pantalla en la que está la ventanita, en píxeles, y cuántos mide uno de la maqueta.
    pub monitor: Option<[i32; 4]>,
    pub unit: f32,
    /// Dónde está la tirita, de 0 a 1 en cada sentido.
    pub place: [f32; 2],
    /// Lo último que se le pidió a Windows.
    pub applied: Option<Shape>,
    /// De dónde se la agarró para arrastrarla, desde la esquina de la tirita, en píxeles.
    pub grab: Option<[i32; 2]>,
    /// Lo que la prueba de dibujo hace de cuenta que está pasando.
    #[cfg(test)]
    pub pretend: Option<super::main_ui::Moment>,
}

/// Dónde va cada parte de la ventanita, en píxeles. La ventana, en la pantalla; lo demás, en ella.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Shape {
    pub window: [i32; 4],
    pub strip: Rect,
    pub controls: Option<Rect>,
    pub chat: Option<Rect>,
    pub toast: Option<Rect>,
    /// Las partes se abren para abajo de la tirita.
    pub down: bool,
    pub radius: f32,
}

impl Shape {
    pub fn parts(&self) -> impl Iterator<Item = Rect> {
        [Some(self.strip), self.controls, self.chat, self.toast].into_iter().flatten()
    }
}

impl OverlayState {
    pub(super) fn new(place: [f32; 2]) -> Self {
        Self { capture_hidden_ok: true, animated: true, unit: 1.0, place: place.map(|v| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 }), ..Self::default() }
    }

    fn close_all(&mut self) {
        (self.controls_open, self.chat_open, self.scenes_open, self.asking_to_end) = (false, false, false, false);
        (self.unread_chat, self.swing, self.expanded_during_session) = (0, None, false);
        (self.toast, self.toast_cooldown_until) = (None, None);
        (self.blocked_notice, self.closed_notice, self.grab) = (None, None, None);
    }

    /// Always starts as the strip alone.
    pub(super) fn on_session_start(&mut self) {
        self.close_all();
    }

    pub(super) fn on_session_end(&mut self) {
        self.close_all();
    }

    pub(super) fn toggle_controls(&mut self) {
        self.controls_open = !self.controls_open;
        (self.scenes_open, self.asking_to_end) = (false, false);
    }

    /// Cierra los controles que quedaron abiertos sin el puntero encima. El chat no: abierto sirve
    /// para ver quién escribe.
    pub(super) fn close_idle_controls(&mut self, pointed: bool, now: f64) {
        if !self.controls_open || pointed {
            self.idle_since = None;
        } else if now - *self.idle_since.get_or_insert(now) >= IDLE {
            self.idle_since = None;
            self.toggle_controls();
        }
    }

    pub(super) fn toggle_chat(&mut self, streaming: bool) {
        self.scenes_open = false;
        self.chat_open = streaming && !self.chat_open;
        if self.chat_open {
            self.unread_chat = 0;
            self.toast = None;
        }
    }

    /// Llegó un mensaje: con el chat cerrado, suma uno a la campanita, la mueve y, si no está en
    /// enfriamiento, asoma el aviso compacto de 1 línea durante 4 s.
    pub(super) fn message_arrived(&mut self, user: &str, text: &str) {
        self.message_arrived_at(user, text, Instant::now());
    }

    pub(super) fn message_arrived_at(&mut self, user: &str, text: &str, now: Instant) {
        if !self.chat_open {
            self.unread_chat = self.unread_chat.saturating_add(1);
            // Con las animaciones de Windows apagadas, solo cambia el número.
            self.swing = self.animated.then_some(now);
            let cooling = self.toast_cooldown_until.is_some_and(|until| now < until);
            if self.toast.is_none() && !cooling && (!user.is_empty() || !text.is_empty()) {
                let line = if user.is_empty() { text.to_owned() } else { format!("{user}: {text}") };
                self.toast = Some(ChatToast { text: line, until: now + TOAST_SHOW });
            }
        }
    }

    /// Expira el aviso compacto de chat a los 4 s y deja una pausa mínima de 8 s antes del
    /// siguiente. Devuelve cuánto falta si sigue visible.
    pub(super) fn tick_toast(&mut self, now: Instant) -> Option<Duration> {
        if self.chat_open {
            self.toast = None;
            return None;
        }
        let toast = self.toast.as_ref()?;
        if now >= toast.until {
            self.toast = None;
            self.toast_cooldown_until = Some(now + TOAST_COOLDOWN);
            None
        } else {
            Some(toast.until.saturating_duration_since(now))
        }
    }

    /// Tries to expand to the full window during a session. Refused if Windows could not hide the
    /// window from screen captures (so stream keys and settings are never exposed).
    pub(super) fn try_expand(&mut self) -> bool {
        if !self.capture_hidden_ok {
            let text = tr!("Windows no puede ocultarla: se abre al terminar", "Windows cannot hide it: it opens when you finish");
            self.blocked_notice = Some(text.to_owned());
            (self.closed_notice, self.controls_open) = (None, true);
            return false;
        }
        self.blocked_notice = None;
        self.expanded_during_session = true;
        true
    }

    pub(super) fn collapse_to_bar(&mut self) {
        self.expanded_during_session = false;
    }

    pub(super) fn mode(&self, session_active: bool) -> OverlayMode {
        if !session_active {
            OverlayMode::Prepare
        } else if self.expanded_during_session && self.capture_hidden_ok {
            OverlayMode::ExpandedInSession
        } else {
            OverlayMode::Bar
        }
    }

    /// Cuántos píxeles mide uno de la maqueta en una pantalla de `width` píxeles con la escala
    /// `scale` de Windows. En las chicas no se achica con ellas: tiene que poder tocarse.
    pub(super) fn unit_for(width: i32, scale: f32) -> f32 {
        (width as f32 / scale / 1920.0).clamp(0.762, 1.5) * scale
    }

    /// Dónde va cada parte, con lo que está abierto ahora.
    pub(super) fn shape(&self, view: &BarView<'_>) -> Shape {
        let [left, top, right, bottom] = self.monitor.unwrap_or([0, 0, 1920, 1080]).map(|v| v as f32);
        let u = self.unit.max(0.1);
        let px = |v: f32| (v * u).round();
        let strip_size = vec2(px(TIME_ZONE + SIGN * view.signs.count() as f32 + if view.streaming { CHAT_ZONE } else { 0.0 }), px(STRIP));
        let margin = px(MARGIN).min(((right - left - px(PANEL)) / 2.0).max(px(12.0)));
        let free = (vec2(right - left, bottom - top) - strip_size - Vec2::splat(2.0 * margin)).max(Vec2::ZERO);
        let strip = pos2((left + margin + self.place[0] * free.x).round(), (top + margin + self.place[1] * free.y).round());
        let down = self.place[1] <= 0.5;

        let controls = self.controls_open.then(|| px(CONTROLS + self.notice(view).map_or(0.0, |_| NOTICE) + self.list_height(view)));
        let room = if down { bottom - margin - strip.y - strip_size.y } else { strip.y - top - margin };
        let taken = px(GAP) + controls.map_or(0.0, |h| h + px(GAP)) + px(12.0);
        let fit = (((room - taken) / px(MESSAGE)).floor() as usize).clamp(1, MESSAGES);
        // Con una alerta, lugar para un mensaje por lo menos: si no, no entra ninguno.
        let alert = if view.current_alert.is_some() { ALERT_HEIGHT } else { 0.0 };
        let chat = (view.streaming && self.chat_open).then(|| px((MESSAGE * fit as f32 + 12.0).max(MESSAGE + 12.0 + alert)));

        // Cada parte se alinea con el lado más cercano, sin salirse de la pantalla.
        let wanted = if self.place[0] > 0.5 { strip.x + strip_size.x - px(PANEL) } else { strip.x };
        let x = wanted.min(right - margin - px(PANEL)).max(left + margin);
        let mut y = if down { strip.y + strip_size.y } else { strip.y };
        let mut place = |height: Option<f32>| {
            height.map(|h| {
                if !down {
                    y -= px(GAP) + h;
                    return Rect::from_min_size(pos2(x, y), vec2(px(PANEL), h));
                }
                let rect = Rect::from_min_size(pos2(x, y + px(GAP)), vec2(px(PANEL), h));
                y = rect.bottom();
                rect
            })
        };
        let (controls, chat) = (place(controls), place(chat));
        let toast = (view.streaming && !self.chat_open && self.toast.is_some()).then(|| {
            let tw = px(TOAST_WIDTH);
            let th = px(TOAST_HEIGHT);
            let wanted = if self.place[0] > 0.5 { strip.x + strip_size.x - tw } else { strip.x };
            let tx = wanted.min(right - margin - tw).max(left + margin);
            if !down {
                y -= px(GAP) + th;
                Rect::from_min_size(pos2(tx, y), vec2(tw, th))
            } else {
                let rect = Rect::from_min_size(pos2(tx, y + px(GAP)), vec2(tw, th));
                y = rect.bottom();
                rect
            }
        });
        let strip = Rect::from_min_size(strip, strip_size);
        let all = [controls, chat, toast].into_iter().flatten().fold(strip, Rect::union);
        let inside = |r: Rect| r.translate(-all.min.to_vec2());
        Shape {
            window: [all.left(), all.top(), all.width(), all.height()].map(|v| v as i32),
            strip: inside(strip),
            controls: controls.map(inside),
            chat: chat.map(inside),
            toast: toast.map(inside),
            down,
            radius: px(16.0),
        }
    }

    /// Lleva la tirita a la esquina `at` de su pantalla (píxeles), sin sacarla de ella.
    pub(super) fn move_to(&mut self, at: [i32; 2], strip: Vec2) {
        let [left, top, right, bottom] = self.monitor.unwrap_or([0, 0, 1920, 1080]).map(|v| v as f32);
        let margin = (MARGIN * self.unit).round();
        let share = |at: f32, from: f32, to: f32, size: f32| ((at - from - margin) / (to - from - size - 2.0 * margin).max(1.0)).clamp(0.0, 1.0);
        self.place = [share(at[0] as f32, left, right, strip.x), share(at[1] as f32, top, bottom, strip.y)];
    }

    /// El aviso que se ve en los controles, si no se lo cerró.
    fn notice<'a>(&'a self, view: &'a BarView<'_>) -> Option<&'a str> {
        let notice = self.blocked_notice.as_deref().or(view.notice.as_deref())?;
        (self.closed_notice.as_deref() != Some(notice) && !self.asking_to_end).then_some(notice)
    }

    fn list_height(&self, view: &BarView<'_>) -> f32 {
        if !self.scenes_open || view.scene_names.len() < 2 || self.asking_to_end {
            return 0.0;
        }
        self.cells(view).len().div_ceil(2) as f32 * CELL + 2.0
    }

    /// Las escenas de la lista. Si no entran todas, pasa de a cinco, y la última celda es «Más…».
    fn cells(&self, view: &BarView<'_>) -> Vec<Option<usize>> {
        let count = view.scene_names.len();
        if count <= CELLS {
            return (0..count).map(Some).collect();
        }
        // La última página se completa con las anteriores.
        let first = (self.scenes_page * (CELLS - 1)).min(count - CELLS + 1);
        (first..first + CELLS - 1).map(Some).chain([None]).collect()
    }
}

/// Data drawn inside the floating bar for the current frame.
pub(super) struct BarView<'a> {
    pub streaming: bool,
    pub recording: bool,
    pub paused: bool,
    pub mic_muted: bool,
    /// Lo que va de transmisión o, al solo grabar, de grabación; y lo que va grabado.
    pub elapsed_secs: u64,
    pub recorded_secs: u64,
    /// Terminar pregunta antes.
    pub ask_to_end: bool,
    pub signs: Signs,
    /// Lo que hay que saber de lo que anda mal.
    pub notice: Option<String>,
    /// «60 fps · 0 perdidos · 121 GB», o «Foto guardada».
    pub figures: String,
    pub scene_names: &'a [String],
    pub active_scene: usize,
    pub chat_messages: &'a std::collections::VecDeque<crate::twitch::ChatMessage>,
    /// Por qué todavía no hay mensajes, si se sabe.
    pub chat_hint: &'a str,
    /// No hay chat porque no se conectó ninguna cuenta.
    pub chat_missing: bool,
    pub current_alert: Option<&'a crate::twitch::AlertKind>,
}

/// Dibuja en las medidas de la maqueta, desde la esquina de una parte.
struct Draw<'a> {
    ui: &'a egui::Ui,
    at: egui::Pos2,
    k: f32,
}

impl Draw<'_> {
    fn p(&self, x: f32, y: f32) -> egui::Pos2 {
        self.at + vec2(x, y) * self.k
    }

    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(self.p(x, y), vec2(w, h) * self.k)
    }

    fn fill(&self, rect: Rect, radius: f32, color: Color32) {
        self.ui.painter().rect_filled(rect, radius * self.k, color);
    }

    /// Un texto centrado a lo alto en `y`, cortado si pasa de `width`. Hasta dónde llega.
    fn text(&self, (x, y): (f32, f32), align: Align2, text: &str, font: FontId, color: Color32, width: f32) -> Rect {
        let galley = line(self.ui.painter(), text, FontId::new(font.size * self.k, font.family), color, width * self.k);
        let rect = align.anchor_size(self.p(x, y), galley.size());
        self.ui.painter().galley(rect.min, galley, color);
        rect
    }

    /// Un lugar para tocar, con su nombre para los lectores de pantalla.
    fn touch(&self, id: &str, rect: Rect, name: &str) -> egui::Response {
        let response = self.ui.interact(rect, egui::Id::unique(("mirilla overlay", id)), Sense::click());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
        response
    }

    fn card(&self, rect: Rect) {
        let edge = rect.shrink(self.k);
        self.ui.painter().rect(edge, 16.0 * self.k, colors().card, Stroke::new(2.0 * self.k, colors().frame), StrokeKind::Middle);
    }
}

/// Dibuja la ventanita entera y devuelve lo que se pidió con sus botones. `ppp` es cuántos píxeles
/// mide un punto.
pub(super) fn draw_overlay(ui: &mut egui::Ui, state: &mut OverlayState, view: &BarView<'_>, shape: &Shape, ppp: f32) -> Option<OverlayAction> {
    let mut action = None;
    let k = state.unit / ppp;
    let points = |r: Rect| Rect::from_min_max(pos2(r.min.x / ppp, r.min.y / ppp), pos2(r.max.x / ppp, r.max.y / ppp));
    egui::CentralPanel::default().frame(egui::Frame::new().fill(colors().card)).show(ui, |ui| {
        // Se arrastra desde cualquier parte; hasta moverla un poco, cuenta como un toque.
        let whole = ui.interact(ui.max_rect(), egui::Id::unique("mirilla overlay drag"), Sense::drag());
        if whole.drag_started() {
            let from = shape.strip.min;
            state.grab = ui.input(|i| i.pointer.press_origin()).map(|p| [(p.x * ppp - from.x) as i32, (p.y * ppp - from.y) as i32]);
        } else if !whole.dragged() {
            state.grab = None;
        }
        draw_strip(ui, state, view, points(shape.strip), shape.down, k);
        if let Some(rect) = shape.controls {
            draw_controls(ui, state, view, points(rect), shape.down, k, &mut action);
        }
        if let Some(rect) = shape.chat {
            draw_chat(ui, view, points(rect), k, &mut action);
        }
        if let Some(rect) = shape.toast {
            draw_toast(ui, state, points(rect), k);
        }
    });
    if let Some(left) = state.tick_toast(Instant::now()) {
        ui.ctx().request_repaint_after(left);
    }
    let (pointed, now) = ui.input(|i| (i.pointer.latest_pos().is_some(), i.time));
    state.close_idle_controls(pointed, now);
    action
}

fn draw_toast(ui: &egui::Ui, state: &mut OverlayState, rect: Rect, k: f32) {
    let Some(text) = state.toast.as_ref().map(|t| t.text.clone()) else { return };
    let d = Draw { ui, at: rect.min, k };
    let response = d.touch("chat toast", rect, &text);
    let edge = rect.shrink(k);
    let fill = if response.hovered() { colors().raised } else { colors().card };
    ui.painter().rect(edge, 12.0 * k, fill, Stroke::new(1.5 * k, colors().frame), StrokeKind::Middle);
    d.text((14.0, TOAST_HEIGHT / 2.0), Align2::LEFT_CENTER, &text, FontId::proportional(14.0), colors().text, TOAST_WIDTH - 28.0);
    if response.clicked() {
        state.toggle_chat(true);
    }
}

fn draw_strip(ui: &egui::Ui, state: &mut OverlayState, view: &BarView<'_>, rect: Rect, down: bool, k: f32) {
    let d = Draw { ui, at: rect.min, k };
    d.card(rect);
    let zone = TIME_ZONE + SIGN * view.signs.count() as f32;
    let left = d.touch("controls", d.rect(0.0, 0.0, zone, STRIP), tr!("Controles", "Controls"));
    if left.clicked() {
        state.toggle_controls();
    }
    let right = view.streaming.then(|| d.touch("chat", d.rect(zone, 0.0, CHAT_ZONE, STRIP), "Chat"));
    if right.as_ref().is_some_and(egui::Response::clicked) {
        state.toggle_chat(true);
    }
    // Lo abierto queda encendido, con una raya del lado para el que se abre.
    let lit = |x: f32, width: f32, open: bool, hovered: bool| {
        if open || hovered {
            d.fill(d.rect(x + 4.0, 4.0, width - 8.0, 36.0), 12.0, if open { colors().lit } else { colors().raised });
        }
        if open {
            d.fill(d.rect(x + 16.0, if down { 36.0 } else { 5.0 }, width - 32.0, 3.0), 1.5, colors().accent);
        }
    };
    lit(0.0, zone, state.controls_open, left.hovered());

    let resting = !view.streaming && view.paused;
    ui.painter().circle_filled(d.p(20.0, 22.0), 7.0 * k, if resting { colors().text_secondary } else { LIVE });
    d.text((36.0, 22.0), Align2::LEFT_CENTER, &clock(view.elapsed_secs), bold_font(20.0), colors().text, 104.0);
    for (i, icon) in view.signs.icons().enumerate() {
        paint_icon(ui.painter(), icon, d.p(138.0 + 14.0 + SIGN * i as f32, 22.0), k, colors().accent);
    }
    if view.signs != Signs::default() {
        left.on_hover_text(view.signs.summary());
    }

    let Some(right) = right else { return };
    lit(zone, CHAT_ZONE, state.chat_open, right.hovered());
    ui.painter().vline(d.p(zone, 0.0).x, d.p(0.0, 11.0).y..=d.p(0.0, 33.0).y, Stroke::new(2.0 * k, colors().border));
    let bell = d.p(zone + if state.unread_chat > 0 { 24.0 } else { 45.0 }, 21.0);
    paint_bell(ui.painter(), bell, k, colors().accent, swing(ui, state));
    if state.unread_chat > 0 {
        d.fill(d.rect(zone + 42.0, 10.0, 38.0, 24.0), 12.0, colors().accent);
        let count = if state.unread_chat > 99 { "99+".to_owned() } else { state.unread_chat.to_string() };
        d.text((zone + 61.0, 22.0), Align2::CENTER_CENTER, &count, bold_font(16.0), colors().ink, 38.0);
    }
}

/// Cuánto está girada la campanita, en radianes. Se balancea poco más de medio segundo.
fn swing(ui: &egui::Ui, state: &mut OverlayState) -> f32 {
    let Some(since) = state.swing else { return 0.0 };
    let t = since.elapsed().as_secs_f32() / SWING.as_secs_f32();
    if t >= 1.0 {
        state.swing = None;
        return 0.0;
    }
    ui.ctx().request_repaint_after(Duration::from_millis(16));
    (16.0 * (t * std::f32::consts::PI * 5.0).sin() * (1.0 - t)).to_radians()
}

fn draw_controls(ui: &egui::Ui, state: &mut OverlayState, view: &BarView<'_>, rect: Rect, down: bool, k: f32, action: &mut Option<OverlayAction>) {
    Draw { ui, at: rect.min, k }.card(rect);
    // La lista crece para el lado contrario a la tirita, así los botones no se mueven.
    let list = state.list_height(view);
    let notice = state.notice(view).map(str::to_owned);
    let base = Draw { ui, at: rect.min + vec2(0.0, if down { 0.0 } else { list * k }), k };
    if state.asking_to_end && view.streaming {
        ask_to_end(&base, state, action);
    } else {
        state.asking_to_end = false;
        buttons(&base, state, view, action);
    }

    let (dot, text) = if !view.recording {
        (colors().border, tr!("Sin grabar", "Not recording").to_owned())
    } else if view.paused {
        (colors().border, tr!("En pausa", "Paused").to_owned())
    } else {
        (LIVE, format!("REC {}", clock(view.recorded_secs)))
    };
    ui.painter().circle_filled(base.p(31.0, 121.0), 6.0 * k, dot);
    let rec = base.text((44.0, 120.5), Align2::LEFT_CENTER, &text, bold_font(16.0), colors().text, 150.0);
    let room = (base.p(396.0, 0.0).x - rec.right()) / k - 10.0;
    base.text((396.0, 120.5), Align2::RIGHT_CENTER, &view.figures, FontId::proportional(15.0), colors().text_secondary, room);

    if let Some(text) = &notice {
        ui.painter().hline(base.p(24.0, 0.0).x..=base.p(396.0, 0.0).x, base.p(0.0, 142.0).y, Stroke::new(2.0 * k, colors().raised));
        base.text((24.0, 162.0), Align2::LEFT_CENTER, text, FontId::proportional(16.0), colors().accent, 336.0);
        base.touch("notice", base.rect(24.0, 143.0, 336.0, 38.0), text).on_hover_text(text);
        let close = base.touch("close notice", base.rect(364.0, 143.0, 44.0, 38.0), tr!("Cerrar el aviso", "Close the notice"));
        if close.hovered() {
            base.fill(close.rect, 10.0, colors().raised);
        }
        paint_icon(ui.painter(), Icon::Close, close.rect.center(), k, colors().text);
        if close.clicked() {
            state.closed_notice = Some(text.clone());
        }
    }
    if list > 0.0 {
        let top = if down { CONTROLS - 4.0 + if notice.is_some() { NOTICE } else { 0.0 } } else { 14.0 };
        scene_list(&Draw { ui, at: rect.min + vec2(0.0, top * k), k }, state, view, action);
    }
}

fn buttons(d: &Draw<'_>, state: &mut OverlayState, view: &BarView<'_>, action: &mut Option<OverlayAction>) {
    let several = view.scene_names.len() > 1;
    let (pause_icon, pause) = if view.paused { (Icon::Play, tr!("Seguir", "Resume")) } else { (Icon::Pause, tr!("Pausar", "Pause")) };
    let mic = if view.mic_muted { Icon::MicOff } else { Icon::Mic };
    let all = [
        (Icon::Stop, tr!("Terminar", "End")),
        (pause_icon, pause),
        (mic, "Mic"),
        (Icon::Camera, tr!("Foto", "Photo")),
        (Icon::Scenes, tr!("Escena", "Scene")),
        (Icon::Expand, tr!("Agrandar", "Expand")),
    ];
    // El de escena está solo si hay más de una; los demás se corren para que el ancho no cambie.
    let (width, step, start) = if several { (61.0, 66.2, 44.5) } else { (68.0, 76.0, 58.0) };
    let shown = all.into_iter().filter(|(icon, _)| several || *icon != Icon::Scenes);
    for (i, (icon, name)) in shown.enumerate() {
        let x = start + step * i as f32;
        let place = d.rect(x - width / 2.0, 14.0, width, 88.0);
        let on = !matches!(icon, Icon::Pause | Icon::Play) || view.recording;
        let button = d.touch(name, place, name);
        let lit = on && (button.hovered() || (icon == Icon::Scenes && state.scenes_open));
        d.fill(place, 10.0, if lit { colors().lit } else { colors().raised });
        let color = if on { colors().text } else { colors().raised.lerp_to_gamma(colors().text, 0.35) };
        paint_icon(d.ui.painter(), icon, d.p(x, 44.0), d.k, color);
        d.text((x, 82.5), Align2::CENTER_CENTER, name, FontId::proportional(13.0), if on { colors().text } else { color }, width);
        if !button.clicked() || !on {
            continue;
        }
        match icon {
            Icon::Stop if view.ask_to_end => (state.asking_to_end, state.scenes_open) = (true, false),
            Icon::Stop => *action = Some(OverlayAction::Stop),
            Icon::Pause | Icon::Play => *action = Some(OverlayAction::TogglePause),
            Icon::Mic | Icon::MicOff => *action = Some(OverlayAction::ToggleMicMute),
            Icon::Camera => *action = Some(OverlayAction::Screenshot),
            Icon::Scenes => {
                state.scenes_open = !state.scenes_open;
                state.scenes_page = if view.scene_names.len() > CELLS { view.active_scene / (CELLS - 1) } else { 0 };
            }
            _ => *action = Some(OverlayAction::Expand),
        }
    }
}

/// La pregunta de antes de terminar, en el lugar de los botones.
fn ask_to_end(d: &Draw<'_>, state: &mut OverlayState, action: &mut Option<OverlayAction>) {
    d.text((PANEL / 2.0, 34.0), Align2::CENTER_CENTER, tr!("¿Terminar la transmisión?", "End the stream?"), bold_font(19.0), colors().text, 380.0);
    for (x, name, end) in [(14.0, tr!("Cancelar", "Cancel"), false), (215.0, tr!("Terminar", "End"), true)] {
        let place = d.rect(x, 58.0, 191.0, 44.0);
        let button = d.touch(name, place, name);
        if end {
            d.fill(place, 12.0, if button.hovered() { LIVE.gamma_multiply(0.85) } else { LIVE });
        } else {
            let fill = if button.hovered() { colors().raised } else { Color32::TRANSPARENT };
            d.ui.painter().rect(place, 12.0 * d.k, fill, Stroke::new(d.k, colors().border), StrokeKind::Inside);
        }
        d.text((x + 95.5, 80.0), Align2::CENTER_CENTER, name, bold_font(16.0), if end { Color32::WHITE } else { colors().text }, 180.0);
        if button.clicked() {
            state.asking_to_end = false;
            if end {
                *action = Some(OverlayAction::Stop);
            }
        }
    }
}

fn scene_list(d: &Draw<'_>, state: &mut OverlayState, view: &BarView<'_>, action: &mut Option<OverlayAction>) {
    for (i, cell) in state.cells(view).into_iter().enumerate() {
        let (x, y) = (14.0 + (i % 2) as f32 * 199.0, (i / 2) as f32 * CELL);
        let name = cell.map_or(tr!("Más…", "More…"), |n| view.scene_names[n].as_str());
        let on = cell == Some(view.active_scene);
        let place = d.rect(x, y, 193.0, 46.0);
        let button = d.touch(&format!("scene {i}"), place, name);
        d.fill(place, 10.0, if on { colors().accent } else if button.hovered() { colors().lit } else { colors().raised });
        let (font, color) = if on { (bold_font(17.0), colors().ink) } else { (FontId::proportional(17.0), colors().text) };
        d.text((x + 96.5, y + 23.0), Align2::CENTER_CENTER, name, font, color, 177.0);
        if !button.clicked() {
            continue;
        }
        match cell {
            Some(n) => {
                *action = Some(OverlayAction::SwitchScene(n));
                state.scenes_open = false;
            }
            None => state.scenes_page = (state.scenes_page + 1) % view.scene_names.len().div_ceil(CELLS - 1),
        }
    }
}

fn draw_chat(ui: &mut egui::Ui, view: &BarView<'_>, rect: Rect, k: f32, action: &mut Option<OverlayAction>) {
    let d = Draw { ui, at: rect.min, k };
    d.card(rect);
    let mut top = 14.0;
    if let Some(alert) = view.current_alert {
        let (title, body) = alert.title_and_body();
        d.fill(d.rect(14.0, top, PANEL - 28.0, 52.0), 10.0, colors().raised);
        paint_heart(ui.painter(), d.p(40.0, top + 26.0), 1.5 * k, LIVE);
        d.text((64.0, top + 16.0), Align2::LEFT_CENTER, title, FontId::proportional(14.0), colors().text_secondary, 330.0);
        d.text((64.0, top + 35.0), Align2::LEFT_CENTER, &body, bold_font(17.0), colors().text, 330.0);
        top += ALERT_HEIGHT;
    }
    let room = Rect::from_min_max(d.p(24.0, top), rect.max - vec2(24.0, 6.0) * k);
    if view.chat_messages.is_empty() && view.chat_missing {
        // Si entra una sola cosa, el botón, que ya dice de qué se trata.
        let roomy = room.height() > 100.0 * k;
        if roomy {
            let at = room.center() - vec2(0.0, 32.0 * k);
            ui.painter().text(at, Align2::CENTER_CENTER, view.chat_hint, FontId::proportional(17.0 * k), colors().text_secondary);
        }
        let name = tr!("Conectar el chat de Twitch", "Connect the Twitch chat");
        let place = Rect::from_center_size(room.center() + vec2(0.0, if roomy { 14.0 * k } else { 0.0 }), vec2(264.0, 44.0) * k);
        let button = d.touch("connect chat", place, name);
        d.fill(place, 12.0, if button.hovered() { colors().accent.gamma_multiply(0.88) } else { colors().accent });
        ui.painter().text(place.center(), Align2::CENTER_CENTER, name, bold_font(16.0 * k), colors().ink);
        if button.clicked() {
            *action = Some(OverlayAction::ConnectChat);
        }
        return;
    }
    if view.chat_messages.is_empty() {
        ui.painter().text(room.center(), Align2::CENTER_CENTER, tr!("Todavía no hay mensajes", "No messages yet"), FontId::proportional(17.0 * k), colors().text_secondary);
        if room.height() > 70.0 * k {
            ui.painter().text(room.center() + vec2(0.0, 26.0 * k), Align2::CENTER_CENTER, view.chat_hint, FontId::proportional(14.0 * k), colors().text_faint);
        }
        return;
    }
    let mut child = ui.new_child(egui::UiBuilder::new().id_salt("overlay chat").max_rect(room));
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .stick_to_bottom(true)
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .scroll_source(egui::scroll_area::ScrollSource::MOUSE_WHEEL)
        .show(&mut child, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            // Los mensajes cortos quedan contra el borde de abajo, como en un chat.
            for message in view.chat_messages {
                let (row, _) = ui.allocate_exact_size(vec2(room.width(), 22.0 * k), Sense::hover());
                let d = Draw { ui, at: row.min, k };
                let color = match message.platform {
                    crate::twitch::ChatPlatform::Twitch => colors().twitch,
                    crate::twitch::ChatPlatform::YouTube => colors().youtube,
                };
                d.text((0.0, 11.0), Align2::LEFT_CENTER, &message.user, bold_font(16.0), color, 372.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(&message.text).size(18.0 * k).color(colors().text).line_height(Some(26.0 * k)).extra_letter_spacing(0.4 * k),
                    )
                    .wrap()
                    .selectable(false),
                );
                ui.add_space(16.0 * k);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    fn view<'a>(streaming: bool, signs: Signs, scene_names: &'a [String], chat_messages: &'a VecDeque<crate::twitch::ChatMessage>) -> BarView<'a> {
        BarView {
            streaming,
            recording: true,
            paused: false,
            mic_muted: false,
            elapsed_secs: 0,
            recorded_secs: 0,
            ask_to_end: true,
            signs,
            notice: None,
            figures: String::new(),
            scene_names,
            active_scene: 0,
            chat_messages,
            chat_hint: "",
            chat_missing: false,
            current_alert: None,
        }
    }

    fn state() -> OverlayState {
        let mut s = OverlayState::new([1.0, 0.0]);
        s.on_session_start();
        s.monitor = Some([0, 0, 1920, 1080]);
        s
    }

    #[test]
    fn strip_starts_collapsed_and_zones_toggle_independently() {
        let mut s = state();
        assert!(!s.controls_open && !s.chat_open && s.unread_chat == 0);
        assert_eq!(s.mode(true), OverlayMode::Bar);
        s.toggle_controls();
        assert!(s.controls_open && !s.chat_open);
        s.toggle_chat(true);
        assert!(s.controls_open && s.chat_open, "both can stay open at once");
        s.toggle_controls();
        assert!(!s.controls_open && s.chat_open);
        s.toggle_chat(true);
        assert!(!s.controls_open && !s.chat_open);
    }

    #[test]
    fn idle_controls_close_by_themselves_and_the_chat_stays() {
        let mut s = state();
        s.toggle_controls();
        s.toggle_chat(true);
        s.close_idle_controls(false, 10.0);
        s.close_idle_controls(false, 14.9);
        assert!(s.controls_open && s.chat_open);
        s.close_idle_controls(true, 15.0);
        s.close_idle_controls(false, 16.0);
        s.close_idle_controls(false, 20.9);
        assert!(s.controls_open && s.chat_open, "the count starts again with the pointer on top");
        s.close_idle_controls(false, 21.0);
        assert!(!s.controls_open && s.chat_open);
    }

    #[test]
    fn recording_only_has_no_chat_zone_and_a_shorter_strip() {
        let (names, messages) = (Vec::new(), VecDeque::new());
        let mut s = state();
        s.toggle_chat(false);
        assert!(!s.chat_open);
        let strip = |streaming| s.shape(&view(streaming, Signs::default(), &names, &messages)).window;
        assert_eq!((strip(false)[2], strip(false)[3]), (144, 44));
        assert_eq!((strip(true)[2], strip(true)[3]), (234, 44));
        assert_eq!(strip(true)[0] + strip(true)[2], 1920 - 32, "against the right margin");
    }

    #[test]
    fn the_strip_stays_where_it_is_when_a_part_opens() {
        let (names, messages) = (vec!["A".to_owned(), "B".to_owned()], VecDeque::new());
        for place in [[1.0, 0.0], [0.0, 1.0], [0.4, 0.6], [0.8, 0.5]] {
            let mut s = state();
            s.place = place;
            let view = view(true, Signs::default(), &names, &messages);
            let on_screen = |shape: &Shape| shape.strip.min + vec2(shape.window[0] as f32, shape.window[1] as f32);
            let closed = on_screen(&s.shape(&view));
            for (controls, chat, scenes) in [(true, false, false), (false, true, false), (true, true, false), (true, true, true)] {
                (s.controls_open, s.chat_open, s.scenes_open) = (controls, chat, scenes);
                let open = s.shape(&view);
                assert_eq!(on_screen(&open), closed, "{place:?}");
                let [x, y, w, h] = open.window;
                assert!(x >= 0 && y >= 0 && x + w <= 1920 && y + h <= 1080, "{place:?}: {open:?}");
                assert_eq!(open.down, place[1] <= 0.5);
                let parts: Vec<Rect> = open.parts().collect();
                for (i, a) in parts.iter().enumerate() {
                    assert!(parts[i + 1..].iter().all(|b| !a.intersects(*b)), "{open:?}");
                }
            }
        }
    }

    #[test]
    fn dragged_it_stays_on_its_screen_and_keeps_its_place() {
        let (names, messages) = (Vec::new(), VecDeque::new());
        let mut s = state();
        s.monitor = Some([1920, 0, 3840, 1080]);
        let view = view(false, Signs::default(), &names, &messages);
        s.move_to([2500, 700], vec2(144.0, 44.0));
        assert_eq!(s.shape(&view).window[..2], [2500, 700]);
        s.move_to([9000, -50], vec2(144.0, 44.0));
        assert_eq!(s.place, [1.0, 0.0]);
    }

    #[test]
    fn it_does_not_shrink_with_a_small_screen() {
        assert_eq!(OverlayState::unit_for(1920, 1.0), 1.0);
        assert_eq!(OverlayState::unit_for(1366, 1.0), 0.762);
        assert_eq!(OverlayState::unit_for(3840, 2.0), 2.0);
    }

    #[test]
    fn many_scenes_are_shown_five_at_a_time() {
        let names: Vec<String> = (0..12).map(|n| n.to_string()).collect();
        let messages = VecDeque::new();
        let view = view(false, Signs::default(), &names, &messages);
        let mut s = state();
        assert_eq!(s.cells(&view), [Some(0), Some(1), Some(2), Some(3), Some(4), None]);
        s.scenes_page = 2;
        assert_eq!(s.cells(&view), [Some(7), Some(8), Some(9), Some(10), Some(11), None], "the last page is filled");
    }

    #[test]
    fn unread_chat_counts_only_while_closed_and_resets_when_opened() {
        let mut s = state();
        s.message_arrived("lucho_mdz", "hola");
        s.message_arrived("meli_juega", "todo bien");
        assert_eq!(s.unread_chat, 2);
        assert!(s.swing.is_some(), "the bell moves");
        s.toggle_chat(true);
        assert_eq!(s.unread_chat, 0);
        assert!(s.toast.is_none(), "opening chat clears any toast");
        s.message_arrived("tomi.gg", "en vivo");
        assert_eq!(s.unread_chat, 0, "no counting while chat is open");
    }

    #[test]
    fn compact_chat_toast_shows_for_4s_and_respects_8s_cooldown() {
        let (names, messages) = (Vec::new(), VecDeque::new());
        let view = view(true, Signs::default(), &names, &messages);
        let mut s = state();
        let t0 = Instant::now();
        s.message_arrived_at("lucho_mdz", "¡Cuidado!", t0);
        assert_eq!(s.toast.as_ref().map(|t| t.text.as_str()), Some("lucho_mdz: ¡Cuidado!"));
        let shape = s.shape(&view);
        let toast_rect = shape.toast.expect("toast rect present while streaming with chat closed");
        assert_eq!((toast_rect.width(), toast_rect.height()), (TOAST_WIDTH, TOAST_HEIGHT));
        assert!(!toast_rect.intersects(shape.strip));

        // Still visible before 4 s; a second message does not replace it while visible.
        assert!(s.tick_toast(t0 + Duration::from_secs(3)).is_some());
        s.message_arrived_at("meli_juega", "segundo", t0 + Duration::from_secs(3));
        assert_eq!(s.toast.as_ref().map(|t| t.text.as_str()), Some("lucho_mdz: ¡Cuidado!"));
        assert_eq!(s.unread_chat, 2);

        // Expires at 4 s and enters 8 s cooldown.
        assert!(s.tick_toast(t0 + Duration::from_secs(4)).is_none());
        assert!(s.toast.is_none());
        s.message_arrived_at("tomi.gg", "en enfriamiento", t0 + Duration::from_secs(10));
        assert!(s.toast.is_none(), "suppressed during 8 s cooldown");
        assert_eq!(s.unread_chat, 3);

        // After 4 s + 8 s = 12 s, a new message shows the toast again.
        s.message_arrived_at("nacho_77", "después", t0 + Duration::from_secs(12));
        assert_eq!(s.toast.as_ref().map(|t| t.text.as_str()), Some("nacho_77: después"));
    }

    #[test]
    fn expand_is_blocked_when_windows_cannot_hide_the_window() {
        let mut s = state();
        s.capture_hidden_ok = false;
        assert!(!s.try_expand());
        assert!(s.blocked_notice.is_some() && s.controls_open);
        assert_eq!(s.mode(true), OverlayMode::Bar);
        s.capture_hidden_ok = true;
        assert!(s.try_expand());
        assert_eq!(s.mode(true), OverlayMode::ExpandedInSession);
        s.collapse_to_bar();
        assert_eq!(s.mode(true), OverlayMode::Bar);
    }

    #[test]
    fn each_sign_makes_the_strip_wider_and_a_closed_notice_stays_closed() {
        let (names, messages) = (Vec::new(), VecDeque::new());
        let mut s = state();
        let signs = Signs { mic_muted: true, load: true, ..Signs::default() };
        let mut view = view(true, signs, &names, &messages);
        assert_eq!(s.shape(&view).strip.width(), 144.0 + 60.0 + 90.0);
        s.controls_open = true;
        view.notice = Some("one".into());
        assert_eq!(s.shape(&view).controls.unwrap().height(), 182.0);
        s.closed_notice = Some("one".into());
        assert_eq!(s.shape(&view).controls.unwrap().height(), 142.0);
        view.notice = Some("another".into());
        assert_eq!(s.shape(&view).controls.unwrap().height(), 182.0);
    }
}
