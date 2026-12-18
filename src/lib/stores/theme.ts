import { emit, listen } from "@tauri-apps/api/event";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { derived, writable } from "svelte/store";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { themes } from "$lib/definitions/themes";
import { settingsStore } from "./settings";
import { themeTokens, themeIsDark } from "$lib/utils/theme-tokens.js";
import type { Theme } from "$lib/types";

const paletteCache = new WeakMap<Theme, Record<string, string>>();

export function paletteTokens(theme: Theme) {
  const cached = paletteCache.get(theme);
  if (cached) return cached;
  const tokens = themeTokens(theme.colors, { name: theme.name });
  paletteCache.set(theme, tokens);
  return tokens;
}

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
  for (const [name, value] of Object.entries({
    ...theme.colors,
    ...paletteTokens(theme),
  }))
    root.style.setProperty(`--${name}`, value);
}
export function bindGlass() {
  const blur = derived(
    settingsStore,
    (config) => config.behavior.mainBlur ?? 50,
  );
  const stopOpacity = blur.subscribe((mainBlur) => {
    if (typeof document !== "undefined")
      document.documentElement.style.setProperty(
        "--surface-alpha",
        String(1 - (mainBlur / 100) * 0.48),
      );
  });
  const material = derived(
    [themeStore, blur],
    ([{ name: themeName }, mainBlur]) => {
      const glass = themeName !== "TauCeti" && mainBlur > 0;
      return glass ? "glass" : themeName === "TauCeti" ? "small" : "opaque";
    },
  );
  const stopMaterial = material.subscribe((mode) => {
    if (isTauri())
      void invoke("set_main_backdrop", {
        glass: mode === "glass",
        small: mode === "small",
      }).catch(() => {});
  });
  return () => {
    stopOpacity();
    stopMaterial();
  };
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
          if (next && document.documentElement.dataset.theme !== next.name) {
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
