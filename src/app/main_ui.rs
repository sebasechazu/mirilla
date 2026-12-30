//! La pantalla grande, donde se prepara todo antes de empezar: a la izquierda la vista previa, los
//! botones para empezar y a dónde se transmite; a la derecha la escena, sus fuentes y el audio.
//! Sigue la distribución y las medidas de `docs/maqueta.html`.
//!
//! Las escenas y las fuentes están en `scene_ui`, y el audio en `audio_ui`.

use super::icons::{Icon, paint_logo};
use super::output_ui::encoder_catalog;
use super::title_ui::heading;
use super::widgets::{check, icon_button, select, text_field, tool_window};
use super::*;
use crate::config::Destination;
use crate::twitch::ChannelAsk;

/// El tamaño de ventana en el que todo mide lo mismo que en la maqueta.
const DESIGN: Vec2 = vec2(1201.0, 753.0);
/// Lo que se ve de la prueba de la PC aunque la respuesta esté lista antes.
const TEST_FOR: Duration = Duration::from_millis(1200);
/// Cuánto queda a la vista un aviso que no es un error, antes de que vuelva la ayuda.
const NOTICE_FOR: f64 = 12.0;

/// «Probar mi PC».
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum PcTest {
    #[default]
    Not,
    Running(Instant),
    /// La calidad que recomendó, y si hay una placa que codifique.
    Done { resolution: Resolution, fps: u32, hardware: bool },
}

/// Qué está pasando, para dibujar lo que corresponde.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Moment {
    /// Hay una sesión: se graba, se transmite o corre la repetición.
    pub on: bool,
    pub streaming: bool,
    pub recording: bool,
    pub paused: bool,
    /// Se está terminando de escribir la grabación.
    pub saving: bool,
    /// Se está enviando lo que quedaba del retraso.
    pub flushing: bool,
    /// Lo que dice la etiqueta del encabezado, y si todo va bien.
    pub label: String,
    pub healthy: bool,
}

/// Cuánto miden las cosas en una ventana de `size`: como en la maqueta, o más chicas para que entre
/// todo.
pub(super) fn main_scale(size: Vec2) -> f32 {
    (size.x / DESIGN.x).min(size.y / DESIGN.y).clamp(0.7, 1.25)
}

pub(super) fn clock(secs: u64) -> String {
    format!("{:02}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
}

/// Un pedazo de la pantalla, de arriba para abajo desde `rect.min`.
pub(super) fn column<R>(ui: &mut egui::Ui, id: &str, rect: Rect, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let mut child = ui.new_child(egui::UiBuilder::new().id_salt(id).max_rect(rect).layout(Layout::top_down(Align::Min)));
    add(&mut child)
}

/// Un renglón con su nombre a la izquierda, como los de Transición y Audio. `add` recibe
/// el ancho que queda.
pub(super) fn labelled<R>(ui: &mut egui::Ui, name: &str, add: impl FnOnce(&mut egui::Ui, f32) -> R) -> R {
    let k = scale(ui);
    ui.allocate_ui_with_layout(vec2(ui.available_width(), 38.0 * k), Layout::left_to_right(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 8.0 * k;
        ui.set_min_height(38.0 * k);
        let (rect, _) = ui.allocate_exact_size(vec2(78.0 * k, 34.0 * k), Sense::hover());
        let galley = line(ui.painter(), name, FontId::proportional(14.5 * k), colors().text_secondary, rect.width());
        ui.painter().galley(pos2(rect.left(), rect.center().y - galley.size().y / 2.0), galley, colors().text_secondary);
        let rest = ui.available_width();
        add(ui, rest)
    })
    .inner
}

/// El título de una tarjeta, con lo que `add` ponga a su derecha.
pub(super) fn title_row<R>(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let k = scale(ui);
    ui.allocate_ui_with_layout(vec2(ui.available_width(), 34.0 * k), Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_height(34.0 * k);
        ui.spacing_mut().item_spacing.x = 4.0 * k;
        ui.label(title_text(title, 17.0 * k));
        ui.add_space(4.0 * k);
        add(ui)
    })
    .inner
}

/// Una tarjeta interior de la pantalla grande (Escena, Fuentes, Audio o Salida).
pub(super) fn panel_card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let k = scale(ui);
    egui::Frame::new()
        .fill(colors().panel_card)
        .stroke(Stroke::new(1.0, colors().panel_border))
        .corner_radius(whole(12.0 * k))
        .inner_margin(egui::Margin::symmetric(whole(12.0 * k) as i8, whole(8.0 * k) as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// Un aviso o error que se muestra en la píldora del encabezado.
struct HeaderNotice {
    key: String,
    error: bool,
    text: String,
}

fn dismissed_notices_id() -> egui::Id {
    egui::Id::unique("mirilla dismissed header notices")
}

impl App {
    pub(super) fn moment(&self) -> Moment {
        #[cfg(test)]
        if let Some(moment) = &self.overlay.pretend {
            return moment.clone();
        }
        let mut moment = Moment {
            on: self.is_session_active(),
            streaming: self.is_streaming(),
            recording: self.is_recording(),
            paused: self.is_paused(),
            saving: matches!(self.rec, RecState::Saving(_)),
            flushing: self.stream_ui.flushing,
            label: String::new(),
            healthy: true,
        };
        if let RecState::Active { stream: Some(client), .. } = &self.rec {
            let st = client.status();
            (moment.label, moment.healthy) = match &st.state {
                StreamConnectionState::Live => (format!("{} {}", tr!("En vivo", "Live"), clock(st.live_since.map_or(0, |t| t.elapsed().as_secs()))), true),
                StreamConnectionState::Connecting => (tr!("Conectando…", "Connecting…").to_owned(), false),
                StreamConnectionState::Reconnecting(n) => (format!("{} (#{n})", tr!("Reconectando…", "Reconnecting…")), false),
                StreamConnectionState::Failed(_) => (tr!("Error de transmisión", "Stream error").to_owned(), false),
                StreamConnectionState::Stopped => (tr!("Terminando…", "Stopping…").to_owned(), false),
            };
        } else if moment.paused {
            (moment.label, moment.healthy) = (tr!("En pausa", "Paused").to_owned(), false);
        } else if let (Some(session), true) = (self.active_session(), moment.recording) {
            let secs = session.shared.outputs.lock().unwrap().recorded().as_secs();
            moment.label = format!("{} {}", tr!("Grabando", "Recording"), clock(secs));
        } else if moment.on {
            moment.label = tr!("Repetición prendida", "Replay on").to_owned();
        }
        moment
    }

    pub(super) fn main_screen(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default().frame(egui::Frame::new().fill(colors().back)).show(ui, |ui| {
            let full = ui.max_rect();
            let k = main_scale(full.size());
            dress(ui, k);
            let card = crisp(full.shrink(8.0 * k));
            ui.painter().rect(card, 14.0 * k, colors().card, Stroke::new(2.0, colors().frame), egui::StrokeKind::Inside);
            let inner = card.shrink2(vec2(18.0 * k, 14.0 * k));
            let moment = self.moment();
            let header = Rect::from_min_size(inner.min, vec2(inner.width(), 40.0 * k));
            self.header(ui, header, &moment);
            let body = Rect::from_min_max(pos2(inner.left(), header.bottom() + 10.0 * k), inner.max);
            // Lo que hay debajo de la vista previa se mide con lo que ocupó la última vez: la vista
            // previa se queda con el resto, y las dos columnas terminan parejas.
            let below_id = egui::Id::unique("mirilla below the preview");
            let below = ui.data(|d| d.get_temp::<f32>(below_id)).unwrap_or(178.0) * k;
            let gap = 20.0 * k;
            let ideal = (body.height() - below).max(120.0 * k) * 16.0 / 9.0;
            let room = body.width() - gap;
            let left_width = ideal.clamp(room - 480.0 * k, room - 356.0 * k);
            let left = Rect::from_min_size(body.min, vec2(left_width, body.height()));
            let right = Rect::from_min_max(pos2(left.right() + gap, body.top()), body.max);
            let used = column(ui, "left", left, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let height = (body.height() - below).max(120.0 * k).min(left_width * 9.0 / 16.0);
                self.preview_area(ui, vec2(left_width, height));
                let top = ui.cursor().min.y;
                self.below_preview(ui, &moment);
                ui.min_rect().bottom() - top
            });
            if (used - below).abs() > 0.5 {
                ui.data_mut(|d| d.insert_temp(below_id, used / k));
                ui.ctx().request_repaint();
            }
            // Columna derecha en tres tarjetas separadas: Escena fija arriba, Audio acotado abajo
            // con scroll interno, y Fuentes con el resto en el medio.
            let card_gap = 10.0 * k;
            let scene_h = 132.0 * k;
            let audio_h = (right.height() * 0.34).clamp(146.0 * k, 236.0 * k);
            let sources_h = (right.height() - scene_h - audio_h - 2.0 * card_gap).max(110.0 * k);
            let scene_rect = Rect::from_min_size(right.min, vec2(right.width(), scene_h));
            let sources_rect = Rect::from_min_size(pos2(right.left(), scene_rect.bottom() + card_gap), vec2(right.width(), sources_h));
            let audio_rect = Rect::from_min_max(pos2(right.left(), sources_rect.bottom() + card_gap), right.max);
            column(ui, "right_scene", scene_rect, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                panel_card(ui, |ui| {
                    ui.set_min_height((scene_h - 16.0 * k).max(0.0));
                    self.scenes_part(ui);
                });
            });
            column(ui, "right_sources", sources_rect, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                panel_card(ui, |ui| {
                    let inner_h = (sources_h - 16.0 * k).max(0.0);
                    ui.set_min_height(inner_h);
                    ui.set_max_height(inner_h);
                    self.sources_part(ui, inner_h);
                });
            });
            column(ui, "right_audio", audio_rect, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                panel_card(ui, |ui| {
                    let inner_h = (audio_rect.height() - 16.0 * k).max(0.0);
                    ui.set_min_height(inner_h);
                    ui.set_max_height(inner_h);
                    self.audio_part(ui, inner_h);
                });
            });
        });
    }

    /// El ícono y el nombre, qué está pasando, y los ajustes.
    fn header(&mut self, ui: &mut egui::Ui, rect: Rect, moment: &Moment) {
        let k = scale(ui);
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt("header").max_rect(rect).layout(Layout::left_to_right(Align::Center)));
        let ui = &mut child;
        ui.spacing_mut().item_spacing.x = 8.0 * k;
        let (logo, _) = ui.allocate_exact_size(Vec2::splat(30.0 * k), Sense::hover());
        paint_logo(ui.painter(), crisp(logo), self.is_recording() || self.is_streaming());
        // El nombre, con la sombra de la marca.
        let name = ui.painter().layout_no_wrap("Mirilla".to_owned(), title_font(22.0 * k), colors().title);
        let (place, label) = ui.allocate_exact_size(name.size() + Vec2::splat(2.0 * k), Sense::hover());
        label.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, "Mirilla"));
        let shadow = ui.painter().layout_no_wrap("Mirilla".to_owned(), title_font(22.0 * k), colors().brand);
        ui.painter().galley(place.min + Vec2::splat(2.0 * k), shadow, colors().brand);
        ui.painter().galley(place.min, name, colors().title);
        if moment.on {
            ui.add_space(8.0 * k);
            let ink = if moment.healthy { Color32::WHITE } else { colors().ink };
            let galley = ui.painter().layout_no_wrap(moment.label.clone(), bold_font(17.0 * k), ink);
            let (pill, _) = ui.allocate_exact_size(galley.size() + vec2(24.0, 8.0) * k, Sense::hover());
            ui.painter().rect_filled(pill, 8.0 * k, if moment.healthy { LIVE } else { colors().warn });
            ui.painter().galley(pill.center() - galley.size() / 2.0, galley, ink);
        }
        self.notices_pill(ui, moment);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if icon_button(ui, Icon::Gear, false, true, tr!("Ajustes", "Settings")).clicked() {
                self.open_settings();
            }
            let more = icon_button(ui, Icon::Dots, false, true, tr!("Más", "More"));
            egui::Popup::menu(&more).width(300.0 * k).show(|ui| {
                menu_look(ui, k * 0.86);
                self.more_menu(ui, moment);
            });
            ui.add_space(4.0 * k);
            // Windows la esconde de la captura solo mientras hay algo saliendo.
            let (text, color) = if !self.overlay.capture_hidden_ok {
                (tr!("Windows no pudo ocultarla", "Windows could not hide it"), colors().red)
            } else if moment.on {
                (tr!("Solo la ves vos", "Only you can see it"), colors().accent)
            } else {
                (tr!("Se oculta al grabar o transmitir", "Hidden while recording or streaming"), colors().text_secondary)
            };
            ui.label(RichText::new(text).size(15.0 * k).color(color)).on_hover_text(tr!(
                "Mientras grabás o transmitís, esta ventana y la ventanita no salen en el video.",
                "While you record or stream, this window and the floating bar stay out of the video."
            ));
            if let Some(release) = &self.update {
                let text = tr!("Hay una versión nueva: {}", "New version: {}", release.version);
                if ui.link(RichText::new(text).size(15.0 * k)).clicked() {
                    self.update_dialog = true;
                }
            }
        });
    }

    /// Lo que la maqueta no muestra y el programa ya hacía: queda junto, detrás de los tres puntos.
    fn more_menu(&mut self, ui: &mut egui::Ui, moment: &Moment) {
        let ctx = ui.ctx().clone();
        let mut action = None;
        let keys = |keys: &Option<String>| keys.clone().unwrap_or_default();
        let hotkeys = self.config.hotkeys.clone();
        let mut item = |ui: &mut egui::Ui, text: &str, keys: String, does: Action| {
            if ui.add(Button::new(text).shortcut_text(RichText::new(keys).small().color(colors().text_secondary))).clicked() {
                action = Some(does);
                ui.close();
            }
        };
        item(ui, tr!("Sacar una foto", "Take a screenshot"), keys(&hotkeys.screenshot), Action::Screenshot);
        if moment.streaming {
            let text = if moment.recording { tr!("Terminar de grabar", "Stop recording") } else { tr!("Empezar a grabar", "Start recording") };
            item(ui, text, keys(&hotkeys.record), Action::ToggleRecording);
        } else if moment.on {
            item(ui, tr!("Empezar a transmitir", "Go live"), keys(&hotkeys.stream), Action::ToggleStream);
        }
        if moment.recording {
            let text = if moment.paused { tr!("Seguir grabando", "Resume recording") } else { tr!("Pausar la grabación", "Pause recording") };
            item(ui, text, keys(&hotkeys.pause), Action::TogglePause);
        }
        if !moment.saving {
            let text = if self.is_replaying() { tr!("Apagar la repetición instantánea", "Turn off instant replay") } else { tr!("Prender la repetición instantánea", "Turn on instant replay") };
            item(ui, text, keys(&hotkeys.replay), Action::ToggleReplay);
            if self.is_replaying() {
                item(ui, tr!("Guardar la repetición", "Save the replay"), keys(&hotkeys.save_replay), Action::SaveReplay);
            }
        }
        if let Some(action) = action {
            self.handle(&ctx, action);
        }
        ui.separator();
        if menu_check(ui, &mut self.stream_ui.stats_open, tr!("Estadísticas", "Stats")).clicked() {
            ui.close();
        }
        if menu_check(ui, &mut self.diag_open, tr!("Diagnóstico", "Diagnostics")).clicked() {
            ui.close();
        }
        ui.separator();
        if ui.button(tr!("Abrir la carpeta de grabaciones", "Open the recordings folder")).clicked() {
            crate::platform::sys::open_folder(&self.config.output_dir);
            ui.close();
        }
        let label = if self.update_check.is_some() { tr!("Buscando versiones nuevas…", "Checking for new versions…") } else { tr!("Buscar versiones nuevas", "Check for new versions") };
        if ui.add_enabled(!matches!(self.updating, Updating::Downloading(_)), Button::new(label)).clicked() {
            self.check_for_updates(&ctx, true);
            ui.close();
        }
        ui.separator();
        if ui.button(tr!("Salir", "Exit")).clicked() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// Lo que va debajo de la vista previa: la ayuda y la tarjeta unificada de salida y acciones.
    fn below_preview(&mut self, ui: &mut egui::Ui, moment: &Moment) {
        let k = scale(ui);
        ui.add_space(4.0 * k);
        self.help_line(ui, moment);
        ui.add_space(6.0 * k);
        panel_card(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            // Al solo grabar no hay a dónde transmitir ni calidad de transmisión.
            if !moment.on || moment.streaming {
                self.output_grid(ui, moment);
                if self.config.stream.streams_to(Destination::Twitch) {
                    ui.add_space(8.0 * k);
                    self.stream_info_row(ui);
                }
                ui.add_space(8.0 * k);
                let y = ui.cursor().min.y.round() + 0.5;
                ui.painter().hline(ui.max_rect().x_range(), y, Stroke::new(1.0, colors().panel_line));
                ui.add_space(8.0 * k);
            }
            self.start_buttons(ui, moment);
        });
    }

    /// Destinos a la izquierda y Calidad + «Probar mi PC» a la derecha, separados por una raya.
    fn output_grid(&mut self, ui: &mut egui::Ui, moment: &Moment) {
        let k = scale(ui);
        self.pc_test_tick(ui.ctx());
        let total = ui.available_width();
        // Lo que ocupen los dos destinos, para que ningún nombre pase a otra línea.
        let font = egui::TextStyle::Body.resolve(ui.style());
        let names: f32 = Destination::ALL.iter().map(|to| text_width(ui, to.name(), font.clone()).ceil() + 30.0 * k).sum();
        let left_w = (196.0 * k).min(total * 0.42).max(names + 16.0 * k);
        let divider_gap = 12.0 * k;
        let right_w = (total - left_w - divider_gap * 2.0).max(160.0 * k);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            // Destinos
            let left_rect = ui.allocate_ui_with_layout(vec2(left_w, 56.0 * k), Layout::top_down(Align::Min), |ui| {
                ui.set_min_width(left_w);
                ui.spacing_mut().item_spacing.y = 4.0 * k;
                ui.label(bold(tr!("Destinos", "Destinations")).size(12.5 * k).color(colors().text_secondary));
                ui.add_enabled_ui(!moment.on, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 14.0 * k;
                        for to in Destination::ALL {
                            let mut on = self.config.stream.streams_to(to);
                            if check(ui, &mut on, to.name()).changed() {
                                self.config.stream.stream_to(to, on);
                            }
                        }
                    });
                });
            }).response.rect;
            ui.add_space(divider_gap);
            let x = ui.cursor().min.x.round() + 0.5;
            ui.painter().vline(x, left_rect.top()..=left_rect.bottom(), Stroke::new(1.0, colors().panel_line));
            ui.add_space(divider_gap);
            // Calidad + Probar mi PC
            ui.allocate_ui_with_layout(vec2(right_w, 56.0 * k), Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 4.0 * k;
                ui.label(bold(tr!("Calidad", "Quality")).size(12.5 * k).color(colors().text_secondary));
                self.quality_controls(ui, moment, right_w);
            });
        });
        if let PcTest::Running(since) = self.pc_test {
            ui.add_space(6.0 * k);
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0 * k), Sense::hover());
            let done = (since.elapsed().as_secs_f32() / TEST_FOR.as_secs_f32()).min(0.95);
            ui.painter().rect_filled(rect, 3.0 * k, colors().raised);
            ui.painter().rect_filled(Rect::from_min_size(rect.min, vec2(rect.width() * done, rect.height())), 3.0 * k, colors().accent);
        } else if !moment.on
            && let Some((text, short)) = self.pc_test_result(ui.ctx())
        {
            ui.add_space(4.0 * k);
            ui.add(egui::Label::new(RichText::new(text).size(13.0 * k).color(if short { colors().accent } else { colors().text_secondary })).wrap());
        }
    }

    /// Píldora compacta de avisos y errores en el encabezado con desplegable flotante.
    fn notices_pill(&mut self, ui: &mut egui::Ui, moment: &Moment) {
        let k = scale(ui);
        let dismissed: HashSet<String> = ui.data(|d| d.get_temp(dismissed_notices_id())).unwrap_or_default();
        let notices = self.header_notices(moment, &dismissed);
        if notices.is_empty() {
            return;
        }
        let errors = notices.iter().filter(|n| n.error).count();
        let warns = notices.len() - errors;
        let summary = if errors > 0 {
            let err_txt = if errors == 1 { tr!("1 error", "1 error").to_owned() } else { tr!("{} errores", "{} errors", errors) };
            if warns > 0 {
                let warn_txt = if warns == 1 { tr!("1 aviso", "1 notice").to_owned() } else { tr!("{} avisos", "{} notices", warns) };
                format!("{err_txt} · {warn_txt}")
            } else {
                err_txt
            }
        } else if warns == 1 {
            tr!("1 aviso", "1 notice").to_owned()
        } else {
            tr!("{} avisos", "{} notices", warns)
        };
        ui.add_space(8.0 * k);
        let font = bold_font(13.0 * k);
        let (bg, hover_bg, border, ink) = if errors > 0 {
            (colors().pill_err_bg, colors().pill_err_hover, LIVE.gamma_multiply(0.7), colors().error_ink)
        } else {
            (colors().pill_warn_bg, colors().pill_warn_hover, colors().warn.gamma_multiply(0.55), colors().warn)
        };
        let galley = ui.painter().layout_no_wrap(summary.clone(), font, ink);
        let size = vec2(galley.size().x + 36.0 * k, 30.0 * k);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        let rect = crisp(rect);
        let radius = rect.height() / 2.0;
        let fill = if response.hovered() { hover_bg } else { bg };
        ui.painter().rect(rect, radius, fill, Stroke::new(1.0, border), egui::StrokeKind::Inside);
        ui.painter().circle_filled(pos2(rect.left() + 14.0 * k, rect.center().y), 4.0 * k, ink);
        ui.painter().galley(pos2(rect.left() + 24.0 * k, rect.center().y - galley.size().y / 2.0), galley, ink);
        paint_focus(ui, &response, radius);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, summary.clone()));

        let mut newly_dismissed: Vec<String> = Vec::new();
        let mut clear_all = false;
        egui::Popup::menu(&response)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .width(420.0 * k)
            .show(|ui| {
                dress(ui, k * 0.86);
                ui.spacing_mut().item_spacing.y = 6.0 * k;
                ui.horizontal(|ui| {
                    ui.label(bold(tr!("Avisos y errores", "Notices and errors")).size(13.0 * k).color(colors().text_secondary));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(Button::new(RichText::new(tr!("Descartar todo", "Dismiss all")).size(12.0 * k)).min_size(vec2(0.0, 26.0 * k))).clicked() {
                            clear_all = true;
                            ui.close();
                        }
                    });
                });
                let y = ui.cursor().min.y.round() + 0.5;
                ui.painter().hline(ui.max_rect().x_range(), y, Stroke::new(1.0, colors().panel_line));
                egui::ScrollArea::vertical().max_height(260.0 * k).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 6.0 * k;
                    for item in &notices {
                        let accent = if item.error { LIVE } else { colors().warn };
                        let tag = if item.error { tr!("Error", "Error") } else { tr!("Aviso", "Notice") };
                        let tag_color = if item.error { colors().red } else { colors().warn };
                        let frame_resp = egui::Frame::new()
                            .fill(colors().list_bg)
                            .corner_radius(whole(8.0 * k))
                            .inner_margin(egui::Margin { left: whole(13.0 * k) as i8, right: whole(8.0 * k) as i8, top: whole(7.0 * k) as i8, bottom: whole(7.0 * k) as i8 })
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal_top(|ui| {
                                    let text_w = (ui.available_width() - 30.0 * k).max(80.0 * k);
                                    ui.allocate_ui_with_layout(vec2(text_w, 0.0), Layout::top_down(Align::Min), |ui| {
                                        ui.spacing_mut().item_spacing.y = 2.0 * k;
                                        ui.label(bold(tag).size(11.0 * k).color(tag_color));
                                        ui.add(egui::Label::new(RichText::new(&item.text).size(13.0 * k).color(colors().text)).wrap());
                                    });
                                    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                                        if super::widgets::icon_button_sized(ui, Icon::Close, false, true, tr!("Descartar", "Dismiss"), 0.58).clicked() {
                                            newly_dismissed.push(item.key.clone());
                                        }
                                    });
                                });
                            })
                            .response;
                        let bar = Rect::from_min_size(frame_resp.rect.min, vec2(3.0 * k, frame_resp.rect.height()));
                        ui.painter().rect_filled(bar, 2.0 * k, accent);
                    }
                });
            });
        if clear_all || !newly_dismissed.is_empty() {
            let mut updated = dismissed;
            if clear_all {
                for item in &notices {
                    updated.insert(item.key.clone());
                }
            } else {
                updated.extend(newly_dismissed);
            }
            ui.data_mut(|d| d.insert_temp(dismissed_notices_id(), updated));
        }
    }

    fn header_notices(&self, moment: &Moment, dismissed: &HashSet<String>) -> Vec<HeaderNotice> {
        let mut out = Vec::new();
        if let Some(status) = &self.status
            && status.error
        {
            let key = format!("status:{}", status.seq);
            if !dismissed.contains(&key) {
                out.push(HeaderNotice { key, error: true, text: status.text.clone() });
            }
        }
        for (error, text) in self.warnings(moment) {
            let key = format!("warn:{text}");
            if !dismissed.contains(&key) {
                out.push(HeaderNotice { key, error, text });
            }
        }
        out
    }

    /// El título del stream y la categoría del canal de Twitch, uno al lado del otro. Sin la cuenta
    /// conectada, o conectada sin el permiso, un botón que lleva a conectarla.
    fn stream_info_row(&mut self, ui: &mut egui::Ui) {
        let k = scale(ui);
        let (total, gap, height) = (ui.available_width(), 12.0 * k, 36.0 * k);
        let twitch = &self.config.twitch;
        if !twitch.has_credentials() || !twitch.can_set_category {
            // El título se puede poner igual en YouTube.
            if self.youtube_takes_title() {
                ui.allocate_ui_with_layout(vec2(total, 20.0 * k + height), Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0 * k;
                    self.title_part(ui, vec2(total, height));
                });
                self.youtube_title_note(ui);
                return;
            }
            let text = if twitch.has_credentials() { tr!("Conectá Twitch de nuevo para cambiarlos", "Connect Twitch again to change them") } else { tr!("Conectá tu cuenta de Twitch para ponerlos", "Connect your Twitch account to set them") };
            ui.spacing_mut().item_spacing.y = 4.0 * k;
            heading(ui, total, tr!("Título y categoría", "Title and category"), "", colors().text_secondary);
            if ui.add_sized(vec2(total, height), Button::new(RichText::new(text).size(14.5 * k)).truncate()).clicked() {
                self.open_settings_page(settings_ui::SettingsPage::Stream);
            }
            ui.spacing_mut().item_spacing.y = 0.0;
            return;
        }
        self.read_channel(ui.ctx());
        let right = ((total - gap) * 0.36).clamp(120.0 * k, 260.0 * k);
        let left = total - gap - right;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let part = |ui: &mut egui::Ui, width: f32, add: &mut dyn FnMut(&mut egui::Ui, Vec2)| {
                ui.allocate_ui_with_layout(vec2(width, 20.0 * k + height), Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0 * k;
                    add(ui, vec2(width, height));
                });
            };
            part(ui, left, &mut |ui, size| self.title_part(ui, size));
            ui.add_space(gap);
            part(ui, right, &mut |ui, size| self.category_part(ui, size));
        });
        self.title_trouble(ui);
        self.youtube_title_note(ui);
        if self.config.youtube.has_credentials() && !self.config.youtube.can_set_title {
            let again = tr!("Conectá YouTube de nuevo para cambiar también su título", "Connect YouTube again to change its title too");
            if ui.link(RichText::new(again).size(13.0 * k)).clicked() {
                self.open_settings_page(settings_ui::SettingsPage::Stream);
            }
        }
    }

    /// La categoría que tiene el canal, en un botón que abre la ventana para elegir otra.
    fn category_part(&mut self, ui: &mut egui::Ui, size: Vec2) {
        let k = scale(ui);
        let name = match &self.twitch_state.category {
            _ if self.twitch_state.category_busy => tr!("Buscando…", "Searching…"),
            Some(category) if !category.name.is_empty() => category.name.as_str(),
            _ => tr!("Sin categoría", "No category"),
        };
        heading(ui, size.x, tr!("Categoría", "Category"), "", colors().text_secondary);
        if ui.add_sized(size, Button::new(RichText::new(name).size(14.5 * k)).truncate()).clicked() {
            self.twitch_state.found.clear();
            self.twitch_state.category_error = None;
            ui.data_mut(|d| d.insert_temp(category_draft_id(), CategoryDraft { open: true, ..CategoryDraft::default() }));
        }
    }

    /// La ventana para buscar la categoría del canal y elegirla.
    pub(super) fn category_window(&mut self, ctx: &egui::Context) {
        let id = category_draft_id();
        let mut draft: CategoryDraft = ctx.data(|d| d.get_temp(id)).unwrap_or_default();
        if !draft.open {
            return;
        }
        let state = &self.twitch_state;
        let mut pick = None;
        draft.open = tool_window(ctx, "twitch category", tr!("Categoría de Twitch", "Twitch category"), 440.0, |ui| {
            let k = scale(ui);
            let width = ui.available_width();
            if text_field(ui, &mut draft.text, width, tr!("Escribí el juego", "Type the game"), |edit| edit).changed() {
                draft.typed_at = ui.input(|i| i.time);
            }
            if let Some(error) = &state.category_error {
                ui.add_space(4.0 * k);
                ui.add(egui::Label::new(RichText::new(error).color(colors().red)).wrap());
            }
            ui.add_space(8.0 * k);
            for category in &state.found {
                if ui.add_sized(vec2(width, 44.0 * k), Button::new(category.name.as_str())).clicked() {
                    pick = Some(category.clone());
                }
            }
        });
        let text = draft.text.trim().to_owned();
        if let Some(category) = pick {
            if self.ask_channel(ctx, ChannelAsk::SetCategory(category)) {
                draft.open = false;
                self.twitch_state.found.clear();
                self.twitch_state.category_error = None;
            }
        } else if draft.open {
            // Se busca 400 ms después de la última tecla, con dos letras o más.
            let typing = text.chars().count() >= 2 && text != draft.searched;
            if typing {
                ctx.request_repaint_after(Duration::from_millis(400));
                if ctx.input(|i| i.time) - draft.typed_at >= 0.4 && self.ask_channel(ctx, ChannelAsk::Search(text.clone())) {
                    draft.searched = text;
                    self.twitch_state.found.clear();
                    self.twitch_state.category_error = None;
                }
            }
        }
        ctx.data_mut(|d| d.insert_temp(id, draft));
    }

    /// Qué se puede hacer con la fuente elegida; o lo último que pasó, como una grabación guardada.
    /// Mientras se graba o se transmite, cómo viene, a la derecha.
    fn help_line(&mut self, ui: &mut egui::Ui, moment: &Moment) {
        let k = scale(ui);
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 23.0 * k), Sense::hover());
        let font = FontId::proportional(15.0 * k);
        let mut right = rect.right();
        if moment.on {
            let galley = ui.painter().layout_no_wrap(self.figures(), font.clone(), colors().text_secondary);
            right -= galley.size().x;
            let at = Rect::from_min_size(pos2(right, rect.top()), galley.size());
            let figures = ui.interact(at, ui.scope_id().with("figures"), Sense::click()).on_hover_text(tr!("Clic para ver las estadísticas", "Click for the stats"));
            if figures.clicked() {
                self.stream_ui.stats_open = true;
            }
            ui.painter().galley(at.min, galley, colors().text_secondary);
            right -= 16.0 * k;
        }
        let width = right - rect.left();
        if moment.flushing {
            let galley = line(ui.painter(), &self.flush_text(), font, colors().accent, width);
            ui.painter().galley(rect.min, galley, colors().accent);
            return;
        }
        // Los errores van a la píldora del encabezado; acá solo quedan los avisos informativos
        // (como una grabación o foto guardada) durante unos segundos antes de volver a la ayuda.
        let now = ui.input(|i| i.time);
        let seen_id = egui::Id::unique("mirilla status seen");
        let status = self.status.as_ref().filter(|status| {
            if status.error {
                return false;
            }
            let seen = ui.data(|d| d.get_temp::<(u64, f64)>(seen_id)).filter(|(seq, _)| *seq == status.seq);
            let since = seen.map_or(now, |(_, at)| at);
            if since == now {
                ui.data_mut(|d| d.insert_temp(seen_id, (status.seq, now)));
                ui.ctx().request_repaint_after(Duration::from_secs_f64(NOTICE_FOR + 0.1));
            }
            now - since < NOTICE_FOR
        });
        let (text, color) = match status {
            Some(status) => (status.text.clone(), colors().text_secondary),
            None => (self.source_help(), colors().text_secondary),
        };
        let galley = line(ui.painter(), &text, font, color, width);
        let area = Rect::from_min_size(rect.min, galley.size());
        ui.painter().galley(rect.min, galley, color);
        if text.is_empty() {
            return;
        }
        let file = status.and_then(|s| s.file.clone());
        let response = ui.interact(area, ui.scope_id().with("help"), if file.is_some() { Sense::click() } else { Sense::hover() });
        match file {
            Some(file) => {
                if response.on_hover_text(format!("{text}\n{}", tr!("Clic para mostrarla en la carpeta", "Click to show it in its folder"))).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    crate::platform::sys::show_in_folder(&file);
                }
            }
            None => {
                response.on_hover_text(text);
            }
        }
    }

    /// «60 fps · 0 perdidos · 121 GB»: lo que sale, lo que se pierde y el disco que queda.
    pub(super) fn figures(&self) -> String {
        let fps = self.telemetry.fps.unwrap_or(f64::from(self.config.fps)).round();
        let mut text = tr!("{} fps · {} perdidos", "{} fps · {} lost", fps, self.lost_frames());
        if let Some(free) = *self.telemetry.disk_free.lock().unwrap() {
            text.push_str(&format!(" · {}", disk_text(free)));
        }
        text
    }

    /// Los cuadros que no salieron, por la PC o por la conexión.
    pub(super) fn lost_frames(&self) -> u64 {
        let RecState::Active { session, stream, .. } = &self.rec else { return 0 };
        let lagged = session.shared.encoder.lock().unwrap().as_ref().map_or(0, |e| e.stats().1);
        lagged + stream.as_ref().map_or(0, |client| client.status().dropped_frames)
    }

    fn warnings(&self, moment: &Moment) -> Vec<(bool, String)> {
        let mut out = Vec::new();
        if let Some(free) = *self.telemetry.disk_free.lock().unwrap()
            && disk_level(free) != DiskLevel::Ok
        {
            out.push((false, tr!("Queda poco lugar en el disco: {}.", "The disk is running low: {}.", disk_text(free))));
        }
        if moment.on {
            return out;
        }
        if self.overlay.fullscreen_warning {
            out.push((
                false,
                tr!(
                    "El juego está en pantalla completa: ponelo en «ventana sin bordes» para ver la ventanita encima.",
                    "The game is in exclusive fullscreen: set it to 'borderless window' to see the floating bar over it."
                )
                .to_owned(),
            ));
        }
        if let Some(region) = self.config.scene().capture().and_then(|i| i.kind.capture()).and_then(|c| c.region)
            && let Some(size) = self.shown_session().and_then(crate::capture::Session::capture_size)
            && region.fit(size).is_none()
        {
            out.push((
                false,
                tr!(
                    "La región elegida ya no cabe en la fuente: se muestra en negro para no exponer el resto de la ventana.",
                    "The selected region no longer fits in the source: showing black so the rest of the window is not exposed."
                )
                .to_owned(),
            ));
        }
        if !self.overlay.capture_hidden_ok {
            out.push((
                true,
                tr!(
                    "Windows no pudo ocultar Mirilla: el público puede ver la ventanita.",
                    "Windows could not hide Mirilla: viewers may see the floating bar."
                )
                .to_owned(),
            ));
        }
        if let Some(warning) = &self.hotkey_warning {
            out.push((false, warning.clone()));
        }
        if self.config.video_encoder == crate::config::EncoderPreference::Software || self.telemetry.encoder.as_deref().is_some_and(crate::perf::is_software_encoder) {
            out.push((false, tr!("El video lo arma el procesador: el juego puede andar más lento.", "The video is encoded on the CPU: the game may run slower.").to_owned()));
        }
        out
    }

    fn start_buttons(&mut self, ui: &mut egui::Ui, moment: &Moment) {
        let k = scale(ui);
        let ctx = ui.ctx().clone();
        let height = 44.0 * k;
        let hint = |hotkey: &Option<String>, second: &Option<String>| hotkey_hint(hotkey, second);
        let keys = self.config.hotkeys.clone();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0 * k;
            let small = |ui: &egui::Ui, text: &str| (text_width(ui, text, bold_font(14.5 * k)) + 28.0 * k).max(102.0 * k);
            let big = |text: &str| Button::new(bold(text).size(16.5 * k));
            if moment.on {
                let end = tr!("Terminar", "End");
                let width = small(ui, end);
                let back = toned(ui, Tone::Primary, |ui| {
                    ui.add_sized(vec2(ui.available_width() - width - 10.0 * k, height), Button::new(bold(tr!("Volver a la ventanita", "Back to the floating bar")).size(15.5 * k)))
                });
                if back.on_hover_text(hint(&keys.toggle_overlay, &keys.second.toggle_overlay)).clicked() {
                    self.overlay.collapse_to_bar();
                    self.apply_overlay_mode(&ctx);
                }
                if ui.add_sized(vec2(width, height), Button::new(bold(end).size(14.5 * k))).clicked() {
                    self.end_session(&ctx);
                }
                return;
            }
            let record = if moment.saving { tr!("Guardando…", "Saving…") } else { tr!("Solo grabar", "Just record") };
            let record_w = small(ui, record);
            let also_text = tr!("Grabar también", "Record too");
            let also_w = 22.0 * k + 8.0 * k + text_width(ui, also_text, egui::TextStyle::Body.resolve(ui.style()));
            let ready = self.config.stream.primary_enabled;
            let text = if ready { tr!("Empezar a transmitir", "Go live") } else { tr!("Elegí Twitch o YouTube", "Choose Twitch or YouTube") };
            let wide = vec2((ui.available_width() - record_w - also_w - 20.0 * k).max(150.0 * k), height);
            let start = if ready {
                ui.add_enabled_ui(!moment.saving, |ui| toned(ui, Tone::Live, |ui| ui.add_sized(wide, big(text)))).inner
            } else {
                // Apagado, pero se lee: dice qué falta.
                let (rect, response) = ui.allocate_exact_size(wide, Sense::hover());
                ui.painter().rect_filled(rect, 10.0 * k, colors().raised);
                ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, bold_font(16.5 * k), colors().text_secondary);
                response
            };
            if start.on_hover_text(hint(&keys.stream, &keys.second.stream)).clicked() && ready {
                self.handle(&ctx, Action::ToggleStream);
            }
            check(ui, &mut self.config.auto_record_when_streaming, also_text).on_hover_text(tr!(
                "Graba también un archivo MP4 local mientras transmitís.",
                "Also records a local MP4 file while streaming."
            ));
            let button = Button::new(bold(record).size(14.5 * k));
            let record = ui.add_enabled_ui(!moment.saving, |ui| ui.add_sized(vec2(record_w, height), button)).inner;
            if record.on_hover_text(hint(&keys.record, &keys.second.record)).clicked() {
                self.handle(&ctx, Action::ToggleRecording);
            }
        });
    }

    /// Termina lo que está saliendo: la transmisión (preguntando, si está puesto así), o la grabación
    /// y la repetición.
    pub(super) fn end_session(&mut self, ctx: &egui::Context) {
        if self.stream_ui.flushing {
            self.discard_delay_and_stop(ctx);
        } else if self.is_streaming() {
            self.handle(ctx, Action::ToggleStream);
        } else if self.is_recording() {
            self.stop_recording(ctx);
        } else if self.is_replaying() {
            self.stop_replay(ctx);
        }
    }

    /// Las cuatro calidades comunes, con «Probar mi PC» al lado.
    fn quality_controls(&mut self, ui: &mut egui::Ui, moment: &Moment, width: f32) {
        const COMMON: [(Resolution, u32); 4] = [(Resolution::P1080, 60), (Resolution::P1080, 30), (Resolution::P720, 60), (Resolution::P720, 30)];
        let k = scale(ui);
        let advised = match self.pc_test {
            PcTest::Done { resolution, fps, .. } => Some((resolution, fps)),
            _ => None,
        };
        let name = |(resolution, fps): (Resolution, u32)| {
            let mut text = tr!("{} a {} fps", "{} at {} fps", resolution.label(), fps);
            if advised == Some((resolution, fps)) {
                text.push_str(tr!(" (recomendada)", " (recommended)"));
            }
            text
        };
        let now = (self.config.resolution, self.config.fps);
        let recording_2k = self.config.records_2k_only() && !self.config.canvas.is_vertical();
        let only_2k = tr!("1440p a 60 fps, solo para grabar", "1440p at 60 fps, recording only");
        let shown = match (self.config.canvas.size(), now.0) {
            _ if recording_2k => only_2k.to_owned(),
            (Some((w, h)), _) | (None, Resolution::Custom(w, h)) => tr!("{} a {} fps", "{} at {} fps", format!("{w}×{h}"), now.1),
            _ => name(now),
        };
        let (mut chosen, mut chosen_2k) = (None, false);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0 * k;
            let test = if matches!(self.pc_test, PcTest::Running(_)) { tr!("Probando…", "Testing…") } else { tr!("Probar mi PC", "Test my PC") };
            let button = if moment.on { 0.0 } else { text_width(ui, tr!("Probar mi PC", "Test my PC"), FontId::proportional(13.5 * k)) + 26.0 * k };
            let list = (width - button - if moment.on { 0.0 } else { 8.0 * k }).max(110.0 * k);
            ui.add_enabled_ui(!moment.on, |ui| {
                select(ui, "quality list", list, &shown, |ui| {
                    if ui.selectable_label(recording_2k, only_2k).on_hover_text(tr!("Si transmitís con esta calidad elegida, el vivo sale con la última que usaste para transmitir.", "If you stream with this quality picked, the live goes out with the last one you streamed with.")).clicked() {
                        chosen_2k = true;
                    }
                    for option in COMMON {
                        if ui.selectable_label(option == now && !recording_2k && !self.config.canvas.is_vertical(), name(option)).clicked() {
                            chosen = Some(option);
                        }
                    }
                })
            });
            if !moment.on
                && ui.add_sized(vec2(button, 36.0 * k), Button::new(RichText::new(test).size(13.5 * k))).on_hover_text(tr!("Mira si tu placa puede armar el video y elige una calidad que ande bien.", "Checks whether your graphics card can encode the video and picks a quality that runs well.")).clicked()
                && !matches!(self.pc_test, PcTest::Running(_))
            {
                self.pc_test = PcTest::Running(Instant::now());
            }
        });
        if chosen_2k {
            // Primero lo que se venía usando, antes de que `set_quality` lo pise.
            self.config.choose_2k_recording();
            let remembered = self.config.stream_quality;
            self.set_quality(ui.ctx(), Config::RECORDING_2K.0, Config::RECORDING_2K.1);
            (self.config.record_only_2k, self.config.stream_quality) = (true, remembered);
        }
        if let Some((resolution, fps)) = chosen {
            self.set_quality(ui.ctx(), resolution, fps);
        }
    }

    fn set_quality(&mut self, ctx: &egui::Context, resolution: Resolution, fps: u32) {
        (self.config.resolution, self.config.fps) = (resolution, fps);
        self.config.record_only_2k = false;
        if self.config.canvas.is_vertical() {
            self.config.canvas = crate::scene::CanvasMode::default();
            let (mode, layout) = (self.config.canvas, self.config.vertical_layout);
            self.config.scenes.iter_mut().for_each(|scene| scene.apply_canvas(mode, layout));
            self.load_scene_into_legacy();
            self.restart_preview(ctx);
        }
    }

    /// Termina la prueba cuando ya se sabe qué codificadores hay, y pone la calidad que recomienda.
    fn pc_test_tick(&mut self, ctx: &egui::Context) {
        let PcTest::Running(since) = self.pc_test else { return };
        // Una sesión que empezó con la prueba corriendo ya eligió su calidad: la prueba no la pisa.
        if self.is_session_active() {
            self.pc_test = PcTest::Not;
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(33));
        let Some(catalog) = encoder_catalog(ctx).filter(|_| since.elapsed() >= TEST_FOR) else { return };
        let hardware = catalog.encoders(VideoCodec::H264, self.config.gpu_adapter).iter().any(|e| e.hardware);
        let targets = self.config.stream.destinations().len().max(1);
        let advice = crate::perf::recommend_quality(hardware, settings_ui::upload_kbps(ctx), targets);
        self.config.stream.video_bitrate_kbps = advice.bitrate_kbps;
        self.set_quality(ctx, advice.resolution, advice.fps);
        self.pc_test = PcTest::Done { resolution: advice.resolution, fps: advice.fps, hardware };
    }

    /// Lo que se ve de la prueba, y si algo no alcanza.
    fn pc_test_result(&self, ctx: &egui::Context) -> Option<(String, bool)> {
        let PcTest::Done { hardware, .. } = self.pc_test else { return None };
        let to: Vec<&str> = self.config.stream.destinations().into_iter().map(Destination::name).collect();
        if let Some(upload) = settings_ui::upload_kbps(ctx) {
            let check = crate::perf::check_upload_sufficient(upload, self.config.stream.video_bitrate_kbps, to.len());
            let mbps = f64::from(upload) / 1000.0;
            let text = if to.is_empty() {
                tr!("Subida: {} Mbps.", "Upload: {} Mbps.", mbps)
            } else if check.enough {
                tr!("Subida: {} Mbps. Alcanza para {}.", "Upload: {} Mbps. Enough for {}.", mbps, to.join(tr!(" y ", " and ")))
            } else if to.len() > 1 && crate::perf::check_upload_sufficient(upload, self.config.stream.video_bitrate_kbps, 1).enough {
                tr!("Subida: {} Mbps. Alcanza para una sola plataforma.", "Upload: {} Mbps. Enough for just one platform.", mbps)
            } else {
                tr!("Subida: {} Mbps. No alcanza para {}.", "Upload: {} Mbps. Not enough for {}.", mbps, to.join(tr!(" ni ", " or ")))
            };
            return Some((text, !to.is_empty() && !check.enough));
        }
        Some(if hardware {
            (tr!("Tu placa de video arma el video: esa calidad debería andar bien.", "Your graphics card encodes the video: that quality should run well.").to_owned(), false)
        } else {
            (tr!("No hay una placa que arme el video, así que lo hace el procesador.", "No graphics card can encode the video, so the CPU does it.").to_owned(), true)
        })
    }
}

/// Lo que se escribe en la ventana de categoría: si está abierta, el texto, cuándo se tocó por
/// última vez y lo que ya se buscó.
#[derive(Clone, Default)]
pub(super) struct CategoryDraft {
    pub open: bool,
    pub text: String,
    pub typed_at: f64,
    pub searched: String,
}

/// Dónde se guarda `CategoryDraft` mientras Mirilla corre.
pub(super) fn category_draft_id() -> egui::Id {
    egui::Id::unique("mirilla twitch category draft")
}

/// «121 GB»: sin decimales cuando sobra, para que entre en un renglón.
pub(super) fn disk_text(free: u64) -> String {
    if free >= 10 * GIB { format!("{} GB", free / GIB) } else { format_bytes(free) }
}
