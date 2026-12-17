<script lang="ts">
  import {
    squarify,
    blocks,
    joinPath,
    type SpaceNode,
    type Block,
  } from "$lib/utils/treemap.js";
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
  };
  const HEADER = 18;
  const PAD = 3;
  let width = $state(0);
  let height = $state(0);
  const tiles = $derived.by(() => {
    const out: Tile[] = [];
    const outer = squarify(
      blocks(folder, { area: width * height, maxItems: 250 }),
      (b) => b.size,
      { x: 0, y: 0, w: width, h: height },
      { last: (b) => !b.node },
    );
    for (const r of outer) {
      const names = r.item.node ? [...path, r.item.node.n] : path;
      const sync = names.join("/") + (r.item.node ? "" : "/*");
      out.push({
        key: sync,
        sync,
        block: r.item,
        parent: folder,
        names,
        depth: 1,
        ...r,
      });
      const inner = r.item.node;
      if (inner?.d && r.w >= 70 && r.h >= 44)
        for (const c of squarify(
          blocks(inner, {
            area: (r.w - 2 * PAD) * (r.h - HEADER - PAD),
            maxItems: 60,
          }),
          (b) => b.size,
          {
            x: r.x + PAD,
            y: r.y + HEADER,
            w: r.w - 2 * PAD,
            h: r.h - HEADER - PAD,
          },
          { last: (b) => !b.node },
        ))
          out.push({
            key: [...names, c.item.node?.n ?? "*"].join("/"),
            sync,
            block: c.item,
            parent: inner,
            names: c.item.node ? [...names, c.item.node.n] : names,
            depth: 2,
            ...c,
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
  function click(event: MouseEvent) {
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

<!-- svelte-ignore a11y_click_events_have_key_events -->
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
      {#if tile.w >= 44 && tile.h >= 16}
        <span class="name">{label(tile)}</span>
        {#if tile.h >= 32 && !(tile.depth === 1 && tile.block.node?.d && tile.h >= 44)}<span
            class="size">{formatBytes(tile.block.size)}</span
          >{:else if tile.depth === 1 && tile.block.node?.d}<span
            class="size head">{formatBytes(tile.block.size)}</span
          >{/if}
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
    background: var(--card);
    user-select: none;
  }
  .tile {
    position: absolute;
    box-sizing: border-box;
    overflow: hidden;
    padding: 2px 4px;
    border-radius: 8px;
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
      color-mix(in srgb, var(--tone) 19%, var(--card)),
      color-mix(in srgb, var(--tone) 7%, var(--card))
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
    border-color: color-mix(in oklab, var(--foreground) 12%, transparent);
    font-size: 10px;
    line-height: 12px;
    /* Transparent border + clipped background leaves a real gap between
       nested pieces and rounds each fill (soft-card look). */
    border: 2px solid transparent;
    background-clip: padding-box;
    border-radius: 6px;
  }
  :global([data-theme="TauCeti"]) .tile {
    border-radius: 4px;
  }
  :global([data-theme="TauCeti"]) .tile.inner {
    border-radius: 3px;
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
  :root.light .tile.hot .name {
    color: color-mix(in srgb, var(--tone) 58%, var(--foreground));
  }
  .tile:focus-visible {
    outline: 2px solid var(--ring, var(--primary));
    outline-offset: -2px;
  }
  .name,
  .size {
    display: block;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .tile:not(.inner).folder .name {
    font-weight: 600;
    padding-right: 64px;
  }
  .size {
    color: color-mix(in oklab, var(--foreground) 70%, transparent);
    font-variant-numeric: tabular-nums;
  }
  .size.head {
    position: absolute;
    top: 2px;
    right: 4px;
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
