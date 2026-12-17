import { emit, listen } from "@tauri-apps/api/event";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { writable } from "svelte/store";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { themes } from "$lib/definitions/themes";
import { settingsStore } from "./settings";
import { themeTokens, themeIsDark } from "$lib/utils/theme-tokens.js";
import type { Theme } from "$lib/types";

function applyTheme(theme: Theme) {
  if (typeof document === "undefined") return;
  const root = document.documentElement;
  root.dataset.theme = theme.name;
  const dark = themeIsDark(theme.colors);
  root.classList.toggle("dark", dark);
  root.classList.toggle("light", !dark);
  root.style.colorScheme = dark ? "dark" : "light";
  // Every window, the mini window included: its Acrylic tint follows the
  // window's dark/light mode, and mini-ink.js assumes it matches the theme.
  if (isTauri())
    void getCurrentWindow()
      .setTheme(dark ? "dark" : "light")
      .catch(() => {});
  syncMainBackdrop(theme.name, mainBlurCache);
  for (const [name, value] of Object.entries({
    ...theme.colors,
    ...themeTokens(theme.colors, { name: theme.name }),
  }))
    root.style.setProperty(`--${name}`, value);
}
/** Live mainBlur setting (0..100), kept in sync by the page's settings
 * watcher so theme switches and blur changes share one code path. */
let mainBlurCache = 50;

/** Ask the window for the right material and corner size. Glass needs the
 * native blur: TauCeti is always opaque, and mainBlur 0 makes the CSS
 * surface opaque too, so neither gets Acrylic. */
export function syncMainBackdrop(themeName: string, mainBlur: number) {
  mainBlurCache = mainBlur;
  if (!isTauri()) return;
  // The settings window runs bindGlass too so its blur slider and theme
  // follow the same path; the command repaints main + settings + mini.
  const label = getCurrentWindow().label;
  if (label !== "main" && label !== "settings") return;
  const glass = themeName !== "TauCeti" && mainBlur > 0;
  void invoke("set_main_backdrop", {
    glass,
    small: themeName === "TauCeti",
  }).catch(() => {});
}

/** Wire the live glass strength: settings (mainBlur) and theme both feed
 * --surface-alpha and the native backdrop flag. Called once per main
 * window; store subscriptions keep it live without any reactive syntax. */
export function bindGlass() {
  let blur = 50;
  let name = "Aurora";
  const apply = () => {
    if (typeof document === "undefined") return;
    document.documentElement.style.setProperty(
      "--surface-alpha",
      String(1 - (blur / 100) * 0.48),
    );
    syncMainBackdrop(name, blur);
  };
  settingsStore.subscribe((config) => {
    blur = config?.behavior?.mainBlur ?? 50;
    apply();
  });
  themeStore.subscribe((theme) => {
    name = theme.name;
    apply();
  });
}

function storedTheme() {
  if (typeof localStorage === "undefined") return themes.Aurora;
  try {
    // Saved names from removed themes fall through to the default.
    return themes[localStorage.getItem("theme") || ""] || themes.Aurora;
  } catch {
    return themes.Aurora;
  }
}
function createThemeStore() {
  const { subscribe, set } = writable<Theme>(storedTheme());
  let listening = false;
  return {
    subscribe,
    setTheme(name: string) {
      const theme = themes[name];
      if (!theme) return;
      try {
        localStorage.setItem("theme", name);
      } catch {
        /* Current-session theming still works when storage is unavailable. */
      }
      set(theme);
      applyTheme(theme);
      if (isTauri()) void emit("theme-change", name);
    },
    init() {
      if (isTauri() && !listening) {
        listening = true;
        void listen<string>("theme-change", ({ payload }) => {
          const next = themes[payload];
          if (next) {
            set(next);
            applyTheme(next);
          }
        });
      }
      const theme = storedTheme();
      set(theme);
      applyTheme(theme);
    },
  };
}
export const themeStore = createThemeStore();
