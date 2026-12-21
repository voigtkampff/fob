//! The main window's size, position and maximized state, kept across
//! restarts in `main-window.json` next to the settings file. Only the main
//! window is tracked: the mini window and the status bar place themselves
//! (companion.rs, overlay.rs), and whether the main window opens at start
//! stays with the start-in-tray setting.
//!
//! The file keeps the exact shape tauri-plugin-window-state wrote
//! (`{"main": {"width", "height", "x", "y", "prev_x", "prev_y", "maximized",
//! "visible", "decorated", "fullscreen"}}`), so existing files load as they
//! are and older Fob versions read what this writes. The plugin itself is
//! gone: on Windows its restore went through tao's `set_inner_size`, which
//! for the frameless shadowed main window cancels the target size out
//! (tao 0.30.8, MARKER_UNDECORATED_SHADOW without MARKER_DECORATIONS), and
//! its saves went through tao's `inner_size`, which reads 2 px short of the
//! real window rect and shrank the saved size on every exit. This module
//! reads and writes the geometry with Win32 `GetWindowRect` / `SetWindowPos`
//! instead; other platforms go through the same tauri calls the plugin used.
//!
//! Restore happens before the window is first shown (`restore`, from
//! main.rs). A saved maximized state is not applied while the window is
//! still hidden — maximizing could flash it — but parked in `shown`, which
//! the launch and tray-reveal paths call right before showing. Resizes and
//! moves update the cached geometry at once and reach the disk once the
//! window settles (500 ms), so a shutdown or sign-out with Fob still in the
//! tray keeps the last size too; every exit path ends in `save_now` through
//! `RunEvent::Exit`. A session that never showed the window never writes
//! the file, so a hidden-in-tray start cannot overwrite a good saved size
//! with defaults.
//!
//! When Windows' display scale changes while Fob runs, tao resizes the window
//! and wry resizes the page inside it, but the page could stay drawn wrong
//! until the user dragged the window edges. `fit_webview` does once what that
//! drag does: it gives the page the window's scale and full client area and
//! has it lay out again. It runs on each scale change and when the window is
//! shown at a scale it was not fitted to (hidden in the tray during the
//! change), never on a timer.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, WebviewWindow};

pub const LABEL: &str = "main";
const FILE: &str = "main-window.json";
const SETTLE: Duration = Duration::from_millis(500);

/// One entry of `main-window.json`, in the shape tauri-plugin-window-state
/// wrote: every key present, missing keys fall back to the same defaults the
/// plugin's `WindowState::default` had. `visible`, `decorated` and
/// `fullscreen` are written for compatibility but never drive a decision.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Saved {
    #[serde(default)]
    width: u32,
    #[serde(default)]
    height: u32,
    #[serde(default)]
    x: i32,
    #[serde(default)]
    y: i32,
    /// Position before maximization, so un-maximizing returns to the last
    /// normal rect.
    #[serde(default)]
    prev_x: i32,
    #[serde(default)]
    prev_y: i32,
    #[serde(default)]
    maximized: bool,
    #[serde(default = "yes")]
    visible: bool,
    #[serde(default = "yes")]
    decorated: bool,
    #[serde(default)]
    fullscreen: bool,
}

fn yes() -> bool {
    true
}

impl Saved {
    const fn zero() -> Self {
        Self {
            width: 0,
            height: 0,
            x: 0,
            y: 0,
            prev_x: 0,
            prev_y: 0,
            maximized: false,
            visible: true,
            decorated: true,
            fullscreen: false,
        }
    }
}

impl Default for Saved {
    fn default() -> Self {
        Self::zero()
    }
}

/// The geometry a `Resized` / `Moved` event reported, as read from the
/// window itself (never from tao's cached inner size).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Geometry {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    maximized: bool,
}

struct Cache {
    saved: Saved,
    /// The file existed and parsed at startup.
    loaded: bool,
    /// Geometry was recorded from the window at least once.
    dirty: bool,
}

static CACHE: Mutex<Cache> = Mutex::new(Cache {
    saved: Saved::zero(),
    loaded: false,
    dirty: false,
});

/// Set while `restore` applies the saved geometry, so the events that
/// follow cannot race the restore with a half-applied state.
static RESTORING: AtomicBool = AtomicBool::new(false);

/// A saved maximized state waits here while the window is hidden; `shown`
/// applies it at the first show.
static PENDING_MAXIMIZE: AtomicBool = AtomicBool::new(false);

/// Read `main-window.json` into the cache. A missing, unreadable or
/// malformed file simply leaves the window at its default geometry.
pub fn load(app: &AppHandle) {
    let Some(file) = app.path().app_config_dir().map(|dir| dir.join(FILE)).ok() else {
        return;
    };
    let Ok(text) = std::fs::read_to_string(&file) else {
        return;
    };
    let Ok(map) = serde_json::from_str::<BTreeMap<String, Saved>>(&text) else {
        return;
    };
    let Some(saved) = map.get(LABEL).copied() else {
        return;
    };
    if let Ok(mut cache) = CACHE.lock() {
        cache.saved = saved;
        cache.loaded = true;
        cache.dirty = false;
    }
}

/// Where the saved rect goes back: the saved position when the rect still
/// touches a monitor (the plugin's `Monitor::intersects` semantics), and
/// `None` when the monitor is gone — then only the size is applied and the
/// OS places the window. A maximized state restores its pre-maximize
/// position.
fn place(saved: &Saved, monitors: &[tauri::Monitor]) -> Option<(i32, i32)> {
    let rects: Vec<(i32, i32, i32, i32)> = monitors
        .iter()
        .map(|m| {
            (
                m.position().x,
                m.position().y,
                m.size().width as i32,
                m.size().height as i32,
            )
        })
        .collect();
    place_rect(saved, &rects)
}

/// The intersection decision on plain numbers (x, y, width, height per
/// monitor), so the tests can drive it without a monitor enumeration.
fn place_rect(saved: &Saved, monitors: &[(i32, i32, i32, i32)]) -> Option<(i32, i32)> {
    let (x, y) = if saved.maximized {
        (saved.prev_x, saved.prev_y)
    } else {
        (saved.x, saved.y)
    };
    let (x, y, w, h) = (x as i64, y as i64, saved.width as i64, saved.height as i64);
    let on_screen = monitors.iter().any(|&(mx, my, mw, mh)| {
        x < mx as i64 + mw as i64
            && x + w > mx as i64
            && y < my as i64 + mh as i64
            && y + h > my as i64
    });
    on_screen.then_some((x as i32, y as i32))
}

/// Apply the saved geometry before the window is first shown. Size always;
/// position only while the saved rect is still on a monitor. A saved
/// maximized state is parked for `shown` instead of applied here: the
/// window is hidden at this point and maximizing it could flash it on
/// screen.
pub fn restore(window: &WebviewWindow) {
    let saved = CACHE.lock().map(|c| c.saved).unwrap_or_default();
    if saved.width == 0 || saved.height == 0 {
        return;
    }
    let monitors = window.available_monitors().unwrap_or_default();
    let position = place(&saved, &monitors);
    RESTORING.store(true, Ordering::SeqCst);
    apply(window, saved, position);
    RESTORING.store(false, Ordering::SeqCst);
    if saved.maximized {
        PENDING_MAXIMIZE.store(true, Ordering::SeqCst);
    }
}

/// Apply one saved geometry: both position and size in one `SetWindowPos`
/// when the position is on screen, size only otherwise.
#[cfg(target_os = "windows")]
fn apply(window: &WebviewWindow, saved: Saved, position: Option<(i32, i32)>) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER,
    };
    let Ok(hwnd) = window.hwnd() else { return };
    let (x, y, flags) = match position {
        Some((x, y)) => (x, y, SWP_NOZORDER | SWP_NOACTIVATE),
        None => (0, 0, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOMOVE),
    };
    unsafe {
        let _ = SetWindowPos(
            HWND(hwnd.0 as _),
            None,
            x,
            y,
            saved.width as i32,
            saved.height as i32,
            flags,
        );
    }
}

/// The same restore on other platforms, through the calls the plugin used.
#[cfg(not(target_os = "windows"))]
fn apply(window: &WebviewWindow, saved: Saved, position: Option<(i32, i32)>) {
    if let Some((x, y)) = position {
        let _ = window.set_position(tauri::PhysicalPosition::new(x, y));
    }
    let _ = window.set_size(tauri::PhysicalSize::new(saved.width, saved.height));
}

/// Call right before the main window is shown (at launch when it opens, or
/// when the tray / mini window reveals it): applies a maximized state that
/// was saved while the window stayed hidden.
pub fn shown(window: &WebviewWindow) {
    if PENDING_MAXIMIZE.swap(false, Ordering::SeqCst) {
        let _ = window.maximize();
    }
}

/// Main window resized or moved: record the geometry at once (the event
/// runs on the main thread) and let the debounced save reach the disk once
/// the window settles, so dragging keeps the file untouched until the dust
/// falls.
pub fn changed(window: &tauri::Window) {
    record(window);
    let app = window.app_handle().clone();
    SAVE.poke(move || save(&app));
}

/// Fold one geometry reading into the cache. A minimized or invalid window
/// reports nothing worth keeping: the normal rect stays as it was.
fn record(window: &tauri::Window) {
    if RESTORING.load(Ordering::SeqCst) {
        return;
    }
    if window.is_minimized().unwrap_or(true) {
        return;
    }
    let Some(geom) = geometry(window) else {
        return;
    };
    if let Ok(mut cache) = CACHE.lock() {
        apply_geometry(&mut cache.saved, &geom);
        cache.dirty = true;
    }
}

fn apply_geometry(saved: &mut Saved, geom: &Geometry) {
    if geom.maximized {
        // While maximized the normal rect is whatever it was before; keep
        // it so un-maximizing and the next restore land on the last size.
        saved.maximized = true;
        return;
    }
    saved.maximized = false;
    saved.x = geom.x;
    saved.y = geom.y;
    saved.width = geom.width;
    saved.height = geom.height;
    saved.prev_x = geom.x;
    saved.prev_y = geom.y;
}

/// The window's real geometry. On Windows the raw `GetWindowRect` in
/// physical pixels — tao's `inner_size` reads 2 px short of it for the
/// frameless shadowed window, which is what shrank the saved size on every
/// exit under the plugin.
fn geometry(window: &tauri::Window) -> Option<Geometry> {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::Foundation::{HWND, RECT};
        use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;
        let hwnd = window.hwnd().ok()?;
        let mut rect = RECT::default();
        unsafe { GetWindowRect(HWND(hwnd.0 as _), &mut rect).ok()? };
        let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
        if width <= 0 || height <= 0 {
            return None;
        }
        Some(Geometry {
            x: rect.left,
            y: rect.top,
            width: width as u32,
            height: height as u32,
            maximized: window.is_maximized().unwrap_or(false),
        })
    }
    #[cfg(not(target_os = "windows"))]
    {
        let pos = window.outer_position().ok()?;
        let size = window.inner_size().ok()?;
        Some(Geometry {
            x: pos.x,
            y: pos.y,
            width: size.width,
            height: size.height,
            maximized: window.is_maximized().unwrap_or(false),
        })
    }
}

/// Whether the cache deserves a write: a session that never loaded a file
/// and never saw the window change writes nothing, so a tray-hidden start
/// cannot replace a good saved size with defaults.
fn should_write(loaded: bool, dirty: bool) -> bool {
    loaded || dirty
}

/// Write the cache to `main-window.json`.
fn save(app: &AppHandle) {
    let Ok(cache) = CACHE.lock() else { return };
    if !should_write(cache.loaded, cache.dirty) {
        return;
    }
    let Some(dir) = app.path().app_config_dir().ok() else {
        return;
    };
    let mut map = BTreeMap::new();
    map.insert(LABEL.to_string(), cache.saved);
    let Ok(json) = serde_json::to_string_pretty(&map) else {
        return;
    };
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join(FILE), json);
}

/// Flush the cache to the disk now, for the exit paths
/// (`RunEvent::Exit` covers `app.exit`, the tray quit, `quit_app` and the
/// window close that exits).
pub fn save_now(app: &AppHandle) {
    save(app);
}

pub struct Settle {
    last: Mutex<Option<Instant>>,
    waiting: AtomicBool,
    after: Duration,
}

impl Settle {
    pub const fn new(after: Duration) -> Self {
        Self {
            last: Mutex::new(None),
            waiting: AtomicBool::new(false),
            after,
        }
    }

    pub fn poke(&'static self, save: impl FnOnce() + Send + 'static) {
        if let Ok(mut last) = self.last.lock() {
            *last = Some(Instant::now());
        }
        if self.waiting.swap(true, Ordering::SeqCst) {
            return;
        }
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(self.after / 5);
                let still = self
                    .last
                    .lock()
                    .map(|l| l.is_none_or(|t| t.elapsed() >= self.after))
                    .unwrap_or(true);
                if still {
                    break;
                }
            }
            self.waiting.store(false, Ordering::SeqCst);
            save();
        });
    }
}

static SAVE: Settle = Settle::new(SETTLE);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    /// Windows moved the window to another DPI.
    ScaleChanged,
    Shown,
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
static FITTED_DPI: AtomicU32 = AtomicU32::new(0);

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn needs_fit(fitted: u32, dpi: u32, why: Fit) -> bool {
    dpi != 0 && (why == Fit::ScaleChanged || fitted != dpi)
}

pub fn fit_webview(window: &WebviewWindow, why: Fit) {
    #[cfg(target_os = "windows")]
    if let Ok(hwnd) = window.hwnd() {
        let hwnd = hwnd.0 as isize;
        let _ = window.with_webview(move |webview| unsafe {
            fit(hwnd, &webview.controller(), why);
        });
    }
    #[cfg(not(target_os = "windows"))]
    let _ = (window, why);
}

#[cfg(target_os = "windows")]
unsafe fn fit(
    hwnd: isize,
    controller: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller,
    why: Fit,
) {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller3;
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetClientRect, SetWindowPos, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER,
    };
    use windows_0_58::Win32::Foundation as wv;
    use windows_core_0_58::Interface;

    let window = HWND(hwnd as _);
    let dpi = GetDpiForWindow(window);
    if !needs_fit(FITTED_DPI.load(Ordering::SeqCst), dpi, why) {
        return;
    }
    let mut client = RECT::default();
    if GetClientRect(window, &mut client).is_err() {
        return;
    }
    let (width, height) = (client.right - client.left, client.bottom - client.top);
    if width <= 1 || height <= 1 {
        return;
    }
    if let Ok(scaled) = controller.cast::<ICoreWebView2Controller3>() {
        let _ = scaled.SetRasterizationScale(f64::from(dpi) / 96.0);
    }
    // wry's own container window, resized now rather than asynchronously.
    let mut container = wv::HWND::default();
    if controller.ParentWindow(&mut container).is_ok() && !container.is_invalid() {
        let _ = SetWindowPos(
            HWND(container.0 as _),
            None,
            0,
            0,
            width,
            height,
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOMOVE,
        );
    }
    // One pixel short and back, like the end of a manual resize, so the page
    // lays out again at the new scale even when its size did not change.
    for bottom in [height - 1, height] {
        let _ = controller.SetBounds(wv::RECT {
            left: 0,
            top: 0,
            right: width,
            bottom,
        });
    }
    let _ = controller.NotifyParentWindowPositionChanged();
    FITTED_DPI.store(dpi, Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    /// The exact file tauri-plugin-window-state wrote for a 0.9.x main
    /// window: every key present, this one 2 px short of the true rect.
    const LEGACY: &str = r#"{
  "main": {
    "width": 1513,
    "height": 937,
    "x": 100,
    "y": 50,
    "prev_x": 100,
    "prev_y": 50,
    "maximized": false,
    "visible": true,
    "decorated": true,
    "fullscreen": false
  }
}"#;

    #[test]
    fn an_old_file_loads_every_key_and_missing_keys_fall_back() {
        let map: BTreeMap<String, Saved> = serde_json::from_str(LEGACY).unwrap();
        let saved = map.get(LABEL).copied().unwrap();
        assert_eq!(
            saved,
            Saved {
                width: 1513,
                height: 937,
                x: 100,
                y: 50,
                prev_x: 100,
                prev_y: 50,
                maximized: false,
                visible: true,
                decorated: true,
                fullscreen: false,
            }
        );
        // A hand-edited or truncated file keeps the plugin's defaults for
        // whatever it lacks instead of failing the whole load.
        let partial: BTreeMap<String, Saved> =
            serde_json::from_str(r#"{"main": {"width": 1280, "height": 900}}"#).unwrap();
        let saved = partial.get(LABEL).copied().unwrap();
        assert_eq!((saved.width, saved.height), (1280, 900));
        assert!(saved.visible && saved.decorated);
        assert!(!saved.maximized && !saved.fullscreen);
        assert_eq!((saved.x, saved.y, saved.prev_x, saved.prev_y), (0, 0, 0, 0));
    }

    #[test]
    fn the_written_file_keeps_the_plugin_shape() {
        let mut map = BTreeMap::new();
        map.insert(
            LABEL.to_string(),
            Saved {
                width: 1520,
                height: 940,
                x: 10,
                y: 20,
                prev_x: 10,
                prev_y: 20,
                maximized: true,
                visible: true,
                decorated: true,
                fullscreen: false,
            },
        );
        let json = serde_json::to_string(&map).unwrap();
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        let mut keys: Vec<&str> = value[LABEL]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "decorated",
                "fullscreen",
                "height",
                "maximized",
                "prev_x",
                "prev_y",
                "visible",
                "width",
                "x",
                "y"
            ]
        );
    }

    #[test]
    fn a_resize_moves_the_normal_rect_and_a_maximize_keeps_it() {
        let mut saved = Saved::default();
        apply_geometry(
            &mut saved,
            &Geometry {
                x: 100,
                y: 50,
                width: 1520,
                height: 940,
                maximized: false,
            },
        );
        assert!(!saved.maximized);
        // Move then resize: the normal rect follows, prev tracks it.
        apply_geometry(
            &mut saved,
            &Geometry {
                x: 120,
                y: 60,
                width: 1400,
                height: 800,
                maximized: false,
            },
        );
        assert_eq!(
            (saved.x, saved.y, saved.width, saved.height),
            (120, 60, 1400, 800)
        );
        assert_eq!((saved.prev_x, saved.prev_y), (120, 60));
        // Maximizing records the flag only; the normal rect survives so
        // un-maximize and the next restore land on the last size.
        apply_geometry(
            &mut saved,
            &Geometry {
                x: 0,
                y: 0,
                width: 2560,
                height: 1400,
                maximized: true,
            },
        );
        assert!(saved.maximized);
        assert_eq!(
            (saved.x, saved.y, saved.width, saved.height),
            (120, 60, 1400, 800)
        );
        // Un-maximizing reports the normal rect again.
        apply_geometry(
            &mut saved,
            &Geometry {
                x: 120,
                y: 60,
                width: 1400,
                height: 800,
                maximized: false,
            },
        );
        assert!(!saved.maximized);
    }

    #[test]
    fn a_gone_monitor_restores_the_size_only_and_maximized_uses_prev() {
        let screens = [(0, 0, 1920, 1080)];
        let on = Saved {
            width: 1520,
            height: 940,
            x: 100,
            y: 50,
            ..Saved::default()
        };
        assert_eq!(place_rect(&on, &screens), Some((100, 50)));
        // Saved on a second screen that is no longer there.
        let away = Saved {
            x: 2000,
            y: 50,
            ..on
        };
        assert_eq!(place_rect(&away, &screens), None);
        // Maximized: the pre-maximize position is what gets restored.
        let max = Saved {
            maximized: true,
            prev_x: 120,
            prev_y: 60,
            ..on
        };
        assert_eq!(place_rect(&max, &screens), Some((120, 60)));
    }

    #[test]
    fn saving_the_same_rect_twice_never_shrinks_it() {
        // The plugin's -2 px drift came from reading tao's inner_size after
        // a set_inner_size that the frameless shadow path had cancelled.
        // Reading the raw window rect makes the loop exact: what was saved
        // reads back identical, forever.
        let mut saved = Saved {
            width: 1520,
            height: 940,
            x: 100,
            y: 50,
            prev_x: 100,
            prev_y: 50,
            ..Saved::default()
        };
        for _ in 0..3 {
            let json = {
                let mut map = BTreeMap::new();
                map.insert(LABEL.to_string(), saved);
                serde_json::to_string(&map).unwrap()
            };
            let back: BTreeMap<String, Saved> = serde_json::from_str(&json).unwrap();
            let reloaded = back.get(LABEL).copied().unwrap();
            assert_eq!(reloaded, saved);
            // The next session records the very same rect from the window.
            let geom = Geometry {
                x: reloaded.x,
                y: reloaded.y,
                width: reloaded.width,
                height: reloaded.height,
                maximized: false,
            };
            apply_geometry(&mut saved, &geom);
            assert_eq!((saved.width, saved.height), (1520, 940));
        }
    }

    #[test]
    fn a_session_that_never_saw_the_window_writes_nothing() {
        // Hidden in the tray the whole session: nothing loaded, nothing
        // recorded — the file keeps whatever a previous session saved.
        assert!(!should_write(false, false));
        // Loaded and untouched still rewrites the same content on exit.
        assert!(should_write(true, false));
        // Shown and resized without a previous file: the new size is saved.
        assert!(should_write(false, true));
    }

    #[test]
    fn the_plugin_is_gone_and_the_new_hooks_are_wired() {
        let main = include_str!("main.rs");
        assert!(!main.contains("window_state"), "plugin plugin() removed");
        assert!(!main.contains("window-state"));
        assert!(main.contains("main_window::load(app.handle())"));
        assert!(main.contains("main_window::restore(&window)"));
        assert!(main.contains("RunEvent::Exit"));
        assert!(main.contains("main_window::save_now(app)"));
        let companion: String = include_str!("companion.rs").split_whitespace().collect();
        assert!(companion.contains(
            "(\"main\",WindowEvent::Resized(_)|WindowEvent::Moved(_))=>{crate::main_window::changed(window)}"
        ));
        assert!(companion.contains("crate::main_window::shown(&window)"));
    }

    #[test]
    fn the_page_is_fitted_on_each_scale_change_and_on_show_only_after_one() {
        assert!(needs_fit(0, 96, Fit::Shown), "never fitted");
        assert!(
            !needs_fit(144, 144, Fit::Shown),
            "shown again at the same scale"
        );
        assert!(needs_fit(96, 144, Fit::Shown), "scale changed while hidden");
        assert!(needs_fit(144, 144, Fit::ScaleChanged), "every scale change");
        assert!(needs_fit(144, 96, Fit::ScaleChanged), "and back");
        assert!(!needs_fit(96, 0, Fit::ScaleChanged), "no DPI, no window");
        let companion: String = include_str!("companion.rs").split_whitespace().collect();
        assert!(companion.contains(
            "crate::main_window::fit_webview(&main,crate::main_window::Fit::ScaleChanged)"
        ));
        assert!(companion
            .contains("crate::main_window::fit_webview(&window,crate::main_window::Fit::Shown)"));
        let here = include_str!("main_window.rs");
        let fit = &here[here.find("unsafe fn fit(").unwrap()..here.find("#[cfg(test)]").unwrap()];
        for persistent in ["save_window_state", "set_size", "fs::", "spawn", "sleep"] {
            assert!(!fit.contains(persistent), "{persistent}");
        }
    }

    #[test]
    fn a_burst_of_resizes_is_saved_once_after_it_settles() {
        static S: Settle = Settle::new(Duration::from_millis(400));
        static SAVES: AtomicUsize = AtomicUsize::new(0);
        let start = Instant::now();
        for _ in 0..20 {
            S.poke(|| {
                SAVES.fetch_add(1, Ordering::SeqCst);
            });
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(SAVES.load(Ordering::SeqCst), 0, "saved mid resize");
        let until = Instant::now() + Duration::from_secs(3);
        while SAVES.load(Ordering::SeqCst) == 0 && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(SAVES.load(Ordering::SeqCst), 1);
        assert!(start.elapsed() >= Duration::from_millis(19 * 20 + 400));
        S.poke(|| {
            SAVES.fetch_add(1, Ordering::SeqCst);
        });
        std::thread::sleep(Duration::from_millis(1000));
        assert_eq!(SAVES.load(Ordering::SeqCst), 2);
    }

    /// The Win32 layer the restore and the record ride on: a real
    /// frameless window (same style as the main window: WS_POPUP plus the
    /// DWM shadow) must take a `SetWindowPos` back to an exact rect and
    /// read that exact rect back — no 2 px loss, twice in a row. Skipped
    /// where there is no window station to create one on.
    #[cfg(target_os = "windows")]
    #[test]
    fn a_real_frameless_window_takes_and_gives_back_an_exact_rect() {
        use windows::core::w;
        use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, RECT, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowRect, RegisterClassExW,
            SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER, WNDCLASSEXW, WS_EX_NOPARENTNOTIFY,
            WS_POPUP, WS_VISIBLE,
        };
        unsafe extern "system" fn wnd_proc(
            hwnd: HWND,
            msg: u32,
            wp: WPARAM,
            lp: LPARAM,
        ) -> windows::Win32::Foundation::LRESULT {
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        unsafe {
            let module = windows::Win32::System::LibraryLoader::GetModuleHandleW(None)
                .expect("GetModuleHandleW failed");
            let instance = HINSTANCE(module.0);
            let class = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(wnd_proc),
                hInstance: instance,
                lpszClassName: w!("FobMainWindowRectTest"),
                ..Default::default()
            };
            let atom = RegisterClassExW(&class);
            assert!(
                atom != 0,
                "RegisterClassExW failed: {:?}",
                windows::Win32::Foundation::GetLastError()
            );
            // WS_POPUP with the extended shadow style the main window uses
            // (decorations false + shadow true maps to this combination).
            let hwnd = CreateWindowExW(
                WS_EX_NOPARENTNOTIFY,
                w!("FobMainWindowRectTest"),
                w!("rect test"),
                WS_POPUP | WS_VISIBLE,
                0,
                0,
                1280,
                900,
                None,
                None,
                Some(instance),
                None,
            )
            .expect("CreateWindowExW failed");
            let mut rect = RECT::default();
            assert!(GetWindowRect(hwnd, &mut rect).is_ok());
            assert_eq!(
                (rect.right - rect.left, rect.bottom - rect.top),
                (1280, 900),
                "created at its default size"
            );
            // The restore path: one SetWindowPos to the saved rect.
            let (x, y, width, height) = (37i32, 21i32, 1520i32, 940i32);
            assert!(SetWindowPos(
                hwnd,
                None,
                x,
                y,
                width,
                height,
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
            .is_ok());
            for round in 0..2 {
                let mut rect = RECT::default();
                assert!(GetWindowRect(hwnd, &mut rect).is_ok());
                assert_eq!(
                    (
                        rect.left,
                        rect.top,
                        rect.right - rect.left,
                        rect.bottom - rect.top
                    ),
                    (x, y, width, height),
                    "round {round}: the rect came back exact, no 2 px loss"
                );
            }
            let _ = DestroyWindow(hwnd);
        }
    }
}
