//! Local JSON-lines control channel over a Windows Named Pipe (`\\.\pipe\mirilla-control`) for
//! Stream Deck and local automation tools.
//!
//! Uses `PIPE_REJECT_REMOTE_CLIENTS` so remote network clients cannot connect, and is disabled by
//! default until turned on in Settings › General.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};

pub const PIPE_NAME: &str = r"\\.\pipe\mirilla-control";
const MAX_LINE_BYTES: usize = 4096;

/// Commands accepted from the Stream Deck plugin or another local client.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ControlCommand {
    ToggleRecording,
    TogglePause,
    ToggleStream,
    ToggleMicMute,
    ToggleReplay,
    SaveReplay,
    Screenshot,
    ToggleOverlay,
    ToggleChat,
    ToggleControls,
    SceneIndex(usize),
    SceneName(String),
    Status,
}

/// Live state snapshot published to connected clients whenever something changes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlState {
    pub recording: bool,
    pub streaming: bool,
    pub paused: bool,
    pub mic_muted: bool,
    pub replaying: bool,
    pub active_scene: usize,
    pub scenes: Vec<String>,
}

impl ControlState {
    pub fn to_ndjson(&self) -> String {
        #[derive(Serialize)]
        struct Msg<'a> {
            #[serde(rename = "type")]
            kind: &'static str,
            #[serde(flatten)]
            state: &'a ControlState,
        }
        let mut s = serde_json::to_string(&Msg { kind: "state", state: self }).unwrap_or_default();
        s.push('\n');
        s
    }
}

#[derive(Deserialize)]
struct RawCommand {
    cmd: String,
    index: Option<usize>,
    name: Option<String>,
}

/// Parses one JSON command line (capped at `MAX_LINE_BYTES`).
pub fn parse_command(line: &str) -> Option<ControlCommand> {
    if line.len() > MAX_LINE_BYTES {
        return None;
    }
    let raw: RawCommand = serde_json::from_str(line.trim()).ok()?;
    match raw.cmd.as_str() {
        "record" => Some(ControlCommand::ToggleRecording),
        "pause" => Some(ControlCommand::TogglePause),
        "stream" => Some(ControlCommand::ToggleStream),
        "mic" => Some(ControlCommand::ToggleMicMute),
        "replay" => Some(ControlCommand::ToggleReplay),
        "save_replay" => Some(ControlCommand::SaveReplay),
        "screenshot" => Some(ControlCommand::Screenshot),
        "overlay" => Some(ControlCommand::ToggleOverlay),
        "chat" => Some(ControlCommand::ToggleChat),
        "controls" => Some(ControlCommand::ToggleControls),
        "status" => Some(ControlCommand::Status),
        "scene" => {
            if let Some(i) = raw.index {
                Some(ControlCommand::SceneIndex(i))
            } else {
                raw.name.filter(|n| !n.trim().is_empty()).map(ControlCommand::SceneName)
            }
        }
        _ => None,
    }
}

/// Background named-pipe server for Stream Deck control.
pub struct ControlServer {
    pub rx: Receiver<ControlCommand>,
    state: Arc<Mutex<(u64, ControlState)>>,
    stop: Arc<AtomicBool>,
}

impl ControlServer {
    pub fn start(initial: ControlState, wake: Option<eframe::egui::Context>) -> Self {
        let (tx, rx) = mpsc::channel();
        let state = Arc::new(Mutex::new((1u64, initial)));
        let stop = Arc::new(AtomicBool::new(false));
        let (state_bg, stop_bg) = (state.clone(), stop.clone());
        let _ = thread::Builder::new().name("control-pipe".into()).spawn(move || {
            serve_pipe(tx, state_bg, stop_bg, wake);
        });
        Self { rx, state, stop }
    }

    /// Updates the published state snapshot if anything changed.
    pub fn update_state(&self, next: ControlState) {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if guard.1 != next {
            guard.0 = guard.0.wrapping_add(1);
            guard.1 = next;
        }
    }
}

impl Drop for ControlServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[cfg(windows)]
fn serve_pipe(
    tx: Sender<ControlCommand>,
    state: Arc<Mutex<(u64, ControlState)>>,
    stop: Arc<AtomicBool>,
    wake: Option<eframe::egui::Context>,
) {
    use windows::Win32::Foundation::{CloseHandle, ERROR_PIPE_CONNECTED, HANDLE, INVALID_HANDLE_VALUE};
    use windows::Win32::Storage::FileSystem::{FILE_FLAGS_AND_ATTRIBUTES, PIPE_ACCESS_DUPLEX, ReadFile, WriteFile};
    use windows::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_NOWAIT, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PeekNamedPipe,
    };
    use windows::core::PCWSTR;

    let wide: Vec<u16> = PIPE_NAME.encode_utf16().chain(std::iter::once(0)).collect();

    while !stop.load(Ordering::Relaxed) {
        // SAFETY: `wide` is null-terminated; pipe flags reject remote network clients and use
        // non-blocking mode so the thread exits promptly when `stop` is set.
        let handle: HANDLE = unsafe {
            CreateNamedPipeW(
                PCWSTR(wide.as_ptr()),
                FILE_FLAGS_AND_ATTRIBUTES(PIPE_ACCESS_DUPLEX.0),
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_NOWAIT | PIPE_REJECT_REMOTE_CLIENTS,
                4,
                8192,
                8192,
                0,
                None,
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            thread::sleep(Duration::from_millis(500));
            continue;
        }

        // Wait for a local client to connect.
        let mut connected = false;
        while !stop.load(Ordering::Relaxed) {
            // SAFETY: `handle` is a valid named pipe handle.
            let res = unsafe { ConnectNamedPipe(handle, None) };
            match res {
                Ok(()) => {
                    connected = true;
                    break;
                }
                Err(e) if e.code() == ERROR_PIPE_CONNECTED.to_hresult() => {
                    connected = true;
                    break;
                }
                Err(_) => thread::sleep(Duration::from_millis(40)),
            }
        }
        if !connected {
            // SAFETY: closing our valid pipe handle on shutdown.
            unsafe {
                let _ = CloseHandle(handle);
            }
            break;
        }

        let mut last_sent_ver = 0u64;
        let mut read_buf = Vec::new();
        let mut chunk = [0u8; 1024];

        while !stop.load(Ordering::Relaxed) {
            // Push state snapshot whenever version advances.
            let maybe_payload = {
                let guard = state.lock().unwrap_or_else(|e| e.into_inner());
                if guard.0 != last_sent_ver {
                    last_sent_ver = guard.0;
                    Some(guard.1.to_ndjson())
                } else {
                    None
                }
            };
            if let Some(payload) = maybe_payload {
                let mut written = 0u32;
                // SAFETY: `handle` is connected; `payload` bytes remain valid for the call.
                let ok = unsafe { WriteFile(handle, Some(payload.as_bytes()), Some(&mut written), None) }.is_ok();
                if !ok {
                    break;
                }
            }

            // Check if client sent any bytes without blocking.
            let mut avail = 0u32;
            // SAFETY: `handle` is a valid connected pipe handle.
            if unsafe { PeekNamedPipe(handle, None, 0, None, Some(&mut avail), None) }.is_err() {
                break;
            }
            if avail > 0 {
                let mut read = 0u32;
                // SAFETY: `chunk` is a valid writable buffer.
                if unsafe { ReadFile(handle, Some(&mut chunk), Some(&mut read), None) }.is_err() || read == 0 {
                    break;
                }
                read_buf.extend_from_slice(&chunk[..read as usize]);
                if read_buf.len() > MAX_LINE_BYTES * 2 {
                    read_buf.clear();
                }
                while let Some(pos) = read_buf.iter().position(|&b| b == b'\n') {
                    let line_bytes: Vec<u8> = read_buf.drain(..=pos).collect();
                    if let Ok(line) = std::str::from_utf8(&line_bytes)
                        && let Some(cmd) = parse_command(line)
                    {
                        if cmd == ControlCommand::Status {
                            last_sent_ver = 0;
                        } else {
                            let _ = tx.send(cmd);
                            if let Some(ctx) = &wake {
                                ctx.request_repaint();
                            }
                        }
                    }
                }
            } else {
                thread::sleep(Duration::from_millis(30));
            }
        }

        // SAFETY: disconnect and close the pipe instance cleanly.
        unsafe {
            let _ = DisconnectNamedPipe(handle);
            let _ = CloseHandle(handle);
        }
    }
}

#[cfg(not(windows))]
fn serve_pipe(
    _tx: Sender<ControlCommand>,
    _state: Arc<Mutex<(u64, ControlState)>>,
    stop: Arc<AtomicBool>,
    _wake: Option<eframe::egui::Context>,
) {
    while !stop.load(Ordering::Relaxed) {
        thread::sleep(Duration::from_millis(100));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_control_commands_and_rejects_bad_input() {
        assert_eq!(parse_command(r#"{"cmd":"record"}"#), Some(ControlCommand::ToggleRecording));
        assert_eq!(parse_command(r#"{"cmd":"stream"}"#), Some(ControlCommand::ToggleStream));
        assert_eq!(parse_command(r#"{"cmd":"mic"}"#), Some(ControlCommand::ToggleMicMute));
        assert_eq!(parse_command(r#"{"cmd":"save_replay"}"#), Some(ControlCommand::SaveReplay));
        assert_eq!(parse_command(r#"{"cmd":"scene","index":2}"#), Some(ControlCommand::SceneIndex(2)));
        assert_eq!(parse_command(r#"{"cmd":"scene","name":"Charla"}"#), Some(ControlCommand::SceneName("Charla".into())));
        assert_eq!(parse_command(r#"{"cmd":"status"}"#), Some(ControlCommand::Status));
        assert_eq!(parse_command(r#"{"cmd":"unknown"}"#), None);
        assert_eq!(parse_command("not json"), None);
        assert_eq!(parse_command(&"a".repeat(MAX_LINE_BYTES + 1)), None);
    }

    #[test]
    fn control_state_serializes_as_ndjson() {
        let state = ControlState {
            recording: true,
            streaming: false,
            paused: false,
            mic_muted: true,
            replaying: true,
            active_scene: 1,
            scenes: vec!["Jugando".into(), "Charla".into()],
        };
        let line = state.to_ndjson();
        assert!(line.ends_with('\n'));
        let val: serde_json::Value = serde_json::from_str(line.trim()).unwrap();
        assert_eq!(val["type"], "state");
        assert_eq!(val["recording"], true);
        assert_eq!(val["mic_muted"], true);
        assert_eq!(val["active_scene"], 1);
        assert_eq!(val["scenes"][1], "Charla");
    }

    /// Corre con `--ignored`: necesita Node y el plugin compilado (`npm run build` en `streamdeck-plugin/`).
    #[cfg(windows)]
    #[test]
    #[ignore = "necesita Node y el plugin de Stream Deck compilado"]
    fn the_plugin_talks_to_the_real_channel() {
        let mut state = ControlState { scenes: vec!["Jugando".into(), "Cámara".into()], ..Default::default() };
        let server = ControlServer::start(state.clone(), None);
        let script = concat!(env!("CARGO_MANIFEST_DIR"), "/streamdeck-plugin/test/canal.mjs");
        let mut client = std::process::Command::new("node").arg(script).spawn().expect("node");
        let mut received = Vec::new();
        let status = loop {
            while let Ok(cmd) = server.rx.try_recv() {
                if let ControlCommand::SceneIndex(n) = cmd {
                    state.active_scene = n;
                    server.update_state(state.clone());
                }
                received.push(cmd);
            }
            if let Some(status) = client.try_wait().unwrap() {
                break status;
            }
            thread::sleep(Duration::from_millis(10));
        };
        assert!(status.success(), "el cliente del plugin terminó con {status}");
        assert_eq!(received, [ControlCommand::SceneIndex(1)]);
    }
}
