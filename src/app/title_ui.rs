//! El título del stream en la pantalla grande, al lado de la categoría. Se manda a Twitch y a
//! YouTube con Enter o al salir del campo, nunca con cada tecla, y Escape deja el que tiene el canal.
//!
//! Lo que tiene el canal está en `TwitchState::title`; acá, lo que se escribe y en qué quedó.

use super::widgets::text_field_sized;
use super::*;
use crate::twitch::{ChannelAsk, MAX_TITLE, clean_title};

/// Cuánto queda a la vista «Guardado».
const SAVED_FOR: Duration = Duration::from_secs(6);
/// Recién guardado, el canal puede contestar todavía con el título anterior.
const SETTLES_IN: Duration = Duration::from_secs(60);
/// Lo mínimo entre dos lecturas del canal.
const READ_EVERY: Duration = Duration::from_secs(10);

/// Por qué no se guardó un título. Lo escrito queda en el campo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum TitleTrouble {
    /// No hay nada escrito, o es demasiado largo: no se mandó.
    NotValid(String),
    /// Twitch no lo guardó, o no se llegó a Twitch.
    NotSent(String),
    /// Alguien lo cambió mientras tanto en otro lado, por este.
    Changed(String),
}

impl TitleTrouble {
    pub(super) fn text(&self) -> String {
        match self {
            Self::NotValid(text) | Self::NotSent(text) => text.clone(),
            Self::Changed(now) if now.is_empty() => tr!("Mientras tanto, el título se borró en Twitch.", "Meanwhile, the title was cleared on Twitch.").to_owned(),
            Self::Changed(now) => tr!("Mientras tanto, el título cambió en Twitch: «{}».", "Meanwhile, the title changed on Twitch: “{}”.", now),
        }
    }
}

/// El mismo título, camino a YouTube. Allá solo se puede poner con una transmisión en vivo o
/// programada: hasta entonces espera.
#[derive(Default)]
pub(super) struct YouTubeTitle {
    pub(super) job: Option<crate::youtube::YouTubeWorker>,
    /// El que falta poner, y si hay que mandarlo ya.
    wanted: Option<String>,
    send_now: bool,
    /// El último escrito acá: lo que muestra el campo sin Twitch.
    known: String,
    /// Qué pasó con él, y si es un problema.
    note: Option<(String, bool)>,
}

impl YouTubeTitle {
    /// Anota `title` para ponerlo; no, si YouTube no lo toma.
    fn want(&mut self, title: &str) {
        title.clone_into(&mut self.known);
        let length = title.chars().count();
        if length > crate::youtube::MAX_TITLE {
            self.wanted = None;
            self.note = Some((tr!("En YouTube no cambió: acepta hasta {} letras y sobran {}.", "Not changed on YouTube: it takes up to {} characters, and this has {} more.", crate::youtube::MAX_TITLE, length - crate::youtube::MAX_TITLE), true));
        } else if !title.is_empty() {
            (self.wanted, self.send_now) = (Some(title.to_owned()), true);
            self.note = None;
        }
    }

    /// Ahora hay transmisión: se manda el que esperaba.
    pub(super) fn retry(&mut self) {
        self.send_now = self.wanted.is_some();
    }
}

#[derive(Default)]
pub(super) struct TitleField {
    pub(super) text: String,
    /// El título que tenía el canal al empezar a escribir. Mientras está, el campo muestra lo escrito
    /// y no lo que diga Twitch.
    base: Option<String>,
    /// Si se tocó desde la última vez que se dejó el campo.
    touched: bool,
    /// Para mandar en cuanto termine el pedido en curso, o ya mandado.
    waiting: Option<String>,
    sending: Option<String>,
    pub(super) trouble: Option<TitleTrouble>,
    saved_at: Option<Instant>,
    /// Cuándo se leyó el canal, y si pudo cambiar desde entonces.
    read_at: Option<Instant>,
    stale: bool,
}

impl TitleField {
    pub(super) fn just_saved(&self) -> bool {
        self.saved_at.is_some_and(|at| at.elapsed() < SETTLES_IN)
    }

    /// Se escribió algo, con `known` en el canal.
    pub(super) fn typed(&mut self, known: &str) {
        self.base.get_or_insert_with(|| known.to_owned());
        self.touched = true;
        self.trouble = None;
    }

    /// Deja el que tiene el canal.
    pub(super) fn discard(&mut self, known: &str) {
        self.text = known.to_owned();
        (self.base, self.touched, self.trouble) = (None, false, None);
    }

    /// Se terminó de escribir: lo prepara para mandar, o dice por qué no se puede.
    pub(super) fn commit(&mut self, known: &str) {
        self.touched = false;
        let title = clean_title(&self.text);
        let over = title.chars().count().saturating_sub(MAX_TITLE);
        if title.is_empty() && !known.is_empty() {
            self.discard(known);
            self.trouble = Some(TitleTrouble::NotValid(tr!("El título no puede quedar vacío. Sigue el que estaba.", "The title can't be empty. The one there was stays.").to_owned()));
        } else if title == known {
            // Volvió a ser el que era: tampoco sale lo que estuviera esperando.
            self.waiting = None;
            self.discard(known);
        } else if over > 0 {
            self.trouble = Some(TitleTrouble::NotValid(tr!("Es muy largo: Twitch acepta hasta {} letras y sobran {}.", "Too long: Twitch takes up to {} characters, and this has {} more.", MAX_TITLE, over)));
        } else {
            self.trouble = None;
            self.text.clone_from(&title);
            self.waiting = Some(title);
        }
    }

    /// Lo que hay que pedirle a Twitch ahora.
    pub(super) fn next_ask(&mut self) -> Option<ChannelAsk> {
        let to = self.waiting.take()?;
        self.sending = Some(to.clone());
        // Con uno recién puesto desde acá no hay nada ajeno que pisar, y el canal puede contestar atrasado.
        let seen = if self.just_saved() { None } else { self.base.clone() };
        Some(ChannelAsk::SetTitle { to, seen })
    }

    pub(super) fn saved(&mut self, title: &str) {
        self.sending = None;
        (self.saved_at, self.read_at) = (Some(Instant::now()), Some(Instant::now()));
        if self.touched || self.waiting.is_some() {
            // Se siguió escribiendo: lo nuevo parte de este.
            self.base = Some(title.to_owned());
        } else {
            self.discard(title);
        }
    }

    pub(super) fn failed(&mut self, trouble: TitleTrouble) {
        self.sending = None;
        if let TitleTrouble::Changed(now) = &trouble {
            // Ya se avisó: si se manda de nuevo, es a propósito.
            self.base = Some(now.clone());
        }
        // Lo que se siguió escribiendo se manda, o no, por su cuenta.
        if !self.touched && self.waiting.is_none() {
            self.trouble = Some(trouble);
        }
    }

    fn busy(&self) -> bool {
        self.waiting.is_some() || self.sending.is_some()
    }

    /// Si toca leer el canal: la primera vez, o al volver a la ventana. Lo escrito no se pierde.
    fn should_read(&mut self, known: bool, focused: bool) -> bool {
        self.stale |= !focused;
        let due = !known || (self.stale && focused);
        if !due || self.read_at.is_some_and(|at| at.elapsed() < READ_EVERY) {
            return false;
        }
        (self.read_at, self.stale) = (Some(Instant::now()), false);
        true
    }
}

impl App {
    /// Manda el título que esté esperando, si no hay otro pedido en curso.
    pub(super) fn send_title(&mut self, ctx: &egui::Context) {
        // Sin Twitch, el título es solo para YouTube.
        if !self.twitch_takes_title() {
            if let Some(ChannelAsk::SetTitle { to, .. }) = self.title.next_ask() {
                self.title.saved(&to);
                self.queue_youtube_title(&to);
            }
            return;
        }
        if self.twitch_channel.is_none()
            && let Some(ask) = self.title.next_ask()
        {
            self.ask_channel(ctx, ask);
        }
    }

    /// La pantalla grande se va, por ejemplo al empezar con una tecla: lo escrito vale igual.
    pub(super) fn leave_title(&mut self, ctx: &egui::Context) {
        self.title.stale = true;
        if self.title.touched
            && let Some(known) = self.known_title()
        {
            self.title.commit(&known);
            if let Some(trouble) = &self.title.trouble {
                let text = trouble.text();
                self.set_status(tr!("El título no se guardó. {}", "The title was not saved. {}", text), None, true);
            }
            ctx.request_repaint();
        }
    }

    fn twitch_takes_title(&self) -> bool {
        self.config.twitch.has_credentials() && self.config.twitch.can_set_category
    }

    pub(super) fn youtube_takes_title(&self) -> bool {
        self.config.youtube.has_credentials() && self.config.youtube.can_set_title
    }

    /// El título que hay puesto: el del canal de Twitch o, sin él, el último escrito para YouTube.
    fn known_title(&self) -> Option<String> {
        if self.twitch_takes_title() { self.twitch_state.title.clone() } else { Some(self.youtube_title.known.clone()) }
    }

    /// Pone `title` también en YouTube, si hay una cuenta que pueda.
    pub(super) fn queue_youtube_title(&mut self, title: &str) {
        if self.youtube_takes_title() {
            self.youtube_title.want(title);
        }
    }

    /// Manda el que esté esperando, si no hay otro en camino.
    pub(super) fn start_youtube_title(&mut self, ctx: &egui::Context) {
        if self.youtube_title.send_now
            && self.youtube_title.job.is_none()
            && self.youtube_takes_title()
            && !cfg!(test)
            && let Some(title) = self.youtube_title.wanted.clone()
        {
            self.youtube_title.send_now = false;
            self.youtube_title.job = Some(crate::youtube::YouTubeWorker::set_title(self.config.youtube.clone(), title, Some(ctx.clone())));
        }
    }

    pub(super) fn youtube_title_saved(&mut self, title: &str) {
        self.youtube_title.job = None;
        if self.youtube_title.wanted.as_deref() == Some(title) {
            self.youtube_title.wanted = None;
            self.youtube_title.note = Some((tr!("Título puesto en YouTube.", "Title set on YouTube.").to_owned(), false));
        }
    }

    pub(super) fn youtube_title_waits(&mut self) {
        self.youtube_title.job = None;
        self.youtube_title.note = Some((tr!("En YouTube se pone cuando empiece la transmisión.", "It will be set on YouTube when the stream starts.").to_owned(), false));
    }

    pub(super) fn youtube_title_failed(&mut self, why: &str) {
        (self.youtube_title.job, self.youtube_title.wanted) = (None, None);
        let text = tr!("En YouTube no se guardó el título ({}).", "The title was not saved on YouTube ({}).", why);
        self.diag.log(text.clone());
        self.youtube_title.note = Some((text, true));
    }

    /// Lo que pasó con el título en YouTube. Sin nada que decir no ocupa lugar.
    pub(super) fn youtube_title_note(&mut self, ui: &mut egui::Ui) {
        let Some((text, trouble)) = self.youtube_title.note.clone() else { return };
        let k = scale(ui);
        ui.add_space(4.0 * k);
        ui.label(RichText::new(text).size(13.0 * k).color(if trouble { colors().red } else { colors().text_secondary }));
    }

    /// No se guardó: se dice en el campo y, si no está a la vista, donde van los errores.
    pub(super) fn title_failed(&mut self, trouble: TitleTrouble) {
        if self.overlay.mode(self.is_session_active()) == OverlayMode::Bar {
            self.set_status(tr!("El título no se guardó. {}", "The title was not saved. {}", trouble.text()), None, true);
        }
        self.title.failed(trouble);
    }

    /// Lee el título y la categoría del canal cuando toca. Las pruebas no llaman a Twitch.
    pub(super) fn read_channel(&mut self, ctx: &egui::Context) {
        if cfg!(test) || self.twitch_channel.is_some() {
            return;
        }
        let known = self.twitch_state.title.is_some() || self.twitch_state.category_error.is_some();
        if self.title.should_read(known, ctx.input(|i| i.focused)) {
            self.ask_channel(ctx, ChannelAsk::Current);
        }
    }

    /// «Título del stream» con lo que pasó con él a la derecha, y el campo abajo.
    pub(super) fn title_part(&mut self, ui: &mut egui::Ui, size: Vec2) {
        let id = ui.scope_id().with("stream title");
        let focused = ui.memory(|m| m.has_focus(id));
        let Some(known) = self.known_title() else {
            // Sin saber cuál tiene, no se puede cambiar sin riesgo de pisarlo.
            heading(ui, size.x, tr!("Título del stream", "Stream title"), "", colors().text_secondary);
            let failed = self.twitch_state.category_error.is_some();
            let text = if failed { tr!("No se pudo leer. Tocá para reintentar", "Could not read it. Click to try again") } else { tr!("Buscando…", "Searching…") };
            if ui.add_enabled_ui(failed, |ui| ui.add_sized(size, Button::new(text).truncate())).inner.clicked() {
                self.twitch_state.category_error = None;
                self.title.read_at = None;
            }
            return;
        };
        if self.title.base.is_none() && !focused {
            self.title.text.clone_from(&known);
        }
        let count = clean_title(&self.title.text).chars().count();
        let (status, color) = if self.title.busy() {
            (tr!("Guardando…", "Saving…").to_owned(), colors().text_secondary)
        } else if count > MAX_TITLE {
            (format!("{count}/{MAX_TITLE}"), colors().red)
        } else if focused {
            (tr!("Enter guarda · {}/{}", "Enter saves · {}/{}", count, MAX_TITLE), colors().text_secondary)
        } else if let Some(left) = self.title.saved_at.and_then(|at| SAVED_FOR.checked_sub(at.elapsed())).filter(|_| self.title.base.is_none() && self.title.trouble.is_none()) {
            ui.ctx().request_repaint_after(left);
            (tr!("Guardado", "Saved").to_owned(), colors().green)
        } else {
            Default::default()
        };
        let label = heading(ui, size.x, tr!("Título del stream", "Stream title"), &status, color);
        let hint = tr!("Escribí un título", "Type a title");
        let field = text_field_sized(ui, &mut self.title.text, size, hint, |edit| edit.id(id)).labelled_by(label);
        if field.changed() {
            self.title.typed(&known);
        }
        if field.lost_focus() {
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.title.discard(&known);
            } else if self.title.touched || (self.title.base.is_some() && ui.input(|i| i.key_pressed(egui::Key::Enter))) {
                self.title.commit(&known);
            }
            ui.ctx().request_repaint();
        }
        if !focused && !field.has_focus() {
            field.on_hover_text(if known.is_empty() { hint } else { known.as_str() });
        }
    }

    /// Por qué no se guardó el título, y qué se puede hacer. Sin problemas no ocupa lugar.
    pub(super) fn title_trouble(&mut self, ui: &mut egui::Ui) {
        let Some(trouble) = self.title.trouble.clone() else { return };
        let k = scale(ui);
        let mut again = None;
        ui.add_space(4.0 * k);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0 * k;
            ui.label(RichText::new(trouble.text()).size(13.0 * k).color(colors().red));
            let mut link = |ui: &mut egui::Ui, text: &str, retry: bool| {
                if ui.link(bold(text).size(13.0 * k).color(colors().accent)).clicked() {
                    again = Some(retry);
                }
            };
            match trouble {
                TitleTrouble::NotValid(_) => {}
                TitleTrouble::NotSent(_) => link(ui, tr!("Reintentar", "Try again"), true),
                TitleTrouble::Changed(_) => {
                    link(ui, tr!("Poner el mío", "Use mine"), true);
                    link(ui, tr!("Dejar el de Twitch", "Keep Twitch's"), false);
                }
            }
        });
        let known = self.known_title().unwrap_or_default();
        match again {
            Some(true) => self.title.commit(&known),
            Some(false) => self.title.discard(&known),
            None => return,
        }
        ui.ctx().request_repaint();
    }
}

/// El nombre de un campo, chiquito encima de él como «Destinos» y «Calidad», con `status` a la derecha.
pub(super) fn heading(ui: &mut egui::Ui, width: f32, name: &str, status: &str, color: Color32) -> egui::Id {
    let k = scale(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(width, 16.0 * k), Sense::hover());
    let name_galley = line(ui.painter(), name, bold_font(12.5 * k), colors().text_secondary, width);
    let room = (width - name_galley.size().x - 8.0 * k).max(0.0);
    ui.painter().galley(pos2(rect.left(), rect.center().y - name_galley.size().y / 2.0), name_galley, colors().text_secondary);
    if !status.is_empty() {
        let galley = line(ui.painter(), status, FontId::proportional(12.5 * k), color, room);
        ui.painter().galley(pos2(rect.right() - galley.size().x, rect.center().y - galley.size().y / 2.0), galley, color);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, name));
    response.id
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spanish() -> std::sync::MutexGuard<'static, ()> {
        let guard = i18n::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        i18n::set(Language::Spanish);
        guard
    }

    /// Escribe `text` con `known` en el canal, y deja el campo.
    fn write(field: &mut TitleField, text: &str, known: &str) {
        field.text = text.into();
        field.typed(known);
        field.commit(known);
    }

    fn asked(field: &mut TitleField) -> Option<(String, Option<String>)> {
        field.next_ask().map(|ask| match ask {
            ChannelAsk::SetTitle { to, seen } => (to, seen),
            other => panic!("{other:?}"),
        })
    }

    #[test]
    fn se_manda_una_vez_al_terminar_de_escribir() {
        let mut field = TitleField::default();
        for text in ["N", "Ña", "Ñandú 🎮 "] {
            field.text = text.into();
            field.typed("viejo");
            assert!(asked(&mut field).is_none(), "no con cada tecla");
        }
        field.commit("viejo");
        assert_eq!(asked(&mut field), Some(("Ñandú 🎮".into(), Some("viejo".into()))));
        assert!(asked(&mut field).is_none() && field.busy());
        field.saved("Ñandú 🎮");
        assert!(!field.busy() && field.trouble.is_none() && field.just_saved());
        // Otro enseguida: el canal puede contestar todavía «viejo», y no por eso lo cambió alguien.
        write(&mut field, "otro", "Ñandú 🎮");
        assert_eq!(asked(&mut field), Some(("otro".into(), None)));
        // El mismo que ya está no se manda.
        field.saved("otro");
        write(&mut field, " otro ", "otro");
        assert!(asked(&mut field).is_none());
    }

    #[test]
    fn vacio_o_largo_no_se_manda() {
        let _language = spanish();
        let mut field = TitleField::default();
        write(&mut field, "  \n ", "viejo");
        assert!(asked(&mut field).is_none() && field.text == "viejo");
        assert!(matches!(&field.trouble, Some(TitleTrouble::NotValid(t)) if t.contains("vacío")));
        // 140 justas entran, aunque sean emojis o letras con acento.
        let exact = "ñ🎮".repeat(70);
        write(&mut field, &exact, "viejo");
        assert_eq!(asked(&mut field).unwrap().0, exact);
        field.saved(&exact);
        let long = format!("{exact}ab");
        write(&mut field, &long, &exact);
        assert!(asked(&mut field).is_none() && field.text == long, "lo escrito queda para acortarlo");
        assert!(matches!(&field.trouble, Some(TitleTrouble::NotValid(t)) if t.contains("sobran 2")));
        // Un canal sin título puede seguir sin título.
        let mut field = TitleField::default();
        write(&mut field, "", "");
        assert!(asked(&mut field).is_none() && field.trouble.is_none());
    }

    #[test]
    fn un_titulo_cambiado_en_twitch_se_pregunta_antes_de_pisarlo() {
        let _language = spanish();
        let mut field = TitleField::default();
        write(&mut field, "mío", "viejo");
        assert_eq!(asked(&mut field).unwrap().1.as_deref(), Some("viejo"));
        field.failed(TitleTrouble::Changed("de la web".into()));
        assert_eq!(field.text, "mío");
        assert!(field.trouble.as_ref().unwrap().text().contains("«de la web»"));
        assert!(asked(&mut field).is_none(), "no insiste solo");
        // «Poner el mío».
        field.commit("de la web");
        assert_eq!(asked(&mut field), Some(("mío".into(), Some("de la web".into()))));
        // «Dejar el de Twitch».
        field.failed(TitleTrouble::Changed("otro más".into()));
        field.discard("otro más");
        assert!(field.text == "otro más" && field.trouble.is_none() && asked(&mut field).is_none());
    }

    #[test]
    fn lo_escrito_sobrevive_a_un_error_y_a_seguir_escribiendo() {
        let mut field = TitleField::default();
        write(&mut field, "uno", "viejo");
        asked(&mut field).unwrap();
        field.failed(TitleTrouble::NotSent("sin conexión".into()));
        assert!(field.text == "uno" && field.trouble.is_some());
        field.commit("viejo");
        assert_eq!(asked(&mut field), Some(("uno".into(), Some("viejo".into()))), "reintentar manda lo mismo");
        // Mientras viaja «uno» se escribe otra cosa.
        field.text = "dos".into();
        field.typed("viejo");
        field.saved("uno");
        assert_eq!(field.text, "dos");
        field.commit("uno");
        assert_eq!(asked(&mut field).unwrap().0, "dos");
    }

    #[test]
    fn lee_el_canal_al_volver_y_no_todo_el_tiempo() {
        let mut field = TitleField::default();
        assert!(field.should_read(false, true), "la primera vez");
        assert!(!field.should_read(false, true), "ya se pidió");
        field.read_at = Instant::now().checked_sub(READ_EVERY + Duration::from_secs(1));
        assert!(!field.should_read(true, true), "nada pudo cambiar");
        assert!(!field.should_read(true, false), "con otra ventana adelante, espera");
        assert!(field.should_read(true, true), "al volver");
        assert!(!field.should_read(true, true));
    }
}
