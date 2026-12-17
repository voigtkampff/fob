<script lang="ts">
  // winperf: the legacy process details sheet. The body is shared with the
  // Aurora drawer (process/ProcessDetailBody.svelte); the sheet keeps its own
  // focus/scroll behaviour on top.
  import { tick } from "svelte";
  import type { Process } from "$lib/types";
  import ProcessIcon from "../process/ProcessIcon.svelte";
  import ProcessDetailBody from "../process/ProcessDetailBody.svelte";
  import * as Sheet from "$lib/components/ui/sheet/index.js";
  import { t } from "$lib/i18n";
  import { statusLabel } from "$lib/utils/process-status";
  export let show = false;
  export let process: Process | null = null;
  export let onClose: () => void;
  export let processes: Process[] = [];
  export let onShowDetails: (process: Process) => void;
  export let onKillProcess: ((process: Process) => void) | null = null;
  let detail: HTMLDivElement | null = null;

  $: if (show)
    void tick().then(() => {
      detail?.scrollTo({ top: 0 });
      detail?.querySelector<HTMLElement>("[data-slot=sheet-title]")?.focus();
    });
</script>

<Sheet.Root
  open={show}
  onOpenChange={(open) => {
    if (!open) onClose();
  }}
  ><Sheet.Content
    bind:ref={detail}
    class="gap-6 overflow-y-auto p-6 *:shrink-0 data-[side=right]:w-full data-[side=right]:sm:max-w-3xl"
    ><Sheet.Header class="p-0"
      ><div class="flex items-start gap-3 pr-8">
        <div
          class="flex size-12 shrink-0 items-center justify-center rounded-xl border border-border bg-muted"
        >
          <ProcessIcon
            pid={process?.pid}
            startTime={process?.start_time}
            size={28}
          />
        </div>
        <div class="min-w-0">
          <Sheet.Title tabindex={-1} class="break-all text-xl outline-none"
            >{process?.name || $t("pd.gone")}</Sheet.Title
          ><Sheet.Description
            >{process
              ? `PID ${process.pid} · ${statusLabel(process.status, $t)}`
              : $t("pd.goneNote")}</Sheet.Description
          >
        </div>
      </div></Sheet.Header
    ><ProcessDetailBody
      bind:process
      {processes}
      {onShowDetails}
      onKillProcess={onKillProcess
        ? (target) => {
            onClose();
            onKillProcess?.(target);
          }
        : null}
    /></Sheet.Content
  ></Sheet.Root
>
