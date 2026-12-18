<script lang="ts">
  import SettingsWindow from "$lib/components/SettingsWindow.svelte";
  import AppInfo from "$lib/components/AppInfo.svelte";
  import { emit } from "@tauri-apps/api/event";
  import { invoke } from "@tauri-apps/api/core";
  import { t } from "$lib/i18n";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { mainRefresh } from "$lib/utils/main-refresh.js";
  import { get } from "svelte/store";
  import { settingsStatus } from "$lib/stores/settings";
  import {
    startMonitoringPreferences,
    monitoringPreferencesError,
    retryMonitoringPreferences,
  } from "$lib/stores/monitoring-preferences";
  import MenuBarOverview from "$lib/components/MenuBarOverview.svelte";
  import OverlayBar from "$lib/components/OverlayBar.svelte";
  import Dashboard from "$lib/components/dashboard/Dashboard.svelte";
  import CardDetail from "$lib/components/dashboard/CardDetail.svelte";
  import SystemDetail from "$lib/components/dashboard/SystemDetail.svelte";
  import DiskHealth from "$lib/components/dashboard/DiskHealth.svelte";
  import AuroraDrawer from "$lib/components/dashboard/AuroraDrawer.svelte";
  import {
    drawerOpen,
    drawerBack,
    drawerForward,
    drawerClose,
    type DetailKind,
    type DrawerNav,
  } from "$lib/components/dashboard/detail";
  import ProcessDetailBody from "../lib/components/process/ProcessDetailBody.svelte";
  import { topBy } from "$lib/utils/dashboard.js";
  import SpacePage from "$lib/components/space/SpacePage.svelte";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { onMount, onDestroy } from "svelte";
  import {
    debounce,
    filterProcesses,
    sortProcesses,
    searchHasPortQuery,
  } from "$lib/utils";
  import {
    StatsBar,
    ToolBar,
    PaginationControls,
    TitleBar,
    ProcessTable,
    KillProcessModal,
  } from "$lib/components/index";
  import { themeStore, settingsStore, processStore } from "$lib/stores/index";
  import { bindGlass } from "$lib/stores/theme";
  import { column_definitions } from "$lib/definitions/columns";
  import { moveNextTo, normalizeOrder } from "$lib/utils/layout-order.js";
  import { manualWidths } from "$lib/utils/table-layout.js";
  import type { Process, ProcessIdentity } from "$lib/types";
  import {
    buildProcessTree,
    paginateProcessTree,
  } from "$lib/utils/process-tree.js";

  $: ({
    processes,
    systemStats,
    gpus,
    resourceHistory,
    portError,
    error,
    searchTerm,
    isLoading,
    currentPage,
    pinnedProcesses,
    showConfirmModal,
    processToKill,
    isKilling,
    isFrozen,
    sortConfig,
  } = $processStore);

  const view =
    typeof window !== "undefined"
      ? new URLSearchParams(window.location.search).get("view")
      : null;
  const companion = view === "companion";
  const overlay = view === "overlay";
  const auxiliary =
    companion || overlay || view === "settings" || view === "about";
  let mounted = false;
  let disposed = false;
  const listeners: UnlistenFn[] = [];
  let intervalId: NodeJS.Timeout;
  let cachedFilteredProcesses: Process[] = [];
  let cachedSortedProcesses: Process[] = [];
  let expandedProcesses = new Set<string>();
  // Fob 0.7.12: Fob starts on the Processes tab, and open_main (tray,
  // hotkey, double-click) brings it back there ("open-page").
  let tab: "dashboard" | "processes" | "space" = "processes";
  /** Aurora drawer navigation history (stack + cursor, see detail.ts). */
  let nav: DrawerNav = { stack: [], index: -1 };
  $: detail = nav.stack[nav.index] ?? null;
  function openDetail(kind: DetailKind) {
    if (kind !== detail) nav = drawerOpen(nav, kind);
  }
  function closeDetail() {
    nav = drawerClose(nav);
    if ($processStore.showInfoModal) processStore.closeProcessDetails();
  }
  /** The storage panel's health link opens the dedicated drawer. */
  function openDiskHealth() {
    tab = "dashboard";
    openDetail("diskHealth");
  }

  /** Live glass strength: the ThemeGallery slider writes mainBlur; the
   * store subscription maps it to --surface-alpha and tells the window when
   * the native blur (Acrylic) still makes sense (never at 0, never on
   * TauCeti). */
  // The companion window owns its own --surface-alpha (the miniBlur
  // slider); bindGlass would keep overwriting it from mainBlur.
  if (!auxiliary || view === "settings" || view === "about")
    onDestroy(bindGlass());
  function openProcessFromOverview(p: { pid: number }) {
    const full = $processStore.processes.find((x) => x.pid === p.pid);
    if (full) showProcessDetails(full);
  }
  function showProcessDetails(process: Process) {
    processStore.showProcessDetails(process);
    openDetail("process");
  }

  function setProcessView(view: "flat" | "tree") {
    settingsStore.updateConfig({
      behavior: { ...$settingsStore.behavior, processView: view },
    });
    processStore.setCurrentPage(1);
  }

  function toggleExpansion(key: string) {
    const next = new Set(expandedProcesses);
    if (next.has(key)) next.delete(key);
    else next.add(key);
    expandedProcesses = next;
  }

  // Initialize filters object for the new FilterToggle
  let filters = {
    cpu: { operator: ">", value: 50, enabled: false },
    gpu: { operator: ">", value: 1, enabled: false },
    ram: { operator: ">", value: 100, enabled: false },
    runtime: { operator: ">", value: 60, enabled: false },
    status: { values: [], enabled: false },
  };

  const [nameColumn, ...movableColumns] = column_definitions;
  const COLUMN_IDS = movableColumns.map((col) => col.id as string);
  function saveOrder(
    key: "columnOrder" | "dashboardCards" | "processCards",
    order: string[],
  ) {
    settingsStore.updateConfig({
      behavior: { ...$settingsStore.behavior, [key]: order },
    });
  }
  const ALL_COLUMN_IDS = column_definitions.map((col) => col.id as string);
  function saveWidths(widths: Record<string, number>) {
    settingsStore.updateConfig({
      behavior: { ...$settingsStore.behavior, columnWidths: widths },
    });
  }
  $: columnOrder = normalizeOrder(
    $settingsStore.behavior.columnOrder,
    COLUMN_IDS,
  );
  $: columns = [
    nameColumn,
    ...columnOrder.map((id) => movableColumns.find((col) => col.id === id)!),
  ].map((col) => ({
    ...col,
    visible:
      col.required ||
      ($settingsStore.appearance.columnVisibility[col.id] ?? col.visible),
  }));
  $: itemsPerPage = $settingsStore.behavior.itemsPerPage;
  $: refreshRate = $settingsStore.behavior.refreshRate;
  $: processStore.setGpuDetails(
    (!!$settingsStore.appearance.columnVisibility.gpu_usage ||
      filters.gpu.enabled) &&
      !auxiliary,
  );
  $: processView = $settingsStore.behavior.processView ?? "flat";
  $: searchActive =
    searchTerm.trim().length > 0 ||
    Object.values(filters).some((filter) => filter.enabled);

  let filterTimer: ReturnType<typeof setTimeout>;
  let query = "";
  $: showingTable = !auxiliary && tab === "processes";
  const debouncedPortRefresh = debounce(() => {
    processStore.getProcesses();
  }, 150);

  $: {
    clearTimeout(filterTimer);
    if (searchTerm && showingTable) {
      filterTimer = setTimeout(() => (query = searchTerm), 100);
    } else {
      query = searchTerm;
    }
  }
  $: cachedFilteredProcesses = !showingTable
    ? []
    : searchActive
      ? filterProcesses(processes, query, filters)
      : processes;

  // Collect sockets as soon as the query becomes a port search, not on the next tick
  $: if (
    mounted &&
    !isFrozen &&
    showingTable &&
    searchHasPortQuery(searchTerm)
  ) {
    debouncedPortRefresh();
  }

  $: cachedSortedProcesses =
    showingTable && processView === "flat"
      ? sortProcesses(cachedFilteredProcesses, sortConfig, pinnedProcesses)
      : [];
  $: tree =
    showingTable && processView === "tree"
      ? buildProcessTree(
          sortProcesses(processes, sortConfig, pinnedProcesses),
          expandedProcesses,
          searchActive
            ? new Set(cachedFilteredProcesses.map((process) => process.pid))
            : null,
          { sortConfig, pinnedProcesses },
        )
      : { rows: [], rootCount: 0 };
  $: treePage = paginateProcessTree(tree, currentPage, itemsPerPage);
  $: totalPages =
    processView === "tree"
      ? treePage.totalPages
      : Math.max(1, Math.ceil(cachedFilteredProcesses.length / itemsPerPage));
  $: if (showingTable && currentPage > totalPages)
    processStore.setCurrentPage(totalPages);
  $: paginatedProcesses = cachedSortedProcesses.slice(
    (currentPage - 1) * itemsPerPage,
    currentPage * itemsPerPage,
  );

  // Reset the actual store page when search, filtering or page size changes.
  // Keeping only the destructured local page at 1 lets the next store read undo it.
  $: {
    searchTerm;
    itemsPerPage;
    filters;
    processStore.setCurrentPage(1);
  }
  function clearSearchAndFilters() {
    processStore.setSearchTerm("");
    filters = {
      cpu: { ...filters.cpu, enabled: false },
      gpu: { ...filters.gpu, enabled: false },
      ram: { ...filters.ram, enabled: false },
      runtime: { ...filters.runtime, enabled: false },
      status: { values: [], enabled: false },
    };
  }

  const refresh = mainRefresh(() => processStore.getProcesses());
  $: {
    if (intervalId) clearInterval(intervalId);
    if (mounted && !auxiliary && !isFrozen) {
      // Use adaptive refresh rate - slightly slower for 1s to reduce CPU usage
      const adaptiveRefreshRate = refreshRate === 1000 ? 1500 : refreshRate;
      intervalId = setInterval(async () => {
        // winperf: no reads while the main window is hidden to the tray or
        // minimized (the mini window polls on its own); `refresh.shown`
        // catches up when the window comes back.
        let onScreen = true;
        try {
          const win = getCurrentWindow();
          onScreen = (await win.isVisible()) && !(await win.isMinimized());
        } catch {
          /* Browser preview: always poll. */
        }
        refresh.tick(onScreen);
      }, adaptiveRefreshRate);
    }
  }

  onMount(() => {
    if (auxiliary) {
      if (!companion && !overlay) themeStore.init();
      // Language (and other settings) for the mini and About windows; the
      // settings window initialises its own store.
      if (view !== "settings" && !overlay) void settingsStore.init();
      return;
    }
    themeStore.init();
    void (async () => {
      await settingsStore.init(true);
      const stopPreferences = await startMonitoringPreferences();
      const stopRuntimeError = monitoringPreferencesError.subscribe((error) => {
        void emit("preferences-runtime-error", error);
      });
      const stopRetry = await listen("preferences-runtime-retry", async () => {
        await settingsStore.retry(true);
        await retryMonitoringPreferences();
      });
      const stopStatus = await listen(
        "preferences-runtime-status-request",
        () => {
          void emit(
            "preferences-runtime-error",
            get(monitoringPreferencesError),
          );
        },
      );
      if (disposed) {
        [stopPreferences, stopRuntimeError, stopRetry, stopStatus].forEach(
          (stop) => stop(),
        );
        return;
      }
      listeners.push(stopPreferences, stopRuntimeError, stopRetry, stopStatus);
      mounted = true;
      const stopControl = await listen("monitor-control", () => {
        void processStore.refreshControl();
      });
      // Every way back (tray, mini window, hotkey, second launch, taskbar)
      // focuses the window.
      const stopFocus = await getCurrentWindow().onFocusChanged(
        ({ payload }) => {
          if (payload && !isFrozen) refresh.shown();
        },
      );
      const stopPage = await listen<string>("open-page", ({ payload }) => {
        if (payload === "space" || payload === "processes") {
          closeDetail();
          tab = payload;
        }
      });
      const stopOpen = await listen<ProcessIdentity>(
        "open-process",
        async ({ payload }) => {
          await processStore.refreshControl();
          const process = $processStore.processes.find(
            (p) =>
              p.pid === payload.pid &&
              p.start_time === payload.start_time &&
              p.environment_id === payload.environment_id,
          );
          if (process) showProcessDetails(process);
          else
            processStore.update((state) => ({
              ...state,
              error: get(t)("proc.gone"),
            }));
        },
      );
      if (disposed) {
        stopControl();
        stopFocus();
        stopPage();
        stopOpen();
        return;
      }
      listeners.push(stopControl, stopFocus, stopPage, stopOpen);
      await processStore.getProcesses();
      if (!disposed) processStore.setIsLoading(false);
    })();
  });

  onDestroy(() => {
    disposed = true;
    clearTimeout(filterTimer);
    if (intervalId) clearInterval(intervalId);
    listeners.forEach((stop) => stop());
  });
</script>

<svelte:window
  onkeydown={(event) => {
    if (
      event.key === "Escape" &&
      !event.defaultPrevented &&
      detail &&
      !showConfirmModal
    )
      closeDetail();
    // Ctrl+, opens settings (there is no native menu bar to carry it).
    if (event.key === "," && (event.ctrlKey || event.metaKey) && !auxiliary) {
      event.preventDefault();
      void invoke("open_settings");
    }
  }}
/>

{#if view === "settings"}
  <SettingsWindow />
{:else if view === "about"}
  <AppInfo />
{:else if companion}
  <MenuBarOverview />
{:else if overlay}
  <OverlayBar />
{:else if isLoading}
  <div class="loading-container">
    <div class="loading-content">
      <img src="/fob.svg" alt="Fob" class="logo" />
    </div>
  </div>
{:else}
  <div class="app-container">
    <div class="grain" aria-hidden="true"></div>
    <TitleBar
      {isFrozen}
      onPause={processStore.setIsFrozen}
      {tab}
      onTab={(next) => (tab = next)}
    />
    {#if tab === "space"}
      <main class="space-main tab-in"><SpacePage /></main>
    {:else if tab === "dashboard"}
      <main class="tab-in">
        {#if error}<div class="alert" role="alert">{error}</div>{/if}
        {#if systemStats}
          <Dashboard
            extra={$processStore.extra}
            {systemStats}
            {gpus}
            history={resourceHistory}
            {processes}
            onOpen={openDetail}
            onOpenProcess={openProcessFromOverview}
            onViewAll={() => (tab = "processes")}
          />
        {/if}
      </main>
    {:else}
      <main class="tab-in proc-page">
        <ToolBar
          bind:searchTerm={$processStore.searchTerm}
          totalProcesses={processes.length}
          matchingProcesses={cachedFilteredProcesses.length}
          viewMode={processView}
          onViewChange={setProcessView}
          onClearFilters={clearSearchAndFilters}
          bind:filters
          {columns}
        />

        {#if systemStats}
          <StatsBar
            {systemStats}
            {gpus}
            history={resourceHistory}
            onOpenDetail={openDetail}
          />
        {/if}

        {#if error || portError || $settingsStatus.error || $monitoringPreferencesError}
          <div class="alert" role="alert">
            {error ||
              portError ||
              $settingsStatus.error ||
              $monitoringPreferencesError}
          </div>
        {/if}

        <ProcessTable
          onClearFilters={clearSearchAndFilters}
          processes={paginatedProcesses}
          {columns}
          {systemStats}
          {sortConfig}
          {pinnedProcesses}
          viewMode={processView}
          treeRows={treePage.rows}
          {searchActive}
          expandedCount={expandedProcesses.size}
          onCollapseAll={() => (expandedProcesses = new Set())}
          onToggleExpand={toggleExpansion}
          onToggleSort={processStore.toggleSort}
          onMoveColumn={(id, target, after) =>
            saveOrder(
              "columnOrder",
              moveNextTo(columnOrder, id, target, after),
            )}
          savedWidths={$settingsStore.behavior.columnWidths}
          onResizeColumn={(id, width) =>
            saveWidths({
              ...manualWidths(
                $settingsStore.behavior.columnWidths,
                ALL_COLUMN_IDS,
              ),
              [id]: width,
            })}
          onResetColumn={(id) =>
            saveWidths(
              Object.fromEntries(
                Object.entries(
                  manualWidths(
                    $settingsStore.behavior.columnWidths,
                    ALL_COLUMN_IDS,
                  ),
                ).filter(([key]) => key !== id),
              ),
            )}
          onTogglePin={processStore.togglePin}
          onShowDetails={showProcessDetails}
          onKillProcess={processStore.confirmKillProcess}
        />
        <PaginationControls
          bind:itemsPerPage
          bind:currentPage={$processStore.currentPage}
          {totalPages}
          totalResults={processView === "tree"
            ? tree.rootCount
            : cachedFilteredProcesses.length}
          resultLabel={processView === "tree"
            ? $t(tree.rootCount === 1 ? "page.family" : "page.families", {
                n: tree.rootCount.toLocaleString(),
              })
            : $t("page.range", {
                a: (currentPage - 1) * itemsPerPage + 1,
                b: Math.min(
                  currentPage * itemsPerPage,
                  cachedFilteredProcesses.length,
                ),
                n: cachedFilteredProcesses.length.toLocaleString(),
              })}
        />
      </main>
    {/if}
    <AuroraDrawer
      kind={detail}
      canBack={nav.index > 0}
      canForward={nav.index < nav.stack.length - 1}
      {isFrozen}
      statusText={isFrozen
        ? $t("mini.paused")
        : `${$t("mini.live")} · ${Math.round(
            ($settingsStore?.behavior?.refreshRate ?? 1000) / 1000,
          )}s`}
      pidText={detail === "process" && $processStore.selectedProcess
        ? `PID ${$processStore.selectedProcess.pid}`
        : ""}
      onBack={() => (nav = drawerBack(nav))}
      onForward={() => (nav = drawerForward(nav))}
      onClose={closeDetail}
      onNavigate={openDetail}
      onPause={processStore.setIsFrozen}
    >
      {#snippet children(kind: DetailKind)}
        {#if kind === "system" && systemStats}
          <SystemDetail
            stats={systemStats}
            {gpus}
            started={$processStore.extra?.started ?? null}
            capturedAt={$processStore.capturedAt}
          />
        {:else if kind === "diskHealth"}
          <DiskHealth onBackStorage={() => openDetail("storage")} />
        {:else if kind === "process"}
          {#if $processStore.selectedProcess}
            <ProcessDetailBody
              process={$processStore.selectedProcess}
              {processes}
              onShowDetails={showProcessDetails}
              onKillProcess={processStore.confirmKillProcess}
            />
          {:else}
            <p class="drawer-note">{$t("pd.goneNote")}</p>
          {/if}
        {:else if systemStats}
          <CardDetail
            {kind}
            {systemStats}
            {gpus}
            history={resourceHistory}
            sensors={$processStore.extra?.sensors?.sensors ?? []}
            throttle={$processStore.extra?.sensors?.throttle ?? null}
            sources={$processStore.extra?.sensors?.sources ?? []}
            commit={$processStore.extra?.commit ?? null}
            netApps={$processStore.extra?.net_apps ?? null}
            lists={{
              cpu:
                kind === "cpu" ? topBy(processes, (p) => p.cpu_usage, 5) : [],
              gpu:
                kind === "gpu"
                  ? topBy(
                      processes,
                      (p) =>
                        p.gpu_usage != null && p.gpu_usage > 0
                          ? p.gpu_usage
                          : null,
                      5,
                    )
                  : [],
              memory:
                kind === "memory"
                  ? topBy(processes, (p) => p.memory_usage, 5)
                  : [],
            }}
            embedded
            onOpenDiskHealth={() => openDetail("diskHealth")}
            onOpenProcess={(pid) => openProcessFromOverview({ pid })}
            onShowAll={() => {
              closeDetail();
              tab = "processes";
            }}
            onBack={closeDetail}
            onSpace={() => {
              closeDetail();
              tab = "space";
            }}
          />
        {/if}
      {/snippet}
    </AuroraDrawer>
  </div>
{/if}

<KillProcessModal
  show={showConfirmModal}
  process={processToKill}
  {isKilling}
  onClose={processStore.closeConfirmKill}
  onConfirm={processStore.handleConfirmKill}
/>

<style>
  /* Main window enter: 12px rise + .986→1 scale, 230ms. */
  .app-container {
    animation: window-in 230ms var(--ease-aurora);
  }
  @keyframes window-in {
    from {
      transform: translateY(12px) scale(0.986);
      opacity: 0.4;
    }
    to {
      transform: translateY(0) scale(1);
      opacity: 1;
    }
  }
  /* Tab switch: 15px slide-in, 180ms; keyed remount only, so sample
     refreshes never replay it. */
  .tab-in {
    animation: tab-in 180ms var(--ease-aurora);
  }
  @keyframes tab-in {
    from {
      opacity: 0;
      transform: translateX(15px);
    }
  }
  .drawer-note {
    padding-top: 20px;
    font-size: 13px;
    color: var(--muted-foreground);
  }
  main {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
    overflow: hidden;
  }
  /* Processes page: the same 38px side margins as the overview and space
     pages; every block inside keeps its edges flush with them. */
  .proc-page {
    padding: 0 38px;
  }
  .app-container {
    height: 100vh;
    display: flex;
    flex-direction: column;
    position: relative;
  }
  .alert {
    margin: 8px 16px;
    padding: 8px 12px;
    border: 1px solid var(--destructive);
    border-radius: var(--radius);
    background: color-mix(in srgb, var(--destructive) 8%, var(--background));
    color: var(--destructive);
    font-size: 13px;
  }
  .loading-container {
    height: 100vh;
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--background);
  }
  .loading-content {
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .logo {
    width: 96px;
    height: 96px;
    filter: drop-shadow(
      0 0 18px color-mix(in srgb, var(--primary) 35%, transparent)
    );
  }
</style>
