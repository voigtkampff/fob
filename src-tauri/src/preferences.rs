use serde::Serialize;
use serde_json::Value;
use std::{fs, path::Path, sync::Mutex};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

/// Fields the status bar can show (METRICS in src/lib/utils/overlay.js). The
/// enabled ones are one flat set; their position on the bar comes from
/// `overlayOrder`, which lists blocks, not fields.
pub const OVERLAY_METRICS: [&str; 16] = [
    "cpu",
    "cpuPower",
    "cpuTemp",
    "cpuVoltage",
    "cpuClock",
    "gpu",
    "power",
    "gpuTemp",
    "ram",
    "vram",
    "disk",
    "net",
    "gameFps",
    "gameLow1",
    "gameFrameTime",
    "gameInputLatency",
];
/// The fields with a history to chart (CHART_METRICS in overlay.js): CPU/GPU
/// usage and the single readings that already had one. Power, temperature,
/// voltage and frequency have no chart.
pub const OVERLAY_CHART_METRICS: [&str; 5] = ["cpu", "gpu", "ram", "disk", "net"];
/// The bar's blocks, in the default order (BLOCKS in overlay.js). A block is
/// dragged as a whole; the fields inside it keep a fixed order.
pub const OVERLAY_BLOCKS: [&str; 7] = ["cpu", "gpu", "ram", "vram", "disk", "net", "game"];
/// Reorderable status-bar slots of each family (FIELD_SLOTS in overlay.js).
pub const OVERLAY_FIELD_SLOTS_CPU: [&str; 5] =
    ["cpu", "cpuPower", "cpuTemp", "cpuVoltage", "cpuClock"];
pub const OVERLAY_FIELD_SLOTS_GPU: [&str; 3] = ["gpu", "power", "gpuTemp"];
pub const OVERLAY_FIELD_SLOTS_GAME: [&str; 4] =
    ["gameFps", "gameLow1", "gameFrameTime", "gameInputLatency"];
/// Cards of the Dashboard tab and of the Processes tab's stats row, in their
/// default order (DASHBOARD_CARDS and PROCESS_CARDS in src/lib/utils/layout-order.js).
pub const DASHBOARD_CARDS: [&str; 6] = ["cpu", "gpu", "memory", "disk", "network", "temp"];
pub const PROCESS_CARDS: [&str; 7] = [
    "cpu", "memory", "gpu", "storage", "system", "network", "temp",
];
fn known_order(value: &Value, known: &[&str]) -> bool {
    value.as_array().is_some_and(|list| {
        let ids: Vec<_> = list.iter().filter_map(Value::as_str).collect();
        ids.len() == list.len()
            && ids.iter().all(|id| known.contains(id))
            && ids.iter().enumerate().all(|(i, id)| !ids[..i].contains(id))
    })
}
const PROCESS_COLUMNS: u64 = 2;
fn migrate_columns(config: &mut Value, saved: &Value) {
    if saved["behavior"]["processColumns"].as_u64() != Some(PROCESS_COLUMNS) {
        config["appearance"]["columnVisibility"]["gpu_usage"] = Value::Bool(true);
    }
}
/// Bounds of a column width set by hand (manualMin, manualMax in
/// src/lib/utils/table-layout.js).
const COLUMN_WIDTH_MIN: f64 = 48.0;
const COLUMN_WIDTH_MAX: f64 = 1200.0;
fn defaults() -> Value {
    serde_json::from_str(include_str!(
        "../../src/lib/definitions/default-config.json"
    ))
    .unwrap()
}
#[derive(Clone, Serialize)]
pub struct Snapshot {
    config: Value,
    revision: u64,
    ready: bool,
    overlay_behavior: Option<Value>,
}
#[derive(Default)]
struct Steam {
    session: crate::steam_games::Session,
    stop: Option<std::sync::mpsc::Sender<()>>,
    epoch: u64,
}

pub struct Preferences(Mutex<Snapshot>, Mutex<Steam>);
impl Default for Preferences {
    fn default() -> Self {
        Self(
            Mutex::new(Snapshot {
                config: defaults(),
                revision: 0,
                ready: false,
                overlay_behavior: None,
            }),
            Mutex::new(Steam::default()),
        )
    }
}
pub(crate) fn merge(config: &mut Value, patch: &Value) {
    for group in ["appearance", "behavior"] {
        let Some(values) = patch[group].as_object() else {
            continue;
        };
        for (key, value) in values {
            if group == "appearance" && key == "columnVisibility" {
                if let Some(columns) = value.as_object() {
                    for (column, visible) in columns {
                        if config[group][key].get(column).is_some() && visible.is_boolean() {
                            config[group][key][column] = visible.clone();
                        }
                    }
                }
                continue;
            }
            if group == "behavior" && key == "columnWidths" {
                if let Some(widths) = value.as_object() {
                    let known = &config["appearance"]["columnVisibility"];
                    let kept: serde_json::Map<String, Value> = widths
                        .iter()
                        .filter(|(id, _)| known.get(id.as_str()).is_some())
                        .filter_map(|(id, width)| {
                            let width = width.as_f64().filter(|w| w.is_finite())?;
                            let width = width.round().clamp(COLUMN_WIDTH_MIN, COLUMN_WIDTH_MAX);
                            Some((id.clone(), Value::from(width as u64)))
                        })
                        .collect();
                    config[group][key] = Value::Object(kept);
                }
                continue;
            }
            // Status-bar presets merge per preset id and per field: a partial
            // patch (one height edit from one window) must not wipe the other
            // fields — position, dock, opacity — or the other presets. An
            // explicit `"position": null` still writes null (reset).
            if group == "behavior" && key == "overlayPresets" {
                let Some(incoming) = value.as_object() else {
                    continue;
                };
                let known = ["daily", "compact", "gaming"];
                if !incoming
                    .iter()
                    .all(|(id, profile)| known.contains(&id.as_str()) && profile.is_object())
                {
                    continue;
                }
                let mut map = config["behavior"]["overlayPresets"]
                    .as_object()
                    .cloned()
                    .unwrap_or_default();
                for (id, profile) in incoming {
                    let mut target = map
                        .get(id)
                        .cloned()
                        .filter(|v| v.is_object())
                        .unwrap_or_else(|| Value::Object(Default::default()));
                    let target_obj = target.as_object_mut().unwrap();
                    for (field, field_val) in profile.as_object().unwrap() {
                        if field == "fieldOrder" {
                            if let (Some(old), Some(new)) = (
                                target_obj.get("fieldOrder").and_then(Value::as_object),
                                field_val.as_object(),
                            ) {
                                let mut merged = old.clone();
                                for (family, order) in new {
                                    merged.insert(family.clone(), order.clone());
                                }
                                target_obj.insert("fieldOrder".into(), Value::Object(merged));
                                continue;
                            }
                        }
                        target_obj.insert(field.clone(), field_val.clone());
                    }
                    map.insert(id.clone(), target);
                }
                config["behavior"]["overlayPresets"] = Value::Object(map);
                continue;
            }
            let valid = match key.as_str() {
                "itemsPerPage" => value
                    .as_u64()
                    .is_some_and(|n| [10, 15, 25, 50, 100, 250, 500].contains(&n)),
                "refreshRate" => value.as_u64().is_some_and(|n| (1000..=30000).contains(&n)),
                "menuBarEnabled" | "keepRunning" | "startInTray" | "miniPinned"
                | "overlayEnabled" | "overlayLocked" | "launchAtLogin" | "overlayAutoGaming" => {
                    value.is_boolean()
                }
                // Fob status bar (overlay.rs, src/lib/utils/overlay.js).
                "overlayOpacity" => value.as_u64().is_some_and(|n| n <= 100),
                // Glass strength (0..100): main window theme.ts -> --surface-alpha;
                // mini window MenuBarOverview reads its own miniBlur.
                "mainBlur" | "miniBlur" => value.as_u64().is_some_and(|n| (0..=100).contains(&n)),
                "overlayCharts" => value.is_boolean(),
                "overlayPreset" => matches!(value.as_str(), Some("daily" | "compact" | "gaming")),
                "overlayDensity" => matches!(value.as_str(), Some("normal" | "compact")),
                "overlayHeight" => value.as_u64().is_some_and(|n| (28..=56).contains(&n)),
                "overlayTheme" => value.as_str().is_some_and(|name| {
                    name.len() <= 64 && name.chars().all(|c| c.is_ascii_alphanumeric())
                }),
                "overlayDock" => matches!(value.as_str(), Some("top" | "bottom" | "free")),
                "overlayChartMetrics" => value.as_array().is_some_and(|list| {
                    let ids: Vec<_> = list.iter().filter_map(Value::as_str).collect();
                    ids.len() == list.len()
                        && ids.iter().all(|id| OVERLAY_CHART_METRICS.contains(id))
                        && ids.iter().enumerate().all(|(i, id)| !ids[..i].contains(id))
                }),
                "overlayMetrics" => value.as_array().is_some_and(|list| {
                    let ids: Vec<_> = list.iter().filter_map(Value::as_str).collect();
                    ids.len() == list.len()
                        && ids.iter().all(|id| OVERLAY_METRICS.contains(id))
                        && ids.iter().enumerate().all(|(i, id)| !ids[..i].contains(id))
                }),
                "overlayOrder" => known_order(value, &OVERLAY_BLOCKS),
                "overlayBlocks" => known_order(value, &OVERLAY_BLOCKS),
                "overlayFieldOrder" => value.as_object().is_some_and(|obj| {
                    obj.len() == 3
                        && obj
                            .get("cpu")
                            .is_some_and(|v| field_order_valid(v, &OVERLAY_FIELD_SLOTS_CPU))
                        && obj
                            .get("gpu")
                            .is_some_and(|v| field_order_valid(v, &OVERLAY_FIELD_SLOTS_GPU))
                        && obj
                            .get("game")
                            .is_some_and(|v| field_order_valid(v, &OVERLAY_FIELD_SLOTS_GAME))
                }),
                "miniOpacity" => value.as_u64().is_some_and(|n| (0..=100).contains(&n)),
                "processView" => matches!(value.as_str(), Some("flat" | "tree")),
                // Overview trend window (Dashboard.svelte): the backend only
                // keeps 2 minutes of samples, so the pills are 1/2 min only.
                "dashboardWindowMs" => value
                    .as_u64()
                    .is_some_and(|n| matches!(n, 60_000 | 120_000)),
                "columnOrder" => {
                    let known: Vec<&str> = config["appearance"]["columnVisibility"]
                        .as_object()
                        .map(|columns| {
                            columns
                                .keys()
                                .map(String::as_str)
                                .filter(|id| *id != "name")
                                .collect()
                        })
                        .unwrap_or_default();
                    known_order(value, &known)
                }
                "dashboardCards" => known_order(value, &DASHBOARD_CARDS),
                "processCards" => known_order(value, &PROCESS_CARDS),
                "processColumns" => value.as_u64() == Some(PROCESS_COLUMNS),
                "miniHotkey" | "overlayHotkey" | "mainHotkey" => value.as_str().is_some_and(|s| {
                    s.is_empty() || crate::hotkey::parse(s).is_ok_and(|c| c.canonical() == s)
                }),
                "language" => matches!(value.as_str(), Some("auto" | "en" | "zh")),
                "defaultStatusFilter" => matches!(
                    value.as_str(),
                    Some("all" | "running" | "sleeping" | "idle" | "unknown")
                ),
                _ => false,
            };
            if group == "behavior" && valid {
                config[group][key] = value.clone();
            }
            if group == "behavior" && valid && key == "overlayOpacity" {
                config[group][key] = Value::from(value.as_u64().unwrap_or(60).max(10));
            }
        }
    }
    config["appearance"]["columnVisibility"]["name"] = Value::Bool(true);
}

/// 0.8.13: an old configuration has overlayMetrics (a flat list) but no
/// overlayOrder. Keep its arrangement by deriving the block order from the
/// first block it mentions, then fill in the blocks it never showed at their
/// default places. A saved order that fails validation is treated the same
/// way; the field set itself is left exactly as the user saved it.
fn migrate_overlay_order(config: &mut Value, saved: &Value) {
    let behavior = &saved["behavior"];
    if let Some(order) = behavior["overlayOrder"].as_array() {
        let ids: Vec<&str> = order.iter().filter_map(Value::as_str).collect();
        if ids.len() == order.len()
            && ids.iter().all(|id| OVERLAY_BLOCKS.contains(id))
            && ids.iter().enumerate().all(|(i, id)| !ids[..i].contains(id))
        {
            let mut full: Vec<&str> = ids;
            for (i, block) in OVERLAY_BLOCKS.iter().enumerate() {
                if full.contains(block) {
                    continue;
                }
                let at = OVERLAY_BLOCKS[..i]
                    .iter()
                    .rev()
                    .find_map(|before| full.iter().position(|id| id == before))
                    .map_or(0, |at| at + 1);
                full.insert(at, block);
            }
            config["behavior"]["overlayOrder"] =
                Value::Array(full.into_iter().map(Value::from).collect());
            return;
        }
    }
    let mut order: Vec<&str> = Vec::new();
    for field in behavior["overlayMetrics"].as_array().into_iter().flatten() {
        let Some(field) = field.as_str() else {
            continue;
        };
        let Some(block) = block_of(field) else {
            continue;
        };
        if !order.contains(&block) {
            order.push(block);
        }
    }
    for block in OVERLAY_BLOCKS {
        if !order.contains(&block) {
            order.push(block);
        }
    }
    config["behavior"]["overlayOrder"] = Value::Array(order.into_iter().map(Value::from).collect());
}

fn ordered_slots(value: &Value, defaults: &[&'static str]) -> Option<Vec<&'static str>> {
    let list = value.as_array()?;
    let ids: Vec<&str> = list.iter().filter_map(Value::as_str).collect();
    if ids.len() != list.len()
        || !ids.iter().all(|id| defaults.contains(id))
        || !ids.iter().enumerate().all(|(i, id)| !ids[..i].contains(id))
    {
        return None;
    }
    let mut full: Vec<&'static str> = ids
        .iter()
        .map(|id| {
            defaults
                .iter()
                .find(|slot| **slot == *id)
                .copied()
                .expect("validated slot")
        })
        .collect();
    for slot in defaults {
        if !full.contains(slot) {
            full.push(slot);
        }
    }
    Some(full)
}

fn field_order_valid(value: &Value, defaults: &[&'static str]) -> bool {
    ordered_slots(value, defaults).is_some()
}

/// 0.8.13: an old configuration has no block visibility set. Keep every
/// block that had at least one enabled field; the field set itself is not
/// touched, so child choices survive a later parent off/on.
fn migrate_overlay_blocks(config: &mut Value, saved: &Value) {
    if let Some(blocks) = saved["behavior"]["overlayBlocks"].as_array() {
        let ids: Vec<&str> = blocks.iter().filter_map(Value::as_str).collect();
        if ids.len() == blocks.len()
            && ids.iter().all(|id| OVERLAY_BLOCKS.contains(id))
            && ids.iter().enumerate().all(|(i, id)| !ids[..i].contains(id))
        {
            config["behavior"]["overlayBlocks"] = Value::Array(blocks.clone());
            return;
        }
    }
    let mut visible = [false; OVERLAY_BLOCKS.len()];
    for field in saved["behavior"]["overlayMetrics"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        if let Some(block) = block_of(field) {
            if let Some(index) = OVERLAY_BLOCKS.iter().position(|id| *id == block) {
                visible[index] = true;
            }
        }
    }
    config["behavior"]["overlayBlocks"] = Value::Array(
        OVERLAY_BLOCKS
            .iter()
            .zip(visible)
            .filter(|(_, on)| *on)
            .map(|(id, _)| Value::from(*id))
            .collect(),
    );
}

/// 0.8.13: old configurations have no per-family slot order, so those get
/// the default order; a partial or invalid saved order is completed or
/// replaced. This never derives from the old flat field list.
fn migrate_overlay_field_order(config: &mut Value, saved: &Value) {
    let source = saved["behavior"]["overlayFieldOrder"].as_object();
    let mut out = serde_json::Map::new();
    for (family, defaults) in [
        ("cpu", &OVERLAY_FIELD_SLOTS_CPU[..]),
        ("gpu", &OVERLAY_FIELD_SLOTS_GPU[..]),
        ("game", &OVERLAY_FIELD_SLOTS_GAME[..]),
    ] {
        let order = source
            .and_then(|obj| obj.get(family))
            .and_then(|value| ordered_slots(value, defaults))
            .unwrap_or_else(|| defaults.to_vec());
        out.insert(
            family.to_string(),
            Value::Array(order.into_iter().map(Value::from).collect()),
        );
    }
    config["behavior"]["overlayFieldOrder"] = Value::Object(out);
}

/// The block a status-bar field belongs to (BLOCKS in overlay.js).
fn block_of(field: &str) -> Option<&'static str> {
    match field {
        "cpu" | "cpuPower" | "cpuTemp" | "cpuVoltage" | "cpuClock" => Some("cpu"),
        "gpu" | "power" | "gpuTemp" => Some("gpu"),
        "ram" => Some("ram"),
        "vram" => Some("vram"),
        "disk" => Some("disk"),
        "net" => Some("net"),
        "gameFps" | "gameLow1" | "gameFrameTime" | "gameInputLatency" => Some("game"),
        _ => None,
    }
}
fn persist(path: &Path, config: &Value) -> Result<(), String> {
    let parent = path.parent().ok_or("Settings location unavailable")?;
    fs::create_dir_all(parent).map_err(|e| format!("Could not create settings folder: {e}"))?;
    let temporary = path.with_extension("json.tmp");
    fs::write(
        &temporary,
        serde_json::to_vec_pretty(config).map_err(|e| e.to_string())?,
    )
    .map_err(|e| format!("Could not save settings: {e}"))?;
    fs::rename(&temporary, path).map_err(|e| {
        let _ = fs::remove_file(&temporary);
        format!("Could not replace settings: {e}")
    })
}
fn load(path: &Path, legacy: Option<&Value>) -> Result<Option<Value>, String> {
    let existing = match fs::read(path) {
        Ok(bytes) => Some(
            serde_json::from_slice::<Value>(&bytes)
                .map_err(|e| format!("Could not read settings: {e}"))?,
        ),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("Could not read settings: {e}")),
    };
    let Some(source) = existing.as_ref().or(legacy) else {
        return Ok(None);
    };
    let mut config = defaults();
    merge(&mut config, source);
    migrate_columns(&mut config, source);
    migrate_overlay_order(&mut config, source);
    migrate_overlay_blocks(&mut config, source);
    migrate_overlay_field_order(&mut config, source);
    if existing.is_none() {
        persist(path, &config)?;
    }
    Ok(Some(config))
}

const PRESET_FIELDS: [(&str, &str); 10] = [
    ("overlayMetrics", "metrics"),
    ("overlayBlocks", "blocks"),
    ("overlayOrder", "order"),
    ("overlayFieldOrder", "fieldOrder"),
    ("overlayChartMetrics", "charts"),
    ("overlayDensity", "density"),
    ("overlayHeight", "height"),
    ("overlayOpacity", "opacity"),
    ("overlayDock", "dock"),
    ("overlayTheme", "theme"),
];

fn preset_patch(config: &Value, id: &str) -> Value {
    let profile = &config["behavior"]["overlayPresets"][id];
    let mut patch = serde_json::json!({ "behavior": { "overlayPreset": id } });
    for (key, field) in PRESET_FIELDS {
        patch["behavior"][key] = profile[field].clone();
    }
    patch
}

fn publish(app: &AppHandle, state: &mut Snapshot, steam: &Steam) -> Result<(), String> {
    state.overlay_behavior = gaming_override(&state.config, steam.session.gaming());
    state.revision += 1;
    app.emit("preferences-change", state.clone())
        .map_err(|e| e.to_string())
}

fn gaming_override(config: &Value, gaming: bool) -> Option<Value> {
    if !gaming || config["behavior"]["overlayPreset"] == "gaming" {
        return None;
    }
    let mut effective = config.clone();
    merge(&mut effective, &preset_patch(config, "gaming"));
    Some(effective["behavior"].take())
}

fn merge_overlay_edit(config: &mut Value, mut patch: Value, edit_for: Option<&str>) {
    if edit_for.is_some_and(|id| config["behavior"]["overlayPreset"] != id) {
        if let Some(behavior) = patch["behavior"].as_object_mut() {
            for (key, _) in PRESET_FIELDS {
                behavior.remove(key);
            }
        }
    }
    merge(config, &patch);
}

fn auto_enabled(config: &Value) -> bool {
    cfg!(windows) && config["behavior"]["overlayAutoGaming"] == true
}

fn sync_steam(app: &AppHandle, state: &Snapshot, steam: &mut Steam) -> Result<(), String> {
    if !auto_enabled(&state.config) {
        steam.stop.take();
        steam.session.stop();
        return Ok(());
    }
    if steam.stop.is_some() {
        return Ok(());
    }
    let (stop, wake) = std::sync::mpsc::channel();
    steam.epoch += 1;
    let epoch = steam.epoch;
    let app = app.clone();
    std::thread::Builder::new()
        .name("fob-steam-games".into())
        .spawn(move || {
            let mut detector = crate::steam_games::Detector::default();
            loop {
                if !matches!(wake.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty)) {
                    break;
                }
                let presence = detector.sample();
                let changed = {
                    let service = app.state::<Preferences>();
                    let Ok(mut current) = service.0.lock() else {
                        break;
                    };
                    let Ok(mut steam) = service.1.lock() else {
                        break;
                    };
                    if steam.stop.is_none() || steam.epoch != epoch {
                        break;
                    }
                    if steam.session.observe(presence, std::time::Instant::now()) {
                        let _ = publish(&app, &mut current, &steam);
                        true
                    } else {
                        false
                    }
                };
                if changed {
                    crate::overlay::sync(&app, true);
                }
                if !matches!(
                    wake.recv_timeout(std::time::Duration::from_millis(500)),
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout)
                ) {
                    break;
                }
            }
        })
        .map_err(|e| e.to_string())?;
    steam.stop = Some(stop);
    Ok(())
}

pub fn overlay_preferences(app: &AppHandle) -> Option<Value> {
    let service = app.state::<Preferences>();
    let state = service.0.lock().ok()?;
    let mut effective = state.config.clone();
    if let Some(behavior) = &state.overlay_behavior {
        effective["behavior"] = behavior.clone();
    }
    Some(effective)
}

pub fn is_saved_overlay_preset(app: &AppHandle, preset: &str) -> bool {
    app.state::<Preferences>()
        .0
        .lock()
        .is_ok_and(|state| state.config["behavior"]["overlayPreset"] == preset)
}

#[tauri::command]
pub async fn read_preferences(
    app: AppHandle,
    window: WebviewWindow,
    legacy: Option<Value>,
) -> Result<Snapshot, String> {
    let migrate = window.label() == "main";
    tauri::async_runtime::spawn_blocking(move || {
        let service = app.state::<Preferences>();
        let mut state = service.0.lock().map_err(|e| e.to_string())?;
        if !state.ready {
            let path = app
                .path()
                .app_config_dir()
                .map_err(|e| e.to_string())?
                .join("settings.json");
            if let Some(config) = load(&path, if migrate { legacy.as_ref() } else { None })? {
                state.config = config;
                state.ready = true;
                let mut steam = service.1.lock().map_err(|e| e.to_string())?;
                publish(&app, &mut state, &steam)?;
                sync_steam(&app, &state, &mut steam)?;
                let (app, config) = (app.clone(), state.config.clone());
                let login = config["behavior"]["launchAtLogin"]
                    .as_bool()
                    .unwrap_or(false);
                std::thread::spawn(move || {
                    crate::autostart::sync(login);
                    crate::overlay::sync(&app, false);
                });
            }
        }
        Ok(state.clone())
    })
    .await
    .map_err(|e| e.to_string())?
}
pub fn apply_patch(app: &AppHandle, patch: &Value) -> Result<Snapshot, String> {
    apply_change(app, patch.clone(), None, None)
}

fn apply_change(
    app: &AppHandle,
    mut patch: Value,
    preset: Option<&str>,
    edit_for: Option<&str>,
) -> Result<Snapshot, String> {
    let service = app.state::<Preferences>();
    let mut state = service.0.lock().map_err(|e| e.to_string())?;
    if !state.ready {
        return Err("Settings are still starting. Try again shortly.".into());
    }
    if let Some(id) = preset {
        if !matches!(id, "daily" | "compact" | "gaming") {
            return Err("Unknown status bar preset".into());
        }
        patch = preset_patch(&state.config, id);
    }
    let mut next = state.config.clone();
    merge_overlay_edit(&mut next, patch, edit_for);
    let changed = next != state.config;
    if changed {
        let path = app
            .path()
            .app_config_dir()
            .map_err(|e| e.to_string())?
            .join("settings.json");
        persist(&path, &next)?;
        state.config = next;
    }
    if changed || preset.is_some() {
        let mut steam = service.1.lock().map_err(|e| e.to_string())?;
        if preset.is_some() && auto_enabled(&state.config) {
            steam.session.manual();
        }
        sync_steam(app, &state, &mut steam)?;
        publish(app, &mut state, &steam)?;
        let app = app.clone();
        std::thread::spawn(move || crate::overlay::sync(&app, false));
    }
    Ok(state.clone())
}
#[tauri::command]
pub async fn update_preferences(
    app: AppHandle,
    mut patch: Value,
    preset: Option<String>,
    overlay_edit_for: Option<String>,
) -> Result<Snapshot, String> {
    if let Some(behavior) = patch["behavior"].as_object_mut() {
        behavior.remove("miniHotkey");
        behavior.remove("overlayHotkey");
        behavior.remove("mainHotkey");
    }
    tauri::async_runtime::spawn_blocking(move || {
        apply_change(&app, patch, preset.as_deref(), overlay_edit_for.as_deref())
    })
    .await
    .map_err(|e| e.to_string())?
}

pub fn save_overlay_drag(app: &AppHandle, preset: &str, patch: Value) {
    let _ = apply_change(app, patch, None, Some(preset));
}

#[derive(Debug, PartialEq)]
pub struct Startup {
    pub first_launch: bool,
    pub tray: bool,
    pub start_in_tray: bool,
    pub mini_pinned: bool,
    pub language: Option<String>,
    pub mini_hotkey: String,
    pub overlay_hotkey: String,
    pub main_hotkey: String,
    pub launch_at_login: bool,
}
pub fn startup_from(saved: Option<&Value>) -> Startup {
    let mut config = defaults();
    if let Some(saved) = saved {
        merge(&mut config, saved);
    }
    let flag = |key: &str| config["behavior"][key].as_bool().unwrap_or(true);
    Startup {
        first_launch: saved.is_none(),
        tray: flag("menuBarEnabled"),
        start_in_tray: flag("startInTray"),
        mini_pinned: config["behavior"]["miniPinned"].as_bool().unwrap_or(false),
        language: config["behavior"]["language"].as_str().map(str::to_owned),
        mini_hotkey: config["behavior"]["miniHotkey"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
        main_hotkey: config["behavior"]["mainHotkey"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
        overlay_hotkey: config["behavior"]["overlayHotkey"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
        launch_at_login: config["behavior"]["launchAtLogin"]
            .as_bool()
            .unwrap_or(false),
    }
}
pub fn startup(app: &AppHandle) -> Startup {
    let saved = app
        .path()
        .app_config_dir()
        .ok()
        .and_then(|dir| fs::read(dir.join("settings.json")).ok())
        .map(|bytes| serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null));
    startup_from(saved.as_ref())
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gaming_override_preserves_saved_preset_and_survives_intentional_profile_edits() {
        let mut saved = defaults();
        let compact = preset_patch(&saved, "compact");
        merge(&mut saved, &compact);
        merge(
            &mut saved,
            &serde_json::json!({"behavior": {
                "overlayAutoGaming": true,
                "overlayEnabled": false,
                "overlayPresets": {"gaming": {
                    "position": {"monitor": "fixture", "dx": 100, "dy": 200},
                    "dock": "free", "height": 48, "opacity": 70, "theme": "testTheme",
                    "order": ["gpu", "game", "cpu"], "charts": ["gpu"]
                }}
            }}),
        );
        let baseline = saved.clone();
        let effective = gaming_override(&saved, true).unwrap();
        let gaming = &saved["behavior"]["overlayPresets"]["gaming"];
        for (key, field) in PRESET_FIELDS {
            assert_eq!(effective[key], gaming[field], "{key}");
        }
        assert_eq!(effective["overlayPreset"], "gaming");
        assert_eq!(effective["overlayEnabled"], false);
        assert_eq!(
            effective["overlayPresets"]["gaming"]["position"],
            gaming["position"]
        );
        assert_eq!(saved, baseline);
        assert!(gaming_override(&saved, false).is_none());

        merge_overlay_edit(
            &mut saved,
            serde_json::json!({"behavior": {
                "overlayHeight": 52, "overlayDock": "bottom",
                "overlayPresets": {"gaming": {"height": 52, "dock": "bottom"}}
            }}),
            Some("gaming"),
        );
        assert_eq!(
            saved["behavior"]["overlayHeight"],
            baseline["behavior"]["overlayHeight"]
        );
        assert_eq!(
            saved["behavior"]["overlayDock"],
            baseline["behavior"]["overlayDock"]
        );
        assert_eq!(
            saved["behavior"]["overlayPresets"]["compact"],
            baseline["behavior"]["overlayPresets"]["compact"]
        );
        assert_eq!(gaming_override(&saved, true).unwrap()["overlayHeight"], 52);
        let gaming = preset_patch(&saved, "gaming");
        merge(&mut saved, &gaming);
        assert_eq!(saved["behavior"]["overlayHeight"], 52);
        assert!(gaming_override(&saved, true).is_none());
    }
    /// The source without its `#[cfg(test)]` items. rustfmt puts the end of
    /// a top-level item at column 0, which is where each one stops.
    fn production_code(src: &str) -> String {
        let mut code = String::new();
        let mut in_test = false;
        for line in src.lines() {
            if line == "#[cfg(test)]" {
                in_test = true;
            } else if !in_test {
                code.push_str(line);
                code.push('\n');
            } else if line == "}" || (!line.starts_with([' ', '#']) && line.ends_with(';')) {
                in_test = false;
            }
        }
        code
    }

    /// Bundle identifiers look like com.vendor.app. The only one allowed
    /// in production code is the current identifier, so a retired folder
    /// cannot return. Test examples do not create folders, so they are skipped.
    fn unexpected_app_identifiers(src: &str) -> Vec<String> {
        const CURRENT: &str = "com.hcb.fob";
        let src = production_code(src);
        let src = src.as_str();
        let mut found = Vec::new();
        let mut from = 0;
        while let Some(rel) = src[from..].find("com.") {
            let start = from + rel;
            let rest = &src[start + 4..];
            let first = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
                .count();
            if first == 0 {
                from = start + 4;
                continue;
            }
            let mut end = start + 4 + first;
            while end < src.len() && src.as_bytes()[end] == b'.' {
                let label = &src[end + 1..];
                let n = label
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
                    .count();
                if n == 0 {
                    break;
                }
                end += 1 + n;
            }
            let token = &src[start..end];
            if token != CURRENT {
                found.push(token.to_string());
            }
            from = end;
        }
        found
    }

    #[test]
    fn the_identifier_guard_skips_only_test_items() {
        let src = "fn a() {\n    \"com.old.app\";\n}\n#[cfg(test)]\nmod tests {\n    \"com.vendor.app\";\n}\n#[cfg(test)]\nconst X: &str = \"com.fixture.app\";\nfn b() {\n    \"com.hcb.fob\";\n    \"com.other.app\";\n}\n";
        assert_eq!(
            unexpected_app_identifiers(src),
            ["com.old.app", "com.other.app"]
        );
        assert_eq!(
            unexpected_app_identifiers(&src.replace('\n', "\r\n")),
            ["com.old.app", "com.other.app"]
        );
    }

    #[test]
    fn folders_follow_the_identifier_and_no_debug_log() {
        let conf: Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(conf["identifier"], "com.hcb.fob");
        for (name, src) in [
            ("boot.rs", include_str!("boot.rs")),
            ("preferences.rs", include_str!("preferences.rs")),
            ("companion.rs", include_str!("companion.rs")),
            ("overlay.rs", include_str!("overlay.rs")),
            ("space.rs", include_str!("space.rs")),
            ("main.rs", include_str!("main.rs")),
        ] {
            let unexpected = unexpected_app_identifiers(src);
            assert!(
                unexpected.is_empty(),
                "{name}: unexpected identifier {unexpected:?}"
            );
            assert!(
                !src.contains(concat!("fob", ".log")),
                "{name}: no debug log file"
            );
        }
    }
    use serde_json::json;
    #[test]
    fn mainblur_is_a_percentage_and_invalid_values_are_rejected() {
        let defaults = defaults();
        assert_eq!(defaults["behavior"]["mainBlur"], 50);
        let mut config = defaults.clone();
        merge(&mut config, &json!({"behavior":{"mainBlur":0}}));
        assert_eq!(config["behavior"]["mainBlur"], 0);
        merge(&mut config, &json!({"behavior":{"mainBlur":100}}));
        assert_eq!(config["behavior"]["mainBlur"], 100);
        merge(&mut config, &json!({"behavior":{"mainBlur":101}}));
        assert_eq!(
            config["behavior"]["mainBlur"], 100,
            "out of range is dropped"
        );
        merge(&mut config, &json!({"behavior":{"mainBlur":"50"}}));
        assert_eq!(config["behavior"]["mainBlur"], 100, "strings are dropped");
    }
    #[test]
    fn miniblur_is_a_percentage_and_invalid_values_are_rejected() {
        let defaults = defaults();
        assert_eq!(defaults["behavior"]["miniBlur"], 50);
        let mut config = defaults.clone();
        merge(&mut config, &json!({"behavior":{"miniBlur":0}}));
        assert_eq!(config["behavior"]["miniBlur"], 0);
        merge(&mut config, &json!({"behavior":{"miniBlur":100}}));
        assert_eq!(config["behavior"]["miniBlur"], 100);
        merge(&mut config, &json!({"behavior":{"miniBlur":80}}));
        assert_eq!(config["behavior"]["miniBlur"], 80);
        for bad in [json!(101), json!(-1), json!("80"), json!(80.5)] {
            let before = config.clone();
            merge(&mut config, &json!({"behavior":{"miniBlur":bad}}));
            assert_eq!(config, before, "{bad} is dropped");
        }
    }
    #[test]
    fn partial_overlay_preset_patch_preserves_position_and_other_presets() {
        let mut config = defaults();
        let position = json!({
            "monitor": r"\\.\DISPLAY1",
            "dx": 120,
            "dy": 40,
            "align": "right",
            "anchor_x": 300,
        });
        merge(
            &mut config,
            &json!({ "behavior": { "overlayPresets": {
                "daily": { "position": position, "dock": "bottom", "opacity": 70 },
                "gaming": { "height": 50 },
            } } }),
        );
        // Repeated partial patches, exactly what the settings page sends when
        // one leaf (a height, a metric tick) changes.
        for patch in [
            json!({ "behavior": { "overlayHeight": 48, "overlayPresets": { "daily": { "height": 48 } } } }),
            json!({ "behavior": { "overlayMetrics": ["cpu"], "overlayPresets": { "daily": { "metrics": ["cpu"] } } } }),
            json!({ "behavior": { "overlayPresets": { "daily": { "density": "compact" } } } }),
        ] {
            merge(&mut config, &patch);
            assert_eq!(
                config["behavior"]["overlayPresets"]["daily"]["position"],
                position
            );
            assert_eq!(
                config["behavior"]["overlayPresets"]["daily"]["dock"],
                "bottom"
            );
            assert_eq!(config["behavior"]["overlayPresets"]["daily"]["opacity"], 70);
            assert_eq!(config["behavior"]["overlayPresets"]["gaming"]["height"], 50);
        }
        // An explicit reset still writes null.
        merge(
            &mut config,
            &json!({ "behavior": { "overlayPresets": { "daily": { "position": null } } } }),
        );
        assert_eq!(
            config["behavior"]["overlayPresets"]["daily"]["position"],
            Value::Null
        );
        assert_eq!(config["behavior"]["overlayPresets"]["gaming"]["height"], 50);
    }
    #[test]
    fn overlay_preset_density_and_height_are_validated() {
        let defaults = defaults();
        assert_eq!(defaults["behavior"]["overlayPreset"], "daily");
        assert_eq!(defaults["behavior"]["overlayDensity"], "normal");
        assert_eq!(defaults["behavior"]["overlayHeight"], 44);
        let mut config = defaults.clone();
        merge(&mut config, &json!({"behavior":{"overlayPreset":"gaming"}}));
        assert_eq!(config["behavior"]["overlayPreset"], "gaming");
        merge(&mut config, &json!({"behavior":{"overlayPreset":"nope"}}));
        assert_eq!(
            config["behavior"]["overlayPreset"], "gaming",
            "unknown preset is dropped"
        );
        merge(
            &mut config,
            &json!({"behavior":{"overlayDensity":"compact"}}),
        );
        assert_eq!(config["behavior"]["overlayDensity"], "compact");
        merge(&mut config, &json!({"behavior":{"overlayHeight":28}}));
        merge(&mut config, &json!({"behavior":{"overlayHeight":56}}));
        assert_eq!(config["behavior"]["overlayHeight"], 56);
        merge(&mut config, &json!({"behavior":{"overlayHeight":57}}));
        assert_eq!(
            config["behavior"]["overlayHeight"], 56,
            "height above the range is dropped"
        );
        merge(&mut config, &json!({"behavior":{"overlayHeight":27}}));
        assert_eq!(
            config["behavior"]["overlayHeight"], 56,
            "height below the range is dropped"
        );
        merge(
            &mut config,
            &json!({"behavior":{"overlayPresets":{"daily":{"height":48}}}}),
        );
        assert_eq!(config["behavior"]["overlayPresets"]["daily"]["height"], 48);
        merge(
            &mut config,
            &json!({"behavior":{"overlayPresets":{"nope":{}}}}),
        );
        assert_eq!(
            config["behavior"]["overlayPresets"]["daily"]["height"], 48,
            "unknown preset key is dropped"
        );
    }
    #[test]
    fn legacy_partial_configs_keep_defaults_and_reject_invalid_values() {
        let mut config = defaults();
        merge(
            &mut config,
            &json!({"behavior":{"refreshRate":5000,"keepRunning":true,"itemsPerPage":0,"processView":"bad"},"appearance":{"columnVisibility":{"name":false,"pid":false,"unknown":true}}}),
        );
        assert_eq!(config["behavior"]["refreshRate"], 5000);
        assert_eq!(config["behavior"]["itemsPerPage"], 10);
        assert_eq!(config["behavior"]["processView"], "flat");
        assert_eq!(config["appearance"]["columnVisibility"]["name"], true);
        assert_eq!(config["appearance"]["columnVisibility"]["pid"], false);
        assert!(config["appearance"]["columnVisibility"]
            .get("unknown")
            .is_none());
    }
    #[test]
    fn dashboard_window_takes_only_the_two_pill_values() {
        let mut config = defaults();
        assert_eq!(config["behavior"]["dashboardWindowMs"], 60000);
        merge(
            &mut config,
            &json!({"behavior":{"dashboardWindowMs":120000}}),
        );
        assert_eq!(config["behavior"]["dashboardWindowMs"], 120000);
        merge(
            &mut config,
            &json!({"behavior":{"dashboardWindowMs":60000}}),
        );
        assert_eq!(config["behavior"]["dashboardWindowMs"], 60000);
        for bad in [
            json!({"behavior":{"dashboardWindowMs":30000}}),
            json!({"behavior":{"dashboardWindowMs":600000}}),
            json!({"behavior":{"dashboardWindowMs":"120000"}}),
            json!({"behavior":{"dashboardWindowMs":null}}),
        ] {
            let mut kept = config.clone();
            merge(&mut kept, &bad);
            assert_eq!(kept, config, "{bad}");
        }
    }
    #[test]
    fn saved_orders_keep_only_distinct_known_ids() {
        let mut config = defaults();
        assert_eq!(config["behavior"]["columnOrder"], json!([]));
        merge(
            &mut config,
            &json!({"behavior":{"columnOrder":["cpu_usage","pid"],"dashboardCards":["temp","cpu"],"processCards":["system"]}}),
        );
        assert_eq!(
            config["behavior"]["columnOrder"],
            json!(["cpu_usage", "pid"])
        );
        assert_eq!(config["behavior"]["dashboardCards"], json!(["temp", "cpu"]));
        assert_eq!(config["behavior"]["processCards"], json!(["system"]));
        for bad in [
            json!({"behavior":{"columnOrder":["name","pid"]}}),
            json!({"behavior":{"columnOrder":["pid","pid"]}}),
            json!({"behavior":{"columnOrder":["unknown"]}}),
            json!({"behavior":{"columnOrder":"pid"}}),
            json!({"behavior":{"dashboardCards":["storage"]}}),
            json!({"behavior":{"processCards":["disk", 3]}}),
        ] {
            let mut kept = config.clone();
            merge(&mut kept, &bad);
            assert_eq!(kept, config, "{bad}");
        }
    }
    #[test]
    fn saved_column_widths_keep_known_ids_with_bounded_numbers() {
        let mut config = defaults();
        assert_eq!(config["behavior"]["columnWidths"], json!({}));
        merge(
            &mut config,
            &json!({"behavior":{"columnWidths":{
                "name": 300.6, "pid": -20, "command": 99999, "user": "wide",
                "unknown": 200, "cpu_usage": null
            }}}),
        );
        assert_eq!(
            config["behavior"]["columnWidths"],
            json!({"name": 301, "pid": 48, "command": 1200})
        );
        let mut kept = config.clone();
        merge(&mut kept, &json!({"behavior":{"columnWidths":[120]}}));
        assert_eq!(kept, config);
        let mut old = defaults();
        merge(&mut old, &json!({"behavior":{"refreshRate":3000}}));
        assert_eq!(old["behavior"]["columnWidths"], json!({}));
    }
    #[test]
    fn gpu_column_shows_once_for_settings_from_before_0_8_3() {
        let saved = json!({"behavior":{"refreshRate":3000},"appearance":{"columnVisibility":{"gpu_usage":false,"disk_usage":true,"virtual_memory":false}}});
        let mut config = defaults();
        merge(&mut config, &saved);
        migrate_columns(&mut config, &saved);
        let columns = &config["appearance"]["columnVisibility"];
        assert_eq!(columns["gpu_usage"], true);
        assert_eq!(columns["disk_read"], true);
        assert_eq!(columns["disk_write"], true);
        assert_eq!(columns["gpu_memory"], false);
        assert_eq!(columns["gpu_shared_memory"], false);
        assert_eq!(columns["virtual_memory"], false);
        assert!(columns.get("disk_usage").is_none());
        assert_eq!(config["behavior"]["processColumns"], 2);
        let saved = json!({"behavior":{"processColumns":2},"appearance":{"columnVisibility":{"gpu_usage":false}}});
        let mut config = defaults();
        merge(&mut config, &saved);
        migrate_columns(&mut config, &saved);
        assert_eq!(config["appearance"]["columnVisibility"]["gpu_usage"], false);
        merge(&mut config, &json!({"behavior":{"language":"zh"}}));
        assert_eq!(config["appearance"]["columnVisibility"]["gpu_usage"], false);
    }
    #[test]
    fn status_bar_settings_default_off_and_reject_bad_values() {
        let mut config = defaults();
        let b = |c: &Value, k: &str| c["behavior"][k].clone();
        assert_eq!(b(&config, "overlayEnabled"), false);
        assert_eq!(b(&config, "overlayDock"), "top");
        assert_eq!(b(&config, "overlayLocked"), false);
        assert_eq!(b(&config, "overlayOpacity"), 60);
        merge(
            &mut config,
            &json!({"behavior":{"overlayEnabled":true,"overlayDock":"free","overlayOpacity":35,
                "overlayLocked":true,"overlayMetrics":["net","cpu"]}}),
        );
        assert_eq!(b(&config, "overlayLocked"), true);
        assert_eq!(b(&config, "overlayEnabled"), true);
        assert_eq!(b(&config, "overlayDock"), "free");
        assert_eq!(b(&config, "overlayOpacity"), 35);
        assert_eq!(b(&config, "overlayMetrics"), json!(["net", "cpu"]));
        for bad in [
            json!({"overlayDock":"left"}),
            json!({"overlayOpacity":101}),
            json!({"overlayOpacity":-1}),
            json!({"overlayCharts":1}),
            json!({"overlayEnabled":"yes"}),
            json!({"overlayMetrics":["cpu","cpu"]}),
            json!({"overlayMetrics":["fps"]}),
            json!({"overlayMetrics":"cpu"}),
            json!({"overlayChartMetrics":["vram"]}),
            json!({"overlayChartMetrics":["power"]}),
            json!({"overlayChartMetrics":["cpu","cpu"]}),
            json!({"overlayChartMetrics":true}),
            json!({"overlayTheme":1}),
            json!({"overlayTheme":"../x"}),
        ] {
            let before = config.clone();
            merge(&mut config, &json!({ "behavior": bad }));
            assert_eq!(config, before, "{bad} must be ignored");
        }
        merge(
            &mut config,
            &json!({"behavior":{"overlayChartMetrics":["net","cpu"]}}),
        );
        assert_eq!(b(&config, "overlayChartMetrics"), json!(["net", "cpu"]));
        merge(&mut config, &json!({"behavior":{"overlayChartMetrics":[]}}));
        assert_eq!(
            b(&config, "overlayTheme"),
            "",
            "follows the main window by default"
        );
        merge(&mut config, &json!({"behavior":{"overlayTheme":"dracula"}}));
        assert_eq!(b(&config, "overlayTheme"), "dracula");
        merge(&mut config, &json!({"behavior":{"overlayTheme":""}}));
        assert_eq!(b(&config, "overlayTheme"), "");
        assert_eq!(b(&config, "overlayChartMetrics"), json!([]));
        merge(&mut config, &json!({"behavior":{"overlayOpacity":3}}));
        assert_eq!(
            b(&config, "overlayOpacity"),
            10,
            "0.7.0 values under 10 % move up to 10 %"
        );
        merge(&mut config, &json!({"behavior":{"overlayOpacity":35}}));
        assert_eq!(b(&config, "overlayCharts"), false);
        merge(&mut config, &json!({"behavior":{"overlayCharts":true}}));
        assert_eq!(b(&config, "overlayCharts"), true);
        assert_eq!(b(&config, "overlayHotkey"), "");
        merge(
            &mut config,
            &json!({"behavior":{"overlayHotkey":"Ctrl+Alt+H"}}),
        );
        assert_eq!(b(&config, "overlayHotkey"), "Ctrl+Alt+H");
        merge(&mut config, &json!({"behavior":{"overlayHotkey":"H"}}));
        assert_eq!(
            b(&config, "overlayHotkey"),
            "Ctrl+Alt+H",
            "no modifier: refused"
        );
        // The game block's fields are ordinary metrics once known.
        merge(
            &mut config,
            &json!({"behavior":{"overlayMetrics":["gameFps","gameLow1","gameFrameTime","gameInputLatency","net"]}}),
        );
        assert_eq!(
            b(&config, "overlayMetrics"),
            json!([
                "gameFps",
                "gameLow1",
                "gameFrameTime",
                "gameInputLatency",
                "net"
            ])
        );
        merge(&mut config, &json!({"behavior":{"overlayMetrics":[]}}));
        assert_eq!(b(&config, "overlayMetrics"), json!([]));
    }
    #[test]
    fn an_old_status_bar_config_keeps_its_fields_and_gets_a_block_order() {
        let saved = json!({"behavior":{"overlayMetrics":["net","gpuTemp","cpu"]}});
        let mut config = defaults();
        merge(&mut config, &saved);
        migrate_overlay_order(&mut config, &saved);
        assert_eq!(
            config["behavior"]["overlayMetrics"],
            json!(["net", "gpuTemp", "cpu"])
        );
        assert_eq!(
            config["behavior"]["overlayOrder"],
            json!(["net", "gpu", "cpu", "ram", "vram", "disk", "game"])
        );

        let saved = json!({"behavior":{"overlayOrder":["net","cpu","gpu","ram","vram","disk"]}});
        let mut config = defaults();
        merge(&mut config, &saved);
        migrate_overlay_order(&mut config, &saved);
        // game slots in after net, its nearest default predecessor.
        assert_eq!(
            config["behavior"]["overlayOrder"],
            json!(["net", "game", "cpu", "gpu", "ram", "vram", "disk"])
        );

        let saved = json!({"behavior":{"overlayOrder":["gpu","net"]}});
        let mut config = defaults();
        merge(&mut config, &saved);
        migrate_overlay_order(&mut config, &saved);
        assert_eq!(
            config["behavior"]["overlayOrder"],
            json!(["cpu", "gpu", "ram", "vram", "disk", "net", "game"])
        );

        let saved =
            json!({"behavior":{"overlayOrder":["cpu","cpu"],"overlayMetrics":["cpu","ram"]}});
        let mut config = defaults();
        merge(&mut config, &saved);
        migrate_overlay_order(&mut config, &saved);
        assert_eq!(
            config["behavior"]["overlayOrder"],
            json!(["cpu", "ram", "gpu", "vram", "disk", "net", "game"])
        );
        let before = config["behavior"]["overlayOrder"].clone();
        merge(&mut config, &json!({"behavior":{"language":"zh"}}));
        assert_eq!(config["behavior"]["overlayOrder"], before);

        let saved = json!({"behavior":{"overlayMetrics":["cpu","cpuTemp","gpu"]}});
        let mut config = defaults();
        merge(&mut config, &saved);
        migrate_overlay_blocks(&mut config, &saved);
        assert_eq!(config["behavior"]["overlayBlocks"], json!(["cpu", "gpu"]));
        assert_eq!(
            config["behavior"]["overlayMetrics"],
            json!(["cpu", "cpuTemp", "gpu"])
        );
        let fields = config["behavior"]["overlayMetrics"].clone();
        merge(&mut config, &json!({"behavior":{"overlayBlocks":["gpu"]}}));
        assert_eq!(config["behavior"]["overlayMetrics"], fields);
        merge(
            &mut config,
            &json!({"behavior":{"overlayBlocks":["cpu","gpu"]}}),
        );
        assert_eq!(config["behavior"]["overlayMetrics"], fields);

        let saved = json!({"behavior":{"overlayMetrics":["cpu","gpu"]}});
        let mut config = defaults();
        merge(&mut config, &saved);
        migrate_overlay_field_order(&mut config, &saved);
        assert_eq!(
            config["behavior"]["overlayFieldOrder"],
            json!({
                "cpu": ["cpu", "cpuPower", "cpuTemp", "cpuVoltage", "cpuClock"],
                "gpu": ["gpu", "power", "gpuTemp"],
                "game": ["gameFps", "gameLow1", "gameFrameTime", "gameInputLatency"]
            })
        );
        let saved = json!({"behavior":{"overlayFieldOrder":{
            "cpu":["cpuVoltage","cpu","cpuPower"],
            "gpu":["gpuTemp","gpu","power"]
        }}});
        let mut config = defaults();
        merge(&mut config, &saved);
        migrate_overlay_field_order(&mut config, &saved);
        assert_eq!(
            config["behavior"]["overlayFieldOrder"]["cpu"],
            json!(["cpuVoltage", "cpu", "cpuPower", "cpuTemp", "cpuClock"])
        );
        assert_eq!(
            config["behavior"]["overlayFieldOrder"]["gpu"],
            json!(["gpuTemp", "gpu", "power"])
        );
        assert_eq!(
            config["behavior"]["overlayFieldOrder"]["game"],
            json!(["gameFps", "gameLow1", "gameFrameTime", "gameInputLatency"])
        );
        let saved = json!({"behavior":{"overlayFieldOrder":{
            "cpu":["cpu","cpu","cpuTemp"], "gpu":["gpu","power"]
        }}});
        let mut config = defaults();
        merge(&mut config, &saved);
        migrate_overlay_field_order(&mut config, &saved);
        assert_eq!(
            config["behavior"]["overlayFieldOrder"]["cpu"],
            json!(["cpu", "cpuPower", "cpuTemp", "cpuVoltage", "cpuClock"])
        );

        let before = config["behavior"]["overlayOrder"].clone();
        merge(
            &mut config,
            &json!({"behavior":{"overlayMetrics":["net","gpu"]}}),
        );
        assert_eq!(config["behavior"]["overlayOrder"], before);
        merge(
            &mut config,
            &json!({"behavior":{"overlayMetrics":["net","gpu","cpu"]}}),
        );
        assert_eq!(config["behavior"]["overlayOrder"], before);
    }
    #[test]
    fn the_mini_hotkey_is_off_by_default_and_only_saved_canonical() {
        let mut config = defaults();
        assert_eq!(config["behavior"]["miniHotkey"], "");
        merge(
            &mut config,
            &json!({"behavior":{"miniHotkey":"Ctrl+Alt+F"}}),
        );
        assert_eq!(config["behavior"]["miniHotkey"], "Ctrl+Alt+F");
        for bad in [json!("ctrl+alt+f"), json!("F"), json!(5)] {
            merge(&mut config, &json!({"behavior":{"miniHotkey":bad}}));
            assert_eq!(config["behavior"]["miniHotkey"], "Ctrl+Alt+F");
        }
        merge(&mut config, &json!({"behavior":{"miniHotkey":""}}));
        assert_eq!(config["behavior"]["miniHotkey"], "");
        let saved = startup_from(Some(&json!({"behavior":{"miniHotkey":"Ctrl+Shift+F"}})));
        assert_eq!(saved.mini_hotkey, "Ctrl+Shift+F");
    }
    #[test]
    fn start_in_tray_defaults_on_for_new_and_existing_installs() {
        let first = startup_from(None);
        assert_eq!(
            first,
            Startup {
                first_launch: true,
                tray: true,
                start_in_tray: true,
                mini_pinned: false,
                language: Some("auto".into()),
                mini_hotkey: String::new(),
                overlay_hotkey: String::new(),
                main_hotkey: String::new(),
                launch_at_login: false,
            }
        );
        let on = startup_from(Some(&json!({"behavior":{"launchAtLogin":true}})));
        assert!(on.launch_at_login);
        let bad = startup_from(Some(&json!({"behavior":{"launchAtLogin":"yes"}})));
        assert!(!bad.launch_at_login);
        let old = startup_from(Some(&json!({"behavior":{"refreshRate":5000}})));
        assert!(!old.first_launch && old.start_in_tray && old.tray);
        let off = startup_from(Some(
            &json!({"behavior":{"startInTray":false,"menuBarEnabled":false}}),
        ));
        assert!(!off.start_in_tray && !off.tray);
        let zh = startup_from(Some(&json!({"behavior":{"language":"zh"}})));
        assert_eq!(zh.language.as_deref(), Some("zh"));
        let bad = startup_from(Some(&json!({"behavior":{"language":"klingon"}})));
        assert_eq!(bad.language.as_deref(), Some("auto"));
        assert!(startup_from(Some(&Value::Null)).start_in_tray);
    }
    #[test]
    fn mini_opacity_is_opaque_by_default_and_kept_in_range() {
        let mut config = defaults();
        assert_eq!(config["behavior"]["miniOpacity"], 100);
        merge(&mut config, &json!({"behavior":{"miniOpacity":70}}));
        assert_eq!(config["behavior"]["miniOpacity"], 70);
        merge(&mut config, &json!({"behavior":{"miniOpacity":0}}));
        assert_eq!(config["behavior"]["miniOpacity"], 0);
        merge(&mut config, &json!({"behavior":{"miniOpacity":70}}));
        for bad in [json!(101), json!(70.5), json!("70"), json!(-1)] {
            merge(&mut config, &json!({"behavior":{"miniOpacity":bad}}));
            assert_eq!(config["behavior"]["miniOpacity"], 70);
        }
    }
    #[test]
    fn mini_pin_survives_a_restart() {
        let mut config = defaults();
        assert_eq!(config["behavior"]["miniPinned"], json!(false));
        merge(&mut config, &json!({"behavior":{"miniPinned":true}}));
        assert!(startup_from(Some(&config)).mini_pinned);
        merge(&mut config, &json!({"behavior":{"miniPinned":"yes"}}));
        assert!(startup_from(Some(&config)).mini_pinned, "non-bool rejected");
        merge(&mut config, &json!({"behavior":{"miniPinned":false}}));
        assert!(!startup_from(Some(&config)).mini_pinned);
        assert!(!startup_from(Some(&json!({"behavior":{}}))).mini_pinned);
    }
    #[test]
    fn independent_patches_do_not_overwrite_other_windows() {
        let mut config = defaults();
        merge(&mut config, &json!({"behavior":{"refreshRate":5000}}));
        merge(&mut config, &json!({"behavior":{"processView":"tree"}}));
        merge(
            &mut config,
            &json!({"appearance":{"columnVisibility":{"pid":false}}}),
        );
        assert_eq!(config["behavior"]["refreshRate"], 5000);
        assert_eq!(config["behavior"]["processView"], "tree");
    }
    #[test]
    fn saved_settings_win_over_legacy_and_failed_save_keeps_original() {
        let dir = std::env::temp_dir().join(format!("neohtop-preferences-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        assert!(load(&path, None).unwrap().is_none());
        let config = load(&path, Some(&json!({"behavior":{"refreshRate":5000}})))
            .unwrap()
            .unwrap();
        assert_eq!(load(&path, Some(&defaults())).unwrap().unwrap(), config);
        assert!(persist(&dir, &defaults()).is_err());
        assert_eq!(load(&path, None).unwrap().unwrap(), config);
        fs::remove_dir_all(dir).unwrap();
    }
}
