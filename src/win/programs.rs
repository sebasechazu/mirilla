//! The programs whose audio can be captured on their own: found by their processes and by what
//! plays, not by their windows, which are gone while a program is minimized to the tray.

use std::cell::OnceCell;
use std::collections::HashMap;
use std::thread;

use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Media::Audio::{
    AudioSessionStateExpired, DEVICE_STATE_ACTIVE, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, MMDeviceEnumerator, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
use windows::core::Interface;

/// The browser inside many programs, which plays their sound from a process of its own.
const WEB_VIEW: &str = "msedgewebview2.exe";

#[derive(Clone, Debug)]
struct Process {
    parent: u32,
    exe: String,
}

/// The processes running at one moment.
pub struct Programs {
    processes: HashMap<u32, Process>,
    /// The programs playing something, or with a player open: asked only when it matters.
    sounding: OnceCell<Vec<u32>>,
}

impl Programs {
    pub fn now() -> Self {
        Self { processes: processes(), sounding: OnceCell::new() }
    }

    /// The first process of the program `pid` belongs to. A program is often several processes
    /// (Spotify, Discord, a browser) and any of them may be the one that plays; capturing the
    /// first takes them all, since Windows captures a process with its children.
    pub fn root(&self, pid: u32) -> Option<(u32, &str)> {
        let mut at = pid;
        let mut process = self.processes.get(&pid)?;
        // Bounded: a process id used again could make a loop of parents.
        for _ in 0..32 {
            let Some(parent) = self.processes.get(&process.parent).filter(|_| process.parent != at && process.parent != 0) else { break };
            if !parent.exe.eq_ignore_ascii_case(&process.exe) && !process.exe.eq_ignore_ascii_case(WEB_VIEW) {
                break;
            }
            (at, process) = (process.parent, parent);
        }
        Some((at, &process.exe))
    }

    /// The programs with a player open in Windows, each once.
    pub fn sounding(&self) -> &[u32] {
        self.sounding.get_or_init(|| {
            let mut roots: Vec<u32> = Vec::new();
            for pid in session_processes() {
                if let Some((root, _)) = self.root(pid)
                    && !roots.contains(&root)
                {
                    roots.push(root);
                }
            }
            roots
        })
    }

    /// The process to capture for `exe`: the one being captured (`current`) while it runs, unless
    /// another copy of the program is the one that plays.
    pub fn find(&self, exe: &str, current: Option<u32>) -> Option<u32> {
        let mut copies: Vec<u32> =
            self.processes.iter().filter(|(_, p)| p.exe.eq_ignore_ascii_case(exe)).filter_map(|(&pid, _)| self.root(pid)).filter(|(_, name)| name.eq_ignore_ascii_case(exe)).map(|(pid, _)| pid).collect();
        copies.sort_unstable();
        copies.dedup();
        if copies.len() < 2 {
            return copies.first().copied();
        }
        let current = current.filter(|pid| copies.contains(pid));
        let plays = |pid: &u32| self.sounding().contains(pid);
        current.filter(plays).or_else(|| copies.iter().copied().find(plays)).or(current).or_else(|| copies.first().copied())
    }
}

fn processes() -> HashMap<u32, Process> {
    let mut out = HashMap::new();
    let Ok(snapshot) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else { return out };
    let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
    let mut more = unsafe { Process32FirstW(snapshot, &mut entry) }.is_ok();
    while more {
        let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
        let exe = String::from_utf16_lossy(&entry.szExeFile[..len]);
        out.insert(entry.th32ProcessID, Process { parent: entry.th32ParentProcessID, exe });
        more = unsafe { Process32NextW(snapshot, &mut entry) }.is_ok();
    }
    let _ = unsafe { CloseHandle(snapshot) };
    out
}

/// The processes with an audio session on any output, also silent ones (a paused player).
fn session_processes() -> Vec<u32> {
    let list = || -> windows::core::Result<Vec<u32>> {
        super::sys::init_com();
        let mut out = Vec::new();
        unsafe {
            let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let devices = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            for n in 0..devices.GetCount()? {
                // One output that cannot be asked does not hide the programs of the others.
                let Ok(sessions) = devices.Item(n).and_then(|d| d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)).and_then(|m| m.GetSessionEnumerator()) else { continue };
                for s in 0..sessions.GetCount().unwrap_or(0) {
                    let Ok(session) = sessions.GetSession(s).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
                    if session.GetState().is_ok_and(|state| state == AudioSessionStateExpired) {
                        continue;
                    }
                    // Process 0 is Windows' own sounds.
                    if let Ok(pid) = session.GetProcessId()
                        && pid != 0
                    {
                        out.push(pid);
                    }
                }
            }
        }
        Ok(out)
    };
    // COM is initialized per thread; keep it off the UI thread.
    thread::scope(|scope| scope.spawn(list).join()).ok().and_then(Result::ok).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn programs(list: &[(u32, u32, &str)], sounding: &[u32]) -> Programs {
        let processes = list.iter().map(|&(pid, parent, exe)| (pid, Process { parent, exe: exe.into() })).collect();
        Programs { processes, sounding: OnceCell::from(sounding.to_vec()) }
    }

    #[test]
    fn a_program_is_found_by_its_first_process_without_any_window() {
        // Spotify plays from a child; explorer started both programs.
        let now = programs(&[(1, 0, "explorer.exe"), (10, 1, "Spotify.exe"), (11, 10, "Spotify.exe"), (12, 11, "Spotify.exe"), (20, 1, "game.exe")], &[]);
        assert_eq!(now.root(12), Some((10, "Spotify.exe")));
        assert_eq!(now.find("spotify.EXE", None), Some(10));
        assert_eq!(now.find("game.exe", Some(999)), Some(20), "started again since");
        assert_eq!(now.find("vlc.exe", Some(10)), None, "not running");
        // The browser inside a program plays for it.
        let web = programs(&[(5, 1, "Chat.exe"), (6, 5, "msedgewebview2.exe"), (7, 6, "msedgewebview2.exe")], &[]);
        assert_eq!(web.root(7), Some((5, "Chat.exe")));
        // A loop of parents (ids used again) ends.
        assert!(programs(&[(3, 4, "a.exe"), (4, 3, "a.exe")], &[]).root(3).is_some());
    }

    #[test]
    fn of_two_copies_the_one_that_plays_is_captured_and_kept() {
        let list = [(10, 0, "game.exe"), (20, 0, "game.exe")];
        assert_eq!(programs(&list, &[20]).find("game.exe", Some(10)), Some(20));
        assert_eq!(programs(&list, &[]).find("game.exe", Some(20)), Some(20), "none plays: the one captured stays");
        assert_eq!(programs(&list, &[10, 20]).find("game.exe", Some(20)), Some(20), "both play: no jumping between them");
        assert_eq!(programs(&list, &[]).find("game.exe", None), Some(10));
    }

    #[test]
    fn this_program_is_among_the_ones_running() {
        let exe = std::env::current_exe().unwrap();
        let now = Programs::now();
        assert!(now.find(exe.file_name().unwrap().to_str().unwrap(), None).is_some());
        // Whatever plays here, asking does not fail.
        assert!(now.sounding().iter().all(|pid| now.root(*pid).is_some()));
    }
}
