use tauri::WebviewWindow;

#[cfg(target_os = "windows")]
use window_vibrancy::apply_acrylic;
#[cfg(target_os = "macos")]
use window_vibrancy::{apply_vibrancy, NSVisualEffectMaterial, NSVisualEffectState};

/// The main window's system backdrop. The Aurora series (Aurora/Lagoon/Ember/
/// Frost/Sand) asks for glass: Acrylic with a fully transparent tint so the
/// page's own alpha gradients let the live desktop blur through, while CSS
/// paints the exact glass colour and radial bloom. TauCeti passes glass:
/// false and gets Mica, an opaque wallpaper sample under its sharp dark page.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
#[derive(Debug, PartialEq, Clone, Copy)]
pub enum MainBackdrop {
    Acrylic,
    Mica,
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
impl MainBackdrop {
    pub fn for_page(glass: bool) -> Self {
        if glass {
            Self::Acrylic
        } else {
            Self::Mica
        }
    }
}

#[cfg(target_os = "windows")]
pub fn setup_window_effects(window: &WebviewWindow) -> Result<(), Box<dyn std::error::Error>> {
    apply_main_backdrop(window, MainBackdrop::Mica).ok_or("no window backdrop")?;
    round_corners(window, false);
    if let Ok(hwnd) = window.hwnd() {
        // The frameless window has no caption; keep the system backdrop in
        // its active look the same way the mini window does.
        keep_frame_active(hwnd.0 as isize);
    }
    Ok(())
}

/// Windows 11 rounds the frameless main window and its native shadow follows
/// the corners; Windows 10 ignores the attribute and keeps square corners.
/// The Aurora series gets the full 8px round, TauCeti the 4px small round so
/// the DWM clip, the native shadow and the CSS 1px inner border stay aligned.
#[cfg(target_os = "windows")]
fn round_corners(window: &WebviewWindow, small: bool) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE};
    if let Ok(hwnd) = window.hwnd() {
        let preference = corner_preference(small);
        unsafe {
            let _ = DwmSetWindowAttribute(
                HWND(hwnd.0 as _),
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &preference as *const _ as *const std::ffi::c_void,
                std::mem::size_of_val(&preference) as u32,
            );
        }
    }
}

/// Corner preference the window asks for: mirrors DWMWCP_ROUNDSMALL (3) for
/// TauCeti and DWMWCP_ROUND (2) for the Aurora series. Pure so the mapping
/// is covered by a unit test on every platform.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn corner_preference(small: bool) -> u32 {
    if small {
        3
    } else {
        2
    }
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub trait Materials {
    fn apply(&mut self, material: MainBackdrop) -> bool;
    fn clear(&mut self, material: MainBackdrop);
}

/// The material the page asked for and the one actually on the window
/// (Mica falls back to Acrylic before Windows 11).
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
#[derive(Debug, Default)]
pub struct BackdropState {
    requested: Option<MainBackdrop>,
    applied: Option<MainBackdrop>,
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
impl BackdropState {
    /// Before Windows 11 22H2 the two materials are separate switches
    /// (DWMWA_MICA_EFFECT and the accent policy), so the old one is cleared
    /// before the new one goes on; from 22H2 both set one attribute.
    pub fn set(
        &mut self,
        want: MainBackdrop,
        materials: &mut impl Materials,
    ) -> Option<MainBackdrop> {
        if self.requested == Some(want) {
            return self.applied;
        }
        if let Some(old) = self.applied.take() {
            materials.clear(old);
        }
        self.applied = if materials.apply(want) {
            Some(want)
        } else if want == MainBackdrop::Mica && materials.apply(MainBackdrop::Acrylic) {
            Some(MainBackdrop::Acrylic)
        } else {
            None
        };
        self.requested = Some(want);
        self.applied
    }
}

#[cfg(target_os = "windows")]
struct Native<'a>(&'a WebviewWindow);

#[cfg(target_os = "windows")]
impl Materials for Native<'_> {
    fn apply(&mut self, material: MainBackdrop) -> bool {
        match material {
            // Fully transparent tint: the page's own alpha gradients are the
            // only glass colour, no extra DWM undercoat.
            MainBackdrop::Acrylic => apply_acrylic(self.0, Some((0, 0, 0, 0))).is_ok(),
            MainBackdrop::Mica => window_vibrancy::apply_mica(self.0, None).is_ok(),
        }
    }
    fn clear(&mut self, material: MainBackdrop) {
        let _ = match material {
            MainBackdrop::Acrylic => window_vibrancy::clear_acrylic(self.0),
            MainBackdrop::Mica => window_vibrancy::clear_mica(self.0),
        };
    }
}

#[cfg(target_os = "windows")]
static MAIN_BACKDROP: std::sync::Mutex<BackdropState> = std::sync::Mutex::new(BackdropState {
    requested: None,
    applied: None,
});

#[cfg(target_os = "windows")]
pub fn apply_main_backdrop(window: &WebviewWindow, want: MainBackdrop) -> Option<MainBackdrop> {
    MAIN_BACKDROP
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .set(want, &mut Native(window))
}

/// The frameless settings window tracks the main window's material but keeps
/// its own state so neither window clears the other's backdrop.
#[cfg(target_os = "windows")]
static SETTINGS_BACKDROP: std::sync::Mutex<BackdropState> = std::sync::Mutex::new(BackdropState {
    requested: None,
    applied: None,
});

#[cfg(target_os = "windows")]
pub fn apply_settings_backdrop(window: &WebviewWindow, want: MainBackdrop) -> Option<MainBackdrop> {
    SETTINGS_BACKDROP
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .set(want, &mut Native(window))
}

/// The frameless about window tracks the main window's material but keeps
/// its own state so neither window clears the other's backdrop.
#[cfg(target_os = "windows")]
static ABOUT_BACKDROP: std::sync::Mutex<BackdropState> = std::sync::Mutex::new(BackdropState {
    requested: None,
    applied: None,
});

#[cfg(target_os = "windows")]
pub fn apply_about_backdrop(window: &WebviewWindow, want: MainBackdrop) -> Option<MainBackdrop> {
    ABOUT_BACKDROP
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .set(want, &mut Native(window))
}

/// Startup glass for the frameless about window: same material and corner
/// treatment as the main window until the first theme/blur sync corrects it.
#[cfg(target_os = "windows")]
pub fn setup_about_effects(window: &WebviewWindow) -> Result<(), Box<dyn std::error::Error>> {
    apply_about_backdrop(window, MainBackdrop::Mica).ok_or("no about backdrop")?;
    round_corners(window, false);
    if let Ok(hwnd) = window.hwnd() {
        keep_frame_active(hwnd.0 as isize);
    }
    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn setup_about_effects(_window: &WebviewWindow) -> Result<(), ()> {
    Ok(())
}

/// Startup glass for the frameless settings window: same material and corner
/// treatment as the main window until the first theme/blur sync corrects it.
#[cfg(target_os = "windows")]
pub fn setup_settings_effects(window: &WebviewWindow) -> Result<(), Box<dyn std::error::Error>> {
    apply_settings_backdrop(window, MainBackdrop::Mica).ok_or("no settings backdrop")?;
    round_corners(window, false);
    if let Ok(hwnd) = window.hwnd() {
        keep_frame_active(hwnd.0 as isize);
    }
    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn setup_settings_effects(_window: &WebviewWindow) -> Result<(), ()> {
    Ok(())
}

#[tauri::command]
pub async fn set_main_backdrop(
    app: tauri::AppHandle,
    glass: bool,
    small: bool,
) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use tauri::Manager;
        let handle = app.clone();
        app.run_on_main_thread(move || {
            let want = MainBackdrop::for_page(glass);
            if let Some(window) = handle.get_webview_window("main") {
                if apply_main_backdrop(&window, want).is_none() {
                    eprintln!("main backdrop: none applied");
                }
                round_corners(&window, small);
            }
            // The settings and about windows are frameless glass too: one
            // theme switch repaints all of them, and the mini window follows
            // the corner style.
            if let Some(window) = handle.get_webview_window("settings") {
                if apply_settings_backdrop(&window, want).is_none() {
                    eprintln!("settings backdrop: none applied");
                }
                round_corners(&window, small);
            }
            if let Some(window) = handle.get_webview_window("about") {
                if apply_about_backdrop(&window, want).is_none() {
                    eprintln!("about backdrop: none applied");
                }
                round_corners(&window, small);
            }
            if let Some(window) = handle.get_webview_window("overview") {
                round_corners(&window, small);
            }
        })
        .map_err(|e| e.to_string())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (app, glass, small);
        Ok(())
    }
}

/// Fob: the mini window's glass: the Windows 11 system backdrop
/// (DWMWA_SYSTEMBACKDROP_TYPE), Acrylic by default. Windows draws a backdrop
/// in its inactive look whenever the window's frame is inactive, so the
/// window proc keeps the frame painted active (see `keep_frame_active`).
/// Before build 22523 window-vibrancy would fall back to the accent-policy
/// acrylic, which lags while dragging; those builds and Windows 10 keep plain
/// translucency. `FOB_MINI_BACKDROP=mica|tabbed` (hidden, for comparison)
/// picks Mica or Mica Alt instead.
#[cfg(target_os = "windows")]
pub fn setup_mini_glass(window: &WebviewWindow) {
    let build = sysinfo::System::kernel_version()
        .and_then(|v| v.split('.').next_back().and_then(|b| b.parse::<u32>().ok()));
    if !acrylic_supported(build) {
        return;
    }
    let kind = backdrop_kind(std::env::var("FOB_MINI_BACKDROP").ok().as_deref());
    let applied = match kind {
        Backdrop::Acrylic => apply_acrylic(window, Some((0, 0, 0, 0))),
        Backdrop::Mica => window_vibrancy::apply_mica(window, None),
        Backdrop::Tabbed => window_vibrancy::apply_tabbed(window, None),
    };
    if let Err(e) = applied {
        eprintln!("mini glass: {e}");
        return;
    }
    if let Ok(hwnd) = window.hwnd() {
        keep_frame_active(hwnd.0 as isize);
    }
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
#[derive(Debug, PartialEq, Clone, Copy)]
enum Backdrop {
    Acrylic,
    Mica,
    Tabbed,
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn backdrop_kind(name: Option<&str>) -> Backdrop {
    match name.map(str::to_ascii_lowercase).as_deref() {
        Some("mica") => Backdrop::Mica,
        Some("tabbed") => Backdrop::Tabbed,
        _ => Backdrop::Acrylic,
    }
}

/// Subclass the mini window so WM_NCACTIVATE always paints the active frame
/// (wParam = TRUE), which keeps the system backdrop in its active look.
/// Focus itself is untouched: activation, WM_ACTIVATE and WM_KILLFOCUS still
/// happen, so tao's Focused(false) (auto-hide when unpinned) still fires.
#[cfg(target_os = "windows")]
fn keep_frame_active(hwnd: isize) {
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
    use windows::Win32::UI::WindowsAndMessaging::WM_NCACTIVATE;
    unsafe extern "system" fn proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _id: usize,
        _data: usize,
    ) -> LRESULT {
        if msg == WM_NCACTIVATE {
            // lParam -1: don't repaint the non-client area. The window has
            // no visible caption, and repainting it is what could draw the
            // hidden "Fob mini" title under the transparent page.
            let _ = lparam;
            return DefSubclassProc(hwnd, msg, WPARAM(1), LPARAM(-1));
        }
        DefSubclassProc(hwnd, msg, wparam, lparam)
    }
    unsafe {
        if !SetWindowSubclass(HWND(hwnd as _), Some(proc), 0xF0B, 0).as_bool() {
            eprintln!("mini glass: SetWindowSubclass failed");
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub fn setup_mini_glass(_window: &WebviewWindow) {}

/// DWMWA_SYSTEMBACKDROP_TYPE exists from build 22523 (Windows 11 22H2).
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn acrylic_supported(build: Option<u32>) -> bool {
    build.is_some_and(|b| b >= 22523)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_aurora_page_never_requests_the_live_blur() {
        use super::MainBackdrop;
        assert_eq!(MainBackdrop::for_page(true), MainBackdrop::Acrylic);
        assert_eq!(MainBackdrop::for_page(false), MainBackdrop::Mica);
        let css = include_str!("../../../src/app.css").replace('\r', "");
        assert!(!css.contains("data-theme=\"glassy\""));
        // The glass flag now also drops to false at mainBlur 0 (opaque
        // surface, no native blur), and TauCeti never asks for glass.
        let theme = include_str!("../../../src/lib/stores/theme.ts");
        assert!(theme.contains("themeName !== \"TauCeti\" && mainBlur > 0"));
    }
    #[test]
    fn corner_preference_matches_the_dwm_constants() {
        // DWMWCP_ROUND = 2 (Aurora 8px), DWMWCP_ROUNDSMALL = 3 (TauCeti 4px).
        assert_eq!(super::corner_preference(false), 2);
        assert_eq!(super::corner_preference(true), 3);
    }
    struct Fake {
        mica: bool,
        acrylic: bool,
        on: Vec<super::MainBackdrop>,
        calls: Vec<String>,
    }
    impl super::Materials for Fake {
        fn apply(&mut self, m: super::MainBackdrop) -> bool {
            self.calls.push(format!("apply {m:?}"));
            let ok = match m {
                super::MainBackdrop::Mica => self.mica,
                super::MainBackdrop::Acrylic => self.acrylic,
            };
            if ok {
                self.on.push(m);
            }
            ok
        }
        fn clear(&mut self, m: super::MainBackdrop) {
            self.calls.push(format!("clear {m:?}"));
            self.on.retain(|x| *x != m);
        }
    }
    fn fake(mica: bool, acrylic: bool) -> Fake {
        Fake {
            mica,
            acrylic,
            on: vec![],
            calls: vec![],
        }
    }
    #[test]
    fn switching_themes_leaves_exactly_one_material_on() {
        use super::{BackdropState, MainBackdrop::*};
        let mut w = fake(true, true);
        let mut s = BackdropState::default();
        for (want, glass) in [
            (Mica, false),
            (Acrylic, true),
            (Mica, false),
            (Acrylic, true),
        ] {
            assert_eq!(
                s.set(super::MainBackdrop::for_page(glass), &mut w),
                Some(want)
            );
            assert_eq!(w.on, vec![want], "only {want:?} is on");
        }
    }
    #[test]
    fn asking_again_for_the_same_material_does_nothing() {
        use super::{BackdropState, MainBackdrop::*};
        let mut w = fake(true, true);
        let mut s = BackdropState::default();
        s.set(Mica, &mut w);
        let before = w.calls.len();
        for _ in 0..5 {
            assert_eq!(s.set(Mica, &mut w), Some(Mica));
        }
        assert_eq!(w.calls.len(), before);
    }
    #[test]
    fn without_mica_the_window_keeps_acrylic_as_before() {
        use super::{BackdropState, MainBackdrop::*};
        let mut w = fake(false, true);
        let mut s = BackdropState::default();
        assert_eq!(s.set(Mica, &mut w), Some(Acrylic));
        assert_eq!(s.set(Acrylic, &mut w), Some(Acrylic));
        assert_eq!(s.set(Mica, &mut w), Some(Acrylic));
        assert_eq!(w.on, vec![Acrylic]);
        let mut bare = fake(false, false);
        assert_eq!(BackdropState::default().set(Mica, &mut bare), None);
        assert!(bare.on.is_empty());
    }
    #[test]
    fn backdrop_defaults_to_acrylic() {
        use super::{backdrop_kind, Backdrop};
        assert_eq!(backdrop_kind(None), Backdrop::Acrylic);
        assert_eq!(backdrop_kind(Some("MICA")), Backdrop::Mica);
        assert_eq!(backdrop_kind(Some("tabbed")), Backdrop::Tabbed);
        assert_eq!(backdrop_kind(Some("junk")), Backdrop::Acrylic);
    }
    #[test]
    fn acrylic_only_on_windows_11() {
        assert!(super::acrylic_supported(Some(22631)));
        assert!(super::acrylic_supported(Some(22523)));
        assert!(
            !super::acrylic_supported(Some(22000)),
            "21H2: accent fallback lags"
        );
        assert!(!super::acrylic_supported(Some(19045)));
        assert!(!super::acrylic_supported(None));
    }
}

#[cfg(target_os = "macos")]
pub fn setup_window_effects(window: &WebviewWindow) -> Result<(), Box<dyn std::error::Error>> {
    apply_vibrancy(
        window,
        NSVisualEffectMaterial::HudWindow,
        Some(NSVisualEffectState::Active),
        None,
    )?;
    Ok(())
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub fn setup_window_effects(_window: &WebviewWindow) -> Result<(), Box<dyn std::error::Error>> {
    Ok(())
}
