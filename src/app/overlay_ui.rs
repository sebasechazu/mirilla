//! The two moments (prepare vs live/recording) and the compact floating bar ("la tirita").
//!
//! When recording or streaming starts, Mirilla collapses into a single-line bar that stays on top
//! without stealing focus from the game (`WS_EX_NOACTIVATE`) and stays out of screen captures
//! (`WDA_EXCLUDEFROMCAPTURE`). The left zone toggles Controls; the right zone (only when streaming)
//! toggles Chat. Dragging moves the bar without counting as a click.

use eframe::egui::{self, Align, Button, Color32, CornerRadius, FontId, Layout, Margin, Rect, RichText, Sense, Stroke, Vec2, pos2, vec2};

use crate::i18n::tr;
use super::theme::*;

/// Height of the single-line bar ("la tirita").
pub(super) const BAR_HEIGHT: f32 = 34.0;
/// Width when only the bar is shown while streaming (time + warning + bell).
const BAR_WIDTH_STREAM: f32 = 216.0;
/// Width when only the bar is shown while recording only (no chat zone).
const BAR_WIDTH_REC: f32 = 152.0;
/// Width when either Controls or Chat is open.
const PANEL_WIDTH: f32 = 296.0;
/// Height of the Controls panel.
const CONTROLS_HEIGHT: f32 = 118.0;
/// Height of the Chat panel (placeholder until Stage 5 Twitch EventSub).
const CHAT_HEIGHT: f32 = 210.0;
/// Vertical gap between the bar and an open panel.
const PANEL_GAP: f32 = 6.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum OverlayMode {
    #[default]
    Prepare,
    /// Collapsed compact bar floating over the game.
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

/// Active warnings shown next to the timer on the bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct OverlayWarnings {
    pub mic_muted: bool,
    pub paused: bool,
    pub dropped_frames: bool,
    pub low_disk: bool,
}

impl OverlayWarnings {
    pub(super) fn any(self) -> bool {
        self.mic_muted || self.paused || self.dropped_frames || self.low_disk
    }

    pub(super) fn summary(self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if self.paused {
            out.push(tr!("En pausa", "Paused"));
        }
        if self.mic_muted {
            out.push(tr!("Mic silenciado", "Mic muted"));
        }
        if self.dropped_frames {
            out.push(tr!("Cuadros perdidos", "Dropped frames"));
        }
        if self.low_disk {
            out.push(tr!("Poco disco", "Low disk"));
        }
        out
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
}

/// State of the floating bar and session view transitions.
#[derive(Debug, Default)]
pub(super) struct OverlayState {
    pub controls_open: bool,
    pub chat_open: bool,
    pub unread_chat: u32,
    /// True when the user asked to see the full window without ending the session.
    pub expanded_during_session: bool,
    /// Whether Windows allowed hiding the window from screen captures.
    /// Defaults to `true` until checked before collapsing.
    pub capture_hidden_ok: bool,
    /// True if an exclusive fullscreen game was detected before starting.
    pub fullscreen_warning: bool,
    /// Message shown when expanding/Settings is blocked because the window cannot be hidden.
    pub blocked_notice: Option<String>,
    /// Saved prepare window size/position.
    pub saved_prepare: Option<PrepareGeometry>,
    /// Last mode applied to the OS viewport so commands are only sent on transitions.
    pub applied_mode: OverlayMode,
    /// Last window size applied while in `Bar` mode.
    pub applied_bar_size: Option<Vec2>,
    /// Whether the bar sits in the lower half of the monitor (panels open upwards).
    pub open_upwards: bool,
    /// Whether the pointer dragged the bar during the current press (so release does not toggle).
    pub dragged_this_press: bool,
}

impl OverlayState {
    pub(super) fn new() -> Self {
        Self { capture_hidden_ok: true, ..Self::default() }
    }

    pub(super) fn on_session_start(&mut self) {
        // Always start collapsed to the bar alone.
        self.controls_open = false;
        self.chat_open = false;
        self.unread_chat = 0;
        self.expanded_during_session = false;
        self.blocked_notice = None;
    }

    pub(super) fn on_session_end(&mut self) {
        self.controls_open = false;
        self.chat_open = false;
        self.unread_chat = 0;
        self.expanded_during_session = false;
        self.blocked_notice = None;
    }

    pub(super) fn toggle_controls(&mut self) {
        self.controls_open = !self.controls_open;
    }

    pub(super) fn toggle_chat(&mut self, streaming: bool) {
        if !streaming {
            self.chat_open = false;
            return;
        }
        self.chat_open = !self.chat_open;
        if self.chat_open {
            self.unread_chat = 0;
        }
    }

    #[cfg(test)]
    pub(super) fn push_chat_message(&mut self, streaming: bool) {
        if streaming && !self.chat_open {
            self.unread_chat = self.unread_chat.saturating_add(1);
        }
    }

    /// Tries to expand to the full window during a session. Refused if Windows could not hide the
    /// window from screen captures (so stream keys and settings are never exposed).
    pub(super) fn try_expand(&mut self) -> bool {
        if !self.capture_hidden_ok {
            self.blocked_notice = Some(
                tr!(
                    "Windows no pudo ocultar Mirilla de la captura: la pantalla grande y Ajustes quedan bloqueados hasta terminar.",
                    "Windows could not hide Mirilla from capture: the full window and Settings stay locked until the session ends."
                )
                .to_owned(),
            );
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

    pub(super) fn window_size(&self, streaming: bool) -> Vec2 {
        let show_chat = streaming && self.chat_open;
        let show_controls = self.controls_open;
        if !show_chat && !show_controls {
            let w = if streaming { BAR_WIDTH_STREAM } else { BAR_WIDTH_REC };
            return vec2(w, BAR_HEIGHT);
        }
        let mut h = BAR_HEIGHT;
        if show_controls {
            h += PANEL_GAP + CONTROLS_HEIGHT;
        }
        if show_chat {
            h += PANEL_GAP + CHAT_HEIGHT;
        }
        vec2(PANEL_WIDTH, h)
    }
}

/// Panels open upwards when the bar's vertical center is in the lower half of the monitor.
pub(super) fn should_open_upwards(window_top: i32, work_top: i32, work_bottom: i32) -> bool {
    let mid = (work_top + work_bottom) / 2;
    window_top >= mid
}

/// Formats session duration as `MM:SS` or `H:MM:SS`.
pub(super) fn format_elapsed(secs: u64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

/// Data drawn inside the floating bar for the current frame.
pub(super) struct BarView<'a> {
    pub streaming: bool,
    pub recording: bool,
    pub paused: bool,
    pub mic_muted: bool,
    pub elapsed_secs: u64,
    pub warnings: OverlayWarnings,
    pub scene_names: &'a [String],
    pub active_scene: usize,
    pub chat_messages: &'a std::collections::VecDeque<crate::twitch::ChatMessage>,
    pub current_alert: Option<&'a crate::twitch::AlertKind>,
}

/// Draws the floating bar ("la tirita") and any open panel, returning the requested action.
pub(super) fn draw_overlay(
    ui: &mut egui::Ui,
    state: &mut OverlayState,
    view: &BarView<'_>,
) -> Option<OverlayAction> {
    let mut action = None;
    let panel_frame = egui::Frame::new()
        .fill(VOID)
        .inner_margin(Margin::ZERO);
    egui::CentralPanel::default().frame(panel_frame).show(ui, |ui| {
        let show_controls = state.controls_open;
        let show_chat = view.streaming && state.chat_open;
        let draw_bar = |ui: &mut egui::Ui, state: &mut OverlayState| {
            draw_strip(ui, state, view);
        };
        let draw_panels = |ui: &mut egui::Ui, state: &mut OverlayState, action: &mut Option<OverlayAction>| {
            if show_controls {
                draw_controls_panel(ui, state, view, action);
                if show_chat {
                    ui.add_space(PANEL_GAP);
                }
            }
            if show_chat {
                draw_chat_panel(ui, state, view.chat_messages, view.current_alert);
            }
        };
        if state.open_upwards {
            ui.vertical(|ui| {
                draw_panels(ui, state, &mut action);
                if show_controls || show_chat {
                    ui.add_space(PANEL_GAP);
                }
                draw_bar(ui, state);
            });
        } else {
            ui.vertical(|ui| {
                draw_bar(ui, state);
                if show_controls || show_chat {
                    ui.add_space(PANEL_GAP);
                }
                draw_panels(ui, state, &mut action);
            });
        }
    });
    action
}

fn draw_strip(ui: &mut egui::Ui, state: &mut OverlayState, view: &BarView<'_>) {
    // Windows' modal StartDrag loop can consume WM_LBUTTONUP before egui sees drag_stopped();
    // clear the flag whenever no pointer button is held so the next click is never swallowed.
    if state.dragged_this_press && !ui.input(|i| i.pointer.any_down()) {
        state.dragged_this_press = false;
    }
    let bar_w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(bar_w, BAR_HEIGHT), Sense::hover());
    let p = ui.painter();
    let radius = CornerRadius::same(8);
    p.rect_filled(rect, radius, SURFACE);
    p.rect_stroke(rect, radius, Stroke::new(1.0, HAIRLINE_STRONG), egui::StrokeKind::Inside);

    let split_x = if view.streaming { rect.right() - 64.0 } else { rect.right() };
    let left_rect = Rect::from_min_max(rect.min, pos2(split_x, rect.max.y));
    let left = ui.interact(left_rect, egui::Id::unique("mirilla_strip_left"), Sense::click_and_drag());
    if left.drag_started() {
        state.dragged_this_press = true;
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    if left.clicked() && !state.dragged_this_press {
        state.toggle_controls();
    }
    if left.drag_stopped() {
        state.dragged_this_press = false;
    }

    // Highlight active left zone.
    if state.controls_open {
        let fill_rect = left_rect.shrink(2.0);
        p.rect_filled(fill_rect, CornerRadius::same(6), SELECTED);
        p.rect_stroke(fill_rect, CornerRadius::same(6), Stroke::new(1.0, ACCENT), egui::StrokeKind::Inside);
    } else if left.hovered() {
        p.rect_filled(left_rect.shrink(2.0), CornerRadius::same(6), RAISED);
    }

    // Red dot (LIVE/REC) + elapsed time + warning dot.
    let dot_center = pos2(left_rect.left() + 14.0, left_rect.center().y);
    let dot_color = if view.paused { AMBER } else { TALLY_RED };
    p.circle_filled(dot_center, 5.0, dot_color);
    let time_text = format_elapsed(view.elapsed_secs);
    let galley = p.layout_no_wrap(time_text, FontId::monospace(13.0), TEXT);
    p.galley(pos2(dot_center.x + 11.0, left_rect.center().y - galley.size().y / 2.0), galley, TEXT);

    if view.warnings.any() {
        let warn_x = left_rect.right() - 14.0;
        let warn_c = pos2(warn_x, left_rect.center().y);
        let tri = vec![
            pos2(warn_c.x, warn_c.y - 6.0),
            pos2(warn_c.x - 6.5, warn_c.y + 5.0),
            pos2(warn_c.x + 6.5, warn_c.y + 5.0),
        ];
        p.add(egui::Shape::convex_polygon(tri, AMBER, Stroke::NONE));
        let bang = p.layout_no_wrap("!".to_owned(), FontId::proportional(9.5), VOID);
        p.galley(pos2(warn_c.x - bang.size().x / 2.0, warn_c.y - 3.5), bang, VOID);
        left.on_hover_text(view.warnings.summary().join(" · "));
    }

    // Right zone (bell + unread count), only when streaming.
    if view.streaming {
        p.line_segment(
            [pos2(split_x, rect.top() + 6.0), pos2(split_x, rect.bottom() - 6.0)],
            Stroke::new(1.0, HAIRLINE),
        );
        let right_rect = Rect::from_min_max(pos2(split_x, rect.top()), rect.max);
        let right = ui.interact(right_rect, egui::Id::unique("mirilla_strip_right"), Sense::click_and_drag());
        if right.drag_started() {
            state.dragged_this_press = true;
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        if right.clicked() && !state.dragged_this_press {
            state.toggle_chat(true);
        }
        if right.drag_stopped() {
            state.dragged_this_press = false;
        }
        if state.chat_open {
            let fill_rect = right_rect.shrink(2.0);
            p.rect_filled(fill_rect, CornerRadius::same(6), SELECTED);
            p.rect_stroke(fill_rect, CornerRadius::same(6), Stroke::new(1.0, ACCENT), egui::StrokeKind::Inside);
        } else if right.hovered() {
            p.rect_filled(right_rect.shrink(2.0), CornerRadius::same(6), RAISED);
        }
        let bell_color = if state.chat_open || state.unread_chat > 0 { ACCENT } else { TEXT_SECONDARY };
        paint_bell(p, pos2(right_rect.left() + 20.0, right_rect.center().y), bell_color);
        let count_text = if state.unread_chat > 99 { "99+".to_owned() } else { state.unread_chat.to_string() };
        let count_color = if state.unread_chat > 0 { ACCENT_BRIGHT } else { TEXT_SECONDARY };
        let cg = p.layout_no_wrap(count_text, FontId::monospace(12.0), count_color);
        p.galley(pos2(right_rect.left() + 34.0, right_rect.center().y - cg.size().y / 2.0), cg, count_color);
    }
}

/// Simple painted bell icon (avoids depending on emoji glyphs).
fn paint_bell(p: &egui::Painter, c: egui::Pos2, color: Color32) {
    let dome = Rect::from_center_size(pos2(c.x, c.y - 1.0), vec2(9.0, 9.0));
    p.rect_filled(dome, CornerRadius { nw: 5, ne: 5, sw: 1, se: 1 }, color);
    p.line_segment([pos2(c.x - 6.0, c.y + 3.5), pos2(c.x + 6.0, c.y + 3.5)], Stroke::new(1.5, color));
    p.circle_filled(pos2(c.x, c.y + 5.5), 1.6, color);
}

fn draw_controls_panel(
    ui: &mut egui::Ui,
    state: &mut OverlayState,
    view: &BarView<'_>,
    action: &mut Option<OverlayAction>,
) {
    egui::Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0, HAIRLINE_STRONG))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if let Some(notice) = &state.blocked_notice {
                ui.label(RichText::new(notice).small().color(AMBER));
                ui.add_space(4.0);
            } else if view.warnings.any() {
                ui.label(RichText::new(view.warnings.summary().join(" · ")).small().color(AMBER));
                ui.add_space(4.0);
            }
            ui.horizontal(|ui| {
                let stop_text = if view.streaming { tr!("Terminar vivo", "End live") } else { tr!("Terminar", "Stop") };
                if toned_button(ui, Tone::Live, stop_text, vec2(0.0, 26.0)).clicked() {
                    *action = Some(OverlayAction::Stop);
                }
                if view.recording {
                    let pause_text = if view.paused { tr!("Seguir", "Resume") } else { tr!("Pausar", "Pause") };
                    if ui.add_sized([0.0, 26.0], Button::new(pause_text)).clicked() {
                        *action = Some(OverlayAction::TogglePause);
                    }
                }
                let expand_text = tr!("Agrandar", "Expand");
                if ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_sized([0.0, 26.0], Button::new(expand_text)).clicked()
                }).inner {
                    *action = Some(OverlayAction::Expand);
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let mic_text = if view.mic_muted { tr!("Activar mic", "Unmute") } else { tr!("Silenciar mic", "Mute mic") };
                let mic_btn = Button::new(mic_text);
                let mic_btn = if view.mic_muted { mic_btn.fill(RED_WASH).stroke(Stroke::new(1.0, RED)) } else { mic_btn };
                if ui.add_sized([0.0, 26.0], mic_btn).clicked() {
                    *action = Some(OverlayAction::ToggleMicMute);
                }
                if ui.add_sized([0.0, 26.0], Button::new(tr!("Foto", "Photo"))).clicked() {
                    *action = Some(OverlayAction::Screenshot);
                }
                if view.scene_names.len() > 1 {
                    let current = view.scene_names.get(view.active_scene).map(String::as_str).unwrap_or("—");
                    ui.menu_button(current, |ui| {
                        for (i, name) in view.scene_names.iter().enumerate() {
                            if ui.selectable_label(i == view.active_scene, name).clicked() {
                                *action = Some(OverlayAction::SwitchScene(i));
                                ui.close();
                            }
                        }
                    });
                }
            });
        });
}

fn draw_chat_panel(
    ui: &mut egui::Ui,
    state: &mut OverlayState,
    messages: &std::collections::VecDeque<crate::twitch::ChatMessage>,
    current_alert: Option<&crate::twitch::AlertKind>,
) {
    egui::Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0, HAIRLINE_STRONG))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(CHAT_HEIGHT - 16.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr!("Chat", "Chat")).strong().color(ACCENT));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button("×").clicked() {
                        state.chat_open = false;
                    }
                });
            });
            if let Some(alert) = current_alert {
                let (title, body) = alert.title_and_body();
                egui::Frame::new()
                    .fill(ACCENT_WASH)
                    .stroke(Stroke::new(1.0, ACCENT))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(8, 4))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new(title).small().strong().color(ACCENT));
                        ui.label(RichText::new(body).small().color(TEXT));
                    });
                ui.add_space(4.0);
            }
            ui.separator();
            if messages.is_empty() {
                ui.add_space(16.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(tr!("Sin mensajes todavía.", "No messages yet.")).color(TEXT_SECONDARY));
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(tr!(
                            "Conecta tu cuenta de Twitch en Ajustes › Transmisión.",
                            "Connect your Twitch account in Settings › Stream."
                        ))
                        .small()
                        .color(TEXT_FAINT),
                    );
                });
            } else {
                egui::ScrollArea::vertical()
                    .max_height(CHAT_HEIGHT - 56.0)
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        for msg in messages {
                            let user_color = msg.color.as_deref().and_then(parse_hex_color).unwrap_or(ACCENT_BRIGHT);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                ui.label(RichText::new(format!("{}:", msg.user)).small().strong().color(user_color));
                                ui.label(RichText::new(&msg.text).small().color(TEXT));
                            });
                        }
                    });
            }
        });
}

fn parse_hex_color(hex: &str) -> Option<Color32> {
    let h = hex.strip_prefix('#')?;
    if h.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&h[0..2], 16).ok()?;
    let g = u8::from_str_radix(&h[2..4], 16).ok()?;
    let b = u8::from_str_radix(&h[4..6], 16).ok()?;
    Some(Color32::from_rgb(r, g, b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_starts_collapsed_and_zones_toggle_independently() {
        let mut s = OverlayState::new();
        s.on_session_start();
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
    fn recording_only_has_no_chat_zone_and_smaller_bar() {
        let mut s = OverlayState::new();
        s.on_session_start();
        s.toggle_chat(false);
        assert!(!s.chat_open);
        let rec_size = s.window_size(false);
        let stream_size = s.window_size(true);
        assert!(rec_size.x < stream_size.x);
        assert_eq!(rec_size.y, BAR_HEIGHT);
    }

    #[test]
    fn unread_chat_counts_only_while_closed_and_resets_when_opened() {
        let mut s = OverlayState::new();
        s.on_session_start();
        s.push_chat_message(true);
        s.push_chat_message(true);
        assert_eq!(s.unread_chat, 2);

        s.toggle_chat(true);
        assert_eq!(s.unread_chat, 0);
        s.push_chat_message(true);
        assert_eq!(s.unread_chat, 0, "no counting while chat is open");
    }

    #[test]
    fn expand_is_blocked_when_windows_cannot_hide_the_window() {
        let mut s = OverlayState::new();
        s.on_session_start();
        s.capture_hidden_ok = false;
        assert!(!s.try_expand());
        assert!(s.blocked_notice.is_some());
        assert_eq!(s.mode(true), OverlayMode::Bar);

        s.capture_hidden_ok = true;
        assert!(s.try_expand());
        assert_eq!(s.mode(true), OverlayMode::ExpandedInSession);
        s.collapse_to_bar();
        assert_eq!(s.mode(true), OverlayMode::Bar);
    }

    #[test]
    fn panels_open_upwards_in_lower_half_of_monitor() {
        assert!(!should_open_upwards(100, 0, 1080));
        assert!(should_open_upwards(600, 0, 1080));
        assert!(should_open_upwards(540, 0, 1080));
    }

    #[test]
    fn warnings_and_elapsed_format() {
        assert!(!OverlayWarnings::default().any());
        assert!(OverlayWarnings { mic_muted: true, ..Default::default() }.any());
        assert_eq!(format_elapsed(65), "01:05");
        assert_eq!(format_elapsed(3661), "1:01:01");
    }
}
