//! In-memory diagnostic log and performance report generator.
//!
//! Designed to respect SECURITY.md strictly:
//! - Kept purely in memory (bounded ring buffer, never auto-written to disk).
//! - Never records stream keys, Twitch OAuth tokens, client IDs, chat messages or private paths.
//! - Exported only when the user explicitly clicks "Copy report" or "Save report…".

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// Maximum chronological events kept in memory.
pub const MAX_EVENTS: usize = 150;

/// Sanitized environment snapshot included at the top of the report.
#[derive(Clone, Debug, Default)]
pub struct EnvSnapshot {
    pub version: &'static str,
    pub windows_version: Option<(u32, u32)>,
    pub installed: bool,
    pub language: &'static str,
    pub adapters: Vec<String>,
    pub hw_h264_encoders: Vec<String>,
    pub capture_hidden_ok: bool,
    pub fullscreen_warning: bool,
    pub hotkey_warning: Option<String>,
    /// Each screen's size, bits and colour space.
    pub screens: Vec<String>,
}

/// Sanitized configuration snapshot (zero secrets, zero personal file paths).
#[derive(Clone, Debug, Default)]
pub struct ConfigSnapshot {
    pub resolution: String,
    pub fps: u32,
    pub codec: String,
    pub encoder_pref: String,
    pub quality: String,
    pub stream_service: String,
    pub stream_targets: usize,
    pub stream_bitrate_kbps: u32,
    pub adaptive_bitrate: bool,
    pub high_priority_recording: bool,
    pub multi_track_audio: bool,
    /// The Twitch VOD has its own audio.
    pub vod_audio: bool,
    pub mic_denoise: bool,
    pub canvas: String,
    pub preview_fps: u32,
    pub scene_count: usize,
    pub active_scene_sources: Vec<String>,
}

/// Rolling performance summary for the active or most recent recording/streaming session.
#[derive(Clone, Debug, Default)]
pub struct SessionSummary {
    pub kind: String,
    pub encoder: Option<String>,
    pub is_software_encoder: bool,
    pub duration_secs: u64,
    pub captured_frames: u64,
    pub encoded_frames: u64,
    pub lagged_frames: u64,
    pub dropped_frames: u64,
    pub last_output_fps: Option<f32>,
    pub cpu_sum: f64,
    pub cpu_peak: f32,
    pub cpu_samples: u64,
    pub ram_mb_sum: f64,
    pub ram_mb_peak: f64,
    pub ram_samples: u64,
    pub adaptive_target_kbps: Option<u32>,
    pub adaptive_min_kbps: Option<u32>,
    pub adaptive_changes: u32,
    /// How the capture's pictures came, from [`CaptureLog::summary`].
    pub capture: Option<String>,
}

impl SessionSummary {
    pub fn avg_cpu(&self) -> Option<f32> {
        (self.cpu_samples > 0).then_some((self.cpu_sum / self.cpu_samples as f64) as f32)
    }

    pub fn avg_ram_mb(&self) -> Option<f64> {
        (self.ram_samples > 0).then_some(self.ram_mb_sum / self.ram_samples as f64)
    }

    pub fn record_sample(&mut self, cpu_percent: f32, ram_bytes: Option<u64>) {
        if cpu_percent.is_finite() && cpu_percent >= 0.0 {
            self.cpu_sum += cpu_percent as f64;
            if cpu_percent > self.cpu_peak {
                self.cpu_peak = cpu_percent;
            }
            self.cpu_samples += 1;
        }
        if let Some(bytes) = ram_bytes {
            let mb = bytes as f64 / (1024.0 * 1024.0);
            self.ram_mb_sum += mb;
            if mb > self.ram_mb_peak {
                self.ram_mb_peak = mb;
            }
            self.ram_samples += 1;
        }
    }

    pub fn record_adaptive_change(&mut self, new_kbps: u32) {
        self.adaptive_changes += 1;
        self.adaptive_min_kbps = Some(self.adaptive_min_kbps.map_or(new_kbps, |m| m.min(new_kbps)));
    }
}

/// How the capture's pictures come: which way and in which format, and how many came too dark and
/// were left out. Notes only what changes, never each picture.
#[derive(Default)]
pub struct CaptureLog {
    last: Option<(&'static str, i32, (u32, u32))>,
    /// Pictures per way and format, those where only the pointer moved apart, in order of
    /// appearance.
    seen: Vec<(&'static str, i32, bool, u64)>,
    changes: u32,
    held: u64,
    /// The stage's count last seen: it starts again with a new stage.
    held_seen: u64,
    notes: Vec<String>,
}

/// Changes noted in a session; past them they are only counted, or a capture that keeps going
/// back and forth would push everything else out of the log.
const MAX_CAPTURE_CHANGES: u32 = 20;

impl CaptureLog {
    /// A picture came this `way`, in this DXGI format; `pointer_only` if nothing but the pointer
    /// changed (the format is then that of a picture that was not used).
    pub fn picture(&mut self, way: &'static str, format: i32, size: (u32, u32), pointer_only: bool) {
        match self.seen.iter_mut().find(|(w, f, p, _)| (*w, *f, *p) == (way, format, pointer_only)) {
            Some((.., count)) => *count += 1,
            None => {
                self.seen.push((way, format, pointer_only, 1));
                if pointer_only {
                    self.notes.push(format!("Captura: {way}, avisos de puntero solo, {}", format_name(format)));
                }
            }
        }
        if pointer_only {
            return;
        }
        if self.last == Some((way, format, size)) {
            return;
        }
        self.last = Some((way, format, size));
        self.changes += 1;
        if self.changes <= MAX_CAPTURE_CHANGES {
            self.notes.push(format!("Captura: {way}, {}, {}×{}", format_name(format), size.0, size.1));
        } else if self.changes == MAX_CAPTURE_CHANGES + 1 {
            self.notes.push("Captura: sigue cambiando; los próximos cambios solo se cuentan".to_owned());
        }
    }

    /// The stage has left out `total` pictures so far.
    pub fn held(&mut self, total: u64) {
        if total < self.held_seen {
            self.held_seen = 0;
        }
        let new = total - self.held_seen;
        self.held_seen = total;
        if new == 0 {
            return;
        }
        self.held += new;
        let by = self.last.map_or_else(String::new, |(way, format, _)| format!(", {way}, {}", format_name(format)));
        self.notes.push(format!("Captura: {new} imágenes demasiado oscuras descartadas (van {}){by}", self.held));
    }

    pub fn take_notes(&mut self) -> Vec<String> {
        std::mem::take(&mut self.notes)
    }

    /// Everything so far in one line, once a picture has come.
    pub fn summary(&self) -> Option<String> {
        if self.seen.is_empty() {
            return None;
        }
        let ways: Vec<String> = self.seen.iter().map(|(way, format, pointer_only, count)| format!("{way}, {}{}: {count}", format_name(*format), if *pointer_only { ", solo puntero" } else { "" })).collect();
        Some(format!("{} · cambios={} · oscuras descartadas={}", ways.join(" | "), self.changes, self.held))
    }
}

/// A DXGI format's name, for those a screen comes in.
fn format_name(format: i32) -> String {
    match format {
        10 => "RGBA16F".into(),
        24 => "RGB10A2".into(),
        28 => "RGBA8".into(),
        29 => "RGBA8 sRGB".into(),
        87 => "BGRA8".into(),
        91 => "BGRA8 sRGB".into(),
        other => format!("formato {other}"),
    }
}

/// A single timestamped event in the in-memory ring buffer.
#[derive(Clone, Debug)]
pub struct DiagEvent {
    pub at: Duration,
    pub message: String,
}

/// In-memory diagnostic log and session performance recorder.
pub struct DiagLog {
    started_at: Instant,
    pub events: VecDeque<DiagEvent>,
    pub session: Option<SessionSummary>,
    /// Each screen's size, bits and colour space when the last session started.
    pub screens: Vec<String>,
    pub last_sample_at: Instant,
}

impl Default for DiagLog {
    fn default() -> Self {
        Self::new()
    }
}

impl DiagLog {
    pub fn new() -> Self {
        let now = Instant::now();
        Self {
            started_at: now,
            events: VecDeque::with_capacity(MAX_EVENTS),
            session: None,
            screens: Vec::new(),
            last_sample_at: now - Duration::from_secs(2),
        }
    }

    /// Appends a sanitized event to the bounded ring buffer.
    pub fn log(&mut self, msg: impl AsRef<str>) {
        let clean = sanitize(msg.as_ref());
        if clean.is_empty() {
            return;
        }
        if self.events.len() >= MAX_EVENTS {
            self.events.pop_front();
        }
        self.events.push_back(DiagEvent {
            at: self.started_at.elapsed(),
            message: clean,
        });
    }

    /// Starts a fresh session summary when recording or streaming begins.
    pub fn start_session(&mut self, kind: impl Into<String>, adaptive_target_kbps: Option<u32>) {
        let kind = kind.into();
        self.log(format!("Sesión iniciada ({kind})"));
        self.session = Some(SessionSummary {
            kind,
            adaptive_target_kbps,
            adaptive_min_kbps: adaptive_target_kbps,
            ..SessionSummary::default()
        });
        self.last_sample_at = Instant::now() - Duration::from_secs(2);
    }

    /// Clears the event log while preserving the app start clock.
    pub fn clear(&mut self) {
        self.events.clear();
    }

    /// Formats a clean Markdown report ready to paste into an issue or chat.
    pub fn render_report(&self, env: &EnvSnapshot, cfg: &ConfigSnapshot) -> String {
        let mut out = String::with_capacity(2048);
        out.push_str("# Informe de diagnóstico — Mirilla\n\n");

        out.push_str("## Entorno\n");
        out.push_str(&format!("- **Versión:** Mirilla {}\n", env.version));
        match env.windows_version {
            Some((major, build)) => out.push_str(&format!("- **Windows:** {major}.0 (build {build})\n")),
            None => out.push_str("- **Windows:** desconocido\n"),
        }
        out.push_str(&format!(
            "- **Modo:** {}\n",
            if env.installed { "Instalado (MSI)" } else { "Portable" }
        ));
        out.push_str(&format!("- **Idioma:** {}\n", env.language));
        if !env.adapters.is_empty() {
            out.push_str(&format!("- **GPUs detectadas:** {}\n", env.adapters.join(" | ")));
        }
        if !env.hw_h264_encoders.is_empty() {
            out.push_str(&format!("- **Codificadores H.264 por hardware:** {}\n", env.hw_h264_encoders.join(", ")));
        } else {
            out.push_str("- **Codificadores H.264 por hardware:** ninguno detectado todavía\n");
        }
        if !env.screens.is_empty() {
            out.push_str(&format!("- **Pantallas:** {}\n", env.screens.join(" | ")));
        }
        out.push_str(&format!(
            "- **Ocultar de captura (WDA_EXCLUDEFROMCAPTURE):** {}\n",
            if env.capture_hidden_ok { "OK" } else { "FALLÓ" }
        ));
        out.push_str(&format!(
            "- **Pantalla completa exclusiva detectada:** {}\n",
            if env.fullscreen_warning { "Sí" } else { "No" }
        ));
        if let Some(hw) = &env.hotkey_warning {
            out.push_str(&format!("- **Aviso de atajos:** {}\n", sanitize(hw)));
        }

        out.push_str("\n## Configuración (sin secretos)\n");
        out.push_str(&format!(
            "- **Video:** {} @ {} fps · códec {} · codificador {} · calidad {}\n",
            cfg.resolution, cfg.fps, cfg.codec, cfg.encoder_pref, cfg.quality
        ));
        out.push_str(&format!(
            "- **Transmisión:** {} ({} destino/s) · {} kbps · adaptable: {}\n",
            cfg.stream_service,
            cfg.stream_targets,
            cfg.stream_bitrate_kbps,
            if cfg.adaptive_bitrate { "sí" } else { "no" }
        ));
        out.push_str(&format!(
            "- **Rendimiento y audio:** prioridad alta: {} · multipista: {} · VOD con audio aparte: {} · RNNoise: {} · lienzo: {} · vista previa: {} fps\n",
            if cfg.high_priority_recording { "sí" } else { "no" },
            if cfg.multi_track_audio { "sí" } else { "no" },
            if cfg.vod_audio { "sí" } else { "no" },
            if cfg.mic_denoise { "sí" } else { "no" },
            cfg.canvas,
            cfg.preview_fps
        ));
        out.push_str(&format!(
            "- **Escenas:** {} · fuentes activas: {}\n",
            cfg.scene_count,
            if cfg.active_scene_sources.is_empty() {
                "ninguna".to_owned()
            } else {
                cfg.active_scene_sources.join(", ")
            }
        ));

        out.push_str("\n## Última sesión / sesión actual\n");
        if let Some(s) = &self.session {
            out.push_str(&format!("- **Tipo:** {} · **Duración:** {}\n", s.kind, format_mmss(s.duration_secs)));
            let enc = s.encoder.as_deref().unwrap_or("sin datos");
            out.push_str(&format!(
                "- **Codificador activo:** {enc} ({})\n",
                if s.is_software_encoder { "CPU / Software" } else { "GPU / Hardware" }
            ));
            out.push_str(&format!(
                "- **Cuadros:** capturados={} · codificados={} · perdidos rendimiento (lagged)={} · perdidos red (dropped)={}\n",
                s.captured_frames, s.encoded_frames, s.lagged_frames, s.dropped_frames
            ));
            if let Some(capture) = &s.capture {
                out.push_str(&format!("- **Captura:** {capture}\n"));
            }
            if let Some(fps) = s.last_output_fps {
                out.push_str(&format!("- **FPS de salida (última muestra):** {fps:.1}\n"));
            }
            if let Some(avg_cpu) = s.avg_cpu() {
                out.push_str(&format!("- **CPU Mirilla:** promedio {avg_cpu:.1}% · pico {:.1}%\n", s.cpu_peak));
            }
            if let Some(avg_ram) = s.avg_ram_mb() {
                out.push_str(&format!("- **RAM Mirilla:** promedio {avg_ram:.1} MB · pico {:.1} MB\n", s.ram_mb_peak));
            }
            if let Some(target) = s.adaptive_target_kbps {
                let min_k = s.adaptive_min_kbps.unwrap_or(target);
                out.push_str(&format!(
                    "- **Bitrate adaptable:** objetivo {target} kbps · mínimo {min_k} kbps · cambios {}\n",
                    s.adaptive_changes
                ));
            }
        } else {
            out.push_str("- Todavía no se ejecutó ninguna grabación ni transmisión en esta instancia.\n");
        }

        out.push_str("\n## Bitácora de eventos\n");
        if self.events.is_empty() {
            out.push_str("- (sin eventos)\n");
        } else {
            out.push_str("```text\n");
            for ev in &self.events {
                out.push_str(&format!("[{}] {}\n", format_mmss(ev.at.as_secs()), ev.message));
            }
            out.push_str("```\n");
        }
        out
    }
}

pub fn format_mmss(secs: u64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

/// Defensively redacts query strings, Bearer tokens, the word after `oauth`, and Windows user
/// profile paths.
pub fn sanitize(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut after_scheme = false;
    for word in raw.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        let lower = word.to_ascii_lowercase();
        // Lo que sigue a `oauth` o a `bearer` es el token.
        let secret = after_scheme || lower.starts_with("bearer");
        after_scheme = lower.starts_with("oauth") || lower.starts_with("bearer");
        if secret || lower.contains("access_token=") || lower.contains("refresh_token=") || lower.contains("client_id=") {
            out.push_str("[REDACTED]");
        } else if let Some((head, _)) = word.split_once('?')
            && (lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("wss://") || lower.starts_with("rtmp"))
        {
            out.push_str(head);
            out.push_str("?[REDACTED]");
        } else if let Some(idx) = lower.find("\\users\\") {
            // El nombre se tapa igual aunque el texto termine ahí, sin barra.
            let after = &word[idx + 7..];
            out.push_str(&word[..idx + 7]);
            out.push_str("<user>");
            if let Some(slash) = after.find('\\') {
                out.push_str(&after[slash..]);
            }
        } else {
            out.push_str(word);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_buffer_caps_at_max_events() {
        let mut diag = DiagLog::new();
        for i in 0..(MAX_EVENTS + 25) {
            diag.log(format!("event {i}"));
        }
        assert_eq!(diag.events.len(), MAX_EVENTS);
        assert_eq!(diag.events.front().unwrap().message, "event 25");
        assert_eq!(diag.events.back().unwrap().message, format!("event {}", MAX_EVENTS + 24));
    }

    #[test]
    fn session_summary_tracks_avg_peak_and_adaptive_steps() {
        let mut s = SessionSummary::default();
        s.record_sample(4.0, Some(100 * 1024 * 1024));
        s.record_sample(10.0, Some(200 * 1024 * 1024));
        assert!((s.avg_cpu().unwrap() - 7.0).abs() < 0.01);
        assert!((s.cpu_peak - 10.0).abs() < 0.01);
        assert!((s.avg_ram_mb().unwrap() - 150.0).abs() < 0.1);
        assert!((s.ram_mb_peak - 200.0).abs() < 0.1);

        s.adaptive_target_kbps = Some(4500);
        s.adaptive_min_kbps = Some(4500);
        s.record_adaptive_change(3600);
        s.record_adaptive_change(2880);
        s.record_adaptive_change(3300);
        assert_eq!(s.adaptive_changes, 3);
        assert_eq!(s.adaptive_min_kbps, Some(2880));
    }

    #[test]
    fn the_capture_log_notes_changes_and_never_each_picture() {
        let mut log = CaptureLog::default();
        assert_eq!(log.summary(), None);
        for _ in 0..500 {
            log.picture("ventana (WGC)", 87, (1920, 1080), false);
        }
        assert_eq!(log.take_notes(), ["Captura: ventana (WGC), BGRA8, 1920×1080"]);
        log.picture("pantalla (duplicación)", 10, (1920, 1080), false);
        assert_eq!(log.take_notes(), ["Captura: pantalla (duplicación), RGBA16F, 1920×1080"]);
        log.held(2);
        log.held(2);
        assert_eq!(log.take_notes(), ["Captura: 2 imágenes demasiado oscuras descartadas (van 2), pantalla (duplicación), RGBA16F"]);
        // The pointer moving is counted apart, noted once, and changes nothing of how pictures come.
        for _ in 0..30 {
            log.picture("pantalla (duplicación)", 24, (1920, 1080), true);
        }
        assert_eq!(log.take_notes(), ["Captura: pantalla (duplicación), avisos de puntero solo, RGB10A2"]);
        // A new stage counts from the start.
        log.held(1);
        assert_eq!(log.summary().unwrap(), "ventana (WGC), BGRA8: 500 | pantalla (duplicación), RGBA16F: 1 | pantalla (duplicación), RGB10A2, solo puntero: 30 · cambios=2 · oscuras descartadas=3");
        log.take_notes();
        // Back and forth on every picture: noted up to a point, then only counted.
        for i in 0..1000 {
            log.picture("ventana (WGC)", if i % 2 == 0 { 87 } else { 91 }, (1920, 1080), false);
        }
        assert!(log.take_notes().len() <= MAX_CAPTURE_CHANGES as usize + 1);
        assert!(log.summary().unwrap().contains("cambios=1002"));
    }

    #[test]
    fn sanitize_strips_tokens_urls_and_windows_username() {
        assert_eq!(sanitize("https://api.twitch.tv/ws?token=secret123"), "https://api.twitch.tv/ws?[REDACTED]");
        assert_eq!(sanitize("access_token=abc refresh_token=xyz"), "[REDACTED] [REDACTED]");
        assert_eq!(sanitize(r"C:\Users\Sebas\Videos\clip.mp4"), r"C:\Users\<user>\Videos\clip.mp4");
        assert_eq!(sanitize(r"C:\Users\Sebas"), r"C:\Users\<user>");
        assert_eq!(sanitize("oauth abc123"), "oauth [REDACTED]");
        assert_eq!(sanitize("Bearer abc123"), "[REDACTED] [REDACTED]");
    }

    #[test]
    fn report_includes_environment_config_session_and_events() {
        let mut diag = DiagLog::new();
        diag.start_session("Grabación", None);
        if let Some(s) = &mut diag.session {
            s.encoder = Some("NVIDIA H.264".into());
            s.encoded_frames = 3600;
            s.record_sample(5.5, Some(120 * 1024 * 1024));
        }
        let report = diag.render_report(
            &EnvSnapshot { version: "0.1.0", windows_version: Some((10, 22631)), installed: false, language: "Español", capture_hidden_ok: true, ..Default::default() },
            &ConfigSnapshot { resolution: "1080p".into(), fps: 60, codec: "H.264".into(), encoder_pref: "Auto".into(), quality: "Media".into(), stream_service: "Twitch".into(), stream_targets: 1, stream_bitrate_kbps: 4500, adaptive_bitrate: true, canvas: "16:9".into(), preview_fps: 30, scene_count: 1, active_scene_sources: vec!["Display".into()], ..Default::default() },
        );
        assert!(report.contains("Mirilla 0.1.0"));
        assert!(report.contains("Portable"));
        assert!(report.contains("NVIDIA H.264"));
        assert!(report.contains("codificados=3600"));
    }
}
