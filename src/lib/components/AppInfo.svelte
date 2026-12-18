<script lang="ts">
  import { getVersion } from "@tauri-apps/api/app";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { onMount } from "svelte";
  import { themeStore } from "$lib/stores/theme";
  import { settingsStore } from "$lib/stores/settings";
  import { APP_INFO } from "$lib/constants";
  import { Badge } from "$lib/components/ui/badge/index.js";
  import { ExternalLink, Minus, X } from "@lucide/svelte";
  import { t } from "$lib/i18n";
  import TauCetiMark from "./TauCetiMark.svelte";
  let version = "";
  onMount(() => {
    let active = true;
    themeStore.init();
    settingsStore.init();
    void getVersion()
      .then((next) => {
        if (active) version = next;
      })
      .catch(() => {
        /* Desktop version metadata is not available in a browser. */
      });
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") void getCurrentWindow().close();
    };
    window.addEventListener("keydown", onKey);
    return () => {
      active = false;
      window.removeEventListener("keydown", onKey);
    };
  });
</script>

<div class="about-window">
  <i class="grain" aria-hidden="true"></i>
  <header class="about-bar" data-tauri-drag-region>
    <span class="bar-brand">
      <img src="/fob.svg" alt="" class="bar-logo" />
      <span class="bar-title">{$t("title.about")}</span>
      <TauCetiMark />
    </span>
    <span class="bar-drag" data-tauri-drag-region></span>
    <span class="bar-btns">
      <button
        type="button"
        class="winbtn"
        aria-label={$t("title.minimize")}
        title={$t("title.minimize")}
        onclick={() => void getCurrentWindow().minimize()}><Minus /></button
      >
      <button
        type="button"
        class="winbtn win-close"
        aria-label={$t("title.close")}
        title={$t("title.close")}
        onclick={() => void getCurrentWindow().close()}><X /></button
      >
    </span>
  </header>

  <div class="about-body">
    <div class="head">
      <img src="/fob.svg" alt="" class="logo" />
      <div class="id">
        <div class="name-row">
          <h1>{$t("app.name")}</h1>
          {#if version}<span class="vpill">v{version}</span>{/if}
          <Badge variant="secondary" class="ob">{$t("about.openSource")}</Badge>
        </div>
        <p class="tagline">{$t("about.tagline")}</p>
      </div>
    </div>

    <div class="rows">
      <div class="row">
        <span class="muted">{$t("about.repo")}</span>
        <a href={APP_INFO.github} target="_blank" rel="noopener noreferrer"
          >{$t("about.repoName")}<ExternalLink
            class="ext"
            aria-hidden="true"
          /></a
        >
      </div>
      <div class="row">
        <span class="muted">{$t("about.stack")}</span>
        <span class="pills"
          >{#each APP_INFO.stack as name}<i>{name}</i>{/each}</span
        >
      </div>
      <div class="row">
        <span class="muted">{$t("about.credit")}</span>
        <a href={APP_INFO.upstream} target="_blank" rel="noopener noreferrer"
          >{$t("about.basedOn", { v: APP_INFO.developer })}<ExternalLink
            class="ext"
            aria-hidden="true"
          /></a
        >
      </div>
    </div>

    <p class="foot">{$t("about.updates")}</p>
  </div>
</div>

<style>
  /* Frameless Aurora shell: same rounded glass surface as the settings
     window, the native DWM backdrop blurs the desktop behind it and the
     body sits directly on the glass without an inner bordered card. */
  .about-window {
    position: relative;
    height: 100vh;
    display: flex;
    flex-direction: column;
    border-radius: var(--surface-radius, 8px);
    background: var(--surface, var(--background));
    box-shadow: var(--surface-shadow, none);
    overflow: hidden;
  }
  .about-bar {
    display: flex;
    align-items: center;
    gap: 14px;
    height: 64px;
    padding: 0 16px;
    flex: none;
    border-bottom: 1px solid var(--border);
    background: transparent;
  }
  .bar-brand {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    flex: none;
  }
  .bar-logo {
    width: 22px;
    height: 22px;
  }
  .bar-title {
    font-family: "Manrope", "Inter", sans-serif;
    font-size: 15px;
    font-weight: 700;
    letter-spacing: -0.02em;
    white-space: nowrap;
  }
  .bar-drag {
    flex: 1;
    height: 100%;
  }
  .bar-btns {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    flex: none;
  }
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
    cursor: pointer;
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
  .about-body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    padding: 20px 24px 16px;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 14px;
  }
  .logo {
    width: 44px;
    height: 44px;
    flex: none;
  }
  .name-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  h1 {
    margin: 0;
    font-size: 21px;
    font-weight: 760;
    letter-spacing: -0.03em;
    font-family: Manrope, Inter, system-ui, sans-serif;
  }
  .vpill {
    font-size: 11.5px;
    font-weight: 560;
    color: var(--muted-foreground);
    border: 1px solid var(--border);
    border-radius: 999px;
    padding: 1px 8px;
    font-variant-numeric: tabular-nums;
  }
  /* Badge and the link icon render their own components, so the two hooks
     that size them stay global. */
  :global(.ob) {
    font-weight: 500;
  }
  .tagline {
    margin: 4px 0 0;
    font-size: 12.5px;
    color: var(--muted-foreground);
  }
  .rows {
    margin-top: 18px;
    border-top: 1px solid var(--border);
    display: flex;
    flex-direction: column;
  }
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 11px 0;
    border-bottom: 1px solid var(--border);
    font-size: 12.5px;
  }
  .muted {
    color: var(--muted-foreground);
    flex: none;
  }
  .row a {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    /* --accent is shadcn's hover background; links read --primary so all
       six themes stay high-contrast. */
    color: var(--primary);
    text-decoration: none;
    font-weight: 520;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .row a:hover {
    color: color-mix(in srgb, var(--primary) 70%, var(--foreground));
    text-decoration: underline;
  }
  :global(.ext) {
    width: 13px;
    height: 13px;
    flex: none;
  }
  .pills {
    display: inline-flex;
    gap: 6px;
    flex-wrap: nowrap;
  }
  .pills i {
    font-style: normal;
    font-size: 11.5px;
    font-weight: 540;
    border: 1px solid var(--border);
    background: var(
      --veil,
      color-mix(in oklab, var(--foreground) 5%, transparent)
    );
    border-radius: 999px;
    padding: 2px 9px;
  }
  .foot {
    margin: auto 0 0;
    padding-top: 12px;
    font-size: 11.5px;
    color: var(--muted-foreground);
  }
</style>
