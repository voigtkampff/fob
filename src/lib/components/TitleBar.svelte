<script lang="ts">
  // winperf: the Aurora shell bar. One 76px row carries the brand, the three
  // view tabs, the drag region and every window control; the old separate
  // tab strip under the bar is gone. No fake window buttons: Windows keeps
  // its own min/max/close via the overlay title bar style.
  import { platform } from "@tauri-apps/plugin-os";
  import { invoke } from "@tauri-apps/api/core";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { onMount } from "svelte";
  import { settingsStore } from "$lib/stores/settings";
  import { locale } from "$lib/i18n";
  import { Button } from "$lib/components/ui/button/index.js";
  import * as DropdownMenu from "$lib/components/ui/dropdown-menu/index.js";
  import ThemeSwitcher from "./ThemeSwitcher.svelte";
  import TauCetiMark from "./TauCetiMark.svelte";
  import { t } from "$lib/i18n";
  import {
    LayoutDashboard,
    List,
    Map as MapIcon,
    Pause,
    Play,
    PanelsTopLeft,
    Minimize2,
    Ellipsis,
    Settings2,
    Info,
    RectangleEllipsis,
    Minus,
    Square,
    Copy,
    X,
  } from "@lucide/svelte";
  export let isFrozen: boolean;
  export let onPause: (value: boolean) => void;
  export let tab: "dashboard" | "processes" | "space";
  // Frameless window controls: track the maximize state so the icon and the
  // flush (radius-0) window edge follow it.
  let maximized = false;
  let unResized: (() => void) | undefined;
  onMount(() => {
    const win = getCurrentWindow();
    const sync = () => {
      void win
        .isMaximized()
        .then((v) => {
          maximized = v;
          document.documentElement.classList.toggle("maximized", v);
        })
        .catch(() => {});
    };
    sync();
    void win.onResized(sync).then((fn) => (unResized = fn));
    return () => unResized?.();
  });
  export let onTab: (tab: "dashboard" | "processes" | "space") => void;
  let actionError = "";
  let settingsShortcut = "Ctrl+,";
  try {
    if (platform() === "macos") settingsShortcut = "⌘,";
  } catch {}
  async function command(name: string, args?: Record<string, unknown>) {
    try {
      await invoke(name, args);
      actionError = "";
    } catch (error) {
      actionError = String(error);
    }
  }
  $: overlayOn = $settingsStore.behavior.overlayEnabled === true;
  /** Quick EN/中文 switch: writes the language setting, everything else on
   * the page (tab, drawer, filters) is untouched. */
  function toggleLanguage() {
    const language = $locale === "zh" ? "en" : "zh";
    settingsStore.updateConfig({
      behavior: { ...$settingsStore.behavior, language },
    });
  }
  const TABS = [
    { id: "dashboard", icon: LayoutDashboard, label: "tabs.dashboard" },
    { id: "processes", icon: List, label: "tabs.processes" },
    { id: "space", icon: MapIcon, label: "space.title" },
  ] as const;
</script>

<div class="title-bar" data-tauri-drag-region>
  <div class="brand">
    <img src="/fob.svg" alt="Fob" class="brand-icon" />
    <span class="brand-name">Fob</span>
    <TauCetiMark />
  </div>
  <nav class="tabs" aria-label={$t("tabs.views")}>
    {#each TABS as item (item.id)}
      {@const Icon = item.icon}
      <button
        class="tab"
        class:active={tab === item.id}
        aria-pressed={tab === item.id}
        onclick={() => onTab(item.id)}
      >
        <Icon class="size-4" />{$t(item.label)}
      </button>
    {/each}
  </nav>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="drag-space"
    data-tauri-drag-region
    ondblclick={() => void getCurrentWindow().toggleMaximize()}
  ></div>
  <div class="controls">
    <button
      class="live-pill"
      aria-pressed={isFrozen}
      aria-label={isFrozen ? $t("mini.resume") : $t("mini.pause")}
      title={isFrozen ? $t("mini.resume") : $t("mini.pause")}
      onclick={() => onPause(!isFrozen)}
    >
      <span class={`live-dot ${isFrozen ? "paused" : ""}`}></span>{isFrozen
        ? $t("mini.paused")
        : $t("title.liveEvery", {
            s:
              $settingsStore.behavior.refreshRate === 1000
                ? 1.5
                : $settingsStore.behavior.refreshRate / 1000,
          })}
    </button>
    <button
      class="ctl lang"
      onclick={toggleLanguage}
      aria-label={$t("title.language")}
      title={$t("title.language")}
    >
      {$locale === "zh" ? "EN" : "中文"}
    </button>
    <Button
      variant={overlayOn ? "secondary" : "ghost"}
      size="icon-sm"
      aria-label={overlayOn ? $t("title.overlayOff") : $t("title.overlayOn")}
      title={overlayOn ? $t("title.overlayOff") : $t("title.overlayOn")}
      aria-pressed={overlayOn}
      onclick={() =>
        settingsStore.updateConfig({
          behavior: { ...$settingsStore.behavior, overlayEnabled: !overlayOn },
        })}><RectangleEllipsis /></Button
    >
    <Button
      variant="ghost"
      size="icon-sm"
      aria-label={$t("title.openMini")}
      title={$t("title.mini")}
      onclick={() => command("toggle_companion")}><PanelsTopLeft /></Button
    >
    <div class="mx-1 h-5 w-px bg-border"></div>
    <ThemeSwitcher />
    <DropdownMenu.Root
      ><DropdownMenu.Trigger
        >{#snippet child({ props })}<Button
            {...props}
            variant="ghost"
            size="icon-sm"
            aria-label={$t("title.menu")}><Ellipsis /></Button
          >{/snippet}</DropdownMenu.Trigger
      >
      <DropdownMenu.Content align="end" class="w-60">
        <DropdownMenu.Item onclick={() => command("open_settings")}
          ><Settings2 />{$t("title.settings")}<DropdownMenu.Shortcut
            >{settingsShortcut}</DropdownMenu.Shortcut
          ></DropdownMenu.Item
        >
        <DropdownMenu.Separator />
        <DropdownMenu.Item
          onclick={() => command("open_about", { check: false })}
          ><Info />{$t("title.about")}</DropdownMenu.Item
        >
        <DropdownMenu.Separator /><DropdownMenu.Item
          onclick={() => command("collapse_to_tray")}
          title={$t("title.collapseTitle")}
          ><Minimize2 />{$t("title.collapse")}</DropdownMenu.Item
        ><DropdownMenu.Item onclick={() => command("quit_app")}
          >{$t("mini.quit")}</DropdownMenu.Item
        >
      </DropdownMenu.Content>
    </DropdownMenu.Root>
    <div class="mx-1 h-5 w-px bg-border"></div>
    <button
      class="winbtn"
      aria-label={$t("title.minimize")}
      title={$t("title.minimize")}
      onclick={() => void getCurrentWindow().minimize()}
      ><Minus class="size-4" /></button
    >
    <button
      class="winbtn"
      aria-label={maximized ? $t("title.restore") : $t("title.maximize")}
      title={maximized ? $t("title.restore") : $t("title.maximize")}
      onclick={() => void getCurrentWindow().toggleMaximize()}
      >{#if maximized}<Copy class="size-4" />{:else}<Square
          class="size-4"
        />{/if}</button
    >
    <button
      class="winbtn win-close"
      aria-label={$t("title.close")}
      title={$t("title.close")}
      onclick={() =>
        command(
          $settingsStore.behavior.keepRunning ? "collapse_to_tray" : "quit_app",
        )}><X class="size-4" /></button
    >
  </div>
</div>
{#if actionError}<div
    role="alert"
    class="flex shrink-0 items-center justify-between gap-3 border-b border-border bg-card px-4 py-2 text-xs text-destructive"
  >
    <span>{actionError}</span><Button
      variant="ghost"
      size="sm"
      onclick={() => (actionError = "")}>{$t("title.dismiss")}</Button
    >
  </div>{/if}

<style>
  .winbtn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    border-radius: 8px;
    border: 0;
    background: none;
    color: var(--muted-foreground);
    flex: none;
    transition:
      background 120ms,
      color 120ms;
  }
  .winbtn:hover {
    background: color-mix(in srgb, var(--foreground) 6%, transparent);
    color: var(--foreground);
  }
  .win-close:hover {
    background: var(--destructive);
    color: var(--destructive-foreground);
  }
  /* The bar shares the window's glass surface: no fill of its own, only the
     1px hairline against the content, exactly like the design's .head. */
  .title-bar {
    height: 76px;
    flex: none;
    display: flex;
    align-items: center;
    gap: 18px;
    padding: 0 28px;
    border-bottom: 1px solid var(--border);
    background: transparent;
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 9px;
    flex: none;
  }
  .brand-icon {
    width: 30px;
    height: 30px;
  }
  .brand-name {
    font-family: "Manrope", "Inter", sans-serif;
    font-size: 23px;
    font-weight: 750;
    letter-spacing: -1px;
  }
  .tabs {
    display: flex;
    align-items: center;
    gap: 6px;
    flex: none;
  }
  .tab {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    height: 38px;
    padding: 0 13px;
    border-radius: 8px;
    font-size: 13.5px;
    font-weight: 560;
    color: var(--muted-foreground);
  }
  .tab:hover {
    color: var(--foreground);
    background: color-mix(in oklab, var(--foreground) 6%, transparent);
  }
  .tab.active {
    background: var(--secondary);
    color: var(--foreground);
  }
  .drag-space {
    flex: 1;
    height: 100%;
    min-width: 8px;
  }
  .controls {
    display: flex;
    align-items: center;
    gap: 6px;
    flex: none;
  }
  .live-pill {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    height: 32px;
    padding: 0 12px;
    border-radius: 999px;
    border: 1px solid var(--border);
    font-size: 12px;
    color: var(--muted-foreground);
    white-space: nowrap;
  }
  .live-pill:hover {
    color: var(--foreground);
    background: color-mix(in oklab, var(--foreground) 6%, transparent);
  }
  .live-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--status-running);
    flex: none;
  }
  .live-dot.paused {
    background: var(--muted-foreground);
  }
  .ctl.lang {
    height: 32px;
    padding: 0 11px;
    border-radius: 8px;
    border: 1px solid var(--border);
    font-size: 12.5px;
    font-weight: 590;
    color: var(--muted-foreground);
  }
  .ctl.lang:hover {
    color: var(--foreground);
    background: color-mix(in oklab, var(--foreground) 6%, transparent);
  }
  /* TauCeti: square chips, lime selection with a cut bottom-right corner. */
  :global([data-theme="TauCeti"]) .tab {
    border-radius: 4px;
    text-transform: uppercase;
    font-size: 12.5px;
    letter-spacing: 0.04em;
  }
  :global([data-theme="TauCeti"]) .tab.active {
    background: var(--fob-selected);
    color: #101217;
    font-weight: 730;
    clip-path: polygon(
      0 0,
      100% 0,
      100% calc(100% - 7px),
      calc(100% - 7px) 100%,
      0 100%
    );
  }
  :global([data-theme="TauCeti"]) .ctl.lang,
  :global([data-theme="TauCeti"]) .live-pill {
    border-radius: 4px;
  }
  :global([data-theme="TauCeti"]) .brand-name {
    font-weight: 850;
    letter-spacing: -0.055em;
  }
</style>
