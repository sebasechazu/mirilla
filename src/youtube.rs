//! YouTube Live chat and title over the official YouTube Data API v3 using OAuth 2.0 for
//! installed desktop apps (loopback redirect + PKCE S256, scope `youtube.force-ssl`, the one
//! that lets the title of a broadcast be changed). Mirilla writes nothing else.
//!
//! No client secret is embedded in the binary: users configure their own Google OAuth Desktop
//! Client ID in Settings › Stream › Advanced (and optional Client Secret if required by their
//! Google Cloud project).

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::i18n::tr;
use crate::twitch::{ChatMessage, ChatPlatform};

pub const AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
pub const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
pub const CHANNELS_URL: &str = "https://www.googleapis.com/youtube/v3/channels?part=snippet&mine=true";
pub const BROADCASTS_URL: &str = "https://www.googleapis.com/youtube/v3/liveBroadcasts?part=snippet&broadcastStatus=active&broadcastType=all";
pub const LIVE_CHAT_URL: &str = "https://www.googleapis.com/youtube/v3/liveChatMessages";
pub const UPCOMING_URL: &str = "https://www.googleapis.com/youtube/v3/liveBroadcasts?part=snippet&broadcastStatus=upcoming&broadcastType=all";
const UPDATE_URL: &str = "https://www.googleapis.com/youtube/v3/liveBroadcasts?part=snippet";
pub const SCOPE: &str = "https://www.googleapis.com/auth/youtube.force-ssl";
/// The longest title YouTube takes, in characters.
pub const MAX_TITLE: usize = 100;

/// Default polling interval when YouTube does not send `pollingIntervalMillis` (quota-friendly).
const DEFAULT_POLL_MS: u64 = 10_000;
const MIN_POLL_MS: u64 = 5_000;
const MAX_POLL_MS: u64 = 60_000;
const MAX_SEEN_IDS: usize = 300;
const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(300);

/// Saved YouTube OAuth settings for read-only Live Chat.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct YouTubeConfig {
    /// User's Google OAuth 2.0 Desktop Client ID.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub client_id: String,
    /// Optional Google OAuth Desktop Client Secret (some Google Cloud Desktop clients require it).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub client_secret: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub channel_title: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub channel_id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub access_token: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub refresh_token: String,
    /// Connected with the permission that changes the title (accounts connected before have
    /// only the one that reads).
    pub can_set_title: bool,
}

impl YouTubeConfig {
    pub fn has_credentials(&self) -> bool {
        !self.client_id.trim().is_empty() && (!self.access_token.trim().is_empty() || !self.refresh_token.trim().is_empty())
    }

    pub fn sign_out(&mut self) {
        self.channel_title.clear();
        self.channel_id.clear();
        self.access_token.clear();
        self.refresh_token.clear();
        self.can_set_title = false;
    }
}

/// How far connecting the YouTube account has got.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum YouTubeSignIn {
    #[default]
    Idle,
    /// Browser opened; waiting for Google's loopback redirect.
    Waiting,
    Failed(String),
}

/// Messages sent from the YouTube background worker to the UI.
#[derive(Clone, Debug)]
pub enum YouTubeEvent {
    Connected,
    Reconnecting(String),
    Note(String),
    Chat(ChatMessage),
    Renewed { access_token: String, refresh_token: String },
    SignedOut,
    AuthReady { channel_title: String, channel_id: String, access_token: String, refresh_token: String },
    AuthError(String),
    /// The broadcast has this title now.
    TitleSaved(String),
    /// There is no broadcast to name yet.
    TitleWaiting,
    TitleError(String),
}

/// In-memory YouTube connection state used by the UI.
#[derive(Default)]
pub struct YouTubeState {
    pub connected: bool,
    pub sign_in: YouTubeSignIn,
}

/// Background worker running either YouTube OAuth sign-in or Live Chat polling.
pub struct YouTubeWorker {
    pub rx: Receiver<YouTubeEvent>,
    stop: Arc<AtomicBool>,
}

impl Drop for YouTubeWorker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

struct Link {
    tx: Sender<YouTubeEvent>,
    stop: Arc<AtomicBool>,
    wake: Option<eframe::egui::Context>,
}

impl Link {
    fn send(&self, event: YouTubeEvent) {
        let _ = self.tx.send(event);
        if let Some(ctx) = &self.wake {
            ctx.request_repaint();
        }
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    /// Sleeps up to `duration`, returning `true` if stopped early.
    fn sleep(&self, duration: Duration) -> bool {
        let until = Instant::now() + duration;
        while Instant::now() < until {
            if self.stopped() {
                return true;
            }
            thread::sleep(Duration::from_millis(100).min(until.saturating_duration_since(Instant::now())));
        }
        self.stopped()
    }
}

impl YouTubeWorker {
    /// Opens Google OAuth in the browser and waits for the loopback callback.
    pub fn start_sign_in(client_id: String, client_secret: String, wake: Option<eframe::egui::Context>) -> Self {
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let link = Link { tx, stop: stop.clone(), wake };
        let _ = thread::Builder::new().name("youtube-sign-in".into()).spawn(move || {
            if let Err(e) = run_sign_in(&client_id, &client_secret, &link)
                && !link.stopped()
            {
                link.send(YouTubeEvent::AuthError(e));
            }
        });
        Self { rx, stop }
    }

    /// Changes the title of the broadcast that is live, or of the only one scheduled.
    pub fn set_title(config: YouTubeConfig, title: String, wake: Option<eframe::egui::Context>) -> Self {
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let link = Link { tx, stop: stop.clone(), wake };
        let _ = thread::Builder::new().name("youtube-title".into()).spawn(move || {
            link.send(match change_title(config, &title, &link) {
                Ok(true) => YouTubeEvent::TitleSaved(title),
                Ok(false) => YouTubeEvent::TitleWaiting,
                Err(e) => YouTubeEvent::TitleError(e),
            });
        });
        Self { rx, stop }
    }

    /// Starts polling YouTube Live Chat for the active broadcast.
    pub fn start_chat(config: YouTubeConfig, wake: Option<eframe::egui::Context>) -> Self {
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let link = Link { tx, stop: stop.clone(), wake };
        let _ = thread::Builder::new().name("youtube-chat".into()).spawn(move || {
            run_chat(config, &link);
        });
        Self { rx, stop }
    }
}

fn run_sign_in(client_id: &str, client_secret: &str, link: &Link) -> Result<(), String> {
    let client_id = client_id.trim();
    if client_id.is_empty() {
        return Err(tr!(
            "Escribí tu ID de cliente de YouTube en Avanzado antes de conectar.",
            "Enter your YouTube OAuth client ID in Advanced before connecting."
        )
        .to_owned());
    }
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| format!("loopback: {e}"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let redirect_uri = format!("http://127.0.0.1:{port}/callback");
    let verifier = random_token(32);
    let challenge = pkce_challenge(&verifier);
    let state = random_token(16);

    let url = format!(
        "{AUTH_URL}?client_id={}&redirect_uri={}&response_type=code&scope={}&access_type=offline&prompt=consent&code_challenge={}&code_challenge_method=S256&state={}",
        percent_encode(client_id),
        percent_encode(&redirect_uri),
        percent_encode(SCOPE),
        percent_encode(&challenge),
        percent_encode(&state),
    );
    crate::platform::sys::open_url(&url);

    let deadline = Instant::now() + SIGN_IN_TIMEOUT;
    let code = loop {
        if link.stopped() {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(tr!("Se venció el tiempo de espera para conectar YouTube.", "Timed out waiting for YouTube sign-in.").to_owned());
        }
        match listener.accept() {
            Ok((mut stream, _)) => {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let request = String::from_utf8_lossy(&buf[..n]);
                match parse_callback(&request, &state) {
                    Ok(code) => {
                        let html = "<!doctype html><meta charset=utf-8><body style='font-family:sans-serif;background:#140d33;color:#f4ffff;padding:32px'><h2>Listo</h2><p>Podés cerrar esta pestaña y volver a Mirilla.</p></body>";
                        let resp = format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}", html.len());
                        let _ = stream.write_all(resp.as_bytes());
                        break code;
                    }
                    Err(err) => {
                        let html = "<!doctype html><meta charset=utf-8><body style='font-family:sans-serif;background:#140d33;color:#f4ffff;padding:32px'><h2>No se pudo conectar</h2><p>Podés cerrar esta pestaña y volver a Mirilla.</p></body>";
                        let resp = format!("HTTP/1.1 400 Bad Request\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}", html.len());
                        let _ = stream.write_all(resp.as_bytes());
                        return Err(err);
                    }
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(80));
            }
            Err(e) => return Err(e.to_string()),
        }
    };

    let mut form = format!(
        "client_id={}&code={}&code_verifier={}&grant_type=authorization_code&redirect_uri={}",
        percent_encode(client_id),
        percent_encode(&code),
        percent_encode(&verifier),
        percent_encode(&redirect_uri),
    );
    if !client_secret.trim().is_empty() {
        form.push_str("&client_secret=");
        form.push_str(&percent_encode(client_secret.trim()));
    }
    let body = crate::platform::sys::http_post_form(TOKEN_URL, &form).map_err(|e| format!("token: {e}"))?;
    let (access_token, refresh_token, _) = parse_token_response(&body)?;
    let (channel_id, channel_title) = fetch_channel(&access_token)?;
    link.send(YouTubeEvent::AuthReady { channel_title, channel_id, access_token, refresh_token });
    Ok(())
}

fn run_chat(mut config: YouTubeConfig, link: &Link) {
    let mut expires_at = Instant::now() + Duration::from_secs(1800);
    let mut live_chat_id: Option<String> = None;
    let mut page_token: Option<String> = None;
    let mut seen: VecDeque<String> = VecDeque::new();
    let mut backoff_secs = 5u64;

    while !link.stopped() {
        if config.access_token.trim().is_empty() || Instant::now() >= expires_at {
            match refresh_access_token(&config) {
                Ok((access, refresh, expires_in)) => {
                    config.access_token = access.clone();
                    if !refresh.is_empty() {
                        config.refresh_token = refresh.clone();
                    }
                    expires_at = Instant::now() + Duration::from_secs(expires_in.saturating_sub(120).max(60));
                    link.send(YouTubeEvent::Renewed { access_token: config.access_token.clone(), refresh_token: config.refresh_token.clone() });
                }
                Err(TokenError::Revoked) => {
                    link.send(YouTubeEvent::SignedOut);
                    return;
                }
                Err(TokenError::Transient(e)) => {
                    link.send(YouTubeEvent::Reconnecting(e));
                    if link.sleep(Duration::from_secs(backoff_secs)) {
                        return;
                    }
                    backoff_secs = (backoff_secs * 2).min(60);
                    continue;
                }
            }
        }

        let Some(chat_id) = live_chat_id.as_deref() else {
            let bearer = format!("Bearer {}", config.access_token);
            match crate::platform::sys::http_request_json(BROADCASTS_URL, "GET", &[("Authorization", &bearer)], None) {
                Ok((200, body)) => match parse_active_live_chat_id(&body) {
                    Some(id) => {
                        live_chat_id = Some(id);
                        page_token = None;
                        backoff_secs = 5;
                        link.send(YouTubeEvent::Connected);
                    }
                    None => {
                        link.send(YouTubeEvent::Note(tr!("YouTube: esperando transmisión activa…", "YouTube: waiting for active broadcast…").to_owned()));
                        if link.sleep(Duration::from_secs(15)) {
                            return;
                        }
                    }
                },
                Ok((401, _)) => {
                    expires_at = Instant::now();
                }
                Ok((code, _)) => {
                    link.send(YouTubeEvent::Reconnecting(format!("YouTube HTTP {code}")));
                    if link.sleep(Duration::from_secs(backoff_secs)) {
                        return;
                    }
                    backoff_secs = (backoff_secs * 2).min(60);
                }
                Err(e) => {
                    link.send(YouTubeEvent::Reconnecting(e));
                    if link.sleep(Duration::from_secs(backoff_secs)) {
                        return;
                    }
                    backoff_secs = (backoff_secs * 2).min(60);
                }
            }
            continue;
        };

        let mut url = format!("{LIVE_CHAT_URL}?liveChatId={}&part=snippet,authorDetails", percent_encode(chat_id));
        if let Some(tok) = &page_token {
            url.push_str("&pageToken=");
            url.push_str(&percent_encode(tok));
        }
        let bearer = format!("Bearer {}", config.access_token);
        match crate::platform::sys::http_request_json(&url, "GET", &[("Authorization", &bearer)], None) {
            Ok((200, body)) => {
                backoff_secs = 5;
                let first_page = page_token.is_none();
                let page = parse_live_chat_page(&body);
                if let Some(next) = page.next_page_token {
                    page_token = Some(next);
                }
                for (id, msg) in page.messages {
                    if seen.iter().any(|s| s == &id) {
                        continue;
                    }
                    if seen.len() >= MAX_SEEN_IDS {
                        seen.pop_front();
                    }
                    seen.push_back(id);
                    // On the first poll, skip old backlog messages so we only chime/toast new ones.
                    if !first_page {
                        link.send(YouTubeEvent::Chat(msg));
                    }
                }
                let wait_ms = page.poll_ms.unwrap_or(DEFAULT_POLL_MS).clamp(MIN_POLL_MS, MAX_POLL_MS);
                if link.sleep(Duration::from_millis(wait_ms)) {
                    return;
                }
            }
            Ok((401, _)) => {
                expires_at = Instant::now();
            }
            Ok((403 | 404, _)) => {
                live_chat_id = None;
                page_token = None;
                link.send(YouTubeEvent::Reconnecting(tr!("YouTube: chat cerrado o sin cuota", "YouTube: chat closed or quota reached").to_owned()));
                if link.sleep(Duration::from_secs(backoff_secs)) {
                    return;
                }
                backoff_secs = (backoff_secs * 2).min(60);
            }
            Ok((code, _)) => {
                link.send(YouTubeEvent::Reconnecting(format!("YouTube HTTP {code}")));
                if link.sleep(Duration::from_secs(backoff_secs)) {
                    return;
                }
                backoff_secs = (backoff_secs * 2).min(60);
            }
            Err(e) => {
                link.send(YouTubeEvent::Reconnecting(e));
                if link.sleep(Duration::from_secs(backoff_secs)) {
                    return;
                }
                backoff_secs = (backoff_secs * 2).min(60);
            }
        }
    }
}

/// Whether there was a broadcast to name. A 401 renews the access token once.
fn change_title(mut config: YouTubeConfig, title: &str, link: &Link) -> Result<bool, String> {
    let call = |config: &mut YouTubeConfig, url: &str, method: &str, body: Option<&str>| -> Result<String, String> {
        let mut renewed = false;
        loop {
            let bearer = format!("Bearer {}", config.access_token);
            let (code, text) = crate::platform::sys::http_request_json(url, method, &[("Authorization", &bearer)], body)?;
            match code {
                200 => return Ok(text),
                401 if !renewed => {
                    let (access, refresh, _) = refresh_access_token(config).map_err(|e| match e {
                        TokenError::Revoked => tr!("conectá tu cuenta de nuevo", "connect your account again").to_owned(),
                        TokenError::Transient(e) => e,
                    })?;
                    config.access_token = access;
                    if !refresh.is_empty() {
                        config.refresh_token = refresh;
                    }
                    link.send(YouTubeEvent::Renewed { access_token: config.access_token.clone(), refresh_token: config.refresh_token.clone() });
                    renewed = true;
                }
                _ => return Err(api_error(code, &text)),
            }
        }
    };
    let mut target = parse_broadcasts(&call(&mut config, BROADCASTS_URL, "GET", None)?).into_iter().next();
    if target.is_none() {
        // Con más de una programada no se sabe cuál: se espera a que alguna esté en vivo.
        let upcoming = parse_broadcasts(&call(&mut config, UPCOMING_URL, "GET", None)?);
        target = <[Broadcast; 1]>::try_from(upcoming).ok().map(|[only]| only);
    }
    let Some(broadcast) = target else { return Ok(false) };
    call(&mut config, UPDATE_URL, "PUT", Some(&title_update(&broadcast, title)))?;
    Ok(true)
}

struct Broadcast {
    id: String,
    scheduled_start: String,
}

fn parse_broadcasts(body: &str) -> Vec<Broadcast> {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(body) else { return Vec::new() };
    let items = val.get("items").and_then(|v| v.as_array()).into_iter().flatten();
    items
        .filter_map(|item| {
            Some(Broadcast {
                id: item.get("id")?.as_str()?.to_owned(),
                scheduled_start: item.get("snippet")?.get("scheduledStartTime")?.as_str()?.to_owned(),
            })
        })
        .collect()
}

/// What `liveBroadcasts.update` is sent: the start time is required, and what is left out
/// (description, end time) stays as it was.
fn title_update(broadcast: &Broadcast, title: &str) -> String {
    serde_json::json!({ "id": broadcast.id, "snippet": { "title": title, "scheduledStartTime": broadcast.scheduled_start } }).to_string()
}

fn api_error(code: u16, body: &str) -> String {
    let said = serde_json::from_str::<serde_json::Value>(body).ok().and_then(|v| v.get("error")?.get("message")?.as_str().map(str::to_owned));
    said.map_or_else(|| format!("HTTP {code}"), |said| format!("HTTP {code}: {said}"))
}

enum TokenError {
    Revoked,
    Transient(String),
}

fn refresh_access_token(config: &YouTubeConfig) -> Result<(String, String, u64), TokenError> {
    if config.refresh_token.trim().is_empty() || config.client_id.trim().is_empty() {
        return Err(TokenError::Revoked);
    }
    let mut form = format!(
        "client_id={}&refresh_token={}&grant_type=refresh_token",
        percent_encode(config.client_id.trim()),
        percent_encode(config.refresh_token.trim()),
    );
    if !config.client_secret.trim().is_empty() {
        form.push_str("&client_secret=");
        form.push_str(&percent_encode(config.client_secret.trim()));
    }
    let body = crate::platform::sys::http_post_form(TOKEN_URL, &form).map_err(TokenError::Transient)?;
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&body)
        && val.get("error").and_then(|v| v.as_str()) == Some("invalid_grant")
    {
        return Err(TokenError::Revoked);
    }
    parse_token_response(&body).map_err(TokenError::Transient)
}

fn fetch_channel(access_token: &str) -> Result<(String, String), String> {
    let bearer = format!("Bearer {access_token}");
    let (code, body) = crate::platform::sys::http_request_json(CHANNELS_URL, "GET", &[("Authorization", &bearer)], None)?;
    if code != 200 {
        return Err(format!("YouTube channels HTTP {code}"));
    }
    let val: serde_json::Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    let first = val.get("items").and_then(|i| i.as_array()).and_then(|a| a.first());
    let id = first.and_then(|c| c.get("id")).and_then(|v| v.as_str()).unwrap_or("").to_owned();
    let title = first.and_then(|c| c.get("snippet")).and_then(|s| s.get("title")).and_then(|v| v.as_str()).unwrap_or("").to_owned();
    if id.is_empty() && title.is_empty() {
        return Err(tr!("No se encontró un canal de YouTube en esta cuenta.", "No YouTube channel found on this account.").to_owned());
    }
    Ok((id, title))
}

fn parse_token_response(body: &str) -> Result<(String, String, u64), String> {
    let val: serde_json::Value = serde_json::from_str(body).map_err(|e| e.to_string())?;
    if let Some(err) = val.get("error").and_then(|v| v.as_str()) {
        let desc = val.get("error_description").and_then(|v| v.as_str()).unwrap_or(err);
        return Err(desc.to_owned());
    }
    let access = val.get("access_token").and_then(|v| v.as_str()).unwrap_or("").to_owned();
    if access.is_empty() {
        return Err("missing access_token".into());
    }
    let refresh = val.get("refresh_token").and_then(|v| v.as_str()).unwrap_or("").to_owned();
    let expires_in = val.get("expires_in").and_then(|v| v.as_u64()).unwrap_or(3600);
    Ok((access, refresh, expires_in))
}

fn parse_active_live_chat_id(body: &str) -> Option<String> {
    let val: serde_json::Value = serde_json::from_str(body).ok()?;
    val.get("items")?
        .as_array()?
        .iter()
        .find_map(|item| item.get("snippet")?.get("liveChatId")?.as_str().filter(|s| !s.is_empty()).map(str::to_owned))
}

struct ChatPage {
    next_page_token: Option<String>,
    poll_ms: Option<u64>,
    messages: Vec<(String, ChatMessage)>,
}

fn parse_live_chat_page(body: &str) -> ChatPage {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(body) else {
        return ChatPage { next_page_token: None, poll_ms: None, messages: Vec::new() };
    };
    let next_page_token = val.get("nextPageToken").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(str::to_owned);
    let poll_ms = val.get("pollingIntervalMillis").and_then(|v| v.as_u64());
    let mut messages = Vec::new();
    if let Some(items) = val.get("items").and_then(|v| v.as_array()) {
        for item in items {
            let id = item.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let snippet = item.get("snippet");
            let author = item.get("authorDetails").and_then(|a| a.get("displayName")).and_then(|v| v.as_str()).unwrap_or("");
            let text = snippet.and_then(|s| s.get("displayMessage")).and_then(|v| v.as_str()).unwrap_or("");
            if !id.is_empty() && !author.is_empty() && !text.is_empty() {
                messages.push((
                    id.to_owned(),
                    ChatMessage { user: author.to_owned(), text: text.to_owned(), color: None, bits: 0, platform: ChatPlatform::YouTube },
                ));
            }
        }
    }
    ChatPage { next_page_token, poll_ms, messages }
}

fn parse_callback(request: &str, expected_state: &str) -> Result<String, String> {
    let first_line = request.lines().next().unwrap_or("");
    let path = first_line.split_whitespace().nth(1).unwrap_or("");
    let query = path.split_once('?').map(|(_, q)| q).unwrap_or("");
    let mut code = None;
    let mut state = None;
    let mut error = None;
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            match k {
                "code" => code = Some(percent_decode(v)),
                "state" => state = Some(percent_decode(v)),
                "error" => error = Some(percent_decode(v)),
                _ => {}
            }
        }
    }
    if let Some(err) = error {
        return Err(tr!("Google rechazó el acceso ({}).", "Google denied access ({}).", err));
    }
    if state.as_deref() != Some(expected_state) {
        return Err(tr!("Respuesta de inicio de sesión inválida.", "Invalid sign-in response.").to_owned());
    }
    code.filter(|c| !c.is_empty()).ok_or_else(|| tr!("No se recibió el código de autorización.", "Authorization code missing.").to_owned())
}

// ------------------------------------------------------------------ PKCE S256 & URL helpers

fn random_token(bytes: usize) -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let mut out = Vec::with_capacity(bytes);
    while out.len() < bytes {
        let mut h = RandomState::new().build_hasher();
        h.write_u64(out.len() as u64);
        out.extend_from_slice(&h.finish().to_le_bytes());
    }
    out.truncate(bytes);
    base64url(&out)
}

fn pkce_challenge(verifier: &str) -> String {
    base64url(&sha256(verifier.as_bytes()))
}

fn base64url(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(chunk.get(1).copied().unwrap_or(0));
        let b2 = u32::from(chunk.get(2).copied().unwrap_or(0));
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 63) as usize] as char);
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 63) as usize] as char);
        }
    }
    out
}

/// Pure-Rust FIPS 180-4 SHA-256 for PKCE S256 (avoids pulling a crypto crate).
fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, b) in chunk.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*b);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, delta) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(delta);
        }
    }
    let mut out = [0u8; 32];
    for (i, word) in h.into_iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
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

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len()
            && let Ok(v) = u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or(""), 16)
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_title_goes_with_the_start_time_youtube_asks_for() {
        let body = r#"{"items": [{"id": "abc", "snippet": {"title": "viejo", "scheduledStartTime": "2026-12-30T20:00:00Z"}}, {"id": "sin fecha", "snippet": {}}]}"#;
        let found = parse_broadcasts(body);
        assert_eq!(found.len(), 1);
        let sent: serde_json::Value = serde_json::from_str(&title_update(&found[0], "nuevo")).unwrap();
        assert_eq!(sent, serde_json::json!({ "id": "abc", "snippet": { "title": "nuevo", "scheduledStartTime": "2026-12-30T20:00:00Z" } }));
        assert_eq!(api_error(403, r#"{"error": {"message": "quota"}}"#), "HTTP 403: quota");
    }

    #[test]
    fn sha256_and_pkce_match_rfc_7636_vector() {
        // RFC 7636 Appendix B test vector.
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(pkce_challenge(verifier), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
    }

    #[test]
    fn callback_parser_validates_state_and_extracts_code() {
        let req = "GET /callback?state=abc123&code=4%2F0Atest HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n";
        assert_eq!(parse_callback(req, "abc123").unwrap(), "4/0Atest");
        assert!(parse_callback(req, "wrong").is_err());
        let denied = "GET /callback?error=access_denied&state=abc123 HTTP/1.1\r\n\r\n";
        assert!(parse_callback(denied, "abc123").is_err());
    }

    #[test]
    fn parses_active_live_chat_id_and_messages() {
        let broadcasts = r#"{"items":[{"snippet":{"liveChatId":"Cg0KC3h5eg"}}]}"#;
        assert_eq!(parse_active_live_chat_id(broadcasts).as_deref(), Some("Cg0KC3h5eg"));
        let page_json = r#"{
            "nextPageToken": "NEXT123",
            "pollingIntervalMillis": 8000,
            "items": [
                {"id": "m1", "authorDetails": {"displayName": "Vale"}, "snippet": {"displayMessage": "¿Qué juego es?"}},
                {"id": "m2", "authorDetails": {"displayName": ""}, "snippet": {"displayMessage": "ignored"}}
            ]
        }"#;
        let page = parse_live_chat_page(page_json);
        assert_eq!(page.next_page_token.as_deref(), Some("NEXT123"));
        assert_eq!(page.poll_ms, Some(8000));
        assert_eq!(page.messages.len(), 1);
        assert_eq!(page.messages[0].1.user, "Vale");
        assert_eq!(page.messages[0].1.text, "¿Qué juego es?");
        assert_eq!(page.messages[0].1.platform, ChatPlatform::YouTube);
    }
}
