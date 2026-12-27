use std::collections::{HashMap, HashSet, VecDeque};
use std::ffi::{c_void, CString};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

const PAGE_EXECUTE_READWRITE: u32 = 0x40;
const MEM_COMMIT_RESERVE: u32 = 0x3000;

const RVA_INC_KILLS: usize = 0x0068_DBD0;
const RVA_INC_CHESTS: usize = 0x0068_DAF0;
const RVA_INC_ARTIFACTS: usize = 0x0068_D9E0;
const RVA_INVENTORY_ADD_ITEM: usize = 0x00A2_B480;
const RVA_ACTOR_SET_SAVE_VALUE: usize = 0x009D_39D0;
const RVA_PLAYER_UPDATE: usize = 0x00A8_6FB0;
const RVA_LOC_GET_STRING: usize = 0x00CA_9670;
const RVA_LOC_TABLE_SLOT: usize = 0x0398_1888;
const RVA_CRC64: usize = 0x00CA_5ED0;
const RVA_MERCHANT_MENU_OPEN: usize = 0x004A_E0D0;
const RVA_MERCHANT_MENU_CLOSE: usize = 0x004A_C970;
const RVA_MERCHANT_MENU_VTABLE: usize = 0x024F_B0E8;
const RVA_MERCHANT_MENU_BASE_VTABLE: usize = 0x024F_ADE8;
const RVA_VALUE_STRING_VTABLE: usize = 0x024C_FC90;
const RVA_VALUE_BOOL_VTABLE: usize = 0x0249_0208;
const HASH_BLADE_GEYSER: u64 = 0x5B54_2CC6_68A6_FBD8;
const HASH_SCYTHE: u64 = 0x1254_DC40_8F85_8045;
const HASH_HARVESTER: u64 = 0xA85C_4222_15D8_A938;
const HASH_FIELD_ITEM_TYPE: u64 = 0xDDE2_BBB3_609D_41BA;
const HASH_FIELD_PURCHASED: u64 = 0x1205_33FF_6F63_4353;
const HASH_FIELD_PURCHASE_ONCE: u64 = 0xFC96_80BB_F4D5_1883;
const UPGRADEABLE_WRATH_HASHES: &[u64] = &[
    0x5B54_2CC6_68A6_FBD8,
    0x0990_4A7B_70EA_1DFF,
    0x5038_6D3B_CCFC_37FB,
    0x5982_B7E4_7AF7_107B,
];
const LOCKABLE_SHOP_HASHES: &[u64] = &[
    0x5B54_2CC6_68A6_FBD8,
    0x0990_4A7B_70EA_1DFF,
    0x5038_6D3B_CCFC_37FB,
    0x5982_B7E4_7AF7_107B,
    0x1254_DC40_8F85_8045,
    0xA85C_4222_15D8_A938,
];
const RVA_STREAMER_PROCESS: usize = 0x00EC_09E0;
const OFF_UI_VISIBLE: usize = 0xE0;
const HASH_WRATH_SHARD: u64 = 0x165F_BF8D_E980_2E6C;
const HASH_WRATH_CORE: u64 = 0xDB09_265F_C3D4_4C3F;
const HASH_ENH_BANE: u64 = 0x2E23_0831_8234_1F2B;
const HASH_ENH_DIVINATION: u64 = 0x532E_7F30_706D_CC95;
const HASH_ENH_TRANSFIXION: u64 = 0xCD7B_A6A2_BFDA_1B4D;

const OFF_KILLS: usize = 0x10;
const OFF_CHESTS: usize = 0x8C;
const OFF_ARTIFACTS: usize = 0x94;
const OFF_CHAR_HEALTH: usize = 0x170;
const OFF_CHAR_INVENTORY: usize = 0x2F0;
const OFF_WO_OBJECT_ID: usize = 0x10;
const OFF_WO_REGION_ID: usize = 0x14;
const OFF_WO_LAYER_ID: usize = 0x16;
const HASH_TRIGGERED: u64 = 0x11AE_BD59_040E_8F63;

const PROLOGUE_KILLS: &[u8] = &[
    0x48, 0x8B, 0xC4,
    0x48, 0x89, 0x50, 0x10,
    0x55,
    0x53,
    0x56,
    0x57,
    0x41, 0x56,
    0x48, 0x8D, 0x68, 0xA1,
];

const PROLOGUE_CHESTS_OR_ARTIFACTS: &[u8] = &[
    0x40, 0x57,
    0x48, 0x83, 0xEC, 0x30,
    0x48, 0xC7, 0x44, 0x24, 0x20, 0xFE, 0xFF, 0xFF, 0xFF,
];

const PROLOGUE_INVENTORY_ADD_ITEM: &[u8] = &[
    0x48, 0x89, 0x54, 0x24, 0x10,
    0x55,
    0x56,
    0x57,
    0x48, 0x83, 0xEC, 0x40,
    0x48, 0xC7, 0x44, 0x24, 0x30, 0xFE, 0xFF, 0xFF, 0xFF,
];

const PROLOGUE_SET_SAVE_VALUE: &[u8] = &[
    0x40, 0x56,
    0x57,
    0x41, 0x56,
    0x48, 0x83, 0xEC, 0x30,
    0x48, 0xC7, 0x44, 0x24, 0x28, 0xFE, 0xFF, 0xFF, 0xFF,
];

const PROLOGUE_PLAYER_UPDATE: &[u8] = &[
    0x48, 0x8B, 0xC4,
    0x53,
    0x55,
    0x56,
    0x57,
    0x48, 0x81, 0xEC, 0x98, 0x00, 0x00, 0x00,
];

const PROLOGUE_LOC_GET_STRING: &[u8] = &[
    0x8B, 0x01,
    0x4C, 0x8B, 0xDA,
    0x4C, 0x8B, 0x15, 0x0C, 0x82, 0xCD, 0x02,
    0x33, 0xD2,
];

const PROLOGUE_MERCHANT_MENU_OPEN: &[u8] = &[
    0x40, 0x55,
    0x53,
    0x56,
    0x57,
    0x41, 0x54,
    0x41, 0x55,
    0x41, 0x56,
    0x41, 0x57,
    0x48, 0x8D, 0x6C, 0x24, 0xE1,
];

const PROLOGUE_MERCHANT_MENU_CLOSE: &[u8] = &[
    0x4C, 0x8B, 0xDC,
    0x53,
    0x55,
    0x56,
    0x57,
    0x41, 0x56,
    0x48, 0x83, 0xEC, 0x40,
    0x49, 0xC7, 0x43, 0xC0, 0xFE, 0xFF, 0xFF, 0xFF,
];

const PROLOGUE_STREAMER_PROCESS: &[u8] = &[
    0x4C, 0x89, 0x44, 0x24, 0x18,
    0x53,
    0x55,
    0x56,
    0x57,
    0x41, 0x54,
    0x41, 0x55,
    0x41, 0x56,
    0x41, 0x57,
];

type RawFn = unsafe extern "system" fn(usize, usize, usize, usize) -> usize;
type PlayerUpdateFn = unsafe extern "system" fn(usize, f32);
type LocGetStringFn = unsafe extern "system" fn(usize, *mut *const u8) -> u8;
type Crc64Fn = unsafe extern "system" fn(*const u8) -> u64;

enum MainThreadTask {
    AddSouls { amount: f32, reply: Sender<Result<String, String>> },
    RemoveSouls { amount: i32, reply: Sender<Result<String, String>> },
    SetWrath { amount: f32, reply: Sender<Result<String, String>> },
    ResetChaos { reply: Sender<Result<String, String>> },
    AddHealth { amount: f32, reply: Sender<Result<String, String>> },
    KillPlayer { reply: Sender<Result<String, String>> },
    GrantItem { item_class: String, reply: Sender<Result<String, String>> },
    SpawnAmbush {
        enemy_class: String,
        count: u32,
        radius: f32,
        reply: Sender<Result<String, String>>,
    },
    AutoSave {
        reply: Sender<Result<String, String>>,
    },
    LoadPackage {
        perm_id: u32,
        reply: Sender<Result<String, String>>,
    },
    LoadPackages {
        perm_ids: Vec<u32>,
        reply: Sender<Result<String, String>>,
    },
}

static INSTALLED: AtomicBool = AtomicBool::new(false);
static MODULE_BASE: AtomicUsize = AtomicUsize::new(0);
static TRAMP_KILLS: AtomicUsize = AtomicUsize::new(0);
static TRAMP_CHESTS: AtomicUsize = AtomicUsize::new(0);
static TRAMP_ARTIFACTS: AtomicUsize = AtomicUsize::new(0);
static TRAMP_ADD_ITEM: AtomicUsize = AtomicUsize::new(0);
static TRAMP_SET_SAVE_VALUE: AtomicUsize = AtomicUsize::new(0);
struct QueuedTask {
    cancelled: Arc<AtomicBool>,
    task: MainThreadTask,
}

static TRAMP_PLAYER_UPDATE: AtomicUsize = AtomicUsize::new(0);
static TRAMP_LOC_GET_STRING: AtomicUsize = AtomicUsize::new(0);
static TRAMP_MERCHANT_MENU_OPEN: AtomicUsize = AtomicUsize::new(0);
static TRAMP_MERCHANT_MENU_CLOSE: AtomicUsize = AtomicUsize::new(0);
static MERCHANT_MENU_PTR: AtomicUsize = AtomicUsize::new(0);
static MERCHANT_MENU_OPEN: AtomicBool = AtomicBool::new(false);
static MERCHANT_CLOSE_LOGGED: AtomicBool = AtomicBool::new(false);
static TRAMP_STREAMER_PROCESS: AtomicUsize = AtomicUsize::new(0);
static STREAMER_PTR: AtomicUsize = AtomicUsize::new(0);
static STREAMER_LOGGED: AtomicBool = AtomicBool::new(false);
static HAS_PENDING_TASKS: AtomicBool = AtomicBool::new(false);
static TASK_QUEUE: OnceLock<Mutex<VecDeque<QueuedTask>>> = OnceLock::new();
static HAS_LOC_OVERRIDES: AtomicBool = AtomicBool::new(false);
static LOC_OVERRIDES: OnceLock<Mutex<(HashMap<u64, (usize, bool)>, Vec<CString>)>> = OnceLock::new();
static LOC_DEBUG_LOGGED: OnceLock<Mutex<HashSet<u64>>> = OnceLock::new();
static MERCHANT_LOGGED: AtomicBool = AtomicBool::new(false);

pub static KILLS_TOTAL: AtomicU32 = AtomicU32::new(0);
pub static CHESTS_TOTAL: AtomicU32 = AtomicU32::new(0);
pub static ARTIFACTS_TOTAL: AtomicU32 = AtomicU32::new(0);

pub static KILLS_SEEN: AtomicU32 = AtomicU32::new(0);
pub static CHESTS_SEEN: AtomicU32 = AtomicU32::new(0);
pub static ARTIFACTS_SEEN: AtomicU32 = AtomicU32::new(0);
pub static DEATHS_SEEN: AtomicU32 = AtomicU32::new(0);
pub static ITEMS_ADDED_SEEN: AtomicU32 = AtomicU32::new(0);
static LAST_HP_POSITIVE: AtomicBool = AtomicBool::new(false);
static DEATHLINK_SUPPRESS: AtomicBool = AtomicBool::new(false);
static LAST_PLAYER_TICK_MS: AtomicU64 = AtomicU64::new(0);

#[cfg(windows)]
extern "system" {
    fn GetTickCount64() -> u64;
}

pub fn is_player_ticking_recently() -> bool {
    let last = LAST_PLAYER_TICK_MS.load(Ordering::Acquire);
    if last == 0 {
        return false;
    }
    #[cfg(windows)]
    {
        let now = unsafe { GetTickCount64() };
        now.saturating_sub(last) <= 600
    }
    #[cfg(not(windows))]
    false
}

static SUPPRESS_ENABLED: AtomicBool = AtomicBool::new(false);
static AP_GRANT_BYPASS: AtomicBool = AtomicBool::new(false);
static BLOCKED_HASHES: OnceLock<Mutex<HashSet<u64>>> = OnceLock::new();
static CLAIMED_SHOP_LOCKED: OnceLock<Mutex<HashSet<u64>>> = OnceLock::new();
static SHOP_LOCK_ORIG: OnceLock<Mutex<HashMap<usize, (u8, u8)>>> = OnceLock::new();
static INTERCEPT_QUEUE: OnceLock<Mutex<VecDeque<(String, u64, bool)>>> = OnceLock::new();
static TRIGGER_QUEUE: OnceLock<Mutex<VecDeque<(u16, u16, u32)>>> = OnceLock::new();

pub struct GrantBypassGuard;

impl GrantBypassGuard {
    pub fn enter() -> Self {
        AP_GRANT_BYPASS.store(true, Ordering::Release);
        Self
    }
}

impl Drop for GrantBypassGuard {
    fn drop(&mut self) {
        AP_GRANT_BYPASS.store(false, Ordering::Release);
    }
}

pub fn set_suppression(enabled: bool, hashes: Vec<u64>, claimed_shop_hashes: Vec<u64>) {
    SUPPRESS_ENABLED.store(enabled, Ordering::Release);
    let set = BLOCKED_HASHES.get_or_init(|| Mutex::new(HashSet::new()));
    if let Ok(mut guard) = set.lock() {
        guard.clear();
        guard.extend(hashes);
    }
    let claimed = CLAIMED_SHOP_LOCKED.get_or_init(|| Mutex::new(HashSet::new()));
    if let Ok(mut guard) = claimed.lock() {
        guard.clear();
        guard.extend(claimed_shop_hashes);
    }
}

pub fn unblock_hash(hash: u64) {
    if hash == 0 {
        return;
    }
    if let Some(set) = BLOCKED_HASHES.get() {
        if let Ok(mut guard) = set.lock() {
            guard.remove(&hash);
        }
    }
}

pub fn drain_intercepts() -> Vec<(String, u64, bool)> {
    let q = INTERCEPT_QUEUE.get_or_init(|| Mutex::new(VecDeque::new()));
    q.lock().map(|mut g| g.drain(..).collect()).unwrap_or_default()
}

pub fn drain_triggers() -> Vec<(u16, u16, u32)> {
    let q = TRIGGER_QUEUE.get_or_init(|| Mutex::new(VecDeque::new()));
    q.lock().map(|mut g| g.drain(..).collect()).unwrap_or_default()
}

pub fn set_loc_overrides(entries: HashMap<String, String>) -> usize {
    let base = MODULE_BASE.load(Ordering::Acquire);
    if base == 0 {
        return 0;
    }
    let crc64: Crc64Fn = unsafe { std::mem::transmute(base + RVA_CRC64) };
    let store = LOC_OVERRIDES.get_or_init(|| Mutex::new((HashMap::new(), Vec::new())));
    let mut added = 0usize;
    if let Ok(mut guard) = store.lock() {
        let (map, pool) = &mut *guard;
        map.clear();
        for (raw_key, val) in entries {
            let trimmed = raw_key.trim_start_matches('$');
            let base_key = trimmed.strip_suffix(".PC").or_else(|| trimmed.strip_suffix(".pc")).unwrap_or(trimmed);
            if base_key.is_empty() {
                continue;
            }
            let lower = base_key.to_ascii_lowercase();
            let shop_only = true;
            let Ok(cstr) = CString::new(val) else {
                continue;
            };
            let ptr = cstr.as_ptr() as usize;
            pool.push(cstr);
            for variant in [
                base_key.to_string(),
                format!("{base_key}.PC"),
                lower.clone(),
                format!("{lower}.PC"),
            ] {
                if let Ok(k) = CString::new(variant) {
                    let hash = unsafe { crc64(k.as_ptr() as *const u8) };
                    map.insert(hash, (ptr, shop_only));
                }
            }
            added += 1;
        }
        HAS_LOC_OVERRIDES.store(!map.is_empty(), Ordering::Release);
    }
    added
}

pub fn is_merchant_open(base: usize) -> bool {
    if MERCHANT_MENU_OPEN.load(Ordering::Acquire) {
        return true;
    }
    let ptr = MERCHANT_MENU_PTR.load(Ordering::Acquire);
    if ptr == 0 || !crate::is_readable_range(ptr, OFF_UI_VISIBLE + 4) {
        return false;
    }
    let vt = unsafe { std::ptr::read_unaligned(ptr as *const usize) };
    if vt != base + RVA_MERCHANT_MENU_VTABLE && vt != base + RVA_MERCHANT_MENU_BASE_VTABLE {
        return false;
    }
    let flags = unsafe { std::ptr::read_unaligned((ptr + OFF_UI_VISIBLE) as *const u32) };
    ((flags >> 7) & 1) != 0
}

fn script_map_lookup(map: usize, key: u64) -> Option<usize> {
    if map == 0 || !crate::is_readable_range(map, 0x18) {
        return None;
    }
    let bcount = unsafe { std::ptr::read_unaligned(map as *const u32) };
    let buckets = unsafe { std::ptr::read_unaligned((map + 0x08) as *const usize) };
    let nodes = unsafe { std::ptr::read_unaligned((map + 0x10) as *const usize) };
    if bcount == 0 || bcount > 4096 || buckets == 0 || nodes == 0 {
        return None;
    }
    let bidx = (key % (bcount as u64)) as usize;
    if !crate::is_readable_range(buckets + bidx * 4, 4) {
        return None;
    }
    let mut idx = unsafe { std::ptr::read_unaligned((buckets + bidx * 4) as *const i32) };
    let mut steps = 0;
    while idx >= 0 && steps < 64 {
        let node = nodes + (idx as usize) * 24;
        if !crate::is_readable_range(node, 24) {
            return None;
        }
        let nkey = unsafe { std::ptr::read_unaligned((node + 0x08) as *const u64) };
        if nkey == key {
            return Some(unsafe { std::ptr::read_unaligned((node + 0x10) as *const usize) });
        }
        idx = unsafe { std::ptr::read_unaligned(node as *const i32) };
        steps += 1;
    }
    None
}

fn read_value_string_hash(base: usize, vp: usize, crc64: Crc64Fn) -> Option<u64> {
    if vp == 0 || !crate::is_readable_range(vp, 0x30) {
        return None;
    }
    let vt = unsafe { std::ptr::read_unaligned(vp as *const usize) };
    if vt != base + RVA_VALUE_STRING_VTABLE {
        return None;
    }
    let len = unsafe { std::ptr::read_unaligned((vp + 0x20) as *const usize) };
    let cap = unsafe { std::ptr::read_unaligned((vp + 0x28) as *const usize) };
    if len == 0 || len > 128 {
        return None;
    }
    let src_addr = if cap >= 16 {
        unsafe { std::ptr::read_unaligned((vp + 0x10) as *const usize) }
    } else {
        vp + 0x10
    };
    if src_addr == 0 || !crate::is_readable_range(src_addr, len) {
        return None;
    }
    let mut buf = [0u8; 130];
    unsafe {
        std::ptr::copy_nonoverlapping(src_addr as *const u8, buf.as_mut_ptr(), len);
    }
    buf[len] = 0;
    Some(unsafe { crc64(buf.as_ptr()) })
}

fn sync_merchant_item_locks(base: usize, menu: usize) {
    if base == 0 || menu == 0 || !crate::is_readable_range(menu + 0x238, 12) {
        return;
    }
    let vt = unsafe { std::ptr::read_unaligned(menu as *const usize) };
    if vt != base + RVA_MERCHANT_MENU_VTABLE && vt != base + RVA_MERCHANT_MENU_BASE_VTABLE {
        return;
    }
    let list_ptr = unsafe { std::ptr::read_unaligned((menu + 0x238) as *const usize) };
    let count = unsafe { std::ptr::read_unaligned((menu + 0x240) as *const i32) };
    if list_ptr == 0 || count <= 0 {
        return;
    }
    let limit = (count.min(128)) as usize;
    if !crate::is_readable_range(list_ptr, limit * 8) {
        return;
    }
    let suppress_on = SUPPRESS_ENABLED.load(Ordering::Acquire);
    let crc64: Crc64Fn = unsafe { std::mem::transmute(base + RVA_CRC64) };
    let blocked_guard = BLOCKED_HASHES.get_or_init(|| Mutex::new(HashSet::new())).try_lock().ok();
    let claimed_guard = CLAIMED_SHOP_LOCKED.get_or_init(|| Mutex::new(HashSet::new())).try_lock().ok();
    let Ok(mut orig_map) = SHOP_LOCK_ORIG.get_or_init(|| Mutex::new(HashMap::new())).try_lock() else {
        return;
    };
    let (Some(blocked), Some(claimed)) = (blocked_guard, claimed_guard) else {
        return;
    };
    for i in 0..limit {
        let obj = unsafe { std::ptr::read_unaligned((list_ptr + i * 8) as *const usize) };
        if obj == 0 || !crate::is_readable_range(obj, 16) {
            continue;
        }
        let ovt = unsafe { std::ptr::read_unaligned(obj as *const usize) };
        if !crate::is_readable_range(ovt + 0x20, 8) {
            continue;
        }
        let get_data_ptr = unsafe { std::ptr::read_unaligned((ovt + 0x20) as *const usize) };
        if get_data_ptr <= base || get_data_ptr >= base.saturating_add(0x0600_0000) {
            continue;
        }
        let get_data: unsafe extern "system" fn(usize) -> usize = unsafe { std::mem::transmute(get_data_ptr) };
        let map = unsafe { get_data(obj) };
        let Some(item_vp) = script_map_lookup(map, HASH_FIELD_ITEM_TYPE) else {
            continue;
        };
        let Some(item_hash) = read_value_string_hash(base, item_vp, crc64) else {
            continue;
        };
        if !LOCKABLE_SHOP_HASHES.contains(&item_hash) {
            continue;
        }
        let (Some(purch_vp), Some(once_vp)) = (
            script_map_lookup(map, HASH_FIELD_PURCHASED),
            script_map_lookup(map, HASH_FIELD_PURCHASE_ONCE),
        ) else {
            continue;
        };
        if purch_vp == 0
            || once_vp == 0
            || !crate::is_readable_range(purch_vp, 0x11)
            || !crate::is_readable_range(once_vp, 0x11)
        {
            continue;
        }
        let pvt = unsafe { std::ptr::read_unaligned(purch_vp as *const usize) };
        let ovt_b = unsafe { std::ptr::read_unaligned(once_vp as *const usize) };
        if pvt != base + RVA_VALUE_BOOL_VTABLE || ovt_b != base + RVA_VALUE_BOOL_VTABLE {
            continue;
        }
        let should_lock = if matches!(item_hash, HASH_SCYTHE | HASH_HARVESTER) {
            suppress_on && claimed.contains(&item_hash)
        } else {
            suppress_on && blocked.contains(&item_hash) && (item_hash == HASH_BLADE_GEYSER || claimed.contains(&item_hash))
        };
        let purch_ptr = (purch_vp + 0x10) as *mut u8;
        let once_ptr = (once_vp + 0x10) as *mut u8;
        if should_lock {
            let entry = orig_map
                .entry(obj)
                .or_insert_with(|| unsafe { (*purch_ptr, *once_ptr) });
            let cur_p = unsafe { *purch_ptr };
            let cur_o = unsafe { *once_ptr };
            if cur_p != 1 || cur_o != 1 {
                unsafe {
                    *purch_ptr = 1;
                    *once_ptr = 1;
                }
                crate::log_line(&format!(
                    "SHOP_LOCK locked menu[{i}] hash=0x{item_hash:016X} (orig=p:{},o:{})",
                    entry.0, entry.1
                ));
            }
        } else if let Some((orig_p, orig_o)) = orig_map.remove(&obj) {
            unsafe {
                *purch_ptr = orig_p;
                *once_ptr = orig_o;
            }
            crate::log_line(&format!(
                "SHOP_LOCK unlocked menu[{i}] hash=0x{item_hash:016X} (restored=p:{orig_p},o:{orig_o})"
            ));
        }
    }
}

unsafe extern "system" fn detour_merchant_menu_open(this: usize, a2: usize, a3: usize, a4: usize) -> usize {
    if this != 0 {
        MERCHANT_MENU_PTR.store(this, Ordering::Release);
        MERCHANT_MENU_OPEN.store(true, Ordering::Release);
        MERCHANT_LOGGED.store(true, Ordering::Relaxed);
    }
    let tramp = TRAMP_MERCHANT_MENU_OPEN.load(Ordering::Acquire);
    if tramp == 0 {
        return 0;
    }
    let orig: RawFn = std::mem::transmute(tramp);
    let ret = orig(this, a2, a3, a4);
    if this != 0 {
        let base = MODULE_BASE.load(Ordering::Acquire);
        sync_merchant_item_locks(base, this);
    }
    ret
}

unsafe extern "system" fn detour_merchant_menu_close(this: usize, a2: usize, a3: usize, a4: usize) -> usize {
    if this != 0 {
        MERCHANT_MENU_OPEN.store(false, Ordering::Release);
        if !MERCHANT_CLOSE_LOGGED.swap(true, Ordering::Relaxed) {
            let flags = if crate::is_readable_range(this + OFF_UI_VISIBLE, 4) {
                std::ptr::read_unaligned((this + OFF_UI_VISIBLE) as *const u32)
            } else {
                0
            };
            crate::log_line(&format!("MerchantMenu::onClose this=0x{this:X} flags=0x{flags:X}"));
        }
    }
    let tramp = TRAMP_MERCHANT_MENU_CLOSE.load(Ordering::Acquire);
    if tramp == 0 {
        return 0;
    }
    let orig: RawFn = std::mem::transmute(tramp);
    orig(this, a2, a3, a4)
}

unsafe extern "system" fn detour_streamer_process(this: usize, a2: usize, a3: usize, a4: usize) -> usize {
    if this != 0 {
        STREAMER_PTR.store(this, Ordering::Release);
        if !STREAMER_LOGGED.swap(true, Ordering::Relaxed) {
            crate::log_line(&format!("ResourceStreamer captured: 0x{this:X}"));
        }
    }
    let tramp = TRAMP_STREAMER_PROCESS.load(Ordering::Acquire);
    if tramp == 0 {
        return 0;
    }
    let orig: RawFn = std::mem::transmute(tramp);
    orig(this, a2, a3, a4)
}

pub fn streamer_ptr() -> usize {
    STREAMER_PTR.load(Ordering::Acquire)
}

unsafe extern "system" fn detour_loc_get_string(key_ptr: usize, out_utf8: *mut *const u8) -> u8 {
    if HAS_LOC_OVERRIDES.load(Ordering::Acquire)
        && key_ptr != 0
        && !out_utf8.is_null()
        && crate::is_readable_range(key_ptr, 8)
    {
        let hash = std::ptr::read_unaligned(key_ptr as *const u64);
        let base = MODULE_BASE.load(Ordering::Acquire);
        if let Some(store) = LOC_OVERRIDES.get() {
            if let Ok(guard) = store.try_lock() {
                if let Some(&(ptr, shop_only)) = guard.0.get(&hash) {
                    if !shop_only || is_merchant_open(base) {
                        *out_utf8 = ptr as *const u8;
                        let seen = LOC_DEBUG_LOGGED.get_or_init(|| Mutex::new(HashSet::new()));
                        if let Ok(mut set) = seen.try_lock() {
                            if set.len() < 64 && set.insert(hash) {
                                crate::log_line(&format!("LOC_OVERRIDE hit hash=0x{hash:016X} shop_only={shop_only}"));
                            }
                        }
                        return 1;
                    }
                }
            }
        }
    }
    let tramp = TRAMP_LOC_GET_STRING.load(Ordering::Acquire);
    if tramp == 0 {
        return 0;
    }
    let orig: LocGetStringFn = std::mem::transmute(tramp);
    orig(key_ptr, out_utf8)
}

#[cfg(windows)]
fn install_loc_hook(base: usize) -> Result<(), String> {
    let target_addr = base + RVA_LOC_GET_STRING;
    let len = PROLOGUE_LOC_GET_STRING.len();
    if !crate::is_readable_range(target_addr, len) {
        return Err(format!("Localization::getString: target 0x{target_addr:X} unreadable"));
    }
    let live = unsafe { std::slice::from_raw_parts(target_addr as *const u8, len) };
    if live != PROLOGUE_LOC_GET_STRING {
        return Err(format!(
            "Localization::getString: prologue mismatch at 0x{target_addr:X} (got {:02X?})",
            &live[..len.min(8)]
        ));
    }
    let tramp = unsafe { VirtualAlloc(std::ptr::null_mut(), 64, MEM_COMMIT_RESERVE, PAGE_EXECUTE_READWRITE) };
    if tramp.is_null() {
        return Err("Localization::getString: VirtualAlloc failed".to_string());
    }
    unsafe {
        let mut cursor = tramp as *mut u8;
        let emit = |c: &mut *mut u8, bytes: &[u8]| {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), *c, bytes.len());
            *c = (*c).add(bytes.len());
        };
        emit(&mut cursor, &[0x8B, 0x01]);
        emit(&mut cursor, &[0x4C, 0x8B, 0xDA]);
        emit(&mut cursor, &[0x49, 0xBA]);
        emit(&mut cursor, &((base + RVA_LOC_TABLE_SLOT) as u64).to_le_bytes());
        emit(&mut cursor, &[0x4D, 0x8B, 0x12]);
        emit(&mut cursor, &[0x33, 0xD2]);
        write_abs_jump(cursor, target_addr + len);
        TRAMP_LOC_GET_STRING.store(tramp as usize, Ordering::Release);

        let mut old_protect = 0u32;
        if VirtualProtect(target_addr as *mut c_void, len, PAGE_EXECUTE_READWRITE, &mut old_protect) == 0 {
            return Err("Localization::getString: VirtualProtect failed".to_string());
        }
        write_abs_jump(target_addr as *mut u8, detour_loc_get_string as *const () as usize);
        let mut ignored = 0u32;
        VirtualProtect(target_addr as *mut c_void, len, old_protect, &mut ignored);
        FlushInstructionCache(GetCurrentProcess(), target_addr as *const c_void, len);
    }
    Ok(())
}

#[cfg(not(windows))]
fn install_loc_hook(_base: usize) -> Result<(), String> {
    Err("windows only".into())
}

pub fn set_deathlink_suppress(suppress: bool) {
    DEATHLINK_SUPPRESS.store(suppress, Ordering::Release);
}

pub enum MainThreadOp {
    AddSouls(f32),
    RemoveSouls(i32),
    SetWrath(f32),
    ResetChaos,
    AddHealth(f32),
    KillPlayer,
    GrantItem(String),
    SpawnAmbush { enemy_class: String, count: u32, radius: f32 },
    AutoSave,
    LoadPackage(u32),
    LoadPackages(Vec<u32>),
}

pub fn enqueue_op(op: MainThreadOp) -> Result<String, String> {
    if TRAMP_PLAYER_UPDATE.load(Ordering::Acquire) == 0 {
        return Err("Player::update hook not installed".to_string());
    }
    let (tx, rx) = mpsc::channel();
    let task = match op {
        MainThreadOp::AddSouls(amount) => MainThreadTask::AddSouls { amount, reply: tx },
        MainThreadOp::RemoveSouls(amount) => MainThreadTask::RemoveSouls { amount, reply: tx },
        MainThreadOp::SetWrath(amount) => MainThreadTask::SetWrath { amount, reply: tx },
        MainThreadOp::ResetChaos => MainThreadTask::ResetChaos { reply: tx },
        MainThreadOp::AddHealth(amount) => MainThreadTask::AddHealth { amount, reply: tx },
        MainThreadOp::KillPlayer => MainThreadTask::KillPlayer { reply: tx },
        MainThreadOp::GrantItem(item_class) => MainThreadTask::GrantItem { item_class, reply: tx },
        MainThreadOp::SpawnAmbush { enemy_class, count, radius } => {
            MainThreadTask::SpawnAmbush { enemy_class, count, radius, reply: tx }
        }
        MainThreadOp::AutoSave => MainThreadTask::AutoSave { reply: tx },
        MainThreadOp::LoadPackage(perm_id) => MainThreadTask::LoadPackage { perm_id, reply: tx },
        MainThreadOp::LoadPackages(perm_ids) => MainThreadTask::LoadPackages { perm_ids, reply: tx },
    };
    let cancelled = Arc::new(AtomicBool::new(false));
    let q = TASK_QUEUE.get_or_init(|| Mutex::new(VecDeque::new()));
    if let Ok(mut guard) = q.lock() {
        guard.push_back(QueuedTask { cancelled: cancelled.clone(), task });
        HAS_PENDING_TASKS.store(true, Ordering::Release);
    } else {
        return Err("main-thread queue lock poisoned".to_string());
    }
    match rx.recv_timeout(Duration::from_millis(2500)) {
        Ok(res) => res,
        Err(_) => {
            cancelled.store(true, Ordering::Release);
            Err("timed out waiting for main game thread (are you loaded in-game?)".to_string())
        }
    }
}

unsafe extern "system" fn detour_player_update(this: usize, dt: f32) {
    let tramp = TRAMP_PLAYER_UPDATE.load(Ordering::Acquire);
    if tramp == 0 {
        return;
    }
    let orig: PlayerUpdateFn = std::mem::transmute(tramp);
    orig(this, dt);
    #[cfg(windows)]
    LAST_PLAYER_TICK_MS.store(GetTickCount64(), Ordering::Release);
    if this != 0 && crate::is_readable_range(this + OFF_CHAR_HEALTH, 4) {
        let hp = std::ptr::read_unaligned((this + OFF_CHAR_HEALTH) as *const f32);
        if hp.is_finite() {
            if hp > 0.0 {
                LAST_HP_POSITIVE.store(true, Ordering::Release);
                DEATHLINK_SUPPRESS.store(false, Ordering::Release);
            } else if LAST_HP_POSITIVE.swap(false, Ordering::AcqRel)
                && !DEATHLINK_SUPPRESS.swap(false, Ordering::AcqRel)
            {
                DEATHS_SEEN.fetch_add(1, Ordering::Relaxed);
                crate::log_line(&format!("Player death detected (hp={hp:.1})"));
            }
        }
    }
    if !HAS_PENDING_TASKS.load(Ordering::Acquire) {
        return;
    }
    let Some(q) = TASK_QUEUE.get() else {
        return;
    };
    let tasks: Vec<QueuedTask> = match q.try_lock() {
        Ok(mut guard) => {
            let drained: Vec<QueuedTask> = guard.drain(..).collect();
            HAS_PENDING_TASKS.store(false, Ordering::Release);
            drained
        }
        Err(_) => return,
    };
    let base = MODULE_BASE.load(Ordering::Acquire);
    for entry in tasks {
        if entry.cancelled.load(Ordering::Acquire) {
            continue;
        }
        match entry.task {
            MainThreadTask::AddSouls { amount, reply } => {
                let _ = reply.send(crate::actions::add_souls_on_main_thread(base, this, amount));
            }
            MainThreadTask::RemoveSouls { amount, reply } => {
                let _ = reply.send(crate::actions::remove_souls_on_main_thread(base, this, amount));
            }
            MainThreadTask::SetWrath { amount, reply } => {
                let _ = reply.send(crate::actions::set_wrath_on_main_thread(base, this, amount));
            }
            MainThreadTask::ResetChaos { reply } => {
                let _ = reply.send(crate::actions::reset_chaos_on_main_thread(base, this));
            }
            MainThreadTask::AddHealth { amount, reply } => {
                let _ = reply.send(crate::actions::add_health_on_main_thread(base, this, amount));
            }
            MainThreadTask::KillPlayer { reply } => {
                let _ = reply.send(crate::actions::kill_player_on_main_thread(base, this));
            }
            MainThreadTask::GrantItem { item_class, reply } => {
                let _ = reply.send(crate::actions::grant_item_on_main_thread(base, this, &item_class));
            }
            MainThreadTask::SpawnAmbush { enemy_class, count, radius, reply } => {
                let _ = reply.send(crate::actions::spawn_ambush_on_main_thread(base, this, &enemy_class, count, radius));
            }
            MainThreadTask::AutoSave { reply } => {
                let _ = reply.send(crate::actions::auto_save_on_main_thread(base));
            }
            MainThreadTask::LoadPackage { perm_id, reply } => {
                let _ = reply.send(crate::actions::request_package_load_on_main_thread(base, perm_id));
            }
            MainThreadTask::LoadPackages { perm_ids, reply } => {
                let _ = reply.send(crate::actions::request_packages_on_main_thread(base, &perm_ids));
            }
        }
    }
}

#[cfg(windows)]
extern "system" {
    fn VirtualAlloc(addr: *mut c_void, size: usize, alloc_type: u32, protect: u32) -> *mut c_void;
    fn VirtualProtect(addr: *mut c_void, size: usize, new_protect: u32, old_protect: *mut u32) -> i32;
    fn GetCurrentProcess() -> *mut c_void;
    fn FlushInstructionCache(process: *mut c_void, base: *const c_void, size: usize) -> i32;
}

unsafe extern "system" fn detour_kills(this: usize, a2: usize, a3: usize, a4: usize) -> usize {
    let tramp = TRAMP_KILLS.load(Ordering::Acquire);
    let ret = if tramp != 0 {
        let f: RawFn = std::mem::transmute(tramp);
        f(this, a2, a3, a4)
    } else {
        0
    };
    if this != 0 && crate::is_readable_range(this + OFF_KILLS, 4) {
        let total = std::ptr::read_unaligned((this + OFF_KILLS) as *const u32);
        KILLS_TOTAL.store(total, Ordering::Release);
    }
    KILLS_SEEN.fetch_add(1, Ordering::Relaxed);
    ret
}

unsafe extern "system" fn detour_chests(this: usize, a2: usize, a3: usize, a4: usize) -> usize {
    let tramp = TRAMP_CHESTS.load(Ordering::Acquire);
    let ret = if tramp != 0 {
        let f: RawFn = std::mem::transmute(tramp);
        f(this, a2, a3, a4)
    } else {
        0
    };
    if this != 0 && crate::is_readable_range(this + OFF_CHESTS, 4) {
        let total = std::ptr::read_unaligned((this + OFF_CHESTS) as *const u32);
        CHESTS_TOTAL.store(total, Ordering::Release);
    }
    CHESTS_SEEN.fetch_add(1, Ordering::Relaxed);
    ret
}

unsafe extern "system" fn detour_artifacts(this: usize, a2: usize, a3: usize, a4: usize) -> usize {
    let tramp = TRAMP_ARTIFACTS.load(Ordering::Acquire);
    let ret = if tramp != 0 {
        let f: RawFn = std::mem::transmute(tramp);
        f(this, a2, a3, a4)
    } else {
        0
    };
    if this != 0 && crate::is_readable_range(this + OFF_ARTIFACTS, 4) {
        let total = std::ptr::read_unaligned((this + OFF_ARTIFACTS) as *const u32);
        ARTIFACTS_TOTAL.store(total, Ordering::Release);
    }
    ARTIFACTS_SEEN.fetch_add(1, Ordering::Relaxed);
    ret
}

pub fn read_rtti_name(obj_ptr: usize, base: usize) -> Option<String> {
    if obj_ptr == 0 || !crate::is_readable_range(obj_ptr, 8) {
        return None;
    }
    let vtable = unsafe { std::ptr::read_unaligned(obj_ptr as *const usize) };
    if vtable <= base || vtable >= base.saturating_add(0x0600_0000) {
        return None;
    }
    if !crate::is_readable_range(vtable - 8, 8) {
        return None;
    }
    let col = unsafe { std::ptr::read_unaligned((vtable - 8) as *const usize) };
    if col <= base || !crate::is_readable_range(col, 24) {
        return None;
    }
    let sig = unsafe { std::ptr::read_unaligned(col as *const u32) };
    if sig != 1 {
        return None;
    }
    let td_rva = unsafe { std::ptr::read_unaligned((col + 12) as *const u32) } as usize;
    let name_addr = base.saturating_add(td_rva).saturating_add(16);
    if !crate::is_readable_range(name_addr, 64) {
        return None;
    }
    let mut bytes = Vec::with_capacity(64);
    for i in 0..96 {
        if !crate::is_readable_range(name_addr + i, 1) {
            break;
        }
        let ch = unsafe { std::ptr::read_unaligned((name_addr + i) as *const u8) };
        if ch == 0 {
            break;
        }
        bytes.push(ch);
    }
    String::from_utf8(bytes).ok()
}

unsafe extern "system" fn detour_add_item(this: usize, item_arg: usize, a3: usize, a4: usize) -> usize {
    let base = MODULE_BASE.load(Ordering::Acquire);
    let mut item_obj = 0usize;
    let rtti = if let Some(name) = read_rtti_name(item_arg, base) {
        item_obj = item_arg;
        name
    } else if item_arg != 0 && crate::is_readable_range(item_arg, 8) {
        let deref = std::ptr::read_unaligned(item_arg as *const usize);
        if let Some(name) = read_rtti_name(deref, base) {
            item_obj = deref;
            name
        } else {
            "unknown".to_string()
        }
    } else {
        "unknown".to_string()
    };
    let is_player_inv = crate::actions::get_live_player(base)
        .filter(|&p| crate::is_readable_range(p + OFF_CHAR_INVENTORY, 8))
        .map(|p| std::ptr::read_unaligned((p + OFF_CHAR_INVENTORY) as *const usize) == this)
        .unwrap_or(false);
    let mut class_hash = 0u64;
    let mut item_label = String::new();
    if item_obj != 0 && crate::is_readable_range(item_obj, 8) {
        let vt = std::ptr::read_unaligned(item_obj as *const usize);
        if vt > base && vt < base.saturating_add(0x0600_0000) && crate::is_readable_range(vt + 8, 8) {
            let get_class_ptr = std::ptr::read_unaligned((vt + 8) as *const usize);
            if get_class_ptr > base && get_class_ptr < base.saturating_add(0x0600_0000) {
                type GetClassFn = unsafe extern "system" fn(usize) -> usize;
                let get_class: GetClassFn = std::mem::transmute(get_class_ptr);
                let cls = get_class(item_obj);
                if cls != 0 && crate::is_readable_range(cls + 0x18, 8) {
                    class_hash = std::ptr::read_unaligned((cls + 0x18) as *const u64);
                    if let Some(entry) = crate::symbols::lookup_item_hash(class_hash) {
                        item_label = entry.name.to_string();
                    }
                }
            }
        }
    }
    let merchant_open = is_merchant_open(base);
    let is_shop_wrath = class_hash == HASH_WRATH_SHARD && merchant_open;
    if class_hash == HASH_WRATH_SHARD && !is_shop_wrath {
        item_label = "Wrath Shard".to_string();
    }
    let is_shop_wrath_core = class_hash == HASH_WRATH_CORE && merchant_open;
    if is_shop_wrath_core {
        item_label = "Wrath Core (Shop)".to_string();
    } else if merchant_open
        && matches!(class_hash, HASH_ENH_BANE | HASH_ENH_DIVINATION | HASH_ENH_TRANSFIXION)
        && !item_label.is_empty()
    {
        item_label.push_str(" (Shop)");
    }
    let blocked = is_player_inv
        && class_hash != 0
        && !AP_GRANT_BYPASS.load(Ordering::Acquire)
        && SUPPRESS_ENABLED.load(Ordering::Acquire)
        && (is_shop_wrath_core
            || BLOCKED_HASHES
                .get_or_init(|| Mutex::new(HashSet::new()))
                .lock()
                .map(|g| g.contains(&class_hash))
                .unwrap_or(false));
    let seq = ITEMS_ADDED_SEEN.fetch_add(1, Ordering::Relaxed) + 1;
    let display = if item_label.is_empty() {
        format!("{rtti}:0x{class_hash:016X}")
    } else {
        item_label.clone()
    };
    let is_bypass = AP_GRANT_BYPASS.load(Ordering::Acquire);
    if is_bypass && UPGRADEABLE_WRATH_HASHES.contains(&class_hash) {
        unblock_hash(class_hash);
        if let Ok(mut claimed) = CLAIMED_SHOP_LOCKED.get_or_init(|| Mutex::new(HashSet::new())).lock() {
            claimed.remove(&class_hash);
        }
        if is_merchant_open(base) {
            sync_merchant_item_locks(base, MERCHANT_MENU_PTR.load(Ordering::Acquire));
        }
    } else if is_bypass && matches!(class_hash, HASH_SCYTHE | HASH_HARVESTER) {
        if let Ok(mut claimed) = CLAIMED_SHOP_LOCKED.get_or_init(|| Mutex::new(HashSet::new())).lock() {
            claimed.insert(class_hash);
            if class_hash == HASH_HARVESTER {
                claimed.insert(HASH_SCYTHE);
            }
        }
        if is_merchant_open(base) {
            sync_merchant_item_locks(base, MERCHANT_MENU_PTR.load(Ordering::Acquire));
        }
    } else if blocked && LOCKABLE_SHOP_HASHES.contains(&class_hash) {
        if let Ok(mut claimed) = CLAIMED_SHOP_LOCKED.get_or_init(|| Mutex::new(HashSet::new())).lock() {
            claimed.insert(class_hash);
        }
        if is_merchant_open(base) {
            sync_merchant_item_locks(base, MERCHANT_MENU_PTR.load(Ordering::Acquire));
        }
    }
    crate::log_line(&format!(
        "Inventory::addItem #{seq} player_inv={is_player_inv} blocked={blocked} bypass={is_bypass} item={display} hash=0x{class_hash:016X} rtti={rtti}"
    ));
    if is_player_inv && class_hash != 0 && !is_bypass {
        if let Ok(mut q) = INTERCEPT_QUEUE.get_or_init(|| Mutex::new(VecDeque::new())).lock() {
            if q.len() >= 64 {
                q.pop_front();
            }
            q.push_back((display, class_hash, blocked));
        }
    }
    if blocked {
        return 1;
    }

    let tramp = TRAMP_ADD_ITEM.load(Ordering::Acquire);
    if tramp != 0 {
        let f: RawFn = std::mem::transmute(tramp);
        f(this, item_arg, a3, a4)
    } else {
        0
    }
}

unsafe extern "system" fn detour_set_save_value(this: usize, key_ptr: usize, val_ptr: usize, a4: usize) -> usize {
    if this != 0 && key_ptr != 0 && crate::is_readable_range(this + OFF_WO_OBJECT_ID, 8) && crate::is_readable_range(key_ptr, 8) {
        let key_hash = std::ptr::read_unaligned(key_ptr as *const u64);
        if key_hash == HASH_TRIGGERED {
            let oid = std::ptr::read_unaligned((this + OFF_WO_OBJECT_ID) as *const u32);
            let rid = std::ptr::read_unaligned((this + OFF_WO_REGION_ID) as *const u16);
            let lid = std::ptr::read_unaligned((this + OFF_WO_LAYER_ID) as *const u16);
            if rid != 0 || oid != 0 {
                crate::log_line(&format!("WORLD_TRIGGERED rid={rid} lid={lid} oid={oid}"));
                if let Ok(mut q) = TRIGGER_QUEUE.get_or_init(|| Mutex::new(VecDeque::new())).lock() {
                    if q.len() >= 128 {
                        q.pop_front();
                    }
                    q.push_back((rid, lid, oid));
                }
            }
        }
    }
    let tramp = TRAMP_SET_SAVE_VALUE.load(Ordering::Acquire);
    if tramp != 0 {
        let f: RawFn = std::mem::transmute(tramp);
        f(this, key_ptr, val_ptr, a4)
    } else {
        0
    }
}

fn write_abs_jump(dst: *mut u8, target: usize) {
    unsafe {
        *dst = 0xFF;
        *dst.add(1) = 0x25;
        std::ptr::write_unaligned(dst.add(2) as *mut u32, 0);
        std::ptr::write_unaligned(dst.add(6) as *mut u64, target as u64);
    }
}

#[cfg(windows)]
fn install_one(
    name: &str,
    target_addr: usize,
    expected_prologue: &[u8],
    detour_addr: usize,
    tramp_slot: &AtomicUsize,
) -> Result<(), String> {
    let len = expected_prologue.len();
    if len < 14 {
        return Err(format!("{name}: prologue too short ({len} < 14)"));
    }
    if !crate::is_readable_range(target_addr, len) {
        return Err(format!("{name}: target 0x{target_addr:X} unreadable"));
    }
    let live = unsafe { std::slice::from_raw_parts(target_addr as *const u8, len) };
    if live != expected_prologue {
        return Err(format!(
            "{name}: prologue mismatch at 0x{target_addr:X} (got {:02X?})",
            &live[..len.min(8)]
        ));
    }
    let tramp = unsafe { VirtualAlloc(std::ptr::null_mut(), 64, MEM_COMMIT_RESERVE, PAGE_EXECUTE_READWRITE) };
    if tramp.is_null() {
        return Err(format!("{name}: VirtualAlloc failed"));
    }
    unsafe {
        std::ptr::copy_nonoverlapping(expected_prologue.as_ptr(), tramp as *mut u8, len);
        write_abs_jump((tramp as *mut u8).add(len), target_addr + len);
        tramp_slot.store(tramp as usize, Ordering::Release);

        let mut old_protect = 0u32;
        if VirtualProtect(target_addr as *mut c_void, len, PAGE_EXECUTE_READWRITE, &mut old_protect) == 0 {
            return Err(format!("{name}: VirtualProtect failed"));
        }
        write_abs_jump(target_addr as *mut u8, detour_addr);
        for i in 14..len {
            *((target_addr + i) as *mut u8) = 0x90;
        }
        let mut ignored = 0u32;
        VirtualProtect(target_addr as *mut c_void, len, old_protect, &mut ignored);
        FlushInstructionCache(GetCurrentProcess(), target_addr as *const c_void, len);
    }
    Ok(())
}

#[cfg(not(windows))]
fn install_one(
    _name: &str,
    _target_addr: usize,
    _expected_prologue: &[u8],
    _detour_addr: usize,
    _tramp_slot: &AtomicUsize,
) -> Result<(), String> {
    Err("windows only".into())
}

pub fn is_installed() -> bool {
    INSTALLED.load(Ordering::Acquire)
}

pub fn install_stat_hooks(base: usize, log: &impl Fn(&str)) {
    if base == 0 || INSTALLED.load(Ordering::Acquire) {
        return;
    }
    MODULE_BASE.store(base, Ordering::Release);
    let results = [
        install_one(
            "IncrementNumberOfKills",
            base + RVA_INC_KILLS,
            PROLOGUE_KILLS,
            detour_kills as *const () as usize,
            &TRAMP_KILLS,
        ),
        install_one(
            "IncrementNumberOfChestsOpened",
            base + RVA_INC_CHESTS,
            PROLOGUE_CHESTS_OR_ARTIFACTS,
            detour_chests as *const () as usize,
            &TRAMP_CHESTS,
        ),
        install_one(
            "IncrementNumberOfArtifactsCollected",
            base + RVA_INC_ARTIFACTS,
            PROLOGUE_CHESTS_OR_ARTIFACTS,
            detour_artifacts as *const () as usize,
            &TRAMP_ARTIFACTS,
        ),
        install_one(
            "Inventory::addItem",
            base + RVA_INVENTORY_ADD_ITEM,
            PROLOGUE_INVENTORY_ADD_ITEM,
            detour_add_item as *const () as usize,
            &TRAMP_ADD_ITEM,
        ),
        install_one(
            "Actor::setSaveValue",
            base + RVA_ACTOR_SET_SAVE_VALUE,
            PROLOGUE_SET_SAVE_VALUE,
            detour_set_save_value as *const () as usize,
            &TRAMP_SET_SAVE_VALUE,
        ),
        install_one(
            "Player::update",
            base + RVA_PLAYER_UPDATE,
            PROLOGUE_PLAYER_UPDATE,
            detour_player_update as *const () as usize,
            &TRAMP_PLAYER_UPDATE,
        ),
        install_loc_hook(base),
        install_one(
            "MerchantMenu::onOpen",
            base + RVA_MERCHANT_MENU_OPEN,
            PROLOGUE_MERCHANT_MENU_OPEN,
            detour_merchant_menu_open as *const () as usize,
            &TRAMP_MERCHANT_MENU_OPEN,
        ),
        install_one(
            "MerchantMenu::onClose",
            base + RVA_MERCHANT_MENU_CLOSE,
            PROLOGUE_MERCHANT_MENU_CLOSE,
            detour_merchant_menu_close as *const () as usize,
            &TRAMP_MERCHANT_MENU_CLOSE,
        ),
        install_one(
            "ResourceStreamer::process",
            base + RVA_STREAMER_PROCESS,
            PROLOGUE_STREAMER_PROCESS,
            detour_streamer_process as *const () as usize,
            &TRAMP_STREAMER_PROCESS,
        ),
    ];
    let total = results.len();
    let mut ok = 0usize;
    for res in results {
        match res {
            Ok(()) => ok += 1,
            Err(err) => log(&format!("hook FAIL: {err}")),
        }
    }
    log(&format!("observer hooks installed: {ok}/{total}"));
    if ok > 0 {
        INSTALLED.store(true, Ordering::Release);
    }
}
