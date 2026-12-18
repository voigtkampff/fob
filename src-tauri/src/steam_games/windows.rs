use super::Presence;
use std::collections::HashSet;
use std::fs::{File, Metadata};
use std::io::Read;
use std::path::PathBuf;
use std::time::SystemTime;
use windows::core::{w, PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
    RRF_RT_REG_DWORD,
};
use windows::Win32::System::Threading::{
    GetExitCodeProcess, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT,
    PROCESS_QUERY_LIMITED_INFORMATION,
};

const MAX_CACHE: u64 = 256 * 1024 * 1024;

struct Apps(HKEY);

impl Drop for Apps {
    fn drop(&mut self) {
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}

fn dword(key: HKEY, subkey: PCWSTR, name: PCWSTR) -> Result<Option<u32>, ()> {
    let mut value = 0u32;
    let mut size = 4u32;
    let result = unsafe {
        RegGetValueW(
            key,
            subkey,
            name,
            RRF_RT_REG_DWORD,
            None,
            Some((&mut value as *mut u32).cast()),
            Some(&mut size),
        )
    };
    match result {
        ERROR_SUCCESS if size == 4 => Ok(Some(value)),
        ERROR_FILE_NOT_FOUND => Ok(None),
        _ => Err(()),
    }
}

fn active_pid() -> Option<u32> {
    dword(
        HKEY_CURRENT_USER,
        w!(r"Software\Valve\Steam\ActiveProcess"),
        w!("pid"),
    )
    .ok()
    .flatten()
    .filter(|pid| *pid != 0)
}

fn running_apps() -> Result<HashSet<u32>, ()> {
    let mut apps = Apps(HKEY::default());
    unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!(r"Software\Valve\Steam\Apps"),
            None,
            KEY_READ,
            &mut apps.0,
        )
        .ok()
        .map_err(|_| ())?;
    }
    let mut ids = HashSet::new();
    for index in 0.. {
        let mut name = [0u16; 256];
        let mut length = name.len() as u32;
        let result = unsafe {
            RegEnumKeyExW(
                apps.0,
                index,
                Some(PWSTR(name.as_mut_ptr())),
                &mut length,
                None,
                None,
                None,
                None,
            )
        };
        match result {
            ERROR_NO_MORE_ITEMS => return Ok(ids),
            ERROR_SUCCESS if length < name.len() as u32 => {}
            _ => return Err(()),
        }
        name[length as usize] = 0;
        let id = name[..length as usize]
            .iter()
            .try_fold(0u32, |id, &unit| {
                let digit = u32::from(unit.checked_sub(b'0' as u16)?);
                (digit < 10).then_some(())?;
                id.checked_mul(10)?.checked_add(digit)
            })
            .filter(|id| *id != 0);
        if let Some(id) = id {
            match dword(apps.0, PCWSTR(name.as_ptr()), w!("Running"))? {
                Some(1) => {
                    ids.insert(id);
                }
                Some(0) | None => {}
                _ => return Err(()),
            }
        }
    }
    unreachable!()
}

fn client_path(pid: u32) -> Option<PathBuf> {
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut path = [0u16; 32768];
    let mut len = path.len() as u32;
    let mut code = 0;
    let result = unsafe {
        let alive = GetExitCodeProcess(process, &mut code).is_ok() && code == 259;
        let result = alive
            && QueryFullProcessImageNameW(
                process,
                PROCESS_NAME_FORMAT(0),
                PWSTR(path.as_mut_ptr()),
                &mut len,
            )
            .is_ok();
        let _ = CloseHandle(process);
        result
    };
    if !result {
        return None;
    }
    use std::os::windows::ffi::OsStringExt;
    let path = PathBuf::from(std::ffi::OsString::from_wide(&path[..len as usize]));
    path.file_name()?
        .to_str()?
        .eq_ignore_ascii_case("steam.exe")
        .then_some(())?;
    Some(path.parent()?.join("appcache").join("appinfo.vdf"))
}

#[derive(PartialEq, Eq)]
struct Stamp {
    path: PathBuf,
    modified: SystemTime,
    created: SystemTime,
    size: u64,
}

impl Stamp {
    fn new(path: PathBuf, metadata: Metadata) -> Option<Self> {
        Some(Self {
            path,
            modified: metadata.modified().ok()?,
            created: metadata.created().ok()?,
            size: metadata.len(),
        })
    }
}

#[derive(Default)]
pub struct Detector {
    catalog: Option<(Stamp, Option<Catalog>)>,
}

impl Detector {
    pub fn sample(&mut self) -> Presence {
        self.read().unwrap_or(Presence::Unavailable)
    }

    fn read(&mut self) -> Option<Presence> {
        let pid = active_pid()?;
        let path = client_path(pid)?;
        let running = running_apps().ok()?;
        if active_pid()? != pid {
            return None;
        }
        let stamp = Stamp::new(path.clone(), path.metadata().ok()?)?;
        if !self.catalog.as_ref().is_some_and(|(old, _)| old == &stamp) {
            let catalog = Self::load(&stamp)?;
            self.catalog = Some((stamp, catalog));
        }
        let catalog = self.catalog.as_ref()?.1.as_ref()?;
        Some(catalog.presence(&running))
    }

    fn load(stamp: &Stamp) -> Option<Option<Catalog>> {
        if stamp.size > MAX_CACHE {
            return Some(None);
        }
        let file = File::open(&stamp.path).ok()?;
        let mut bytes = Vec::with_capacity(stamp.size as usize);
        file.take(MAX_CACHE + 1).read_to_end(&mut bytes).ok()?;
        if bytes.len() as u64 != stamp.size
            || Stamp::new(stamp.path.clone(), stamp.path.metadata().ok()?)? != *stamp
        {
            return None;
        }
        Some(Catalog::parse(&bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::hint::black_box;
    use std::time::Instant;

    fn fixture() -> Vec<u8> {
        let mut bytes = vec![0u8; 16];
        bytes[..8].copy_from_slice(&[0x29, 0x44, 0x56, 0x07, 1, 0, 0, 0]);
        for (id, kind) in [
            (1u32, "Game"),
            (2, "Application"),
            (3, "demo"),
            (4, "Tool"),
            (5, "Video"),
            (6, "Other"),
            (7, ""),
        ] {
            let mut body = vec![0, 0, 0, 0, 0, 0, 1, 0, 0, 0];
            if !kind.is_empty() {
                body.extend([1, 2, 0, 0, 0]);
                body.extend(kind.bytes());
                body.push(0);
            }
            body.extend([8, 8, 8]);
            bytes.extend(id.to_le_bytes());
            bytes.extend((60 + body.len() as u32).to_le_bytes());
            bytes.extend([0; 60]);
            bytes.extend(body);
        }
        bytes.extend([0; 4]);
        let offset = bytes.len() as u64;
        bytes[8..16].copy_from_slice(&offset.to_le_bytes());
        bytes.extend(b"\x03\x00\x00\x00appinfo\0common\0type\0");
        bytes
    }

    #[test]
    fn only_game_and_demo_trigger_and_running_app_order_is_irrelevant() {
        let catalog = Catalog::parse(&fixture()).unwrap();
        let at = |ids: &[u32]| catalog.presence(&ids.iter().copied().collect());
        assert_eq!(at(&[]), Presence::Idle);
        assert_eq!(at(&[2, 4, 5, 6, 7]), Presence::Idle);
        assert_eq!(at(&[2, 1]), Presence::Game);
        assert_eq!(at(&[1, 2]), Presence::Game);
        assert_eq!(at(&[1, 2, 3]), Presence::Game);
        assert_eq!(at(&[2, 3]), Presence::Game);
        assert_eq!(at(&[2]), Presence::Idle);
        assert_eq!(at(&[8]), Presence::Unavailable);
        assert_eq!(at(&[8, 1]), Presence::Game);
    }

    #[test]
    fn rejects_truncation_bad_offsets_types_and_versions() {
        let fixture = fixture();
        for size in 0..fixture.len() {
            assert!(Catalog::parse(&fixture[..size]).is_none(), "size {size}");
        }
        for (index, value) in [(0, 0x28), (8, 0), (20, 1), (84, 0xff), (85, 0xff)] {
            let mut bytes = fixture.clone();
            bytes[index] = value;
            assert!(Catalog::parse(&bytes).is_none(), "offset {index}");
        }
    }

    #[test]
    #[ignore = "requires a running local Steam client and reads its data without modifying it"]
    fn measure_local_steam_reads() {
        use windows::Win32::Foundation::FILETIME;
        use windows::Win32::System::Threading::{GetCurrentThread, GetThreadTimes};

        let cpu_ms = || {
            let [mut creation, mut exit, mut kernel, mut user] = [FILETIME::default(); 4];
            unsafe {
                GetThreadTimes(
                    GetCurrentThread(),
                    &mut creation,
                    &mut exit,
                    &mut kernel,
                    &mut user,
                )
            }
            .unwrap();
            let ticks = |t: FILETIME| {
                ((u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)) as f64
            };
            (ticks(kernel) + ticks(user)) / 10000.0
        };
        let measure = |label, iterations, operation: &mut dyn FnMut()| {
            let now = Instant::now();
            let cpu_start = cpu_ms();
            for _ in 0..iterations {
                operation();
            }
            let cpu = cpu_ms() - cpu_start;
            let wall = now.elapsed().as_secs_f64() * 1000.0;
            println!("{label}: {iterations} samples, wall {wall:.3} ms, thread CPU {cpu:.3} ms");
        };
        let pid = active_pid().unwrap();
        let path = client_path(pid).unwrap();
        let stamp = Stamp::new(path.clone(), path.metadata().unwrap()).unwrap();
        let catalog = Detector::load(&stamp).unwrap().unwrap();
        let idle = running_apps().unwrap().is_empty();
        println!(
            "cache bytes {}, rows {}, Game/Demo {}; registry idle {idle}",
            stamp.size,
            catalog.known.len(),
            catalog.games.len()
        );
        measure("load + parse from OS file cache", 5, &mut || {
            assert_eq!(
                black_box(Detector::load(&stamp).unwrap().unwrap())
                    .known
                    .len(),
                catalog.known.len()
            );
        });
        let mut detector = Detector::default();
        let expected = catalog.presence(&running_apps().unwrap());
        assert_eq!(detector.sample(), expected);
        measure(
            "cached catalog + live Steam registry and process metadata",
            200,
            &mut || {
                assert_eq!(black_box(detector.sample()), expected);
            },
        );
        let simulated_game = [*catalog.games.iter().next().unwrap()]
            .into_iter()
            .collect();
        measure(
            "cached type lookup with synthetic running set",
            10000,
            &mut || {
                assert_eq!(catalog.presence(black_box(&simulated_game)), Presence::Game);
            },
        );
    }
}

#[derive(Debug)]
struct Catalog {
    known: HashSet<u32>,
    games: HashSet<u32>,
}

impl Catalog {
    fn presence(&self, running: &HashSet<u32>) -> Presence {
        if !self.games.is_disjoint(running) {
            Presence::Game
        } else if running.is_subset(&self.known) {
            Presence::Idle
        } else {
            Presence::Unavailable
        }
    }

    fn parse(mut bytes: &[u8]) -> Option<Self> {
        if u32le(&mut bytes)? != 0x0756_4429 || u32le(&mut bytes)? == 0 {
            return None;
        }
        let string_offset =
            usize::try_from(u64::from_le_bytes(take(&mut bytes, 8)?.try_into().ok()?)).ok()?;
        let (mut records, mut table) = bytes.split_at_checked(string_offset.checked_sub(16)?)?;
        let key_count = u32le(&mut table)? as usize;
        if key_count > table.len() {
            return None;
        }
        let mut keys = Vec::with_capacity(key_count);
        for _ in 0..key_count {
            keys.push(c_string(&mut table)?);
        }
        if !table.is_empty() {
            return None;
        }
        let mut catalog = Self {
            known: HashSet::new(),
            games: HashSet::new(),
        };
        loop {
            let id = u32le(&mut records)?;
            if id == 0 {
                return records.is_empty().then_some(catalog);
            }
            let len = u32le(&mut records)? as usize;
            let mut record = take(&mut records, len)?;
            take(&mut record, 60)?;
            let kind = app_type(&mut record, &keys)?;
            if !record.is_empty() || !catalog.known.insert(id) {
                return None;
            }
            if kind.is_some_and(|name| {
                name.eq_ignore_ascii_case(b"game") || name.eq_ignore_ascii_case(b"demo")
            }) {
                catalog.games.insert(id);
            }
        }
    }
}

fn take<'a>(bytes: &mut &'a [u8], len: usize) -> Option<&'a [u8]> {
    let (head, rest) = bytes.split_at_checked(len)?;
    *bytes = rest;
    Some(head)
}

fn u32le(bytes: &mut &[u8]) -> Option<u32> {
    Some(u32::from_le_bytes(take(bytes, 4)?.try_into().ok()?))
}

fn c_string<'a>(bytes: &mut &'a [u8]) -> Option<&'a [u8]> {
    let end = bytes.iter().position(|&byte| byte == 0)?;
    Some(&take(bytes, end + 1)?[..end])
}

fn app_type<'a>(bytes: &mut &'a [u8], keys: &[&[u8]]) -> Option<Option<&'a [u8]>> {
    let mut path = Vec::new();
    let mut kind = None;
    loop {
        let tag = take(bytes, 1)?[0];
        if tag == 8 {
            if path.pop().is_none() {
                return Some(kind);
            }
            continue;
        }
        let key = *keys.get(u32le(bytes)? as usize)?;
        match tag {
            0 => path.push(key),
            1 => {
                let value = c_string(bytes)?;
                if path.as_slice() == [b"appinfo".as_slice(), b"common"]
                    && key == b"type"
                    && kind.replace(value).is_some()
                {
                    return None;
                }
            }
            2 => {
                take(bytes, 4)?;
            }
            _ => return None,
        }
    }
}
