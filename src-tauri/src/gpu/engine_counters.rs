//! winperf: per-adapter GPU utilization from the Windows PDH counter
//! `\GPU Engine(*)\Utilization Percentage`. Pure parsing/aggregation lives here so
//! it is unit-tested on every platform; the PDH query itself is in `windows.rs`.
//!
//! Instance names look like
//! `pid_1234_luid_0x00000000_0x0000D1A6_phys_0_eng_0_engtype_3D`.
//! Like Task Manager, an adapter's utilization is its busiest engine, where each
//! engine's value is the sum over all processes using it.
//!
//! Per process, also like Task Manager: GPU % is the busiest single engine the
//! process used (any type: 3D, Copy, Video, Compute) on any adapter, and
//! dedicated GPU memory comes from `\GPU Process Memory(*)\Dedicated Usage`,
//! whose instances look like `pid_1234_luid_0x00000000_0x0000D1A6_phys_0`.
use std::collections::BTreeMap;

#[derive(Debug, PartialEq, Eq)]
pub struct EngineInstance<'a> {
    pub pid: u32,
    /// Same format as the DXGI inventory id: `luid:{high:x}:{low:x}`.
    pub adapter: String,
    pub phys: u32,
    pub engine: u32,
    pub engine_type: &'a str,
}

/// PDH marks a usable value VALID_DATA (0, unchanged since the last read) or
/// NEW_DATA (1, changed); every other status means do not use it.
pub fn usable_status(status: u32) -> bool {
    const PDH_CSTATUS_VALID_DATA: u32 = 0;
    const PDH_CSTATUS_NEW_DATA: u32 = 1;
    matches!(status, PDH_CSTATUS_VALID_DATA | PDH_CSTATUS_NEW_DATA)
}

fn hex(value: &str) -> Option<u32> {
    let digits = value
        .strip_prefix("0x")
        .or_else(|| value.strip_prefix("0X"))?;
    u32::from_str_radix(digits, 16).ok()
}

pub fn parse_instance(name: &str) -> Option<EngineInstance<'_>> {
    let rest = name.strip_prefix("pid_")?;
    let (pid, rest) = rest.split_once("_luid_")?;
    let (high, rest) = rest.split_once('_')?;
    let (low, rest) = rest.split_once("_phys_")?;
    let (phys, rest) = rest.split_once("_eng_")?;
    let (engine, engine_type) = rest.split_once("_engtype_")?;
    Some(EngineInstance {
        pid: pid.parse().ok()?,
        adapter: format!("luid:{:x}:{:x}", hex(high)?, hex(low)?),
        phys: phys.parse().ok()?,
        engine: engine.parse().ok()?,
        engine_type,
    })
}

fn memory_instance_pid(name: &str) -> Option<u32> {
    let (pid, rest) = name.strip_prefix("pid_")?.split_once("_luid_")?;
    let (high, rest) = rest.split_once('_')?;
    let (low, phys) = rest.split_once("_phys_")?;
    hex(high)?;
    hex(low)?;
    phys.parse::<u32>().ok()?;
    pid.parse().ok()
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct ProcessMemory(BTreeMap<u32, Option<u64>>);

impl ProcessMemory {
    pub fn from_samples<'a>(samples: impl IntoIterator<Item = (&'a str, Option<f64>)>) -> Self {
        let mut totals = BTreeMap::new();
        for (name, bytes) in samples {
            let Some(pid) = memory_instance_pid(name) else {
                continue;
            };
            let total = totals.entry(pid).or_insert(Some(0u64));
            *total = total.and_then(|known| {
                let bytes = bytes.filter(|v| v.is_finite() && *v >= 0.0)?;
                known.checked_add(bytes as u64)
            });
        }
        Self(totals)
    }

    fn of(&self, pid: u32) -> Option<u64> {
        self.0.get(&pid).copied().unwrap_or_else(|| {
            // Only a readable process-memory snapshot establishes zero for an absent PID.
            self.0.values().any(Option::is_some).then_some(0)
        })
    }
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct ProcessGpu {
    busy: BTreeMap<u32, f64>,
    pub dedicated: ProcessMemory,
    pub shared: ProcessMemory,
}

impl ProcessGpu {
    pub fn busy(&self, pid: u32) -> Option<f32> {
        (!self.busy.is_empty()).then(|| self.busy.get(&pid).copied().unwrap_or(0.0) as f32)
    }

    pub fn memory(&self, pid: u32) -> (Option<u64>, Option<u64>) {
        (self.dedicated.of(pid), self.shared.of(pid))
    }
}

#[cfg(test)]
pub fn adapter_utilization<'a>(
    samples: impl IntoIterator<Item = (&'a str, f64)>,
) -> BTreeMap<String, f64> {
    let mut engines: BTreeMap<(String, u32, u32), f64> = BTreeMap::new();
    for (name, value) in samples {
        let Some(instance) = parse_instance(name) else {
            continue;
        };
        if !value.is_finite() || value < 0.0 {
            continue;
        }
        *engines
            .entry((instance.adapter, instance.phys, instance.engine))
            .or_default() += value;
    }
    let mut adapters: BTreeMap<String, f64> = BTreeMap::new();
    for ((adapter, _, _), busy) in engines {
        let entry = adapters.entry(adapter).or_default();
        *entry = entry.max(busy.min(100.0));
    }
    adapters
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct EngineSnapshot {
    pub adapters: BTreeMap<String, f64>,
    pub engines: BTreeMap<String, Vec<(String, f64)>>,
    pub processes: ProcessGpu,
}

pub fn engine_snapshot<'a>(samples: impl IntoIterator<Item = (&'a str, f64)>) -> EngineSnapshot {
    let mut engines: BTreeMap<(String, u32, u32), (String, f64)> = BTreeMap::new();
    let mut processes: BTreeMap<u32, f64> = BTreeMap::new();
    for (name, value) in samples {
        let Some(i) = parse_instance(name) else {
            continue;
        };
        if !value.is_finite() || value < 0.0 {
            continue;
        }
        let busy = processes.entry(i.pid).or_default();
        *busy = busy.max(value.min(100.0));
        let slot = engines
            .entry((i.adapter, i.phys, i.engine))
            .or_insert_with(|| (i.engine_type.to_owned(), 0.0));
        slot.1 += value;
    }
    let mut snapshot = EngineSnapshot {
        processes: ProcessGpu {
            busy: processes,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut by_type: BTreeMap<String, BTreeMap<String, f64>> = BTreeMap::new();
    for ((adapter, _, _), (kind, busy)) in engines {
        let busy = busy.min(100.0);
        let top = snapshot.adapters.entry(adapter.clone()).or_default();
        *top = top.max(busy);
        let entry = by_type.entry(adapter).or_default().entry(kind).or_default();
        *entry = entry.max(busy);
    }
    snapshot.engines = by_type
        .into_iter()
        .map(|(adapter, kinds)| (adapter, kinds.into_iter().collect()))
        .collect();
    snapshot
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_instance_names() {
        let i =
            parse_instance("pid_1234_luid_0x00000000_0x0000D1A6_phys_0_eng_3_engtype_3D").unwrap();
        assert_eq!(i.pid, 1234);
        assert_eq!(i.adapter, "luid:0:d1a6");
        assert_eq!((i.phys, i.engine, i.engine_type), (0, 3, "3D"));
        let i = parse_instance("pid_8_luid_0xFFFFFFFF_0x00012345_phys_1_eng_12_engtype_Compute_0")
            .unwrap();
        assert_eq!(i.adapter, "luid:ffffffff:12345");
        assert_eq!(i.engine_type, "Compute_0");
        for bad in [
            "",
            "_Total",
            "pid_x_luid_0x0_0x1_phys_0_eng_0_engtype_3D",
            "pid_1_luid_00_0x1_phys_0_eng_0_engtype_3D",
            "pid_1_luid_0x0_0x1_phys_0_eng_0",
        ] {
            assert!(parse_instance(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn busiest_engine_wins_and_processes_add_up() {
        let samples = [
            ("pid_1_luid_0x0_0xA_phys_0_eng_0_engtype_3D", 20.0),
            ("pid_2_luid_0x0_0xA_phys_0_eng_0_engtype_3D", 15.0),
            ("pid_2_luid_0x0_0xA_phys_0_eng_1_engtype_Copy", 30.0),
            ("pid_3_luid_0x0_0xB_phys_0_eng_0_engtype_VideoDecode", 7.5),
            ("garbage", 99.0),
            (
                "pid_4_luid_0x0_0xB_phys_0_eng_0_engtype_VideoDecode",
                f64::NAN,
            ),
        ];
        let u = adapter_utilization(samples);
        assert_eq!(u.len(), 2);
        assert_eq!(u["luid:0:a"], 35.0);
        assert_eq!(u["luid:0:b"], 7.5);
    }

    #[test]
    fn engine_sum_is_capped_and_idle_adapters_report_zero() {
        let u = adapter_utilization([
            ("pid_1_luid_0x0_0xA_phys_0_eng_0_engtype_3D", 80.0),
            ("pid_2_luid_0x0_0xA_phys_0_eng_0_engtype_3D", 70.0),
            ("pid_2_luid_0x0_0xC_phys_0_eng_0_engtype_3D", 0.0),
        ]);
        assert_eq!(u["luid:0:a"], 100.0);
        assert_eq!(u["luid:0:c"], 0.0);
        assert!(adapter_utilization([]).is_empty());
    }

    #[test]
    fn snapshot_breaks_down_engine_types_and_processes() {
        let snap = engine_snapshot([
            ("pid_10_luid_0x0_0xA_phys_0_eng_0_engtype_3D", 20.0),
            ("pid_11_luid_0x0_0xA_phys_0_eng_0_engtype_3D", 15.0),
            ("pid_11_luid_0x0_0xA_phys_0_eng_1_engtype_3D", 50.0),
            ("pid_11_luid_0x0_0xA_phys_0_eng_5_engtype_VideoDecode", 4.0),
            ("pid_12_luid_0x0_0xB_phys_0_eng_0_engtype_Copy", 2.0),
            ("not an instance", 80.0),
        ]);
        assert_eq!(snap.adapters["luid:0:a"], 50.0);
        assert_eq!(snap.adapters["luid:0:b"], 2.0);
        assert_eq!(
            snap.engines["luid:0:a"],
            vec![("3D".to_string(), 50.0), ("VideoDecode".to_string(), 4.0)]
        );
        assert_eq!(snap.processes.busy[&10], 20.0);
        assert_eq!(snap.processes.busy[&11], 50.0);
        assert_eq!(snap.processes.busy[&12], 2.0);
        let samples = [
            ("pid_1_luid_0x0_0xA_phys_0_eng_0_engtype_3D", 80.0),
            ("pid_2_luid_0x0_0xA_phys_0_eng_0_engtype_3D", 70.0),
        ];
        assert_eq!(
            engine_snapshot(samples).adapters,
            adapter_utilization(samples)
        );
    }

    #[test]
    fn each_process_gets_its_own_busiest_engine_and_idle_reads_zero() {
        let mut snap = engine_snapshot([
            ("pid_10_luid_0x0_0xA_phys_0_eng_0_engtype_3D", 40.0),
            ("pid_10_luid_0x0_0xB_phys_0_eng_2_engtype_Compute_0", 65.0),
            ("pid_11_luid_0x0_0xA_phys_0_eng_0_engtype_3D", 3.0),
            ("pid_12_luid_0x0_0xA_phys_0_eng_4_engtype_VideoDecode", 0.0),
        ]);
        snap.processes.dedicated = ProcessMemory::from_samples([
            ("pid_10_luid_0x0_0xA_phys_0", Some(1_073_741_824.0)),
            ("pid_10_luid_0x0_0xB_phys_0", Some(268_435_456.0)),
            ("pid_12_luid_0x0_0xA_phys_0", Some(0.0)),
        ]);
        let gpu = snap.processes;
        assert_eq!(gpu.busy(10), Some(65.0));
        assert_eq!(gpu.busy(99), Some(0.0));
        assert_eq!(gpu.memory(10), (Some(1_342_177_280), None));
        assert_eq!(gpu.memory(12), (Some(0), None));
        assert_eq!(gpu.memory(99), (Some(0), None));
    }

    #[test]
    fn shared_memory_survives_missing_engines_and_dedicated_memory() {
        let gpu = ProcessGpu {
            shared: ProcessMemory::from_samples([
                ("pid_10_luid_0x0_0xA_phys_0", Some(4096.0)),
                ("pid_10_luid_0x0_0xB_phys_0", None),
                ("pid_11_luid_0x0_0xA_phys_0", Some(8192.0)),
            ]),
            ..Default::default()
        };
        assert_eq!(gpu.busy(11), None);
        assert_eq!(gpu.memory(11), (None, Some(8192)));
        assert_eq!(gpu.memory(10), (None, None));
        assert_eq!(ProcessGpu::default().memory(10), (None, None));
    }

    #[test]
    fn valid_and_new_data_are_used_and_other_statuses_are_not() {
        assert!(usable_status(0));
        assert!(usable_status(1));
        // INVALID_DATA, NO_INSTANCE, ITEM_NOT_VALIDATED from pdhmsg.h.
        for status in [0xC000_0BBA, 0x8000_07D1, 0x8000_07D3] {
            assert!(!usable_status(status), "{status:#x}");
        }
    }

    #[test]
    fn memory_instances_parse_strictly() {
        let memory = ProcessMemory::from_samples([
            ("pid_7_luid_0x00000000_0x0000D1A6_phys_0", Some(2048.0)),
            (
                "pid_7_luid_0x00000000_0x0000D1A6_phys_0_eng_0_engtype_3D",
                Some(5.0),
            ),
            ("pid_x_luid_0x0_0x1_phys_0", Some(1.0)),
            ("pid_8_luid_0x0_0x1_phys_0", Some(f64::NAN)),
            ("pid_9_luid_0x0_0x1_phys_0", Some(-1.0)),
            ("_Total", Some(1.0)),
        ]);
        assert_eq!(
            memory.0,
            BTreeMap::from([(7, Some(2048)), (8, None), (9, None)])
        );
    }
}
