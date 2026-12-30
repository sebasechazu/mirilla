//! Los Ajustes: seis páginas, lo común a la vista y lo técnico en «Avanzado», como en
//! `docs/maqueta.html`. Lo que se cambia vale al cerrar.

use eframe::egui::{self, Align, Button, FontId, Layout, Rect, RichText, Sense, Stroke, Vec2, pos2, vec2};

use std::path::PathBuf;

use super::audio_ui::ChannelId;
use super::icons::Icon;
use super::output_ui;
use super::theme::*;
use crate::config::ColorTheme;
use super::widgets::{check, combo, icon_button, number, select, text_field};
use super::{Action, App, hotkey_actions};
use crate::audio::Device;
use crate::config::{Config, DELAY_RANGE, Destination, HOTKEY_ACTIONS, MAX_EXTRA_TARGETS, Quality, RateControl};
use crate::hotkeys;
use crate::i18n::{Language, tr};
use crate::twitch::SignIn;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum SettingsPage {
    General,
    Stream,
    Output,
    Audio,
    Video,
    Hotkeys,
}

impl SettingsPage {
    pub(super) const ALL: [Self; 6] = [Self::General, Self::Stream, Self::Output, Self::Audio, Self::Video, Self::Hotkeys];

    fn name(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Stream => tr!("Transmisión", "Stream"),
            Self::Output => tr!("Grabación", "Recording"),
            Self::Audio => "Audio",
            Self::Video => "Video",
            Self::Hotkeys => tr!("Atajos", "Hotkeys"),
        }
    }
}

/// Los Ajustes cambian una copia, que se aplica al cerrarlos.
pub(super) struct SettingsDialog {
    pub(super) draft: Config,
    pub(super) page: SettingsPage,
    /// The hotkey row waiting for a key combination.
    pub(super) capturing: Option<usize>,
    /// Las claves que se ven, en el orden de `Destination::ALL`.
    pub(super) shown_keys: [bool; 2],
    /// The size of what is captured now, for the actual output size and bitrate the settings
    /// would give.
    pub(super) source: Option<(u32, u32)>,
}

/// Opens a web page in the default browser.
pub(super) fn open_url(url: &str) {
    crate::platform::sys::open_url(url);
}

pub(super) fn file_dialog(frame: &eframe::Frame) -> rfd::FileDialog {
    // Windows keeps an owned modal dialog above its owner and disables input to the owner.
    rfd::FileDialog::new().set_parent(frame)
}

/// Whether a settings page is locked while recording or streaming.
pub(super) fn locked_during_session(page: SettingsPage) -> bool {
    matches!(page, SettingsPage::Stream | SettingsPage::Output | SettingsPage::Video)
}

/// La subida que se escribió en Transmisión › Avanzado, para saber si alcanza. No se mide: hacerlo
/// sería mandar datos a un servidor.
pub(super) fn upload_kbps(ctx: &egui::Context) -> Option<u32> {
    ctx.data(|d| d.get_temp::<u32>(upload_id())).filter(|&kbps| kbps > 0)
}

fn upload_id() -> egui::Id {
    egui::Id::unique("mirilla_test_upload_kbps")
}

// ------------------------------------------------------------------ piezas de una página

/// Un renglón: el nombre a la izquierda y lo que ponga `add`, que recibe el ancho que queda.
pub(super) fn setting<R>(ui: &mut egui::Ui, name: &str, add: impl FnOnce(&mut egui::Ui, f32) -> R) -> R {
    let k = scale(ui);
    ui.allocate_ui_with_layout(vec2(ui.available_width(), 52.0 * k), Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_height(52.0 * k);
        ui.spacing_mut().item_spacing.x = 8.0 * k;
        let width = (208.0 * k).min(ui.available_width() * 0.42);
        let galley = ui.painter().layout(name.to_owned(), egui::TextStyle::Body.resolve(ui.style()), colors().text, width);
        let (rect, _) = ui.allocate_exact_size(vec2(width, galley.size().y.max(44.0 * k)), Sense::hover());
        ui.painter().galley(pos2(rect.left(), rect.center().y - galley.size().y / 2.0), galley, colors().text);
        ui.add_space(4.0 * k);
        let rest = ui.available_width();
        add(ui, rest)
    })
    .inner
}

/// Un botón por tema, con sus colores a la vista. Devuelve el que se toca.
fn theme_picker(ui: &mut egui::Ui, chosen: ColorTheme) -> Option<ColorTheme> {
    let k = scale(ui);
    let mut picked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0) * k;
        for theme in ColorTheme::ALL {
            let (rect, response) = ui.allocate_exact_size(vec2(190.0, 44.0) * k, Sense::click());
            let (fill, stripes, text) = swatches(theme);
            let on = theme == chosen;
            let edge = if on { Stroke::new(3.0 * k, colors().accent) } else { Stroke::new(1.0, colors().border) };
            ui.painter().rect(rect, 2.0 * k, fill, edge, egui::StrokeKind::Inside);
            for (i, color) in stripes.into_iter().enumerate() {
                let at = pos2(rect.left() + (10.0 + 8.0 * i as f32) * k, rect.center().y - 11.0 * k);
                ui.painter().rect_filled(Rect::from_min_size(at, vec2(8.0, 22.0) * k), 0.0, color);
            }
            let font = if on { bold_font(15.0 * k) } else { FontId::proportional(15.0 * k) };
            ui.painter().text(pos2(rect.left() + 44.0 * k, rect.center().y), egui::Align2::LEFT_CENTER, theme.name(), font, text);
            paint_focus(ui, &response, 2.0 * k);
            response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, theme.name()));
            if response.clicked() {
                picked = Some(theme);
            }
        }
    });
    picked
}

/// Un renglón con una casilla sola.
pub(super) fn mark(ui: &mut egui::Ui, on: &mut bool, text: &str) -> egui::Response {
    let k = scale(ui);
    ui.allocate_ui_with_layout(vec2(ui.available_width(), 48.0 * k), Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_height(48.0 * k);
        check(ui, on, text)
    })
    .inner
}

/// El título de un grupo de renglones.
pub(super) fn heading(ui: &mut egui::Ui, text: &str) {
    let k = scale(ui);
    ui.add_space(14.0 * k);
    ui.label(bold(text).size(17.0 * k));
    ui.add_space(2.0 * k);
}

/// La unidad de un número, a su derecha.
pub(super) fn unit(ui: &mut egui::Ui, text: &str) {
    ui.label(text);
}

/// Algo para tener en cuenta de lo que se eligió arriba.
pub(super) fn aside(ui: &mut egui::Ui, text: &str, warning: bool) {
    let k = scale(ui);
    let color = if warning { colors().warn } else { colors().text_secondary };
    ui.add(egui::Label::new(RichText::new(text).size(15.0 * k).color(color)).wrap());
    ui.add_space(8.0 * k);
}

/// «Avanzado»: lo técnico de la página, cerrado hasta que se lo toca.
fn advanced<R>(ui: &mut egui::Ui, page: SettingsPage, add: impl FnOnce(&mut egui::Ui) -> R) {
    let k = scale(ui);
    ui.add_space(14.0 * k);
    let y = ui.cursor().min.y.round() + 0.5;
    ui.painter().hline(ui.max_rect().x_range(), y, Stroke::new(1.0, colors().line));
    let id = advanced_id(page);
    let mut open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 51.0 * k), Sense::click());
    if response.clicked() {
        open = !open;
        ui.data_mut(|d| d.insert_temp(id, open));
    }
    let c = pos2(rect.left() + 5.0 * k, rect.center().y);
    let s = 5.0 * k;
    let points = if open {
        vec![c + vec2(-s, -s * 0.6), c + vec2(s, -s * 0.6), c + vec2(0.0, s)]
    } else {
        vec![c + vec2(-s * 0.6, -s), c + vec2(s, 0.0), c + vec2(-s * 0.6, s)]
    };
    ui.painter().add(egui::Shape::convex_polygon(points, colors().text, Stroke::NONE));
    let galley = ui.painter().layout_no_wrap(tr!("Avanzado", "Advanced").to_owned(), bold_font(17.0 * k), colors().text);
    ui.painter().galley(pos2(rect.left() + 18.0 * k, rect.center().y - galley.size().y / 2.0), galley, colors().text);
    paint_focus(ui, &response, 4.0);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tr!("Avanzado", "Advanced")));
    if open {
        add(ui);
    }
}

/// Dónde queda si «Avanzado» está abierto en `page`.
pub(super) fn advanced_id(page: SettingsPage) -> egui::Id {
    egui::Id::unique(("mirilla advanced", page as usize))
}

/// Un botón de texto adentro de una página, del ancho que necesite.
pub(super) fn small_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add(Button::new(text).min_size(vec2(0.0, 44.0 * scale(ui))))
}

/// Cuánto ocupa `small_button`, para dejarle el lugar.
fn small_button_width(ui: &egui::Ui, text: &str) -> f32 {
    super::widgets::button_width(ui, text) + 2.0
}

// ------------------------------------------------------------------ las páginas

impl App {
    /// Los Ajustes, encima de la pantalla grande. Con la «×», con Escape o tocando afuera se cierran
    /// y queda lo que se cambió.
    pub(super) fn settings_dialog(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        if self.settings.is_none() {
            return;
        }
        // A recording may have started or stopped since the dialog opened.
        self.sync_hotkeys();
        let Some(mut dialog) = self.settings.take() else { return };
        // Read before the dialog runs: Escape there ends the wait for a hotkey, and must not then
        // also close the dialog.
        let capturing = dialog.capturing.is_some();
        let screen = ctx.content_rect().size();
        let k = ((screen.x - 24.0) / 860.0).min((screen.y - 24.0) / 640.0).min(super::main_ui::main_scale(screen).max(0.9)).max(0.6);
        let mut close = false;
        let response = egui::Modal::new(egui::Id::unique("settings"))
            .frame(dialog_frame(0))
            .backdrop_color(colors().backdrop)
            .show(ctx, |ui| {
                dress(ui, k);
                ui.spacing_mut().item_spacing.y = 0.0;
                // De tamaño fijo: ninguna página lo agranda.
                let (rect, _) = ui.allocate_exact_size(vec2(856.0, 636.0) * k, Sense::hover());
                close = self.settings_body(ui, crisp(rect), &mut dialog, frame);
            });
        self.settings = Some(dialog);
        if close || (response.should_close() && !capturing) {
            self.close_settings();
        }
    }

    /// Cierra los Ajustes y aplica lo que se cambió.
    pub(super) fn close_settings(&mut self) {
        let Some(dialog) = self.settings.take() else { return };
        self.settings_page = dialog.page;
        self.apply_settings(dialog.draft);
        self.sync_hotkeys();
    }

    /// El título, las páginas a la izquierda y la elegida. Si se pidió cerrar.
    fn settings_body(&mut self, ui: &mut egui::Ui, rect: Rect, dialog: &mut SettingsDialog, frame: &eframe::Frame) -> bool {
        let k = scale(ui);
        let painter = ui.painter().clone();
        let top = (rect.top() + 65.0 * k).round();
        let side = (rect.left() + 180.0 * k).round();
        painter.hline(rect.x_range(), top + 0.5, Stroke::new(1.0, colors().line));
        painter.vline(side + 0.5, top..=rect.bottom(), Stroke::new(1.0, colors().line));
        painter.text(pos2(rect.left() + 18.0 * k, (rect.top() + top) / 2.0), egui::Align2::LEFT_CENTER, tr!("Ajustes", "Settings"), title_font(20.0 * k), colors().title);
        let corner = Rect::from_center_size(pos2(rect.right() - 32.0 * k, (rect.top() + top) / 2.0), Vec2::splat(44.0 * k));
        let close = ui.scope_builder(egui::UiBuilder::new().max_rect(corner), |ui| icon_button(ui, Icon::Close, false, true, tr!("Cerrar", "Close")).clicked()).inner;

        let mut at = pos2(rect.left() + 12.0 * k, top + 12.0 * k);
        for page in SettingsPage::ALL {
            let row = crisp(Rect::from_min_size(at, vec2(side - rect.left() - 24.0 * k, 44.0 * k)));
            at.y += 48.0 * k;
            let response = ui.interact(row, ui.scope_id().with(page as usize), Sense::click());
            let on = dialog.page == page;
            if on {
                painter.rect(row, 10.0 * k, colors().raised, Stroke::new(1.0, colors().accent), egui::StrokeKind::Inside);
            } else if response.hovered() {
                painter.rect_filled(row, 10.0 * k, colors().raised);
            }
            paint_focus(ui, &response, 10.0 * k);
            let font = if on { bold_font(16.0 * k) } else { FontId::proportional(16.0 * k) };
            painter.text(pos2(row.left() + 15.0 * k, row.center().y), egui::Align2::LEFT_CENTER, page.name(), font, colors().text);
            response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, page.name()));
            if response.clicked() {
                // A hotkey wait only makes sense on its own page.
                (dialog.page, dialog.capturing) = (page, None);
            }
        }

        let body = Rect::from_min_max(pos2(side + 1.0, top + 1.0), rect.max - vec2(2.0, 4.0) * k);
        let mut page_ui = ui.new_child(egui::UiBuilder::new().id_salt(("page", dialog.page as usize)).max_rect(body).layout(Layout::top_down(Align::Min)));
        egui::ScrollArea::vertical().id_salt("settings page").auto_shrink([false, false]).show(&mut page_ui, |ui| {
            egui::Frame::new().inner_margin(egui::Margin { left: whole(24.0 * k) as i8, right: whole(24.0 * k) as i8, top: whole(14.0 * k) as i8, bottom: whole(20.0 * k) as i8 }).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let locked = self.is_session_active() && locked_during_session(dialog.page);
                if locked {
                    aside(ui, tr!("Se puede cambiar al terminar.", "You can change this when you finish."), false);
                }
                // Transmisión lleva algo que sí se puede: conectar el chat.
                ui.add_enabled_ui(!locked || dialog.page == SettingsPage::Stream, |ui| match dialog.page {
                    SettingsPage::General => self.general_page(ui, dialog),
                    SettingsPage::Stream => self.stream_page(ui, dialog, locked),
                    SettingsPage::Output => self.recording_page(ui, dialog, frame),
                    SettingsPage::Audio => self.audio_page(ui, dialog),
                    SettingsPage::Video => self.video_page(ui, dialog),
                    SettingsPage::Hotkeys => hotkeys_page(ui, dialog),
                });
            });
        });
        close
    }

    fn general_page(&mut self, ui: &mut egui::Ui, dialog: &mut SettingsDialog) {
        let c = &mut dialog.draft;
        heading(ui, tr!("Colores", "Colors"));
        if let Some(theme) = theme_picker(ui, c.theme) {
            // Se ve al toque, sin esperar a que se cierren los Ajustes.
            (c.theme, self.config.theme) = (theme, theme);
            set_theme(ui.ctx(), theme);
            let _ = self.config.save();
        }
        ui.add_space(scale(ui) * 10.0);
        setting(ui, tr!("Idioma", "Language"), |ui, width| {
            let options: Vec<_> = std::iter::once(None).chain(Language::ALL.map(Some)).collect();
            let name = |l: Option<Language>| l.map_or(tr!("Automático", "Automatic"), Language::name).to_owned();
            combo(ui, "language", &mut c.language, &options, name, width);
        });
        mark(ui, &mut c.minimize_to_tray, tr!("Minimizar a la bandeja", "Minimize to the tray"));
        mark(ui, &mut c.notifications, tr!("Mostrar notificaciones", "Show notifications"));
        mark(ui, &mut c.chat_sound, tr!("Sonido al entrar un mensaje de chat", "Play a sound on new chat messages")).on_hover_text(tr!(
            "Suena solo para vos y no sale en la grabación ni en la transmisión.",
            "Only you hear it; it stays out of recordings and streams."
        ));
        mark(ui, &mut c.confirm_stream_start, tr!("Preguntar antes de empezar a transmitir", "Ask before going live"));
        mark(ui, &mut c.confirm_stream_stop, tr!("Preguntar antes de terminar la transmisión", "Ask before ending the stream"));
        ui.add_enabled_ui(c.auto_record_when_streaming, |ui| {
            mark(ui, &mut c.keep_recording_when_stream_stops, tr!("Seguir grabando al cortar la transmisión", "Keep recording when the stream ends"));
        });
        mark(ui, &mut c.check_updates, tr!("Buscar versiones nuevas al abrir", "Check for new versions at startup"));
        mark(ui, &mut c.stream_deck, tr!("Permitir control local (Stream Deck)", "Allow local control (Stream Deck)")).on_hover_text(tr!(
            "Abre el canal local \\\\.\\pipe\\mirilla-control solo para tu usuario de Windows (sin red).",
            "Opens the local named pipe \\\\.\\pipe\\mirilla-control for your Windows user only (no network)."
        ));
    }

    fn stream_page(&mut self, ui: &mut egui::Ui, dialog: &mut SettingsDialog, locked: bool) {
        let SettingsDialog { draft: c, shown_keys, .. } = dialog;
        for (n, to) in Destination::ALL.into_iter().enumerate() {
            ui.add_enabled_ui(!locked, |ui| destination_rows(ui, c, n, to, shown_keys));
            if to == Destination::Twitch {
                self.twitch_rows(ui, c);
            } else if to == Destination::YouTube {
                self.youtube_rows(ui, c);
            }
        }
        ui.add_enabled_ui(!locked, |ui| connection_rows(ui, c, shown_keys));
    }

    /// El chat y las alertas de Twitch, que se leen con la cuenta de cada uno. Se conectan también
    /// en vivo, y vale enseguida: no espera a que se cierren los Ajustes.
    fn twitch_rows(&mut self, ui: &mut egui::Ui, c: &mut Config) {
        let k = scale(ui);
        let title = tr!("Chat y alertas", "Chat and alerts");
        if c.twitch.has_credentials() {
            let leave = setting(ui, title, |ui, width| {
                let leave = tr!("Desconectar", "Disconnect");
                let room = width - small_button_width(ui, leave) - 8.0 * k;
                let who = if c.twitch.login.is_empty() { &c.twitch.user_id } else { &c.twitch.login };
                let text = tr!("Conectado como {}", "Connected as {}", who);
                ui.scope(|ui| {
                    ui.set_max_width(room);
                    ui.add(egui::Label::new(RichText::new(text).color(colors().green)).truncate());
                });
                small_button(ui, leave).clicked()
            });
            if leave {
                self.disconnect_twitch();
                c.twitch.sign_out();
            }
            if !c.twitch.can_set_category {
                aside(
                    ui,
                    tr!(
                        "Para cambiar el título y la categoría desde Mirilla, desconectá y volvé a conectar la cuenta.",
                        "To change the title and the category from Mirilla, disconnect and connect the account again."
                    ),
                    false,
                );
            }
            return;
        }
        let state = self.twitch_state.sign_in.clone();
        if let SignIn::Waiting { code, page } = &state {
            let cancel = setting(ui, title, |ui, _| {
                ui.add(egui::Label::new(bold(code).size(26.0 * k).color(colors().accent)).extend());
                ui.add_space(4.0 * k);
                // Queda dicho que se copió, hasta que venga otro código.
                let id = egui::Id::unique(("mirilla twitch code", code.as_str()));
                let copied = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
                if small_button(ui, if copied { tr!("Copiado", "Copied") } else { tr!("Copiar", "Copy") }).clicked() {
                    ui.ctx().copy_text(code.clone());
                    ui.data_mut(|d| d.insert_temp(id, true));
                }
                small_button(ui, tr!("Cancelar", "Cancel")).clicked()
            });
            aside(
                ui,
                tr!(
                    "Se abrió Twitch en tu navegador. Entrá con tu cuenta, fijate que el código sea este y aceptá.",
                    "Twitch opened in your browser. Sign in, check that the code is this one, and accept."
                ),
                false,
            );
            if ui.link(RichText::new(tr!("Abrir la página de Twitch otra vez", "Open the Twitch page again")).size(15.0 * k)).clicked() {
                open_url(page);
            }
            if cancel {
                self.cancel_twitch();
            }
            return;
        }
        let asking = state == SignIn::Asking;
        let connect = setting(ui, title, |ui, _| {
            let text = match &state {
                SignIn::Asking => tr!("Conectando…", "Connecting…"),
                SignIn::Failed(_) => tr!("Reintentar", "Try again"),
                _ => tr!("Conectar", "Connect"),
            };
            ui.add_enabled_ui(!asking, |ui| small_button(ui, text)).inner.clicked()
        });
        if let SignIn::Failed(text) = &state {
            aside(ui, text, true);
        } else {
            aside(
                ui,
                tr!(
                    "Se abre Twitch en tu navegador para que aceptes con tu cuenta. Mirilla lee el chat y las alertas, y puede cambiar el título y la categoría. No escribe en el chat.",
                    "Twitch opens in your browser for you to accept with your account. Mirilla reads the chat and the alerts, and can change the title and the category. It does not write in the chat."
                ),
                false,
            );
        }
        if self.is_streaming() {
            aside(ui, tr!("Si transmitís la pantalla entera, el público ve esa página.", "If you stream the whole screen, viewers see that page."), true);
        }
        if connect {
            self.config.twitch.client_id.clone_from(&c.twitch.client_id);
            self.connect_twitch(ui.ctx());
        }
    }

    /// El chat y el título de YouTube, con OAuth de escritorio.
    fn youtube_rows(&mut self, ui: &mut egui::Ui, c: &mut Config) {
        use crate::youtube::YouTubeSignIn;
        let k = scale(ui);
        let title = tr!("Chat de YouTube", "YouTube chat");
        if c.youtube.has_credentials() {
            let leave = setting(ui, title, |ui, width| {
                let leave = tr!("Desconectar", "Disconnect");
                let room = width - small_button_width(ui, leave) - 8.0 * k;
                let who = if c.youtube.channel_title.is_empty() { &c.youtube.channel_id } else { &c.youtube.channel_title };
                let text = tr!("Conectado como {}", "Connected as {}", who);
                ui.scope(|ui| {
                    ui.set_max_width(room);
                    ui.add(egui::Label::new(RichText::new(text).color(colors().green)).truncate());
                });
                small_button(ui, leave).clicked()
            });
            if leave {
                self.disconnect_youtube();
                c.youtube.sign_out();
            }
            return;
        }
        let state = self.youtube_state.sign_in.clone();
        if state == YouTubeSignIn::Waiting {
            let cancel = setting(ui, title, |ui, _| {
                ui.label(RichText::new(tr!("Esperando al navegador…", "Waiting for browser…")).color(colors().accent));
                small_button(ui, tr!("Cancelar", "Cancel")).clicked()
            });
            aside(
                ui,
                tr!(
                    "Se abrió Google en tu navegador. Aceptá el permiso y volvé a Mirilla.",
                    "Google opened in your browser. Accept the permission and return to Mirilla."
                ),
                false,
            );
            if cancel {
                self.cancel_youtube();
            }
            return;
        }
        let has_id = !c.youtube.client_id.trim().is_empty();
        let connect = setting(ui, title, |ui, _| {
            let text = match &state {
                YouTubeSignIn::Failed(_) => tr!("Reintentar", "Try again"),
                _ => tr!("Conectar", "Connect"),
            };
            ui.add_enabled_ui(has_id, |ui| small_button(ui, text)).inner.clicked()
        });
        if let YouTubeSignIn::Failed(text) = &state {
            aside(ui, text, true);
        } else if !has_id {
            aside(
                ui,
                tr!(
                    "Para leer el chat de YouTube, pegá tu ID de cliente OAuth de escritorio en Avanzado.",
                    "To read YouTube chat, paste your desktop OAuth client ID in Advanced."
                ),
                false,
            );
        } else {
            aside(
                ui,
                tr!(
                    "Se abre Google en tu navegador. Mirilla lee el chat y cambia el título de la transmisión; no escribe en el chat.",
                    "Google opens in your browser. Mirilla reads the chat and changes the stream title; it does not write in chat."
                ),
                false,
            );
        }
        if connect {
            self.config.youtube.client_id.clone_from(&c.youtube.client_id);
            self.config.youtube.client_secret.clone_from(&c.youtube.client_secret);
            self.connect_youtube(ui.ctx());
        }
    }

    fn recording_page(&mut self, ui: &mut egui::Ui, dialog: &mut SettingsDialog, frame: &eframe::Frame) {
        let k = scale(ui);
        let SettingsDialog { draft: c, source, .. } = dialog;
        output_ui::encoder_row(ui, c, "rec_video_encoder");
        setting(ui, tr!("Carpeta", "Folder"), |ui, width| {
            let shown = crate::platform::sys::display_path(&c.output_dir);
            let mut path = shown.display().to_string();
            let editable = shown == c.output_dir;
            let change = tr!("Cambiar", "Change");
            let button = small_button_width(ui, change);
            if text_field(ui, &mut path, width - button - 8.0 * k, "", |edit| edit.interactive(editable)).changed() {
                c.output_dir = PathBuf::from(path);
            }
            if ui.add_sized(vec2(button, 44.0 * k), Button::new(change)).clicked()
                && let Some(dir) = file_dialog(frame).set_directory(&c.output_dir).pick_folder()
            {
                c.output_dir = dir;
            }
        });
        setting(ui, tr!("Calidad", "Quality"), |ui, width| {
            combo(ui, "quality", &mut c.quality, &Quality::ALL, |q| q.label().into(), width);
        });
        setting(ui, tr!("Formato", "Format"), |ui, _| ui.label("MP4"));
        setting(ui, tr!("Repetición instantánea", "Instant replay"), |ui, _| {
            number(ui, &mut c.replay_seconds, 5..=600, 0.5);
            unit(ui, "s");
        });
        advanced(ui, SettingsPage::Output, |ui| {
            output_ui::codec_and_gpu_rows(ui, c);
            output_ui::recording_bitrate_row(ui, c, *source);
            let scene = c.scenes.get(c.active_scene).map(|s| s.name.clone()).unwrap_or_default();
            output_ui::file_rows(ui, c, &scene);
            mark(ui, &mut c.high_priority_recording, tr!("Prioridad alta al grabar o transmitir", "High priority while recording or streaming")).on_hover_text(tr!(
                "Evita perder cuadros cuando el juego usa toda la placa. Sacala si le baja los fps al juego.",
                "Avoids losing frames when the game uses the whole graphics card. Untick it if it lowers the game's fps."
            ));
        });
    }

    fn audio_page(&mut self, ui: &mut egui::Ui, dialog: &mut SettingsDialog) {
        let c = &mut dialog.draft;
        setting(ui, tr!("Sistema", "System"), |ui, width| device_combo(ui, "sysdev", width, &mut c.system_audio, &mut c.system_device, &self.system_devices));
        setting(ui, tr!("Micrófono", "Microphone"), |ui, width| device_combo(ui, "micdev", width, &mut c.mic, &mut c.mic_device, &self.mic_devices));
        mark(ui, &mut c.mic_denoise, tr!("Quitar el ruido del micrófono", "Remove the microphone's noise"));
        advanced(ui, SettingsPage::Audio, |ui| {
            setting(ui, tr!("Escucharse por", "Monitor on"), |ui, width| output_combo(ui, "monitordev", width, &mut c.monitor_device, &self.system_devices));
            mark(ui, &mut c.multi_track_audio, tr!("Grabar varias pistas de audio", "Record several audio tracks")).on_hover_text(tr!(
                "Cada canal va a las pistas marcadas en sus filtros. La 1 es la que se transmite.",
                "Each channel goes to the tracks ticked in its filters. Track 1 is the one streamed."
            ));
            heading(ui, tr!("Filtros", "Filters"));
            let id = egui::Id::unique("mirilla settings channel");
            let before = ui.data(|d| d.get_temp::<ChannelId>(id)).unwrap_or(ChannelId::Desktop);
            let Some(chosen) = self.channel_row(ui, &before) else { return };
            ui.data_mut(|d| d.insert_temp(id, chosen.clone()));
            // Los filtros se aplican mientras se los toca, para escuchar cómo quedan.
            self.vod_choice(ui, &chosen);
            self.channel_filters(ui, &chosen);
        });
    }

    fn video_page(&mut self, ui: &mut egui::Ui, dialog: &mut SettingsDialog) {
        let SettingsDialog { draft: c, source, .. } = dialog;
        output_ui::video_rows(ui, c, *source);
        advanced(ui, SettingsPage::Video, |ui| {
            setting(ui, tr!("Lienzo", "Canvas"), |ui, width| {
                combo(ui, "canvas", &mut c.canvas, &crate::scene::CanvasMode::ALL, |m| m.label().into(), width);
            });
            ui.add_enabled_ui(c.canvas.is_vertical(), |ui| {
                setting(ui, tr!("Diseño vertical", "Vertical layout"), |ui, width| {
                    combo(ui, "vertical", &mut c.vertical_layout, &crate::scene::VerticalLayout::ALL, |l| l.label().into(), width);
                });
            });
            setting(ui, tr!("Vista previa, cuadros por segundo", "Preview, frames per second"), |ui, width| {
                combo(ui, "preview_fps", &mut c.preview_fps, &[5, 10, 15, 30, 60], |f| f.to_string(), width);
            });
        });
    }
}

/// Un destino: si se transmite ahí y con qué clave.
fn destination_rows(ui: &mut egui::Ui, c: &mut Config, n: usize, to: Destination, shown_keys: &mut [bool; 2]) {
    let k = scale(ui);
    if n > 0 {
        heading(ui, to.name());
    } else {
        ui.add_space(4.0 * k);
        ui.label(bold(to.name()).size(17.0 * k));
        ui.add_space(2.0 * k);
    }
    let mut on = c.stream.streams_to(to);
    ui.horizontal(|ui| {
        if mark(ui, &mut on, &tr!("Transmitir a {}", "Stream to {}", to.name())).changed() {
            c.stream.stream_to(to, on);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if let Some(page) = to.service().dashboard_url()
                && ui.link(RichText::new(tr!("Buscar la clave", "Find the key")).size(15.0 * k)).on_hover_text(page).clicked()
            {
                open_url(page);
            }
        });
    });
    setting(ui, tr!("Clave", "Key"), |ui, width| {
        let show = if shown_keys[n] { tr!("Ocultar", "Hide") } else { tr!("Mostrar", "Show") };
        let button = small_button_width(ui, tr!("Mostrar", "Show")).max(small_button_width(ui, tr!("Ocultar", "Hide")));
        text_field(ui, c.stream.target_mut(to).1, width - button - 8.0 * k, "", |edit| edit.password(!shown_keys[n]));
        if ui.add_sized(vec2(button, 44.0 * k), Button::new(show)).clicked() {
            shown_keys[n] = !shown_keys[n];
        }
    });
}

/// Con qué se transmite, igual para todos los destinos.
fn connection_rows(ui: &mut egui::Ui, c: &mut Config, _shown_keys: &[bool; 2]) {
    heading(ui, tr!("Video y conexión", "Video and connection"));
    output_ui::encoder_row_for_codec(ui, c, "stream_video_encoder", crate::config::VideoCodec::H264);
    mark(ui, &mut c.stream.auto_reconnect, tr!("Reconectar si se corta", "Reconnect if it drops"));
    advanced(ui, SettingsPage::Stream, |ui| {
        setting(ui, tr!("Bitrate de video", "Video bitrate"), |ui, _| {
            number(ui, &mut c.stream.video_bitrate_kbps, 500..=25_000, 50.0);
            unit(ui, "kbps");
        });
        setting(ui, tr!("Bitrate de audio", "Audio bitrate"), |ui, width| {
            combo(ui, "stream_abr", &mut c.stream.audio_bitrate_kbps, &[96, 128, 160, 192], |b| format!("{b} kbps"), width);
        });
        setting(ui, tr!("Control de tasa", "Rate control"), |ui, width| {
            combo(ui, "stream_rc", &mut c.stream.rate_control, &RateControl::ALL, |r| r.label().into(), width);
        });
        setting(ui, tr!("Keyframes cada", "Keyframes every"), |ui, _| {
            number(ui, &mut c.stream.keyframe_interval_secs, 1..=4, 0.05);
            unit(ui, "s");
        });
        setting(ui, tr!("Retraso", "Delay"), |ui, _| {
            check(ui, &mut c.stream.delay_enabled, tr!("Activar", "Enable")).on_hover_text(tr!(
                "Los espectadores ven la transmisión con este retraso. Al terminar se envía lo que queda.",
                "Viewers see the stream this much later. When you end it, what is left is still sent."
            ));
            ui.add_enabled_ui(c.stream.delay_enabled, |ui| number(ui, &mut c.stream.delay_secs, DELAY_RANGE, 0.2));
            unit(ui, "s");
        });
        mark(ui, &mut c.adaptive_bitrate, tr!("Bajar la calidad si la conexión no alcanza", "Lower the quality when the connection falls short"))
            .on_hover_text(tr!("Baja también la de la grabación: es el mismo video.", "The recording's goes down too: it is the same video."));
        for to in Destination::ALL {
            setting(ui, &tr!("Servidor de {}", "{} server", to.name()), |ui, width| {
                text_field(ui, c.stream.target_mut(to).0, width, "rtmps://…", |edit| edit);
            });
        }
        setting(ui, tr!("Tu subida", "Your upload"), |ui, _| {
            let mut kbps = upload_kbps(ui.ctx()).unwrap_or(0);
            if number(ui, &mut kbps, 0..=100_000, 50.0).changed() {
                ui.data_mut(|d| d.insert_temp(upload_id(), kbps));
            }
            unit(ui, "kbps");
        });
        aside(ui, tr!("Escribila para que «Probar mi PC» diga si alcanza.", "Write it so that 'Test my PC' can tell whether it is enough."), false);
        setting(ui, tr!("ID propio de Twitch", "Your own Twitch ID"), |ui, width| {
            // La cuenta conectada solo anda con el ID con el que se conectó.
            let free = !c.twitch.has_credentials();
            text_field(ui, &mut c.twitch.client_id, width, tr!("El de Mirilla", "Mirilla's"), |edit| edit.interactive(free)).on_hover_text(tr!(
                "Solo si registraste tu propia aplicación en Twitch. Para cambiarlo, desconectá antes la cuenta.",
                "Only if you registered an application of your own at Twitch. To change it, disconnect the account first."
            ));
        });
        setting(ui, tr!("ID propio de YouTube", "Your YouTube OAuth ID"), |ui, width| {
            let free = !c.youtube.has_credentials();
            text_field(ui, &mut c.youtube.client_id, width, "…apps.googleusercontent.com", |edit| edit.interactive(free)).on_hover_text(tr!(
                "ID de cliente OAuth de escritorio de Google Cloud para leer el chat de YouTube.",
                "Google Cloud desktop OAuth client ID for reading YouTube Live chat."
            ));
        });
        setting(ui, tr!("Secreto de YouTube (opcional)", "YouTube OAuth secret (optional)"), |ui, width| {
            let free = !c.youtube.has_credentials();
            text_field(ui, &mut c.youtube.client_secret, width, "", |edit| edit.password(true).interactive(free)).on_hover_text(tr!(
                "Solo si tu cliente de escritorio de Google Cloud lo exige al pedir el token.",
                "Only if your Google Cloud desktop client requires it during token exchange."
            ));
        });
        second_accounts(ui, c);
    });
}

/// Otras cuentas de Twitch o YouTube a donde va lo mismo, además de las dos de arriba.
fn second_accounts(ui: &mut egui::Ui, c: &mut Config) {
    let k = scale(ui);
    c.stream.ensure_destinations();
    // La primera de cada lugar es la de arriba.
    let own: Vec<usize> = Destination::ALL.into_iter().filter(|to| !to.is(c.stream.service)).filter_map(|to| c.stream.extra_of(to)).collect();
    heading(ui, tr!("Otras cuentas", "Other accounts"));
    let mut remove = None;
    for (n, target) in c.stream.extra_targets.iter_mut().enumerate().filter(|(n, _)| !own.contains(n)) {
        ui.push_id(("account", n), |ui| {
            ui.allocate_ui_with_layout(vec2(ui.available_width(), 52.0 * k), Layout::left_to_right(Align::Center), |ui| {
                ui.set_min_height(52.0 * k);
                ui.spacing_mut().item_spacing.x = 8.0 * k;
                check(ui, &mut target.enabled, "").on_hover_text(tr!("Transmitir también ahí", "Stream there too"));
                let mut to = if Destination::Twitch.is(target.service) { 0 } else { 1 };
                let before = to;
                combo(ui, "place", &mut to, &[0, 1], |n| Destination::ALL[n].name().to_owned(), 130.0 * k);
                if to != before {
                    let service = Destination::ALL[to].service();
                    (target.service, target.server) = (service, service.default_server().unwrap_or("").to_owned());
                    target.key.clear();
                }
                let show_id = ui.scope_id().with(("show_extra_key", target.id));
                let mut show = ui.data(|d| d.get_temp::<bool>(show_id).unwrap_or(false));
                let toggle = if show { tr!("Ocultar", "Hide") } else { tr!("Mostrar", "Show") };
                let toggle_w = small_button_width(ui, toggle);
                let width = (ui.available_width() - 52.0 * k - toggle_w - 8.0 * k).max(0.0);
                text_field(ui, &mut target.key, width, tr!("Clave", "Key"), |edit| edit.password(!show));
                if small_button(ui, toggle).clicked() {
                    show = !show;
                    ui.data_mut(|d| d.insert_temp(show_id, show));
                }
                if icon_button(ui, Icon::Close, false, true, tr!("Quitar", "Remove")).clicked() {
                    remove = Some(n);
                }
            });
        });
    }
    if let Some(n) = remove {
        c.stream.extra_targets.remove(n);
    }
    ui.add_space(4.0 * k);
    let room = c.stream.extra_targets.len() < MAX_EXTRA_TARGETS;
    if ui.add_enabled_ui(room, |ui| small_button(ui, tr!("Agregar una cuenta", "Add an account"))).inner.clicked() {
        c.stream.add_extra_target();
    }
}

/// Un dispositivo: el predeterminado, ninguno o uno de la lista.
pub(super) fn device_combo(ui: &mut egui::Ui, id: &str, width: f32, enabled: &mut bool, device: &mut Option<String>, devices: &[Device]) {
    let default = tr!("Predeterminado", "Default");
    let disabled = tr!("Desactivado", "Disabled");
    let current = if *enabled {
        device.as_ref().and_then(|id| devices.iter().find(|d| &d.id == id)).map_or(default, |d| d.name.as_str())
    } else {
        disabled
    };
    select(ui, id, width, current, |ui| {
        if ui.selectable_label(*enabled && device.is_none(), default).clicked() {
            (*enabled, *device) = (true, None);
        }
        for d in devices {
            let selected = *enabled && device.as_deref() == Some(d.id.as_str());
            if ui.selectable_label(selected, &d.name).clicked() {
                (*enabled, *device) = (true, Some(d.id.clone()));
            }
        }
        if ui.selectable_label(!*enabled, disabled).clicked() {
            *enabled = false;
        }
    });
}

/// The output monitored channels are heard on: Windows' default, or a chosen device.
fn output_combo(ui: &mut egui::Ui, id: &str, width: f32, device: &mut Option<String>, devices: &[Device]) {
    let default = tr!("Predeterminado", "Default");
    let current = device.as_ref().and_then(|id| devices.iter().find(|d| &d.id == id)).map_or(default, |d| d.name.as_str());
    select(ui, id, width, current, |ui| {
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

// ------------------------------------------------------------------ los atajos

/// En qué orden van las acciones de `hotkey_actions`: primero las que más se usan; las escenas van
/// entre estas y las que siguen.
const FIRST_ACTIONS: [usize; 7] = [0, 1, 7, 8, 9, 5, 4];
const LAST_ACTIONS: [usize; 4] = [10, 6, 2, 3];

fn hotkeys_page(ui: &mut egui::Ui, dialog: &mut SettingsDialog) {
    let SettingsDialog { draft: c, capturing, .. } = dialog;
    let scene_names = App::scene_hotkey_names(&c.scenes);
    let mut scene_keys = std::mem::take(&mut c.hotkeys.scenes);
    scene_keys.resize(scene_names.len(), None);
    let actions = hotkey_actions();
    let mut slots = c.hotkeys.slots_mut();
    // A second combination moves up when the first is cleared, or taken by another action.
    for (i, [first, second]) in slots.iter_mut().enumerate() {
        if first.is_none() && second.is_some() && !matches!(*capturing, Some(row) if row % HOTKEY_ACTIONS == i) {
            **first = second.take();
        }
    }
    // Rows 0 to 10 are the first combinations, 11 to 21 the second ones, then the scenes'.
    let mut set = None;
    for i in FIRST_ACTIONS {
        set = action_row(ui, actions[i].0, i, &mut slots[i], capturing, matches!(actions[i].1, Action::Talk(..))).or(set);
    }
    for (n, (name, key)) in scene_names.iter().zip(scene_keys.iter_mut()).enumerate() {
        let row = 2 * HOTKEY_ACTIONS + n;
        if hotkey_field(ui, name, row, key, capturing, false, false).0 {
            set = Some(row);
        }
    }
    for i in LAST_ACTIONS {
        set = action_row(ui, actions[i].0, i, &mut slots[i], capturing, matches!(actions[i].1, Action::Talk(..))).or(set);
    }
    if let Some(row) = set {
        let (firsts, seconds): (Vec<_>, Vec<_>) = slots.into_iter().map(|[first, second]| (first, second)).unzip();
        let mut all: Vec<&mut Option<String>> = firsts.into_iter().chain(seconds).chain(scene_keys.iter_mut()).collect();
        take_from_others(&mut all, row);
    }
    while scene_keys.last().is_some_and(Option::is_none) {
        scene_keys.pop();
    }
    c.hotkeys.scenes = scene_keys;
}

/// Los atajos de la acción `i`: el primero y, si lo hay, el segundo. En qué renglón se eligió uno.
/// Only push-to-talk can be a key `alone`: held, it types nothing; a toggle on Ctrl or Alt would
/// fire with every combination that uses it.
fn action_row(ui: &mut egui::Ui, name: &str, i: usize, slots: &mut [&mut Option<String>; 2], capturing: &mut Option<usize>, alone: bool) -> Option<usize> {
    let more = i + HOTKEY_ACTIONS;
    let [first, second] = slots;
    let shown = second.is_some() || *capturing == Some(more);
    let (set, add) = hotkey_field(ui, name, i, first, capturing, alone, first.is_some() && !shown);
    if add {
        wait_for_key(ui, capturing, more);
    }
    let more_set = (shown || add) && hotkey_field(ui, "", more, second, capturing, alone, false).0;
    if more_set { Some(more) } else { set.then_some(i) }
}

/// El renglón de un atajo: se toca y se aprietan las teclas; Escape deja de esperar, la «×» lo quita
/// y, si `add`, el clic derecho pide una segunda combinación. Si se eligió una, y si se pidió otra.
/// `alone`: a key that can be a hotkey by itself (Ctrl, Alt, Shift, Caps Lock), pressed and let go
/// alone, is taken too (push-to-talk).
fn hotkey_field(ui: &mut egui::Ui, name: &str, row: usize, slot: &mut Option<String>, capturing: &mut Option<usize>, alone: bool, add: bool) -> (bool, bool) {
    let k = scale(ui);
    let waiting = *capturing == Some(row);
    let waited_on = egui::Id::unique(KEYS_WAITED_ON);
    if !waiting && ui.data(|d| d.get_temp::<KeyWait>(waited_on)).is_some_and(|wait| wait.row == row) {
        ui.data_mut(|d| d.remove::<KeyWait>(waited_on));
    }
    let text = if waiting { tr!("Apretá las teclas…", "Press the keys…").to_owned() } else { slot.clone().unwrap_or_else(|| tr!("Sin tecla", "No key").to_owned()) };
    let mut set = false;
    let mut added = false;
    ui.push_id(("hotkey", row), |ui| {
        ui.allocate_ui_with_layout(vec2(ui.available_width(), 56.0 * k), Layout::right_to_left(Align::Center), |ui| {
            ui.set_min_height(56.0 * k);
            ui.spacing_mut().item_spacing.x = 8.0 * k;
            if slot.is_some() && !waiting && super::widgets::icon_button_sized(ui, Icon::Close, false, true, tr!("Quitar", "Clear"), 1.0).clicked() {
                *slot = None;
            }
            let color = if slot.is_some() || waiting { colors().text } else { colors().text.gamma_multiply(0.55) };
            let mut button = Button::new(RichText::new(&text).color(color)).min_size(vec2(0.0, 44.0 * k));
            if waiting {
                button = button.fill(colors().raised).stroke(Stroke::new(1.0, colors().accent));
            }
            let response = ui.add(button);
            if response.clicked() {
                wait_for_key(ui, capturing, row);
            }
            if add {
                response.context_menu(|ui| {
                    menu_look(ui, k * 0.86);
                    if ui.button(tr!("Agregar otra combinación", "Add another combination")).clicked() {
                        added = true;
                        ui.close();
                    }
                });
                response.on_hover_text(tr!("Clic derecho para agregar otra combinación", "Right-click to add another combination"));
            }
            let room = ui.available_width();
            let galley = line(ui.painter(), name, egui::TextStyle::Body.resolve(ui.style()), colors().text, room - 12.0 * k);
            let (rect, _) = ui.allocate_exact_size(vec2(room, 44.0 * k), Sense::hover());
            ui.painter().galley(pos2(rect.left(), rect.center().y - galley.size().y / 2.0), galley, colors().text);
        });
    });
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
