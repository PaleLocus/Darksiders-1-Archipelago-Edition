use std::sync::atomic::Ordering;

const RVA_PLAYER_VTABLE: usize = 0x0265_2498;
const RVA_SCRIPT_PLAYER_VTABLE: usize = 0x0265_2908;
const RVA_DARKSIDERS_SINGLETON: usize = 0x032D_7328;
const OFF_DARKSIDERS_PLAYER_ACTOR: usize = 0x280;
const RVA_ADD_SOULS: usize = 0x00A5_FCF0;
const RVA_REMOVE_SOULS: usize = 0x00A7_EC00;
const RVA_GET_SOULS: usize = 0x0048_3BC0;
const RVA_SET_WRATH: usize = 0x00A8_50B0;
const RVA_RESET_CHAOS: usize = 0x00A7_F3A0;
const RVA_ADD_HEALTH: usize = 0x0090_D6B0;
const RVA_DAMAGE_EVENT_CTOR: usize = 0x00AB_3260;
const OFF_VT_ON_DEAD: usize = 0x288;
const RVA_CLASS_REGISTRY_SINGLETON: usize = 0x032D_4B70;
const RVA_HSTRING_CTOR: usize = 0x00CA_20A0;
const RVA_HSTRING_DTOR: usize = 0x00CA_2F90;
const RVA_CLASS_FOR_NAME: usize = 0x00C4_A3F0;
const RVA_INVENTORY_ADD_ITEM: usize = 0x00A2_B480;
const RVA_INVENTORY_GET_ITEM_BY_TYPE: usize = 0x00A3_D580;
const RVA_INVENTORY_REMOVE_ITEM: usize = 0x00A4_2C40;
const RVA_WEAPON_GET_TOTAL_XP: usize = 0x0075_4990;
const RVA_WEAPON_ADD_XP: usize = 0x0073_81A0;
const RVA_WO_SET_POSITION: usize = 0x0102_7070;
const RVA_WO_ADD_OBJECT_TO_WORLD: usize = 0x00FF_9390;
const RVA_WO_CLONE_LAYER_INFO: usize = 0x00FF_E0D0;
const RVA_MONSTER_SET_TARGET: usize = 0x007C_4060;
const RVA_SAVE_GAME_HELPER_SINGLETON: usize = 0x0335_9380;
const RVA_SAVE_AUTO_SAVE: usize = 0x0043_1740;
const RVA_SAVE_IS_THREAD_IDLING: usize = 0x0045_C390;
const OFF_WO_WORLD: usize = 0x28;
const OFF_SAVE_QUEUED: usize = 0x62;
const OFF_SAVE_DISABLED: usize = 0x63;
const OFF_CHAR_INVENTORY: usize = 0x2F0;
const OFF_CHAR_HEALTH: usize = 0x170;

type AddSoulsFn = unsafe extern "system" fn(usize, f32);
type RemoveSoulsFn = unsafe extern "system" fn(usize, i32);
type GetSoulsFn = unsafe extern "system" fn(usize) -> f32;
type SetWrathFn = unsafe extern "system" fn(usize, f32);
type ResetChaosFn = unsafe extern "system" fn(usize);
type AddHealthFn = unsafe extern "system" fn(usize, f32);
type HStringCtorFn = unsafe extern "system" fn(*mut u64, *const u8, u8) -> *mut u64;
type HStringDtorFn = unsafe extern "system" fn(*mut u64);
type ClassForNameFn = unsafe extern "system" fn(usize, *const u64, u8, usize) -> usize;
type NewInstanceFn = unsafe extern "system" fn(usize, *mut usize) -> *mut usize;
type InvAddItemFn = unsafe extern "system" fn(usize, *mut usize) -> u8;
type InvGetItemByTypeFn = unsafe extern "system" fn(usize, *mut usize, *const u64) -> *mut usize;
type InvRemoveItemFn = unsafe extern "system" fn(usize, *mut usize);
type WeaponGetTotalXpFn = unsafe extern "system" fn(usize) -> f32;
type WeaponAddXpFn = unsafe extern "system" fn(usize, f32, u8);
type GetPosFn = unsafe extern "system" fn(usize, *mut [f32; 3]) -> *mut [f32; 3];
type SetPosFn = unsafe extern "system" fn(usize, f32, f32, f32);
type AddObjectToWorldFn = unsafe extern "system" fn(usize, usize);
type CloneLayerInfoFn = unsafe extern "system" fn(usize, usize);
type SetTargetFn = unsafe extern "system" fn(usize, usize);
type IsThreadIdlingFn = unsafe extern "system" fn(usize) -> u8;
type AutoSaveFn = unsafe extern "system" fn(usize);

pub fn get_live_player(base: usize) -> Option<usize> {
    if base == 0 || !crate::hooks::is_installed() {
        return None;
    }
    let singleton_slot = base.checked_add(RVA_DARKSIDERS_SINGLETON)?;
    if !crate::is_readable_range(singleton_slot, std::mem::size_of::<usize>()) {
        return None;
    }
    let singleton = unsafe { std::ptr::read_unaligned(singleton_slot as *const usize) };
    if singleton == 0 || !crate::is_readable_range(singleton + OFF_DARKSIDERS_PLAYER_ACTOR, 8) {
        return None;
    }
    let player = unsafe { std::ptr::read_unaligned((singleton + OFF_DARKSIDERS_PLAYER_ACTOR) as *const usize) };
    if player == 0 || !crate::is_readable_range(player, std::mem::size_of::<usize>()) {
        return None;
    }
    let vtable = unsafe { std::ptr::read_unaligned(player as *const usize) };
    if vtable != base + RVA_PLAYER_VTABLE && vtable != base + RVA_SCRIPT_PLAYER_VTABLE {
        return None;
    }
    Some(player)
}

pub fn debug_player(base: usize) -> String {
    if base == 0 {
        return "base=0".into();
    }
    let singleton_ptr = base + RVA_DARKSIDERS_SINGLETON;
    let singleton = if crate::is_readable_range(singleton_ptr, 8) {
        unsafe { std::ptr::read_unaligned(singleton_ptr as *const usize) }
    } else {
        0
    };
    let player = if singleton != 0 && crate::is_readable_range(singleton + OFF_DARKSIDERS_PLAYER_ACTOR, 8) {
        unsafe { std::ptr::read_unaligned((singleton + OFF_DARKSIDERS_PLAYER_ACTOR) as *const usize) }
    } else {
        0
    };
    let vt_rva = if player != 0 && crate::is_readable_range(player, 8) {
        unsafe { std::ptr::read_unaligned(player as *const usize) }.saturating_sub(base)
    } else {
        0
    };
    let rtti = crate::hooks::read_rtti_name(player, base).unwrap_or_else(|| "none".into());
    format!("singleton=0x{singleton:X} player=0x{player:X} vt_rva=0x{vt_rva:X} expected_vt=0x{RVA_SCRIPT_PLAYER_VTABLE:X} rtti={rtti}")
}

pub fn read_souls(base: usize) -> Option<f32> {
    let player = get_live_player(base)?;
    if !crate::is_readable_range(player + 0x7B0, 4) {
        return None;
    }
    let f: GetSoulsFn = unsafe { std::mem::transmute(base + RVA_GET_SOULS) };
    Some(unsafe { f(player) })
}

pub fn add_souls(base: usize, amount: f32) -> Result<String, String> {
    let _ = get_live_player(base).ok_or_else(|| "player not loaded in-game".to_string())?;
    if !amount.is_finite() {
        return Err("invalid soul amount".to_string());
    }
    crate::hooks::enqueue_op(crate::hooks::MainThreadOp::AddSouls(amount.clamp(0.0, 100_000.0)))
}

pub fn add_souls_on_main_thread(base: usize, player: usize, amount: f32) -> Result<String, String> {
    if player == 0 {
        return Err("player not loaded in-game".to_string());
    }
    let clamped = amount.clamp(0.0, 100_000.0);
    let f: AddSoulsFn = unsafe { std::mem::transmute(base + RVA_ADD_SOULS) };
    unsafe { f(player, clamped) };
    Ok(format!("added {clamped:.0} souls"))
}

pub fn remove_souls(base: usize, amount: i32) -> Result<String, String> {
    let _ = get_live_player(base).ok_or_else(|| "player not loaded in-game".to_string())?;
    crate::hooks::enqueue_op(crate::hooks::MainThreadOp::RemoveSouls(amount.clamp(0, 100_000)))
}

pub fn remove_souls_on_main_thread(base: usize, player: usize, amount: i32) -> Result<String, String> {
    if player == 0 {
        return Err("player not loaded in-game".to_string());
    }
    let clamped = amount.clamp(0, 100_000);
    let f: RemoveSoulsFn = unsafe { std::mem::transmute(base + RVA_REMOVE_SOULS) };
    unsafe { f(player, clamped) };
    Ok(format!("removed up to {clamped} souls"))
}

pub fn set_wrath(base: usize, amount: f32) -> Result<String, String> {
    let _ = get_live_player(base).ok_or_else(|| "player not loaded in-game".to_string())?;
    if !amount.is_finite() {
        return Err("invalid wrath amount".to_string());
    }
    crate::hooks::enqueue_op(crate::hooks::MainThreadOp::SetWrath(amount.clamp(0.0, 1000.0)))
}

pub fn set_wrath_on_main_thread(base: usize, player: usize, amount: f32) -> Result<String, String> {
    if player == 0 || !crate::is_readable_range(player + 0x7A0, std::mem::size_of::<usize>()) {
        return Err("player wrath component unreadable".to_string());
    }
    let comp = unsafe { std::ptr::read_unaligned((player + 0x7A0) as *const usize) };
    if comp == 0 || !crate::is_readable_range(comp + 4, 4) {
        return Err("player wrath component null".to_string());
    }
    let clamped = amount.clamp(0.0, 1000.0);
    let f: SetWrathFn = unsafe { std::mem::transmute(base + RVA_SET_WRATH) };
    unsafe { f(player, clamped) };
    Ok(format!("set wrath to {clamped:.0}"))
}

pub fn reset_chaos(base: usize) -> Result<String, String> {
    let _ = get_live_player(base).ok_or_else(|| "player not loaded in-game".to_string())?;
    crate::hooks::enqueue_op(crate::hooks::MainThreadOp::ResetChaos)
}

pub fn reset_chaos_on_main_thread(base: usize, player: usize) -> Result<String, String> {
    if player == 0 || !crate::is_readable_range(player + 0x7A0, std::mem::size_of::<usize>()) {
        return Err("player chaos component unreadable".to_string());
    }
    let f: ResetChaosFn = unsafe { std::mem::transmute(base + RVA_RESET_CHAOS) };
    unsafe { f(player) };
    Ok("reset chaos".to_string())
}

pub fn add_health(base: usize, amount: f32) -> Result<String, String> {
    let _ = get_live_player(base).ok_or_else(|| "player not loaded in-game".to_string())?;
    if !amount.is_finite() {
        return Err("invalid health amount".to_string());
    }
    crate::hooks::enqueue_op(crate::hooks::MainThreadOp::AddHealth(amount.clamp(-500.0, 1000.0)))
}

pub fn add_health_on_main_thread(base: usize, player: usize, amount: f32) -> Result<String, String> {
    if player == 0 || !crate::is_readable_range(player + OFF_CHAR_HEALTH, 4) {
        return Err("player not loaded in-game".to_string());
    }
    let clamped = amount.clamp(-500.0, 1000.0);
    let cur_hp = unsafe { std::ptr::read_unaligned((player + OFF_CHAR_HEALTH) as *const f32) };
    if clamped < 0.0 && cur_hp.is_finite() {
        if cur_hp <= 0.0 {
            return Ok(format!("player already at {cur_hp:.0} hp"));
        }
        if cur_hp + clamped <= 0.0 {
            return kill_player_on_main_thread(base, player);
        }
        let f: AddHealthFn = unsafe { std::mem::transmute(base + RVA_ADD_HEALTH) };
        unsafe { f(player, clamped) };
        return Ok(format!("damaged health by {clamped:.0} (from {cur_hp:.0})"));
    }
    let f: AddHealthFn = unsafe { std::mem::transmute(base + RVA_ADD_HEALTH) };
    unsafe { f(player, clamped) };
    Ok(format!("adjusted health by {clamped:+.0}"))
}

pub fn kill_player(base: usize) -> Result<String, String> {
    let _ = get_live_player(base).ok_or_else(|| "player not loaded in-game".to_string())?;
    crate::hooks::enqueue_op(crate::hooks::MainThreadOp::KillPlayer)
}

pub fn kill_player_on_main_thread(base: usize, player: usize) -> Result<String, String> {
    if player == 0 || !crate::is_readable_range(player + OFF_CHAR_HEALTH, 4) {
        return Err("player not loaded in-game".to_string());
    }
    let cur_hp = unsafe { std::ptr::read_unaligned((player + OFF_CHAR_HEALTH) as *const f32) };
    if !cur_hp.is_finite() || cur_hp <= 0.0 {
        return Ok(format!("player already at {cur_hp:.0} hp"));
    }
    let vt = unsafe { std::ptr::read_unaligned(player as *const usize) };
    if !crate::is_readable_range(vt + OFF_VT_ON_DEAD, 8) {
        return Err("player vtable onDead unreadable".to_string());
    }
    let on_dead_ptr = unsafe { std::ptr::read_unaligned((vt + OFF_VT_ON_DEAD) as *const usize) };
    if on_dead_ptr <= base || on_dead_ptr >= base.saturating_add(0x0600_0000) {
        return Err("player onDead slot invalid".to_string());
    }
    type DamageEventCtorFn = unsafe extern "system" fn(*mut u8);
    type OnDeadFn = unsafe extern "system" fn(usize, *mut u8);
    let evt_ctor: DamageEventCtorFn = unsafe { std::mem::transmute(base + RVA_DAMAGE_EVENT_CTOR) };
    let on_dead: OnDeadFn = unsafe { std::mem::transmute(on_dead_ptr) };
    let hstr_dtor: HStringDtorFn = unsafe { std::mem::transmute(base + RVA_HSTRING_DTOR) };

    crate::hooks::set_deathlink_suppress(true);
    #[repr(C, align(16))]
    struct AlignedEvt([u8; 0x120]);
    let mut evt = AlignedEvt([0u8; 0x120]);
    unsafe {
        evt_ctor(evt.0.as_mut_ptr());
        on_dead(player, evt.0.as_mut_ptr());
        for off in [0xA8usize, 0xA0, 0x98, 0x90, 0x88, 0x18] {
            hstr_dtor(evt.0.as_mut_ptr().add(off) as *mut u64);
        }
    }
    Ok(format!("triggered Player::onDead (from {cur_hp:.0} hp)"))
}

pub fn grant_item_class(base: usize, item_class: &str) -> Result<String, String> {
    let _ = get_live_player(base).ok_or_else(|| "player not loaded in-game".to_string())?;
    crate::hooks::enqueue_op(crate::hooks::MainThreadOp::GrantItem(item_class.to_string()))
}

pub fn grant_item_on_main_thread(base: usize, player: usize, item_class: &str) -> Result<String, String> {
    if player == 0 || !crate::is_readable_range(player + OFF_CHAR_INVENTORY, 8) {
        return Err("player inventory pointer unreadable".to_string());
    }
    let inv = unsafe { std::ptr::read_unaligned((player + OFF_CHAR_INVENTORY) as *const usize) };
    if inv == 0 {
        return Err("player inventory is null".to_string());
    }
    let reg_slot = base + RVA_CLASS_REGISTRY_SINGLETON;
    if !crate::is_readable_range(reg_slot, 8) {
        return Err("class registry slot unreadable".to_string());
    }
    let reg = unsafe { std::ptr::read_unaligned(reg_slot as *const usize) };
    if reg == 0 {
        return Err("class registry not initialized".to_string());
    }
    let cstr = std::ffi::CString::new(item_class).map_err(|_| "invalid class string".to_string())?;
    let hstr_ctor: HStringCtorFn = unsafe { std::mem::transmute(base + RVA_HSTRING_CTOR) };
    let hstr_dtor: HStringDtorFn = unsafe { std::mem::transmute(base + RVA_HSTRING_DTOR) };
    let class_for_name: ClassForNameFn = unsafe { std::mem::transmute(base + RVA_CLASS_FOR_NAME) };
    let inv_add: InvAddItemFn = unsafe { std::mem::transmute(base + RVA_INVENTORY_ADD_ITEM) };
    let inv_get_by_type: InvGetItemByTypeFn = unsafe { std::mem::transmute(base + RVA_INVENTORY_GET_ITEM_BY_TYPE) };

    let find_existing = |target_class: &str| -> usize {
        let Ok(tcs) = std::ffi::CString::new(target_class) else {
            return 0;
        };
        let mut th: u64 = 0;
        unsafe { hstr_ctor(&mut th, tcs.as_ptr() as *const u8, 1) };
        let mut out_ref: usize = 0;
        unsafe { inv_get_by_type(inv, &mut out_ref, &th) };
        unsafe { hstr_dtor(&mut th) };
        out_ref
    };
    let release_ref = |obj: usize| {
        if obj == 0 || !crate::is_readable_range(obj, 12) {
            return;
        }
        let rc_ptr = (obj + 8) as *const std::sync::atomic::AtomicI32;
        let prev = unsafe { (*rc_ptr).fetch_sub(1, Ordering::AcqRel) };
        if prev == 1 {
            unsafe {
                std::ptr::write_unaligned((obj + 8) as *mut u32, 0xDEAD_DEAD);
                let vt = std::ptr::read_unaligned(obj as *const usize);
                if vt > base && vt < base.saturating_add(0x0600_0000) && crate::is_readable_range(vt, 8) {
                    let dtor_ptr = std::ptr::read_unaligned(vt as *const usize);
                    if dtor_ptr > base && dtor_ptr < base.saturating_add(0x0600_0000) {
                        let dtor: unsafe extern "system" fn(usize, u32) = std::mem::transmute(dtor_ptr);
                        dtor(obj, 1);
                    }
                }
            }
        }
    };

    if item_class.eq_ignore_ascii_case("hellraiser/hellraiser") {
        let existing_harv = find_existing("harvester/harvester");
        if existing_harv != 0 {
            release_ref(existing_harv);
            return Ok("skipped Scythe (Harvester already owned)".to_string());
        }
    }

    let mut replaced_scythe = false;
    let mut saved_scythe_xp: f32 = 0.0;
    if item_class.eq_ignore_ascii_case("harvester/harvester") {
        let mut old_scythe = find_existing("hellraiser/hellraiser");
        let existing_harv = find_existing("harvester/harvester");
        if old_scythe != 0 {
            let get_total_xp: WeaponGetTotalXpFn = unsafe { std::mem::transmute(base + RVA_WEAPON_GET_TOTAL_XP) };
            let xp = unsafe { get_total_xp(old_scythe) };
            if xp.is_finite() && xp > 0.0 {
                saved_scythe_xp = xp;
            }
        }
        crate::log_line(&format!(
            "Harvester check: old_scythe=0x{old_scythe:X} existing_harv=0x{existing_harv:X} saved_xp={saved_scythe_xp:.1} rm_rva=0x{RVA_INVENTORY_REMOVE_ITEM:X}"
        ));
        if old_scythe != 0 {
            let inv_remove: InvRemoveItemFn = unsafe { std::mem::transmute(base + RVA_INVENTORY_REMOVE_ITEM) };
            unsafe { inv_remove(inv, &mut old_scythe) };
            replaced_scythe = true;
        }
        if existing_harv != 0 {
            release_ref(existing_harv);
            if replaced_scythe {
                return Ok("removed Scythe (Harvester already owned)".to_string());
            }
            return Ok("skipped Harvester (already owned)".to_string());
        }
    }

    let mut hname: u64 = 0;
    unsafe { hstr_ctor(&mut hname, cstr.as_ptr() as *const u8, 1) };
    let cls = unsafe { class_for_name(reg, &hname, 1, 0) };
    unsafe { hstr_dtor(&mut hname) };
    if cls == 0 || !crate::is_readable_range(cls, 8) {
        return Err(format!("class not found: {item_class}"));
    }
    let cls_vt = unsafe { std::ptr::read_unaligned(cls as *const usize) };
    if !crate::is_readable_range(cls_vt + 6 * 8, 8) {
        return Err(format!("class vtable invalid: {item_class}"));
    }
    let new_inst_ptr = unsafe { std::ptr::read_unaligned((cls_vt + 6 * 8) as *const usize) };
    if new_inst_ptr <= base || new_inst_ptr >= base.saturating_add(0x0600_0000) {
        return Err(format!("newInstance invalid: {item_class}"));
    }
    let new_inst: NewInstanceFn = unsafe { std::mem::transmute(new_inst_ptr) };
    let mut item_ref: usize = 0;
    unsafe { new_inst(cls, &mut item_ref) };
    if item_ref == 0 {
        return Err(format!("newInstance returned null: {item_class}"));
    }
    let _guard = crate::hooks::GrantBypassGuard::enter();
    let ok = unsafe { inv_add(inv, &mut item_ref) };
    if ok != 0 {
        if replaced_scythe && saved_scythe_xp > 0.0 {
            let new_harv = find_existing("harvester/harvester");
            if new_harv != 0 {
                let get_total_xp: WeaponGetTotalXpFn = unsafe { std::mem::transmute(base + RVA_WEAPON_GET_TOTAL_XP) };
                let add_xp: WeaponAddXpFn = unsafe { std::mem::transmute(base + RVA_WEAPON_ADD_XP) };
                let cur_xp = unsafe { get_total_xp(new_harv) };
                let delta = if cur_xp.is_finite() { saved_scythe_xp - cur_xp } else { saved_scythe_xp };
                if delta > 0.0 {
                    unsafe { add_xp(new_harv, delta, 1) };
                    crate::log_line(&format!(
                        "Harvester XP restored: old={saved_scythe_xp:.1} cur={cur_xp:.1} added={delta:.1}"
                    ));
                }
                release_ref(new_harv);
            }
        }
        if replaced_scythe {
            Ok(format!("granted item: {item_class} (replaced Scythe)"))
        } else {
            Ok(format!("granted item: {item_class}"))
        }
    } else {
        Err(format!("Inventory::addItem rejected: {item_class}"))
    }
}

const RVA_PKG_LIST_SINGLETON: usize = 0x032D_4A90;
const RVA_PKG_INFO_BY_ID: usize = 0x00EB_C980;
const RVA_PKG_REQUEST: usize = 0x00EC_1FF0;

const TIER_0_POOL: &[&str] = &[
    "wicked_male/wicked_male",
    "wicked_female/wicked_female",
    "wicked_fat/wicked_fat",
    "undead/undead",
    "undead_common/undead_common",
    "fallen_dog/fallen_dog",
    "chainspiderbaby/chainspiderbaby",
];
const TIER_1_POOL: &[&str] = &[
    "wicked_male/wicked_male",
    "wicked_female/wicked_female",
    "wicked_fat/wicked_fat",
    "wicked_fat_ravenous/wicked_fat_ravenous",
    "undead/undead",
    "undead_plague/undead_plague",
    "fallen_dog/fallen_dog",
    "fallen_dog2/fallen_dog2",
    "canopy_spider/canopy_spider",
    "wraith_soldier/wraith_soldier",
    "locust_common/locust_common",
    "locust_ranged/locust_ranged",
    "angel_common/angel_common",
    "angel_light/angel_light",
];
const TIER_2_POOL: &[&str] = &[
    "wicked_fat_ravenous/wicked_fat_ravenous",
    "undead_plague/undead_plague",
    "undead_lord/undead_lord",
    "canopy_spider/canopy_spider",
    "wraith_soldier/wraith_soldier",
    "phantomguard_medium/phantomguard_medium",
    "locust_common/locust_common",
    "locust_ranged/locust_ranged",
    "angel_common/angel_common",
    "angel_light/angel_light",
    "angel_fallen/angel_fallen",
    "lasher/lasher",
];
const TIER_3_POOL: &[&str] = &[
    "undead_lord/undead_lord",
    "phantomguard_medium/phantomguard_medium",
    "angel_fallen/angel_fallen",
    "angel_light/angel_light",
    "angel_brute/angel_brute",
    "lasher/lasher",
    "locust_ranged/locust_ranged",
    "wraith_soldier/wraith_soldier",
    "wicked_k/wicked_k1",
];
const AMBUSH_POOL: &[&str] = &[
    "wicked_male/wicked_male",
    "wicked_female/wicked_female",
    "wicked_fat/wicked_fat",
    "wicked_fat_ravenous/wicked_fat_ravenous",
    "undead/undead",
    "undead_common/undead_common",
    "undead_plague/undead_plague",
    "undead_lord/undead_lord",
    "fallen_dog/fallen_dog",
    "fallen_dog2/fallen_dog2",
    "canopy_spider/canopy_spider",
    "chainspiderbaby/chainspiderbaby",
    "wraith_soldier/wraith_soldier",
    "phantomguard_medium/phantomguard_medium",
    "angel_common/angel_common",
    "angel_light/angel_light",
    "angel_fallen/angel_fallen",
    "angel_brute/angel_brute",
    "locust_common/locust_common",
    "locust_ranged/locust_ranged",
    "lasher/lasher",
];

fn pool_for_key(key: &str) -> Option<&'static [&'static str]> {
    if key.eq_ignore_ascii_case("random") {
        Some(AMBUSH_POOL)
    } else if key.eq_ignore_ascii_case("tier0") {
        Some(TIER_0_POOL)
    } else if key.eq_ignore_ascii_case("tier1") {
        Some(TIER_1_POOL)
    } else if key.eq_ignore_ascii_case("tier2") {
        Some(TIER_2_POOL)
    } else if key.eq_ignore_ascii_case("tier3") {
        Some(TIER_3_POOL)
    } else {
        None
    }
}

fn package_id_for_class(enemy_class: &str) -> Option<u32> {
    let pkg = enemy_class.split('/').next().unwrap_or(enemy_class).to_ascii_lowercase();
    match pkg.as_str() {
        "wicked_male" => Some(0x274C),
        "wicked_female" => Some(0x274B),
        "wicked_fat" => Some(0x274A),
        "wicked_fat_ravenous" => Some(0x29E5),
        "wicked_k" => Some(0x2AA6),
        "undead" => Some(0x2737),
        "undead_common" => Some(0x2738),
        "undead_plague" => Some(0x2739),
        "undead_lord" => Some(0x2A30),
        "fallen_dog" => Some(0x2A73),
        "fallen_dog2" => Some(0x2A74),
        "canopy_spider" => Some(0x28E2),
        "chainspiderbaby" => Some(0x2718),
        "wraith_soldier" => Some(0x2A86),
        "phantomguard_medium" => Some(0x272C),
        "angel_common" => Some(0x2A31),
        "angel_light" => Some(0x28CF),
        "angel_fallen" => Some(0x2A32),
        "angel_brute" => Some(0x2713),
        "locust_common" => Some(0x2994),
        "locust_ranged" => Some(0x2993),
        "lasher" => Some(0x29CF),
        _ => None,
    }
}

fn next_rng_u64(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}

fn read_pkg_state(base: usize, perm_id: u32) -> Option<(u32, usize)> {
    let slot = base.checked_add(RVA_PKG_LIST_SINGLETON)?;
    if !crate::is_readable_range(slot, 8) {
        return None;
    }
    let mgr = unsafe { std::ptr::read_unaligned(slot as *const usize) };
    if mgr == 0 || !crate::is_readable_range(mgr, 0x2F0) {
        return None;
    }
    type InfoByIdFn = unsafe extern "system" fn(usize, u32) -> usize;
    let info_by_id: InfoByIdFn = unsafe { std::mem::transmute(base + RVA_PKG_INFO_BY_ID) };
    let info = unsafe { info_by_id(mgr, perm_id) };
    if info == 0 || !crate::is_readable_range(info + 0x50, 0x10) {
        return None;
    }
    let st = unsafe { std::ptr::read_volatile((info + 0x50) as *const u32) };
    let pkg = unsafe { std::ptr::read_volatile((info + 0x58) as *const usize) };
    Some((st, pkg))
}

fn is_package_loaded(base: usize, perm_id: u32) -> bool {
    matches!(read_pkg_state(base, perm_id), Some((st, pkg)) if ((st >> 16) as u8) == 5 && pkg != 0)
}

pub fn spawn_ambush(base: usize, enemy_class: Option<&str>, count: Option<u32>, radius: Option<f32>) -> Result<String, String> {
    let _ = get_live_player(base).ok_or_else(|| "player not loaded in-game".to_string())?;
    let raw_cls = enemy_class
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("wicked_male/wicked_male");
    let n = count.unwrap_or(5).clamp(1, 50);
    let r = radius.unwrap_or(180.0);
    let safe_r = if r.is_finite() { r.clamp(100.0, 1500.0) } else { 180.0 };

    let chosen_spec: String = if let Some(pool) = pool_for_key(raw_cls) {
        let mut rng_state = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9_7F4A_7C15)
            | 1;
        let mut picks = Vec::with_capacity(n as usize);
        for _ in 0..n {
            let pick = pool[(next_rng_u64(&mut rng_state) as usize) % pool.len()];
            picks.push(pick);
        }
        picks.join(",")
    } else {
        raw_cls.to_string()
    };

    let mut missing: Vec<u32> = Vec::new();
    for part in chosen_spec.split(',') {
        let trimmed = part.trim();
        if let Some(pid) = package_id_for_class(trimmed) {
            if !missing.contains(&pid) && !is_package_loaded(base, pid) {
                missing.push(pid);
            }
        }
    }
    if !missing.is_empty() {
        let _ = crate::hooks::enqueue_op(crate::hooks::MainThreadOp::LoadPackages(missing.clone()));
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(5000);
        while std::time::Instant::now() < deadline {
            if missing.iter().all(|&pid| is_package_loaded(base, pid)) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
    }

    crate::hooks::enqueue_op(crate::hooks::MainThreadOp::SpawnAmbush {
        enemy_class: chosen_spec,
        count: n,
        radius: safe_r,
    })
}

pub fn auto_save(base: usize) -> Result<String, String> {
    let _ = get_live_player(base).ok_or_else(|| "player not loaded in-game".to_string())?;
    crate::hooks::enqueue_op(crate::hooks::MainThreadOp::AutoSave)
}

pub fn auto_save_on_main_thread(base: usize) -> Result<String, String> {
    let slot = base + RVA_SAVE_GAME_HELPER_SINGLETON;
    if !crate::is_readable_range(slot, 8) {
        return Err("SaveGameHelper slot unreadable".to_string());
    }
    let helper = unsafe { std::ptr::read_unaligned(slot as *const usize) };
    if helper == 0 || !crate::is_readable_range(helper, 0x70) {
        return Err("SaveGameHelper not initialized".to_string());
    }
    let disabled = unsafe { std::ptr::read_unaligned((helper + OFF_SAVE_DISABLED) as *const u8) };
    if disabled != 0 {
        return Err("saving currently disabled".to_string());
    }
    let queued = unsafe { std::ptr::read_unaligned((helper + OFF_SAVE_QUEUED) as *const u8) };
    if queued != 0 {
        return Ok("autosave already queued".to_string());
    }
    let is_idling: IsThreadIdlingFn = unsafe { std::mem::transmute(base + RVA_SAVE_IS_THREAD_IDLING) };
    if unsafe { is_idling(helper) } == 0 {
        return Err("save thread busy".to_string());
    }
    let do_auto_save: AutoSaveFn = unsafe { std::mem::transmute(base + RVA_SAVE_AUTO_SAVE) };
    unsafe { do_auto_save(helper) };
    Ok("autosave triggered".to_string())
}

pub fn spawn_ambush_on_main_thread(
    base: usize,
    player: usize,
    enemy_class: &str,
    count: u32,
    radius: f32,
) -> Result<String, String> {
    if base == 0 || player == 0 || !crate::is_readable_range(player, 0x30) {
        return Err("invalid player pointer".to_string());
    }
    let world = unsafe { std::ptr::read_unaligned((player + OFF_WO_WORLD) as *const usize) };
    if world == 0 {
        return Err("player world is null".to_string());
    }
    let reg_slot = base + RVA_CLASS_REGISTRY_SINGLETON;
    if !crate::is_readable_range(reg_slot, 8) {
        return Err("class registry slot unreadable".to_string());
    }
    let reg = unsafe { std::ptr::read_unaligned(reg_slot as *const usize) };
    if reg == 0 {
        return Err("class registry not initialized".to_string());
    }
    let p_vt = unsafe { std::ptr::read_unaligned(player as *const usize) };
    if !crate::is_readable_range(p_vt + 0x50, 8) {
        return Err("player vtable invalid".to_string());
    }
    let get_pos_ptr = unsafe { std::ptr::read_unaligned((p_vt + 0x50) as *const usize) };
    let get_pos: GetPosFn = unsafe { std::mem::transmute(get_pos_ptr) };
    let mut origin = [0.0f32; 3];
    unsafe { get_pos(player, &mut origin) };

    let hstr_ctor: HStringCtorFn = unsafe { std::mem::transmute(base + RVA_HSTRING_CTOR) };
    let hstr_dtor: HStringDtorFn = unsafe { std::mem::transmute(base + RVA_HSTRING_DTOR) };
    let class_for_name: ClassForNameFn = unsafe { std::mem::transmute(base + RVA_CLASS_FOR_NAME) };
    let set_pos: SetPosFn = unsafe { std::mem::transmute(base + RVA_WO_SET_POSITION) };
    let add_obj_to_world: AddObjectToWorldFn = unsafe { std::mem::transmute(base + RVA_WO_ADD_OBJECT_TO_WORLD) };
    let clone_layer: CloneLayerInfoFn = unsafe { std::mem::transmute(base + RVA_WO_CLONE_LAYER_INFO) };
    let set_target: SetTargetFn = unsafe { std::mem::transmute(base + RVA_MONSTER_SET_TARGET) };

    let resolve_class = |name: &str| -> usize {
        let Ok(cs) = std::ffi::CString::new(name) else {
            return 0;
        };
        let mut hname: u64 = 0;
        unsafe { hstr_ctor(&mut hname, cs.as_ptr() as *const u8, 1) };
        let c = unsafe { class_for_name(reg, &hname, 0, 0) };
        unsafe { hstr_dtor(&mut hname) };
        c
    };
    let mut rng_state = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9E37_79B9_7F4A_7C15)
        | 1;
    let is_mixed = enemy_class.contains(',') || pool_for_key(enemy_class).is_some();
    let requested_list: Vec<&str> = if let Some(pool) = pool_for_key(enemy_class) {
        (0..count)
            .map(|_| pool[(next_rng_u64(&mut rng_state) as usize) % pool.len()])
            .collect()
    } else if enemy_class.contains(',') {
        enemy_class.split(',').map(str::trim).filter(|s| !s.is_empty()).collect()
    } else {
        vec![enemy_class; count as usize]
    };

    let mut fallback_pool: Option<Vec<(&str, usize)>> = None;
    let mut resolve_with_fallback = |name: &str| -> Option<(&'static str, usize)> {
        let c = resolve_class(name);
        if c != 0 {
            let short = name.split('/').next().unwrap_or(name);
            let leaked_short: &'static str = match AMBUSH_POOL
                .iter()
                .chain(TIER_3_POOL.iter())
                .find(|&&p| p.eq_ignore_ascii_case(name))
            {
                Some(&p) => p.split('/').next().unwrap_or(p),
                None => {
                    let _ = short;
                    "enemy"
                }
            };
            return Some((leaked_short, c));
        }
        if !is_mixed {
            return None;
        }
        let fb = fallback_pool.get_or_insert_with(|| {
            AMBUSH_POOL
                .iter()
                .filter_map(|&cand| {
                    let cc = resolve_class(cand);
                    if cc != 0 {
                        Some((cand.split('/').next().unwrap_or(cand), cc))
                    } else {
                        None
                    }
                })
                .collect()
        });
        if fb.is_empty() {
            return None;
        }
        Some(fb[(next_rng_u64(&mut rng_state) as usize) % fb.len()])
    };

    let mut resolved_targets: Vec<(&str, usize)> = Vec::with_capacity(requested_list.len());
    for req_name in requested_list {
        if let Some(pair) = resolve_with_fallback(req_name) {
            resolved_targets.push(pair);
        }
    }
    if resolved_targets.is_empty() {
        return Err(format!("{enemy_class} is not loaded in this zone"));
    }

    let mut spawned = 0u32;
    let mut spawned_names: Vec<&str> = Vec::with_capacity(count as usize);
    let per_ring = 10u32;
    for i in 0..count {
        let (active_name, cls) = resolved_targets[(i as usize) % resolved_targets.len()];
        if cls == 0 || !crate::is_readable_range(cls, 8) {
            continue;
        }
        let cls_vt = unsafe { std::ptr::read_unaligned(cls as *const usize) };
        if !crate::is_readable_range(cls_vt + 6 * 8, 8) {
            continue;
        }
        let new_inst_ptr = unsafe { std::ptr::read_unaligned((cls_vt + 6 * 8) as *const usize) };
        if new_inst_ptr <= base || new_inst_ptr >= base.saturating_add(0x0600_0000) {
            continue;
        }
        let new_inst: NewInstanceFn = unsafe { std::mem::transmute(new_inst_ptr) };

        let ring = i / per_ring;
        let idx_in_ring = i % per_ring;
        let ring_count = (count - ring * per_ring).min(per_ring).max(1);
        let angle = std::f32::consts::TAU * (idx_in_ring as f32) / (ring_count as f32);
        let dist = radius + (ring as f32) * 120.0;
        let x = origin[0] + dist * angle.cos();
        let y = origin[1] + dist * angle.sin();
        let z = origin[2] + 5.0;

        let mut obj_ref: usize = 0;
        unsafe { new_inst(cls, &mut obj_ref) };
        if obj_ref == 0 {
            continue;
        }
        unsafe {
            clone_layer(obj_ref, player);
            set_pos(obj_ref, x, y, z);
            add_obj_to_world(obj_ref, world);
            set_pos(obj_ref, x, y, z);
            if crate::is_readable_range(obj_ref + 0x668, 8)
                && std::ptr::read_unaligned((obj_ref + 0x668) as *const u64) == 0
            {
                set_target(obj_ref, player);
            }
        }
        spawned_names.push(active_name);
        spawned += 1;
    }
    if spawned == 0 {
        Err(format!("failed to spawn any {enemy_class}"))
    } else if is_mixed {
        Ok(format!("spawned {spawned}/{count} mixed: {}", spawned_names.join(", ")))
    } else {
        Ok(format!("spawned {spawned}/{count} {enemy_class}"))
    }
}

pub fn stats_snapshot(base: usize) -> (bool, f32, u32, u32, u32) {
    let (in_game, souls) = match read_souls(base) {
        Some(s) => (true, s),
        None => (false, 0.0),
    };
    let kills = crate::hooks::KILLS_TOTAL.load(Ordering::Acquire);
    let chests = crate::hooks::CHESTS_TOTAL.load(Ordering::Acquire);
    let artifacts = crate::hooks::ARTIFACTS_TOTAL.load(Ordering::Acquire);
    (in_game, souls, kills, chests, artifacts)
}

pub fn request_package_load(base: usize, perm_id: u32) -> Result<String, String> {
    if base == 0 || !crate::hooks::is_installed() {
        return Err("core hooks not installed".to_string());
    }
    crate::hooks::enqueue_op(crate::hooks::MainThreadOp::LoadPackage(perm_id))
}

pub fn request_package_load_on_main_thread(base: usize, perm_id: u32) -> Result<String, String> {
    request_packages_on_main_thread(base, &[perm_id])
}

pub fn request_packages_on_main_thread(base: usize, perm_ids: &[u32]) -> Result<String, String> {
    #[repr(C)]
    struct DynArrayU32 {
        data: *mut u32,
        size: i32,
        capacity: i32,
    }
    type InfoByIdFn = unsafe extern "system" fn(usize, u32) -> usize;
    type RequestPackagesFn = unsafe extern "system" fn(usize, *mut usize, *const DynArrayU32, u8, usize) -> *mut usize;

    static PINNED_HANDLES: std::sync::OnceLock<std::sync::Mutex<Vec<usize>>> = std::sync::OnceLock::new();

    let slot = base + RVA_PKG_LIST_SINGLETON;
    if !crate::is_readable_range(slot, 8) {
        return Err("pkg_list slot unreadable".to_string());
    }
    let mgr = unsafe { std::ptr::read_unaligned(slot as *const usize) };
    if mgr == 0 || !crate::is_readable_range(mgr, 0x2F0) {
        return Err(format!("pkg_list mgr=0x{mgr:X} not ready"));
    }
    let initialized = unsafe { std::ptr::read_unaligned((mgr + 0x2ED) as *const u8) };
    if initialized == 0 {
        return Err("pkg_list manager not initialized yet".to_string());
    }
    let info_by_id: InfoByIdFn = unsafe { std::mem::transmute(base + RVA_PKG_INFO_BY_ID) };
    let mut to_request: Vec<u32> = Vec::with_capacity(perm_ids.len());
    for &pid in perm_ids {
        let info = unsafe { info_by_id(mgr, pid) };
        if info == 0 || !crate::is_readable_range(info + 0x50, 0x20) {
            continue;
        }
        let st = unsafe { std::ptr::read_unaligned((info + 0x50) as *const u32) };
        let pkg = unsafe { std::ptr::read_unaligned((info + 0x58) as *const usize) };
        if ((st >> 16) as u8) == 5 && pkg != 0 {
            continue;
        }
        if !to_request.contains(&pid) {
            to_request.push(pid);
        }
    }
    if to_request.is_empty() {
        return Ok("all requested packages already loaded".to_string());
    }
    let request_packages: RequestPackagesFn = unsafe { std::mem::transmute(base + RVA_PKG_REQUEST) };
    let ids = DynArrayU32 {
        data: to_request.as_mut_ptr(),
        size: to_request.len() as i32,
        capacity: 0,
    };
    let mut handle: usize = 0;
    unsafe { request_packages(mgr, &mut handle, &ids, 1, 0) };
    if handle != 0 {
        if let Ok(mut list) = PINNED_HANDLES.get_or_init(|| std::sync::Mutex::new(Vec::new())).lock() {
            list.push(handle);
        }
    }
    let list_hex: Vec<String> = to_request.iter().map(|id| format!("0x{id:X}")).collect();
    Ok(format!("requested {} package(s): {} (handle=0x{handle:X})", to_request.len(), list_hex.join(", ")))
}

pub fn probe_packages() -> String {
    let base = unsafe {
        extern "system" {
            fn GetModuleHandleW(lp_module_name: *const u16) -> usize;
        }
        GetModuleHandleW(std::ptr::null())
    };
    let slot = base + RVA_PKG_LIST_SINGLETON;
    if !crate::is_readable_range(slot, 8) {
        return "pkg_list slot unreadable".to_string();
    }
    let mgr = unsafe { std::ptr::read_unaligned(slot as *const usize) };
    if mgr == 0 || !crate::is_readable_range(mgr, 0x2F0) {
        return format!("pkg_list mgr=0x{mgr:X} not ready");
    }
    let list_ptr = unsafe { std::ptr::read_unaligned(mgr as *const usize) };
    let count = if list_ptr != 0 && crate::is_readable_range(list_ptr + 0x18, 4) {
        unsafe { std::ptr::read_unaligned((list_ptr + 0x18) as *const i32) }
    } else {
        -1
    };
    let init = unsafe { std::ptr::read_unaligned((mgr + 0x2ED) as *const u8) };
    type InfoByIdFn = unsafe extern "system" fn(usize, u32) -> usize;
    let info_by_id: InfoByIdFn = unsafe { std::mem::transmute(base + RVA_PKG_INFO_BY_ID) };
    const TARGETS: &[(&str, u32)] = &[
        ("wicked_male", 0x274C),
        ("wicked_fat", 0x274A),
        ("fallen_dog_common", 0x2A80),
        ("Fallen_Dog", 0x2A73),
        ("angel_brute", 0x2713),
        ("phantomGuard_Medium", 0x272C),
        ("Wicked_K", 0x2AA6),
    ];
    let mut parts = Vec::new();
    for &(name, pid) in TARGETS {
        let info = unsafe { info_by_id(mgr, pid) };
        if info != 0 && crate::is_readable_range(info + 0x50, 0x20) {
            let st = unsafe { std::ptr::read_unaligned((info + 0x50) as *const u32) };
            let pkg = unsafe { std::ptr::read_unaligned((info + 0x58) as *const usize) };
            let deps = unsafe { std::ptr::read_unaligned((info + 0x68) as *const i32) };
            parts.push(format!("{name}(0x{pid:X}):st=0x{st:X},pkg=0x{pkg:X},deps={deps}"));
        } else {
            parts.push(format!("{name}(0x{pid:X}):info=0x{info:X}"));
        }
    }
    let s = crate::hooks::streamer_ptr();
    format!("streamer=0x{s:X} mgr=0x{mgr:X} init={init} count={count} | {}", parts.join(" | "))
}
