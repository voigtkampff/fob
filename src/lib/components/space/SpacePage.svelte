<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { Button } from "$lib/components/ui/button/index.js";
  import {
    ArrowLeft,
    ArrowRight,
    ChevronRight,
    FolderSearch,
    HardDrive,
    RefreshCw,
    Square,
    X,
  } from "@lucide/svelte";
  import SpaceMap from "./SpaceMap.svelte";
  import { menuPlacement } from "$lib/utils/process-menu.js";
  import { revealMessage } from "$lib/utils/space-reveal.js";
  import OtherList from "./OtherList.svelte";
  import {
    folderAt,
    joinPath,
    tileColor,
    type SpaceNode,
    type Block,
  } from "$lib/utils/treemap.js";
  import { formatBytes } from "$lib/utils";
  import { emptyHistory, visit, step } from "$lib/utils/nav-history.js";
  import { t, locale } from "$lib/i18n";

  /** Aurora six-tone sequence; the capacity bar, map and list share it. */
  const TONES = [
    "var(--fob-cpu)",
    "var(--fob-gpu)",
    "var(--fob-memory)",
    "var(--fob-io)",
    "var(--fob-temperature)",
    "var(--fob-neutral)",
  ];

  type Drive = { root: string; total: number; free: number };
  type Scan = {
    root: string;
    sep: string;
    scannedAt: number;
    method?: "mft-helper" | "mft" | "walk";
    elapsedMs: number;
    files: number;
    skipped: number;
    tree: SpaceNode;
  };
  type Status = {
    root: string | null;
    files: number;
    bytes: number;
    skipped: number;
    current: string;
    elapsedMs: number;
    ended: [string, boolean] | null;
  };
  const LAST = "fob.space.root";
  const LEGEND = $derived([
    ["folder", $t("space.kind.folder")],
    ["other", $t("space.kind.other")],
    ["video", $t("space.kind.video")],
    ["media", $t("space.kind.media")],
    ["archive", $t("space.kind.archive")],
    ["program", $t("space.kind.program")],
    ["document", $t("space.kind.document")],
    ["rest", $t("space.kind.rest")],
  ] as const);

  let drives = $state<Drive[]>([]);
  let root = $state<string | null>(null);
  let scan = $state.raw<Scan | null>(null);
  let status = $state<Status | null>(null);
  let path = $state<string[]>([]);
  let history = $state.raw(emptyHistory());
  function navigate(names: string[]) {
    history = visit(history, path, names);
    path = names;
  }
  function go(dir: -1 | 1) {
    const next = step(history, path, dir);
    if (!next) return;
    history = next.history;
    path = next.path;
  }
  /** Hover/focus sync key shared by the map tiles and the folder list. */
  let hotKey = $state<string | null>(null);
  let other = $state<{
    names: string[];
    parent: SpaceNode;
    block: Block;
  } | null>(null);
  $effect(() => {
    void path;
    void scan;
    other = null;
    hotKey = null;
  });
  let error = $state("");
  let menu = $state<{ target: string; x: number; y: number } | null>(null);
  let menuWidth = $state(0);
  let menuHeight = $state(0);
  const menuPosition = $derived(
    menu &&
      menuPlacement(
        menu,
        { width: menuWidth, height: menuHeight },
        { width: window.innerWidth, height: window.innerHeight },
      ),
  );
  let timer: ReturnType<typeof setInterval> | null = null;
  let destroyed = false;

  const scanning = $derived(!!status?.root && status.root === root);
  const folder = $derived(
    scan ? (folderAt(scan.tree, path) ?? scan.tree) : null,
  );
  const drive = $derived(drives.find((d) => d.root === root) ?? null);
  /** Top-level folders by size; the single source for tone assignment. */
  const entries = $derived(
    folder ? [...(folder.c ?? [])].sort((a, b) => b.s - a.s).slice(0, 60) : [],
  );
  const toneFor = (name: string) => {
    const i = entries.findIndex((c) => c.n === name);
    return TONES[(i < 0 ? 0 : i) % TONES.length];
  };
  const capUsed = $derived(
    folder ? folder.s : drive ? drive.total - drive.free : 0,
  );
  const segments = $derived(
    folder && drive && drive.total > 0
      ? entries
          .filter((c) => c.d && c.s > 0)
          .map((c, i) => ({
            name: c.n,
            width: (c.s / drive.total) * 100,
            tone: TONES[i % TONES.length],
          }))
      : [],
  );

  async function load(target: string) {
    const bytes = await invoke<ArrayBuffer>("space_result", { root: target });
    if (destroyed || target !== root) return;
    scan = bytes.byteLength
      ? (JSON.parse(new TextDecoder().decode(bytes)) as Scan)
      : null;
    if (scan && !folderAt(scan.tree, path)) {
      path = [];
      history = emptyHistory();
    }
  }
  async function poll() {
    const next = await invoke<Status>("space_status");
    if (destroyed) return;
    const was = status?.root;
    status = next;
    if (!next.root) {
      stopPolling();
      if (
        was &&
        root &&
        was === root &&
        next.ended?.[0] === root &&
        !next.ended[1]
      )
        await load(root);
    }
  }
  function startPolling() {
    if (!destroyed && !timer) timer = setInterval(() => void poll(), 400);
  }
  function stopPolling() {
    if (timer) clearInterval(timer);
    timer = null;
  }
  async function startScan() {
    if (!root) return;
    error = "";
    try {
      await invoke("space_scan", { root });
      await poll();
      startPolling();
    } catch (e) {
      error = String(e);
    }
  }
  async function stop() {
    await invoke("space_stop");
    await poll();
  }
  async function choose(target: string, scanIfNew: boolean) {
    root = target;
    scan = null;
    path = [];
    history = emptyHistory();
    error = "";
    localStorage.setItem(LAST, target);
    await load(target);
    if (!destroyed && root === target && !scan && scanIfNew && !scanning)
      await startScan();
  }
  async function reveal(target: string) {
    menu = null;
    try {
      await invoke("space_reveal", { path: target });
    } catch (e) {
      error = revealMessage(e, $t);
    }
  }

  onMount(async () => {
    try {
      drives = await invoke<Drive[]>("space_drives");
      const saved = localStorage.getItem(LAST);
      const first = drives.find((d) => d.root === saved) ?? drives[0];
      await poll();
      if (status?.root) startPolling();
      if (!destroyed && first) await choose(first.root, false);
    } catch (e) {
      error = String(e);
    }
  });
  onDestroy(() => {
    destroyed = true;
    stopPolling();
  });
  const when = (s: number) =>
    new Date(s * 1000).toLocaleString($locale === "zh" ? "zh-CN" : "en", {
      dateStyle: "medium",
      timeStyle: "short",
      hourCycle: "h23",
    });
</script>

<svelte:window
  onkeydown={(e) => {
    if (e.key === "Escape") menu = null; // i18n-ignore
    if (e.altKey && (e.key === "ArrowLeft" || e.key === "ArrowRight")) {
      e.preventDefault();
      go(e.key === "ArrowLeft" ? -1 : 1); // i18n-ignore
    }
  }}
  onmousedown={(e) => {
    // Mouse side buttons: keep WebView2 from navigating the page itself.
    if (e.button === 3 || e.button === 4) e.preventDefault();
  }}
  onmouseup={(e) => {
    if (e.button === 3 || e.button === 4) {
      e.preventDefault();
      go(e.button === 3 ? -1 : 1);
    }
  }}
  onresize={() => (menu = null)}
  onclick={() => (menu = null)}
/>

<section class="space" aria-labelledby="space-title">
  <header class="head-row">
    <h2 id="space-title">{$t("space.title")}</h2>
    <div class="status" aria-live="polite">
      {#if scanning && status}
        <span class="pulse"></span><span class="count"
          >{$t("space.scanning", {
            n: status.files.toLocaleString(),
            v: formatBytes(status.bytes),
            s: (status.elapsedMs / 1000).toFixed(0),
          })}</span
        >{#if status.skipped}<span class="muted">
            · {$t("space.skipped", { n: status.skipped })}</span
          >{/if}
        <span class="current" title={status.current}>{status.current}</span>
      {:else if scan}
        <span class="count"
          >{$t("space.scanned", {
            d: when(scan.scannedAt),
            n: scan.files.toLocaleString(),
            s: (scan.elapsedMs / 1000).toFixed(1),
          })}</span
        >{#if scan.skipped}<span class="muted">
            · {$t("space.skipped", { n: scan.skipped })}</span
          >{/if}
        {#if scan.method}
          <span class="muted">
            · {scan.method === "mft-helper"
              ? $t("space.methodHelper")
              : scan.method === "mft"
                ? "MFT"
                : $t("space.methodWalk")}</span
          >
        {/if}
        {#if status?.ended?.[0] === root && status.ended[1]}<span class="muted">
            · {$t("space.stopped")}</span
          >{/if}
      {:else if root}
        <span class="muted"
          >{status?.ended?.[0] === root && status.ended[1]
            ? $t("space.stoppedNone")
            : $t("space.none")}</span
        >
      {/if}
      {#if error}<span class="error" role="alert">{error}</span>{/if}
    </div>
  </header>

  <div class="vol-row">
    <div class="drives" role="group" aria-label={$t("space.drives")}>
      {#each drives as d (d.root)}
        <button
          class="drive"
          class:active={d.root === root}
          aria-pressed={d.root === root}
          onclick={() => void choose(d.root, true)}
        >
          <span class="drive-ico"
            ><HardDrive class="size-4" aria-hidden="true" /></span
          >
          <span class="drive-text">
            <span class="drive-name">{d.root}</span>
            {#if d.total}<span class="drive-meta">{formatBytes(d.total)}</span
              >{/if}
          </span>
        </button>
      {:else}
        <span class="muted">{$t("space.noDrives")}</span>
      {/each}
    </div>
    <div class="cap">
      <div class="cap-labels">
        <span class="tabular-nums"
          >{formatBytes(capUsed)} {$t("stats.used")}</span
        >
        <span class="muted tabular-nums"
          >{$t("space.freeShort")} {drive ? formatBytes(drive.free) : "—"}</span
        >
      </div>
      <div
        class="cap-bar"
        role="meter"
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={drive && drive.total > 0
          ? Math.round((capUsed / drive.total) * 100)
          : 0}
        aria-label={$t("space.used", {
          n:
            drive && drive.total > 0
              ? Math.round((capUsed / drive.total) * 100)
              : 0,
        })}
      >
        {#if segments.length}
          {#each segments as seg (seg.name)}
            <i style={`width:${seg.width.toFixed(2)}%;background:${seg.tone}`}
            ></i>
          {/each}
        {:else if drive && drive.total > 0}
          <i
            class="plain"
            style={`width:${((1 - drive.free / drive.total) * 100).toFixed(1)}%`}
          ></i>
        {/if}
      </div>
    </div>
    <div class="actions">
      {#if scanning}
        <Button size="sm" variant="outline" onclick={() => void stop()}
          ><Square />{$t("space.stop")}</Button
        >
      {:else if root}
        <button class="scan" onclick={() => void startScan()}
          >{#if scan}<RefreshCw class="size-3.5" />{:else}<FolderSearch
              class="size-3.5"
            />{/if}{scan ? $t("space.rescan") : $t("space.scan")}</button
        >
      {/if}
    </div>
  </div>

  {#if scan && folder}
    <nav class="crumbs" aria-label={$t("space.crumbs")}>
      <button
        class="nav"
        onclick={() => go(-1)}
        disabled={!history.back.length}
        aria-label={$t("space.back")}
        title={$t("space.back")}><ArrowLeft class="size-3.5" /></button
      ><button
        class="nav"
        onclick={() => go(1)}
        disabled={!history.forward.length}
        aria-label={$t("space.forward")}
        title={$t("space.forward")}><ArrowRight class="size-3.5" /></button
      >
      <button onclick={() => navigate([])} disabled={!path.length}
        >{scan.root}</button
      >
      {#each path as name, i}
        <ChevronRight class="size-3.5 shrink-0 text-muted-foreground" /><button
          onclick={() => navigate(path.slice(0, i + 1))}
          disabled={i === path.length - 1}>{name}</button
        >
      {/each}
      <span class="dirs"
        >{$t("space.foldersN", {
          n: (folder.c?.filter((c) => c.d).length ?? 0).toLocaleString(),
        })}</span
      >
    </nav>
    {#if folder.s > 0}
      <div class="body">
        <div class="map-wrap">
          <SpaceMap
            {folder}
            root={scan.root}
            {path}
            sep={scan.sep}
            {hotKey}
            onHot={(key) => (hotKey = key)}
            {toneFor}
            onOpen={navigate}
            onMenu={(target, x, y) => (menu = { target, x, y })}
            onOther={(names, parent, block) =>
              (other = { names, parent, block })}
          />
          {#if other}
            {@const o = other}
            {@const s = scan}
            <OtherList
              title={$t("space.otherTitle", {
                name: o.names.at(-1) ?? s.root,
                n: o.block.count.toLocaleString(),
              })}
              fullPath={joinPath(s.root, o.names, s.sep)}
              parent={o.parent}
              block={o.block}
              onDrill={(name) => navigate([...o.names, name])}
              onMenu={(name, x, y) =>
                (menu = {
                  target: joinPath(s.root, [...o.names, name], s.sep),
                  x,
                  y,
                })}
              onClose={() => (other = null)}
            />
          {/if}
        </div>
        <aside class="folders" aria-label={$t("space.folders")}>
          <div class="f-head">
            <span>{$t("space.folders")}</span>
            <span>{$t("space.sizeDesc")}</span>
          </div>
          {#each entries as c, i (c.n)}
            <button
              class="f-row"
              class:over={hotKey === c.n}
              style={`--tone:${TONES[i % TONES.length]}`}
              disabled={!c.d}
              onmouseenter={() => (hotKey = c.n)}
              onmouseleave={() => (hotKey = null)}
              onfocus={() => (hotKey = c.n)}
              onblur={() => (hotKey = null)}
              onclick={() => navigate([...path, c.n])}
            >
              <span class="f-top">
                <i
                  class="swatch"
                  style={`background:${TONES[i % TONES.length]}`}
                ></i>
                <span class="fname ellipsis" title={c.n}>{c.n}</span>
                <span class="fsize tabular-nums">{formatBytes(c.s)}</span>
              </span>
              <span class="f-bot">
                <span class="fbar"
                  ><span
                    style={`width:${folder.s > 0 ? ((c.s / folder.s) * 100).toFixed(1) : 0}%;background:${TONES[i % TONES.length]}`}
                  ></span></span
                >
                <span class="fpct tabular-nums"
                  >{folder.s > 0
                    ? ((c.s / folder.s) * 100).toFixed(1)
                    : "0"}%</span
                >
              </span>
            </button>
          {/each}
          <div class="f-total">
            <span>{$t("space.total")}</span>
            <span class="tabular-nums">{formatBytes(folder.s)}</span>
          </div>
          <div class="legend" aria-label={$t("space.legend")}>
            {#each LEGEND as [kind, text] (kind)}<span
                ><i style={`background:${tileColor(kind, 2)}`}></i>{text}</span
              >{/each}
          </div>
        </aside>
      </div>
    {:else}
      <p class="empty">
        {folder.x ? $t("space.deniedFolder") : $t("space.emptyFolder")}
      </p>
    {/if}
    <footer class="foot">
      <span>{$t("space.hintDrill")}</span>
      <span class="muted">{$t("space.hint")}</span>
      <span>{$t("space.hintArea")}</span>
    </footer>
  {/if}

  {#if menu && menuPosition}
    {@const target = menu.target}
    <div
      class="menu context-menu"
      role="menu"
      bind:offsetWidth={menuWidth}
      bind:offsetHeight={menuHeight}
      style:left={`${menuPosition.left}px`}
      style:top={`${menuPosition.top}px`}
    >
      <button role="menuitem" onclick={() => void reveal(target)}
        >{$t("space.reveal")}</button
      >
      <button
        role="menuitem"
        class="close"
        aria-label={$t("space.closeMenu")}
        onresize={() => (menu = null)}
        onclick={() => (menu = null)}><X class="size-3.5" /></button
      >
    </div>
  {/if}
</section>

<style>
  .space {
    display: flex;
    flex-direction: column;
    gap: 10px;
    height: 100%;
    min-height: 0;
    padding: 21px 38px clamp(14px, 3vh, 27px);
  }
  /* The title never wraps; a long scan path truncates inside .status. */
  .head-row {
    display: flex;
    align-items: center;
    min-width: 0;
    justify-content: space-between;
    gap: 12px;
    height: 40px;
    margin-bottom: 11px;
    flex: none;
  }
  .count {
    flex-shrink: 0;
  }
  h2 {
    font-size: 25px;
    white-space: nowrap;
    flex-shrink: 0;
    font-weight: 540;
    letter-spacing: -0.045em;
    line-height: 1.2;
  }
  :global(html[lang^="zh"]) h2 {
    font-size: 23px;
  }
  .status {
    display: flex;
    align-items: center;
    gap: 4px;
    min-height: 18px;
    min-width: 0;
    flex: 1 1 auto;
    justify-content: flex-end;
    font-size: 12px;
    white-space: nowrap;
    overflow: hidden;
  }
  .current {
    margin-left: 8px;
    min-width: 0;
    flex: 0 1 auto;
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--muted-foreground);
    direction: rtl;
    text-align: left;
  }
  .pulse {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--primary);
    animation: pulse 1s ease-in-out infinite alternate;
    flex-shrink: 0;
  }
  @keyframes pulse {
    to {
      opacity: 0.3;
    }
  }
  .muted,
  .dirs {
    color: var(--muted-foreground);
  }
  .error {
    flex: 1 1 0;
    min-width: 160px;
    margin-left: 8px;
    white-space: normal;
    color: var(--destructive);
  }
  .vol-row {
    display: flex;
    align-items: center;
    gap: 22px;
    flex: none;
  }
  .drives {
    display: flex;
    gap: 8px;
    flex: none;
  }
  .drive {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 7px 12px;
    border-radius: 10px;
    border: 1px solid var(--border);
    background: color-mix(in srgb, var(--foreground) 4%, transparent);
    color: var(--muted-foreground);
  }
  /* Clean icon box next to the two-line label. */
  .drive-ico {
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    border-radius: 8px;
    background: color-mix(in oklab, var(--foreground) 6%, transparent);
    color: var(--muted-foreground);
    flex: none;
  }
  .drive.active .drive-ico {
    background: var(
      --fob-selected,
      color-mix(in oklab, var(--foreground) 10%, transparent)
    );
    color: var(--background);
  }
  .drive-text {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 1px;
  }
  .drive-name {
    font-size: 14px;
    font-weight: 620;
    color: var(--foreground);
  }
  .drive-meta {
    font-size: 11.5px;
  }
  .drive.active {
    border-color: color-mix(in oklab, var(--foreground) 30%, transparent);
    background: color-mix(in srgb, var(--fob-selected) 16%, transparent);
  }
  .cap {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .cap-labels {
    display: flex;
    justify-content: space-between;
    font-size: 12px;
  }
  .cap-bar {
    display: flex;
    height: 7px;
    border-radius: 4px;
    background: color-mix(in oklab, var(--foreground) 10%, transparent);
    overflow: hidden;
  }
  .cap-bar i {
    display: block;
    height: 100%;
    flex: none;
  }
  .cap-bar i.plain {
    background: var(--fob-cpu);
  }
  .scan {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 32px;
    padding: 0 12px;
    border-radius: var(--radius);
    border: 1px solid var(--border);
    background: color-mix(in srgb, var(--foreground) 4%, transparent);
    font-size: 13px;
    font-weight: 560;
  }
  .scan:hover {
    background: var(--accent);
  }
  :global([data-theme="TauCeti"]) .scan {
    background: var(--fob-selected);
    color: #101217;
    border-color: var(--fob-selected);
  }
  .actions {
    flex: none;
  }
  .crumbs {
    display: flex;
    align-items: center;
    gap: 2px;
    font-size: 12.5px;
    min-width: 0;
    overflow: hidden;
    flex: none;
    height: clamp(38px, 6.2vh, 56px);
    margin-top: 10px;
    border-top: 1px solid var(--divider);
  }
  .nav {
    display: inline-flex;
    align-items: center;
    padding: 2px 4px;
    border-radius: 4px;
  }
  .nav:disabled {
    opacity: 0.35;
  }
  .crumbs button {
    padding: 2px 6px;
    border-radius: 4px;
    white-space: nowrap;
    max-width: 260px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .crumbs button:not(:disabled):hover {
    background: var(--accent);
  }
  .crumbs button:disabled:not(.nav) {
    font-weight: 600;
    opacity: 1;
  }
  .dirs {
    margin-left: auto;
    padding-left: 12px;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
  .empty {
    flex: 1;
    display: grid;
    place-items: center;
    color: var(--muted-foreground);
    font-size: 13px;
  }
  .body {
    flex: 1;
    min-height: 0;
    display: flex;
    gap: 0;
  }
  .map-wrap {
    position: relative;
    flex: 1;
    min-height: 0;
    min-width: 0;
    display: flex;
  }
  .folders {
    flex: none;
    width: 344px;
    margin-left: 24px;
    padding-left: 24px;
    padding-right: 14px;
    border-left: 1px solid var(--divider);
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-height: 0;
    overflow-y: auto;
    scrollbar-gutter: stable;
  }
  .f-head {
    display: flex;
    justify-content: space-between;
    font-size: 15px;
    font-weight: 620;
    padding: 2px 8px 8px;
  }
  .f-head span:last-child {
    font-size: 12px;
    font-weight: 500;
    color: var(--muted-foreground);
  }
  .f-row {
    display: flex;
    flex-direction: column;
    gap: 5px;
    padding: 7px 8px;
    border-radius: 6px;
    text-align: left;
    width: 100%;
    transition:
      background 0.16s,
      box-shadow 0.16s;
  }
  .f-row:disabled {
    opacity: 0.45;
  }
  .f-row.over {
    background: color-mix(
      in srgb,
      var(--tone, var(--foreground)) 9%,
      transparent
    );
    box-shadow: 0 0 0 5px
      color-mix(in srgb, var(--tone, var(--foreground)) 9%, transparent);
  }
  .f-top {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .swatch {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    flex: none;
  }
  :global([data-theme="TauCeti"]) .swatch {
    border-radius: 1px;
  }
  .fname {
    font-size: 13px;
    min-width: 0;
  }
  .fsize {
    margin-left: auto;
    font-size: 13px;
    font-weight: 560;
    flex: none;
  }
  .f-bot {
    display: flex;
    align-items: center;
    gap: 8px;
    padding-left: 16px;
  }
  .fbar {
    flex: 1;
    height: 3px;
    border-radius: 2px;
    background: color-mix(in oklab, var(--foreground) 10%, transparent);
    overflow: hidden;
  }
  .fbar span {
    display: block;
    height: 100%;
    border-radius: 2px;
  }
  .fpct {
    font-size: 11px;
    color: var(--muted-foreground);
    flex: none;
    min-width: 38px;
    text-align: right;
  }
  .f-total {
    display: flex;
    justify-content: space-between;
    font-size: 13px;
    font-weight: 620;
    padding: 8px;
    margin-top: 4px;
    border-top: 1px solid var(--border);
  }
  .legend {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 10px;
    font-size: 10.5px;
    color: var(--muted-foreground);
    padding: 8px;
  }
  .legend span {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .legend i {
    width: 9px;
    height: 9px;
    border-radius: 2px;
    border: 1px solid color-mix(in oklab, var(--foreground) 18%, transparent);
  }
  .foot {
    min-height: clamp(18px, 3.78vh, 34px);
    display: flex;
    align-items: center;
    gap: 12px;
    font-size: 11.5px;
    color: var(--muted-foreground);
    flex: none;
  }
  .foot span:last-child {
    margin-left: auto;
  }
  .menu {
    position: fixed;
    z-index: 50;
    display: flex;
    align-items: center;
    white-space: nowrap;
  }
  .menu button {
    padding: 4px 10px;
    border-radius: 4px;
  }
  .menu button:hover {
    background: var(--accent);
  }
  .menu .close {
    padding: 4px;
  }
</style>
