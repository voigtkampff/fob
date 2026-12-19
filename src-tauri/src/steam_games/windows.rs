use super::Presence;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File, Metadata};
use std::io::Read;
use std::path::{Path, PathBuf};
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
/// Magic of the sharded `appcache/appinfo/appinfo_*.vdf` format (v42) that
/// replaced the single `appcache/appinfo.vdf` (magic 0x07564429, v29) in
/// Steam build 1797451042.
const SHARD_MAGIC: u32 = 0x0756_442a;
/// Shard header: 9 × u32 (magic, universe, shard_index, shard_count,
/// entry_count, entries_size, key_count, string_table_size, kv_data_size)
/// plus the u64 checksum.
const SHARD_HEADER: usize = 44;
/// One entry-table row: appid, kv_offset, kv_len + 68 reserved bytes.
const SHARD_ENTRY: usize = 80;
/// Every KV record starts with the 20-byte SHA-1 prefix of its key.
const SHARD_PREFIX: usize = 20;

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

/// The `appcache` directory of the running Steam client, located through the
/// active-process registry key so a relocated install still resolves.
fn client_appcache(pid: u32) -> Option<PathBuf> {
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
    Some(path.parent()?.join("appcache"))
}

/// Where the app catalog lives: the sharded `appinfo/` directory when it
/// holds any `.vdf` shard, otherwise the legacy single `appinfo.vdf`.
#[derive(Debug)]
enum Source {
    Single(PathBuf),
    Shards(PathBuf),
}

/// Shard files are enumerated, never assumed: the shard count and the hash
/// that picks a shard are Steam's business, and a hard-coded
/// `crc32 % shard_count` would break on the next change.
fn source(appcache: &Path) -> Option<Source> {
    let dir = appcache.join("appinfo");
    if let Ok(listing) = fs::read_dir(&dir) {
        if listing.flatten().any(|entry| {
            entry
                .path()
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("vdf"))
        }) {
            return Some(Source::Shards(dir));
        }
    }
    let single = appcache.join("appinfo.vdf");
    single.is_file().then_some(Source::Single(single))
}

#[derive(PartialEq, Eq, Clone)]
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
    /// Legacy single-file cache (magic 0x07564429).
    single: Option<(Stamp, Option<Catalog>)>,
    /// Sharded cache (magic 0x0756442a), one entry per shard file; shards
    /// that disappeared from the directory are pruned on every sample.
    shards: HashMap<PathBuf, (Stamp, Option<Catalog>)>,
}

impl Detector {
    pub fn sample(&mut self) -> Presence {
        self.read().unwrap_or(Presence::Unavailable)
    }

    fn read(&mut self) -> Option<Presence> {
        let pid = active_pid()?;
        let appcache = client_appcache(pid)?;
        let running = running_apps().ok()?;
        if active_pid()? != pid {
            return None;
        }
        Some(self.catalog(&appcache)?.presence(&running))
    }

    /// Incrementally refreshed app catalog. Any anomaly — a shard changing
    /// while it is read, a corrupt shard, duplicate appids across shards, a
    /// size blow-up — makes the whole sample `None` (Unavailable) instead of
    /// flipping the bar back and forth.
    fn catalog(&mut self, appcache: &Path) -> Option<Catalog> {
        match source(appcache) {
            Some(Source::Single(path)) => {
                if !self.shards.is_empty() {
                    self.shards.clear();
                }
                self.read_single(&path)
            }
            Some(Source::Shards(dir)) => {
                if self.single.is_some() {
                    self.single = None;
                }
                self.read_shards(&dir)
            }
            None => None,
        }
    }

    fn read_single(&mut self, path: &Path) -> Option<Catalog> {
        let stamp = Stamp::new(path.to_path_buf(), path.metadata().ok()?)?;
        if self.single.as_ref().is_none_or(|(old, _)| old != &stamp) {
            let catalog = Self::load(&stamp)?;
            self.single = Some((stamp, catalog));
        }
        self.single.as_ref()?.1.clone()
    }

    fn read_shards(&mut self, dir: &Path) -> Option<Catalog> {
        let mut stamps = Vec::new();
        let mut total = 0u64;
        for entry in fs::read_dir(dir).ok()? {
            let entry = entry.ok()?;
            let path = entry.path();
            if !path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("vdf"))
            {
                continue;
            }
            let metadata = entry.metadata().ok()?;
            if !metadata.is_file() {
                continue;
            }
            let stamp = Stamp::new(path, metadata)?;
            total = total.checked_add(stamp.size)?;
            if total > MAX_CACHE {
                return None;
            }
            stamps.push(stamp);
        }
        if stamps.is_empty() {
            return None;
        }
        stamps.sort_by(|a, b| a.path.cmp(&b.path));
        let live: HashSet<PathBuf> = stamps.iter().map(|stamp| stamp.path.clone()).collect();
        self.shards.retain(|path, _| live.contains(path));
        for stamp in &stamps {
            if self
                .shards
                .get(&stamp.path)
                .is_some_and(|(old, _)| old == stamp)
            {
                continue;
            }
            let catalog = Self::load(stamp)?;
            self.shards
                .insert(stamp.path.clone(), (stamp.clone(), catalog));
        }
        let mut catalogs = Vec::with_capacity(stamps.len());
        for stamp in &stamps {
            let catalog = self.shards.get(&stamp.path)?.1.as_ref()?;
            catalogs.push(catalog.clone());
        }
        Catalog::merge(catalogs)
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

#[derive(Debug, Clone)]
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

    /// The same appid in two shards makes the merged catalog untrustworthy.
    fn merge(catalogs: impl IntoIterator<Item = Catalog>) -> Option<Self> {
        let mut known = HashSet::new();
        let mut games = HashSet::new();
        for catalog in catalogs {
            for id in catalog.known {
                if !known.insert(id) {
                    return None;
                }
            }
            games.extend(catalog.games);
        }
        Some(Self { known, games })
    }

    /// Both catalog formats: v29 single file, v42 shard.
    fn parse(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < 4 {
            return None;
        }
        match u32::from_le_bytes(bytes[..4].try_into().ok()?) {
            0x0756_4429 => Self::parse_single(bytes),
            SHARD_MAGIC => Self::parse_shard(bytes),
            _ => None,
        }
    }

    fn parse_single(mut bytes: &[u8]) -> Option<Self> {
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

    /// v42 shard: a 44-byte header, an 80-byte-per-entry table (appid,
    /// kv_offset, kv_len), the key string table, and the KV records — each
    /// prefixed with its 20-byte SHA-1, then the same VDF tags v29 uses.
    fn parse_shard(bytes: &[u8]) -> Option<Self> {
        let mut cur = bytes;
        if u32le(&mut cur)? != SHARD_MAGIC {
            return None;
        }
        if u32le(&mut cur)? == 0 {
            return None;
        }
        let shard_index = u32le(&mut cur)?;
        let shard_count = u32le(&mut cur)?;
        if shard_count == 0 || shard_index >= shard_count {
            return None;
        }
        let entry_count = u32le(&mut cur)? as usize;
        let entries_size = u32le(&mut cur)? as usize;
        if entries_size != entry_count.checked_mul(SHARD_ENTRY)? {
            return None;
        }
        let key_count = u32le(&mut cur)? as usize;
        let string_table_size = u32le(&mut cur)? as usize;
        let kv_data_size = u32le(&mut cur)? as usize;
        let _checksum = u64le(&mut cur)?;
        if SHARD_HEADER
            .checked_add(entries_size)?
            .checked_add(string_table_size)?
            .checked_add(kv_data_size)?
            != bytes.len()
        {
            return None;
        }
        if key_count > string_table_size {
            return None;
        }
        let (entries, rest) = bytes[SHARD_HEADER..].split_at_checked(entries_size)?;
        let (string_table, kv) = rest.split_at_checked(string_table_size)?;
        let mut table = string_table;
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
        let mut entries = entries;
        for _ in 0..entry_count {
            let appid = u32le(&mut entries)?;
            let kv_offset = u32le(&mut entries)? as usize;
            let kv_len = u32le(&mut entries)? as usize;
            take(&mut entries, SHARD_ENTRY - 12)?;
            let end = kv_offset.checked_add(kv_len)?;
            if end > kv.len() || kv_len <= SHARD_PREFIX {
                return None;
            }
            let mut record = &kv[kv_offset..end][SHARD_PREFIX..];
            let kind = app_type(&mut record, &keys)?;
            if !record.is_empty() || !catalog.known.insert(appid) {
                return None;
            }
            if kind.is_some_and(|name| {
                name.eq_ignore_ascii_case(b"game") || name.eq_ignore_ascii_case(b"demo")
            }) {
                catalog.games.insert(appid);
            }
        }
        Some(catalog)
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

fn u64le(bytes: &mut &[u8]) -> Option<u64> {
    Some(u64::from_le_bytes(take(bytes, 8)?.try_into().ok()?))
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::hint::black_box;
    use std::time::Instant;

    /// The VDF body every fixture record carries: `appinfo { common { type
    /// "<kind>" } }`, in the tag 0/1/2/8 encoding both formats use.
    fn kv_body(kind: &str) -> Vec<u8> {
        let mut body = vec![0, 0, 0, 0, 0, 0, 1, 0, 0, 0];
        if !kind.is_empty() {
            body.extend([1, 2, 0, 0, 0]);
            body.extend(kind.bytes());
            body.push(0);
        }
        body.extend([8, 8, 8]);
        body
    }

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
            let body = kv_body(kind);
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

    /// One v42 shard: header + entry table + key string table + KV records
    /// (each prefixed with a stand-in 20-byte SHA-1).
    fn shard_fixture(entries: &[(u32, &str)], index: u32) -> Vec<u8> {
        let keys: [&[u8]; 3] = [b"appinfo", b"common", b"type"];
        let mut string_table = Vec::new();
        for key in keys {
            string_table.extend_from_slice(key);
            string_table.push(0);
        }
        let mut table = Vec::new();
        let mut kv = Vec::new();
        for (appid, kind) in entries {
            let offset = kv.len();
            kv.extend(std::iter::repeat_n(0xa5, SHARD_PREFIX));
            kv.extend(kv_body(kind));
            table.extend(appid.to_le_bytes());
            table.extend(u32::try_from(offset).unwrap().to_le_bytes());
            table.extend(u32::try_from(kv.len() - offset).unwrap().to_le_bytes());
            table.extend([0u8; SHARD_ENTRY - 12]);
        }
        let mut bytes = Vec::new();
        bytes.extend(SHARD_MAGIC.to_le_bytes());
        bytes.extend(1u32.to_le_bytes());
        bytes.extend(index.to_le_bytes());
        bytes.extend(256u32.to_le_bytes());
        bytes.extend(u32::try_from(entries.len()).unwrap().to_le_bytes());
        bytes.extend(
            u32::try_from(entries.len() * SHARD_ENTRY)
                .unwrap()
                .to_le_bytes(),
        );
        bytes.extend(u32::try_from(keys.len()).unwrap().to_le_bytes());
        bytes.extend(u32::try_from(string_table.len()).unwrap().to_le_bytes());
        bytes.extend(u32::try_from(kv.len()).unwrap().to_le_bytes());
        bytes.extend(0x0123_4567_89ab_cdefu64.to_le_bytes());
        bytes.extend(table);
        bytes.extend(string_table);
        bytes.extend(kv);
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
    fn shard_catalogs_classify_types_across_shards_regardless_of_order() {
        let a = shard_fixture(&[(1, "Game"), (2, "Application"), (3, "demo")], 0);
        let b = shard_fixture(&[(4, "Tool"), (5, "Video"), (6, "Other"), (7, "")], 1);
        let catalog =
            Catalog::merge([Catalog::parse(&a).unwrap(), Catalog::parse(&b).unwrap()]).unwrap();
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
        let flipped =
            Catalog::merge([Catalog::parse(&b).unwrap(), Catalog::parse(&a).unwrap()]).unwrap();
        assert_eq!(flipped.known, catalog.known);
        assert_eq!(flipped.games, catalog.games);
    }

    #[test]
    fn shard_rejects_truncation_bad_headers_and_bad_offsets() {
        let fixture = shard_fixture(&[(1, "Game"), (2, "Application")], 0);
        for size in 0..fixture.len() {
            assert!(Catalog::parse(&fixture[..size]).is_none(), "size {size}");
        }
        for value in [0x0756_4429u32, 0x0756_4428, 0] {
            let mut bytes = fixture.clone();
            bytes[..4].copy_from_slice(&value.to_le_bytes());
            assert!(Catalog::parse(&bytes).is_none(), "magic {value:#x}");
        }
        // universe != 0, shard_index < shard_count, shard_count > 0.
        for (offset, value) in [(4u32, 0u32), (8, 256), (12, 0)] {
            let mut bytes = fixture.clone();
            bytes[offset as usize..][..4].copy_from_slice(&value.to_le_bytes());
            assert!(
                Catalog::parse(&bytes).is_none(),
                "header {offset} = {value}"
            );
        }
        // entries_size == entry_count * 80, and the sizes fill the file.
        for (offset, value) in [(16u32, 3u32), (20, 161), (28, 21), (32, 47)] {
            let mut bytes = fixture.clone();
            bytes[offset as usize..][..4].copy_from_slice(&value.to_le_bytes());
            assert!(
                Catalog::parse(&bytes).is_none(),
                "header {offset} = {value}"
            );
        }
        let mut longer = fixture.clone();
        longer.push(0);
        assert!(Catalog::parse(&longer).is_none(), "file longer than header");
        // Key table: fewer keys than promised, more than the table holds, or
        // a key that swallows the next NUL.
        for value in [2u32, 4, 21] {
            let mut bytes = fixture.clone();
            bytes[24..28].copy_from_slice(&value.to_le_bytes());
            assert!(Catalog::parse(&bytes).is_none(), "key_count = {value}");
        }
        let mut swallowed = fixture.clone();
        swallowed[44 + 160 + 7] = b'x';
        assert!(Catalog::parse(&swallowed).is_none(), "unterminated key");
        // kv_offset + kv_len stays inside the KV data; a record needs the
        // 20-byte prefix plus at least one VDF byte.
        let mut bytes = fixture.clone();
        bytes[48..52].copy_from_slice(&u32::try_from(fixture.len()).unwrap().to_le_bytes());
        assert!(Catalog::parse(&bytes).is_none(), "kv_offset out of bounds");
        let mut bytes = fixture.clone();
        bytes[52..56].copy_from_slice(&0xffff_ffffu32.to_le_bytes());
        assert!(Catalog::parse(&bytes).is_none(), "kv_len out of bounds");
        let mut bytes = fixture.clone();
        bytes[52..56].copy_from_slice(&u32::try_from(SHARD_PREFIX).unwrap().to_le_bytes());
        assert!(Catalog::parse(&bytes).is_none(), "record without payload");
        // The last record ending exactly at the KV data boundary is valid —
        // the fixture already ends there; keep it parseable.
        assert!(Catalog::parse(&fixture).is_some());
    }

    #[test]
    fn shard_rejects_duplicate_appids_within_and_across_shards() {
        let dup = shard_fixture(&[(1, "Game"), (1, "Application")], 0);
        assert!(Catalog::parse(&dup).is_none(), "same shard, same appid");
        let a = shard_fixture(&[(1, "Game")], 0);
        let b = shard_fixture(&[(1, "Tool")], 1);
        assert!(
            Catalog::merge([Catalog::parse(&a).unwrap(), Catalog::parse(&b).unwrap()]).is_none(),
            "two shards, same appid"
        );
    }

    #[test]
    fn empty_shard_is_valid_and_contributes_nothing() {
        let catalog = Catalog::parse(&shard_fixture(&[], 0)).unwrap();
        assert!(catalog.known.is_empty());
        assert_eq!(catalog.presence(&HashSet::new()), Presence::Idle);
        assert_eq!(
            catalog.presence(&[1u32].into_iter().collect()),
            Presence::Unavailable
        );
    }

    #[test]
    fn source_prefers_the_shard_directory_and_falls_back_to_the_single_file() {
        use std::sync::atomic::{AtomicU64, Ordering};
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "fob-steam-source-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let appcache = root.join("appcache");
        fs::create_dir_all(appcache.join("appinfo")).unwrap();
        fs::write(appcache.join("appinfo.vdf"), b"legacy").unwrap();
        assert!(matches!(source(&appcache), Some(Source::Single(_))));
        // Shards win while any .vdf sits in appinfo/, whatever the case.
        fs::write(appcache.join("appinfo").join("appinfo_00.vdf"), b"shard").unwrap();
        fs::write(appcache.join("appinfo").join("notes.txt"), b"skip me").unwrap();
        assert!(matches!(source(&appcache), Some(Source::Shards(_))));
        // An uppercase extension counts too; without any .vdf the single
        // file comes back.
        fs::remove_file(appcache.join("appinfo").join("appinfo_00.vdf")).unwrap();
        fs::write(appcache.join("appinfo").join("appinfo_01.VDF"), b"shard").unwrap();
        assert!(matches!(source(&appcache), Some(Source::Shards(_))));
        fs::remove_file(appcache.join("appinfo").join("appinfo_01.VDF")).unwrap();
        assert!(matches!(source(&appcache), Some(Source::Single(_))));
        fs::remove_dir_all(appcache.join("appinfo")).unwrap();
        assert!(matches!(source(&appcache), Some(Source::Single(_))));
        fs::remove_file(appcache.join("appinfo.vdf")).unwrap();
        assert!(source(&appcache).is_none());
        fs::remove_dir_all(root).unwrap();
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
        let appcache = client_appcache(pid).unwrap();
        // App types verified on this machine (Steam build 1797451042,
        // 2026-12-19): PoE2 is a Game; Blender and Wallpaper Engine are
        // Applications; Steamworks Common Redistributables is a Tool.
        const GAMES: [u32; 1] = [2_694_490];
        const APPLICATIONS: [u32; 2] = [365_670, 431_960];
        const TOOLS: [u32; 1] = [228_980];
        let mut detector = Detector::default();
        let catalog = detector
            .catalog(&appcache)
            .expect("the local catalog loads");
        assert!(
            GAMES.iter().all(|id| catalog.games.contains(id)),
            "expected games missing: {GAMES:?}"
        );
        assert!(
            APPLICATIONS
                .iter()
                .all(|id| catalog.known.contains(id) && !catalog.games.contains(id)),
            "expected applications missing: {APPLICATIONS:?}"
        );
        assert!(
            TOOLS
                .iter()
                .all(|id| catalog.known.contains(id) && !catalog.games.contains(id)),
            "expected tools missing: {TOOLS:?}"
        );
        let (files, bytes) = match source(&appcache).expect("a source") {
            Source::Shards(dir) => {
                let mut files = 0;
                let mut bytes = 0;
                for entry in fs::read_dir(&dir).unwrap() {
                    let path = entry.unwrap().path();
                    if path
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("vdf"))
                    {
                        files += 1;
                        bytes += path.metadata().unwrap().len();
                    }
                }
                (files, bytes)
            }
            Source::Single(path) => (1, path.metadata().unwrap().len()),
        };
        println!(
            "catalog: {files} file(s), {bytes} bytes, {} records, {} Game/Demo",
            catalog.known.len(),
            catalog.games.len()
        );
        let running = running_apps().unwrap();
        let expected = catalog.presence(&running);
        println!("registry idle {}", running.is_empty());
        measure("cold load + parse from OS file cache", 3, &mut || {
            let mut fresh = Detector::default();
            assert_eq!(
                fresh.catalog(&appcache).unwrap().known.len(),
                catalog.known.len()
            );
        });
        measure(
            "cached refresh (directory listing + stamps only)",
            200,
            &mut || {
                assert_eq!(
                    black_box(detector.catalog(&appcache).unwrap()).known.len(),
                    catalog.known.len()
                );
            },
        );
        let mut sampler = Detector::default();
        assert_eq!(sampler.sample(), expected);
        measure(
            "cached catalog + live Steam registry and process metadata",
            200,
            &mut || {
                assert_eq!(black_box(sampler.sample()), expected);
            },
        );
        let simulated = GAMES.iter().copied().collect();
        measure(
            "cached type lookup with synthetic running set",
            10000,
            &mut || {
                assert_eq!(catalog.presence(black_box(&simulated)), Presence::Game);
            },
        );
    }
}
