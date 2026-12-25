//! Twitch read-only chat and alerts over EventSub WebSocket (`wss://`) using OAuth 2.0 Device Code
//! flow (public desktop app, no client secret required).
//!
//! Supported alerts (all drawn by Mirilla, no browser source needed):
//! - Follow (`channel.follow`, requires `moderator:read:followers`)
//! - Subscription / Gift Sub (`channel.chat.notification`, `user:read:chat`)
//! - Raid (`channel.chat.notification`, `user:read:chat`)
//! - Bits (`channel.chat.message` with `cheer`, `user:read:chat`)

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::i18n::tr;

pub const EVENTSUB_WS_URL: &str = "wss://eventsub.wss.twitch.tv/ws";
pub const DEVICE_CODE_URL: &str = "https://id.twitch.tv/oauth2/device";
pub const TOKEN_URL: &str = "https://id.twitch.tv/oauth2/token";
pub const SUBSCRIPTIONS_URL: &str = "https://api.twitch.tv/helix/eventsub/subscriptions";
pub const USERS_URL: &str = "https://api.twitch.tv/helix/users";
pub const SCOPES: &str = "user:read:chat moderator:read:followers";

/// Max chat messages kept in memory for display.
pub const MAX_CHAT_MESSAGES: usize = 150;
/// How long an alert stays visible on screen.
pub const ALERT_DURATION: Duration = Duration::from_secs(6);

/// A single chat line shown in the floating bar's Chat panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatMessage {
    pub user: String,
    pub text: String,
    /// Optional hex color like `"#FF4500"` from Twitch.
    pub color: Option<String>,
    pub bits: u32,
}

/// The four alert types drawn natively by Mirilla.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AlertKind {
    Follow { user: String },
    Subscription { user: String, tier: String, gifted: bool, count: u32 },
    Raid { user: String, viewers: u32 },
    Bits { user: String, amount: u32 },
}

impl AlertKind {
    pub fn title_and_body(&self) -> (&'static str, String) {
        match self {
            Self::Follow { user } => (
                tr!("Nuevo seguidor", "New follower"),
                tr!("{} te empezó a seguir", "{} just followed you", user),
            ),
            Self::Subscription { user, tier, gifted: true, count } if *count > 1 => (
                tr!("Suscripciones regaladas", "Gifted subscriptions"),
                tr!("{} regaló {} subs ({})", "{} gifted {} subs ({})", user, count, tier),
            ),
            Self::Subscription { user, tier, gifted: true, .. } => (
                tr!("Suscripción regalada", "Gifted subscription"),
                tr!("{} regaló una sub ({})", "{} gifted a sub ({})", user, tier),
            ),
            Self::Subscription { user, tier, gifted: false, .. } => (
                tr!("Nueva suscripción", "New subscription"),
                tr!("{} se suscribió ({})", "{} subscribed ({})", user, tier),
            ),
            Self::Raid { user, viewers } => (
                tr!("¡Raid!", "Raid!"),
                tr!("{} llegó con {} espectadores", "{} raided with {} viewers", user, viewers),
            ),
            Self::Bits { user, amount } => (
                tr!("¡Bits!", "Bits!"),
                tr!("{} envió {} bits", "{} cheered {} bits", user, amount),
            ),
        }
    }
}

/// Active alert queued for display.
#[derive(Clone, Debug)]
pub struct Alert {
    pub kind: AlertKind,
    pub shown_at: Option<Instant>,
}

/// Parsed EventSub WebSocket frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EventSubEvent {
    Welcome { session_id: String, keepalive_secs: u64 },
    Keepalive,
    Reconnect { url: String },
    ChatMessage(ChatMessage),
    Alert(AlertKind),
    Ignored,
}

/// Messages sent from the Twitch background worker to the UI.
#[derive(Clone, Debug)]
pub enum TwitchEvent {
    Connected { user: String },
    Reconnecting,
    Disconnected(String),
    Chat(ChatMessage),
    Alert(AlertKind),
    AuthReady { login: String, user_id: String, access_token: String, refresh_token: String },
    AuthCode { user_code: String, verification_uri: String },
    AuthError(String),
}

/// Small in-memory chat + alert store used by the UI.
#[derive(Default)]
pub struct TwitchState {
    pub messages: VecDeque<ChatMessage>,
    pub alerts: VecDeque<Alert>,
    pub status: Option<String>,
    pub connected: bool,
    pub auth_code: Option<(String, String)>,
}

impl TwitchState {
    pub fn push_message(&mut self, msg: ChatMessage) {
        if self.messages.len() >= MAX_CHAT_MESSAGES {
            self.messages.pop_front();
        }
        self.messages.push_back(msg);
    }

    pub fn push_alert(&mut self, kind: AlertKind) {
        self.alerts.push_back(Alert { kind, shown_at: None });
    }

    /// Returns the alert currently being shown (starting its timer if new), removing expired ones.
    pub fn current_alert(&mut self, now: Instant) -> Option<&AlertKind> {
        while let Some(front) = self.alerts.front() {
            if let Some(started) = front.shown_at
                && now.duration_since(started) >= ALERT_DURATION
            {
                self.alerts.pop_front();
            } else {
                break;
            }
        }
        let front = self.alerts.front_mut()?;
        if front.shown_at.is_none() {
            front.shown_at = Some(now);
        }
        Some(&front.kind)
    }
}

/// Parses a raw Twitch EventSub WebSocket JSON message.
/// Filters out shared-chat messages/alerts coming from another broadcaster when `broadcaster_id` is given.
pub fn parse_eventsub_message(raw: &str, broadcaster_id: Option<&str>) -> Result<EventSubEvent, String> {
    let val: serde_json::Value = serde_json::from_str(raw).map_err(|e| e.to_string())?;
    let msg_type = val.pointer("/metadata/message_type").and_then(|v| v.as_str()).unwrap_or("");
    match msg_type {
        "session_welcome" => {
            let session_id = val
                .pointer("/payload/session/id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "missing session.id in session_welcome".to_owned())?
                .to_owned();
            let keepalive_secs = val
                .pointer("/payload/session/keepalive_timeout_seconds")
                .and_then(|v| v.as_u64())
                .unwrap_or(30);
            Ok(EventSubEvent::Welcome { session_id, keepalive_secs })
        }
        "session_keepalive" => Ok(EventSubEvent::Keepalive),
        "session_reconnect" => {
            let url = val
                .pointer("/payload/session/reconnect_url")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "missing reconnect_url in session_reconnect".to_owned())?
                .to_owned();
            Ok(EventSubEvent::Reconnect { url })
        }
        "notification" => {
            let sub_type = val.pointer("/metadata/subscription_type").and_then(|v| v.as_str()).unwrap_or("");
            let Some(event) = val.pointer("/payload/event") else {
                return Ok(EventSubEvent::Ignored);
            };
            // Shared chat guard: ignore events originating from a different broadcaster.
            if let (Some(ours), Some(source)) = (broadcaster_id, event.get("source_broadcaster_user_id").and_then(|v| v.as_str()))
                && !source.is_empty()
                && source != ours
            {
                return Ok(EventSubEvent::Ignored);
            }
            match sub_type {
                "channel.chat.message" => {
                    let user = event.get("chatter_user_name").and_then(|v| v.as_str()).unwrap_or("?").to_owned();
                    let text = event.pointer("/message/text").and_then(|v| v.as_str()).unwrap_or("").to_owned();
                    let color = event
                        .get("color")
                        .and_then(|v| v.as_str())
                        .filter(|c| !c.is_empty())
                        .map(str::to_owned);
                    let bits = event.pointer("/cheer/bits").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                    Ok(EventSubEvent::ChatMessage(ChatMessage { user, text, color, bits }))
                }
                "channel.follow" => {
                    let user = event.get("user_name").and_then(|v| v.as_str()).unwrap_or("?").to_owned();
                    Ok(EventSubEvent::Alert(AlertKind::Follow { user }))
                }
                "channel.chat.notification" => {
                    let user = event.get("chatter_user_name").and_then(|v| v.as_str()).unwrap_or("?").to_owned();
                    let notice = event.get("notice_type").and_then(|v| v.as_str()).unwrap_or("");
                    match notice {
                        "sub" | "resub" => {
                            let tier_raw = event
                                .pointer(&format!("/{notice}/sub_tier"))
                                .and_then(|v| v.as_str())
                                .unwrap_or("1000");
                            let tier = format_tier(tier_raw);
                            Ok(EventSubEvent::Alert(AlertKind::Subscription { user, tier, gifted: false, count: 1 }))
                        }
                        "sub_gift" => {
                            // Individual gifts that belong to a community gift bomb are already
                            // announced once by `community_sub_gift`; skip them to avoid N duplicates.
                            if event.pointer("/sub_gift/community_gift_id").is_some_and(|v| !v.is_null()) {
                                return Ok(EventSubEvent::Ignored);
                            }
                            let tier_raw = event.pointer("/sub_gift/sub_tier").and_then(|v| v.as_str()).unwrap_or("1000");
                            Ok(EventSubEvent::Alert(AlertKind::Subscription {
                                user,
                                tier: format_tier(tier_raw),
                                gifted: true,
                                count: 1,
                            }))
                        }
                        "community_sub_gift" => {
                            let tier_raw = event.pointer("/community_sub_gift/sub_tier").and_then(|v| v.as_str()).unwrap_or("1000");
                            let count = event.pointer("/community_sub_gift/total").and_then(|v| v.as_u64()).unwrap_or(1) as u32;
                            Ok(EventSubEvent::Alert(AlertKind::Subscription {
                                user,
                                tier: format_tier(tier_raw),
                                gifted: true,
                                count,
                            }))
                        }
                        "raid" => {
                            let viewers = event.pointer("/raid/viewer_count").and_then(|v| v.as_u64()).unwrap_or(1) as u32;
                            Ok(EventSubEvent::Alert(AlertKind::Raid { user, viewers }))
                        }
                        _ => Ok(EventSubEvent::Ignored),
                    }
                }
                _ => Ok(EventSubEvent::Ignored),
            }
        }
        _ => Ok(EventSubEvent::Ignored),
    }
}

fn format_tier(raw: &str) -> String {
    match raw {
        "2000" => tr!("Nivel 2", "Tier 2").to_owned(),
        "3000" => tr!("Nivel 3", "Tier 3").to_owned(),
        _ => tr!("Nivel 1", "Tier 1").to_owned(),
    }
}

fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Handle to the running Twitch EventSub worker thread.
pub struct TwitchWorker {
    stop: Arc<AtomicBool>,
    pub rx: Receiver<TwitchEvent>,
    _thread: Option<JoinHandle<()>>,
}

impl Drop for TwitchWorker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Saved Twitch OAuth info (tokens are DPAPI-sealed when saved to disk).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TwitchConfig {
    /// Public Twitch Client ID registered at https://dev.twitch.tv/console/apps.
    pub client_id: String,
    pub login: String,
    pub user_id: String,
    pub access_token: String,
    pub refresh_token: String,
}

impl TwitchConfig {
    pub fn has_credentials(&self) -> bool {
        !self.client_id.trim().is_empty() && !self.access_token.trim().is_empty() && !self.user_id.trim().is_empty()
    }
}

impl TwitchWorker {
    /// Starts the EventSub WebSocket loop using an existing access token.
    pub fn start_eventsub(cfg: TwitchConfig, ctx: eframe::egui::Context) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = stop.clone();
        let (tx, rx) = mpsc::channel();
        let thread = thread::spawn(move || {
            run_eventsub_loop(cfg, stop_flag, tx, ctx);
        });
        Self { stop, rx, _thread: Some(thread) }
    }

    /// Starts the OAuth 2.0 Device Code flow (opens the browser verification page automatically).
    pub fn start_device_auth(client_id: String, ctx: eframe::egui::Context) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = stop.clone();
        let (tx, rx) = mpsc::channel();
        let thread = thread::spawn(move || {
            run_device_auth(client_id, stop_flag, tx, ctx);
        });
        Self { stop, rx, _thread: Some(thread) }
    }
}

fn run_device_auth(client_id: String, stop: Arc<AtomicBool>, tx: Sender<TwitchEvent>, ctx: eframe::egui::Context) {
    let client_id = client_id.trim().to_owned();
    let encoded_id = percent_encode(&client_id);
    let form = format!("client_id={encoded_id}&scopes={}", SCOPES.replace(' ', "%20"));
    let body = match crate::platform::sys::http_post_form(DEVICE_CODE_URL, &form) {
        Ok(b) => b,
        Err(e) => {
            let _ = tx.send(TwitchEvent::AuthError(format!("Twitch device auth: {e}")));
            ctx.request_repaint();
            return;
        }
    };
    let val: serde_json::Value = match serde_json::from_str(&body) {
        Ok(v) => v,
        Err(e) => {
            let _ = tx.send(TwitchEvent::AuthError(tr!("Respuesta inválida de Twitch: {}", "Invalid Twitch response: {}", e)));
            ctx.request_repaint();
            return;
        }
    };
    let Some(device_code) = val.get("device_code").and_then(|v| v.as_str()).map(str::to_owned) else {
        let msg = val.get("message").and_then(|v| v.as_str()).unwrap_or("no device_code").to_owned();
        let _ = tx.send(TwitchEvent::AuthError(msg));
        ctx.request_repaint();
        return;
    };
    let user_code = val.get("user_code").and_then(|v| v.as_str()).unwrap_or("").to_owned();
    let verify_uri = val
        .get("verification_uri")
        .and_then(|v| v.as_str())
        .unwrap_or("https://www.twitch.tv/activate")
        .to_owned();
    let interval = Duration::from_secs(val.get("interval").and_then(|v| v.as_u64()).unwrap_or(5).max(3));
    let expires = Instant::now() + Duration::from_secs(val.get("expires_in").and_then(|v| v.as_u64()).unwrap_or(300));

    let _ = tx.send(TwitchEvent::AuthCode { user_code, verification_uri: verify_uri.clone() });
    crate::platform::sys::open_url(&verify_uri);
    ctx.request_repaint();

    let poll_form = format!(
        "client_id={encoded_id}&device_code={}&grant_type=urn:ietf:params:oauth:grant-type:device_code",
        percent_encode(&device_code)
    );
    while !stop.load(Ordering::Relaxed) && Instant::now() < expires {
        thread::sleep(interval);
        if stop.load(Ordering::Relaxed) {
            return;
        }
        let Ok(resp) = crate::platform::sys::http_post_form(TOKEN_URL, &poll_form) else { continue };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&resp) else { continue };
        if let Some(access_token) = v.get("access_token").and_then(|t| t.as_str()).map(str::to_owned) {
            let refresh_token = v.get("refresh_token").and_then(|t| t.as_str()).unwrap_or("").to_owned();
            let bearer = format!("Bearer {access_token}");
            let (login, user_id) = match crate::platform::sys::http_request_json(
                USERS_URL,
                false,
                &[("Client-Id", &client_id), ("Authorization", &bearer)],
                None,
            ) {
                Ok((200, user_body)) => {
                    let uv: serde_json::Value = serde_json::from_str(&user_body).unwrap_or_default();
                    let u = uv.pointer("/data/0");
                    (
                        u.and_then(|x| x.get("login")).and_then(|x| x.as_str()).unwrap_or("").to_owned(),
                        u.and_then(|x| x.get("id")).and_then(|x| x.as_str()).unwrap_or("").to_owned(),
                    )
                }
                _ => (String::new(), String::new()),
            };
            if user_id.is_empty() {
                let _ = tx.send(TwitchEvent::AuthError(
                    tr!("No se pudo obtener el usuario de Twitch.", "Could not fetch the Twitch user profile.").to_owned(),
                ));
                ctx.request_repaint();
                return;
            }
            let _ = tx.send(TwitchEvent::AuthReady { login, user_id, access_token, refresh_token });
            ctx.request_repaint();
            return;
        }
        let msg = v.get("message").and_then(|m| m.as_str()).unwrap_or("");
        if msg == "authorization_pending" || msg.is_empty() {
            continue;
        }
        let _ = tx.send(TwitchEvent::AuthError(msg.to_owned()));
        ctx.request_repaint();
        return;
    }
    if !stop.load(Ordering::Relaxed) {
        let _ = tx.send(TwitchEvent::AuthError(
            tr!("Se venció el código de inicio de sesión.", "The sign-in code expired.").to_owned(),
        ));
        ctx.request_repaint();
    }
}

fn refresh_access_token(cfg: &mut TwitchConfig) -> Result<(), String> {
    if cfg.refresh_token.trim().is_empty() {
        return Err(tr!("Sesión de Twitch vencida; volvé a conectar en Ajustes.", "Twitch session expired; reconnect in Settings.").to_owned());
    }
    let form = format!(
        "client_id={}&grant_type=refresh_token&refresh_token={}",
        percent_encode(cfg.client_id.trim()),
        percent_encode(cfg.refresh_token.trim()),
    );
    let body = crate::platform::sys::http_post_form(TOKEN_URL, &form)?;
    let val: serde_json::Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    let Some(access) = val.get("access_token").and_then(|v| v.as_str()) else {
        let msg = val.get("message").and_then(|v| v.as_str()).unwrap_or("token refresh failed");
        return Err(msg.to_owned());
    };
    cfg.access_token = access.to_owned();
    if let Some(refresh) = val.get("refresh_token").and_then(|v| v.as_str()) {
        cfg.refresh_token = refresh.to_owned();
    }
    Ok(())
}

enum SubscribeErr {
    Unauthorized,
    Other(String),
}

fn subscribe_eventsub(cfg: &TwitchConfig, session_id: &str) -> Result<(), SubscribeErr> {
    let bearer = format!("Bearer {}", cfg.access_token);
    let headers = [("Client-Id", cfg.client_id.as_str()), ("Authorization", bearer.as_str())];
    let subs = [
        serde_json::json!({
            "type": "channel.chat.message",
            "version": "1",
            "condition": { "broadcaster_user_id": cfg.user_id, "user_id": cfg.user_id },
            "transport": { "method": "websocket", "session_id": session_id }
        }),
        serde_json::json!({
            "type": "channel.chat.notification",
            "version": "1",
            "condition": { "broadcaster_user_id": cfg.user_id, "user_id": cfg.user_id },
            "transport": { "method": "websocket", "session_id": session_id }
        }),
        serde_json::json!({
            "type": "channel.follow",
            "version": "2",
            "condition": { "broadcaster_user_id": cfg.user_id, "moderator_user_id": cfg.user_id },
            "transport": { "method": "websocket", "session_id": session_id }
        }),
    ];
    for body in subs {
        let (code, text) = crate::platform::sys::http_request_json(SUBSCRIPTIONS_URL, true, &headers, Some(&body.to_string()))
            .map_err(SubscribeErr::Other)?;
        if code == 401 {
            return Err(SubscribeErr::Unauthorized);
        }
        if !(200..300).contains(&code) {
            return Err(SubscribeErr::Other(format!("EventSub subscribe failed ({code}): {text}")));
        }
    }
    Ok(())
}

fn connect_wss(url: &str) -> Result<tungstenite::WebSocket<schannel::tls_stream::TlsStream<std::net::TcpStream>>, String> {
    let rest = url.strip_prefix("wss://").ok_or_else(|| "URL must start with wss://".to_owned())?;
    let host_port = rest.split('/').next().unwrap_or(rest);
    let (host, port) = host_port.split_once(':').unwrap_or((host_port, "443"));
    let tcp = std::net::TcpStream::connect((host, port.parse::<u16>().unwrap_or(443))).map_err(|e| e.to_string())?;
    let _ = tcp.set_read_timeout(Some(Duration::from_secs(5)));
    let cred = schannel::schannel_cred::SchannelCred::builder()
        .acquire(schannel::schannel_cred::Direction::Outbound)
        .map_err(|e| e.to_string())?;
    let tls = schannel::tls_stream::Builder::new()
        .domain(host)
        .connect(cred, tcp)
        .map_err(|e| e.to_string())?;
    let (ws, _) = tungstenite::client(url, tls).map_err(|e| e.to_string())?;
    Ok(ws)
}

fn run_eventsub_loop(mut cfg: TwitchConfig, stop: Arc<AtomicBool>, tx: Sender<TwitchEvent>, ctx: eframe::egui::Context) {
    let mut url = EVENTSUB_WS_URL.to_owned();
    let mut subscribed = false;
    let mut pending_ws: Option<tungstenite::WebSocket<schannel::tls_stream::TlsStream<std::net::TcpStream>>> = None;
    while !stop.load(Ordering::Relaxed) {
        let mut ws = match pending_ws.take() {
            Some(w) => w,
            None => match connect_wss(&url) {
                Ok(w) => w,
                Err(e) => {
                    let _ = tx.send(TwitchEvent::Disconnected(e));
                    ctx.request_repaint();
                    thread::sleep(Duration::from_secs(5));
                    url = EVENTSUB_WS_URL.to_owned();
                    subscribed = false;
                    continue;
                }
            },
        };
        let mut last_seen = Instant::now();
        let mut keepalive = Duration::from_secs(45);
        while !stop.load(Ordering::Relaxed) {
            match ws.read() {
                Ok(tungstenite::Message::Text(text)) => {
                    last_seen = Instant::now();
                    match parse_eventsub_message(text.as_str(), Some(&cfg.user_id)) {
                        Ok(EventSubEvent::Welcome { session_id, keepalive_secs }) => {
                            keepalive = Duration::from_secs(keepalive_secs + 15);
                            if !subscribed {
                                let res = match subscribe_eventsub(&cfg, &session_id) {
                                    Ok(()) => Ok(()),
                                    Err(SubscribeErr::Unauthorized) => match refresh_access_token(&mut cfg) {
                                        Ok(()) => {
                                            let _ = tx.send(TwitchEvent::AuthReady {
                                                login: cfg.login.clone(),
                                                user_id: cfg.user_id.clone(),
                                                access_token: cfg.access_token.clone(),
                                                refresh_token: cfg.refresh_token.clone(),
                                            });
                                            subscribe_eventsub(&cfg, &session_id).map_err(|e| match e {
                                                SubscribeErr::Unauthorized => "401 Unauthorized".to_owned(),
                                                SubscribeErr::Other(s) => s,
                                            })
                                        }
                                        Err(e) => Err(e),
                                    },
                                    Err(SubscribeErr::Other(e)) => Err(e),
                                };
                                match res {
                                    Ok(()) => {
                                        subscribed = true;
                                        let _ = tx.send(TwitchEvent::Connected { user: cfg.login.clone() });
                                    }
                                    Err(e) => {
                                        let _ = tx.send(TwitchEvent::Disconnected(e));
                                    }
                                }
                                ctx.request_repaint();
                            } else {
                                let _ = tx.send(TwitchEvent::Connected { user: cfg.login.clone() });
                                ctx.request_repaint();
                            }
                        }
                        Ok(EventSubEvent::Keepalive) => {}
                        Ok(EventSubEvent::Reconnect { url: next_url }) => {
                            let _ = tx.send(TwitchEvent::Reconnecting);
                            ctx.request_repaint();
                            // Connect to the new socket before closing the old one so events are not missed.
                            if let Ok(next_ws) = connect_wss(&next_url) {
                                pending_ws = Some(next_ws);
                            } else {
                                url = EVENTSUB_WS_URL.to_owned();
                                subscribed = false;
                            }
                            break;
                        }
                        Ok(EventSubEvent::ChatMessage(msg)) => {
                            if msg.bits > 0 {
                                let _ = tx.send(TwitchEvent::Alert(AlertKind::Bits {
                                    user: msg.user.clone(),
                                    amount: msg.bits,
                                }));
                            }
                            let _ = tx.send(TwitchEvent::Chat(msg));
                            ctx.request_repaint();
                        }
                        Ok(EventSubEvent::Alert(alert)) => {
                            let _ = tx.send(TwitchEvent::Alert(alert));
                            ctx.request_repaint();
                        }
                        Ok(EventSubEvent::Ignored) | Err(_) => {}
                    }
                }
                Ok(tungstenite::Message::Ping(payload)) => {
                    let _ = ws.send(tungstenite::Message::Pong(payload));
                }
                Ok(tungstenite::Message::Close(_)) => {
                    let _ = tx.send(TwitchEvent::Reconnecting);
                    ctx.request_repaint();
                    url = EVENTSUB_WS_URL.to_owned();
                    subscribed = false;
                    break;
                }
                Err(tungstenite::Error::Io(ref e))
                    if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) =>
                {
                    if last_seen.elapsed() > keepalive {
                        let _ = tx.send(TwitchEvent::Reconnecting);
                        ctx.request_repaint();
                        url = EVENTSUB_WS_URL.to_owned();
                        subscribed = false;
                        break;
                    }
                }
                Err(e) => {
                    let _ = tx.send(TwitchEvent::Disconnected(e.to_string()));
                    ctx.request_repaint();
                    url = EVENTSUB_WS_URL.to_owned();
                    subscribed = false;
                    thread::sleep(Duration::from_secs(3));
                    break;
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_welcome_keepalive_and_reconnect() {
        let welcome = r#"{"metadata":{"message_type":"session_welcome"},"payload":{"session":{"id":"abc123","keepalive_timeout_seconds":10}}}"#;
        assert_eq!(
            parse_eventsub_message(welcome, None).unwrap(),
            EventSubEvent::Welcome { session_id: "abc123".into(), keepalive_secs: 10 }
        );
        let ka = r#"{"metadata":{"message_type":"session_keepalive"},"payload":{}}"#;
        assert_eq!(parse_eventsub_message(ka, None).unwrap(), EventSubEvent::Keepalive);
        let rc = r#"{"metadata":{"message_type":"session_reconnect"},"payload":{"session":{"reconnect_url":"wss://next.example/ws"}}}"#;
        assert_eq!(
            parse_eventsub_message(rc, None).unwrap(),
            EventSubEvent::Reconnect { url: "wss://next.example/ws".into() }
        );
    }

    #[test]
    fn parses_chat_bits_follow_sub_and_raid_and_filters_shared_chat() {
        let chat = r##"{"metadata":{"message_type":"notification","subscription_type":"channel.chat.message"},"payload":{"event":{"chatter_user_name":"Ana","color":"#ffd35c","message":{"text":"hola!"},"cheer":{"bits":100},"source_broadcaster_user_id":"1"}}}"##;
        assert_eq!(
            parse_eventsub_message(chat, Some("1")).unwrap(),
            EventSubEvent::ChatMessage(ChatMessage { user: "Ana".into(), text: "hola!".into(), color: Some("#ffd35c".into()), bits: 100 })
        );
        assert_eq!(parse_eventsub_message(chat, Some("2")).unwrap(), EventSubEvent::Ignored, "shared chat from other channel is skipped");

        let follow = r#"{"metadata":{"message_type":"notification","subscription_type":"channel.follow"},"payload":{"event":{"user_name":"Luis"}}}"#;
        assert_eq!(parse_eventsub_message(follow, Some("1")).unwrap(), EventSubEvent::Alert(AlertKind::Follow { user: "Luis".into() }));

        let raid = r#"{"metadata":{"message_type":"notification","subscription_type":"channel.chat.notification"},"payload":{"event":{"chatter_user_name":"Pau","notice_type":"raid","raid":{"viewer_count":42}}}}"#;
        assert_eq!(
            parse_eventsub_message(raid, Some("1")).unwrap(),
            EventSubEvent::Alert(AlertKind::Raid { user: "Pau".into(), viewers: 42 })
        );

        let gift = r#"{"metadata":{"message_type":"notification","subscription_type":"channel.chat.notification"},"payload":{"event":{"chatter_user_name":"Sol","notice_type":"community_sub_gift","community_sub_gift":{"sub_tier":"1000","total":5}}}}"#;
        assert_eq!(
            parse_eventsub_message(gift, Some("1")).unwrap(),
            EventSubEvent::Alert(AlertKind::Subscription { user: "Sol".into(), tier: "Nivel 1".into(), gifted: true, count: 5 })
        );
    }

    #[test]
    fn alert_queue_expires_items_after_duration() {
        let mut s = TwitchState::default();
        s.push_alert(AlertKind::Follow { user: "Ana".into() });
        let t0 = Instant::now();
        assert!(matches!(s.current_alert(t0), Some(AlertKind::Follow { .. })));
        assert!(matches!(s.current_alert(t0 + Duration::from_secs(2)), Some(AlertKind::Follow { .. })));
        assert!(s.current_alert(t0 + ALERT_DURATION + Duration::from_millis(1)).is_none());
    }
}
