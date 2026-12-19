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

from PIL import Image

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


def make_history(
    n=24, cpu=40, gpu=35, mem=55, disk=8e6, net=3e5, hot=False
):
    """Synthetic history samples (snake_case, as sampling::Sample serialises)
    so the mini charts, area gradients and end dots actually render."""
    out = []
    for i in range(n):
        out.append(
            {
                "timestamp": i,
                "interval": 1000,
                "cpu": (cpu if not hot else 95) + 10 * ((i * 37) % 5 - 2),
                "memory": mem,
                "received": net * (1 + (i % 7) / 10),
                "sent": net / 4,
                "gpus": {"0": gpu + 8 * ((i * 13) % 4 - 1)},
                "cpu_temp": 88 if hot else 55,
                "gpu_temp": 84 if hot else 52,
                "disk_read": disk * (1 + (i % 5) / 8),
                "disk_write": disk / 3,
            }
        )
    return out


EMBER_HISTORY = make_history()
EMBER_HISTORY_HOT = make_history(hot=True, disk=9.5e8, net=1.02e9)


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
    history=None,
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
        "history": history if history is not None else [],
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
    history=EMBER_HISTORY,
)
MINIMUM = make_reading(
    cpu=0, cpu_temp=0, cpu_voltage=0.0, cpu_clock=0, cpu_power=0,
    gpu=0, gpu_temp=0, ram_used=0, vram_used=0,
    disk_read=0, disk_write=0, net_rx=0, net_tx=0, gpu_power=0,
    fps=0, low1=0, frame_ms=0.0, latency=0,
)
MAXIMUM = make_reading(
    cpu=100, cpu_temp=100, cpu_voltage=1.5, cpu_voltage_source="measured",
    cpu_clock=8200, cpu_power=999,
    gpu=100, gpu_temp=100, ram_used=999.9 * GIB, vram_used=999.9 * GIB,
    # shortRate rounds 999.5+ up: this is the real "1000M" edge.
    disk_read=999.5 * MIB, disk_write=999 * MIB,
    # formatRate: 1023 MB/s at the top of the range, "100.0 MB/s" just
    # under the next unit.
    net_rx=1023 * MIB, net_tx=99.95 * MIB, gpu_power=999,
    fps=999, low1=999, frame_ms=999.9, latency=999,
    history=EMBER_HISTORY_HOT,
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

COLORS = """
() => {
  const cs = (el) => (el ? getComputedStyle(el).color : null);
  const vc = (id) =>
    document.querySelector(`.row .vc.${id}`) &&
    getComputedStyle(document.querySelector(`.row .vc.${id}`))
      .getPropertyValue("--ob-end").trim();
  return {
    ticon: cs(document.querySelector(".row .ticon")),
    gicon: cs(document.querySelector(".row .gicon")),
    body: cs(document.body),
    bar: cs(document.querySelector(".bar")),
    endDisk: vc("disk"),
    endNet: vc("net"),
    fadeDisk: !!document.getElementById("ob-fade-disk"),
    fadeNet: !!document.getElementById("ob-fade-net"),
  };
}
"""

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

VERT_SELS = {
    "latin": ".label:not(.cjk)",
    "cjk": ".label.cjk",
    "value": ".vc:not(.gameFps) .live",
    "fps": ".vc.gameFps .live",
    "temp": ".vc.cpuTemp .live",
    "ticon": ".ticon",
    "gicon": ".gicon",
    "cdot": ".cdot",
    "arrow": ".arrow",
}


def vertical_deltas(page, shot_path):
    """Real-pixel ink centres of every text/icon category vs the bar centre,
    measured from the 2x screenshot (CSS px)."""
    data = page.evaluate(
        """(sels) => {
        const bar = document.querySelector(".bar");
        const out = {};
        for (const [k, sel] of Object.entries(sels)) {
            const el = document.querySelector(sel);
            out[k] = el ? el.getBoundingClientRect().toJSON() : null;
        }
        return {
            out,
            bar: bar.getBoundingClientRect().toJSON(),
            bg: getComputedStyle(bar).backgroundColor,
        };
    }""",
        VERT_SELS,
    )
    img = Image.open(shot_path).convert("RGB")
    W, H = img.size
    pix = img.load()
    bg = tuple(int(v) for v in data["bg"][4:-1].split(","))
    bar = data["bar"]
    centre = (bar["height"] * 2) / 2
    res = {}
    for key, r in data["out"].items():
        if not r:
            continue
        x0 = int((r["left"] - bar["left"]) * 2) - 1
        x1 = int((r["left"] + r["width"] - bar["left"]) * 2) + 1
        y0 = int((r["top"] - bar["top"]) * 2) - 3
        y1 = int((r["top"] + r["height"] - bar["top"]) * 2) + 3
        top = bot = None
        # Adaptive ink threshold: half the window's peak contrast, so the
        # AA fringe is cut at the 50% blend regardless of bg/ink colour.
        dmax = 0
        for y in range(max(0, y0), min(H, y1)):
            for x in range(max(0, x0), min(W, x1)):
                d = max(abs(a - b) for a, b in zip(pix[x, y], bg))
                dmax = max(dmax, d)
        thr = max(12.0, dmax * 0.5)
        for y in range(max(0, y0), min(H, y1)):
            for x in range(max(0, x0), min(W, x1)):
                p = pix[x, y]
                if max(abs(a - b) for a, b in zip(p, bg)) > thr:
                    top = y if top is None else top
                    bot = y
        if top is None:
            continue
        res[key] = ((top + bot) / 2 - centre) / 2, (bot - top + 1) / 2
    return res


def check_vertical(page, tag, shot_path):
    d = vertical_deltas(page, shot_path)
    vals = {k: v[0] for k, v in d.items()}
    for k, v in sorted(vals.items()):
        check(abs(v) <= 0.6, f"{tag}/{k}: ink centre delta {v:+.2f}px (|Δ|≤0.6)")
    if vals:
        spread = max(vals.values()) - min(vals.values())
        check(spread <= 1.0, f"{tag}: category spread {spread:.2f}px (≤1.0)")
    if d.get("ticon") and d.get("temp"):
        check(
            abs(d["ticon"][1] - d["temp"][1]) <= 2.0,
            f"{tag}: ticon ink height {d['ticon'][1]:.1f} vs temp {d['temp'][1]:.1f} (Δ≤2)",
        )


def horizontal_gaps(page, tag):
    data = page.evaluate(
        """() => {
        const bar = document.querySelector(".bar");
        const labelGap = parseFloat(
            getComputedStyle(bar).getPropertyValue("--ob-gap-label"),
        );
        const groupGap = parseFloat(
            getComputedStyle(bar).getPropertyValue("--ob-gap-group"),
        );
        const pairs = [];
        for (const cell of bar.querySelectorAll(".cell")) {
            const label = cell.querySelector(":scope > .label");
            const part = cell.querySelector(".vc .part");
            if (label && part)
                pairs.push([
                    label.textContent.trim(),
                    part.getBoundingClientRect().left
                        - label.getBoundingClientRect().right,
                ]);
        }
        const divs = [];
        const cells = [...bar.querySelectorAll(".cell")];
        for (let i = 1; i < cells.length; i++) {
            if (!cells[i].classList.contains("groupstart")) continue;
            const r = cells[i].getBoundingClientRect();
            const prev = cells[i - 1].getBoundingClientRect();
            const inner = cells[i].firstElementChild;
            divs.push([
                r.left - prev.right,
                inner ? inner.getBoundingClientRect().left - r.left - 1 : null,
            ]);
        }
        return { labelGap, groupGap, pairs, divs };
    }""",
    )
    for name, gap in data["pairs"]:
        check(
            abs(gap - data["labelGap"]) <= 1.5,
            f"{tag}: label→reading {name!r} {gap:.1f}px == {data['labelGap']:g}",
        )
    for left, right in data["divs"]:
        check(
            right is not None
            and abs(left - data["groupGap"]) <= 1.5
            and abs(right - data["groupGap"]) <= 1.5,
            f"{tag}: divider {left:.1f}/{right if right is None else round(right,1)}px "
            f"symmetric around {data['groupGap']:g}",
        )


def make_segments(page, raw_path, state):
    """3x-zoom crops of the four structural segments for visual inspection."""
    xs = page.evaluate(
        """() => {
        const bar = document.querySelector(".bar").getBoundingClientRect();
        return [...document.querySelectorAll(".bar .cell.groupstart")].map(
            (c) => c.getBoundingClientRect().left - bar.left,
        );
    }""",
    )
    if len(xs) < 6:
        return
    bounds = [
        (0, xs[0]),
        (xs[0], xs[2]),
        (xs[3], xs[5]),
        (xs[5], None),
    ]
    names = ["cpu", "gpu-ram", "disk-net", "game"]
    img = Image.open(raw_path)
    for (x0, x1), name in zip(bounds, names):
        box = (
            int(x0 * 2) - 4,
            0,
            min(int((x1 if x1 is not None else 10000) * 2) + 4, img.width),
            img.height,
        )
        crop = img.crop(box)
        crop = crop.resize((int(crop.width * 1.5), int(crop.height * 1.5)), Image.NEAREST)
        crop.save(str(REPORTS / f"seg-{name}-{state}.png"))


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
                (
                    "gaming-aurora",
                    {
                        "overlayOrder": [
                            "game", "cpu", "gpu", "ram", "vram", "disk", "net",
                        ]
                    },
                ),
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
                check_vertical(page, name, REPORTS / f"{name}-typical.png")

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
                    horizontal_gaps(page, f"{name}/{label}")
                    if name == "normal-aurora" and label in ("minimum", "maximum"):
                        raw = REPORTS / f"raw-{label}.png"
                        page.screenshot(path=str(raw))
                        make_segments(page, raw, label)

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

            # Cross-theme inversion: the main window runs the LIGHT Frost
            # theme while the status bar runs dark Ember. Lucide child
            # icons must take the bar's semantic colours, never inherit the
            # body's light foreground.
            print("[cross-theme frost-main + ember-bar]")
            ctx = browser.new_context(
                viewport={"width": 1280, "height": 720},
                device_scale_factor=2,
            )
            page2 = ctx.new_page()
            page2.on("pageerror", lambda e: errors.append(str(e)))
            page2.add_init_script(
                f"window.__foConfig = {json.dumps(DEFAULT_CONFIG)};"
            )
            page2.add_init_script(
                "try { localStorage.setItem('theme', 'Frost'); } catch {}"
            )
            page2.add_init_script(MOCK)
            page2.goto(URL, wait_until="load", timeout=120_000)
            page2.wait_for_selector(".row .part", timeout=60_000)
            set_reading(page2, {**TYPICAL, "history": EMBER_HISTORY})
            settle(page2, 2.5)
            before = fits_count(page2)
            set_behavior(
                page2,
                overlayTheme="Ember",
                overlayChartMetrics=["cpu", "gpu", "ram", "disk", "net"],
                # opacity 60 over the light browser page would wash the bar
                # out; the real window is transparent over the desktop.
                overlayOpacity=100,
            )
            count = wait_fits(page2, before + 1)
            time.sleep(0.4)
            check(
                fits_count(page2) == count,
                "frost/ember: layout change refits exactly once",
            )
            settle(page2)
            emulate_fit(page2)
            base = page2.evaluate(MEASURE)
            page2.screenshot(path=str(REPORTS / "ember-typical.png"))
            check_vertical(page2, "frost/ember", REPORTS / "ember-typical.png")
            cols = page2.evaluate(COLORS)
            check(
                cols["ticon"] == "rgb(255, 210, 123)",
                f"ticon takes Ember --fob-temperature, got {cols['ticon']}",
            )
            check(
                cols["gicon"] == "rgb(136, 222, 176)",
                f"gicon takes Ember --fob-ok, got {cols['gicon']}",
            )
            check(
                cols["body"] not in (cols["ticon"], cols["gicon"]),
                f"icons do not inherit the body foreground ({cols['body']})",
            )
            check(cols["bar"] != cols["body"], "bar pins its own foreground")
            check(cols["fadeDisk"] and cols["fadeNet"], "disk/net gradients defined")
            check(
                bool(cols["endDisk"]) and bool(cols["endNet"]),
                f"disk/net end-dot colour pinned "
                f"({cols['endDisk']!r} / {cols['endNet']!r})",
            )
            for label, reading in [
                ("maximum", {**MAXIMUM, "history": EMBER_HISTORY_HOT}),
                ("typical", {**TYPICAL, "history": EMBER_HISTORY}),
            ]:
                before = fits_count(page2)
                set_reading(page2, reading)
                settle(page2)
                emulate_fit(page2)
                after = page2.evaluate(MEASURE)
                check(
                    fits_count(page2) == before,
                    f"frost/ember/{label}: overlay_fit not called while reading changes",
                )
                same_widths(base, after, f"frost/ember/{label}")
                page2.screenshot(path=str(REPORTS / f"ember-{label}.png"))
            ctx.close()

            # The voltage label change (Vcore <-> VID) is a layout change:
            # exactly one refit each, never more.
            print("[voltage-source refit]")
            before = fits_count(page)
            set_reading(page, {**TYPICAL, "cpuVoltageSource": "requested"})
            settle(page)
            emulate_fit(page)
            count = wait_fits(page, before + 1)
            time.sleep(0.4)
            check(fits_count(page) == count, "VID label refits exactly once")
            horizontal_gaps(page, "vid-state")
            before = count
            set_reading(page, TYPICAL)
            settle(page)
            emulate_fit(page)
            count = wait_fits(page, before + 1)
            time.sleep(0.4)
            check(fits_count(page) == count, "Vcore label refits exactly once")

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
        # npm spawns vite as a child process; terminate() alone leaves the
        # child holding the port and serving a stale directory snapshot.
        subprocess.run(
            ["taskkill", "/F", "/T", "/PID", str(server.pid)],
            capture_output=True,
        )

    if failures:
        print(f"\n{len(failures)} FAILURES")
        for f in failures:
            print(f"  - {f}")
        return 1
    print(f"\nPASS: width sweep stable, screenshots in {REPORTS}")
    return 0


if __name__ == "__main__":
    sys.exit(main())