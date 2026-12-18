import { get, writable } from "svelte/store";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { AppConfig } from "$lib/types";
import { DEFAULT_CONFIG } from "$lib/definitions/settings";
import { changedLeaves, mergePreferences } from "$lib/utils/settings-patch.js";

export const committedSettings = writable<AppConfig>(DEFAULT_CONFIG);

type Snapshot = {
  config: AppConfig;
  revision: number;
  ready: boolean;
  overlay_behavior?: AppConfig["behavior"] | null;
};
type OverlayChange = { preset?: string; overlayEditFor?: string };
export const settingsStatus = writable({
  ready: false,
  saving: false,
  error: "",
});
const status = (
  patch: Partial<{ ready: boolean; saving: boolean; error: string }>,
) => settingsStatus.update((value) => ({ ...value, ...patch }));
function legacyConfig(): AppConfig {
  try {
    return mergePreferences(
      DEFAULT_CONFIG,
      JSON.parse(localStorage.getItem("neohtop_config") || "{}"),
    );
  } catch {
    return DEFAULT_CONFIG;
  }
}
function createSettingsStore() {
  const store = writable<AppConfig>(DEFAULT_CONFIG);
  let base = DEFAULT_CONFIG;
  let overlayBehavior: Snapshot["overlay_behavior"];
  let revision = -1;
  let initializing: Promise<void> | undefined;
  let listening = false;
  let queue = Promise.resolve();
  let nextId = 0;
  let failed: { patch: object; overlay?: OverlayChange } | undefined;
  const pending = new Map<number, object>();
  function render() {
    let config = overlayBehavior
      ? { ...base, behavior: overlayBehavior }
      : base;
    pending.forEach((patch) => {
      config = mergePreferences(config, patch);
    });
    store.set(config);
    status({ saving: pending.size > 0 });
  }
  function accept(snapshot: Snapshot) {
    if (!snapshot.ready) return;
    if (snapshot.revision < revision) {
      render();
      return;
    }
    base = snapshot.config;
    overlayBehavior = snapshot.overlay_behavior;
    committedSettings.set(base);
    revision = snapshot.revision;
    status({ ready: snapshot.ready });
    try {
      const saved = JSON.stringify(base);
      if (localStorage.getItem("neohtop_config") !== saved) {
        localStorage.setItem("neohtop_config", saved);
      }
    } catch {
      /* Native file remains authoritative. */
    }
    render();
  }
  function enqueue(patch: object, overlay?: OverlayChange) {
    failed = undefined;
    if (!Object.keys(patch).length && !overlay?.preset) return;
    const id = ++nextId;
    pending.set(id, patch);
    render();
    status({ error: "" });
    queue = queue.then(async () => {
      try {
        if (isTauri()) {
          const snapshot = await invoke<Snapshot>("update_preferences", {
            patch,
            ...overlay,
          });
          pending.delete(id);
          accept(snapshot);
        } else {
          base = mergePreferences(base, patch);
          committedSettings.set(base);
          pending.delete(id);
          localStorage.setItem("neohtop_config", JSON.stringify(base));
          render();
        }
      } catch (error) {
        failed = { patch, overlay };
        pending.delete(id);
        render();
        status({ error: String(error) });
      }
    });
  }
  return {
    subscribe: store.subscribe,
    init(migrate = false): Promise<void> {
      if (initializing) return initializing;
      initializing = (async () => {
        try {
          if (isTauri()) {
            if (!listening) {
              await listen<Snapshot>("preferences-change", ({ payload }) =>
                accept(payload),
              );
              listening = true;
            }
            const legacy = migrate ? legacyConfig() : null;
            accept(await invoke<Snapshot>("read_preferences", { legacy }));
          } else {
            base = legacyConfig();
            committedSettings.set(base);
            render();
            status({ ready: true });
          }
          status({ error: "" });
        } catch (error) {
          status({ error: String(error) });
          initializing = undefined;
        }
      })();
      return initializing;
    },
    retry(migrate = false): Promise<void> {
      if (failed) {
        enqueue(failed.patch, failed.overlay);
        return queue;
      }
      initializing = undefined;
      return this.init(migrate);
    },
    updateConfig(next: Partial<AppConfig>, overlay?: OverlayChange) {
      enqueue(changedLeaves(get(store), next), overlay);
    },
  };
}
export const settingsStore = createSettingsStore();
