//! Fob status bar (v0.7.0): a thin always-on-top row of readings, like a
//! game performance HUD. It reads the shared sampler only. The game block
//! adds FPS / 1% Low / frame and input latency from the sensor helper's
//! read-only ETW session (game_metrics.rs); nothing is injected into other
//! processes.
//!
//! Click-through by default. While Ctrl is held (polled with
//! GetAsyncKeyState every 50 ms, no keyboard hook) and the position isn't locked, it
//! takes the mouse so it can be dragged — unless a game is in the foreground,
//! in which case the bar never takes the mouse. A drag that ends near the top
//! or bottom of the work area snaps to that edge; the spot is saved per monitor
//! in overlay-position.json. Foreground changes are tracked out-of-process
//! (EVENT_SYSTEM_FOREGROUND) so borderless/FSO games do not leave the bar
//! behind them, while a per-window backoff stops fighting true exclusive
//! fullscreen windows.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

pub const LABEL: &str = "hud";
/// Default status-bar height; the page reports the live custom height
/// (28..56 px, settings slider) through overlay_fit.
pub const HEIGHT: f64 = 44.0;
const HEIGHT_MIN: f64 = 28.0;
const HEIGHT_MAX: f64 = 56.0;

/// The settings slider range the window geometry accepts.
fn clamp_height(height: f64) -> f64 {
    height.clamp(HEIGHT_MIN, HEIGHT_MAX)
}
const SNAP: f64 = 24.0;
const POLL: Duration = Duration::from_millis(50);
/// Moves the app makes itself; a Moved event inside this window is not a drag.
const OWN_MOVE: Duration = Duration::from_millis(400);
const SETTLE: Duration = Duration::from_millis(400);
const RAISE_COOLDOWN_MS: u64 = 350;
const RAISE_MAX_FAILURES: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RaiseAction {
    None,
    Raise,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct RaiseGuard {
    fg_hwnd: isize,
    failures: u8,
    last_raise_ms: Option<u64>,
}

impl RaiseGuard {
    fn reset(&mut self) {
        self.failures = 0;
        self.last_raise_ms = None;
    }

    fn evaluate(&mut self, fg_hwnd: isize, fob_below_fg: bool, now_ms: u64) -> RaiseAction {
        if fg_hwnd != self.fg_hwnd {
            self.fg_hwnd = fg_hwnd;
            self.reset();
        }
        if !fob_below_fg {
            self.reset();
            return RaiseAction::None;
        }
        if let Some(last) = self.last_raise_ms {
            if now_ms.saturating_sub(last) < RAISE_COOLDOWN_MS {
                return RaiseAction::None;
            }
            self.failures = self.failures.saturating_add(1);
            if self.failures >= RAISE_MAX_FAILURES {
                self.last_raise_ms = None;
                return RaiseAction::None;
            }
        }
        if self.failures >= RAISE_MAX_FAILURES {
            return RaiseAction::None;
        }
        self.last_raise_ms = Some(now_ms);
        RaiseAction::Raise
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Dock {
    #[default]
    Top,
    Bottom,
    Free,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Rect {
    fn right(&self) -> i32 {
        self.x + self.w
    }
    fn bottom(&self) -> i32 {
        self.y + self.h
    }
    fn center(&self) -> (i32, i32) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }
    fn contains(&self, (x, y): (i32, i32)) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
}

/// Which third of the work area a rect sits in. Edge snap wins: a bar within
/// `edge_snap` of the left (or right) edge is Left (or Right) even when the
/// third test would disagree, so a bar never drifts off an edge it snapped to.
pub fn classify_align(r: Rect, work: Rect, edge_snap: i32) -> Align {
    let left_gap = r.x - work.x;
    let right_gap = work.right() - r.right();
    let cx = left_gap + r.w / 2;
    if left_gap <= edge_snap && right_gap > edge_snap {
        Align::Left
    } else if right_gap <= edge_snap && left_gap > edge_snap {
        Align::Right
    } else if cx * 3 < work.w {
        Align::Left
    } else if cx * 3 >= work.w * 2 {
        Align::Right
    } else {
        Align::Center
    }
}

/// The invariant offset of a rect inside its alignment zone: left edge for
/// Left, centre for Center, right edge for Right. Saving this lets the bar
/// keep the anchored edge (or centre) when its width changes.
pub fn anchor_offset(r: Rect, work: Rect, align: Align) -> i32 {
    match align {
        Align::Left => r.x - work.x,
        Align::Center => r.x - work.x + r.w / 2,
        Align::Right => work.right() - r.right(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Align {
    Left,
    #[default]
    Center,
    Right,
}

/// One saved placement: the monitor it lives on, offsets from the work area,
/// and the alignment zone + anchor offset that keep it pinned when the bar's
/// width changes or the monitor layout shifts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Saved {
    pub monitor: String,
    pub dx: i32,
    pub dy: i32,
    #[serde(default)]
    pub align: Option<Align>,
    #[serde(default)]
    pub anchor_x: Option<i32>,
}

/// Where the active preset's position comes from:
/// * `Saved`  — the preset stores a dragged position in overlayPresets[id].position
/// * `Reset`  — the preset stores `"position": null`, i.e. centred at the top
/// * `Legacy` — no position key at all; fall back to overlay-position.json
#[derive(Clone, Debug, PartialEq)]
pub enum PresetPosition {
    Saved(Saved),
    Reset,
    Legacy,
}

fn preset_position(config: &Value, preset: &str) -> PresetPosition {
    let entry = &config["behavior"]["overlayPresets"][preset];
    match entry.get("position") {
        Some(Value::Null) => PresetPosition::Reset,
        Some(v) if v.is_object() => serde_json::from_value::<Saved>(v.clone())
            .map(PresetPosition::Saved)
            .unwrap_or(PresetPosition::Legacy),
        _ => PresetPosition::Legacy,
    }
}

#[derive(Clone, Debug)]
pub struct Screen {
    pub name: String,
    pub work: Rect,
}

pub fn clamp(r: Rect, work: Rect) -> Rect {
    let x = r.x.min(work.right() - r.w).max(work.x);
    let y = r.y.min(work.bottom() - r.h).max(work.y);
    Rect { x, y, ..r }
}

pub fn snap(r: Rect, work: Rect, threshold: i32) -> (Rect, Dock) {
    let r = clamp(r, work);
    if r.y - work.y <= threshold {
        (Rect { y: work.y, ..r }, Dock::Top)
    } else if work.bottom() - r.bottom() <= threshold {
        (
            Rect {
                y: work.bottom() - r.h,
                ..r
            },
            Dock::Bottom,
        )
    } else {
        (r, Dock::Free)
    }
}

/// Where the bar goes when it is placed or restored. Returns the rect, the
/// monitor index it belongs to, and the alignment zone for `overlay-align`.
pub fn restore(
    saved: Option<&Saved>,
    screens: &[Screen],
    primary: usize,
    size: (i32, i32),
    dock: Dock,
) -> Option<(Rect, usize, Align)> {
    let found = saved.and_then(|s| screens.iter().position(|m| m.name == s.monitor));
    let index = found.or(Some(primary).filter(|&p| p < screens.len()))?;
    let work = screens[index].work;
    let (w, h) = size;
    let (x, y, align) = match (saved, found) {
        (Some(s), Some(_)) => match (s.align, s.anchor_x) {
            // Anchor-pinned: the edge (or centre) the bar snapped to stays
            // put across width changes and monitor shifts.
            (Some(align), Some(ax)) => {
                let x = match align {
                    Align::Left => work.x + ax,
                    Align::Center => work.x + ax - w / 2,
                    Align::Right => work.right() - ax - w,
                };
                (x, work.y + s.dy, align)
            }
            // Pre-anchor save: keep the old dx/dy placement, derive the zone
            // so the next save upgrades to an anchored position.
            _ => {
                let align = classify_align(
                    Rect {
                        x: work.x + s.dx,
                        y: 0,
                        w,
                        h,
                    },
                    work,
                    SNAP as i32,
                );
                (work.x + s.dx, work.y + s.dy, align)
            }
        },
        _ => (work.x + (work.w - w) / 2, work.y, Align::Center),
    };
    let r = clamp(Rect { x, y, w, h }, work);
    let r = match dock {
        Dock::Top => Rect { y: work.y, ..r },
        Dock::Bottom => Rect {
            y: work.bottom() - h,
            ..r
        },
        Dock::Free => r,
    };
    Some((clamp(r, work), index, align))
}

pub fn screen_of(r: Rect, screens: &[Screen]) -> Option<usize> {
    screens
        .iter()
        .position(|m| m.work.contains(r.center()))
        .or_else(|| {
            let overlap = |m: &Screen| {
                let w = (r.right().min(m.work.right()) - r.x.max(m.work.x)).max(0);
                let h = (r.bottom().min(m.work.bottom()) - r.y.max(m.work.y)).max(0);
                i64::from(w) * i64::from(h)
            };
            (0..screens.len()).max_by_key(|&i| overlap(&screens[i]))
        })
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub enabled: bool,
    pub dock: Dock,
    pub locked: bool,
    /// The game block is in the block list and the bar is on: only then
    /// does the helper trace (game_metrics::set_wanted).
    pub game_enabled: bool,
    /// Active status-bar preset id; its stored position drives placement.
    pub preset: String,
    pub preset_position: PresetPosition,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: false,
            dock: Dock::default(),
            locked: false,
            game_enabled: false,
            preset: "daily".into(),
            preset_position: PresetPosition::Legacy,
        }
    }
}
impl Config {
    pub fn from_prefs_with_override(config: &Value, show_all: bool) -> Self {
        let b = &config["behavior"];
        let enabled = show_all || b["overlayEnabled"].as_bool().unwrap_or(false);
        Self {
            enabled,
            dock: serde_json::from_value(b["overlayDock"].clone()).unwrap_or_default(),
            locked: b["overlayLocked"].as_bool().unwrap_or(false),
            game_enabled: enabled
                && b["overlayBlocks"]
                    .as_array()
                    .is_some_and(|blocks| blocks.iter().any(|v| v.as_str() == Some("game"))),
            preset: b["overlayPreset"].as_str().unwrap_or("daily").to_string(),
            preset_position: preset_position(
                config,
                b["overlayPreset"].as_str().unwrap_or("daily"),
            ),
        }
    }
}

#[derive(Default)]
pub struct OverlayState {
    config: Config,
    width: Option<f64>,
    height: Option<f64>,
    own_move: Option<Instant>,
    moved: Option<Instant>,
    saving: bool,
    interactive: bool,
    /// Pointer over the bar with Ctrl up, mirrored for `overlay-hover`.
    hover: bool,
    /// Alignment zone of the last placement, mirrored for `overlay-align`.
    align: Align,
    raise_guard: RaiseGuard,
}
pub type Shared = Mutex<OverlayState>;
static POLLING: AtomicBool = AtomicBool::new(false);
static SYNC: Mutex<()> = Mutex::new(());
const GONE_WAIT: Duration = Duration::from_secs(2);

fn screens(window: &WebviewWindow) -> (Vec<Screen>, usize) {
    let monitors = window.available_monitors().unwrap_or_default();
    let primary = window.primary_monitor().ok().flatten();
    let list: Vec<Screen> = monitors
        .iter()
        .map(|m| {
            let (p, s) = (m.position(), m.size());
            let full = Rect {
                x: p.x,
                y: p.y,
                w: s.width as i32,
                h: s.height as i32,
            };
            Screen {
                name: m.name().cloned().unwrap_or_default(),
                work: work_area(full),
            }
        })
        .collect();
    let index = primary
        .and_then(|p| list.iter().position(|s| Some(&s.name) == p.name()))
        .unwrap_or(0);
    (list, index)
}

#[cfg(windows)]
fn work_area(full: Rect) -> Rect {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    let (x, y) = full.center();
    unsafe {
        let hmon = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &mut info).as_bool() {
            let r = info.rcWork;
            return Rect {
                x: r.left,
                y: r.top,
                w: r.right - r.left,
                h: r.bottom - r.top,
            };
        }
    }
    full
}
#[cfg(not(windows))]
fn work_area(full: Rect) -> Rect {
    full
}

fn position_file(app: &AppHandle) -> Option<std::path::PathBuf> {
    Some(
        app.path()
            .app_config_dir()
            .ok()?
            .join("overlay-position.json"),
    )
}
fn load(app: &AppHandle) -> Option<Saved> {
    serde_json::from_slice(&std::fs::read(position_file(app)?).ok()?).ok()
}
fn save(app: &AppHandle, saved: &Saved) {
    if let (Some(path), Ok(bytes)) = (position_file(app), serde_json::to_vec_pretty(saved)) {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, bytes);
    }
}

fn window(app: &AppHandle) -> Result<WebviewWindow, String> {
    if let Some(w) = app.get_webview_window(LABEL) {
        return Ok(w);
    }
    let w = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("/?view=overlay".into()))
        .title("Fob status bar")
        .inner_size(420.0, HEIGHT)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        // Not resizable on Windows: a resizable undecorated window gets a
        // sizing border from the hit-test, so with the mouse let in (Ctrl)
        // its top and bottom edges dragged the bar taller. GTK won't shrink
        // a fixed-size window below 200 px, so Linux keeps it resizable;
        // min = max (place) stops any resize there.
        .resizable(cfg!(target_os = "linux"))
        .maximizable(false)
        .minimizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .visible(false)
        .build()
        .map_err(|e| e.to_string())?;
    apply_ex_style(&w, false);
    Ok(w)
}

/// Clicking or dragging the bar never takes focus from the game or app
/// under it. On Windows we update `GWL_EXSTYLE` directly instead of going
/// through tao's `set_ignore_cursor_events`, which overwrites the style bits
/// and unconditionally calls `ShowWindow(SW_SHOW)`.
#[cfg(windows)]
fn apply_ex_style(w: &WebviewWindow, interactive: bool) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, SWP_FRAMECHANGED,
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WS_EX_APPWINDOW, WS_EX_LAYERED,
        WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
    };
    if let Ok(handle) = w.hwnd() {
        // tauri's HWND is another `windows` crate version's type.
        let hwnd = HWND(handle.0 as _);
        unsafe {
            let keep = (WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0 | WS_EX_TOPMOST.0) as isize;
            let clear = (WS_EX_APPWINDOW.0 | WS_EX_TRANSPARENT.0 | WS_EX_LAYERED.0) as isize;
            let mut style = (GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & !clear) | keep;
            if !interactive {
                style |= (WS_EX_TRANSPARENT.0 | WS_EX_LAYERED.0) as isize;
            }
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style);
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_NOZORDER | SWP_NOMOVE | SWP_NOSIZE | SWP_FRAMECHANGED | SWP_NOACTIVATE,
            );
        }
    }
}
#[cfg(not(windows))]
fn apply_ex_style(_: &WebviewWindow, _: bool) {}

#[cfg(windows)]
fn show_no_activate(w: &WebviewWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_SHOWNOACTIVATE};
    if let Ok(handle) = w.hwnd() {
        let hwnd = HWND(handle.0 as _);
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
    }
}
#[cfg(not(windows))]
fn show_no_activate(w: &WebviewWindow) {
    let _ = w.show();
}

#[cfg(windows)]
fn hide_window(w: &WebviewWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};
    if let Ok(handle) = w.hwnd() {
        let hwnd = HWND(handle.0 as _);
        unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
    }
}
#[cfg(not(windows))]
#[allow(dead_code)]
fn hide_window(w: &WebviewWindow) {
    let _ = w.hide();
}

/// Back to the top of the always-on-top windows, without taking focus. A
/// borderless game that is itself topmost goes above the bar each time it
/// is activated, and tao sends HWND_TOPMOST only when the flag changes, so
/// `set_always_on_top(true)` again would do nothing.
#[cfg(windows)]
fn raise(w: &WebviewWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE,
    };
    if let Ok(handle) = w.hwnd() {
        let hwnd = HWND(handle.0 as _);
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
        }
    }
}
#[cfg(not(windows))]
fn raise(_: &WebviewWindow) {}

fn place(app: &AppHandle, w: &WebviewWindow) {
    let (config, width, height) = match app.state::<Shared>().lock() {
        Ok(s) => (s.config.clone(), s.width.unwrap_or(420.0), s.height),
        Err(_) => return,
    };
    let (list, primary) = screens(w);
    let saved = match config.preset_position {
        PresetPosition::Saved(ref s) => Some(s.clone()),
        PresetPosition::Reset => None,
        PresetPosition::Legacy => load(app),
    };
    let scale = w.scale_factor().unwrap_or(1.0);
    let size = (
        (width * scale).round() as i32,
        (height.unwrap_or(HEIGHT) * scale).round() as i32,
    );
    let Some((r, _index, align)) = restore(saved.as_ref(), &list, primary, size, config.dock)
    else {
        return;
    };
    if let Ok(mut s) = app.state::<Shared>().lock() {
        s.own_move = Some(Instant::now());
        s.align = align;
    }
    let _ = app.emit_to(LABEL, "overlay-align", align);
    // One atomic SetWindowPos moves and resizes in a single frame, so a width
    // change never shows a stale position or a half-sized bar.
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER};
        if let Ok(handle) = w.hwnd() {
            let hwnd = HWND(handle.0 as _);
            unsafe {
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    r.x,
                    r.y,
                    r.w,
                    r.h,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
    }
    #[cfg(not(windows))]
    {
        // Min = max = the size: GTK keeps a fixed-size window at its first
        // size otherwise.
        let size = tauri::PhysicalSize::new(r.w as u32, r.h as u32);
        let _ = w.set_min_size(Some(size));
        let _ = w.set_max_size(Some(size));
        let _ = w.set_size(size);
        let _ = w.set_position(tauri::PhysicalPosition::new(r.x, r.y));
    }
}

fn set_interactive(app: &AppHandle, w: &WebviewWindow, on: bool) {
    let changed = app
        .state::<Shared>()
        .lock()
        .map(|mut s| std::mem::replace(&mut s.interactive, on) != on)
        .unwrap_or(false);
    if changed {
        #[cfg(windows)]
        apply_ex_style(w, on);
        #[cfg(not(windows))]
        let _ = w.set_ignore_cursor_events(!on);
        let _ = app.emit_to(LABEL, "overlay-interactive", on);
    }
}

/// Mirrors the hover-fade state to the page: the bar animates its opacity
/// between the configured value and nothing while the pointer is over it.
fn set_hover(app: &AppHandle, on: bool) {
    let changed = app
        .state::<Shared>()
        .lock()
        .map(|mut s| std::mem::replace(&mut s.hover, on) != on)
        .unwrap_or(false);
    if changed {
        let _ = app.emit_to(LABEL, "overlay-hover", on);
    }
}

#[cfg(windows)]
fn foreground_and_order(fob: &WebviewWindow) -> Option<(isize, bool)> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetTopWindow, GetWindow, IsWindowVisible, GW_HWNDNEXT,
    };
    let fob_hwnd = HWND(fob.hwnd().ok()?.0 as _);
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_invalid() || fg == fob_hwnd || !IsWindowVisible(fg).as_bool() {
            return None;
        }
        let mut cur = GetTopWindow(None).ok()?;
        let mut seen_fg = false;
        for _ in 0..8192 {
            if cur.is_invalid() {
                break;
            }
            if cur == fob_hwnd {
                return Some((fg.0 as isize, seen_fg));
            }
            if cur == fg {
                seen_fg = true;
            }
            cur = GetWindow(cur, GW_HWNDNEXT).ok().unwrap_or_default();
        }
        None
    }
}
#[cfg(not(windows))]
fn foreground_and_order(_: &WebviewWindow) -> Option<(isize, bool)> {
    None
}

#[cfg(windows)]
struct ForegroundHook {
    thread_id: u32,
    join: Option<std::thread::JoinHandle<()>>,
}

#[cfg(windows)]
impl ForegroundHook {
    fn start(tx: std::sync::mpsc::SyncSender<()>) -> Option<Self> {
        use std::cell::RefCell;
        use windows::Win32::Foundation::HWND;
        use windows::Win32::System::Threading::GetCurrentThreadId;
        use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
        use windows::Win32::UI::WindowsAndMessaging::{
            GetMessageW, PeekMessageW, EVENT_SYSTEM_FOREGROUND, MSG, PM_NOREMOVE,
            WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
        };

        thread_local! {
            static FG_TX: RefCell<Option<std::sync::mpsc::SyncSender<()>>> =
                const { RefCell::new(None) };
        }

        unsafe extern "system" fn on_foreground_event(
            _hook: HWINEVENTHOOK,
            _event: u32,
            _hwnd: HWND,
            _id_object: i32,
            _id_child: i32,
            _id_event_thread: u32,
            _event_time: u32,
        ) {
            FG_TX.with(|cell| {
                if let Some(tx) = cell.borrow().as_ref() {
                    let _ = tx.try_send(());
                }
            });
        }

        let (ready_tx, ready_rx) = std::sync::mpsc::sync_channel::<u32>(1);
        let join = std::thread::Builder::new()
            .name("fob-hud-fg".into())
            .spawn(move || unsafe {
                let mut msg = MSG::default();
                let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
                FG_TX.with(|cell| *cell.borrow_mut() = Some(tx));
                let hook = SetWinEventHook(
                    EVENT_SYSTEM_FOREGROUND,
                    EVENT_SYSTEM_FOREGROUND,
                    None,
                    Some(on_foreground_event),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                );
                if hook.is_invalid() {
                    FG_TX.with(|cell| *cell.borrow_mut() = None);
                    let _ = ready_tx.send(0);
                    return;
                }
                let _ = ready_tx.send(GetCurrentThreadId());
                while GetMessageW(&mut msg, None, 0, 0).0 > 0 {}
                let _ = UnhookWinEvent(hook);
                FG_TX.with(|cell| *cell.borrow_mut() = None);
            })
            .ok()?;
        let thread_id = ready_rx.recv().unwrap_or(0);
        if thread_id == 0 {
            let _ = join.join();
            return None;
        }
        Some(Self {
            thread_id,
            join: Some(join),
        })
    }
}

#[cfg(windows)]
impl Drop for ForegroundHook {
    fn drop(&mut self) {
        use windows::Win32::Foundation::{LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_QUIT};
        if self.thread_id != 0 {
            unsafe {
                let _ = PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

#[cfg(not(windows))]
struct ForegroundHook;

#[cfg(not(windows))]
impl ForegroundHook {
    fn start(_tx: std::sync::mpsc::SyncSender<()>) -> Option<Self> {
        None
    }
}

fn check_bounds_and_z_order(
    app: &AppHandle,
    w: &WebviewWindow,
    last_work: &mut Vec<Rect>,
    now_ms: u64,
) {
    let (list, _) = screens(w);
    let cur_work: Vec<Rect> = list.iter().map(|m| m.work).collect();
    let work_changed = cur_work != *last_work;
    let outside = w
        .outer_position()
        .ok()
        .zip(w.outer_size().ok())
        .is_some_and(|(p, s)| {
            let r = Rect {
                x: p.x,
                y: p.y,
                w: s.width as i32,
                h: s.height as i32,
            };
            !list.iter().any(|m| m.work.contains(r.center()))
        });
    if work_changed || outside {
        place(app, w);
        *last_work = cur_work;
    }
    if let Some((fg_hwnd, fob_below_fg)) = foreground_and_order(w) {
        let action = app
            .state::<Shared>()
            .lock()
            .map(|mut s| s.raise_guard.evaluate(fg_hwnd, fob_below_fg, now_ms))
            .unwrap_or(RaiseAction::None);
        if action == RaiseAction::Raise {
            raise(w);
        }
    }
}

pub fn sync(app: &AppHandle, automatic: bool) {
    // One at a time: an off that is still waiting for its window to go must
    // finish before an on looks for the window. Callers run sync on their
    // own threads, never on the event loop that carries the destroy out.
    let _turn = SYNC.lock();
    let Some(effective) = crate::preferences::overlay_preferences(app) else {
        return;
    };
    let show_all = app.state::<crate::state::ShowAll>().0;
    let config = Config::from_prefs_with_override(&effective, show_all);
    if let Ok(mut s) = app.state::<Shared>().lock() {
        if s.config.preset != config.preset {
            s.moved = None;
            s.own_move = Some(Instant::now());
        }
        s.config = config.clone();
    }
    crate::game_metrics::set_wanted(config.game_enabled);
    if automatic {
        if config.enabled {
            if let Some(w) = app.get_webview_window(LABEL) {
                place(app, &w);
            }
        }
        return;
    }
    crate::companion::set_overlay_checked(app, config.enabled);
    if !config.enabled {
        // Destroyed on desktop so a dead WebView renderer can recover when
        // toggled back on. While a game is in the foreground, only hide the
        // window with SW_HIDE to avoid destroying/rebuilding WebView2 mid-game.
        if let Some(w) = app.get_webview_window(LABEL) {
            #[cfg(windows)]
            if crate::game_metrics::is_game_foreground() {
                hide_window(&w);
                return;
            }
            let _ = w.destroy();
            // The destroy runs on the event loop; an on right after must not
            // find the dying window and show it.
            let start = Instant::now();
            while app.get_webview_window(LABEL).is_some() && start.elapsed() < GONE_WAIT {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        return;
    }
    let Ok(w) = window(app) else { return };
    place(app, &w);
    apply_ex_style(&w, false);
    show_no_activate(&w);
    raise(&w);
    // Reset the guard on explicit show and force a resend of the non-interactive
    // style after ShowWindow.
    if let Ok(mut s) = app.state::<Shared>().lock() {
        s.interactive = true;
        // The bar re-shows un-faded; the poll thread re-arms the hover fade.
        s.hover = false;
        s.raise_guard.reset();
    }
    set_interactive(app, &w, false);
    poll(app.clone());
}

fn poll(app: AppHandle) {
    if POLLING.swap(true, Ordering::SeqCst) {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("fob-hud".into())
        .spawn(move || {
            let start = Instant::now();
            let (fg_tx, fg_rx) = std::sync::mpsc::sync_channel::<()>(1);
            let _hook = ForegroundHook::start(fg_tx);
            let mut last_work: Vec<Rect> = app
                .get_webview_window(LABEL)
                .map(|w| screens(&w).0.into_iter().map(|m| m.work).collect())
                .unwrap_or_default();
            let mut tick = 0u32;
            let mut fg_event = false;
            loop {
                let Some(w) = app.get_webview_window(LABEL) else {
                    break;
                };
                let (config, last_raise_ms) = match app.state::<Shared>().lock() {
                    Ok(s) => (s.config.clone(), s.raise_guard.last_raise_ms),
                    Err(_) => break,
                };
                if !config.enabled || !w.is_visible().unwrap_or(false) {
                    break;
                }
                let ctrl = ctrl_down();
                let game = crate::game_metrics::is_game_foreground();
                set_interactive(&app, &w, interactive(config.locked, ctrl, game));
                // The bar is click-through, so only this thread can see the
                // pointer: fade it out of the way while the pointer is over,
                // unless Ctrl is held for dragging or a game is presenting.
                set_hover(&app, hover_fades(cursor_in_bar(&w), ctrl, game));
                let now_ms = start.elapsed().as_millis() as u64;
                let retry_due =
                    last_raise_ms.is_some_and(|t| now_ms.saturating_sub(t) >= RAISE_COOLDOWN_MS);
                tick += 1;
                if fg_event || retry_due || tick.is_multiple_of(40) {
                    check_bounds_and_z_order(&app, &w, &mut last_work, now_ms);
                }
                fg_event = fg_rx.recv_timeout(POLL).is_ok();
            }
            drop(_hook);
            POLLING.store(false, Ordering::SeqCst);
        });
}

#[cfg(windows)]
fn ctrl_down() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL};
    unsafe { GetAsyncKeyState(i32::from(VK_CONTROL.0)) < 0 }
}
#[cfg(not(windows))]
fn ctrl_down() -> bool {
    false
}

/// Whether the physical pointer sits inside the bar's window rect. The bar is
/// click-through, so the page never receives mouse events; only this poll can
/// answer. Off Windows there is no way to read the pointer here (the Ctrl
/// drag does not exist there either), so the bar simply never fades.
#[cfg(windows)]
fn cursor_in_bar(w: &WebviewWindow) -> bool {
    use windows::Win32::Foundation::{HWND, POINT, RECT};
    use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetWindowRect};
    let Ok(handle) = w.hwnd() else { return false };
    let hwnd = HWND(handle.0 as _);
    let mut cursor = POINT { x: 0, y: 0 };
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let ok = unsafe { GetCursorPos(&mut cursor).is_ok() && GetWindowRect(hwnd, &mut rect).is_ok() };
    ok && cursor.x >= rect.left
        && cursor.x < rect.right
        && cursor.y >= rect.top
        && cursor.y < rect.bottom
}
#[cfg(not(windows))]
fn cursor_in_bar(_: &WebviewWindow) -> bool {
    false
}

/// Whether the bar may take the mouse: unlocked, Ctrl held, and no game in
/// the foreground (a game reading Ctrl — crouch, hotkeys — must never lose
/// clicks to the bar).
fn interactive(locked: bool, ctrl: bool, game: bool) -> bool {
    !locked && ctrl && !game
}

/// Whether the bar fades out of the way: the pointer is over it, Ctrl is not
/// held, and no game is presenting. Ctrl is the drag modifier, and during a
/// game the readout is what the user watches; neither may vanish mid-use.
fn hover_fades(inside: bool, ctrl: bool, game: bool) -> bool {
    inside && !ctrl && !game
}

pub fn moved(app: &AppHandle) {
    let shared = app.state::<Shared>();
    let start = {
        let Ok(mut s) = shared.lock() else {
            return;
        };
        if s.own_move.is_some_and(|t| t.elapsed() < OWN_MOVE) {
            return;
        }
        s.moved = Some(Instant::now());
        !std::mem::replace(&mut s.saving, true)
    };
    if !start {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_millis(100));
            let still = app
                .state::<Shared>()
                .lock()
                .map(|s| s.moved.is_none_or(|t| t.elapsed() >= SETTLE))
                .unwrap_or(true);
            if still {
                break;
            }
        }
        let drag = app.state::<Shared>().lock().ok().and_then(|mut s| {
            s.saving = false;
            s.moved
                .take()
                .map(|_| (s.config.preset.clone(), s.own_move))
        });
        if let Some((preset, own_move)) = drag {
            finish_drag(&app, preset, own_move);
        }
    });
}

fn finish_drag(app: &AppHandle, active: String, own_move: Option<Instant>) {
    let Some(w) = app.get_webview_window(LABEL) else {
        return;
    };
    let (Ok(p), Ok(sz)) = (w.outer_position(), w.outer_size()) else {
        return;
    };
    let r = Rect {
        x: p.x,
        y: p.y,
        w: sz.width as i32,
        h: sz.height as i32,
    };
    let (list, _) = screens(&w);
    let Some(i) = screen_of(r, &list) else { return };
    let work = list[i].work;
    let scale = w.scale_factor().unwrap_or(1.0);
    let edge_snap = (SNAP * scale).round() as i32;
    let (r, dock) = snap(r, work, edge_snap);
    let align = classify_align(r, work, edge_snap);
    let saved = Saved {
        monitor: list[i].name.clone(),
        dx: r.x - work.x,
        dy: r.y - work.y,
        align: Some(align),
        anchor_x: Some(anchor_offset(r, work, align)),
    };
    if !app
        .state::<Shared>()
        .lock()
        .is_ok_and(|s| s.config.preset == active && s.own_move == own_move)
    {
        return;
    }
    if crate::preferences::is_saved_overlay_preset(app, &active) {
        save(app, &saved);
    }
    // Persist per preset so switching presets and back keeps the spot. The
    // patch carries only the active preset's dock + position: the native
    // merge now folds partial patches per field, so a concurrent settings
    // edit (height, metrics) can never be overwritten by this drag save.
    let mut profile = serde_json::Map::new();
    profile.insert(
        "dock".into(),
        serde_json::to_value(dock).unwrap_or(Value::Null),
    );
    profile.insert(
        "position".into(),
        serde_json::to_value(&saved).unwrap_or(Value::Null),
    );
    let mut presets = serde_json::Map::new();
    presets.insert(active.clone(), Value::Object(profile));
    let patch = serde_json::json!({
        "behavior": {
            "overlayDock": serde_json::to_value(dock).unwrap_or(Value::Null),
            "overlayPresets": Value::Object(presets),
        }
    });
    crate::preferences::save_overlay_drag(app, &active, patch);
}

pub fn toggle(app: &AppHandle) {
    let on = app
        .state::<Shared>()
        .lock()
        .map(|s| s.config.enabled)
        .unwrap_or(false);
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let patch = serde_json::json!({ "behavior": { "overlayEnabled": !on } });
        let _ = crate::preferences::apply_patch(&app, &patch);
    });
}

pub fn enabled(app: &AppHandle) -> bool {
    app.state::<Shared>()
        .lock()
        .map(|s| s.config.enabled)
        .unwrap_or(false)
}

#[tauri::command]
pub async fn overlay_interactive(app: AppHandle) -> bool {
    app.state::<Shared>().lock().is_ok_and(|s| s.interactive)
}

/// Whether the pointer currently sits over the bar with Ctrl up, so a freshly
/// mounted page can start in the right fade state instead of waiting for the
/// next change.
#[tauri::command]
pub async fn overlay_hover(app: AppHandle) -> bool {
    app.state::<Shared>().lock().is_ok_and(|s| s.hover)
}

/// The alignment zone the bar currently sits in (left/center/right), so the
/// frontend can justify its content the same way Rust places the window.
#[tauri::command]
pub async fn overlay_align(app: AppHandle) -> Align {
    app.state::<Shared>()
        .lock()
        .map(|s| s.align)
        .unwrap_or_default()
}

#[tauri::command]
pub async fn overlay_fit(app: AppHandle, width: f64, height: Option<f64>) -> Result<(), String> {
    if !(40.0..=4000.0).contains(&width) {
        return Err("width out of range".into());
    }
    let height = height.map(clamp_height);
    let w = app.get_webview_window(LABEL).ok_or("no status bar")?;
    if let Ok(mut s) = app.state::<Shared>().lock() {
        let width_same = s.width.is_some_and(|old| (old - width).abs() < 1.0);
        let height_same = match (s.height, height) {
            (Some(old), Some(new)) => (old - new).abs() < 1.0,
            (None, None) => true,
            _ => false,
        };
        if width_same && height_same {
            return Ok(());
        }
        s.width = Some(width.ceil());
        s.height = height;
    }
    place(&app, &w);
    Ok(())
}

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Reading {
    pub cpu: Option<f64>,
    pub cpu_temp: Option<f64>,
    pub cpu_voltage: Option<f64>,
    pub cpu_voltage_source: Option<crate::sampling::VoltageSource>,
    pub cpu_clock: Option<f64>,
    pub cpu_power: Option<f64>,
    pub throttle: Option<crate::sensors::ThrottleReport>,
    pub gpu: Option<f64>,
    pub gpu_temp: Option<f64>,
    pub ram_used: Option<u64>,
    pub ram_total: Option<u64>,
    pub vram_used: Option<u64>,
    pub vram_total: Option<u64>,
    pub disk_read: Option<u64>,
    pub disk_write: Option<u64>,
    pub net_rx: Option<u64>,
    pub net_tx: Option<u64>,
    pub gpu_power: Option<f64>,
    /// The game block's reading; `None` while the game block is off.
    pub game: Option<crate::game_metrics::GameReading>,
    pub paused: bool,
    pub history: Vec<crate::sampling::Sample>,
}

#[tauri::command]
pub async fn overlay_reading(app: AppHandle) -> Result<Reading, String> {
    let game_enabled = app
        .state::<Shared>()
        .lock()
        .map(|s| s.config.game_enabled)
        .unwrap_or(false);
    let snap = crate::sampling::read(app).await?;
    let f = &snap.frame;
    let last = snap.history.last();
    let gpu = f.gpus.iter().max_by_key(|g| g.memory_total.unwrap_or(0));
    Ok(Reading {
        cpu: last.and_then(|s| s.cpu),
        cpu_temp: last.and_then(|s| s.cpu_temp),
        cpu_voltage: last.and_then(|s| s.cpu_voltage),
        cpu_voltage_source: last.and_then(|s| s.cpu_voltage_source),
        cpu_clock: last.and_then(|s| s.cpu_clock),
        cpu_power: last.and_then(|s| s.cpu_power),
        throttle: f.extra.sensors.throttle.clone(),
        gpu: gpu.and_then(|g| g.utilization),
        gpu_temp: last
            .and_then(|s| s.gpu_temp)
            .or(gpu.and_then(|g| g.temperature)),
        ram_used: Some(f.stats.memory_used),
        ram_total: Some(f.stats.memory_total),
        vram_used: gpu.and_then(|g| g.memory_used),
        vram_total: gpu.and_then(|g| g.memory_total),
        disk_read: f.stats.disk_read_bytes,
        disk_write: f.stats.disk_write_bytes,
        net_rx: f.stats.network_rx_bytes,
        net_tx: f.stats.network_tx_bytes,
        gpu_power: gpu.and_then(|g| g.power_watts),
        // Read the newest pipe sample directly: the snapshot's refreshRate
        // cadence is slower than the bar's 1 s poll and the helper's 750 ms
        // push, and a copy made at snapshot time would lag the block.
        game: game_enabled.then(|| match crate::game_metrics::latest_sample() {
            Some(sample) => crate::game_metrics::reading(&sample, &f.processes),
            None => crate::game_metrics::GameReading {
                status: "helper_unavailable".into(),
                ..Default::default()
            },
        }),
        paused: snap.paused,
        history: snap.history.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const WORK: Rect = Rect {
        x: 0,
        y: 0,
        w: 1920,
        h: 1040,
    };
    #[test]
    fn height_clamps_to_the_slider_range() {
        assert_eq!(clamp_height(10.0), 28.0);
        assert_eq!(clamp_height(44.0), 44.0);
        assert_eq!(clamp_height(52.0), 52.0);
        assert_eq!(clamp_height(56.0), 56.0);
        assert_eq!(clamp_height(90.0), 56.0);
    }
    fn bar(x: i32, y: i32) -> Rect {
        Rect {
            x,
            y,
            w: 400,
            h: 26,
        }
    }
    fn screens() -> Vec<Screen> {
        vec![
            Screen {
                name: r"\\.\DISPLAY1".into(),
                work: WORK,
            },
            Screen {
                name: r"\\.\DISPLAY2".into(),
                work: Rect {
                    x: 1920,
                    y: 0,
                    w: 2560,
                    h: 1400,
                },
            },
        ]
    }

    #[test]
    fn a_drag_near_an_edge_snaps_to_it() {
        assert_eq!(snap(bar(300, 20), WORK, 24), (bar(300, 0), Dock::Top));
        assert_eq!(
            snap(bar(300, 1000), WORK, 24),
            (bar(300, 1014), Dock::Bottom)
        );
        assert_eq!(snap(bar(300, 500), WORK, 24), (bar(300, 500), Dock::Free));
    }

    #[test]
    fn a_drag_past_the_work_area_is_pulled_back_in() {
        assert_eq!(snap(bar(1800, -40), WORK, 24), (bar(1520, 0), Dock::Top));
        assert_eq!(snap(bar(-90, 2000), WORK, 24), (bar(0, 1014), Dock::Bottom));
        assert_eq!(
            clamp(
                Rect {
                    w: 3000,
                    ..bar(50, 50)
                },
                WORK
            )
            .x,
            0
        );
    }

    #[test]
    fn first_start_is_centred_at_the_top_of_the_primary_screen() {
        let (r, i, align) = restore(None, &screens(), 0, (400, 26), Dock::Top).unwrap();
        assert_eq!((r, i), (bar(760, 0), 0));
        assert_eq!(align, Align::Center);
    }

    #[test]
    fn the_saved_spot_comes_back_on_its_monitor() {
        let saved = Saved {
            monitor: r"\\.\DISPLAY2".into(),
            dx: 100,
            dy: 600,
            align: None,
            anchor_x: None,
        };
        let s = screens();
        let (r, i, _) = restore(Some(&saved), &s, 0, (400, 26), Dock::Free).unwrap();
        assert_eq!((r, i), (bar(2020, 600), 1));
        let (r, _, _) = restore(Some(&saved), &s, 0, (400, 26), Dock::Bottom).unwrap();
        assert_eq!(r, bar(2020, 1374));
    }

    #[test]
    fn a_missing_monitor_falls_back_to_the_primary_work_area() {
        let saved = Saved {
            monitor: r"\\.\DISPLAY3".into(),
            dx: 3000,
            dy: 900,
            align: None,
            anchor_x: None,
        };
        let (r, i, _) = restore(Some(&saved), &screens(), 0, (400, 26), Dock::Free).unwrap();
        assert_eq!(i, 0);
        assert!(r.x >= 0 && r.right() <= 1920 && r.y >= 0 && r.bottom() <= 1040);
        assert!(restore(None, &[], 0, (400, 26), Dock::Top).is_none());
    }

    #[test]
    fn classify_align_reads_the_three_zones() {
        assert_eq!(classify_align(bar(10, 0), WORK, 24), Align::Left);
        // Edge snap beats the centre test: flush left stays left.
        assert_eq!(classify_align(bar(0, 0), WORK, 24), Align::Left);
        assert_eq!(classify_align(bar(900, 0), WORK, 24), Align::Center);
        assert_eq!(classify_align(bar(1500, 0), WORK, 24), Align::Right);
        assert_eq!(classify_align(bar(1520, 0), WORK, 24), Align::Right);
        // A monitor at negative coordinates behaves the same.
        let neg = Rect {
            x: -1920,
            y: 0,
            w: 1920,
            h: 1040,
        };
        assert_eq!(classify_align(bar(-1910, 0), neg, 24), Align::Left);
        assert_eq!(classify_align(bar(-1000, 0), neg, 24), Align::Center);
        assert_eq!(classify_align(bar(-400, 0), neg, 24), Align::Right);
    }

    #[test]
    fn anchor_offsets_pin_the_right_edge_per_zone() {
        assert_eq!(anchor_offset(bar(100, 0), WORK, Align::Left), 100);
        assert_eq!(anchor_offset(bar(100, 0), WORK, Align::Center), 300);
        assert_eq!(anchor_offset(bar(1400, 0), WORK, Align::Right), 120);
    }

    #[test]
    fn width_changes_keep_the_anchored_edge_in_each_zone() {
        let saved = |align: Align, ax: i32| Saved {
            monitor: r"\\.\DISPLAY1".into(),
            dx: 0,
            dy: 0,
            align: Some(align),
            anchor_x: Some(ax),
        };
        let scr = screens();
        let (r, _, a) = restore(
            Some(&saved(Align::Left, 100)),
            &scr,
            0,
            (260, 26),
            Dock::Top,
        )
        .unwrap();
        assert_eq!(a, Align::Left);
        assert_eq!(r.x, 100);
        let (r, _, _) = restore(
            Some(&saved(Align::Left, 100)),
            &scr,
            0,
            (640, 26),
            Dock::Top,
        )
        .unwrap();
        assert_eq!(r.x, 100, "left edge stays");
        let (r1, _, _) = restore(
            Some(&saved(Align::Center, 960)),
            &scr,
            0,
            (260, 26),
            Dock::Top,
        )
        .unwrap();
        let (r2, _, _) = restore(
            Some(&saved(Align::Center, 960)),
            &scr,
            0,
            (640, 26),
            Dock::Top,
        )
        .unwrap();
        assert_eq!(r1.x + r1.w / 2, 960);
        assert_eq!(r2.x + r2.w / 2, 960, "centre stays");
        let (r1, _, _) = restore(
            Some(&saved(Align::Right, 120)),
            &scr,
            0,
            (260, 26),
            Dock::Top,
        )
        .unwrap();
        let (r2, _, _) = restore(
            Some(&saved(Align::Right, 120)),
            &scr,
            0,
            (640, 26),
            Dock::Top,
        )
        .unwrap();
        assert_eq!(r1.right(), 1800);
        assert_eq!(r2.right(), 1800, "right edge stays");
    }

    #[test]
    fn a_pre_anchor_save_keeps_its_spot_and_upgrades() {
        let saved = Saved {
            monitor: r"\\.\DISPLAY1".into(),
            dx: 100,
            dy: 0,
            align: None,
            anchor_x: None,
        };
        let (r, _, align) = restore(Some(&saved), &screens(), 0, (400, 26), Dock::Top).unwrap();
        assert_eq!(r.x, 100);
        assert_eq!(align, Align::Left);
    }

    #[test]
    fn repeated_partial_edits_never_lose_the_saved_preset_position() {
        let mut config: Value = serde_json::from_str(include_str!(
            "../../src/lib/definitions/default-config.json"
        ))
        .unwrap();
        let saved = Saved {
            monitor: r"\\.\DISPLAY1".into(),
            dx: 200,
            dy: 30,
            align: Some(Align::Right),
            anchor_x: Some(400),
        };
        // finish_drag writes the active preset's dock + position.
        crate::preferences::merge(
            &mut config,
            &serde_json::json!({ "behavior": { "overlayPresets": { "daily": {
                "dock": "top",
                "position": saved
            } } } }),
        );
        let screens = screens();
        let first = Config::from_prefs_with_override(&config, false);
        assert_eq!(first.preset_position, PresetPosition::Saved(saved.clone()));
        let (r0, _, align0) = restore(Some(&saved), &screens, 0, (400, 26), Dock::Top).unwrap();
        assert_eq!(align0, Align::Right);
        // Five consecutive edits that touch only height and metrics, exactly
        // the partial patches the settings page emits.
        for (height, metrics) in [
            (45, serde_json::json!(["cpu"])),
            (48, serde_json::json!(["cpu", "gpu"])),
            (32, serde_json::json!(["ram"])),
            (44, serde_json::json!(["net"])),
            (50, serde_json::json!(["cpu", "net"])),
        ] {
            crate::preferences::merge(
                &mut config,
                &serde_json::json!({ "behavior": {
                    "overlayHeight": height,
                    "overlayMetrics": metrics,
                    "overlayPresets": { "daily": { "height": height, "metrics": metrics } }
                } }),
            );
            let c = Config::from_prefs_with_override(&config, false);
            assert_eq!(
                c.preset_position,
                PresetPosition::Saved(saved.clone()),
                "height {height} edit kept the saved position"
            );
            let (r, _, align) = restore(
                match &c.preset_position {
                    PresetPosition::Saved(s) => Some(s),
                    _ => None,
                },
                &screens,
                0,
                (400, 26),
                Dock::Top,
            )
            .unwrap();
            assert_eq!(align, Align::Right);
            assert_eq!(
                (r.x, r.y),
                (r0.x, r0.y),
                "stable placement at height {height}"
            );
        }
    }
    #[test]
    fn an_oversized_bar_stays_inside_the_work_area() {
        let saved = Saved {
            monitor: r"\\.\DISPLAY1".into(),
            dx: 300,
            dy: 0,
            align: Some(Align::Right),
            anchor_x: Some(500),
        };
        let (r, _, _) = restore(Some(&saved), &screens(), 0, (3000, 26), Dock::Top).unwrap();
        assert_eq!(r.x, 0);
        let (r, _, _) = restore(None, &screens(), 0, (3000, 26), Dock::Top).unwrap();
        assert_eq!(r.x, 0);
    }

    #[test]
    fn the_screen_is_the_one_under_the_bar() {
        assert_eq!(screen_of(bar(2500, 300), &screens()), Some(1));
        assert_eq!(screen_of(bar(1700, 300), &screens()), Some(0));
        assert_eq!(screen_of(bar(1800, 300), &screens()), Some(1));
    }

    #[test]
    fn turning_the_bar_off_destroys_its_window() {
        let src = include_str!("overlay.rs");
        let sync = &src[src.find("pub fn sync(").unwrap()..src.find("fn poll(").unwrap()];
        let off = sync.split_once("if !config.enabled").unwrap().1;
        let off = off.split_once("let Ok(w) = window(app)").unwrap().0;
        assert!(off.contains("is_game_foreground()"), "{off}");
        assert!(off.contains("hide_window(&w);"), "{off}");
        assert!(off.contains("w.destroy()"), "{off}");
        assert!(!off.contains("w.hide()"), "{off}");
        // An on right after an off never gets the dying window back.
        assert!(off.contains("while app.get_webview_window(LABEL).is_some()"));
        assert!(sync.contains("SYNC.lock()"));
        assert!(!off.contains(".close()"));
        let hide = &src[src.find("fn hide_window(").unwrap()..src.find("fn raise(").unwrap()];
        assert!(hide.contains("SW_HIDE"), "{hide}");
    }

    #[test]
    fn the_bar_goes_back_on_top_while_shown() {
        let src = include_str!("overlay.rs");
        let sync = &src[src.find("pub fn sync(").unwrap()..src.find("fn poll(").unwrap()];
        assert!(
            sync.contains("apply_ex_style(&w, false);"),
            "sync must apply ex style before showing: {sync}"
        );
        let after =
            &sync[sync.find("show_no_activate(&w);").unwrap() + "show_no_activate(&w);".len()..];
        assert!(after.trim_start().starts_with("raise(&w);"), "{after}");
        assert!(
            !sync.contains("w.show()"),
            "sync must not use tao's w.show(): {sync}"
        );
        let show =
            &src[src.find("fn show_no_activate(").unwrap()..src.find("fn hide_window(").unwrap()];
        assert!(show.contains("SW_SHOWNOACTIVATE"), "{show}");
        let ex = &src
            [src.find("fn apply_ex_style(").unwrap()..src.find("fn show_no_activate(").unwrap()];
        assert!(
            ex.contains("WS_EX_NOACTIVATE")
                && ex.contains("WS_EX_TOOLWINDOW")
                && ex.contains("WS_EX_TOPMOST")
                && ex.contains("WS_EX_APPWINDOW")
                && ex.contains("WS_EX_TRANSPARENT")
                && ex.contains("WS_EX_LAYERED")
                && ex.contains("SWP_FRAMECHANGED"),
            "{ex}"
        );
        let interactive_fn = src[src.find("fn set_interactive(").unwrap()
            ..src.find("fn foreground_and_order(").unwrap()]
            .replace("\r\n", "\n");
        assert!(
            interactive_fn.contains("#[cfg(windows)]\n        apply_ex_style(w, on);"),
            "{interactive_fn}"
        );
        assert!(
            interactive_fn
                .contains("#[cfg(not(windows))]\n        let _ = w.set_ignore_cursor_events(!on);"),
            "{interactive_fn}"
        );
        let raise = &src[src.find("fn raise(").unwrap()..src.find("fn place(").unwrap()];
        assert!(raise.contains("HWND_TOPMOST") && raise.contains("SWP_NOACTIVATE"));
    }

    #[test]
    fn settings_read_with_safe_defaults() {
        let empty = serde_json::json!({ "behavior": {} });
        let c = Config::from_prefs_with_override(&empty, false);
        assert_eq!(c, Config::default());
        assert!(!c.enabled);
        assert!(!Config::from_prefs_with_override(&empty, false).enabled);
        assert!(Config::from_prefs_with_override(&empty, true).enabled);
        let c = Config::from_prefs_with_override(
            &serde_json::json!({ "behavior": {
            "overlayEnabled": true, "overlayDock": "bottom", "overlayLocked": true } }),
            false,
        );
        assert_eq!(
            c,
            Config {
                enabled: true,
                dock: Dock::Bottom,
                locked: true,
                game_enabled: false,
                preset: "daily".into(),
                preset_position: PresetPosition::Legacy,
            }
        );
        // The game pipe follows the game block, not any single sub-metric.
        let c = Config::from_prefs_with_override(
            &serde_json::json!({ "behavior": {
                "overlayEnabled": true, "overlayBlocks": ["cpu", "game"] } }),
            false,
        );
        assert!(c.game_enabled);
        let c = Config::from_prefs_with_override(
            &serde_json::json!({ "behavior": {
                "overlayEnabled": true, "overlayBlocks": ["cpu"] } }),
            false,
        );
        assert!(!c.game_enabled);
        // Bar off: no tracing even if the block list still names the game.
        let c = Config::from_prefs_with_override(
            &serde_json::json!({ "behavior": { "overlayBlocks": ["game"] } }),
            false,
        );
        assert!(!c.enabled && !c.game_enabled);
        let c = Config::from_prefs_with_override(
            &serde_json::json!({ "behavior": { "overlayUnlocked": true } }),
            false,
        );
        assert!(!c.locked);
        let c = Config::from_prefs_with_override(
            &serde_json::json!({ "behavior": { "overlayDock": "left" } }),
            false,
        );
        assert_eq!(c.dock, Dock::Top);
    }

    #[test]
    fn a_game_in_front_keeps_the_bar_out_of_the_mouse() {
        // Ctrl-drag needs the bar unlocked and no game presenting.
        assert!(interactive(false, true, false));
        // A game reading Ctrl (crouch, hotkeys) must never lose clicks.
        assert!(!interactive(false, true, true));
        assert!(!interactive(true, true, false));
        assert!(!interactive(false, false, false));
    }

    #[test]
    fn the_bar_fades_only_when_the_pointer_is_on_it_and_ctrl_and_games_are_up() {
        assert!(hover_fades(true, false, false));
        // Ctrl means the user is about to drag: the bar must stay visible.
        assert!(!hover_fades(true, true, false));
        // A game in front keeps the bar as a stable readout.
        assert!(!hover_fades(true, false, true));
        assert!(!hover_fades(false, false, false));
        assert!(!hover_fades(false, true, true));
    }

    #[test]
    fn raise_guard_zero_writes_when_above_foreground() {
        let mut guard = RaiseGuard::default();
        assert_eq!(guard.evaluate(0x100, false, 1000), RaiseAction::None);
        assert_eq!(guard.evaluate(0x100, false, 5000), RaiseAction::None);
        assert_eq!(guard.failures, 0);
        assert_eq!(guard.last_raise_ms, None);
    }

    #[test]
    fn raise_guard_raises_once_immediately_and_respects_cooldown() {
        let mut guard = RaiseGuard::default();
        assert_eq!(guard.evaluate(0x100, true, 1000), RaiseAction::Raise);
        assert_eq!(guard.evaluate(0x100, true, 1100), RaiseAction::None);
        assert_eq!(guard.evaluate(0x100, true, 1349), RaiseAction::None);
        assert_eq!(guard.evaluate(0x100, true, 1350), RaiseAction::Raise);
    }

    #[test]
    fn raise_guard_clears_failures_after_staying_on_top() {
        let mut guard = RaiseGuard::default();
        assert_eq!(guard.evaluate(0x100, true, 1000), RaiseAction::Raise);
        assert_eq!(guard.evaluate(0x100, true, 1400), RaiseAction::Raise);
        assert_eq!(guard.failures, 1);
        assert_eq!(guard.evaluate(0x100, false, 1500), RaiseAction::None);
        assert_eq!(guard.failures, 0);
        assert_eq!(guard.last_raise_ms, None);
        // Dropping below again after a clean stay raises immediately.
        assert_eq!(guard.evaluate(0x100, true, 2000), RaiseAction::Raise);
    }

    #[test]
    fn raise_guard_backs_off_after_two_failures_until_foreground_changes() {
        let mut guard = RaiseGuard::default();
        assert_eq!(guard.evaluate(0x100, true, 1000), RaiseAction::Raise);
        assert_eq!(guard.evaluate(0x100, true, 1400), RaiseAction::Raise);
        assert_eq!(guard.evaluate(0x100, true, 1800), RaiseAction::None);
        assert_eq!(guard.failures, RAISE_MAX_FAILURES);
        assert_eq!(guard.evaluate(0x100, true, 10_000), RaiseAction::None);
        // Alt+Tab away and back resets the backoff.
        assert_eq!(guard.evaluate(0x200, false, 10_100), RaiseAction::None);
        assert_eq!(guard.evaluate(0x100, true, 10_200), RaiseAction::Raise);
        assert_eq!(guard.failures, 0);
    }

    #[test]
    fn the_poll_loop_stays_out_of_a_games_way() {
        let src = include_str!("overlay.rs");
        let poll = &src[src.find("fn poll(").unwrap()..src.find("fn ctrl_down(").unwrap()];
        assert!(poll.contains("crate::game_metrics::is_game_foreground()"));
        assert!(!poll.contains("exclusive_fullscreen()"));
        assert!(poll.contains("ForegroundHook::start"));
        assert!(poll.contains("check_bounds_and_z_order"));
        let check = &src
            [src.find("fn check_bounds_and_z_order(").unwrap()..src.find("pub fn sync(").unwrap()];
        assert!(check.contains("raise_guard.evaluate("), "{check}");
        assert!(check.contains("RaiseAction::Raise"), "{check}");
        assert!(!check.contains("exclusive_fullscreen()"), "{check}");
    }
}
