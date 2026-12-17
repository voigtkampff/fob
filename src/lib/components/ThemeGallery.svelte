<script lang="ts">
  import ThemeDots from "./ThemeDots.svelte";
  import TauCetiMark from "./TauCetiMark.svelte";
  import { t } from "$lib/i18n";
  import { themeStore, settingsStore } from "$lib/stores";
  import { themes } from "$lib/definitions";
  import { matchesTheme } from "$lib/utils/theme-search.js";
  import { THEME_GROUPS } from "$lib/constants";
  import { Button } from "$lib/components/ui/button/index.js";
  import { Input } from "$lib/components/ui/input/index.js";
  import { Check, Search } from "@lucide/svelte";
  export let onselect: () => void = () => {};
  export let embedded = false;
  let query = "";
  $: groupName = (label: string) =>
    ({
      Dark: $t("theme.dark"),
      Light: $t("theme.light"),
    })[label] ?? label;
  $: filtered = THEME_GROUPS.map((group) => ({
    ...group,
    themes: group.themes.filter((name) =>
      matchesTheme(themes[name].label, query),
    ),
  })).filter((group) => group.themes.length);
  function select(name: string) {
    themeStore.setTheme(name);
    onselect();
    query = "";
  }
  // Window backdrop blur: 0 = fully opaque glass, 100 = most desktop blur.
  $: blur = $settingsStore?.behavior?.mainBlur ?? 50;
  $: tauCeti = $themeStore.name === "TauCeti";
  function setBlur(value: number) {
    settingsStore.updateConfig({
      behavior: { ...$settingsStore.behavior, mainBlur: value },
    });
  }
</script>

<div class="relative">
  <Search
    class="pointer-events-none absolute left-3 top-2.5 size-4 text-muted-foreground"
  /><Input
    aria-label={$t("theme.find")}
    placeholder={$t("theme.findPlaceholder")}
    bind:value={query}
    class="pl-9"
  />
</div>
<div
  class={`mt-3 space-y-4 pr-1 ${embedded ? "" : "max-h-[min(55vh,440px)] overflow-y-auto"}`}
>
  {#each filtered as group}<div>
      <h3 class="mb-1 px-2 text-xs font-medium text-muted-foreground">
        {groupName(group.label)}
      </h3>
      <div class="grid grid-cols-2 gap-1">
        {#each group.themes as name}{@const theme = themes[name]}<Button
            variant={$themeStore.name === name ? "secondary" : "ghost"}
            size="sm"
            class="h-auto min-h-9 justify-start gap-2 py-2 text-xs"
            aria-pressed={$themeStore.name === name}
            onclick={() => select(name)}
            ><ThemeDots {theme} />{#if name === "TauCeti"}<span
                data-theme="TauCeti"
                style="--mark-width: 30px"
                class="flex"><TauCetiMark /></span
              >{/if}{theme.label}{#if $themeStore.name === name}<Check
                class="ml-auto size-3"
              />{/if}</Button
          >{/each}
      </div>
    </div>{:else}<p class="p-3 text-center text-sm text-muted-foreground">
      {$t("theme.none")}
    </p>{/each}
</div>
<div class="mt-3 border-t border-border px-2 pt-3">
  <div class="flex items-center justify-between gap-3 text-xs">
    <label for="main-blur" class="font-medium text-muted-foreground">
      {$t("theme.backdropBlur")}
    </label>
    <span class="tabular-nums text-muted-foreground">{blur}%</span>
  </div>
  <input
    id="main-blur"
    type="range"
    min="0"
    max="100"
    class="mt-2 w-full disabled:opacity-40"
    style="accent-color: var(--primary)"
    disabled={tauCeti}
    value={blur}
    oninput={(e) => setBlur(Number(e.currentTarget.value))}
  />
  {#if tauCeti}<p class="mt-1 text-[11px] text-muted-foreground">
      {$t("theme.backdropBlurTauCeti")}
    </p>{/if}
</div>
