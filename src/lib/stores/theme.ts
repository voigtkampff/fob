import { emit, listen } from "@tauri-apps/api/event";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { writable } from "svelte/store";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { themes } from "$lib/definitions/themes";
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
  // The Aurora series shows the desktop through the window: native Acrylic
  // with a transparent tint while CSS paints the exact glass colour and radial
  // bloom. TauCeti stays an opaque sharp page, so it gets Mica instead.
  if (isTauri() && getCurrentWindow().label === "main")
    void invoke("set_main_backdrop", {
      glass: theme.name !== "TauCeti",
    }).catch(() => {});
  for (const [name, value] of Object.entries({
    ...theme.colors,
    ...themeTokens(theme.colors, { name: theme.name }),
  }))
    root.style.setProperty(`--${name}`, value);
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
