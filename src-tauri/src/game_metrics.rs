//! Game block data source: the sensor helper's read-only ETW session.
//!
//! While the status bar's game block is on, Fob connects to
//! `\\.\pipe\fob-game`; the helper (sensors-helper/src/GameTrace.cs) then
//! runs one ETW session over DXGI / D3D9 / DxgKrnl presents and Win32k
//! input events and pushes one JSON line every 750 ms:
//! `{"ts":<ms>,"status":"ok"|"unavailable","procs":[{"pid","fps","low1","frameMs","inputMs","frames"}]}`.
//!
//! The boundary: event headers only (pid, timestamp, event id) — no
//! UserData is decoded and no undocumented payload layout is relied on.
//! No game process is ever opened, nothing is injected or hooked. The
//! helper's session runs only while a client is connected, so `set_wanted`
//! (called from `overlay::sync` with `overlayEnabled && the game block is
//! in the block list`) is the single on/off switch for all tracing.
#![cfg_attr(not(target_os = "windows"), allow(dead_code))]
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

pub const PIPE_PATH: &str = r"\\.\pipe\fob-game";
/// A sample older than this is not a reading (the helper pushes every 750 ms).
const FRESH_MS: u64 = 5_000;
/// Shell processes that are never a game even though they present or route
/// input (the compositor and the desktop shell).
const SHELL_PROCS: [&str; 6] = [
    "explorer.exe",
    "dwm.exe",
    "searchhost.exe",
    "shellexperiencehost.exe",
    "startmenuexperiencehost.exe",
    "lockapp.exe",
];

static WANTED: AtomicBool = AtomicBool::new(false);
static LAST_LINE: AtomicU64 = AtomicU64::new(0);
static LATEST: Mutex<Option<GameSample>> = Mutex::new(None);
/// The sampler's process list, refreshed every frame: the shell exclusion
/// needs process names without opening anything.
static PROCESS_NAMES: Mutex<Option<Arc<HashMap<u32, String>>>> = Mutex::new(None);

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or_default()
}

/// One presenting process, as pushed by the helper.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameProc {
    pub pid: u32,
    pub fps: Option<f64>,
    /// 1% Low: the 1st-percentile frame rate of the window.
    pub low1: Option<f64>,
    pub frame_ms: Option<f64>,
    pub input_ms: Option<f64>,
    /// Present frames in the current window; below 2 there is no rate yet.
    #[serde(default)]
    pub frames: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameSample {
    pub ts: u64,
    /// "ok" or "unavailable" (ETW refused: strict anti-cheat or policy).
    pub status: String,
    #[serde(default)]
    pub procs: Vec<GameProc>,
}

/// What the bar shows for the game block. `status`: "ok" (a game is being
/// tracked), "idle" (no game in front), "helper_unavailable" (the helper
/// process is not running), "etw_unavailable" (ETW refused).
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameReading {
    pub active: bool,
    pub status: String,
    pub pid: Option<u32>,
    pub fps: Option<f64>,
    pub low1_fps: Option<f64>,
    pub frame_time_ms: Option<f64>,
    pub input_latency_ms: Option<f64>,
}

impl Default for GameReading {
    fn default() -> Self {
        Self {
            active: false,
            status: "idle".into(),
            pid: None,
            fps: None,
            low1_fps: None,
            frame_time_ms: None,
            input_latency_ms: None,
        }
    }
}

/// One pipe line. Malformed lines are dropped, never fatal: a helper that
/// pushes garbage must not take the bar down.
pub fn parse_line(line: &str) -> Option<GameSample> {
    let sample: GameSample = serde_json::from_str(line.trim()).ok()?;
    if sample.status != "ok" && sample.status != "unavailable" {
        return None;
    }
    Some(sample)
}

fn sane(v: Option<f64>) -> Option<f64> {
    v.filter(|v| v.is_finite() && *v >= 0.0)
}

fn is_shell_name(name: &str) -> bool {
    SHELL_PROCS.contains(&name)
}

/// Build the bar's game reading. `foreground` is the foreground pid after
/// the shell/own-process exclusion (`foreground_pid` on Windows, `None`
/// elsewhere); the helper's presenting processes are matched against it
/// and its app-group siblings, since UWP games and launcher-fronted games
/// present from a process that is not the foreground window's own.
pub fn reading(sample: &GameSample, processes: &[crate::monitoring::ProcessInfo]) -> GameReading {
    #[cfg(target_os = "windows")]
    let foreground = foreground_pid();
    #[cfg(not(target_os = "windows"))]
    let foreground = None;
    reading_with(sample, processes, foreground)
}

pub fn reading_with(
    sample: &GameSample,
    processes: &[crate::monitoring::ProcessInfo],
    foreground: Option<u32>,
) -> GameReading {
    if sample.status != "ok" {
        return GameReading {
            status: "etw_unavailable".into(),
            ..Default::default()
        };
    }
    // The shell is never a game, whatever the foreground window says.
    let foreground = foreground.filter(|pid| {
        !processes
            .iter()
            .any(|p| p.pid == *pid && is_shell_name(&p.name.to_ascii_lowercase()))
    });
    let group: Vec<u32> = match foreground {
        Some(pid) => {
            let root = processes
                .iter()
                .find(|p| p.pid == pid)
                .map(|p| p.app_root_pid)
                .unwrap_or(pid);
            let mut group: Vec<u32> = processes
                .iter()
                .filter(|p| p.app_root_pid == root)
                .map(|p| p.pid)
                .collect();
            if !group.contains(&pid) {
                group.push(pid);
            }
            group
        }
        None => Vec::new(),
    };
    // Positive evidence only: a process with enough frames to have a rate
    // and a plausible one. Two frames are not a rate; 0.5 fps is noise.
    let presenting = sample
        .procs
        .iter()
        .find(|p| group.contains(&p.pid) && p.frames >= 2 && p.fps.unwrap_or(0.0) >= 1.0);
    match presenting {
        Some(p) => GameReading {
            active: true,
            status: "ok".into(),
            pid: Some(p.pid),
            fps: sane(p.fps),
            low1_fps: sane(p.low1),
            frame_time_ms: sane(p.frame_ms),
            input_latency_ms: sane(p.input_ms),
        },
        None => GameReading::default(),
    }
}

/// The sampler's process list, refreshed every frame. Kept so the shell
/// exclusion can name a pid without opening anything.
pub fn note_processes(processes: &[crate::monitoring::ProcessInfo]) {
    let map: HashMap<u32, String> = processes
        .iter()
        .map(|p| (p.pid, p.name.to_ascii_lowercase()))
        .collect();
    if let Ok(mut guard) = PROCESS_NAMES.lock() {
        *guard = Some(Arc::new(map));
    }
}

#[cfg(target_os = "windows")]
fn shell_pid(pid: u32) -> bool {
    let Ok(guard) = PROCESS_NAMES.lock() else {
        return false;
    };
    guard
        .as_ref()
        .and_then(|m| m.get(&pid))
        .is_some_and(|n| is_shell_name(n))
}

/// Connect (or drop) the game pipe. The helper starts its ETW session only
/// while a client is connected and stops it on disconnect, so this is the
/// on/off switch for all tracing; `overlay::sync` drives it.
pub fn set_wanted(wanted: bool) {
    let was = WANTED.swap(wanted, Ordering::SeqCst);
    if wanted {
        if !was {
            #[cfg(target_os = "windows")]
            let _ = std::thread::Builder::new()
                .name("fob-game-pipe".into())
                .spawn(pump);
        }
    } else {
        // A re-enabled block must never show the previous session's numbers.
        if let Ok(mut guard) = LATEST.lock() {
            *guard = None;
        }
        LAST_LINE.store(0, Ordering::Relaxed);
    }
}

/// The newest sample, if the helper pushed one within `FRESH_MS`.
pub fn latest_sample() -> Option<GameSample> {
    let last = LAST_LINE.load(Ordering::Relaxed);
    if last == 0 || now_ms().saturating_sub(last) >= FRESH_MS {
        return None;
    }
    LATEST.lock().ok()?.clone()
}

#[cfg(target_os = "windows")]
fn pump() {
    use std::io::{BufRead, BufReader};
    use std::time::Duration;
    loop {
        if !WANTED.load(Ordering::SeqCst) {
            break;
        }
        // The helper may not be up yet (or is not installed): the sensors
        // pipe's own pump is what starts the task; here we only retry
        // slowly so a dead helper never spins this thread.
        if let Ok(pipe) = std::fs::OpenOptions::new().read(true).open(PIPE_PATH) {
            for line in BufReader::new(pipe).lines() {
                if !WANTED.load(Ordering::SeqCst) {
                    return;
                }
                let Ok(line) = line else { break };
                if let Some(sample) = parse_line(&line) {
                    let now = now_ms();
                    LAST_LINE.store(now, Ordering::Relaxed);
                    if let Ok(mut guard) = LATEST.lock() {
                        *guard = Some(sample);
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

/// True while a D3D exclusive-fullscreen app owns the screen. The bar uses
/// this to stay out of the Z-order (re-asserting TOPMOST there can
/// disturb the game's swap chain).
#[cfg(target_os = "windows")]
pub fn exclusive_fullscreen() -> bool {
    use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN};
    unsafe {
        SHQueryUserNotificationState()
            .map(|state| state == QUNS_RUNNING_D3D_FULL_SCREEN)
            .unwrap_or(false)
    }
}

#[cfg(not(target_os = "windows"))]
pub fn exclusive_fullscreen() -> bool {
    false
}

/// True while the shell reports a fullscreen or busy app: D3D exclusive
/// fullscreen, or the busy state a fullscreen app raises while it starts.
/// Broader than `exclusive_fullscreen`, which only guards the Z-order.
#[cfg(target_os = "windows")]
fn fullscreen_or_busy() -> bool {
    use windows::Win32::UI::Shell::{
        SHQueryUserNotificationState, QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN,
    };
    unsafe {
        SHQueryUserNotificationState()
            .map(|state| state == QUNS_RUNNING_D3D_FULL_SCREEN || state == QUNS_BUSY)
            .unwrap_or(false)
    }
}

/// True when a game owns the screen: the shell says exclusive fullscreen or
/// busy, or the foreground window belongs to a process that is presenting
/// frames right now. The bar then never takes the mouse, even with Ctrl —
/// including when the game block (and with it any sample) is off.
#[cfg(target_os = "windows")]
pub fn is_game_foreground() -> bool {
    if fullscreen_or_busy() {
        return true;
    }
    let Some(sample) = latest_sample() else {
        return false;
    };
    let Some(pid) = foreground_pid() else {
        return false;
    };
    sample
        .procs
        .iter()
        .any(|p| p.pid == pid && p.frames >= 2 && p.fps.unwrap_or(0.0) >= 1.0)
}

#[cfg(not(target_os = "windows"))]
pub fn is_game_foreground() -> bool {
    false
}

/// The pid behind the foreground window, with the desktop/taskbar classes,
/// Fob itself and the shell excluded. UWP games render in a CoreWindow child
/// of an ApplicationFrameWindow frame (hosted by ApplicationFrameHost.exe),
/// so that child's pid is the presenting one.
#[cfg(target_os = "windows")]
pub fn foreground_pid() -> Option<u32> {
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

    let fg = unsafe { GetForegroundWindow() };
    if fg.is_invalid() {
        return None;
    }
    let class = class_of(fg);
    // The desktop and the taskbar are the shell, never a game.
    if class == "Progman" || class == "WorkerW" || class == "Shell_TrayWnd" {
        return None;
    }
    let pid = if class == "ApplicationFrameWindow" {
        let mut child = 0u32;
        uwp_child_pid(fg, &mut child);
        if child != 0 {
            child
        } else {
            window_pid(fg)
        }
    } else {
        window_pid(fg)
    };
    if pid == 0 || pid == std::process::id() || shell_pid(pid) {
        return None;
    }
    Some(pid)
}

#[cfg(target_os = "windows")]
fn class_of(hwnd: windows::Win32::Foundation::HWND) -> String {
    use windows::Win32::UI::WindowsAndMessaging::GetClassNameW;
    let mut buf = [0u16; 256];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..len.max(0) as usize])
}

#[cfg(target_os = "windows")]
fn window_pid(hwnd: windows::Win32::Foundation::HWND) -> u32 {
    use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
    // The return value is the owning thread's id; the pid only arrives
    // through the out-param. Passing None would match nothing on Windows.
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    pid
}

#[cfg(target_os = "windows")]
fn uwp_child_pid(parent: windows::Win32::Foundation::HWND, out: &mut u32) {
    use windows::Win32::Foundation::LPARAM;
    use windows::Win32::UI::WindowsAndMessaging::EnumChildWindows;

    unsafe extern "system" fn first_core_window(
        hwnd: windows::Win32::Foundation::HWND,
        lparam: LPARAM,
    ) -> windows::core::BOOL {
        if class_of(hwnd) == "Windows.UI.Core.CoreWindow" {
            *(lparam.0 as *mut u32) = window_pid(hwnd);
            windows::core::BOOL(0) // stop: the first CoreWindow wins
        } else {
            windows::core::BOOL(1) // keep looking
        }
    }

    unsafe {
        // Failure just leaves `out` at 0; the caller falls back to the
        // host window's own pid.
        let _ = EnumChildWindows(
            Some(parent),
            Some(first_core_window),
            LPARAM(out as *mut u32 as isize),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proc_info(pid: u32, root: u32, name: &str) -> crate::monitoring::ProcessInfo {
        crate::monitoring::ProcessInfo {
            gpu_usage: None,
            gpu_memory: None,
            gpu_shared_memory: None,
            pid,
            ppid: 1,
            app_root_pid: root,
            name: name.into(),
            cpu_usage: None,
            memory_usage: 0,
            status: "running".into(),
            user: String::new(),
            command: String::new(),
            threads: None,
            #[cfg(target_os = "windows")]
            environment_id: None,
            root: String::new(),
            virtual_memory: 0,
            start_time: 0,
            run_time: 0,
            disk_read: None,
            disk_write: None,
            session_id: None,
            ports: Vec::new(),
        }
    }

    fn sample(procs: Vec<GameProc>) -> GameSample {
        GameSample {
            ts: 1,
            status: "ok".into(),
            procs,
        }
    }

    #[test]
    fn lines_parse_and_junk_is_dropped() {
        let ok = parse_line(
            r#"{"ts":1793612400000,"status":"ok","procs":[{"pid":4242,"fps":144.2,"low1":112.5,"frameMs":6.9,"inputMs":14.3,"frames":144}]}"#,
        )
        .unwrap();
        assert_eq!(
            (ok.ts, ok.status.as_str(), ok.procs.len()),
            (1_793_612_400_000, "ok", 1)
        );
        let p = &ok.procs[0];
        assert_eq!(
            (p.pid, p.fps, p.low1, p.frame_ms, p.input_ms, p.frames),
            (4242, Some(144.2), Some(112.5), Some(6.9), Some(14.3), 144)
        );
        // Warm-up line: ok, nothing presenting yet.
        let warm = parse_line(r#"{"ts":1,"status":"ok","procs":[]}"#).unwrap();
        assert!(warm.procs.is_empty());
        // Backoff line from a strict anti-cheat environment.
        let off = parse_line(r#"{"ts":1,"status":"unavailable","procs":[]}"#).unwrap();
        assert_eq!(off.status, "unavailable");
        // Missing metrics degrade to None; frames defaults to 0.
        let partial = parse_line(r#"{"ts":1,"status":"ok","procs":[{"pid":7}]}"#).unwrap();
        assert_eq!((partial.procs[0].fps, partial.procs[0].frames), (None, 0));
        // Junk.
        assert!(parse_line("").is_none());
        assert!(parse_line("[1,2]").is_none());
        assert!(parse_line(r#"{"status":"ok"}"#).is_none());
        assert!(parse_line(r#"{"ts":1,"procs":[]}"#).is_none());
        assert!(parse_line(r#"{"ts":1,"status":"weird","procs":[]}"#).is_none());
        assert!(parse_line(r#"{"ts":-1,"status":"ok"}"#).is_none());
        assert!(parse_line(r#"{"ts":1,"status":"ok","procs":[{"pid":-1}]}"#).is_none());
    }

    #[test]
    fn reading_matches_the_foreground_and_its_app_group() {
        let procs = vec![
            proc_info(100, 100, "game.exe"),
            proc_info(200, 50, "launcher.exe"),
            proc_info(300, 50, "game-backend.exe"),
        ];
        let s = sample(vec![GameProc {
            pid: 300,
            fps: Some(144.0),
            low1: Some(112.0),
            frame_ms: Some(6.9),
            input_ms: Some(14.0),
            frames: 144,
        }]);
        // The foreground window belongs to the launcher; the presenting
        // process is its app-group sibling.
        let r = reading_with(&s, &procs, Some(200));
        assert!(r.active && r.status == "ok" && r.pid == Some(300));
        assert_eq!(
            (r.fps, r.low1_fps, r.frame_time_ms, r.input_latency_ms),
            (Some(144.0), Some(112.0), Some(6.9), Some(14.0))
        );
        // No foreground window: idle, not "unavailable".
        let r = reading_with(&s, &procs, None);
        assert!(!r.active && r.status == "idle");
        // A foreground process that is not presenting: idle.
        let r = reading_with(&s, &procs, Some(100));
        assert!(!r.active && r.status == "idle");
        // ETW refused (strict anti-cheat): the bar says so once, quietly.
        let refused = GameSample {
            ts: 1,
            status: "unavailable".into(),
            procs: vec![],
        };
        let r = reading_with(&refused, &procs, Some(100));
        assert!(!r.active && r.status == "etw_unavailable");
    }

    #[test]
    fn thin_evidence_and_shell_windows_never_activate() {
        let procs = vec![
            proc_info(100, 100, "game.exe"),
            proc_info(600, 600, "explorer.exe"),
        ];
        // One frame is not a rate; a sub-1 fps rate is noise.
        let one = sample(vec![GameProc {
            pid: 100,
            fps: Some(144.0),
            low1: None,
            frame_ms: None,
            input_ms: None,
            frames: 1,
        }]);
        assert_eq!(reading_with(&one, &procs, Some(100)).status, "idle");
        let slow = sample(vec![GameProc {
            pid: 100,
            fps: Some(0.5),
            low1: None,
            frame_ms: None,
            input_ms: None,
            frames: 60,
        }]);
        assert_eq!(reading_with(&slow, &procs, Some(100)).status, "idle");
        // The desktop shell in front is not a game.
        let shell = sample(vec![GameProc {
            pid: 600,
            fps: Some(60.0),
            low1: Some(60.0),
            frame_ms: Some(16.0),
            input_ms: Some(5.0),
            frames: 60,
        }]);
        assert_eq!(reading_with(&shell, &procs, Some(600)).status, "idle");
        // Negative metrics are dropped, not displayed.
        let negative = sample(vec![GameProc {
            pid: 100,
            fps: Some(144.0),
            low1: Some(-3.0),
            frame_ms: Some(-1.0),
            input_ms: None,
            frames: 144,
        }]);
        let r = reading_with(&negative, &procs, Some(100));
        assert!(r.active && r.low1_fps.is_none() && r.frame_time_ms.is_none());
    }

    #[test]
    fn shell_names_are_the_shell_only() {
        for name in SHELL_PROCS {
            assert!(is_shell_name(name), "{name}");
        }
        for name in ["game.exe", "notepad.exe", "explorer.exe.bak", "dwm"] {
            assert!(!is_shell_name(name), "{name}");
        }
    }

    #[test]
    fn neither_side_of_the_game_path_touches_a_game_process() {
        // Zero injection, zero hooks, zero game-process handles: the only
        // inputs are ETW event headers the helper already read and the
        // shell's own foreground-window queries. The check slices each
        // file before its test module, which mentions the tokens.
        let forbidden = [
            "OpenProcess",
            "ReadProcessMemory",
            "WriteProcessMemory",
            "CreateRemoteThread",
            "SetWindowsHookEx",
            "VirtualAllocEx",
        ];
        fn impl_part(src: &str) -> &str {
            &src[..src.find("#[cfg(test)]").unwrap()]
        }
        for src in [
            impl_part(include_str!("game_metrics.rs")),
            impl_part(include_str!("overlay.rs")),
        ] {
            for token in forbidden {
                assert!(!src.contains(token), "{token}");
            }
        }
    }

    #[test]
    fn window_pid_reads_the_pid_from_the_out_param() {
        // GetWindowThreadProcessId returns the owning thread's id; the pid
        // only arrives through the out-param. A regression to `None` would
        // silently match no game on Windows, so pin the shape of the call.
        let src = include_str!("game_metrics.rs");
        let start = src.find("fn window_pid(").expect("window_pid");
        let end = src[start..].find("\n}").expect("window_pid body");
        let body = &src[start..start + end];
        assert!(
            body.contains("Some(&mut"),
            "the pid comes from the out-param"
        );
        assert!(!body.contains("None)"), "never pass None for the pid");
    }

    #[test]
    fn the_shell_window_yields_a_real_pid_through_the_out_param() {
        // GetShellWindow always exists on an interactive desktop: its pid
        // must come back through the out-param, not the return value.
        use windows::Win32::UI::WindowsAndMessaging::{GetShellWindow, GetWindowThreadProcessId};
        let shell = unsafe { GetShellWindow() };
        if shell.is_invalid() {
            return; // Service session, no shell window: nothing to check.
        }
        let mut pid = 0u32;
        let _tid = unsafe { GetWindowThreadProcessId(shell, Some(&mut pid)) };
        assert_ne!(pid, 0, "the out-param carries the process id");
    }
}
