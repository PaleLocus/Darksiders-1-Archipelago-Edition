mod actions;
mod hooks;
mod proxy;
mod symbols;

use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::thread;
use std::time::Duration;

const IPC_ADDR: &str = "127.0.0.1:38282";

static RUNNING: AtomicBool = AtomicBool::new(false);
static LOG_PATH: OnceLock<PathBuf> = OnceLock::new();

#[derive(Debug, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
enum InboundCommand {
    Ping,
    Status,
    VerifySymbols,
    DebugPlayer,
    ProbePackages,
    LoadPackage { perm_id: u32 },
    AddSouls { amount: f32 },
    RemoveSouls { amount: i32 },
    SetWrath { amount: f32 },
    ResetChaos,
    AddHealth { amount: f32 },
    KillPlayer,
    SetSuppression {
        enabled: bool,
        hashes: Vec<String>,
        #[serde(default)]
        claimed_shop_hashes: Vec<String>,
    },
    SetLocOverrides { entries: std::collections::HashMap<String, String> },
    GrantItem { item_class: String },
    SpawnAmbush {
        enemy_class: Option<String>,
        count: Option<u32>,
        radius: Option<f32>,
    },
    AutoSave,
    Shutdown,
}

#[derive(Debug, Serialize)]
struct InterceptRecord {
    item: String,
    hash_hex: String,
    blocked: bool,
}

#[derive(Debug, Serialize)]
struct TriggerRecord {
    rid: u16,
    lid: u16,
    oid: u32,
}

#[derive(Debug, Serialize)]
struct SymbolCheck {
    name: &'static str,
    rva_hex: String,
    first_slot_hex: String,
    looks_valid: bool,
}

#[derive(Debug, Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
enum OutboundEvent {
    Pong {
        build: &'static str,
    },
    Status {
        ipc_addr: &'static str,
        build: &'static str,
        hooks_installed: bool,
        in_game: bool,
        game_active: bool,
        merchant_open: bool,
        souls: f32,
        game_base_hex: String,
        class_vtables_valid: usize,
        class_vtables_total: usize,
        kills_total: u32,
        chests_total: u32,
        artifacts_total: u32,
        kills_seen: u32,
        chests_seen: u32,
        artifacts_seen: u32,
        deaths_seen: u32,
        items_added_seen: u32,
        intercepts: Vec<InterceptRecord>,
        triggers: Vec<TriggerRecord>,
    },
    Symbols {
        game_base_hex: String,
        classes: Vec<SymbolCheck>,
        methods: Vec<SymbolCheck>,
    },
    Ack {
        message: String,
    },
    Error {
        message: String,
    },
}

#[cfg(windows)]
fn resolve_log_path() -> PathBuf {
    extern "system" {
        fn GetModuleFileNameW(h_module: usize, lp_filename: *mut u16, n_size: u32) -> u32;
    }
    let mut buf = [0u16; 1024];
    let len = unsafe { GetModuleFileNameW(0, buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if len > 0 && len < buf.len() {
        let exe = PathBuf::from(String::from_utf16_lossy(&buf[..len]));
        if let Some(dir) = exe.parent() {
            return dir.join("ds1_ap_core.log");
        }
    }
    PathBuf::from("ds1_ap_core.log")
}

#[cfg(not(windows))]
fn resolve_log_path() -> PathBuf {
    PathBuf::from("ds1_ap_core.log")
}

fn log_path() -> &'static PathBuf {
    LOG_PATH.get_or_init(resolve_log_path)
}

pub fn log_line(msg: &str) {
    static LOG_LOCK: OnceLock<std::sync::Mutex<()>> = OnceLock::new();
    let _guard = LOG_LOCK.get_or_init(|| std::sync::Mutex::new(())).lock();
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(log_path()) {
        let _ = writeln!(file, "{msg}");
    }
}

#[cfg(windows)]
fn module_base() -> usize {
    extern "system" {
        fn GetModuleHandleW(lp_module_name: *const u16) -> usize;
    }
    unsafe { GetModuleHandleW(std::ptr::null()) }
}

#[cfg(not(windows))]
fn module_base() -> usize {
    0
}

#[cfg(windows)]
pub fn is_readable_range(addr: usize, len: usize) -> bool {
    #[repr(C)]
    struct MemoryBasicInformation {
        base_address: usize,
        allocation_base: usize,
        allocation_protect: u32,
        partition_id: u16,
        region_size: usize,
        state: u32,
        protect: u32,
        mem_type: u32,
    }
    extern "system" {
        fn VirtualQuery(
            lp_address: usize,
            lp_buffer: *mut MemoryBasicInformation,
            dw_length: usize,
        ) -> usize;
    }
    const MEM_COMMIT: u32 = 0x1000;
    const PAGE_NOACCESS: u32 = 0x01;
    const PAGE_GUARD: u32 = 0x100;
    let Some(end) = addr.checked_add(len) else {
        return false;
    };
    let mut cursor = addr;
    while cursor < end {
        let mut info = std::mem::MaybeUninit::<MemoryBasicInformation>::zeroed();
        let queried = unsafe {
            VirtualQuery(
                cursor,
                info.as_mut_ptr(),
                std::mem::size_of::<MemoryBasicInformation>(),
            )
        };
        if queried == 0 {
            return false;
        }
        let info = unsafe { info.assume_init() };
        if info.state != MEM_COMMIT
            || (info.protect & PAGE_NOACCESS) != 0
            || (info.protect & PAGE_GUARD) != 0
        {
            return false;
        }
        let Some(region_end) = info.base_address.checked_add(info.region_size) else {
            return false;
        };
        if region_end <= cursor {
            return false;
        }
        cursor = region_end;
    }
    true
}

#[cfg(not(windows))]
pub fn is_readable_range(_addr: usize, _len: usize) -> bool {
    false
}

fn check_vtables(base: usize, entries: &[symbols::VtableEntry]) -> Vec<SymbolCheck> {
    const IMAGE_SIZE_UPPER_BOUND: usize = 0x0600_0000;
    entries
        .iter()
        .map(|entry| {
            let addr = base.saturating_add(entry.rva);
            if base == 0 || !is_readable_range(addr, std::mem::size_of::<usize>()) {
                return SymbolCheck {
                    name: entry.name,
                    rva_hex: format!("0x{:X}", entry.rva),
                    first_slot_hex: "unreadable".to_string(),
                    looks_valid: false,
                };
            }
            let first_slot = unsafe { std::ptr::read_unaligned(addr as *const usize) };
            let in_image =
                first_slot > base && first_slot < base.saturating_add(IMAGE_SIZE_UPPER_BOUND);
            SymbolCheck {
                name: entry.name,
                rva_hex: format!("0x{:X}", entry.rva),
                first_slot_hex: format!("0x{:X}", first_slot.saturating_sub(base)),
                looks_valid: in_image,
            }
        })
        .collect()
}

fn handle_client(stream: TcpStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    let Ok(mut writer) = stream.try_clone() else {
        return;
    };
    let reader = BufReader::new(stream);
    for line in reader.lines().map_while(Result::ok) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<InboundCommand>(trimmed) {
            Ok(InboundCommand::Ping) => OutboundEvent::Pong {
                build: symbols::BUILD_ID,
            },
            Ok(InboundCommand::Status) => {
                let base = module_base();
                let classes = check_vtables(base, symbols::CLASS_VTABLES);
                let valid = classes.iter().filter(|c| c.looks_valid).count();
                let (in_game, souls, kills_total, chests_total, artifacts_total) =
                    actions::stats_snapshot(base);
                OutboundEvent::Status {
                    ipc_addr: IPC_ADDR,
                    build: symbols::BUILD_ID,
                    hooks_installed: hooks::is_installed(),
                    in_game,
                    game_active: hooks::is_player_ticking_recently(),
                    merchant_open: hooks::is_merchant_open(base),
                    souls,
                    game_base_hex: format!("0x{base:X}"),
                    class_vtables_valid: valid,
                    class_vtables_total: classes.len(),
                    kills_total,
                    chests_total,
                    artifacts_total,
                    kills_seen: hooks::KILLS_SEEN.load(Ordering::Relaxed),
                    chests_seen: hooks::CHESTS_SEEN.load(Ordering::Relaxed),
                    artifacts_seen: hooks::ARTIFACTS_SEEN.load(Ordering::Relaxed),
                    deaths_seen: hooks::DEATHS_SEEN.load(Ordering::Relaxed),
                    items_added_seen: hooks::ITEMS_ADDED_SEEN.load(Ordering::Relaxed),
                    intercepts: hooks::drain_intercepts()
                        .into_iter()
                        .map(|(item, hash, blocked)| InterceptRecord {
                            item,
                            hash_hex: format!("0x{hash:016X}"),
                            blocked,
                        })
                        .collect(),
                    triggers: hooks::drain_triggers()
                        .into_iter()
                        .map(|(rid, lid, oid)| TriggerRecord { rid, lid, oid })
                        .collect(),
                }
            }
            Ok(InboundCommand::SetSuppression { enabled, hashes, claimed_shop_hashes }) => {
                let parsed: Vec<u64> = hashes
                    .iter()
                    .filter_map(|s| u64::from_str_radix(s.trim_start_matches("0x"), 16).ok())
                    .collect();
                let claimed_parsed: Vec<u64> = claimed_shop_hashes
                    .iter()
                    .filter_map(|s| u64::from_str_radix(s.trim_start_matches("0x"), 16).ok())
                    .collect();
                let count = parsed.len();
                let claimed_count = claimed_parsed.len();
                hooks::set_suppression(enabled, parsed, claimed_parsed);
                log_line(&format!("set_suppression enabled={enabled} hashes={count} claimed_shop={claimed_count}"));
                OutboundEvent::Ack {
                    message: format!("suppression={enabled} ({count} hashes, {claimed_count} claimed shop locks)"),
                }
            }
            Ok(InboundCommand::SetLocOverrides { entries }) => {
                let count = hooks::set_loc_overrides(entries);
                log_line(&format!("set_loc_overrides count={count}"));
                OutboundEvent::Ack {
                    message: format!("loc overrides set ({count} keys)"),
                }
            }
            Ok(InboundCommand::AddSouls { amount }) => match actions::add_souls(module_base(), amount) {
                Ok(message) => {
                    log_line(&format!("action ok: {message}"));
                    OutboundEvent::Ack { message }
                }
                Err(message) => OutboundEvent::Error { message },
            },
            Ok(InboundCommand::RemoveSouls { amount }) => match actions::remove_souls(module_base(), amount) {
                Ok(message) => {
                    log_line(&format!("action ok: {message}"));
                    OutboundEvent::Ack { message }
                }
                Err(message) => OutboundEvent::Error { message },
            },
            Ok(InboundCommand::SetWrath { amount }) => match actions::set_wrath(module_base(), amount) {
                Ok(message) => {
                    log_line(&format!("action ok: {message}"));
                    OutboundEvent::Ack { message }
                }
                Err(message) => OutboundEvent::Error { message },
            },
            Ok(InboundCommand::ResetChaos) => match actions::reset_chaos(module_base()) {
                Ok(message) => {
                    log_line(&format!("action ok: {message}"));
                    OutboundEvent::Ack { message }
                }
                Err(message) => OutboundEvent::Error { message },
            },
            Ok(InboundCommand::AddHealth { amount }) => match actions::add_health(module_base(), amount) {
                Ok(message) => {
                    log_line(&format!("action ok: {message}"));
                    OutboundEvent::Ack { message }
                }
                Err(message) => OutboundEvent::Error { message },
            },
            Ok(InboundCommand::KillPlayer) => match actions::kill_player(module_base()) {
                Ok(message) => {
                    log_line(&format!("action ok: {message}"));
                    OutboundEvent::Ack { message }
                }
                Err(message) => {
                    log_line(&format!("kill_player FAIL: {message}"));
                    OutboundEvent::Error { message }
                }
            },
            Ok(InboundCommand::VerifySymbols) => {
                let base = module_base();
                OutboundEvent::Symbols {
                    game_base_hex: format!("0x{base:X}"),
                    classes: check_vtables(base, symbols::CLASS_VTABLES),
                    methods: check_vtables(base, symbols::METHOD_WRAPPER_VTABLES),
                }
            }
            Ok(InboundCommand::DebugPlayer) => OutboundEvent::Ack {
                message: actions::debug_player(module_base()),
            },
            Ok(InboundCommand::ProbePackages) => {
                let msg = actions::probe_packages();
                log_line(&format!("probe_packages: {msg}"));
                OutboundEvent::Ack { message: msg }
            },
            Ok(InboundCommand::LoadPackage { perm_id }) => {
                match actions::request_package_load(module_base(), perm_id) {
                    Ok(message) => {
                        log_line(&format!("load_package ok: {message}"));
                        OutboundEvent::Ack { message }
                    }
                    Err(message) => {
                        log_line(&format!("load_package FAIL: {message}"));
                        OutboundEvent::Error { message }
                    }
                }
            },
            Ok(InboundCommand::GrantItem { item_class }) => {
                match actions::grant_item_class(module_base(), &item_class) {
                    Ok(message) => {
                        log_line(&format!("action ok: {message}"));
                        OutboundEvent::Ack { message }
                    }
                    Err(message) => {
                        log_line(&format!("grant_item FAIL: {message}"));
                        OutboundEvent::Error { message }
                    }
                }
            }
            Ok(InboundCommand::SpawnAmbush { enemy_class, count, radius }) => {
                match actions::spawn_ambush(module_base(), enemy_class.as_deref(), count, radius) {
                    Ok(message) => {
                        log_line(&format!("action ok: {message}"));
                        OutboundEvent::Ack { message }
                    }
                    Err(message) => {
                        log_line(&format!("spawn_ambush FAIL: {message}"));
                        OutboundEvent::Error { message }
                    }
                }
            }
            Ok(InboundCommand::AutoSave) => match actions::auto_save(module_base()) {
                Ok(message) => {
                    log_line(&format!("action ok: {message}"));
                    OutboundEvent::Ack { message }
                }
                Err(message) => {
                    log_line(&format!("auto_save FAIL: {message}"));
                    OutboundEvent::Error { message }
                }
            },
            Ok(InboundCommand::Shutdown) => {
                RUNNING.store(false, Ordering::SeqCst);
                OutboundEvent::Ack {
                    message: "shutting down ipc".to_string(),
                }
            }
            Err(err) => OutboundEvent::Error {
                message: format!("invalid command: {err}"),
            },
        };
        if let Ok(payload) = serde_json::to_string(&reply) {
            let _ = writeln!(writer, "{payload}");
            let _ = writer.flush();
        }
    }
}

pub fn ensure_started() {
    if RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    thread::spawn(|| {
        let base = module_base();
        let _ = fs::write(
            log_path(),
            format!(
                "ds1-core ({}) initialized, base=0x{base:X}\n",
                symbols::BUILD_ID
            ),
        );
        let classes = check_vtables(base, symbols::CLASS_VTABLES);
        let valid = classes.iter().filter(|c| c.looks_valid).count();
        log_line(&format!(
            "vtable sanity check: {valid}/{} class vtables look valid",
            classes.len()
        ));
        for c in classes {
            log_line(&format!(
                "  {} rva={} slot0={} ok={}",
                c.name, c.rva_hex, c.first_slot_hex, c.looks_valid
            ));
        }
        if valid == symbols::CLASS_VTABLES.len() {
            hooks::install_stat_hooks(base, &|msg| log_line(msg));
        } else {
            log_line("skipping stat hooks because vtable sanity check did not fully pass");
        }
        let Ok(listener) = TcpListener::bind(IPC_ADDR) else {
            log_line(&format!("failed to bind {IPC_ADDR}"));
            RUNNING.store(false, Ordering::SeqCst);
            return;
        };
        let _ = listener.set_nonblocking(true);
        log_line(&format!("listening on {IPC_ADDR}"));
        while RUNNING.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((stream, _)) => {
                    let _ = stream.set_nonblocking(false);
                    thread::spawn(move || handle_client(stream));
                }
                Err(err) if err.kind() == ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(50));
                }
                Err(err) => {
                    log_line(&format!("accept error: {err}"));
                    thread::sleep(Duration::from_millis(200));
                }
            }
        }
        log_line("ipc server stopped cleanly");
    });
}

#[cfg(windows)]
extern "system" {
    fn DisableThreadLibraryCalls(h_lib_module: usize) -> i32;
}

#[no_mangle]
pub extern "system" fn DllMain(hinst: usize, reason: u32, _reserved: usize) -> i32 {
    const DLL_PROCESS_ATTACH: u32 = 1;
    const DLL_PROCESS_DETACH: u32 = 0;
    match reason {
        DLL_PROCESS_ATTACH => {
            #[cfg(windows)]
            unsafe {
                DisableThreadLibraryCalls(hinst);
            }
        }
        DLL_PROCESS_DETACH => RUNNING.store(false, Ordering::SeqCst),
        _ => {}
    }
    1
}
