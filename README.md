English | [中文](README.zh.md)

# Fob

Fob is a performance monitor for Windows 10 and 11 (x64). It is a fork of
[NeoHtop](https://github.com/Abdenasser/neohtop) by Abdenasser (MIT, see
[LICENSE](LICENSE)). Fob adds an overview dashboard with detail drawers, a tray
mini window, a status bar overlay, a disk space map, and an optional sensor
helper on top of NeoHtop's process monitor.

Fob was called winperf before. The Rust crate and some internal names still use
`winperf`. Everything that ships is called Fob: `fob.exe`, `fob-sensors.exe`,
and `fob-mft.exe`.

Download a package from the
[latest release page](https://github.com/voigtkampff/fob/releases/latest). On
that page, choose the Windows zip. To build from source instead, see
[Build the Windows package](#build-the-windows-package).

<picture>
  <source
    media="(prefers-color-scheme: dark)"
    srcset="docs/screenshots/aurora/dashboard-aurora.webp"
  />
  <source
    media="(prefers-color-scheme: light)"
    srcset="docs/screenshots/aurora/dashboard-frost.webp"
  />
  <img
    alt="Fob Dashboard in the Aurora and Frost themes"
    src="docs/screenshots/aurora/dashboard-aurora.webp"
  />
</picture>

## What Fob shows

The main window has three tabs: **Dashboard**, **Processes**, and **Space map**.

- **Aurora themes and frameless glass windows.** Fob includes six built-in
  themes — **Aurora**, **Lagoon**, **Ember**, **Frost**, **Sand**, and the
  opaque terminal-style **TauCeti** — along with bundled offline fonts
  (**Inter**, **Manrope**, and **JetBrains Mono**). The main, settings, and
  about windows share a frameless rounded glass shell; the five glass themes
  support live window backdrop blur (`mainBlur`), while TauCeti keeps an opaque
  surface.
- **Dashboard and nine detail drawers.** The overview shows CPU, GPU, memory,
  network, thermals and fans, system drive storage, and top processes. Clicking
  a resource opens the unified detail drawer with back/forward history across
  nine views: CPU, GPU, Memory, Storage, Network, Temperatures & fans, System,
  Disk health (multi-disk S.M.A.R.T. health glass cards), and Process.
- **CPU core groups.** On hybrid CPUs, the CPU views split the load into
  performance and efficiency cores using the efficiency class Windows reports
  for each core. Intel CPUs show P-cores and E-cores; AMD and other vendors
  show Performance cores and Efficiency cores. Each group averages its own
  threads, so a group never goes past 100%.
- **GPU load.** Fob reads the Windows PDH counter
  `\GPU Engine(*)\Utilization Percentage` per adapter and shows the busiest
  engine, as Task Manager does. NVIDIA cards are also read through NVML, and
  dedicated/shared VRAM capacities are shown alongside utilization.
- **Processes.** Supports both flat process list view and grouped App view,
  with columns for **Disk read**, **Disk write**, **GPU %**, and optional
  **Dedicated GPU memory** and **Shared GPU memory** columns. A dash (`—`)
  means Fob has no reading; it never means `0`. Rows use fixed-width metric
  bars, translucent frosted sticky headers and actions columns at low window
  opacity, a right-click context menu, and on-demand environment variables in
  process details. See [docs/process-disk-gpu.md](docs/process-disk-gpu.md) for
  column sources and limits.
- **Space map.** A six-tone treemap, live drill-down usage bar, and folder list
  showing what fills a drive. Choose a drive and press **Scan**. Click a folder
  to open it, right-click an item for **Show in File Explorer**, and use
  `Alt+Left` / `Alt+Right` to go back and forward. Fob scans a drive only when
  you press **Scan**.

<table>
  <tr>
    <td align="center" width="50%">
      <img
        src="docs/screenshots/aurora/processes-lagoon.webp"
        alt="Processes tab in the Lagoon theme"
      />
      <br />
      <sub>Processes (Lagoon)</sub>
    </td>
    <td align="center" width="50%">
      <img
        src="docs/screenshots/aurora/space-ember.webp"
        alt="Space map tab in the Ember theme"
      />
      <br />
      <sub>Space map (Ember)</sub>
    </td>
  </tr>
</table>

- **Tray mini window.** Left-click the tray icon to open a 360 px panel with
  system cards and top processes. It hides on focus loss or `Esc` unless pinned.
  Drag its title bar to move it, or double-click the title bar to return it
  beside the tray. Glass translucency (`miniBlur`) can be adjusted independently
  for the mini window across all themes, including TauCeti, while keeping text
  readable.
- **Status bar.** An always-on-top, click-through row of readings, off by
  default. It fades out of the way when the pointer enters its area and back
  when the pointer leaves; a `Ctrl` drag or a game in the foreground keeps it
  visible. Hold `Ctrl` to drag it and snap near the top or bottom edge; smart
  left/center/right edge-anchored alignment keeps it from drifting across
  monitors and virtual desktops when toggling metrics or changing height. Three
  presets — **Daily**, **Compact**, and **Gaming** — each save their own
  metrics, order, mini charts, density, height, appearance theme, opacity, and
  screen position. An optional read-only Windows ETW **Game** block shows the
  foreground game's FPS, 1% Low, frame time, and input latency (including
  generated frames when frame generation is active) without hooking or injecting
  into games.

<table>
  <tr>
    <td align="center" width="32%">
      <img
        src="docs/screenshots/aurora/mini-aurora.webp"
        alt="Tray mini window in the Aurora theme"
        width="250"
      />
      <br />
      <sub>Tray mini window (Aurora)</sub>
    </td>
    <td align="center" width="68%">
      <img
        src="docs/screenshots/aurora/overlay-aurora.webp"
        alt="Status bar presets: Daily, Compact, and Gaming"
        width="540"
      />
      <br />
      <sub>Status bar presets: Daily, Compact, and Gaming</sub>
    </td>
  </tr>
</table>

- **Global hotkeys.** Set separate hotkeys to show or hide the mini window,
  status bar, and main window. All three are off until set, and each requires
  `Ctrl`, `Alt`, or `Win`.
- **Chinese and English.** Fob follows the Windows display language and can be
  switched in Settings, the title bar, or the tray menu.
- **No telemetry.** NeoHtop's usage reporting was removed. Fob sends nothing
  about your system off your machine.

<table>
  <tr>
    <td align="center" width="44%">
      <img
        src="docs/screenshots/aurora/themes.webp"
        alt="Six Aurora themes: Aurora, Lagoon, Ember, Frost, Sand, and TauCeti"
        width="360"
      />
      <br />
      <sub>Six themes: Aurora, Lagoon, Ember, Frost, Sand, TauCeti</sub>
    </td>
    <td align="center" width="56%">
      <img
        src="docs/screenshots/aurora/dashboard-tauceti.webp"
        alt="Dashboard in the opaque terminal-style TauCeti theme"
        width="500"
      />
      <br />
      <sub>Dashboard (TauCeti)</sub>
    </td>
  </tr>
</table>

Not done: battery, health score, and speed test.

## Run Fob

Fob is a portable folder. It has no installer.

1. Download the Windows zip from the
   [latest release page](https://github.com/voigtkampff/fob/releases/latest) and
   extract it.
2. Keep the `sensors` and `PawnIO` folders next to `fob.exe`.
3. Run `fob.exe`.

By default Fob starts in the tray. Closing the main window keeps Fob running in
the tray. To quit, use **Quit** in the tray menu or the title-bar menu. `Ctrl+,`
opens Settings.

`fob.exe` uses the WebView2 runtime that ships with Windows 10 and 11 and runs
with normal user rights.

## Turn on temperature, fan, and per-app network readings

Without the sensor helper, only NVIDIA graphics cards report temperature and fan
speed. The optional, read-only sensor helper adds CPU and motherboard sensors,
per-app network speeds, game ETW metrics, and MFT scans for Space map without
elevating Fob.

To install it, click **Enable full temperature monitoring** on the **Temp &
fan** card, or open **Settings › General › Sensor helper** and click
**Install**. Fob lists the steps first. Nothing installs until you press
**Continue** and approve one Windows permission (UAC) prompt. Then Fob does the
following:

1. Installs the PawnIO driver (v2.2.0, signed by namazso), only if it is
   missing. PawnIO opens its own installer window.
2. Copies the helper to `C:\Program Files\Fob\sensors`. Fob checks each file
   against SHA-256 hashes compiled into `fob.exe` before it copies them.
3. Creates the scheduled task `fob-sensors` through the Task Scheduler API. The
   task starts the helper as administrator now and each time you sign in,
   without asking again.

`fob.exe` itself stays unelevated. The helper serves sensor readings on the
named pipe `\\.\pipe\fob-sensors`. It reads temperatures and fan speeds with
LibreHardwareMonitorLib 0.9.6 and never changes fan speeds.

**Settings › General › Sensor helper** shows the installed and bundled versions
and offers **Install**, **Update**, **Repair**, or **Refresh status**. **Refresh
status** never asks for permission. To remove the helper, choose **Disable…**. It
stops the helper and removes it after one permission prompt. The PawnIO driver
stays installed; uninstall it in Windows Settings if nothing else needs it.

> **Privacy note.** While the helper runs, programs in your Windows user session
> can query file names, sizes, and folder structure across whole fixed NTFS
> drives, including folders you cannot open. The helper returns no file contents
> and makes no writes.

### How Space map scans a drive

1. If the helper is installed and current, the helper reads the NTFS Master File
   Table (MFT). Scanning never asks for permission.
2. If the helper is missing, old, or incompatible, Fob reads the MFT directly
   when Windows allows it.
3. Otherwise Fob walks the folders.

The result names the method it used, for example **MFT via helper** or **Folder
scan**. Details: [docs/mft-helper.md](docs/mft-helper.md).

## Settings

Fob saves settings automatically to `settings.json` in its app config folder
(Tauri app identifier `com.hcb.fob`). The defaults come from
[src/lib/definitions/default-config.json](src/lib/definitions/default-config.json).
Change settings in the Settings window. These `behavior` defaults are the ones
you are most likely to change:

| Key                                         | Default                        | Meaning                                                                        |
| ------------------------------------------- | ------------------------------ | ------------------------------------------------------------------------------ |
| `refreshRate`                               | `3000`                         | Refresh interval in milliseconds, for the main window and the mini window      |
| `language`                                  | `"auto"`                       | `auto` follows Windows                                                         |
| `startInTray`                               | `true`                         | Start as a tray icon only                                                      |
| `keepRunning`                               | `true`                         | Keep running in the tray when the main window closes                           |
| `launchAtLogin`                             | `false`                        | Open Fob when you sign in to Windows                                           |
| `mainBlur`                                  | `50`                           | Main window backdrop blur in percent (glass themes)                            |
| `miniBlur`                                  | `50`                           | Mini window glass translucency in percent, across all themes including TauCeti |
| `overlayEnabled`                            | `false`                        | Show the status bar                                                            |
| `overlayPreset`                             | `"daily"`                      | Active status bar preset: `daily`, `compact`, or `gaming`                      |
| `overlayHeight`                             | `44`                           | Status bar height in pixels (`28`–`56`, saved per preset)                      |
| `overlayOpacity`                            | `60`                           | Status bar opacity in percent (`10`–`100`, saved per preset)                   |
| `overlayDock`                               | `"top"`                        | Status bar position: `top`, `bottom`, or `free`                                |
| `overlayTheme`                              | `""`                           | Status bar appearance theme; empty follows the main window                     |
| `overlayBlocks`                             | `["cpu", "gpu", "ram", "net"]` | Status bar blocks in the default Daily preset                                  |
| `miniHotkey`, `overlayHotkey`, `mainHotkey` | `""`                           | Global hotkeys, not set                                                        |

Each status bar preset (`daily`, `compact`, `gaming`) stores its own `metrics`,
`blocks`, `order`, `fieldOrder`, `charts`, `density`, `height`, `opacity`,
`dock`, `position`, and `theme` under `overlayPresets`. Available status bar
blocks cover `cpu` (`cpu`, `cpuPower`, `cpuTemp`, `cpuVoltage`, `cpuClock`), `gpu`
(`gpu`, `power`, `gpuTemp`), `ram`, `vram`, `disk`, `net`, and `game`
(`gameFps`, `gameLow1`, `gameFrameTime`, `gameInputLatency`).

## Build the Windows package

Fob is cross-compiled for Windows on Linux with `cargo xwin`. The build makes no
installer; it makes one standalone exe. The VC runtime and WebView2Loader are
linked statically (`.cargo/config.toml` sets `STATIC_VCRUNTIME`).

### Requirements

- Node.js 22 (`.nvmrc`) and npm.
- Rust 1.88 or newer (`rust-version` in `src-tauri/Cargo.toml`), with
  `cargo-xwin` and the `x86_64-pc-windows-msvc` target.
- [llvm-mingw](https://github.com/mstorsjo/llvm-mingw), for `llvm-rc`. Without
  `llvm-rc`, `fob.exe` is built without its manifest, icon, and version
  resources, and Windows refuses to start it.
- A .NET 8 SDK, to build the sensor helper.
- Python 3 with `pefile` (`pip install pefile`).
- `curl`, to download the pinned PawnIO installer once.

### Build the full package

```bash
LLVM_MINGW=/path/to/llvm-mingw DOTNET=/path/to/dotnet scripts/package-windows.sh
```

`LLVM_MINGW` defaults to
`/workspace/tools/llvm-mingw-20261020-ucrt-ubuntu-22.04-x86_64`. `DOTNET`
defaults to `dotnet` on `PATH`, then `/workspace/tools/dotnet/dotnet`.

The script does the following:

1. Builds the sensor helper with `sensors-helper/build.sh`. That script runs the
   helper's wire-format tests, builds `fob-mft.exe` and `fob-sensors.exe`,
   downloads and checks `PawnIO_setup.exe`, and writes the hash manifest that
   `fob.exe` embeds.
2. Builds the frontend with `npm run build`.
3. Builds the exe with `cargo xwin build`.
4. Checks the manifest, version resources, and icon of every exe.
5. Writes `dist/fob-v<version>-x86_64-windows.zip` and
   `dist/fob-v<version>-SHA256SUMS.txt`.

The zip contains one folder with `fob.exe`, `sensors/`, `PawnIO/`, `licenses/`,
`LICENSE.txt`, `README.txt`, and `SHA256SUMS.txt`.

### Build only the exe

```bash
npm ci && npm run build    # frontend -> build/, embedded into the exe
cd src-tauri && cargo xwin build --target x86_64-pc-windows-msvc --release
# -> src-tauri/target/x86_64-pc-windows-msvc/release/winperf.exe (shipped as fob.exe)
```

Put `llvm-rc` on `PATH` first.

### Run the tests

| Command                                                           | What it covers                                                                    |
| ----------------------------------------------------------------- | --------------------------------------------------------------------------------- |
| `npm run check`                                                   | Svelte and type checks                                                            |
| `npm run test:release`                                            | `node --test scripts/*.test.mjs` and the metrics test                             |
| `npm run release:check`                                           | Release version consistency across manifests                                      |
| `for t in tests/*.mjs; do node "$t" \|\| exit; done`              | Frontend scripts: dashboard, i18n, copy, overlay, treemap, and others             |
| `cd src-tauri && cargo test`                                      | Rust backend. On Linux it needs the webkit2gtk-4.1 and gtk3 development packages. |
| `cargo test --manifest-path tools/monitoring-harness/Cargo.toml`  | Monitoring modules, without the GTK and WebKit packages                           |
| `cargo test --manifest-path sensors-helper/mft-worker/Cargo.toml` | MFT worker                                                                        |
| `npm run format:check`                                            | Prettier and `cargo fmt`                                                          |
| `npm run verify:ui`                                               | Windows UI Automation smoke checks for the Fob interface                          |
| `npm run lint:rust`                                               | `cargo clippy -- -D warnings`, the same command CI runs                           |

`npm run lint:rust` needs `npm run build` first: `generate_context!` reads
`build/` even when clippy is only checking.

`sensors-helper/build.sh` also runs the helper's C# wire tests.

## Known limits

- Microsoft Defender flagged winperf 0.4.0 as `Behavior:Win32/Execution.A!ml`
  during sensor setup. Fob 0.5.0 and later changed the setup steps, but the exe
  is unsigned and still elevates once and registers a logon task. See
  [docs-fob/defender-false-positive.md](docs-fob/defender-false-positive.md).
- Per-process **Disk read** and **Disk write** come from `GetProcessIoCounters`.
  They count every read and write call, including cached reads, so they can
  exceed what the physical disk did.

## More documentation

- [CHANGELOG.md](CHANGELOG.md): Fob releases (up to v0.9.0) and the NeoHtop
  1.3.0 notes it builds on.
- [docs/process-disk-gpu.md](docs/process-disk-gpu.md): per-process disk and GPU
  columns.
- [docs/helper-settings.md](docs/helper-settings.md): helper controls in
  Settings.
- [docs/mft-helper.md](docs/mft-helper.md): MFT scans through the helper, and
  the security boundary.
- [tools/fob-perf/README.md](tools/fob-perf/README.md): a read-only tool that
  samples Fob's CPU and memory use on Windows (in Chinese).
- [.github/DEVELOPMENT.md](.github/DEVELOPMENT.md): NeoHtop's development and
  release guide. Its release steps describe NeoHtop's multi-platform workflow,
  not the Fob package.

## Credits and license

Fob is based on [NeoHtop](https://github.com/Abdenasser/neohtop) by Abdenasser
and is released under the MIT License. See [LICENSE](LICENSE).

The sensor helper bundles third-party components under their own licenses:
LibreHardwareMonitorLib (MPL-2.0), PawnIO (GPL-2.0), HidSharp, and ntfs-reader.
Their license texts are in
[sensors-helper/licenses/](sensors-helper/licenses/). Font licenses for the
bundled Inter, Manrope, and JetBrains Mono fonts are in
[static/fonts/LICENSES/](static/fonts/LICENSES/). Other third-party license
texts are in [licenses/](licenses/).
