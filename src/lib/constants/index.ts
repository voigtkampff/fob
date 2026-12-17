export const APP_INFO = {
  name: "Fob",
  /** Upstream project the fork is built on, credited in the About page. */
  upstream: "https://github.com/Abdenasser/neohtop",
  developer: "Abdenasser",
  github: "https://github.com/voigtkampff/fob",
  stack: ["Tauri", "Rust", "Svelte", "TypeScript"],
};

export const ITEMS_PER_PAGE_OPTIONS = [10, 15, 25, 50, 100, 250, 500];

export const REFRESH_RATE_OPTIONS = [
  { value: 2000, label: "2s" },
  { value: 3000, label: "3s" },
  { value: 5000, label: "5s" },
  { value: 10000, label: "10s" },
  { value: 30000, label: "30s" },
];

export const STATUS_OPTIONS = [
  { value: "all", label: "All Statuses" },
  { value: "running", label: "Running" },
  { value: "sleeping", label: "Sleeping" },
  { value: "idle", label: "Idle" },
  { value: "unknown", label: "Unknown" },
];

export const THEME_GROUPS = [
  {
    label: "Dark",
    themes: ["Aurora", "Lagoon", "Ember", "TauCeti"],
  },
  {
    label: "Light",
    themes: ["Frost", "Sand"],
  },
];
