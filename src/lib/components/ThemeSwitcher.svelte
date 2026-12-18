<script lang="ts">
  import { themeStore } from "$lib/stores/theme";
  import ThemeGallery from "./ThemeGallery.svelte";
  import { Button } from "$lib/components/ui/button/index.js";
  import * as Popover from "$lib/components/ui/popover/index.js";
  import { Palette } from "@lucide/svelte";
  import { t } from "$lib/i18n";
  let open = false;
</script>

<Popover.Root bind:open>
  <Popover.Trigger
    >{#snippet child({ props })}<Button
        {...props}
        variant="ghost"
        size="icon-sm"
        aria-label={$t("theme.current", { v: $themeStore.label })}
        title={$t("theme.current", { v: $themeStore.label })}
        ><Palette /></Button
      >{/snippet}</Popover.Trigger
  >
  <Popover.Content
    align="end"
    class="w-64 max-w-[calc(100vw-2rem)] max-h-[calc(100dvh-1rem)] overflow-y-auto gap-2 p-3.5 theme-pop"
  >
    <h2 class="px-2 pt-1 text-sm text-muted-foreground">
      {$t("theme.choose")}
    </h2>
    <ThemeGallery onselect={() => (open = false)} />
  </Popover.Content>
</Popover.Root>
