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
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::i18n::tr;

pub const EVENTSUB_WS_URL: &str = "wss://eventsub.wss.twitch.tv/ws";
pub const DEVICE_CODE_URL: &str = "https://id.twitch.tv/oauth2/device";
pub const TOKEN_URL: &str = "https://id.twitch.tv/oauth2/token";
pub const SUBSCRIPTIONS_URL: &str = "https://api.twitch.tv/helix/eventsub/subscriptions";
pub const VALIDATE_URL: &str = "https://id.twitch.tv/oauth2/validate";
/// Where the code is typed, if Twitch's answer brings no page of its own.
pub const ACTIVATE_URL: &str = "https://www.twitch.tv/activate";
/// Mirilla's application at Twitch, registered as public: it has no secret, and this id is not one.
/// Whoever publishes a version of their own registers another at <https://dev.twitch.tv/console/apps>.
pub const CLIENT_ID: &str = "rmm20jp1wz7djsmkproxa35x9ki8jt";
pub const SCOPES: &str = "user:read:chat moderator:read:followers channel:manage:broadcast";

/// Max chat messages kept in memory for display.
pub const MAX_CHAT_MESSAGES: usize = 150;
/// How long an alert stays visible on screen.
pub const ALERT_DURATION: Duration = Duration::from_secs(6);

/// Which platform a chat message came from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChatPlatform {
    #[default]
    Twitch,
    YouTube,
}

/// A single chat line shown in the floating bar's Chat panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatMessage {
    pub user: String,
    pub text: String,
    /// Optional hex color like `"#FF4500"` from Twitch.
    pub color: Option<String>,
    pub bits: u32,
    pub platform: ChatPlatform,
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
    /// Twitch took a subscription away, and why.
    Revoked { kind: String, status: String },
    ChatMessage(ChatMessage),
    Alert(AlertKind),
    Ignored,
}

/// Messages sent from the Twitch background worker to the UI.
#[derive(Clone, Debug)]
pub enum TwitchEvent {
    Connected,
    /// The connection was lost, and why. It is being tried again.
    Reconnecting(String),
    /// Something for the diagnostics only.
    Note(String),
    Chat(ChatMessage),
    Alert(AlertKind),
    /// The session goes on with new tokens. The old ones no longer work.
    Renewed { access_token: String, refresh_token: String },
    /// Twitch no longer accepts the session; the worker has ended.
    SignedOut,
    /// The user accepted the code; the worker has ended.
    AuthReady { login: String, user_id: String, access_token: String, refresh_token: String },
    AuthCode { user_code: String, page: String },
    /// Signing in failed, with a text to show; the worker has ended.
    AuthError(String),
    /// The title and the category the channel has now. The worker has ended.
    Channel(ChannelInfo),
    /// The categories a search found. The worker has ended.
    Found(Vec<Category>),
    /// Reading the channel or a category request failed, with a text to show; the worker has ended.
    CategoryError(String),
    /// The channel has this title now, put from here. The worker has ended.
    TitleSaved(String),
    /// The title was not saved: somebody else changed it meanwhile, to this one. The worker has ended.
    TitleChanged(String),
    /// The title was not saved, with a text to show; the worker has ended.
    TitleError(String),
}

/// How far connecting the account has got.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum SignIn {
    #[default]
    Idle,
    /// Waiting for Twitch's code.
    Asking,
    /// Waiting for the user to accept `code` at `page`.
    Waiting { code: String, page: String },
    Failed(String),
}

/// Small in-memory chat + alert store used by the UI.
#[derive(Default)]
pub struct TwitchState {
    pub messages: VecDeque<ChatMessage>,
    pub alerts: VecDeque<Alert>,
    pub connected: bool,
    pub sign_in: SignIn,
    /// The channel's category, once asked for.
    pub category: Option<Category>,
    /// While the category is being read for the first time, or changed.
    pub category_busy: bool,
    /// What the last search found.
    pub found: Vec<Category>,
    pub category_error: Option<String>,
    /// The title Twitch said the channel has, once asked for.
    pub title: Option<String>,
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

/// Reads a Twitch EventSub WebSocket message.
/// Filters out shared-chat messages/alerts coming from another broadcaster when `broadcaster_id` is given.
fn read_event(val: &serde_json::Value, broadcaster_id: Option<&str>) -> Result<EventSubEvent, String> {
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
        "revocation" => {
            let text = |path: &str| val.pointer(path).and_then(|v| v.as_str()).unwrap_or("").to_owned();
            Ok(EventSubEvent::Revoked { kind: text("/payload/subscription/type"), status: text("/payload/subscription/status") })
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
                    Ok(EventSubEvent::ChatMessage(ChatMessage { user, text, color, bits, platform: ChatPlatform::Twitch }))
                }
                "channel.follow" => {
                    let user = event.get("user_name").and_then(|v| v.as_str()).unwrap_or("?").to_owned();
                    Ok(EventSubEvent::Alert(AlertKind::Follow { user }))
                }
                "channel.chat.notification" => {
                    // Without a name when it is a gift from someone who chose not to say.
                    let user = event.get("chatter_user_name").and_then(|v| v.as_str()).unwrap_or(tr!("Alguien", "Someone")).to_owned();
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
                            let user = event.pointer("/raid/user_name").and_then(|v| v.as_str()).map_or(user, str::to_owned);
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

/// A category with what Twitch sends: an id of digits and a name of up to 100 characters. `None`
/// when it is not one, or when the channel has none (both fields empty).
fn category_of(id: &str, name: &str) -> Option<Category> {
    (!id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())).then(|| Category { id: id.to_owned(), name: name.chars().take(100).collect() })
}

/// One category of a search answer.
fn read_category(val: &serde_json::Value) -> Option<Category> {
    category_of(val.get("id")?.as_str()?, val.get("name")?.as_str()?)
}

/// The categories of a search answer, at most 20.
fn read_categories(body: &str) -> Vec<Category> {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(body) else { return Vec::new() };
    val.get("data").and_then(|d| d.as_array()).map(|data| data.iter().filter_map(read_category).take(20).collect()).unwrap_or_default()
}

/// The title and the category of a channel answer. `None` when it is not one.
fn read_channel(body: &str) -> Option<ChannelInfo> {
    let val: serde_json::Value = serde_json::from_str(body).ok()?;
    let channel = val.get("data")?.as_array()?.first()?;
    let text = |name: &str| channel.get(name).and_then(|v| v.as_str()).unwrap_or("");
    Some(ChannelInfo { title: text("title").to_owned(), category: category_of(text("game_id"), text("game_name")).unwrap_or_default() })
}

/// `typed` as it can be sent: in one line and with nothing around it.
pub fn clean_title(typed: &str) -> String {
    typed.split(|c: char| c.is_control()).map(str::trim).filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ")
}

/// Why Twitch did not do it, for the user. The message in `body` is in English.
fn refusal(code: u16, body: &str) -> String {
    let message = serde_json::from_str::<serde_json::Value>(body).ok();
    let message = message.as_ref().and_then(|v| v.get("message")?.as_str()).unwrap_or("");
    match code {
        400 if message.contains("character limit") => too_long_text().to_owned(),
        400 if !message.is_empty() => tr!("Twitch no lo aceptó. ({})", "Twitch did not accept it. ({})", message),
        429 => tr!("Twitch pide esperar un poco. Probá en un minuto.", "Twitch asks to wait a little. Try again in a minute.").to_owned(),
        500..=599 => tr!("Twitch tiene problemas ahora. Probá en un rato.", "Twitch is having trouble now. Try again in a while.").to_owned(),
        _ => format!("HTTP {code}"),
    }
}

pub fn too_long_text() -> &'static str {
    tr!("El título es muy largo: Twitch acepta hasta 140 letras.", "The title is too long: Twitch takes up to 140 characters.")
}

/// Whether a 401 is for a permission the account never gave: renewing the session does not add it.
fn lacks_permission(body: &str) -> bool {
    body.to_ascii_lowercase().contains("scope")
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

/// A category (a game, or something else to stream) at Twitch.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Category {
    pub id: String,
    pub name: String,
}

/// The longest title Twitch takes.
pub const MAX_TITLE: usize = 140;

/// What Twitch says of the channel. The category has no name when there is none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChannelInfo {
    pub title: String,
    pub category: Category,
}

/// What a request about the channel asks of Twitch.
#[derive(Clone, Debug)]
pub enum ChannelAsk {
    /// Which title and category the channel has now.
    Current,
    /// The categories whose name has this text in it.
    Search(String),
    /// To put the channel in this category.
    SetCategory(Category),
    /// To put this title, but only if the channel still has the one in `seen`: a title changed from
    /// Twitch's own page is not lost without asking. With no `seen`, whatever it has.
    SetTitle { to: String, seen: Option<String> },
}

impl ChannelAsk {
    /// What a change sends. Only what changes: Twitch leaves the rest as it is.
    fn change(&self) -> Option<serde_json::Value> {
        match self {
            Self::Current | Self::Search(_) => None,
            Self::SetCategory(category) => Some(serde_json::json!({ "game_id": category.id })),
            Self::SetTitle { to, .. } => Some(serde_json::json!({ "title": to })),
        }
    }
}

/// What to do about putting the title `to`, when `seen` was there and the channel has `now`.
#[derive(Debug, PartialEq, Eq)]
enum TitleCheck {
    Send,
    /// There already: a request whose answer was lost.
    Done,
    Changed,
}

fn check_title(to: &str, seen: &str, now: &str) -> TitleCheck {
    match now {
        now if now == to => TitleCheck::Done,
        now if now == seen => TitleCheck::Send,
        _ => TitleCheck::Changed,
    }
}

/// Handle to a background thread that talks to Twitch. Dropping it asks the thread to end.
pub struct TwitchWorker {
    stop: Arc<AtomicBool>,
    pub rx: Receiver<TwitchEvent>,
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
    /// A Twitch application of one's own, to use instead of Mirilla's. Empty for nearly everybody.
    pub client_id: String,
    pub login: String,
    pub user_id: String,
    pub access_token: String,
    pub refresh_token: String,
    /// Whether the token allows changing the channel's title and category. An account connected
    /// before Mirilla asked for it has to connect again to change them.
    pub can_set_category: bool,
}

impl TwitchConfig {
    pub fn has_credentials(&self) -> bool {
        !self.access_token.trim().is_empty() && !self.user_id.trim().is_empty()
    }

    /// Whether `client_id` holds what looks like one. Anything else typed there (a user name, a
    /// stream key) counts as nothing.
    pub fn has_own_app(&self) -> bool {
        let own = self.client_id.trim();
        (20..=64).contains(&own.len()) && own.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
    }

    /// The application the user signs in to. Tokens only work with the one they were given to.
    pub fn app_id(&self) -> &str {
        if self.has_own_app() { self.client_id.trim() } else { CLIENT_ID }
    }

    pub fn sign_out(&mut self) {
        for field in [&mut self.login, &mut self.user_id, &mut self.access_token, &mut self.refresh_token] {
            field.clear();
        }
        self.can_set_category = false;
    }
}

impl TwitchWorker {
    fn start(ctx: eframe::egui::Context, run: impl FnOnce(Link) + Send + 'static) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let link = Link { stop: stop.clone(), tx, ctx };
        thread::spawn(move || run(link));
        Self { stop, rx }
    }

    /// One with no thread, that says what the other end is given.
    #[cfg(test)]
    pub fn pretend() -> (Self, Sender<TwitchEvent>) {
        let (tx, rx) = mpsc::channel();
        (Self { stop: Arc::new(AtomicBool::new(false)), rx }, tx)
    }

    /// Reads the chat and the alerts of the account in `cfg` until dropped.
    pub fn start_eventsub(cfg: TwitchConfig, ctx: eframe::egui::Context) -> Self {
        Self::start(ctx, move |link| {
            Reader { cfg, link, seen: VecDeque::new(), checked: None, renew_at: None, renew_failures: 0, failures: 0 }.run();
        })
    }

    /// One request about the channel's title or category, on a thread that ends with the answer. With
    /// a 401 and `may_renew` the token is renewed once and the request is made again; without it the
    /// chat is the one that renews (the refresh token works once), and the answer says to try again.
    pub fn start_channel(cfg: TwitchConfig, may_renew: bool, ask: ChannelAsk, ctx: eframe::egui::Context) -> Self {
        Self::start(ctx, move |link| {
            let mut reader = Reader { cfg, link, seen: VecDeque::new(), checked: None, renew_at: None, renew_failures: 0, failures: 0 };
            let event = reader.channel(&ask, may_renew).unwrap_or_else(|trouble| {
                let why = match trouble {
                    // Only this request failed: the session goes on.
                    Trouble::SignedOut => reconnect_text().to_owned(),
                    Trouble::Passing(why) => why,
                };
                if matches!(ask, ChannelAsk::SetTitle { .. }) { TwitchEvent::TitleError(why) } else { TwitchEvent::CategoryError(why) }
            });
            reader.link.say(event);
        })
    }

    /// Starts the OAuth 2.0 Device Code flow (opens the browser verification page automatically).
    pub fn start_device_auth(cfg: &TwitchConfig, ctx: eframe::egui::Context) -> Self {
        let (app_id, own) = (cfg.app_id().to_owned(), cfg.has_own_app());
        Self::start(ctx, move |link| {
            if let Err(text) = sign_in(&app_id, own, &link) {
                link.say(TwitchEvent::AuthError(text));
            }
        })
    }
}

/// A worker thread's side of `TwitchWorker`.
struct Link {
    stop: Arc<AtomicBool>,
    tx: Sender<TwitchEvent>,
    ctx: eframe::egui::Context,
}

impl Link {
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    fn say(&self, event: TwitchEvent) {
        let _ = self.tx.send(event);
        self.ctx.request_repaint();
    }

    /// Waits, less if asked to stop.
    fn wait(&self, time: Duration) {
        let until = Instant::now() + time;
        while !self.stopped() {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return;
            }
            thread::sleep(left.min(Duration::from_millis(200)));
        }
    }
}

// ------------------------------------------------------------------ signing in

/// What Twitch answers when asked for a code.
#[derive(Debug, PartialEq, Eq)]
struct DeviceCode {
    device_code: String,
    user_code: String,
    page: String,
    interval: Duration,
    lasts: Duration,
}

fn read_device_code(body: &str) -> Result<DeviceCode, String> {
    let val: serde_json::Value = serde_json::from_str(body).map_err(|e| e.to_string())?;
    let text = |name: &str| val.get(name).and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(str::to_owned);
    let secs = |name: &str, or: u64| Duration::from_secs(val.get(name).and_then(|v| v.as_u64()).unwrap_or(or));
    let (Some(device_code), Some(user_code)) = (text("device_code"), text("user_code")) else {
        return Err(text("message").unwrap_or_else(|| "no device_code".to_owned()));
    };
    // It is opened in the browser, so only a page of Twitch will do.
    let page = text("verification_uri").filter(|uri| uri.starts_with("https://www.twitch.tv/")).unwrap_or_else(|| ACTIVATE_URL.to_owned());
    Ok(DeviceCode { device_code, user_code, page, interval: secs("interval", 5).max(Duration::from_secs(3)), lasts: secs("expires_in", 1800) })
}

/// What Twitch answers when asked for tokens, with a code or with a refresh token.
#[derive(Debug, PartialEq, Eq)]
enum TokenReply {
    Given { access: String, refresh: String, expires_in: Option<u64> },
    /// Not accepted in the browser yet, or Twitch is having trouble: ask again.
    NotYet,
    Refused(String),
}

fn read_tokens(body: &str) -> TokenReply {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(body) else { return TokenReply::NotYet };
    let text = |name: &str| val.get(name).and_then(|v| v.as_str()).unwrap_or("").to_owned();
    let access = text("access_token");
    if !access.is_empty() {
        let expires_in = val.get("expires_in").and_then(|v| v.as_u64());
        return TokenReply::Given { access, refresh: text("refresh_token"), expires_in };
    }
    let message = text("message");
    match val.get("status").and_then(|v| v.as_u64()) {
        Some(400 | 401 | 403) if !matches!(message.as_str(), "authorization_pending" | "slow_down") => TokenReply::Refused(message),
        _ => TokenReply::NotYet,
    }
}

/// Computes when to proactively renew a token given Twitch's `expires_in` seconds.
fn renew_deadline(expires_in: Option<u64>) -> Instant {
    let secs = expires_in.unwrap_or(4 * 3600);
    let margin = if secs > 3600 { 1800 } else { secs / 2 };
    Instant::now() + Duration::from_secs(secs.saturating_sub(margin).max(60))
}

/// Whose `access` token it is: login, user id and for how many seconds more. `None` when Twitch no
/// longer accepts it.
fn whose(access: &str) -> Result<Option<(String, String, Option<u64>)>, String> {
    let bearer = format!("OAuth {access}");
    let (code, body) = crate::platform::sys::http_request_json(VALIDATE_URL, "GET", &[("Authorization", &bearer)], None)?;
    match code {
        200 => {
            let val: serde_json::Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
            let text = |name: &str| val.get(name).and_then(|v| v.as_str()).unwrap_or("").to_owned();
            let user_id = text("user_id");
            if user_id.is_empty() { Err("no user_id".to_owned()) } else { Ok(Some((text("login"), user_id, val.get("expires_in").and_then(|v| v.as_u64())))) }
        }
        401 => Ok(None),
        _ => Err(format!("HTTP {code}")),
    }
}

fn reconnect_text() -> &'static str {
    tr!("Conectá la cuenta de Twitch de nuevo, en Ajustes › Transmisión.", "Connect your Twitch account again, in Settings › Stream.")
}

fn unreachable_text(error: &str) -> String {
    tr!("No se pudo llegar a Twitch. Revisá tu conexión. ({})", "Could not reach Twitch. Check your connection. ({})", error)
}

/// Asks for a code, shows it, and waits until the user accepts it in the browser.
fn sign_in(app_id: &str, own_app: bool, link: &Link) -> Result<(), String> {
    let (app, scopes) = (percent_encode(app_id), percent_encode(SCOPES));
    let body = crate::platform::sys::http_post_form(DEVICE_CODE_URL, &format!("client_id={app}&scopes={scopes}")).map_err(|e| unreachable_text(&e))?;
    let code = read_device_code(&body).map_err(|e| {
        if e != "invalid client" {
            tr!("Twitch no dio el código. ({})", "Twitch gave no code. ({})", e)
        } else if own_app {
            tr!("Twitch no reconoce el ID propio de Avanzado. Borralo para usar el de Mirilla.", "Twitch does not know your own ID in Advanced. Clear it to use Mirilla's.").to_owned()
        } else {
            tr!("Twitch no reconoce esta versión de Mirilla. Fijate si hay una más nueva.", "Twitch does not know this version of Mirilla. See if there is a newer one.").to_owned()
        }
    })?;
    // Cancelled meanwhile: the browser must not open.
    if link.stopped() {
        return Ok(());
    }
    link.say(TwitchEvent::AuthCode { user_code: code.user_code, page: code.page.clone() });
    crate::platform::sys::open_url(&code.page);

    let expired = || tr!("Se venció el código. Pedí otro.", "The code expired. Ask for another one.").to_owned();
    let form = format!(
        "client_id={app}&scopes={scopes}&device_code={}&grant_type=urn:ietf:params:oauth:grant-type:device_code",
        percent_encode(&code.device_code)
    );
    let until = Instant::now() + code.lasts;
    loop {
        link.wait(code.interval);
        if link.stopped() {
            return Ok(());
        }
        if Instant::now() >= until {
            return Err(expired());
        }
        // Without a connection for a moment, the code is still good.
        let Ok(body) = crate::platform::sys::http_post_form(TOKEN_URL, &form) else { continue };
        let (access_token, refresh_token) = match read_tokens(&body) {
            TokenReply::Given { access, refresh, .. } => (access, refresh),
            TokenReply::NotYet => continue,
            TokenReply::Refused(e) if e == "invalid device code" => return Err(expired()),
            TokenReply::Refused(e) => return Err(tr!("Twitch no dejó entrar. ({})", "Twitch refused the sign-in. ({})", e)),
        };
        // The code works only once, so losing the connection here must not waste it.
        let mut who = whose(&access_token);
        for _ in 0..5 {
            if who.is_ok() || link.stopped() {
                break;
            }
            link.wait(Duration::from_secs(2));
            if link.stopped() {
                return Ok(());
            }
            who = whose(&access_token);
        }
        let (login, user_id, _) = who
            .map_err(|e| unreachable_text(&e))?
            .ok_or_else(|| tr!("Twitch no dejó entrar. Probá de nuevo.", "Twitch refused the sign-in. Try again.").to_owned())?;
        link.say(TwitchEvent::AuthReady { login, user_id, access_token, refresh_token });
        return Ok(());
    }
}

// ------------------------------------------------------------------ reading chat and alerts

type Socket = tungstenite::WebSocket<schannel::tls_stream::TlsStream<std::net::TcpStream>>;

/// How long a socket is read before looking at anything else.
const READ_TIMEOUT: Duration = Duration::from_secs(5);
/// Twitch requires apps to check their token this often.
const CHECK_EVERY: Duration = Duration::from_secs(3600);
/// How many message ids are remembered, to skip one that Twitch sends twice.
const REMEMBERED: usize = 200;

enum Trouble {
    /// Twitch no longer accepts this session: the user has to connect again.
    SignedOut,
    /// Worth trying again later.
    Passing(String),
}

/// Why a socket is no longer read.
enum End {
    Stopped,
    SignedOut,
    /// Twitch asked to go on in another one, open already.
    Moved(Box<Socket>, Duration),
    Dropped(String),
}

/// How long to wait before the next try, after `failures` in a row.
fn pause_after(failures: u32) -> Duration {
    const SECS: [u64; 6] = [1, 2, 5, 10, 30, 60];
    Duration::from_secs(SECS[(failures.max(1) as usize - 1).min(SECS.len() - 1)])
}

/// Nothing at all for this long means the connection is lost.
fn silence_allowed(keepalive_secs: u64) -> Duration {
    Duration::from_secs(keepalive_secs + 15)
}

/// What is asked of Twitch, the chat first.
fn subscriptions(user_id: &str, session_id: &str) -> [serde_json::Value; 3] {
    let one = |kind: &str, version: &str, reader: &str| {
        serde_json::json!({
            "type": kind,
            "version": version,
            "condition": { "broadcaster_user_id": user_id, reader: user_id },
            "transport": { "method": "websocket", "session_id": session_id }
        })
    };
    [
        one("channel.chat.message", "1", "user_id"),
        one("channel.chat.notification", "1", "user_id"),
        one("channel.follow", "2", "moderator_user_id"),
    ]
}

fn connect_wss(url: &str, link: &Link) -> Result<Socket, String> {
    use std::net::ToSocketAddrs;
    let rest = url.strip_prefix("wss://").ok_or_else(|| "URL must start with wss://".to_owned())?;
    let host_port = rest.split(['/', '?']).next().unwrap_or(rest);
    let (host, port) = host_port.split_once(':').unwrap_or((host_port, "443"));
    let port_num = port.parse::<u16>().unwrap_or(443);
    if link.stopped() {
        return Err("stopped".to_owned());
    }
    let mut last_err = "no address resolved".to_owned();
    let mut tcp = None;
    for addr in (host, port_num).to_socket_addrs().map_err(|e| e.to_string())? {
        if link.stopped() {
            return Err("stopped".to_owned());
        }
        match std::net::TcpStream::connect_timeout(&addr, Duration::from_secs(10)) {
            Ok(stream) => {
                tcp = Some(stream);
                break;
            }
            Err(e) => last_err = e.to_string(),
        }
    }
    let tcp = tcp.ok_or(last_err)?;
    let _ = tcp.set_read_timeout(Some(READ_TIMEOUT));
    let _ = tcp.set_write_timeout(Some(Duration::from_secs(10)));
    if link.stopped() {
        return Err("stopped".to_owned());
    }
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

fn timed_out(error: &tungstenite::Error) -> bool {
    matches!(error, tungstenite::Error::Io(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut))
}

/// Opens the socket Twitch asked to go on in, up to its welcome. It keeps the subscriptions.
fn follow(url: &str, link: &Link) -> Result<(Socket, Duration), String> {
    let mut ws = connect_wss(url, link)?;
    let until = Instant::now() + Duration::from_secs(15);
    while Instant::now() < until {
        if link.stopped() {
            return Err("stopped".to_owned());
        }
        match ws.read() {
            Ok(tungstenite::Message::Text(text)) => {
                let val: serde_json::Value = serde_json::from_str(text.as_str()).map_err(|e| e.to_string())?;
                if let EventSubEvent::Welcome { keepalive_secs, .. } = read_event(&val, None)? {
                    return Ok((ws, silence_allowed(keepalive_secs)));
                }
            }
            Ok(_) => {}
            Err(e) if timed_out(&e) => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("no session_welcome".to_owned())
}

/// Reads the chat and the alerts, reconnecting as needed.
struct Reader {
    cfg: TwitchConfig,
    link: Link,
    /// The last message ids: Twitch may send a message more than once.
    seen: VecDeque<String>,
    /// Next time the token should be validated or proactively renewed.
    checked: Option<Instant>,
    /// When to proactively renew the token based on Twitch's `expires_in`.
    renew_at: Option<Instant>,
    /// Consecutive transient renewal failures (own counter, independent of WS `failures`).
    renew_failures: u32,
    failures: u32,
}

impl Reader {
    fn run(mut self) {
        let mut moved: Option<(Box<Socket>, Duration)> = None;
        while !self.link.stopped() {
            let end = match moved.take() {
                Some((ws, silence)) => self.listen(*ws, Some(silence)),
                None => match self.check_session().and_then(|()| connect_wss(EVENTSUB_WS_URL, &self.link).map_err(Trouble::Passing)) {
                    Ok(ws) => self.listen(ws, None),
                    Err(Trouble::SignedOut) => End::SignedOut,
                    Err(Trouble::Passing(e)) => End::Dropped(e),
                },
            };
            match end {
                End::Stopped => return,
                End::SignedOut => return self.link.say(TwitchEvent::SignedOut),
                End::Moved(ws, silence) => moved = Some((ws, silence)),
                End::Dropped(why) => {
                    self.failures += 1;
                    self.link.say(TwitchEvent::Reconnecting(why));
                    self.link.wait(pause_after(self.failures));
                }
            }
        }
    }

    /// Checks the token when due (using `expires_in` when known), backing off on transient failures.
    fn check_session(&mut self) -> Result<(), Trouble> {
        let now = Instant::now();
        let proactive_due = self.renew_at.is_some_and(|at| now >= at);
        let check_due = self.checked.is_none_or(|at| now >= at);
        if !proactive_due && !check_due {
            return Ok(());
        }
        let who = if proactive_due { Ok(None) } else { whose(&self.cfg.access_token) };
        if !matches!(who, Ok(None)) {
            // Renewed before it ends: the title and the category are changed with this same token.
            if let Ok(Some((_, _, Some(left)))) = who {
                self.renew_at = Some(renew_deadline(Some(left)));
            }
            self.checked = Some(now + CHECK_EVERY);
            self.renew_failures = 0;
            return Ok(());
        }
        match self.renew() {
            Ok(()) => {
                self.checked = Some(Instant::now() + CHECK_EVERY);
                self.renew_failures = 0;
                Ok(())
            }
            Err(Trouble::Passing(e)) => {
                self.renew_failures = self.renew_failures.saturating_add(1);
                let again = Instant::now() + pause_after(self.renew_failures);
                // Both, or a token about to end would be renewed on every message.
                (self.checked, self.renew_at) = (Some(again), self.renew_at.map(|at| at.max(again)));
                Err(Trouble::Passing(e))
            }
            Err(e) => Err(e),
        }
    }

    fn renew(&mut self) -> Result<(), Trouble> {
        // The new tokens could no longer be saved, and the refresh token works only once.
        if self.link.stopped() {
            return Err(Trouble::Passing("stopped".to_owned()));
        }
        if self.cfg.refresh_token.trim().is_empty() {
            return Err(Trouble::SignedOut);
        }
        let form = format!(
            "client_id={}&grant_type=refresh_token&refresh_token={}",
            percent_encode(self.cfg.app_id()),
            percent_encode(self.cfg.refresh_token.trim()),
        );
        let body = crate::platform::sys::http_post_form(TOKEN_URL, &form).map_err(Trouble::Passing)?;
        match read_tokens(&body) {
            TokenReply::Given { access, refresh, expires_in } => {
                self.cfg.access_token = access;
                if !refresh.is_empty() {
                    self.cfg.refresh_token = refresh;
                }
                self.renew_at = Some(renew_deadline(expires_in));
                self.link.say(TwitchEvent::Renewed { access_token: self.cfg.access_token.clone(), refresh_token: self.cfg.refresh_token.clone() });
                Ok(())
            }
            TokenReply::Refused(_) => Err(Trouble::SignedOut),
            TokenReply::NotYet => Err(Trouble::Passing("token refresh failed".to_owned())),
        }
    }

    fn ask(&self, subscription: &serde_json::Value) -> Result<u16, Trouble> {
        self.request("POST", SUBSCRIPTIONS_URL, Some(&subscription.to_string())).map(|(code, _)| code)
    }

    /// One request to Helix, with the account's headers.
    fn request(&self, method: &str, url: &str, json_body: Option<&str>) -> Result<(u16, String), Trouble> {
        let bearer = format!("Bearer {}", self.cfg.access_token);
        let headers = [("Client-Id", self.cfg.app_id()), ("Authorization", bearer.as_str())];
        crate::platform::sys::http_request_json(url, method, &headers, json_body).map_err(Trouble::Passing)
    }

    /// `request`, renewing the token once if Twitch no longer takes it and `may_renew`, which is
    /// spent. Any answer but `expected` is an error, with a text to show.
    fn request_renewing(&mut self, method: &str, url: &str, body: Option<&str>, expected: u16, may_renew: &mut bool) -> Result<String, Trouble> {
        let reach = |trouble| match trouble {
            Trouble::Passing(why) => Trouble::Passing(unreachable_text(&why)),
            signed_out => signed_out,
        };
        let (mut code, mut text) = self.request(method, url, body).map_err(reach)?;
        if code == 401 && lacks_permission(&text) {
            return Err(Trouble::SignedOut);
        }
        if code == 401 && std::mem::take(may_renew) {
            self.renew()?;
            (code, text) = self.request(method, url, body).map_err(reach)?;
        }
        match code {
            401 => Err(Trouble::Passing(tr!("Twitch no aceptó la sesión. Probá de nuevo.", "Twitch did not accept the session. Try again.").to_owned())),
            code if code == expected => Ok(text),
            code => Err(Trouble::Passing(refusal(code, &text))),
        }
    }

    /// One request about the channel, and what to tell the UI. After changing the category it asks
    /// which one the channel has now: Twitch answers 204 even for an id it does not know.
    fn channel(&mut self, ask: &ChannelAsk, mut may_renew: bool) -> Result<TwitchEvent, Trouble> {
        let channel = format!("https://api.twitch.tv/helix/channels?broadcaster_id={}", percent_encode(self.cfg.user_id.trim()));
        let renew = &mut may_renew;
        let unread = || Trouble::Passing(tr!("No se entendió la respuesta de Twitch. Probá de nuevo.", "Could not make sense of Twitch's answer. Try again.").to_owned());
        if let ChannelAsk::Search(text) = ask {
            let url = format!("https://api.twitch.tv/helix/search/categories?query={}&first=20", percent_encode(text));
            return self.request_renewing("GET", &url, None, 200, renew).map(|body| TwitchEvent::Found(read_categories(&body)));
        }
        if let ChannelAsk::SetTitle { to, seen: Some(seen) } = ask {
            let now = read_channel(&self.request_renewing("GET", &channel, None, 200, renew)?).ok_or_else(unread)?.title;
            match check_title(to, seen, &now) {
                TitleCheck::Send => {}
                TitleCheck::Done => return Ok(TwitchEvent::TitleSaved(now)),
                TitleCheck::Changed => return Ok(TwitchEvent::TitleChanged(now)),
            }
        }
        if let Some(change) = ask.change() {
            self.request_renewing("PATCH", &channel, Some(&change.to_string()), 204, renew)?;
        }
        if let ChannelAsk::SetTitle { to, .. } = ask {
            return Ok(TwitchEvent::TitleSaved(to.clone()));
        }
        let body = self.request_renewing("GET", &channel, None, 200, renew)?;
        read_channel(&body).map(TwitchEvent::Channel).ok_or_else(unread)
    }

    /// Subscribes to everything. Without the chat there is nothing; an alert that Twitch refuses
    /// does not take the rest with it.
    fn subscribe(&mut self, session_id: &str) -> Result<(), Trouble> {
        for (n, subscription) in subscriptions(&self.cfg.user_id, session_id).iter().enumerate() {
            let mut code = self.ask(subscription)?;
            if code == 401 {
                self.renew()?;
                code = self.ask(subscription)?;
            }
            match code {
                // 409: there already.
                200..=299 | 409 => {}
                401 | 403 if n == 0 => return Err(Trouble::SignedOut),
                _ if n == 0 => return Err(Trouble::Passing(format!("EventSub: HTTP {code}"))),
                _ => self.link.say(TwitchEvent::Note(format!("EventSub {}: HTTP {code}", subscription["type"].as_str().unwrap_or("")))),
            }
        }
        Ok(())
    }

    /// Reads `ws` until it ends. `silence` is known when it came subscribed from another one.
    fn listen(&mut self, mut ws: Socket, silence: Option<Duration>) -> End {
        let mut subscribed = silence.is_some();
        let mut silence = silence.unwrap_or(silence_allowed(30));
        let mut last_seen = Instant::now();
        if subscribed {
            self.link.say(TwitchEvent::Connected);
        }
        let mut pending_reconnect: Option<(String, u32, Instant)> = None;
        loop {
            if self.link.stopped() {
                let _ = ws.close(None);
                return End::Stopped;
            }
            if let Some((ref url, tries, at)) = pending_reconnect
                && Instant::now() >= at
            {
                let url = url.clone();
                match follow(&url, &self.link) {
                    Ok((next, silence)) => {
                        self.drain(ws);
                        return End::Moved(Box::new(next), silence);
                    }
                    Err(e) if tries >= 2 => return End::Dropped(e),
                    Err(e) => {
                        self.link.say(TwitchEvent::Note(format!("EventSub reconnect retry: {e}")));
                        pending_reconnect = Some((url, tries + 1, Instant::now() + Duration::from_secs(2)));
                    }
                }
            }
            if subscribed && matches!(self.check_session(), Err(Trouble::SignedOut)) {
                return End::SignedOut;
            }
            match ws.read() {
                Ok(tungstenite::Message::Text(text)) => {
                    last_seen = Instant::now();
                    match self.take(text.as_str()) {
                        EventSubEvent::Welcome { session_id, keepalive_secs } if !subscribed => {
                            silence = silence_allowed(keepalive_secs);
                            match self.subscribe(&session_id) {
                                Ok(()) => {
                                    (subscribed, self.failures) = (true, 0);
                                    self.link.say(TwitchEvent::Connected);
                                }
                                Err(Trouble::SignedOut) => return End::SignedOut,
                                Err(Trouble::Passing(e)) => return End::Dropped(e),
                            }
                        }
                        // The old socket stays open until the new one is ready, so nothing is missed.
                        EventSubEvent::Reconnect { url } => match follow(&url, &self.link) {
                            Ok((next, silence)) => {
                                self.drain(ws);
                                return End::Moved(Box::new(next), silence);
                            }
                            Err(e) => {
                                self.link.say(TwitchEvent::Note(format!("EventSub reconnect retry: {e}")));
                                pending_reconnect = Some((url, 1, Instant::now() + Duration::from_secs(2)));
                            }
                        },
                        EventSubEvent::Revoked { kind, status } => {
                            if matches!(status.as_str(), "authorization_revoked" | "user_removed") {
                                // Try renewing once before signing out: an expired token can look revoked.
                                if self.renew().is_ok() {
                                    return End::Dropped("token renewed after revocation".to_owned());
                                }
                                return End::SignedOut;
                            }
                            self.link.say(TwitchEvent::Note(format!("EventSub {kind}: {status}")));
                        }
                        event => self.deliver(event),
                    }
                }
                // The answer is queued by the library; this sends it.
                Ok(tungstenite::Message::Ping(_)) => {
                    let _ = ws.flush();
                }
                Ok(tungstenite::Message::Close(frame)) => {
                    return End::Dropped(frame.map_or_else(|| "closed".to_owned(), |f| format!("{} {}", f.code, f.reason)));
                }
                Ok(_) => {}
                Err(e) if timed_out(&e) => {
                    if last_seen.elapsed() > silence {
                        return End::Dropped("no keepalive".to_owned());
                    }
                }
                Err(e) => return End::Dropped(e.to_string()),
            }
        }
    }

    /// What was still on its way in a socket that is being left.
    fn drain(&mut self, mut ws: Socket) {
        let _ = ws.get_ref().get_ref().set_read_timeout(Some(Duration::from_millis(100)));
        for _ in 0..REMEMBERED {
            match ws.read() {
                Ok(tungstenite::Message::Text(text)) => {
                    let event = self.take(text.as_str());
                    self.deliver(event);
                }
                Ok(tungstenite::Message::Close(_)) | Err(_) => break,
                Ok(_) => {}
            }
        }
        let _ = ws.close(None);
    }

    /// Reads one message, once: a repeated one is ignored.
    fn take(&mut self, raw: &str) -> EventSubEvent {
        let Ok(val) = serde_json::from_str::<serde_json::Value>(raw) else { return EventSubEvent::Ignored };
        if let Some(id) = val.pointer("/metadata/message_id").and_then(|v| v.as_str())
            && !first_time(&mut self.seen, id)
        {
            return EventSubEvent::Ignored;
        }
        read_event(&val, Some(&self.cfg.user_id)).unwrap_or(EventSubEvent::Ignored)
    }

    fn deliver(&self, event: EventSubEvent) {
        match event {
            EventSubEvent::ChatMessage(msg) => {
                if msg.bits > 0 {
                    self.link.say(TwitchEvent::Alert(AlertKind::Bits { user: msg.user.clone(), amount: msg.bits }));
                }
                self.link.say(TwitchEvent::Chat(msg));
            }
            EventSubEvent::Alert(alert) => self.link.say(TwitchEvent::Alert(alert)),
            _ => {}
        }
    }
}

/// Whether `id` was not among the last ones, and remembers it.
fn first_time(seen: &mut VecDeque<String>, id: &str) -> bool {
    if seen.iter().any(|s| s == id) {
        return false;
    }
    if seen.len() >= REMEMBERED {
        seen.pop_front();
    }
    seen.push_back(id.to_owned());
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_eventsub_message(raw: &str, broadcaster_id: Option<&str>) -> Result<EventSubEvent, String> {
        read_event(&serde_json::from_str(raw).unwrap(), broadcaster_id)
    }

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
            EventSubEvent::ChatMessage(ChatMessage { user: "Ana".into(), text: "hola!".into(), color: Some("#ffd35c".into()), bits: 100, platform: ChatPlatform::Twitch })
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

    #[test]
    fn an_anonymous_gift_a_raid_and_a_revocation() {
        let gift = r#"{"metadata":{"message_type":"notification","subscription_type":"channel.chat.notification"},"payload":{"event":{"chatter_user_name":null,"chatter_is_anonymous":true,"notice_type":"community_sub_gift","community_sub_gift":{"sub_tier":"3000","total":2},"source_broadcaster_user_id":null}}}"#;
        let EventSubEvent::Alert(AlertKind::Subscription { user, count: 2, gifted: true, .. }) = parse_eventsub_message(gift, Some("1")).unwrap() else { panic!() };
        assert!(["Alguien", "Someone"].contains(&user.as_str()));

        let raid = r#"{"metadata":{"message_type":"notification","subscription_type":"channel.chat.notification"},"payload":{"event":{"chatter_user_name":"pau","notice_type":"raid","raid":{"user_name":"Pau_TV","viewer_count":7}}}}"#;
        assert_eq!(parse_eventsub_message(raid, None).unwrap(), EventSubEvent::Alert(AlertKind::Raid { user: "Pau_TV".into(), viewers: 7 }));

        let gone = r#"{"metadata":{"message_type":"revocation"},"payload":{"subscription":{"type":"channel.follow","status":"authorization_revoked"}}}"#;
        assert_eq!(
            parse_eventsub_message(gone, None).unwrap(),
            EventSubEvent::Revoked { kind: "channel.follow".into(), status: "authorization_revoked".into() }
        );
    }

    #[test]
    fn reads_the_code_and_opens_only_a_page_of_twitch() {
        let body = |page: &str| format!(r#"{{"device_code":"d","expires_in":1800,"interval":5,"user_code":"ABCDEFGH","verification_uri":"{page}"}}"#);
        let page = "https://www.twitch.tv/activate?public=true&device-code=ABCDEFGH";
        let code = read_device_code(&body(page)).unwrap();
        assert_eq!((code.user_code.as_str(), code.page.as_str()), ("ABCDEFGH", page));
        assert_eq!((code.interval.as_secs(), code.lasts.as_secs()), (5, 1800));
        for other in ["https://www.twitch.tv.example.com/activate", "file:///c:/x.exe", ""] {
            assert_eq!(read_device_code(&body(other)).unwrap().page, ACTIVATE_URL, "{other}");
        }
        assert_eq!(read_device_code(r#"{"status":400,"message":"invalid client"}"#), Err("invalid client".into()));
    }

    #[test]
    fn tells_a_pending_code_from_a_refused_one() {
        let given = r#"{"access_token":"a","expires_in":14124,"refresh_token":"r","scope":["user:read:chat"],"token_type":"bearer"}"#;
        assert_eq!(read_tokens(given), TokenReply::Given { access: "a".into(), refresh: "r".into(), expires_in: Some(14124) });
        assert_eq!(read_tokens(r#"{"status":400,"message":"authorization_pending"}"#), TokenReply::NotYet);
        assert_eq!(read_tokens(r#"{"status":503,"message":"service unavailable"}"#), TokenReply::NotYet);
        assert_eq!(read_tokens("<html>"), TokenReply::NotYet);
        for message in ["invalid device code", "Invalid refresh token"] {
            assert_eq!(read_tokens(&format!(r#"{{"status":400,"message":"{message}"}}"#)), TokenReply::Refused(message.into()));
        }
    }

    #[test]
    fn uses_mirillas_app_unless_there_is_a_real_id() {
        let mut cfg = TwitchConfig::default();
        assert_eq!(cfg.app_id(), CLIENT_ID);
        for junk in ["sebas", "live_123456789_AbCdEfGhIjKlMnOp", "https://www.twitch.tv/sebas"] {
            cfg.client_id = junk.into();
            assert_eq!(cfg.app_id(), CLIENT_ID, "{junk}");
        }
        cfg.client_id = " 0123456789abcdefghijabcdefghij ".into();
        assert_eq!(cfg.app_id(), "0123456789abcdefghijabcdefghij", "an id saved by an older version still works");
        (cfg.access_token, cfg.user_id) = ("a".into(), "1".into());
        assert!(cfg.has_credentials());
        cfg.sign_out();
        assert!(!cfg.has_credentials() && !cfg.client_id.is_empty());
    }

    #[test]
    fn subscribes_with_what_each_one_asks_for() {
        let [chat, notices, follows] = subscriptions("7", "s");
        assert_eq!(chat["condition"], serde_json::json!({ "broadcaster_user_id": "7", "user_id": "7" }));
        assert_eq!(notices["condition"], chat["condition"]);
        assert_eq!(follows["condition"], serde_json::json!({ "broadcaster_user_id": "7", "moderator_user_id": "7" }));
        assert_eq!((chat["version"].as_str(), follows["version"].as_str()), (Some("1"), Some("2")));
        assert_eq!(follows["transport"], serde_json::json!({ "method": "websocket", "session_id": "s" }));
    }

    #[test]
    fn a_repeated_message_is_skipped_and_retries_slow_down() {
        let mut seen = VecDeque::new();
        assert!(first_time(&mut seen, "a") && !first_time(&mut seen, "a"));
        for n in 0..REMEMBERED {
            assert!(first_time(&mut seen, &n.to_string()));
        }
        assert_eq!(seen.len(), REMEMBERED);
        let waits: Vec<u64> = (1..8).map(|n| pause_after(n).as_secs()).collect();
        assert_eq!(waits, [1, 2, 5, 10, 30, 60, 60]);
    }

    #[test]
    fn reads_the_categories_of_a_search_and_of_a_channel() {
        let found = r#"{"data":[{"id":"51664","name":"VALORANT"},{"id":"123","name":"Just Chatting"}],"pagination":{}}"#;
        assert_eq!(
            read_categories(found),
            [Category { id: "51664".into(), name: "VALORANT".into() }, Category { id: "123".into(), name: "Just Chatting".into() }]
        );
        // Basura, y lo que no es una categoría.
        assert!(read_categories("<html>").is_empty());
        assert!(read_categories(r#"{"data":[{"id":"12a","name":"x"},{"id":"7"},{"name":"y"}]}"#).is_empty());
        // Un nombre largo se corta, y no hay más de 20 resultados.
        let long = read_categories(&format!(r#"{{"data":[{{"id":"1","name":"{}"}}]}}"#, "a".repeat(150)));
        assert_eq!(long[0].name.chars().count(), 100);
        let many = read_categories(&format!(r#"{{"data":[{}]}}"#, vec![r#"{"id":"1","name":"x"}"#; 25].join(",")));
        assert_eq!(many.len(), 20);

        let channel = r#"{"data":[{"broadcaster_id":"1","game_id":"51664","game_name":"VALORANT"}]}"#;
        assert_eq!(read_channel(channel).unwrap().category, Category { id: "51664".into(), name: "VALORANT".into() });
        let none = r#"{"data":[{"broadcaster_id":"1","game_id":"","game_name":"","title":"Ñandú 🎮 a las 9"}]}"#;
        assert_eq!(read_channel(none), Some(ChannelInfo { title: "Ñandú 🎮 a las 9".into(), category: Category::default() }));
        assert_eq!(read_channel(r#"{"data":[]}"#), None);
        assert_eq!(read_channel("nada"), None);
    }

    #[test]
    fn el_titulo_y_la_categoria_viajan_por_separado() {
        let title = ChannelAsk::SetTitle { to: "¡Año nuevo! 🎉 «dale»".into(), seen: None }.change().unwrap();
        assert_eq!(title, serde_json::json!({ "title": "¡Año nuevo! 🎉 «dale»" }));
        let category = ChannelAsk::SetCategory(Category { id: "7".into(), name: "x".into() }).change().unwrap();
        assert_eq!(category, serde_json::json!({ "game_id": "7" }));
        assert_eq!(ChannelAsk::Current.change(), None);
    }

    #[test]
    fn no_pisa_un_titulo_cambiado_en_otro_lado() {
        assert_eq!(check_title("nuevo", "viejo", "viejo"), TitleCheck::Send);
        assert_eq!(check_title("nuevo", "viejo", "de la web"), TitleCheck::Changed);
        assert_eq!(check_title("nuevo", "viejo", "nuevo"), TitleCheck::Done, "la respuesta anterior se perdió");
        // Un canal que nunca tuvo título.
        assert_eq!(check_title("nuevo", "", ""), TitleCheck::Send);
    }

    #[test]
    fn el_titulo_va_en_una_linea_y_sin_espacios_de_mas() {
        assert_eq!(clean_title("  hola\r\n  mundo\t "), "hola mundo");
        assert_eq!(clean_title("uno  dos"), "uno  dos", "lo de adentro queda como se escribió");
        assert_eq!(clean_title(" \n "), "");
        assert_eq!(clean_title("👨‍👩‍👧 café"), "👨‍👩‍👧 café");
    }

    #[test]
    fn explica_por_que_twitch_dijo_que_no() {
        let _language = crate::i18n::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::i18n::set(crate::i18n::Language::Spanish);
        let body = |message: &str| serde_json::json!({ "error": "x", "status": 400, "message": message }).to_string();
        assert_eq!(refusal(400, &body("Title exceeds the 140 character limit.")), too_long_text());
        assert_eq!(refusal(400, &body("nope")), "Twitch no lo aceptó. (nope)");
        assert!(refusal(429, "").contains("esperar"));
        assert!(refusal(503, "<html>").contains("problemas"));
        assert_eq!(refusal(418, "<html>"), "HTTP 418");
        assert!(lacks_permission(&body("Missing scope: channel:manage:broadcast")));
        assert!(!lacks_permission(&body("Invalid OAuth token")));
    }
}
