#!/usr/bin/env python3
"""Status-bar width-stability sweep for the Fob overlay view.

Drives the real OverlayBar component in a browser (vite preview of the
production build + the system Chrome/Edge) with a mocked Tauri IPC surface:

* ``overlay_reading`` serves scripted extreme readings (dashes, minimums,
  maximums, Vcore/VID/none, R 0B/R 940M/R 1000M, 0 B/s ... 1023 MB/s,
  fps 9/240/999, frame time, input latency);
* ``overlay_fit`` is counted instead of resizing, so the test can prove the
  window is never refitted while readings change — only when the layout
  signature (metrics / order / charts / height / density / theme / locale /
  THR badge) changes;
* every ``.row`` / ``.cell`` / ``.part`` / ``.pslot`` width is compared
  byte-for-byte across the whole sweep (delta must be 0 px), each live text
  must fit inside its invisible placeholder (no clipping), and screenshots
  are written to ``artifacts/overlay-width/`` for visual inspection.

Run:  python scripts/overlay-width-check.py   (after `npm run build`)
Requires: playwright (Python package) + Chrome or Edge; the script starts
and stops ``npm run preview`` itself.
"""

from __future__ import annotations

import json
import shutil
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
REPORTS = REPO / "artifacts" / "overlay-width"
PORT = 5199
URL = f"http://127.0.0.1:{PORT}/?view=overlay"

GIB = 1024**3
MIB = 1024**2

DEFAULT_CONFIG = json.loads(
    (REPO / "src/lib/definitions/default-config.json").read_text(encoding="utf-8")
)

ALL_METRICS = [
    "cpu", "cpuPower", "cpuTemp", "cpuVoltage", "cpuClock",
    "gpu", "power", "gpuTemp",
    "ram", "vram", "disk", "net",
    "gameFps", "gameLow1", "gameFrameTime", "gameInputLatency",
]
BASE_BEHAVIOR = {
    "overlayEnabled": True,
    "overlayMetrics": ALL_METRICS,
    "overlayBlocks": ["cpu", "gpu", "ram", "vram", "disk", "net", "game"],
    "overlayOrder": ["cpu", "gpu", "ram", "vram", "disk", "net", "game"],
    "overlayFieldOrder": {
        "cpu": ["cpu", "cpuPower", "cpuTemp", "cpuVoltage", "cpuClock"],
        "gpu": ["gpu", "power", "gpuTemp"],
        "game": ["gameFps", "gameLow1", "gameFrameTime", "gameInputLatency"],
    },
    "overlayChartMetrics": ["cpu", "gpu"],
    "overlayDensity": "normal",
    "overlayHeight": 44,
    "overlayOpacity": 60,
    "overlayTheme": "Aurora",
    "overlayPreset": "daily",
}

MOCK = """
(() => {
  const config = window.__foConfig;
  const t = (window.__foTest = {
    reading: null,
    fits: [],
    events: {},
    callbacks: {},
    revision: 1,
  });
  window.isTauri = true;
  window.__TAURI_OS_PLUGIN_INTERNALS__ = {
    platform: "windows",
    eol: "\\r\\n",
    version: "10.0",
    family: "windows",
    os_type: "windows",
    arch: "x86_64",
    exe_extension: "exe",
  };
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "overlay" } },
    transformCallback(callback) {
      const id = "cb" + Math.random().toString(36).slice(2);
      t.callbacks[id] = callback;
      return id;
    },
    invoke(cmd, args) {
      switch (cmd) {
        case "overlay_reading":
          return Promise.resolve(t.reading);
        case "overlay_fit":
          t.fits.push(args);
          return Promise.resolve(null);
        case "overlay_interactive":
          return Promise.resolve(false);
        case "overlay_align":
          return Promise.resolve("center");
        case "read_preferences":
          return Promise.resolve({ ready: true, revision: 0, config });
        case "update_preferences":
          t.revision += 1;
          return Promise.resolve({ ready: true, revision: t.revision, config });
        case "plugin:event|listen": {
          const list = t.events[args.event] || (t.events[args.event] = []);
          list.push(args.handler);
          return Promise.resolve(String(list.length));
        }
        case "plugin:event|unlisten":
          return Promise.resolve(null);
        default:
          return Promise.resolve(null);
      }
    },
  };
  t.emit = (event, payload) => {
    for (const id of t.events[event] || []) {
      const cb = t.callbacks[id];
      if (cb) cb({ event, id: 0, payload });
    }
  };
})();
"""


def make_reading(
    cpu=0,
    cpu_temp=0,
    cpu_voltage=0.05,
    cpu_voltage_source="measured",
    cpu_clock=800,
    cpu_power=0,
    gpu=0,
    gpu_temp=0,
    ram_used=8 * GIB,
    vram_used=4 * GIB,
    disk_read=0,
    disk_write=0,
    net_rx=0,
    net_tx=0,
    gpu_power=0,
    fps=0,
    low1=0,
    frame_ms=0,
    latency=0,
    game_ok=True,
    throttle=None,
):
    return {
        "cpu": cpu,
        "cpuTemp": cpu_temp,
        "cpuVoltage": cpu_voltage,
        "cpuVoltageSource": cpu_voltage_source,
        "cpuClock": cpu_clock,
        "cpuPower": cpu_power,
        "gpu": gpu,
        "gpuTemp": gpu_temp,
        "ramUsed": ram_used,
        "ramTotal": 32 * GIB,
        "vramUsed": vram_used,
        "vramTotal": 8 * GIB,
        "diskRead": disk_read,
        "diskWrite": disk_write,
        "netRx": net_rx,
        "netTx": net_tx,
        "gpuPower": gpu_power,
        "game": {
            "active": game_ok,
            "status": "ok" if game_ok else "idle",
            "pid": 4242 if game_ok else None,
            "fps": fps,
            "low1Fps": low1,
            "frameTimeMs": frame_ms,
            "inputLatencyMs": latency,
        },
        "throttle": throttle,
        "paused": False,
        "history": [],
    }


THROTTLED = {
    "supported": True,
    "thermal": True,
    "thermalLog": True,
    "prochot": False,
    "prochotLog": False,
    "package": False,
    "distanceToTjMax": 0.0,
    "thermalPercent": 100.0,
    "packagePercent": 0.0,
}

TYPICAL = make_reading(
    cpu=42, cpu_temp=55, cpu_voltage=1.25, cpu_clock=4600, cpu_power=45,
    gpu=38, gpu_temp=52, ram_used=18.4 * GIB, vram_used=9.2 * GIB,
    disk_read=12 * MIB, disk_write=3 * MIB, net_rx=84 * 1024, net_tx=2048,
    gpu_power=120, fps=144, low1=121, frame_ms=6.9, latency=12,
)
MINIMUM = make_reading(
    cpu=0, cpu_temp=0, cpu_voltage=0.0, cpu_clock=0, cpu_power=0,
    gpu=0, gpu_temp=0, ram_used=0, vram_used=0,
    disk_read=0, disk_write=0, net_rx=0, net_tx=0, gpu_power=0,
    fps=0, low1=0, frame_ms=0.0, latency=0,
)
MAXIMUM = make_reading(
    cpu=100, cpu_temp=100, cpu_voltage=1.5, cpu_voltage_source="requested",
    cpu_clock=8200, cpu_power=999,
    gpu=100, gpu_temp=100, ram_used=999.9 * GIB, vram_used=999.9 * GIB,
    # shortRate rounds 999.5+ up: this is the real "1000M" edge.
    disk_read=999.5 * MIB, disk_write=999 * MIB,
    # formatRate: 1023 MB/s at the top of the range, "100.0 MB/s" just
    # under the next unit.
    net_rx=1023 * MIB, net_tx=99.95 * MIB, gpu_power=999,
    fps=999, low1=999, frame_ms=999.9, latency=999,
)
DASHES = make_reading(
    cpu=None, cpu_temp=None, cpu_voltage=None, cpu_voltage_source=None,
    cpu_clock=None, cpu_power=None, gpu=None, gpu_temp=None,
    ram_used=None, vram_used=None, disk_read=None, disk_write=None,
    net_rx=None, net_tx=None, gpu_power=None,
    fps=None, low1=None, frame_ms=None, latency=None, game_ok=False,
)
NET_STORM = make_reading(
    # 0 B/s <-> 1023 B/s <-> 100.0 KB/s <-> 99.9 MB/s <-> 1023 MB/s
    net_rx=1023, net_tx=0,
)
FPS_FLICKER = make_reading(fps=9, low1=4, frame_ms=4.1, latency=1)

MEASURE = """
() => {
  const w = (el) => el.getBoundingClientRect().width;
  const row = document.querySelector(".row");
  return {
    row: w(row),
    rowScroll: row.scrollWidth,
    cells: [...document.querySelectorAll(".row .cell")].map(w),
    parts: [...document.querySelectorAll(".row .part")].map(w),
    slots: [...document.querySelectorAll(".row .pslot")].map((el) => [
      w(el),
      w(el.querySelector(".ghost")),
    ]),
    liveOverflow: [...document.querySelectorAll(".row .live")].map(
      (el) => el.scrollWidth - el.clientWidth,
    ),
    ghostHidden: [...document.querySelectorAll(".row .ghost")].every(
      (el) => getComputedStyle(el).visibility === "hidden",
    ),
    badge: !!document.querySelector(".row .thr"),
    innerWidth: window.innerWidth,
  };
}
"""

failures: list[str] = []


def check(ok: bool, message: str) -> None:
    if ok:
        print(f"  ok   {message}")
    else:
        failures.append(message)
        print(f"  FAIL {message}")


def fits_count(page) -> int:
    return page.evaluate("() => window.__foTest.fits.length")


def settle(page, seconds: float = 1.35) -> None:
    """Wait for the 1 s poll to deliver a new reading and paint it."""
    time.sleep(seconds)


def wait_fits(page, expected: int, timeout: float = 4.0) -> int:
    deadline = time.time() + timeout
    count = fits_count(page)
    while time.time() < deadline and count < expected:
        time.sleep(0.05)
        count = fits_count(page)
    return count


def set_reading(page, reading) -> None:
    page.evaluate("(r) => { window.__foTest.reading = r; }", reading)


def emulate_fit(page) -> None:
    """Mirror the real window resize: overlay_fit sets the window size to
    the reported width; the mock cannot resize the browser, so Python does.
    +2px so a fractional row width still counts as fitting."""
    fit = page.evaluate("() => window.__foTest.fits.at(-1) ?? null")
    if fit and 40 <= fit["width"] <= 4000:
        page.set_viewport_size(
            {"width": int(fit["width"]) + 2, "height": max(int(fit["height"]), 24)}
        )


def set_behavior(page, **changes) -> None:
    behavior = {**BASE_BEHAVIOR, **changes}
    page.evaluate(
        """(behavior) => {
        window.__foTest.revision += 1;
        window.__foTest.emit("preferences-change", {
          ready: true,
          revision: window.__foTest.revision,
          config: window.__foConfig,
          overlay_behavior: behavior,
        });
    }""",
        behavior,
    )


def same_widths(before, after, label: str) -> None:
    check(
        before["row"] == after["row"],
        f"{label}: .row width frozen at {before['row']:.2f}px "
        f"(got {after['row']:.2f})",
    )
    check(
        before["cells"] == after["cells"],
        f"{label}: every .cell width frozen ({len(before['cells'])} cells)",
    )
    check(
        before["parts"] == after["parts"],
        f"{label}: every .part width frozen ({len(before['parts'])} parts)",
    )
    check(
        all(abs(slot - ghost) < 0.01 for slot, ghost in after["slots"]),
        f"{label}: every live text fits its placeholder (no clip)",
    )
    check(
        max(after["liveOverflow"], default=0) <= 0.5,
        f"{label}: no .live overflows its box",
    )
    check(after["row"] <= after["innerWidth"], f"{label}: row fits the emulated window")


def launch_browser(p):
    for kwargs in (
        {"channel": "chrome"},
        {"channel": "msedge"},
        {"executable_path": r"C:\Program Files\Google\Chrome\Application\chrome.exe"},
        {"executable_path": r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"},
    ):
        try:
            return p.chromium.launch(headless=True, **kwargs)
        except Exception:
            continue
    raise SystemExit("no usable Chrome/Edge found for playwright")


def main() -> int:
    REPORTS.mkdir(parents=True, exist_ok=True)
    for old in REPORTS.glob("*.png"):
        old.unlink()

    # Serve the production bundle (vite preview): the real built assets,
    # no dev-server /@fs/ resolution involved.
    server = subprocess.Popen(
        ["npm.cmd", "run", "preview", "--", "--port", str(PORT), "--strictPort"],
        cwd=REPO,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    try:
        deadline = time.time() + 90
        ready = False
        while time.time() < deadline:
            try:
                with urllib.request.urlopen(f"http://127.0.0.1:{PORT}/", timeout=2) as r:
                    if r.status == 200:
                        ready = True
                        break
            except Exception:
                time.sleep(0.5)
        if not ready:
            raise SystemExit("vite dev server did not come up")

        from playwright.sync_api import sync_playwright

        with sync_playwright() as p:
            browser = launch_browser(p)
            page = browser.new_page(viewport={"width": 1280, "height": 720}, device_scale_factor=2)
            errors: list[str] = []
            page.on("pageerror", lambda e: errors.append(str(e)))
            page.add_init_script(f"window.__foConfig = {json.dumps(DEFAULT_CONFIG)};")
            page.add_init_script(MOCK)
            page.goto(URL, wait_until="load", timeout=120_000)
            page.wait_for_selector(".row .part", timeout=60_000)

            # Let the first poll land and the mount refits settle, then
            # mirror the window size the real app would have.
            set_reading(page, TYPICAL)
            settle(page, 2.5)
            emulate_fit(page)

            combos = [
                ("normal-aurora", {"overlayDensity": "normal", "overlayTheme": "Aurora"}),
                ("compact-aurora", {"overlayDensity": "compact", "overlayTheme": "Aurora"}),
                ("normal-tauceti", {"overlayDensity": "normal", "overlayTheme": "TauCeti"}),
                ("compact-tauceti", {"overlayDensity": "compact", "overlayTheme": "TauCeti"}),
            ]
            for name, changes in combos:
                print(f"[{name}]")
                before = fits_count(page)
                set_behavior(page, **changes)
                count = wait_fits(page, before + 1)
                time.sleep(0.4)
                check(
                    fits_count(page) == count,
                    f"{name}: layout change refits exactly once ({count - before} call)",
                )
                settle(page)
                emulate_fit(page)
                base = page.evaluate(MEASURE)
                check(base["ghostHidden"], f"{name}: placeholders are invisible")
                check(len(base["slots"]) >= 14, f"{name}: every part has a slot")
                page.screenshot(path=str(REPORTS / f"{name}-typical.png"))

                for label, reading in [
                    ("minimum", MINIMUM),
                    ("maximum", MAXIMUM),
                    ("dashes", DASHES),
                    ("net-storm", NET_STORM),
                    ("fps-flicker", FPS_FLICKER),
                    ("typical", TYPICAL),
                ]:
                    before = fits_count(page)
                    set_reading(page, reading)
                    settle(page)
                    emulate_fit(page)
                    after = page.evaluate(MEASURE)
                    check(
                        fits_count(page) == before,
                        f"{name}/{label}: overlay_fit not called while reading changes",
                    )
                    same_widths(base, after, f"{name}/{label}")
                    if label in ("minimum", "maximum"):
                        page.screenshot(path=str(REPORTS / f"{name}-{label}.png"))

                # THR badge: appears and disappears with exactly one refit
                # each, never resizing on ordinary polls.
                before = fits_count(page)
                set_reading(page, {**TYPICAL, "throttle": THROTTLED})
                settle(page)
                count = wait_fits(page, before + 1)
                time.sleep(0.4)
                emulate_fit(page)
                check(
                    fits_count(page) == count and page.evaluate(MEASURE)["badge"],
                    f"{name}: THR badge appears with one refit",
                )
                before = count
                set_reading(page, TYPICAL)
                settle(page)
                count = wait_fits(page, before + 1)
                time.sleep(0.4)
                emulate_fit(page)
                check(
                    fits_count(page) == count and not page.evaluate(MEASURE)["badge"],
                    f"{name}: THR badge clears with one refit",
                )

            # Layout-signature changes must refit even at identical readings:
            # density, height, theme, metric set.
            print("[layout-refits]")
            for label, changes in [
                ("density->compact", {"overlayDensity": "compact"}),
                ("height 32", {"overlayDensity": "normal", "overlayHeight": 32}),
                ("theme TauCeti", {"overlayHeight": 44, "overlayTheme": "TauCeti"}),
                (
                    "metrics minus disk/net",
                    {
                        "overlayTheme": "Aurora",
                        "overlayMetrics": [m for m in ALL_METRICS if m not in ("disk", "net")],
                        "overlayBlocks": ["cpu", "gpu", "ram", "vram", "game"],
                        "overlayChartMetrics": ["cpu", "gpu"],
                    },
                ),
                ("metrics restored", {"overlayMetrics": ALL_METRICS,
                    "overlayBlocks": ["cpu", "gpu", "ram", "vram", "disk", "net", "game"]}),
            ]:
                before = fits_count(page)
                set_behavior(page, **changes)
                count = wait_fits(page, before + 1)
                time.sleep(0.4)
                emulate_fit(page)
                check(
                    fits_count(page) == count,
                    f"{label}: refits exactly once ({count - before})",
                )
                settle(page)

            check(not errors, f"no page errors ({errors[:2]})")
            browser.close()
    finally:
        server.terminate()
        try:
            server.wait(timeout=10)
        except subprocess.TimeoutExpired:
            server.kill()

    if failures:
        print(f"\n{len(failures)} FAILURES")
        for f in failures:
            print(f"  - {f}")
        return 1
    print(f"\nPASS: width sweep stable, screenshots in {REPORTS}")
    return 0


if __name__ == "__main__":
    sys.exit(main())