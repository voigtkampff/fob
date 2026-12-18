<script lang="ts">
  import type { Theme } from "$lib/types";
  let { theme, large = false }: { theme: Theme; large?: boolean } = $props();
</script>

<span
  class="flex shrink-0 gap-0.5 overflow-hidden"
  class:rounded-sm={large && theme.name !== "TauCeti"}
  aria-hidden="true"
  >{#each [theme.colors.blue, theme.colors.lavender, theme.colors.teal] as color}<span
      class={large ? "h-[17px] w-[10px]" : "size-2"}
      class:rounded-full={!large && theme.name !== "TauCeti"}
      style:background={color}
    ></span>{/each}</span
>
