//! Scenes in the window: the Scenes and Sources docks, a layer's properties, layers moved and
//! resized on the preview, and the session kept in step with the scene shown: its capture, its
//! webcam and what is drawn (`scene::Composition`), without stopping a recording or a stream.
//!
//! The scene's screen and webcam are also kept in the fields older code works from
//! (`Config::source_label`, `region`, `cursor`, `stretch_16_9`, `camera`): code that changes
//! those fields has the change copied into the scene at the next pass
//! (`sync_legacy_into_scene`), and code that changes the scene's screen or webcam copies it back
//! (`load_scene_into_legacy`).

use super::icons::{Icon, paint_icon};
use super::main_ui::{labelled, title_row};
use super::settings_ui::small_button;
use super::widgets::{LIST_ROW, check, combo, decimals, drop_menu, field_look, icon_button_sized, select_sized, slider, submenu, text_field, text_field_sized, tool_window};
use super::*;
use crate::capture::CanvasSetup;
use crate::overlay::{OverlayCache, TEXT_FILE_POLL};
use crate::scene::{
    CameraCrop, CaptureItem, ColorCorrection, Composition, Content, Crop, Fit, Frame, IdSource, ImageItem, LayerKind, MAX_ITEMS, MAX_SCENES, MAX_SIZE, MIN_SIZE, Preset, RectF,
    SCENE_HOTKEYS, Scene, SceneItem, TextAlign, TextItem, TextSource, Transform, TransitionKind, WebcamItem, capture_kind,
};

/// The global hotkey ids of the scenes' hotkeys (the Linux desktop keeps shortcuts by id).
pub(super) const SCENE_HOTKEY_IDS: [&str; SCENE_HOTKEYS] = ["scene-1", "scene-2", "scene-3", "scene-4", "scene-5", "scene-6"];

/// What the window keeps about scenes besides the settings.
#[derive(Default)]
pub(super) struct SceneUi {
    /// The pictures of images and texts.
    pub overlays: OverlayCache,
    /// What the session was last told to draw.
    pub pushed: Option<Composition>,
    /// The item selected in the Sources dock and on the preview.
    pub selected: Option<u64>,
    /// The item whose properties are open.
    pub properties: Option<u64>,
    /// A layer being moved or resized on the preview.
    pub drag: Option<ItemDrag>,
    /// The scene being renamed, and the name typed so far.
    pub renaming: Option<(usize, String)>,
    /// Hace cuántos cuadros que está abierta la lista de escenas.
    list_frames: u8,
}

pub(super) struct ItemDrag {
    id: u64,
    /// Where it was when the drag started, in canvas pixels.
    from: RectF,
    transform: Transform,
    font_size: f32,
    /// The handle dragged: resizing it rather than moving it.
    resize: Option<Handle>,
    /// How far the pointer has gone, in points.
    moved: Vec2,
}

/// One of the eight handles on the selected layer's box, as in OBS Studio: the edges it moves
/// (-1 the left or top one, 1 the right or bottom one, 0 neither).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Handle {
    x: i8,
    y: i8,
}

impl Handle {
    const ALL: [Self; 8] = [
        Self { x: -1, y: -1 },
        Self { x: 0, y: -1 },
        Self { x: 1, y: -1 },
        Self { x: 1, y: 0 },
        Self { x: 1, y: 1 },
        Self { x: 0, y: 1 },
        Self { x: -1, y: 1 },
        Self { x: -1, y: 0 },
    ];
    /// The square a handle answers to, in points: easier to hit than it is drawn.
    const HIT: f32 = 16.0;
    const DRAWN: f32 = 8.0;

    fn corner(self) -> bool {
        self.x != 0 && self.y != 0
    }

    fn pos(self, r: Rect) -> egui::Pos2 {
        r.center() + vec2(self.x as f32 * r.width(), self.y as f32 * r.height()) / 2.0
    }

    fn cursor(self) -> egui::CursorIcon {
        match (self.x, self.y) {
            (0, _) => egui::CursorIcon::ResizeVertical,
            (_, 0) => egui::CursorIcon::ResizeHorizontal,
            (x, y) if x == y => egui::CursorIcon::ResizeNwSe,
            _ => egui::CursorIcon::ResizeNeSw,
        }
    }

    /// The handle of the box `r` at `p`, the nearest if their squares overlap (a small box).
    fn at(r: Rect, p: egui::Pos2) -> Option<Self> {
        Self::ALL
            .into_iter()
            .map(|h| (h, (h.pos(r) - p).abs()))
            .filter(|(_, d)| d.x <= Self::HIT / 2.0 && d.y <= Self::HIT / 2.0)
            .min_by(|a, b| a.1.length_sq().total_cmp(&b.1.length_sq()))
            .map(|(h, _)| h)
    }
}

/// Quick arrangements of a layer, from its menus and its properties (as OBS's Transform menu).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Arrange {
    /// Back to filling the canvas, uncropped.
    Reset,
    /// As big as fits the canvas with its shape kept, centered.
    Fit,
    /// Centered, its size kept.
    Center,
}

/// Where a layer is on the canvas, in canvas pixels: its box (what is picked and resized), and
/// the size of what it shows (cropped), when known.
#[derive(Clone, Copy, Debug)]
struct LayerRect {
    id: u64,
    rect: RectF,
    content: Option<(f32, f32)>,
}

impl App {
    /// The changes older code made to the source, its options and the webcam, in the scene.
    pub(super) fn sync_legacy_into_scene(&mut self) {
        let c = &mut self.config;
        let (label, cursor, region, stretch, camera, vertical) = (c.source_label.clone(), c.cursor, c.region, c.stretch_16_9, c.camera.clone(), c.canvas.is_vertical());
        let scene = c.scene_mut();
        if let Some(item) = scene.capture_mut()
            && let Some(old) = item.kind.capture().cloned()
        {
            let mut new = old.clone();
            if let Some(label) = label {
                new.label = label;
            }
            (new.cursor, new.region) = (cursor, region);
            if !vertical {
                new.stretch_16_9 = stretch;
            }
            if new != old {
                item.kind = capture_kind(&new.label.clone(), new);
            }
        }
        if let Some(camera) = camera
            && let Some(LayerKind::Webcam(w)) = scene.webcam_item_mut().map(|i| &mut i.kind)
        {
            (w.device, w.name, w.place) = (camera.device, camera.name, camera.place);
        }
    }

    /// The scene's screen, its options and its webcam, in the fields older code works from.
    pub(super) fn load_scene_into_legacy(&mut self) {
        let scene = self.config.scene().clone();
        let c = &mut self.config;
        match scene.capture().and_then(|i| i.kind.capture()) {
            Some(capture) => {
                c.source_label = Some(capture.label.clone()).filter(|l| !l.is_empty());
                (c.cursor, c.region) = (capture.cursor, capture.region);
                if !c.canvas.is_vertical() {
                    c.stretch_16_9 = capture.stretch_16_9;
                }
            }
            None => (c.source_label, c.region) = (None, None),
        }
        c.camera = scene.webcam().map(|w| CameraConfig { device: w.device.clone(), name: w.name.clone(), place: w.place });
    }

    /// The source the scene's screen or window is, among those there are now.
    fn scene_source(&mut self) -> Option<SourceId> {
        let label = self.config.source_label.clone()?;
        if saved_source(&self.sources, &label).is_none() {
            self.refresh_source_list();
        }
        saved_source(&self.sources, &label).map(|s| s.id)
    }

    /// The session the preview shows: the recording's, or the preview's own.
    pub(super) fn shown_session(&self) -> Option<&Session> {
        self.active_session().or(self.preview.as_ref())
    }

    fn shown_session_mut(&mut self) -> Option<&mut Session> {
        match &mut self.rec {
            RecState::Active { session, .. } => Some(session),
            _ => self.preview.as_mut(),
        }
    }

    /// How big the canvas of a new session is.
    pub(super) fn canvas_setup(&self) -> CanvasSetup {
        #[cfg(windows)]
        {
            if let Some(size) = self.config.canvas.size() {
                return CanvasSetup::Fixed { size, scale: false };
            }
            if self.selected.is_none() {
                return CanvasSetup::Fixed { size: capture::default_canvas(), scale: true };
            }
        }
        CanvasSetup::FromSource
    }

    /// The canvas the scene is drawn on: the session's, or the one it will have.
    pub(super) fn composition_canvas(&self) -> (u32, u32) {
        self.shown_session()
            .and_then(Session::canvas_size)
            .or(self.config.canvas.size())
            .or_else(|| self.texture.as_ref().map(|t| (t.resolution()[0] as u32, t.resolution()[1] as u32)))
            .unwrap_or((1920, 1080))
    }

    /// What the session draws: the scene shown, or only the whole screen while a region is picked
    /// on it.
    pub(super) fn build_composition(&mut self) -> Composition {
        let canvas = self.composition_canvas();
        if self.picking_region {
            return Composition::capture_only(canvas, None, false, None);
        }
        let active = self.is_session_active();
        let live_alert = if active {
            self.twitch_state.current_alert(Instant::now()).map(crate::twitch::AlertKind::title_and_body)
        } else {
            Some((
                tr!("Nuevo seguidor", "New follower"),
                tr!("ejemplo_viewer te empezó a seguir", "example_viewer just followed you").to_owned(),
            ))
        };
        let alert_ref = live_alert.as_ref().map(|(t, b)| (*t, b.as_str()));
        let sample_chat = [
            ("lucho_mdz", tr!("¡Cuidado con el grandote!", "Watch out for the big one!")),
            ("meli_juega", tr!("Se escucha perfecto", "Sounds great")),
            ("tomi.gg", tr!("Buenísimo cómo se ve", "Looking awesome")),
        ];
        let chat_lines: Vec<(&str, &str)> = if active {
            self.twitch_state.messages.iter().rev().take(4).rev().map(|m| (m.user.as_str(), m.text.as_str())).collect()
        } else {
            sample_chat.to_vec()
        };
        let (config, ui) = (&self.config, &mut self.scene_ui);
        let scene = config.scene();
        ui.overlays.poll_files(&scene.items, Instant::now());
        let all: HashSet<u64> = config.scenes.iter().flat_map(|s| &s.items).map(|i| i.id).collect();
        ui.overlays.retain(&all);
        let overlays = &mut ui.overlays;
        let height = scene.overlay_height(canvas);
        scene.composition(canvas, |item| overlays.bitmap(item, height, alert_ref, &chat_lines))
    }

    /// Tells the session what to draw when the scene changed (an item moved, a text file changed…).
    pub(super) fn push_composition(&mut self, ctx: &egui::Context) {
        if self.shown_session().is_none() {
            self.scene_ui.pushed = None;
            return;
        }
        let composition = self.build_composition();
        if self.scene_ui.pushed.as_ref() != Some(&composition) {
            if let Some(session) = self.shown_session() {
                session.set_composition(composition.clone(), None);
            }
            self.scene_ui.pushed = Some(composition);
        }
        if self.config.scene().items.iter().any(|i| matches!(&i.kind, LayerKind::Text(t) if matches!(t.source, TextSource::File(_)))) {
            ctx.request_repaint_after(TEXT_FILE_POLL);
        }
        if self.is_session_active()
            && !self.twitch_state.alerts.is_empty()
            && self.config.scene().items.iter().any(|i| matches!(&i.kind, LayerKind::Alerts))
        {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
    }

    /// Sends the camera's pictures to the session shown.
    pub(super) fn connect_camera(&self) {
        let Some(camera) = &self.camera else { return };
        #[cfg(windows)]
        {
            let Some(session) = self.shown_session() else {
                *camera.shared.sink.lock().unwrap() = None;
                return;
            };
            let shared = session.shared.clone();
            if let Some(frame) = camera.shared.latest.lock().unwrap().clone() {
                shared.push_camera(&frame);
            }
            *camera.shared.sink.lock().unwrap() = Some(Box::new(move |frame: &camera::CameraFrame| shared.push_camera(frame)));
        }
    }

    /// Shows scene `n`: its screen is captured, its webcam started and its layers drawn, faded in
    /// as set. While recording or live, the encoder, the file, the replay buffer and the stream go
    /// on.
    pub(super) fn switch_scene(&mut self, ctx: &egui::Context, n: usize) {
        if n >= self.config.scenes.len() || n == self.config.active_scene {
            return;
        }
        self.sync_legacy_into_scene();
        let before = (self.selected, self.config.cursor, self.config.camera.as_ref().map(|c| c.device.clone()));
        self.config.active_scene = n;
        (self.scene_ui.selected, self.scene_ui.properties, self.scene_ui.drag, self.picking_region) = (None, None, None, false);
        self.load_scene_into_legacy();
        self.selected = self.scene_source();
        if before.2 != self.config.camera.as_ref().map(|c| c.device.clone()) {
            self.restart_camera(ctx);
        }
        let source_changed = (before.0, before.1) != (self.selected, self.config.cursor);
        self.apply_source_change(ctx, source_changed, self.config.transition.duration());
    }

    /// The scene's screen or window changed (another scene, one added or removed, the cursor):
    /// a recording or stream captures the new one without stopping; otherwise the preview starts
    /// again with it.
    pub(super) fn apply_source_change(&mut self, ctx: &egui::Context, source_changed: bool, fade: Option<Duration>) {
        let live = self.is_session_active();
        if !live && (source_changed || self.preview.is_none()) {
            self.texture = None;
            return self.restart_preview(ctx);
        }
        let composition = self.build_composition();
        let (selected, cursor) = (self.selected, self.config.cursor);
        let mut error = None;
        if let Some(session) = self.shown_session_mut() {
            if source_changed && let Err(e) = session.switch_source(selected, cursor) {
                error = Some(e);
            }
            session.set_composition(composition.clone(), fade);
        }
        self.scene_ui.pushed = Some(composition);
        if let Some(e) = error {
            self.set_status(tr!("No se pudo capturar la fuente: {}", "Could not capture the source: {}", e), None, true);
        }
    }

    /// Makes the source `id` the scene's screen or window, adding one to the scene if it has none.
    pub(super) fn set_scene_capture(&mut self, id: SourceId) {
        let label = self.sources.iter().find(|s| s.id == id).map(|s| s.label.clone()).unwrap_or_default();
        // A region belongs to the source it was drawn on.
        if let Some(item) = self.config.scene_mut().capture_mut()
            && let Some(capture) = item.kind.capture_mut()
        {
            capture.region = None;
        }
        self.set_scene_capture_label(label);
    }

    /// Makes the source labelled `label` the scene's screen or window, adding one to the scene if
    /// it has none; the region drawn on it stays.
    pub(super) fn set_scene_capture_label(&mut self, label: String) {
        let (cursor, mode, layout) = (self.config.cursor, self.config.canvas, self.config.vertical_layout);
        let scene = self.config.scene_mut();
        let room = scene.items.len() < MAX_ITEMS;
        match scene.capture_mut() {
            Some(item) => {
                let old = item.kind.capture().cloned().unwrap_or_default();
                let old_default = item.kind.label();
                let keep_name = item.name != old_default && !item.name.trim().is_empty();
                let new = CaptureItem { label: label.clone(), ..old };
                item.kind = capture_kind(&label, new);
                if !keep_name {
                    item.name = item.kind.label().to_owned();
                }
            }
            None if room => {
                let mut ids = IdSource::after(&self.config.scenes);
                let scene = self.config.scene_mut();
                scene.add(&mut ids, capture_kind(&label, CaptureItem { label: label.clone(), cursor, ..CaptureItem::default() }), Transform::default());
                // Under the overlays.
                let item = scene.items.pop().expect("just added");
                scene.items.insert(0, item);
                scene.apply_canvas(mode, layout);
            }
            None => {}
        }
    }

    /// Makes `device` the scene's webcam, adding one on top if it has none.
    pub(super) fn set_scene_camera(&mut self, ctx: &egui::Context, device: CameraDevice) {
        // Another camera goes where the last one was.
        let place = self.config.camera.as_ref().map_or_else(Place::default, |c| c.place);
        let camera = CameraConfig { device: device.id, name: device.name, place };
        let (mode, layout) = (self.config.canvas, self.config.vertical_layout);
        let mut ids = IdSource::after(&self.config.scenes);
        let scene = self.config.scene_mut();
        let room = scene.items.len() < MAX_ITEMS;
        match scene.webcam_item_mut() {
            Some(item) => {
                if let LayerKind::Webcam(w) = &mut item.kind {
                    (w.device, w.name) = (camera.device.clone(), camera.name.clone());
                }
            }
            None if room => {
                let art = scene.art();
                let mut webcam = crate::scene::webcam_item(&camera, Default::default());
                // En una escena hecha va en el hueco de su imagen.
                if let Some(place) = art.and_then(crate::art::SceneArt::camera_place) {
                    webcam.place = place;
                }
                let id = scene.add(&mut ids, LayerKind::Webcam(webcam), Transform::default());
                // Debajo del marco de la de juego.
                if art == Some(crate::art::SceneArt::Gameplay)
                    && let Some(frame) = scene.items.iter().position(|i| matches!(i.kind, LayerKind::Image(_)))
                {
                    let item = scene.items.pop().expect("just added");
                    scene.items.insert(frame, item);
                }
                scene.apply_canvas(mode, layout);
                self.scene_ui.selected = Some(id);
            }
            None => return,
        }
        self.config.camera = Some(camera);
        self.restart_camera(ctx);
    }

    pub(super) fn add_item(&mut self, kind: LayerKind, transform: Transform) -> Option<u64> {
        let mut ids = IdSource::after(&self.config.scenes);
        let scene = self.config.scene_mut();
        if scene.items.len() >= MAX_ITEMS {
            return None;
        }
        let id = scene.add(&mut ids, kind, transform);
        self.scene_ui.selected = Some(id);
        Some(id)
    }

    /// Takes item `id` out of the scene shown, stopping its capture or camera.
    pub(super) fn remove_item(&mut self, ctx: &egui::Context, id: u64) {
        let Some(item) = self.config.scene_mut().remove(id) else { return };
        self.scene_ui.overlays.forget(id);
        if self.scene_ui.selected == Some(id) {
            self.scene_ui.selected = None;
        }
        if self.scene_ui.properties == Some(id) {
            self.scene_ui.properties = None;
        }
        let was_capture = item.kind.is_capture() && self.config.scene().capture().is_none();
        let was_camera = matches!(item.kind, LayerKind::Webcam(_)) && self.config.scene().webcam().is_none();
        self.load_scene_into_legacy();
        if was_camera {
            self.restart_camera(ctx);
        }
        if was_capture {
            self.selected = None;
            self.apply_source_change(ctx, true, None);
        }
    }

    // ------------------------------------------------------------------ la columna de la derecha

    /// «Escenas»: la que se ve se elige de una lista, igual que la transición, así entran todas las
    /// que haya. Los botones de arriba actúan sobre la elegida, como los de Fuentes.
    pub(super) fn scenes_part(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let k = scale(ui);
        let count = self.config.scenes.len();
        let active = self.config.active_scene.min(count - 1);
        // Con una tecla se puede cambiar de escena mientras se escribe el nombre de otra.
        if self.scene_ui.renaming.as_ref().is_some_and(|(at, _)| *at != active) {
            self.finish_renaming(true);
        }
        let mut opener = None;
        title_row(ui, tr!("Escenas", "Scenes"), |ui| {
            let room = count < MAX_SCENES;
            let tip = if room { tr!("Agregar una escena", "Add a scene") } else { tr!("No entran más escenas", "There is no room for more scenes") };
            opener = Some(icon_button_sized(ui, Icon::Plus, true, room, tip, 0.78));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let tip = if count > 1 { tr!("Eliminar la escena", "Delete the scene") } else { tr!("Tiene que quedar una escena", "There must be one scene left") };
                if icon_button_sized(ui, Icon::Trash, false, count > 1, tip, 0.78).clicked() {
                    self.remove_scene(&ctx, active);
                }
                for (icon, to, tip) in [
                    (Icon::Down, Some(active + 1).filter(|&to| to < count), tr!("Bajar en la lista", "Move down the list")),
                    (Icon::Up, active.checked_sub(1), tr!("Subir en la lista", "Move up the list")),
                ] {
                    if icon_button_sized(ui, icon, false, to.is_some(), tip, 0.78).clicked()
                        && let Some(to) = to
                    {
                        self.move_scene(active, to);
                    }
                }
                if icon_button_sized(ui, Icon::Pencil, false, true, tr!("Cambiar el nombre de la escena", "Rename the scene"), 0.78).clicked()
                    && self.scene_ui.renaming.is_none()
                {
                    self.scene_ui.renaming = Some((active, self.config.scenes[active].name.clone()));
                }
            });
        });
        if let Some(opener) = &opener {
            let chosen = drop_menu(ui, opener, 220.0, |ui| Preset::ALL.into_iter().find(|preset| ui.button(preset.label()).clicked()));
            if let Some(preset) = chosen.flatten() {
                self.add_scene(&ctx, preset);
            }
        }
        ui.add_space(4.0 * k);
        let height = 34.0 * k;
        labelled(ui, tr!("Escena", "Scene"), |ui, width| {
            if self.scene_ui.renaming.is_some() {
                self.rename_field(ui, vec2(width, height));
            } else if let Some(n) = self.scene_list(ui, vec2(width, height)) {
                self.switch_scene(&ctx, n);
            }
        });
        let label = |t: TransitionKind| match t {
            TransitionKind::Cut => tr!("Corte", "Cut").to_owned(),
            TransitionKind::Fade { duration_ms } => format!("{} {duration_ms} ms", tr!("Fundido", "Fade")),
        };
        labelled(ui, tr!("Transición", "Transition"), |ui, width| {
            let shown = label(self.config.transition);
            select_sized(ui, "transition", vec2(width, height), &shown, |ui| {
                ui.selectable_value(&mut self.config.transition, TransitionKind::Cut, label(TransitionKind::Cut));
                for duration_ms in [150, 250, 500, 1000] {
                    let t = TransitionKind::Fade { duration_ms };
                    ui.selectable_value(&mut self.config.transition, t, label(t));
                }
            });
        });
    }

    /// La lista de las escenas, cada una con su tecla si la tiene. Devuelve la que se eligió.
    fn scene_list(&mut self, ui: &mut egui::Ui, size: Vec2) -> Option<usize> {
        let active = self.config.active_scene.min(self.config.scenes.len() - 1);
        let (scenes, hotkeys) = (&self.config.scenes, &self.config.hotkeys);
        let name = &scenes[active].name;
        // Recién abierta, la lista se corre hasta la que se ve: con muchas puede quedar más abajo.
        let opening = self.scene_ui.list_frames < 3;
        let list = select_sized(ui, "scene", size, name, |ui| {
            let mut chosen = None;
            for (i, scene) in scenes.iter().enumerate() {
                let mut option = Button::selectable(i == active, scene.name.as_str());
                if let Some(keys) = hotkeys.scene(i) {
                    option = option.right_text(RichText::new(keys).small().color(colors().text_secondary));
                }
                let option = ui.add(option);
                if opening && i == active {
                    option.scroll_to_me_animation(Some(Align::Center), egui::style::ScrollAnimation::none());
                }
                if option.clicked() {
                    chosen = Some(i);
                }
            }
            chosen
        });
        self.scene_ui.list_frames = if list.inner.is_some() { self.scene_ui.list_frames.saturating_add(1) } else { 0 };
        if list.inner.is_none() {
            // Un nombre largo se corta en la lista cerrada.
            list.response.on_hover_text(name);
        }
        list.inner.flatten()
    }

    /// El campo donde se escribe el nombre nuevo de la escena, en el lugar de la lista.
    fn rename_field(&mut self, ui: &mut egui::Ui, size: Vec2) {
        let Some((_, name)) = &mut self.scene_ui.renaming else { return };
        let edit = text_field_sized(ui, name, size, "", |edit| edit.char_limit(60));
        if !edit.has_focus() && !edit.lost_focus() {
            edit.request_focus();
        }
        let (enter, escape) = ui.input(|i| (i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape)));
        if escape {
            self.finish_renaming(false);
        } else if enter || edit.lost_focus() {
            self.finish_renaming(true);
        }
    }

    /// Termina de cambiar el nombre: con `save` queda lo escrito, salvo que esté vacío.
    fn finish_renaming(&mut self, save: bool) {
        let Some((at, name)) = self.scene_ui.renaming.take() else { return };
        let name = name.trim();
        if save
            && !name.is_empty()
            && let Some(scene) = self.config.scenes.get_mut(at)
        {
            scene.name = name.to_owned();
        }
    }

    /// Cambia de lugar en la lista las escenas `at` y `to`. La que se ve sigue siendo la misma.
    pub(super) fn move_scene(&mut self, at: usize, to: usize) {
        // El nombre que se estaba escribiendo es de la escena que se mueve.
        self.finish_renaming(true);
        self.config.scenes.swap(at, to);
        self.config.active_scene = match self.config.active_scene {
            n if n == at => to,
            n if n == to => at,
            n => n,
        };
    }

    fn add_scene(&mut self, ctx: &egui::Context, preset: Preset) {
        let current = self.config.scene().clone();
        let mut ids = IdSource::after(&self.config.scenes);
        // La que se ve ahora o, si no captura nada, la de cualquier otra escena.
        let capture = current.capture().or_else(|| self.config.scenes.iter().find_map(Scene::capture)).and_then(|i| i.kind.capture()).cloned();
        let mut scene = Scene::preset(preset, capture.as_ref(), current.webcam(), &mut ids);
        scene.name = unique_name(&self.config.scenes, &scene.name);
        scene.apply_canvas(self.config.canvas, self.config.vertical_layout);
        self.sync_legacy_into_scene();
        self.config.scenes.push(scene);
        crate::art::ensure_files(&mut self.config.scenes);
        self.switch_scene(ctx, self.config.scenes.len() - 1);
    }

    fn remove_scene(&mut self, ctx: &egui::Context, at: usize) {
        if self.config.scenes.len() < 2 || at >= self.config.scenes.len() {
            return;
        }
        self.sync_legacy_into_scene();
        self.scene_ui.renaming = None;
        let active = self.config.active_scene;
        self.config.scenes.remove(at);
        if at != active {
            self.config.active_scene = active - usize::from(at < active);
            return;
        }
        // The scene shown is gone: the one after it (or before) is shown, as if switched to.
        let before = (self.selected, self.config.cursor, self.config.camera.as_ref().map(|c| c.device.clone()));
        self.config.active_scene = active.min(self.config.scenes.len() - 1);
        self.scene_ui = SceneUi { overlays: std::mem::take(&mut self.scene_ui.overlays), ..SceneUi::default() };
        self.load_scene_into_legacy();
        self.selected = self.scene_source();
        if before.2 != self.config.camera.as_ref().map(|c| c.device.clone()) {
            self.restart_camera(ctx);
        }
        let changed = (before.0, before.1) != (self.selected, self.config.cursor);
        self.apply_source_change(ctx, changed, self.config.transition.duration());
    }

    /// «Fuentes»: lo que se ve en la escena, de adelante para atrás, en un contenedor oscuro con
    /// scroll interno (sin slider «Tamaño» debajo).
    pub(super) fn sources_part(&mut self, ui: &mut egui::Ui, max_height: f32) {
        let ctx = ui.ctx().clone();
        let k = scale(ui);
        let selected = self.scene_ui.selected.filter(|&id| self.config.scene().find(id).is_some());
        let mut opener = None;
        title_row(ui, tr!("Fuentes", "Sources"), |ui| {
            opener = Some(icon_button_sized(ui, Icon::Plus, true, true, tr!("Agregar una fuente", "Add a source"), 0.78));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let items = &self.config.scene().items;
                let at = selected.and_then(|id| items.iter().position(|i| i.id == id));
                let last = items.len().saturating_sub(1);
                if icon_button_sized(ui, Icon::Trash, false, at.is_some(), tr!("Eliminar la fuente", "Delete the source"), 0.78).clicked()
                    && let Some(id) = selected
                {
                    self.remove_item(&ctx, id);
                }
                // La primera de la lista es la que va adelante: arriba en la lista es arriba en la escena.
                for (icon, up, can, tip) in [
                    (Icon::Down, false, at.is_some_and(|at| at > 0), tr!("Mandar atrás", "Send back")),
                    (Icon::Up, true, at.is_some_and(|at| at < last), tr!("Traer adelante", "Bring forward")),
                ] {
                    if icon_button_sized(ui, icon, false, can, tip, 0.78).clicked()
                        && let Some(id) = selected
                    {
                        self.config.scene_mut().move_item(id, up);
                    }
                }
                if icon_button_sized(ui, Icon::Pencil, false, at.is_some(), tr!("Propiedades de la fuente", "Source properties"), 0.78).clicked() {
                    self.scene_ui.properties = selected;
                }
            });
        });
        ui.add_space(6.0 * k);
        if let Some(opener) = &opener {
            self.add_source_menu(ui, opener);
        }
        let items: Vec<SceneItem> = self.config.scene().items.iter().rev().cloned().collect();
        let list_h = (max_height - 42.0 * k).max(60.0 * k);
        egui::Frame::new()
            .fill(colors().list_bg)
            .stroke(Stroke::new(1.0, colors().list_border))
            .corner_radius(whole(10.0 * k))
            .inner_margin(egui::Margin::same(0))
            .show(ui, |ui| {
                ui.set_min_size(vec2(ui.available_width(), list_h));
                ui.set_max_height(list_h);
                egui::ScrollArea::vertical().id_salt("sources list").max_height(list_h).auto_shrink([false, false]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    if items.is_empty() {
                        egui::Frame::new().inner_margin(egui::Margin::same(whole(8.0 * k) as i8)).show(ui, |ui| {
                            let first = dashed_button(ui, tr!("Agregar una fuente", "Add a source"), (list_h - 16.0 * k).clamp(64.0 * k, 96.0 * k));
                            self.add_source_menu(ui, &first);
                        });
                    } else {
                        for (idx, item) in items.iter().enumerate() {
                            self.source_row(ui, &ctx, item, idx + 1 < items.len());
                        }
                    }
                });
            });
    }

    fn source_icon(kind: &LayerKind) -> Icon {
        match kind {
            LayerKind::Display(_) => Icon::SourceDisplay,
            LayerKind::Window(_) => Icon::SourceWindow,
            LayerKind::Webcam(_) => Icon::SourceWebcam,
            LayerKind::Image(_) => Icon::SourceImage,
            LayerKind::Text(_) => Icon::SourceText,
            LayerKind::Alerts => Icon::SourceAlerts,
            LayerKind::Chat => Icon::SourceChat,
        }
    }

    /// El nombre corto de una fuente. El que tenía desde que se agregó («Captura de pantalla») dice
    /// lo mismo más largo.
    fn source_name(item: &SceneItem) -> String {
        let short = match &item.kind {
            LayerKind::Display(_) => tr!("Pantalla", "Screen"),
            LayerKind::Window(_) => tr!("Juego", "Game"),
            LayerKind::Webcam(_) => tr!("Cámara", "Camera"),
            LayerKind::Image(_) => tr!("Imagen", "Image"),
            LayerKind::Text(_) => tr!("Texto", "Text"),
            LayerKind::Alerts => tr!("Alertas", "Alerts"),
            LayerKind::Chat => tr!("Chat", "Chat"),
        };
        let own = item.name.trim();
        if own.is_empty() || own == item.kind.label() || LONG_NAMES.contains(&own) { short.to_owned() } else { own.to_owned() }
    }

    /// De qué es la fuente, entero: qué pantalla, qué archivo, qué texto.
    fn source_text(item: &SceneItem) -> String {
        let kind = item.kind.label();
        let file = |path: &Path| path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let detail = match &item.kind {
            LayerKind::Display(c) | LayerKind::Window(c) => {
                let region = c.region.map_or(String::new(), |r| format!(" ({} {}×{})", tr!("región", "region"), r.width, r.height));
                format!("{}{region}", c.label)
            }
            LayerKind::Webcam(w) => w.name.clone(),
            LayerKind::Image(i) => file(&i.path),
            LayerKind::Text(t) => match &t.source {
                TextSource::Static(text) => text.lines().next().unwrap_or_default().to_owned(),
                TextSource::File(path) => file(path),
            },
            LayerKind::Alerts | LayerKind::Chat => String::new(),
        };
        if detail.is_empty() { kind.to_owned() } else { format!("{kind} · {detail}") }
    }

    /// Una fuente: ícono por tipo, nombre con acento amarillo si está elegida, y casilla de
    /// visibilidad (sin el texto «Se ve» repetido).
    fn source_row(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, item: &SceneItem, divider: bool) {
        let k = scale(ui);
        let selected = self.scene_ui.selected == Some(item.id);
        let error = match &item.kind {
            LayerKind::Webcam(_) => self.camera.as_ref().and_then(|c| c.shared.error.lock().unwrap().clone()).map(|e| tr!("Error de la cámara: {}", "Camera error: {}", e)),
            _ => self.scene_ui.overlays.error(item.id).map(|e| tr!("No se pudo cargar: {}", "Could not load: {}", e)),
        };
        let row_h = LIST_ROW * k;
        let full_rect = ui.available_rect_before_wrap();
        let row_rect = Rect::from_min_size(full_rect.min, vec2(full_rect.width(), row_h));
        let row = ui
            .allocate_ui_with_layout(vec2(ui.available_width(), row_h), Layout::left_to_right(Align::Center), |ui| {
                ui.set_min_height(row_h);
                ui.spacing_mut().item_spacing.x = 6.0 * k;
                let check_area = 34.0 * k;
                let (rect, row) = ui.allocate_exact_size(vec2((ui.available_width() - check_area - 6.0 * k).max(60.0 * k), row_h), Sense::click());
                if selected {
                    ui.painter().rect_filled(row_rect, 0.0, colors().list_selected);
                    ui.painter().rect_filled(Rect::from_min_size(row_rect.min, vec2(3.0 * k, row_rect.height())), 0.0, colors().accent);
                } else if row.hovered() {
                    ui.painter().rect_filled(row_rect, 0.0, colors().list_hover);
                }
                if divider {
                    let y = row_rect.bottom().round() - 0.5;
                    ui.painter().hline(row_rect.x_range(), y, Stroke::new(1.0, colors().list_divider));
                }
                paint_focus(ui, &row, 4.0 * k);
                let alpha = if item.visible { 1.0 } else { 0.52 };
                let icon_color = if selected { colors().accent } else { colors().text_secondary }.gamma_multiply(alpha);
                paint_icon(ui.painter(), Self::source_icon(&item.kind), pos2(rect.left() + 18.0 * k, rect.center().y), 0.72 * k, icon_color);
                // Sobre lo elegido el rojo de siempre se lee poco en algún tema.
                let color = if error.is_some() { if selected { colors().error_ink } else { colors().red } } else { colors().text.gamma_multiply(alpha) };
                let font = if selected { bold_font(15.0 * k) } else { FontId::proportional(15.0 * k) };
                let lock = if item.locked { 24.0 * k } else { 0.0 };
                let name = line(ui.painter(), &Self::source_name(item), font, color, (rect.width() - 36.0 * k - lock).max(20.0 * k));
                ui.painter().galley(pos2(rect.left() + 34.0 * k, rect.center().y - name.size().y / 2.0), name, color);
                if item.locked {
                    paint_icon(ui.painter(), Icon::Lock, pos2(rect.right() - 14.0 * k, rect.center().y), 0.68 * k, colors().text_secondary);
                }
                let mut visible = item.visible;
                let tip = if visible { tr!("Ocultar", "Hide") } else { tr!("Mostrar", "Show") };
                if check(ui, &mut visible, "").on_hover_text(tip).changed()
                    && let Some(i) = self.config.scene_mut().find_mut(item.id)
                {
                    i.visible = visible;
                }
                row
            })
            .inner;
        if row.double_clicked() {
            (self.scene_ui.selected, self.scene_ui.properties) = (Some(item.id), Some(item.id));
        } else if row.clicked() || row.secondary_clicked() {
            self.scene_ui.selected = Some(item.id);
        }
        let text = Self::source_text(item);
        row.context_menu(|ui| {
            menu_look(ui, k * 0.86);
            self.source_menu(ui, ctx, item);
        });
        row.on_hover_text(match error {
            Some(e) => format!("{text}\n{e}"),
            None => format!("{text}\n{}", tr!("Clic derecho para ver sus opciones", "Right-click for its options")),
        });
    }

    /// Lo que se puede hacer con una fuente: el clic derecho.
    fn source_menu(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, item: &SceneItem) {
        if ui.button(tr!("Propiedades", "Properties")).clicked() {
            (self.scene_ui.selected, self.scene_ui.properties) = (Some(item.id), Some(item.id));
            ui.close();
        }
        let mut locked = item.locked;
        if menu_check(ui, &mut locked, tr!("Bloqueada en su lugar", "Locked in place")).clicked()
            && let Some(i) = self.config.scene_mut().find_mut(item.id)
        {
            i.locked = locked;
        }
        if item.kind.is_capture() {
            if menu_check(ui, &mut self.config.cursor, tr!("Capturar el cursor", "Capture Cursor")).clicked() {
                self.sync_legacy_into_scene();
                self.apply_source_change(ctx, true, None);
            }
            if !self.is_session_active() && !self.config.canvas.is_vertical() {
                // Stretch a narrower source to the 16:9 frame, as in OBS's Transform >
                // Stretch to screen.
                if menu_check(ui, &mut self.config.stretch_16_9, tr!("Estirar a 16:9", "Stretch to 16:9")).clicked() {
                    ctx.request_repaint();
                }
                ui.separator();
                if ui.button(tr!("Seleccionar región…", "Select Region…")).clicked() {
                    self.picking_region = true;
                    ui.close();
                }
                let whole = Button::new(tr!("Grabar toda la fuente", "Record Whole Source"));
                if ui.add_enabled(self.config.region.is_some(), whole).clicked() {
                    self.config.region = None;
                    ui.close();
                }
            }
        }
        if !item.locked {
            ui.separator();
            self.arrange_menu(ui, item.id);
        }
        ui.separator();
        if ui.button(tr!("Eliminar la fuente", "Delete the source")).clicked() {
            self.remove_item(ctx, item.id);
            ui.close();
        }
    }

    /// El menú del «+» de las fuentes, abierto desde `opener`.
    fn add_source_menu(&mut self, ui: &mut egui::Ui, opener: &egui::Response) {
        enum Pick {
            Source(SourceId),
            Camera(CameraDevice),
            Image,
            Text,
            Alerts,
            Chat,
            /// Un programa que todavía no está abierto.
            Program,
        }
        let ctx = ui.ctx().clone();
        // Las ventanas van y vienen: la lista se arma de nuevo cada vez que se abre el menú.
        if opener.clicked() {
            self.refresh_source_list();
            self.cameras = camera::list_devices();
        }
        let picked = drop_menu(ui, opener, 260.0, |ui| {
            let mut picked = None;
            submenu(ui, tr!("Pantalla", "Screen"), |ui| {
                for s in self.sources.iter().filter(|s| matches!(s.id, SourceId::Monitor(_))) {
                    if ui.button(&s.label).clicked() {
                        picked = Some(Pick::Source(s.id));
                    }
                }
            });
            submenu(ui, tr!("Ventana o juego", "Window or game"), |ui| {
                egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                    for s in self.sources.iter().filter(|s| matches!(s.id, SourceId::Window(_))) {
                        if ui.add(Button::new(&s.label).truncate()).on_hover_text(&s.label).clicked() {
                            picked = Some(Pick::Source(s.id));
                        }
                    }
                });
                ui.separator();
                if ui.button(tr!("Otro programa…", "Another program…")).clicked() {
                    picked = Some(Pick::Program);
                }
            });
            submenu(ui, tr!("Cámara", "Camera"), |ui| {
                if self.cameras.is_empty() {
                    ui.label(RichText::new(tr!("No se encontró ninguna cámara", "No camera found")).color(colors().text_secondary));
                }
                for device in &self.cameras {
                    if ui.button(&device.name).clicked() {
                        picked = Some(Pick::Camera(device.clone()));
                    }
                }
            });
            for (text, pick) in [
                (tr!("Imagen", "Image"), Pick::Image),
                (tr!("Texto", "Text"), Pick::Text),
                (tr!("Alertas de Twitch", "Twitch alerts"), Pick::Alerts),
                (tr!("Chat en pantalla", "On-screen chat"), Pick::Chat),
            ] {
                if ui.button(text).clicked() {
                    picked = Some(pick);
                }
            }
            if picked.is_some() {
                ui.close();
            }
            picked
        });
        let added = match picked.flatten() {
            None => return,
            Some(Pick::Source(id)) => {
                self.select_source(&ctx, id);
                self.scene_ui.selected = self.config.scene().capture().map(|i| i.id);
                return;
            }
            Some(Pick::Camera(device)) => {
                self.set_scene_camera(&ctx, device);
                return;
            }
            Some(Pick::Program) => {
                // Un programa que todavía no está abierto: la fuente se guarda con su nombre, y se
                // captura cuando se abra.
                let exe = rfd::FileDialog::new()
                    .add_filter(tr!("Programas", "Programs"), &["exe"])
                    .pick_file()
                    .and_then(|path| path.file_name().map(|name| name.to_string_lossy().into_owned()));
                let Some(exe) = exe else { return };
                let name = exe.strip_suffix(".exe").or_else(|| exe.strip_suffix(".EXE")).unwrap_or(&exe);
                let label = format!("{name} — {exe}");
                self.config.region = None;
                self.config.source_label = Some(label.clone());
                self.selected = None;
                self.set_scene_capture_label(label);
                self.scene_ui.selected = self.config.scene().capture().map(|i| i.id);
                self.apply_source_change(&ctx, true, None);
                return;
            }
            Some(Pick::Image) => rfd::FileDialog::new()
                .add_filter(tr!("Imágenes (PNG, JPG, WebP, BMP)", "Images (PNG, JPG, WebP, BMP)"), crate::overlay::IMAGE_EXTENSIONS)
                .pick_file()
                .and_then(|path| self.add_item(LayerKind::Image(ImageItem { path, art: None }), Transform::at(0.05, 0.05, 0.3, 0.3))),
            Some(Pick::Text) => {
                let text = TextItem { source: TextSource::Static(tr!("Texto", "Text").to_owned()), ..TextItem::default() };
                self.add_item(LayerKind::Text(text), Transform::at(0.05, 0.05, 0.3, 0.1))
            }
            Some(Pick::Alerts) => self.add_item(LayerKind::Alerts, Transform::at(0.32, 0.06, 0.36, 0.12)),
            Some(Pick::Chat) => self.add_item(LayerKind::Chat, Transform::at(0.02, 0.68, 0.24, 0.28)),
        };
        // Una imagen o un texto recién agregados casi siempre se acomodan enseguida.
        if added.is_some() {
            self.scene_ui.properties = added;
        }
    }

    /// La ayuda de abajo de la vista previa: qué se puede hacer con la fuente elegida.
    pub(super) fn source_help(&self) -> String {
        // Una ventana que la escena espera y todavía no está abierta: se dice qué se espera, no un error.
        if self.selected.is_none()
            && self.window_gone.is_none()
            && let Some(app) = self.waited_window().and_then(|label| window_app(&label).map(str::to_owned))
        {
            return tr!("Esperando que se abra {}…", "Waiting for {} to open…", app);
        }
        let Some(item) = self.scene_ui.selected.and_then(|id| self.config.scene().find(id)) else {
            return if self.config.scene().items.is_empty() {
                tr!("Agregá una fuente con el botón «+» de la derecha.", "Add a source with the '+' button on the right.").to_owned()
            } else {
                String::new()
            };
        };
        let name = Self::source_name(item);
        if !item.visible {
            tr!("{}: marcá «Se ve» para acomodar.", "{}: tick 'Visible' to arrange it.", name)
        } else if item.locked {
            tr!("«{}» está bloqueada en su lugar. Clic derecho para soltarla.", "'{}' is locked in place. Right-click to unlock it.", name)
        } else if matches!(item.kind, LayerKind::Window(_)) {
            tr!("Para ver la ventanita encima, poné el juego en «ventana sin bordes».", "To see the floating bar on top, set the game to 'borderless window'.").to_owned()
        } else if item_size(item).is_some_and(|size| size >= 0.999) {
            String::new()
        } else {
            tr!("Arrastrá «{}» en la vista previa para moverla.", "Drag '{}' on the preview to move it.", name)
        }
    }

    /// The layers of the composition shown, bottom to top, where they are on a `size` canvas.
    fn layer_rects(&self, size: (u32, u32)) -> Vec<LayerRect> {
        let Some(composition) = &self.scene_ui.pushed else { return Vec::new() };
        let capture_size = self.shown_session().and_then(Session::capture_size);
        #[cfg(test)]
        let camera_size = Some((640, 480));
        #[cfg(not(test))]
        let camera_size = self.camera.as_ref().and_then(|c| c.shared.latest.lock().unwrap().as_ref().map(|f| (f.width, f.height)));
        composition
            .layers
            .iter()
            // El fondo de una franja no es una fuente.
            .filter(|l| l.item != 0)
            .filter_map(|l| {
                let texture = match &l.content {
                    Content::Capture => capture_size,
                    Content::Camera => camera_size,
                    Content::Bitmap(b) => Some((b.width, b.height)),
                };
                // A box is picked anywhere in it, the bars beside a fitted picture too.
                let frame = match l.frame {
                    Frame::Box { rect, .. } => Some(rect.rect(size)),
                    _ => None,
                };
                let content = texture.and_then(|t| {
                    let crop = l.effective_crop(t)?;
                    let shown = (t.0 as f32 * (1.0 - crop.left - crop.right), t.1 as f32 * (1.0 - crop.top - crop.bottom));
                    Some((l.placed(size, t, crop).dst, shown))
                });
                let rect = frame.or(content.map(|c| c.0))?;
                Some(LayerRect { id: l.item, rect, content: content.map(|c| c.1).filter(|c| c.0 > 0.0 && c.1 > 0.0) })
            })
            .collect()
    }

    /// Resets, fits or centers item `id`; shown at once.
    pub(super) fn arrange_item(&mut self, ctx: &egui::Context, id: u64, how: Arrange) {
        let size = self.composition_canvas();
        let (cw, ch) = (size.0.max(1) as f32, size.1.max(1) as f32);
        let layer = self.layer_rects(size).into_iter().find(|l| l.id == id);
        let content = layer.and_then(|l| l.content);
        let Some(item) = self.config.scene_mut().find_mut(id) else { return };
        if item.locked {
            return;
        }
        let mut camera_place = None;
        match &mut item.kind {
            LayerKind::Webcam(w) if w.fill.is_none() => {
                w.place = match how {
                    Arrange::Reset => crate::camera::Place::default(),
                    Arrange::Center => crate::camera::Place { x: 0.5, y: 0.5, ..w.place },
                    Arrange::Fit => {
                        // As wide as the canvas, unless that makes it taller than the canvas.
                        let aspect = content.map_or(16.0 / 9.0, |c| c.0 / c.1);
                        crate::camera::Place { x: 0.5, y: 0.5, width: (ch * aspect / cw).min(1.0) }
                    }
                };
                camera_place = Some(w.place);
            }
            LayerKind::Webcam(w) => {
                let fill = w.fill.unwrap_or_default();
                w.fill = Some(arranged(fill, how, content, (cw, ch)));
            }
            LayerKind::Text(_) | LayerKind::Alerts | LayerKind::Chat => {
                // Drawn at its own size: only where it is changes.
                let (tw, th) = layer.map_or((0.0, 0.0), |l| (l.rect.w / cw, l.rect.h / ch));
                let (x, y) = match how {
                    Arrange::Reset => (0.0, 0.0),
                    Arrange::Fit | Arrange::Center => ((1.0 - tw) / 2.0, (1.0 - th) / 2.0),
                };
                item.transform = Transform { x, y, ..item.transform }.clamped();
            }
            _ => item.transform = arranged(item.transform, how, content, (cw, ch)),
        }
        if let Some(place) = camera_place
            && let Some(camera) = &mut self.config.camera
        {
            camera.place = place;
        }
        self.load_scene_into_legacy();
        self.push_composition(ctx);
        ctx.request_repaint();
    }

    /// Reset Transform, Fit to Screen and Center, in a menu; whether one was clicked.
    pub(super) fn arrange_menu(&mut self, ui: &mut egui::Ui, id: u64) -> bool {
        let ctx = ui.ctx().clone();
        for (how, text) in [
            (Arrange::Reset, tr!("Volver a su lugar", "Reset")),
            (Arrange::Fit, tr!("Llenar la pantalla", "Fit to screen")),
            (Arrange::Center, tr!("Centrar", "Center")),
        ] {
            if ui.button(text).clicked() {
                self.arrange_item(&ctx, id, how);
                ui.close();
                return true;
            }
        }
        false
    }

    /// The properties of the layer whose properties are open; every change shows at once, while
    /// recording or live too.
    pub(super) fn properties_window(&mut self, ctx: &egui::Context) {
        let Some(id) = self.scene_ui.properties else { return };
        let Some(before) = self.config.scene().find(id).cloned() else {
            self.scene_ui.properties = None;
            return;
        };
        let mut item = before.clone();
        let mut pick_region = false;
        let mut arrange = None;
        let error = self.scene_ui.overlays.error(id).map(str::to_owned);
        let short = Self::source_name(&item);
        let short = short.as_str();
        let title = format!("{}: {short}", tr!("Propiedades", "Properties"));
        let open = tool_window(ctx, "layer properties", &title, 620.0, |ui| {
            ui.spacing_mut().item_spacing.x = 12.0 * scale(ui);
            ui.add(egui::Label::new(RichText::new(Self::source_text(&item)).small().color(colors().text_secondary)).truncate());
            ui.add_space(4.0);
            field_look(ui, |ui| {
                egui::Grid::new("layer").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
                    ui.label(tr!("Nombre", "Name"));
                    let width = 360.0 * scale(ui);
                    text_field(ui, &mut item.name, width, short, |edit| edit);
                    ui.end_row();
                    ui.label("");
                    ui.horizontal(|ui| {
                        check(ui, &mut item.visible, tr!("Se ve", "Visible"));
                        check(ui, &mut item.locked, tr!("Bloqueada en su lugar", "Locked in place"));
                    });
                    ui.end_row();
                    ui.label(tr!("Opacidad", "Opacity"));
                    percent(ui, &mut item.transform.opacity);
                    ui.end_row();
                    if !matches!(item.kind, LayerKind::Webcam(_)) {
                        ui.label(tr!("Posición", "Position"));
                        ui.horizontal(|ui| {
                            percent_in(ui, &mut item.transform.x, POSITION_RANGE);
                            percent_in(ui, &mut item.transform.y, POSITION_RANGE);
                        });
                        ui.end_row();
                    }
                    if !matches!(item.kind, LayerKind::Webcam(_) | LayerKind::Text(_) | LayerKind::Alerts | LayerKind::Chat) {
                        ui.label(tr!("Tamaño", "Size"));
                        ui.horizontal(|ui| {
                            percent_in(ui, &mut item.transform.w, SIZE_RANGE);
                            percent_in(ui, &mut item.transform.h, SIZE_RANGE);
                        });
                        ui.end_row();
                        ui.label(tr!("Recorte", "Crop"));
                        crop_fields(ui, &mut item.transform.crop);
                        ui.end_row();
                    }
                    match &mut item.kind {
                        LayerKind::Display(c) | LayerKind::Window(c) => {
                            ui.label(tr!("Ajuste", "Fit"));
                            let label = |f: Fit| match f {
                                Fit::Contain => tr!("Ajustar", "Fit").to_owned(),
                                Fit::Stretch => tr!("Estirar", "Stretch").to_owned(),
                                Fit::Fill => tr!("Rellenar", "Fill").to_owned(),
                            };
                            combo(ui, "fit", &mut c.fit, &[Fit::Contain, Fit::Fill, Fit::Stretch], label, 160.0 * scale(ui));
                            ui.end_row();
                            ui.label("");
                            check(ui, &mut c.cursor, tr!("Capturar el cursor", "Capture Cursor"));
                            ui.end_row();
                            ui.label("");
                            check(ui, &mut c.blur_fill, tr!("Ajustar + fondo desenfocado", "Fit + Blur Background"));
                            ui.end_row();
                            if !self.is_session_active() && !self.config.canvas.is_vertical() {
                                ui.label("");
                                check(ui, &mut c.stretch_16_9, tr!("Estirar a 16:9", "Stretch to 16:9"));
                                ui.end_row();
                                ui.label("");
                                ui.horizontal(|ui| {
                                    if ui.button(tr!("Seleccionar región…", "Select Region…")).clicked() {
                                        pick_region = true;
                                    }
                                    if ui.add_enabled(c.region.is_some(), Button::new(tr!("Grabar toda la fuente", "Record Whole Source"))).clicked() {
                                        c.region = None;
                                    }
                                });
                                ui.end_row();
                            }
                        }
                        LayerKind::Webcam(w) => webcam_fields(ui, w),
                        LayerKind::Image(i) => {
                            ui.label(tr!("Archivo", "File"));
                            ui.horizontal(|ui| {
                                let name = i.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                                ui.add(egui::Label::new(name).truncate()).on_hover_text(i.path.display().to_string());
                                if ui.button(tr!("Examinar", "Browse")).clicked()
                                    && let Some(path) = rfd::FileDialog::new().add_filter(tr!("Imágenes (PNG, JPG, WebP, BMP)", "Images (PNG, JPG, WebP, BMP)"), crate::overlay::IMAGE_EXTENSIONS).pick_file()
                                {
                                    (i.path, i.art) = (path, None);
                                }
                            });
                            ui.end_row();
                        }
                        LayerKind::Text(t) => text_fields(ui, t),
                        LayerKind::Alerts => {
                            ui.label(tr!("Alertas", "Alerts"));
                            ui.label(RichText::new(tr!(
                                "Muestra seguidores, suscripciones, bits y raids de Twitch directamente en el video, sin fuentes de navegador.",
                                "Displays Twitch follows, subscriptions, bits and raids directly on stream without browser sources."
                            )).small().color(colors().text_secondary));
                            ui.end_row();
                        }
                        LayerKind::Chat => {
                            ui.label(tr!("Chat", "Chat"));
                            ui.label(RichText::new(tr!(
                                "Muestra los últimos mensajes del chat directamente en el video, sin fuentes de navegador.",
                                "Displays recent chat messages directly on stream without browser sources."
                            )).small().color(colors().text_secondary));
                            ui.end_row();
                        }
                    }
                    if !item.locked {
                        ui.label(tr!("Acomodar", "Arrange"));
                        ui.horizontal_wrapped(|ui| {
                            if ui.button(tr!("Volver a su lugar", "Reset")).clicked() {
                                arrange = Some(Arrange::Reset);
                            }
                            if ui.button(tr!("Llenar la pantalla", "Fit to screen")).clicked() {
                                arrange = Some(Arrange::Fit);
                            }
                            if ui.button(tr!("Centrar", "Center")).clicked() {
                                arrange = Some(Arrange::Center);
                            }
                        });
                        ui.end_row();
                    }
                });
                if let Some(e) = &error {
                    ui.add_space(4.0);
                    ui.colored_label(colors().red, tr!("No se pudo cargar: {}", "Could not load: {}", e));
                }
            });
        });
        if !open {
            self.scene_ui.properties = None;
        }
        if pick_region {
            self.picking_region = true;
        }
        if item != before {
            item.transform = item.transform.clamped();
            let cursor_changed = item.kind.capture().map(|c| c.cursor) != before.kind.capture().map(|c| c.cursor);
            if let Some(slot) = self.config.scene_mut().find_mut(id) {
                *slot = item;
            }
            self.load_scene_into_legacy();
            if cursor_changed {
                self.apply_source_change(ctx, true, None);
            }
            // In this frame, not the next one.
            self.push_composition(ctx);
        }
        if let Some(how) = arrange {
            self.arrange_item(ctx, id, how);
        }
    }

    /// The layers on the preview, as in OBS Studio: click one to select it, drag it to move it,
    /// drag one of the eight handles of the selected one to resize it (a corner keeping its
    /// shape, Shift for any shape; a side in one direction). Where the button went down decides
    /// what is dragged, not where the pointer is once it has moved far enough to be a drag.
    /// Locked ones stay where they are. `canvas` is where the canvas is drawn, `size` its size in
    /// pixels.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(super) fn scene_preview(&mut self, ui: &egui::Ui, response: &egui::Response, painter: &egui::Painter, canvas: Rect, size: (u32, u32)) {
        if self.scene_ui.pushed.is_none() {
            self.scene_ui.drag = None;
            return;
        }
        let scale = canvas.width() / size.0.max(1) as f32;
        let to_screen = |r: RectF| Rect::from_min_size(canvas.min + vec2(r.x, r.y) * scale, vec2(r.w, r.h) * scale);
        // Every layer drawn, bottom to top: its item, where it is, and where on the screen.
        let layers: Vec<(u64, RectF, Rect)> = self.layer_rects(size).into_iter().map(|l| (l.id, l.rect, to_screen(l.rect))).collect();
        let scene = self.config.scene();
        // En una franja vertical no se arrastra: se acomoda en horizontal.
        let banded = scene.band(size).is_some();
        let unlocked = |id: u64| !banded && scene.find(id).is_some_and(|i| !i.locked);
        let under = |p: egui::Pos2| layers.iter().rev().find(|l| l.2.contains(p)).copied();
        let selected = self.scene_ui.selected.and_then(|id| layers.iter().find(|l| l.0 == id).copied());
        let grabbable = selected.filter(|l| unlocked(l.0));
        let handle_at = |p: egui::Pos2| grabbable.and_then(|l| Handle::at(l.2, p));
        if (response.clicked() || response.secondary_clicked())
            && let Some(p) = response.interact_pointer_pos()
            && handle_at(p).is_none()
        {
            self.scene_ui.selected = under(p).map(|l| l.0);
        }
        if response.drag_started_by(egui::PointerButton::Primary)
            && let Some(p) = ui.input(|i| i.pointer.press_origin()).or(response.interact_pointer_pos())
        {
            let handle = handle_at(p);
            // A handle of the selected layer; else the selected layer if pressed on (even under
            // another one); else the top unlocked layer there.
            let target = if handle.is_some() {
                grabbable
            } else {
                grabbable.filter(|l| l.2.contains(p)).or_else(|| layers.iter().rev().find(|l| l.2.contains(p) && unlocked(l.0)).copied())
            };
            if let Some((id, from, _)) = target
                && let Some(item) = scene.find(id)
            {
                let font_size = if let LayerKind::Text(t) = &item.kind { t.font_size } else { 0.0 };
                self.scene_ui.selected = Some(id);
                self.scene_ui.drag = Some(ItemDrag { id, from, transform: item.transform, font_size, resize: handle, moved: Vec2::ZERO });
            }
        }
        if let Some(drag) = &mut self.scene_ui.drag {
            drag.moved += response.drag_delta();
            let (id, moved) = (drag.id, drag.moved / scale);
            let (from, transform, font_size, resize) = (drag.from, drag.transform, drag.font_size, drag.resize);
            if response.drag_stopped() || !response.dragged() {
                self.scene_ui.drag = None;
            }
            let keep_aspect = !ui.input(|i| i.modifiers.shift);
            self.drag_item(id, from, transform, font_size, resize, moved, size, keep_aspect);
            // The canvas follows the pointer in this frame, and the preview is woken for it.
            self.push_composition(ui.ctx());
        }
        // Outlines: the layer under the pointer, and the selected one with its handles, where
        // they are now.
        let layers: Vec<(u64, RectF, Rect)> = match &self.scene_ui.drag {
            Some(_) => self.layer_rects(size).into_iter().map(|l| (l.id, l.rect, to_screen(l.rect))).collect(),
            None => layers,
        };
        let under = |p: egui::Pos2| layers.iter().rev().find(|l| l.2.contains(p)).copied();
        if let Some(p) = response.hover_pos()
            && self.scene_ui.drag.is_none()
            && let Some(l) = under(p)
            && Some(l.0) != self.scene_ui.selected
        {
            painter.rect_stroke(l.2, 0.0, Stroke::new(1.0, colors().accent.gamma_multiply(0.6)), egui::StrokeKind::Inside);
        }
        let selected = self.scene_ui.selected.and_then(|id| layers.iter().find(|l| l.0 == id).copied());
        let scene = self.config.scene();
        let grabbable = selected.filter(|l| scene.find(l.0).is_some_and(|i| !i.locked));
        if let Some((_, _, rect)) = selected {
            // El borde cortado de la maqueta: 8 de ancho, 26 y 14 de largo, en un cuadro de 1920.
            let unit = canvas.width() / 1920.0;
            let corners = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom(), rect.left_top()];
            painter.extend(egui::Shape::dashed_line(&corners, Stroke::new((8.0 * unit).max(1.5), colors().accent), 26.0 * unit, 14.0 * unit));
        }
        let grabbable_kind = grabbable.and_then(|(id, _, _)| scene.find(id).map(|i| &i.kind));
        let handles: Vec<Handle> = match grabbable_kind {
            None | Some(LayerKind::Alerts | LayerKind::Chat) => Vec::new(),
            Some(LayerKind::Text(_)) => Handle::ALL.into_iter().filter(|h| h.corner()).collect(),
            Some(_) => Handle::ALL.to_vec(),
        };
        if let Some((_, _, rect)) = grabbable {
            for &h in &handles {
                let square = Rect::from_center_size(h.pos(rect), vec2(Handle::DRAWN, Handle::DRAWN));
                painter.rect_filled(square, 1.0, Color32::WHITE);
                painter.rect_stroke(square, 1.0, Stroke::new(1.0, colors().accent), egui::StrokeKind::Inside);
            }
        }
        let hovered_handle = response.hover_pos().and_then(|p| {
            grabbable.and_then(|l| Handle::at(l.2, p)).filter(|h| handles.contains(h))
        });
        let cursor = match &self.scene_ui.drag {
            Some(ItemDrag { resize: Some(h), .. }) => Some(h.cursor()),
            Some(_) => Some(egui::CursorIcon::Grabbing),
            None => hovered_handle.map(Handle::cursor).or_else(|| {
                response.hover_pos().and_then(under).filter(|l| scene.find(l.0).is_some_and(|i| !i.locked)).map(|_| egui::CursorIcon::Grab)
            }),
        };
        if let Some(cursor) = cursor {
            ui.ctx().set_cursor_icon(cursor);
        }
    }

    /// Moves item `id`, which was at `from` (canvas pixels), by `moved` pixels; or resizes it by
    /// its `resize` handle, a corner keeping its shape when `keep_aspect`.
    #[allow(clippy::too_many_arguments)]
    fn drag_item(&mut self, id: u64, from: RectF, transform: Transform, font_size: f32, resize: Option<Handle>, moved: Vec2, canvas: (u32, u32), keep_aspect: bool) {
        let (cw, ch) = (canvas.0.max(1) as f32, canvas.1.max(1) as f32);
        let Some(item) = self.config.scene_mut().find_mut(id) else { return };
        match &mut item.kind {
            LayerKind::Webcam(w) if w.fill.is_none() => {
                // The camera keeps its shape, and stays on the canvas.
                let to = resized_rect(from, resize, moved, true, vec2(cw * 0.05, ch * 0.05), vec2(cw, ch));
                let place = crate::camera::Place::at(canvas, (to.x, to.y), (to.w, to.h));
                w.place = place;
                if let Some(camera) = &mut self.config.camera {
                    camera.place = place;
                }
            }
            LayerKind::Webcam(w) => {
                let fill = w.fill.unwrap_or_default();
                w.fill = Some(moved_box(fill, resize, moved, (cw, ch), keep_aspect));
            }
            LayerKind::Text(t) => {
                // Resized, the text gets bigger or smaller, the opposite corner staying put.
                let to = resized_rect(from, resize, moved, true, vec2(2.0, 4.0), vec2(cw * MAX_SIZE, ch * MAX_SIZE));
                if resize.is_some() {
                    t.font_size = (font_size * to.h / from.h.max(1.0)).clamp(6.0, 512.0);
                }
                let (x, y) = if resize.is_some() { (to.x / cw, to.y / ch) } else { (transform.x + moved.x / cw, transform.y + moved.y / ch) };
                item.transform = Transform { x, y, ..transform }.clamped();
            }
            LayerKind::Alerts | LayerKind::Chat => {
                let (x, y) = (transform.x + moved.x / cw, transform.y + moved.y / ch);
                item.transform = Transform { x, y, ..transform }.clamped();
            }
            _ => item.transform = moved_box(transform, resize, moved, (cw, ch), keep_aspect),
        }
    }

    /// Los atajos de las escenas que hay, en Ajustes › Atajos.
    pub(super) fn scene_hotkey_names(scenes: &[Scene]) -> Vec<String> {
        scenes.iter().take(SCENE_HOTKEYS).map(|scene| tr!("Escena: {}", "Scene: {}", scene.name)).collect()
    }
}

/// A box `from` (pixels) moved by `moved` pixels, or resized by dragging `handle` that far: its
/// edges follow the pointer, the opposite ones staying put, between `min` and `max` in size. A
/// corner dragged with `keep_aspect` scales it with its shape kept, by the larger of the two
/// changes.
fn resized_rect(from: RectF, handle: Option<Handle>, moved: Vec2, keep_aspect: bool, min: Vec2, max: Vec2) -> RectF {
    let Some(h) = handle else { return RectF { x: from.x + moved.x, y: from.y + moved.y, ..from } };
    let (mut l, mut t, mut r, mut b) = (from.x, from.y, from.x + from.w, from.y + from.h);
    match h.x {
        -1 => l += moved.x,
        1 => r += moved.x,
        _ => {}
    }
    match h.y {
        -1 => t += moved.y,
        1 => b += moved.y,
        _ => {}
    }
    let (mut w, mut hh) = ((r - l).clamp(min.x, max.x), (b - t).clamp(min.y, max.y));
    if keep_aspect && h.corner() && from.w > 0.0 && from.h > 0.0 {
        let (sx, sy) = (w / from.w, hh / from.h);
        let scale = if (sx - 1.0).abs() >= (sy - 1.0).abs() { sx } else { sy };
        let (lo, hi) = ((min.x / from.w).max(min.y / from.h), (max.x / from.w).min(max.y / from.h));
        let scale = scale.clamp(lo.min(hi), hi);
        (w, hh) = (from.w * scale, from.h * scale);
    }
    let x = if h.x == -1 { from.x + from.w - w } else { from.x };
    let y = if h.y == -1 { from.y + from.h - hh } else { from.y };
    RectF { x, y, w, h: hh }
}

/// A layer's box moved by `moved` pixels, or resized by `handle`, on a `canvas`.
fn moved_box(t: Transform, handle: Option<Handle>, moved: Vec2, (cw, ch): (f32, f32), keep_aspect: bool) -> Transform {
    let from = RectF { x: t.x * cw, y: t.y * ch, w: t.w * cw, h: t.h * ch };
    let (min, max) = (vec2(MIN_SIZE * cw, MIN_SIZE * ch), vec2(MAX_SIZE * cw, MAX_SIZE * ch));
    let to = resized_rect(from, handle, moved, keep_aspect, min, max);
    Transform { x: to.x / cw, y: to.y / ch, w: to.w / cw, h: to.h / ch, ..t }.clamped()
}

/// A layer's box reset, fitted or centered on a `canvas`; `content` is the size of what it
/// shows, its shape for Fit to Screen.
fn arranged(t: Transform, how: Arrange, content: Option<(f32, f32)>, (cw, ch): (f32, f32)) -> Transform {
    match how {
        Arrange::Reset => Transform { opacity: t.opacity, ..Transform::default() },
        Arrange::Center => Transform { x: (1.0 - t.w) / 2.0, y: (1.0 - t.h) / 2.0, ..t }.clamped(),
        Arrange::Fit => {
            let (w, h) = match content {
                Some((w, h)) if w > 0.0 && h > 0.0 => {
                    let scale = (cw / w).min(ch / h);
                    (w * scale / cw, h * scale / ch)
                }
                _ => (1.0, 1.0),
            };
            Transform { x: (1.0 - w) / 2.0, y: (1.0 - h) / 2.0, w, h, ..t }.clamped()
        }
    }
}

/// A name for a new scene not used yet: "Gameplay", then "Gameplay 2"…
fn unique_name(scenes: &[Scene], name: &str) -> String {
    let taken = |n: &str| scenes.iter().any(|s| s.name == n);
    if !taken(name) {
        return name.to_owned();
    }
    (2..).map(|n| format!("{name} {n}")).find(|n| !taken(n)).expect("some number is free")
}

/// Una letra tan grande que «Tamaño» queda a tope, en píxeles de un lienzo de 1080 de alto.
const TEXT_FULL: f32 = 300.0;

/// Cuánto ocupa una fuente, de 0 a 1 del ancho (o de `TEXT_FULL`, si es un texto). Las alertas
/// tienen un tamaño fijo.
fn item_size(item: &SceneItem) -> Option<f32> {
    match &item.kind {
        LayerKind::Webcam(w) => Some(w.fill.map_or(w.place.width, |fill| fill.w)),
        LayerKind::Text(t) => Some(t.font_size / TEXT_FULL),
        LayerKind::Alerts | LayerKind::Chat => None,
        _ => Some(item.transform.w),
    }
}

/// El lugar vacío de las fuentes: un botón ancho de borde cortado.
pub(super) fn dashed_button(ui: &mut egui::Ui, text: &str, height: f32) -> egui::Response {
    let k = scale(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    let rect = crisp(rect).shrink(1.0);
    if response.hovered() {
        ui.painter().rect_filled(rect, 12.0 * k, colors().raised);
    }
    let corners = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom(), rect.left_top()];
    ui.painter().extend(egui::Shape::dashed_line(&corners, Stroke::new(2.0, colors().border), 6.0, 4.0));
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, FontId::proportional(16.0 * k), colors().text_secondary);
    paint_focus(ui, &response, 12.0 * k);
    response
}

/// Los nombres que las fuentes traían de RustKam y pueden estar guardados: se muestran cortos.
const LONG_NAMES: [&str; 2] = ["Dispositivo de captura de vídeo", "Video Capture Device"];

/// Where a layer can be, in percent of the canvas: off any edge, as far as three canvases.
const POSITION_RANGE: std::ops::RangeInclusive<f32> = -300.0..=300.0;
/// How big a layer can be, in percent of the canvas: zoomed in four times.
const SIZE_RANGE: std::ops::RangeInclusive<f32> = (MIN_SIZE * 100.0)..=(MAX_SIZE * 100.0);
/// How much of each side can be cropped, in percent.
const CROP_RANGE: std::ops::RangeInclusive<f32> = 0.0..=95.0;

/// Un número en un campo angosto, con su unidad al lado.
fn quantity(ui: &mut egui::Ui, value: &mut f32, range: std::ops::RangeInclusive<f32>, speed: f64, places: usize, unit: &str) -> egui::Response {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0 * scale(ui);
        let response = decimals(ui, value, range, speed, places, 84.0);
        ui.label(RichText::new(unit).color(colors().text_secondary));
        response
    })
    .inner
}

/// A share (0 to 1) edited as a percentage.
fn percent(ui: &mut egui::Ui, value: &mut f32) -> egui::Response {
    percent_in(ui, value, 0.0..=100.0)
}

/// A share edited as a percentage within `range` (in percent).
fn percent_in(ui: &mut egui::Ui, value: &mut f32, range: std::ops::RangeInclusive<f32>) -> egui::Response {
    let mut shown = *value * 100.0;
    let response = quantity(ui, &mut shown, range, 0.5, 1, "%");
    if response.changed() {
        *value = shown / 100.0;
    }
    response
}

fn crop_fields(ui: &mut egui::Ui, crop: &mut Crop) {
    ui.vertical(|ui| {
        ui.horizontal(|ui| {
            ui.label(tr!("Izquierda", "Left"));
            percent_in(ui, &mut crop.left, CROP_RANGE);
            ui.label(tr!("Derecha", "Right"));
            percent_in(ui, &mut crop.right, CROP_RANGE);
        });
        ui.horizontal(|ui| {
            ui.label(tr!("Arriba", "Top"));
            percent_in(ui, &mut crop.top, CROP_RANGE);
            ui.label(tr!("Abajo", "Bottom"));
            percent_in(ui, &mut crop.bottom, CROP_RANGE);
        });
    });
    *crop = crop.clamped();
}

fn webcam_fields(ui: &mut egui::Ui, w: &mut WebcamItem) {
    let s = &mut w.style;
    ui.label("");
    check(ui, &mut s.flip_h, tr!("Espejo horizontal", "Flip Horizontally"));
    ui.end_row();
    ui.label(tr!("Recorte", "Crop"));
    ui.vertical(|ui| {
        let custom = matches!(s.crop, CameraCrop::Custom(_));
        ui.horizontal(|ui| {
            for preset in CameraCrop::PRESETS {
                if ui.selectable_label(s.crop == preset, preset.label()).clicked() {
                    s.crop = preset;
                }
            }
            if ui.selectable_label(custom, CameraCrop::Custom(Crop::default()).label()).clicked() && !custom {
                s.crop = CameraCrop::Custom(Crop::default());
            }
        });
        if let CameraCrop::Custom(crop) = &mut s.crop {
            crop_fields(ui, crop);
        }
    });
    ui.end_row();
    ui.label("");
    check(ui, &mut s.circle, tr!("Círculo", "Circle"));
    ui.end_row();
    if !s.circle {
        ui.label(tr!("Esquinas redondeadas", "Rounded Corners"));
        let mut radius = s.corner_radius * 2.0;
        if percent(ui, &mut radius).changed() {
            s.corner_radius = (radius / 2.0).clamp(0.0, 0.5);
        }
        ui.end_row();
    }
    ui.label(tr!("Borde", "Border"));
    ui.horizontal(|ui| {
        quantity(ui, &mut s.border, 0.0..=40.0, 0.2, 1, "px");
        ui.color_edit_button_srgb(&mut s.border_color);
    });
    ui.end_row();
    for (label, value) in [
        (tr!("Brillo", "Brightness"), &mut s.color.brightness),
        (tr!("Contraste", "Contrast"), &mut s.color.contrast),
        (tr!("Saturación", "Saturation"), &mut s.color.saturation),
    ] {
        ui.label(label);
        let width = 240.0 * scale(ui);
        slider(ui, value, -1.0..=1.0, width, label);
        ui.end_row();
    }
    if s.color != ColorCorrection::default() {
        ui.label("");
        if small_button(ui, tr!("Volver al color original", "Back to the original colour")).clicked() {
            s.color = ColorCorrection::default();
        }
        ui.end_row();
    }
    let k = &mut s.chroma;
    ui.label(tr!("Fondo verde", "Chroma key"));
    ui.horizontal(|ui| {
        check(ui, &mut k.enabled, "");
        ui.add_enabled_ui(k.enabled, |ui| {
            ui.label(tr!("Color", "Color"));
            ui.color_edit_button_srgb(&mut k.color);
        });
    });
    ui.end_row();
    if k.enabled {
        for (label, value) in [
            (tr!("Similitud", "Similarity"), &mut k.similarity),
            (tr!("Suavidad", "Smoothness"), &mut k.smoothness),
            (tr!("Quitar el reflejo", "Spill reduction"), &mut k.spill),
        ] {
            ui.label(label);
            let width = 240.0 * scale(ui);
            slider(ui, value, 0.0..=1.0, width, label);
            ui.end_row();
        }
    }
}

/// The Font row: name of a system font (empty uses Segoe UI).
fn font_field(ui: &mut egui::Ui, t: &mut TextItem) {
    ui.label(tr!("Letra", "Font"));
    let width = 360.0 * scale(ui);
    text_field(ui, &mut t.font_family, width, "Segoe UI", |edit| edit);
    ui.end_row();
}

fn text_fields(ui: &mut egui::Ui, t: &mut TextItem) {
    ui.label(tr!("Texto", "Text"));
    ui.vertical(|ui| {
        let from_file = matches!(t.source, TextSource::File(_));
        ui.horizontal(|ui| {
            if ui.radio(!from_file, tr!("Texto fijo", "Static Text")).clicked() && from_file {
                t.source = TextSource::Static(String::new());
            }
            if ui.radio(from_file, tr!("Leer de un archivo .txt", "Read from a .txt file")).clicked()
                && !from_file
                && let Some(path) = rfd::FileDialog::new().add_filter(tr!("Archivos de texto", "Text files"), &["txt"]).pick_file()
            {
                t.source = TextSource::File(path);
            }
        });
        match &mut t.source {
            TextSource::Static(text) => {
                ui.add(egui::TextEdit::multiline(text).desired_rows(3).desired_width(340.0 * scale(ui)));
            }
            TextSource::File(path) => {
                ui.horizontal(|ui| {
                    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    ui.add(egui::Label::new(name).truncate()).on_hover_text(path.display().to_string());
                    if ui.button(tr!("Examinar", "Browse")).clicked()
                        && let Some(new) = rfd::FileDialog::new().add_filter(tr!("Archivos de texto", "Text files"), &["txt"]).pick_file()
                    {
                        *path = new;
                    }
                });
            }
        }
    });
    ui.end_row();
    font_field(ui, t);
    ui.label(tr!("Tamaño", "Size"));
    ui.horizontal(|ui| {
        quantity(ui, &mut t.font_size, 6.0..=512.0, 0.5, 0, "px");
        check(ui, &mut t.bold, tr!("Negrita", "Bold"));
        check(ui, &mut t.italic, tr!("Cursiva", "Italic"));
        ui.color_edit_button_srgba_unmultiplied(&mut t.color);
    });
    ui.end_row();
    ui.label(tr!("Contorno", "Outline"));
    ui.horizontal(|ui| {
        quantity(ui, &mut t.outline, 0.0..=12.0, 0.1, 1, "px");
        ui.color_edit_button_srgba_unmultiplied(&mut t.outline_color);
        check(ui, &mut t.shadow, tr!("Sombra", "Shadow"));
    });
    ui.end_row();
    ui.label(tr!("Fondo", "Background"));
    ui.horizontal(|ui| {
        let mut on = t.background.is_some();
        if check(ui, &mut on, "").changed() {
            t.background = on.then_some([0, 0, 0, 160]);
        }
        if let Some(color) = &mut t.background {
            ui.color_edit_button_srgba_unmultiplied(color);
        }
        ui.label(tr!("Margen", "Padding"));
        quantity(ui, &mut t.padding, 0.0..=200.0, 0.5, 0, "px");
    });
    ui.end_row();
    ui.label(tr!("Alineación", "Alignment"));
    ui.horizontal(|ui| {
        for (align, label) in [(TextAlign::Left, tr!("Izquierda", "Left")), (TextAlign::Center, tr!("Centro", "Center")), (TextAlign::Right, tr!("Derecha", "Right"))] {
            if ui.selectable_label(t.align == align, label).clicked() {
                t.align = align;
            }
        }
    });
    ui.end_row();
}

#[cfg(test)]
mod tests {
    use super::*;

    const CANVAS: (f32, f32) = (1920.0, 1080.0);
    const fn handle(x: i8, y: i8) -> Option<Handle> {
        Some(Handle { x, y })
    }
    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn a_moved_or_resized_box_keeps_a_part_on_the_canvas() {
        let t = Transform::at(0.1, 0.1, 0.5, 0.5);
        let moved = moved_box(t, None, vec2(192.0, 108.0), CANVAS, true);
        assert!(close(moved.x, 0.2) && close(moved.y, 0.2) && moved.w == 0.5, "{moved:?}");
        let resized = moved_box(t, handle(1, 1), vec2(-5000.0, 0.0), CANVAS, false);
        assert!(close(resized.w, MIN_SIZE), "never smaller than the smallest size: {resized:?}");
        let far = moved_box(t, None, vec2(1e5, 1e5), CANVAS, true);
        assert!(close(far.x, 0.95) && close(far.y, 0.95), "5 % stays on the canvas: {far:?}");
    }

    #[test]
    fn a_full_canvas_layer_moves_and_resizes_from_every_handle() {
        let full = Transform::default();
        // Its body: moved, not held at (0, 0).
        let moved = moved_box(full, None, vec2(384.0, -216.0), CANVAS, true);
        assert!(close(moved.x, 0.2) && close(moved.y, -0.2) && moved.w == 1.0 && moved.h == 1.0, "{moved:?}");
        // Bottom-right corner outwards: zoomed in past the canvas, its shape kept.
        let big = moved_box(full, handle(1, 1), vec2(960.0, 100.0), CANVAS, true);
        assert!(close(big.w, 1.5) && close(big.h, 1.5) && big.x == 0.0 && big.y == 0.0, "{big:?}");
        // With Shift (any shape) each axis follows the pointer.
        let free = moved_box(full, handle(1, 1), vec2(960.0, 108.0), CANVAS, false);
        assert!(close(free.w, 1.5) && close(free.h, 1.1), "{free:?}");
        // Top-left corner inwards: smaller, the bottom-right corner staying put.
        let small = moved_box(full, handle(-1, -1), vec2(480.0, 0.0), CANVAS, true);
        assert!(close(small.w, 0.75) && close(small.h, 0.75) && close(small.x + small.w, 1.0) && close(small.y + small.h, 1.0), "{small:?}");
        // The other corners anchor the opposite one.
        let ne = moved_box(full, handle(1, -1), vec2(-960.0, 0.0), CANVAS, true);
        assert!(close(ne.w, 0.5) && close(ne.x, 0.0) && close(ne.y + ne.h, 1.0), "{ne:?}");
        let sw = moved_box(full, handle(-1, 1), vec2(0.0, -540.0), CANVAS, true);
        assert!(close(sw.h, 0.5) && close(sw.y, 0.0) && close(sw.x + sw.w, 1.0), "{sw:?}");
        // Sides: one direction only.
        let left = moved_box(full, handle(-1, 0), vec2(-192.0, 999.0), CANVAS, true);
        assert!(close(left.x, -0.1) && close(left.w, 1.1) && left.h == 1.0 && left.y == 0.0, "{left:?}");
        let right = moved_box(full, handle(1, 0), vec2(-960.0, 0.0), CANVAS, true);
        assert!(close(right.w, 0.5) && right.x == 0.0, "{right:?}");
        let top = moved_box(full, handle(0, -1), vec2(500.0, 108.0), CANVAS, true);
        assert!(close(top.y, 0.1) && close(top.h, 0.9) && top.w == 1.0, "{top:?}");
        let bottom = moved_box(full, handle(0, 1), vec2(0.0, 2160.0), CANVAS, true);
        assert!(close(bottom.h, 3.0) && bottom.y == 0.0, "{bottom:?}");
        // Never past 400 %.
        let huge = moved_box(full, handle(1, 1), vec2(1e6, 1e6), CANVAS, true);
        assert!(close(huge.w, MAX_SIZE) && close(huge.h, MAX_SIZE), "{huge:?}");
    }

    #[test]
    fn the_handle_under_the_pointer_is_found_in_a_wider_square() {
        let r = Rect::from_min_size(pos2(100.0, 100.0), vec2(200.0, 100.0));
        assert_eq!(Handle::at(r, pos2(106.0, 94.0)), handle(-1, -1), "7 points off still hits");
        assert_eq!(Handle::at(r, pos2(200.0, 200.0)), handle(0, 1));
        assert_eq!(Handle::at(r, pos2(303.0, 150.0)), handle(1, 0));
        assert_eq!(Handle::at(r, pos2(200.0, 150.0)), None, "the body");
        assert_eq!(Handle::at(r, pos2(111.0, 100.0)), None);
        // A tiny box: the nearest.
        let tiny = Rect::from_min_size(pos2(0.0, 0.0), vec2(6.0, 6.0));
        assert_eq!(Handle::at(tiny, pos2(6.0, 6.0)), handle(1, 1));
        let cursors: Vec<_> = Handle::ALL.iter().map(|h| h.cursor()).collect();
        use egui::CursorIcon::{ResizeHorizontal as H, ResizeNeSw as NeSw, ResizeNwSe as NwSe, ResizeVertical as V};
        assert_eq!(cursors, [NwSe, V, NeSw, H, NwSe, V, NeSw, H]);
    }

    #[test]
    fn reset_fit_and_center_arrange_a_layer() {
        let t = Transform { x: 0.7, y: -0.3, w: 2.0, h: 0.5, crop: Crop { left: 0.1, ..Crop::default() }, opacity: 0.5 };
        assert_eq!(arranged(t, Arrange::Reset, None, CANVAS), Transform { opacity: 0.5, ..Transform::default() });
        let centered = arranged(t, Arrange::Center, None, CANVAS);
        assert!(close(centered.x, -0.5) && close(centered.y, 0.25) && centered.w == 2.0, "{centered:?}");
        // A 4:3 picture on 16:9: full height, centered, the crop kept.
        let fit = arranged(t, Arrange::Fit, Some((1440.0, 1080.0)), CANVAS);
        assert!(close(fit.h, 1.0) && close(fit.w, 0.75) && close(fit.x, 0.125) && fit.y == 0.0 && fit.crop.left == 0.1, "{fit:?}");
        // A tall phone picture on a vertical canvas, and an unknown one.
        let tall = arranged(t, Arrange::Fit, Some((1080.0, 2400.0)), (1080.0, 1920.0));
        assert!(close(tall.h, 1.0) && close(tall.w, 0.8), "{tall:?}");
        let unknown = arranged(t, Arrange::Fit, None, CANVAS);
        assert!(unknown.x == 0.0 && unknown.w == 1.0 && unknown.h == 1.0, "{unknown:?}");
    }

    #[test]
    fn new_scenes_get_names_not_taken_yet() {
        let scenes = vec![Scene { name: "Gameplay".into(), items: Vec::new() }, Scene { name: "Gameplay 2".into(), items: Vec::new() }];
        assert_eq!(unique_name(&scenes, "BRB"), "BRB");
        assert_eq!(unique_name(&scenes, "Gameplay"), "Gameplay 3");
    }

}
