<script lang="ts">
  import {
    readableLayout,
    joinPath,
    type SpaceNode,
    type Block,
  } from "$lib/utils/treemap.js";
  import { Folder, ArrowUpRight } from "@lucide/svelte";
  import { tooltipLeft } from "$lib/utils/chart-cursor.js";
  import { formatBytes } from "$lib/utils";
  import { t } from "$lib/i18n";
  let {
    folder,
    root,
    path,
    sep,
    hotKey,
    onHot,
    toneFor,
    onOpen,
    onMenu,
    onOther,
  }: {
    folder: SpaceNode;
    root: string;
    path: string[];
    sep: string;
    /** Hover/focus sync key shared with the folder list. */
    hotKey: string | null;
    onHot: (key: string | null) => void;
    /** Aurora tone for a top-level folder name (shared source). */
    toneFor: (name: string) => string;
    onOpen: (names: string[]) => void;
    onMenu: (target: string, x: number, y: number) => void;
    onOther: (names: string[], parent: SpaceNode, block: Block) => void;
  } = $props();

  type Tile = {
    key: string;
    sync: string;
    block: Block;
    parent: SpaceNode;
    names: string[];
    depth: 1 | 2;
    x: number;
    y: number;
    w: number;
    h: number;
    head: number;
  };
  let width = $state(0);
  let height = $state(0);
  const tiles = $derived.by(() => {
    const out: Tile[] = [];
    // Outer directories: readability guard folds needle-thin or tiny blocks
    // into the rest block; 4px clean gaps between cards (x+2/y+2/w-4/h-4).
    const outer = readableLayout(
      folder,
      { x: 0, y: 0, w: width, h: height },
      { minW: 84, minH: 58, maxAspect: 5.5, maxItems: 18, keep: 2 },
    );
    for (const r of outer) {
      const names = r.item.node ? [...path, r.item.node.n] : path;
      const sync = r.item.node?.n ?? "/*";
      const x = r.x + 2;
      const y = r.y + 2;
      const w = r.w - 4;
      const h = r.h - 4;
      const head = h >= 120 ? 72 : 44;
      out.push({
        key: names.join("/") + (r.item.node ? "" : "/*"),
        sync,
        block: r.item,
        parent: folder,
        names,
        depth: 1,
        x,
        y,
        w,
        h,
        head,
      });
      const inner = r.item.node;
      // Inner kids only when the parent's content area can carry a readable
      // card; 8px side/bottom padding, kids start under the two-line header.
      const innerW = w - 16;
      const innerH = h - head - 8;
      if (inner?.d && innerW >= 115 && innerH >= 68)
        for (const c of readableLayout(
          inner,
          { x: 0, y: 0, w: innerW, h: innerH },
          { minW: 58, minH: 34, maxAspect: 4.8, maxItems: 10, keep: 1 },
        ))
          out.push({
            key: [...names, c.item.node?.n ?? "*"].join("/"),
            sync,
            block: c.item,
            parent: inner,
            names: c.item.node ? [...names, c.item.node.n] : names,
            depth: 2,
            x: x + 8 + c.x,
            y: y + head + c.y,
            w: c.w,
            h: c.h,
            head,
          });
    }
    return out;
  });
  /** The tone a tile paints with; folders use the shared sequence. */
  const tone = (tile: Tile) =>
    tile.block.node?.d
      ? toneFor(tile.names[path.length])
      : "var(--muted-foreground)";
  const label = (tile: Tile) =>
    tile.block.node
      ? tile.block.node.n
      : $t("space.other", { n: tile.block.count });

  let hover = $state<{ tile: Tile; x: number; y: number } | null>(null);
  let tipWidth = $state(0);
  let tipHeight = $state(0);
  const fullPath = (tile: Tile) => joinPath(root, tile.names, sep);
  function pick(event: Event): Tile | null {
    const el = (event.target as HTMLElement).closest("[data-tile]");
    return el ? (tiles[Number(el.getAttribute("data-tile"))] ?? null) : null;
  }
  function move(event: MouseEvent) {
    const tile = pick(event);
    const box = (event.currentTarget as HTMLElement).getBoundingClientRect();
    hover = tile
      ? { tile, x: event.clientX - box.left, y: event.clientY - box.top }
      : null;
    onHot(tile?.sync ?? null);
  }
  function focusTile(event: FocusEvent) {
    const tile = pick(event);
    onHot(tile?.sync ?? null);
  }
  function click(event: Event) {
    const tile = pick(event);
    if (!tile) return;
    const node = tile.block.node;
    if (!node) return onOther(tile.names, tile.parent, tile.block);
    const names = node?.d
      ? tile.names
      : tile.depth === 2
        ? node
          ? tile.names.slice(0, -1)
          : tile.names
        : null;
    if (names && names.length > path.length) onOpen(names);
  }
  function menu(event: MouseEvent) {
    const tile = pick(event);
    if (!tile) return;
    event.preventDefault();
    onMenu(fullPath(tile), event.clientX, event.clientY);
  }
  const tipLeft = $derived(
    hover ? tooltipLeft(hover.x, tipWidth, width, 12) : 0,
  );
  const tipTop = $derived(
    hover
      ? hover.y + 16 + tipHeight > height
        ? Math.max(0, hover.y - tipHeight - 10)
        : hover.y + 16
      : 0,
  );
  const share = (tile: Tile) =>
    tile.parent.s > 0
      ? ((tile.block.size / tile.parent.s) * 100).toFixed(1)
      : "0";
</script>

<div
  class="map"
  bind:clientWidth={width}
  bind:clientHeight={height}
  role="tree"
  tabindex="-1"
  aria-label={$t("space.mapAria")}
  onmousemove={move}
  onmouseleave={() => {
    hover = null;
    onHot(null);
  }}
  onfocusin={focusTile}
  onfocusout={() => onHot(null)}
  onkeydown={(event) => {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      click(event);
    }
  }}
  onclick={click}
  oncontextmenu={menu}
>
  {#each tiles as tile, i (tile.key)}
    <div
      class="tile"
      class:inner={tile.depth === 2}
      class:folder={tile.block.node?.d}
      class:toned={!!tile.block.node?.d}
      class:rest={!tile.block.node}
      class:hot={hotKey != null && hotKey === tile.sync && tile.depth !== 2}
      tabindex={tile.block.node?.d || !tile.block.node ? 0 : -1}
      data-tile={i}
      role="treeitem"
      aria-selected="false"
      aria-label={`${label(tile)} · ${formatBytes(tile.block.size)}`}
      style={`left:${tile.x}px;top:${tile.y}px;width:${tile.w}px;height:${tile.h}px;--tone:${tone(tile)}`}
    >
      {#if tile.depth === 1}
        {#if tile.w >= 44 && tile.h >= 40}
          <span class="head" class:small={tile.h < 120}>
            <span class="head-row">
              <span class="head-ic"><Folder aria-hidden="true" /></span>
              <span class="head-name">{label(tile)}</span>
              {#if tile.w >= 120 && tile.block.node?.d}
                <span class="head-arrow"
                  ><ArrowUpRight aria-hidden="true" /></span
                >
              {/if}
            </span>
            <span class="head-size">{formatBytes(tile.block.size)}</span>
          </span>
        {/if}
      {:else}
        <span class="in-body" class:tight={tile.h < 52}>
          <span class="in-name">{label(tile)}</span>
          {#if tile.h >= 52}
            <span class="in-size">{formatBytes(tile.block.size)}</span>
          {/if}
        </span>
      {/if}
    </div>
  {/each}
  {#if hover}
    <div
      class="tip"
      role="tooltip"
      bind:clientWidth={tipWidth}
      bind:clientHeight={tipHeight}
      style={`left:${tipLeft}px;top:${tipTop}px`}
    >
      <div class="path">{fullPath(hover.tile)}</div>
      {#if !hover.tile.block.node}<div>{label(hover.tile)}</div>{/if}
      <div>
        {formatBytes(hover.tile.block.size)} · {$t("space.shareOf", {
          v: share(hover.tile),
        })}
        {#if !hover.tile.block.node}· {$t("space.items", {
            n: hover.tile.block.count,
          })}{:else if hover.tile.block.node.d}· {$t("space.files", {
            n: hover.tile.block.node.f.toLocaleString(),
          })}{/if}
        {#if hover.tile.block.node?.x}· {$t("space.denied")}{/if}
      </div>
    </div>
  {/if}
</div>

<style>
  .map {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow: hidden;
    border-radius: 8px;
    background: transparent;
    user-select: none;
  }
  .tile {
    position: absolute;
    box-sizing: border-box;
    overflow: hidden;
    border-radius: var(--menu-radius);
    border: 1px solid color-mix(in oklab, var(--foreground) 14%, transparent);
    color: var(--foreground);
    font-size: 11px;
    line-height: 14px;
    cursor: default;
    transition:
      border-color 0.16s,
      box-shadow 0.16s,
      filter 0.16s;
  }
  .tile.folder,
  .tile.rest {
    cursor: pointer;
  }
  .tile.toned {
    background: linear-gradient(
      135deg,
      color-mix(in srgb, var(--tone) 30%, var(--card)),
      color-mix(in srgb, var(--tone) 12%, var(--card))
    );
    box-shadow: inset 0 1px 0 color-mix(in srgb, white 6%, transparent);
  }
  .tile.inner.toned {
    background: linear-gradient(
      135deg,
      color-mix(in srgb, var(--tone) 18%, var(--card)),
      color-mix(in srgb, var(--tone) 8%, var(--card))
    );
  }
  /* Light themes keep the tile gradient untouched on hover; the emphasis
     is the tone border, the inset ring and the darkened title. */
  :root.light .tile.toned {
    background: linear-gradient(
      135deg,
      color-mix(in srgb, var(--tone) 19%, var(--background)),
      color-mix(in srgb, var(--tone) 7%, var(--background))
    );
  }
  :root.light .tile.inner.toned {
    background: linear-gradient(
      135deg,
      color-mix(in srgb, var(--tone) 12%, var(--card)),
      color-mix(in srgb, var(--tone) 5%, var(--card))
    );
  }
  .tile.inner {
    /* Transparent border + clipped background leaves the 3px gap between
       nested cards and rounds each fill. */
    border: 3px solid transparent;
    background-clip: padding-box;
    border-radius: 6px;
    display: flex;
  }
  :global([data-theme="TauCeti"]) .tile {
    border-radius: 5px;
  }
  :global([data-theme="TauCeti"]) .tile.inner {
    border-radius: 3px;
  }
  .head {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 15px 16px 0;
  }
  .head.small {
    padding: 8px 10px 0;
  }
  .head-row {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .head-ic {
    display: inline-flex;
    color: var(--tone);
    flex: none;
  }
  .head-ic :global(svg) {
    width: 14px;
    height: 14px;
  }
  .head-name {
    font-size: 16px;
    line-height: 1.25;
    font-weight: 550;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }
  .head.small .head-name {
    font-size: 13.5px;
  }
  .head-arrow {
    display: inline-flex;
    color: var(--tone);
    margin-left: auto;
    flex: none;
  }
  .head-arrow :global(svg) {
    width: 13px;
    height: 13px;
  }
  .head-size {
    font-size: 13px;
    color: color-mix(in srgb, var(--foreground) 82%, transparent);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .in-body {
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    gap: 2px;
    padding: 8px 10px;
    min-width: 0;
  }
  .in-body.tight {
    padding: 5px 8px;
  }
  .in-name {
    font-size: 12.5px;
    font-weight: 540;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .in-size {
    font-size: 11.5px;
    color: color-mix(in oklab, var(--foreground) 62%, transparent);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .tile.rest {
    background: repeating-linear-gradient(
      135deg,
      color-mix(in oklab, var(--muted-foreground) 18%, var(--card)) 0 6px,
      color-mix(in oklab, var(--muted-foreground) 28%, var(--card)) 6px 12px
    );
  }
  /* Parent and child tiles are siblings in absolute positioning: children
     must always paint above the directory that contains them, including
     while the parent is hovered (hot). The hover glow stays on the parent
     itself, never lifting it over its children. */
  .tile:not(.inner) {
    z-index: 1;
  }
  .tile.inner {
    z-index: 2;
  }
  .tile.hot {
    z-index: 1;
    border-color: var(--tone);
  }
  :root:not(.light) .tile.hot {
    filter: brightness(1.07);
    box-shadow: 0 0 0 1px var(--tone);
  }
  :root.light .tile.hot {
    box-shadow:
      inset 0 0 0 1px var(--tone),
      0 3px 9px color-mix(in srgb, var(--tone) 13%, transparent);
  }
  :root.light .tile.hot .head-name,
  :root.light .tile.hot .in-name {
    color: color-mix(in srgb, var(--tone) 58%, var(--foreground));
  }
  .tile:focus-visible {
    outline: 2px solid var(--ring, var(--primary));
    outline-offset: -2px;
  }

  .tip {
    position: absolute;
    z-index: 10;
    max-width: min(480px, 90%);
    padding: 6px 8px;
    border-radius: 6px;
    border: 1px solid var(--border);
    background: var(--popover);
    color: var(--popover-foreground);
    font-size: 11.5px;
    line-height: 16px;
    pointer-events: none;
    box-shadow: 0 4px 14px rgb(0 0 0 / 0.18);
    font-variant-numeric: tabular-nums;
  }
  .path {
    font-weight: 600;
    word-break: break-all;
  }
</style>
