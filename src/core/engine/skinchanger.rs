//! In-game weapon skinchanger.
//!
//! Write order mirrors working external CS2 skinchangers:
//!   1. `m_bInitialized = false` and `m_bRestoreCustomMaterialAfterPrecache = false`
//!      BEFORE the fallback values (CS2 skips fallback fields when initialized is true);
//!   2. fallback paint kit / seed / wear / stat-trak, owner XUIDs, item ID, account ID
//!      and quality;
//!   3. a `CEconItemAttribute` list with Paint (6), Pattern (7) and Wear (8), plus
//!      the weapon's mesh group mask when the selected skin changes.
//!
//! Knife models are swapped by writing `m_iItemDefinitionIndex`, `m_nSubclassID` and
//! calling `CBaseModelEntity::SetModel` with the target knife's world model path.
//! Skin regeneration (`ApplyEconCustomization` + `RegenerateWeaponSkin`) is invoked
//! through `CreateRemoteThread` so the client rebuilds the composite material.
//!
//! Requires a process handle opened with `PROCESS_VM_WRITE` and `PROCESS_VM_OPERATION`.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use tracing::{debug, info, warn};

use crate::config::SkinConfig;
use crate::core::engine::cache::Snapshot;
use crate::core::memory::Process;
use crate::core::offsets;

/// Re-apply at roughly 60 Hz: CS2 resets fallback fields between frames.
const REAPPLY_INTERVAL: Duration = Duration::from_millis(16);
const MAX_INVENTORY_WEAPONS: usize = 64;

/// Offset from a weapon entity to its `C_EconItemView`.
const ITEM_VIEW_BASE: usize = offsets::pawn::m_AttributeManager + offsets::pawn::m_Item;
/// Offset from the item view to the embedded `C_UtlVectorEmbeddedNetworkVar<CEconItemAttribute>`.
const ATTRIBUTE_VECTOR_OFFSET: usize = offsets::econ::m_AttributeList + offsets::econ::m_Attributes;

/// `CEconItemAttribute` size and field offsets (Source 2 client schema).
const ATTRIBUTE_SIZE: usize = 0x48;
const ATTRIBUTE_DEF_OFFSET: usize = 0x30;
const ATTRIBUTE_VALUE_OFFSET: usize = 0x34;
const ATTRIBUTE_INIT_VALUE_OFFSET: usize = 0x38;
/// `CEconItemAttribute` vtable pointer slot.
const ATTRIBUTE_VTABLE_OFFSET: usize = 0x0;

/// `CUtlVector<CEconItemAttribute>` layout relative to the vector base.
const UTL_SIZE_OFFSET: usize = 0x0;
const UTL_MEMORY_OFFSET: usize = 0x8;
const UTL_ALLOC_OFFSET: usize = 0x10;

const ATTRIBUTE_DEF_PAINT: u16 = 6;
const ATTRIBUTE_DEF_PATTERN: u16 = 7;
const ATTRIBUTE_DEF_WEAR: u16 = 8;

/// Number of attributes written for a weapon.
const ATTRIBUTE_COUNT: usize = 3;

/// Entity quality used for custom/fallback items.
const QUALITY_CUSTOM: i32 = 5;
/// Default mesh group for modern weapon models.
const MESH_GROUP_DEFAULT: u64 = 1;

/// Stock knife definition indices.
const KNIFE_DEFAULT_T: i16 = 42;
const KNIFE_DEFAULT_CT: i16 = 59;
/// First knife definition index of the upgradeable knife range.
const KNIFE_RANGE_START: i16 = 500;
const KNIFE_RANGE_END: i16 = 526;

struct KnifeModel {
    def_index: i16,
    model_path: &'static str,
}

const KNIFE_MODELS: &[KnifeModel] = &[
    KnifeModel { def_index: 41, model_path: "weapons/models/knife/knife_default_t/weapon_knife_default_t.vmdl" },
    KnifeModel { def_index: 42, model_path: "weapons/models/knife/knife_default_ct/weapon_knife_default_ct.vmdl" },
    KnifeModel { def_index: 59, model_path: "weapons/models/knife/knife_default_t/weapon_knife_default_t.vmdl" },
    KnifeModel { def_index: 500, model_path: "weapons/models/knife/knife_bayonet/weapon_knife_bayonet.vmdl" },
    KnifeModel { def_index: 503, model_path: "weapons/models/knife/knife_css/weapon_knife_css.vmdl" },
    KnifeModel { def_index: 505, model_path: "weapons/models/knife/knife_flip/weapon_knife_flip.vmdl" },
    KnifeModel { def_index: 506, model_path: "weapons/models/knife/knife_gut/weapon_knife_gut.vmdl" },
    KnifeModel { def_index: 507, model_path: "weapons/models/knife/knife_karambit/weapon_knife_karambit.vmdl" },
    KnifeModel { def_index: 508, model_path: "weapons/models/knife/knife_m9/weapon_knife_m9.vmdl" },
    KnifeModel { def_index: 509, model_path: "weapons/models/knife/knife_tactical/weapon_knife_tactical.vmdl" },
    KnifeModel { def_index: 512, model_path: "weapons/models/knife/knife_falchion/weapon_knife_falchion.vmdl" },
    KnifeModel { def_index: 514, model_path: "weapons/models/knife/knife_bowie/weapon_knife_bowie.vmdl" },
    KnifeModel { def_index: 515, model_path: "weapons/models/knife/knife_butterfly/weapon_knife_butterfly.vmdl" },
    KnifeModel { def_index: 516, model_path: "weapons/models/knife/knife_push/weapon_knife_push.vmdl" },
    KnifeModel { def_index: 517, model_path: "weapons/models/knife/knife_cord/weapon_knife_cord.vmdl" },
    KnifeModel { def_index: 518, model_path: "weapons/models/knife/knife_canis/weapon_knife_canis.vmdl" },
    KnifeModel { def_index: 519, model_path: "weapons/models/knife/knife_ursus/weapon_knife_ursus.vmdl" },
    KnifeModel { def_index: 520, model_path: "weapons/models/knife/knife_navaja/weapon_knife_navaja.vmdl" },
    KnifeModel { def_index: 521, model_path: "weapons/models/knife/knife_outdoor/weapon_knife_outdoor.vmdl" },
    KnifeModel { def_index: 522, model_path: "weapons/models/knife/knife_stiletto/weapon_knife_stiletto.vmdl" },
    KnifeModel { def_index: 523, model_path: "weapons/models/knife/knife_talon/weapon_knife_talon.vmdl" },
    KnifeModel { def_index: 525, model_path: "weapons/models/knife/knife_skeleton/weapon_knife_skeleton.vmdl" },
    KnifeModel { def_index: 526, model_path: "weapons/models/knife/knife_kukri/weapon_knife_kukri.vmdl" },
];

fn is_knife_def(def: i16) -> bool {
    def == 41 || def == KNIFE_DEFAULT_T || def == KNIFE_DEFAULT_CT || (KNIFE_RANGE_START..=KNIFE_RANGE_END).contains(&def)
}

fn knife_model_for_def(def: i16) -> Option<&'static KnifeModel> {
    KNIFE_MODELS.iter().find(|k| k.def_index == def)
}

/// MurmurHash2 (lowercase variant) used for `m_nSubclassID` model hashes.
fn murmur_hash2(data: &[u8], seed: u32) -> u32 {
    const M: u32 = 0x5BD1_E995;
    const R: u32 = 24;
    let len = data.len() as u32;
    let mut h = seed ^ len;
    let mut i = 0usize;
    while i + 4 <= data.len() {
        let mut k = u32::from_le_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]);
        k = k.wrapping_mul(M);
        k ^= k >> R;
        k = k.wrapping_mul(M);
        h = h.wrapping_mul(M);
        h ^= k;
        i += 4;
    }
    let remaining = data.len() - i;
    if remaining >= 3 {
        h ^= (data[i + 2] as u32) << 16;
    }
    if remaining >= 2 {
        h ^= (data[i + 1] as u32) << 8;
    }
    if remaining >= 1 {
        h ^= data[i] as u32;
        h = h.wrapping_mul(M);
    }
    h ^= h >> 13;
    h = h.wrapping_mul(M);
    h ^= h >> 15;
    h
}

/// Per-weapon runtime state.
#[derive(Debug, Default, Clone, Copy)]
struct WeaponState {
    /// Attribute vector the game owned before we touched it.
    original_vector: (u32, usize, u32),
    /// Buffer we allocated for our own attribute array.
    own_buffer: usize,
    /// Original knife definition index, restored on clear.
    original_def: i16,
    /// Knife definition index currently applied to this weapon.
    applied_def: i16,
    /// Model path buffer allocated inside the target process.
    model_path: usize,
}

#[derive(Debug, Default)]
pub struct SkinChanger {
    last_apply: Option<Instant>,
    signatures: HashMap<usize, u64>,
    states: HashMap<usize, WeaponState>,
    account_id: Option<u32>,
    attribute_vtable: Option<usize>,
    client_base: usize,
    logged_missing_weapons: bool,
    logged_no_assigned: bool,
    logged_no_offsets: bool,
}

impl SkinChanger {
    pub fn new() -> Self {
        Self::default()
    }

    /// Re-applies configured paint kits to the local player's weapons.
    pub fn tick(
        &mut self,
        process: &Process,
        snapshot: &Snapshot,
        skins: &SkinConfig,
        entity_list: usize,
        client_base: usize,
    ) {
        self.client_base = client_base;
        if !skins.changer_enabled {
            self.clear_all(process);
            return;
        }
        if skins.changer_paint_kits.is_empty() {
            self.signatures.clear();
            if !self.logged_no_assigned {
                self.logged_no_assigned = true;
                info!("Skinchanger: enabled but no skins assigned (select a skin and press Apply)");
            }
            return;
        }
        self.logged_no_assigned = false;

        let now = Instant::now();
        if let Some(last) = self.last_apply {
            if now.duration_since(last) < REAPPLY_INTERVAL {
                return;
            }
        }
        self.last_apply = Some(now);

        let mut weapons = [0usize; MAX_INVENTORY_WEAPONS];
        let mut count = 0usize;

        if snapshot.local.pawn != 0 && entity_list != 0 {
            let services = process
                .read_ptr(snapshot.local.pawn + offsets::pawn::m_pWeaponServices)
                .unwrap_or(0);
            if services != 0 {
                let len = process
                    .read_pod::<u32>(services + offsets::pawn::m_hMyWeapons)
                    .unwrap_or(0) as usize;
                let data = process
                    .read_ptr(services + offsets::pawn::m_hMyWeaponsData)
                    .unwrap_or(0);
                if data != 0 && len > 0 {
                    for slot in 0..len.min(MAX_INVENTORY_WEAPONS) {
                        let Some(handle) = process.read_pod::<u32>(data + slot * 4) else {
                            break;
                        };
                        if let Some(weapon) = resolve_entity(process, entity_list, handle) {
                            if count < weapons.len() && !weapons[..count].contains(&weapon) {
                                weapons[count] = weapon;
                                count += 1;
                            }
                        }
                    }
                }
            }
        }

        let active = snapshot.local.weapon.entity;
        if active != 0 && count < weapons.len() && !weapons[..count].contains(&active) {
            weapons[count] = active;
            count += 1;
        }

        if count == 0 {
            if !self.logged_missing_weapons {
                self.logged_missing_weapons = true;
                info!(
                    "Skinchanger: no local weapons found (pawn={:#x}, entity_list={:#x})",
                    snapshot.local.pawn, entity_list
                );
            }
        } else {
            self.logged_missing_weapons = false;
        }

        self.resolve_attribute_vtable(process, &weapons[..count]);

        for &weapon in &weapons[..count] {
            self.apply_weapon(process, weapon, skins);
        }
    }

    /// Resolves the `CEconItemAttribute` vtable from the game's own attribute arrays.
    /// The game iterates attributes virtually, so a zero vtable can crash or be ignored.
    fn resolve_attribute_vtable(&mut self, process: &Process, weapons: &[usize]) {
        if self.attribute_vtable.is_some() {
            return;
        }
        for &weapon in weapons {
            let vector = weapon + ITEM_VIEW_BASE + ATTRIBUTE_VECTOR_OFFSET;
            let data_ptr = process
                .read_ptr(vector + UTL_MEMORY_OFFSET)
                .unwrap_or(0);
            if data_ptr == 0 {
                continue;
            }
            let vt = process.read_ptr(data_ptr).unwrap_or(0);
            if vt != 0 {
                self.attribute_vtable = Some(vt);
                debug!("Skinchanger: resolved attribute vtable at {vt:#x}");
                return;
            }
        }
    }

    fn apply_weapon(&mut self, process: &Process, weapon: usize, skins: &SkinConfig) {
        let item_view = weapon + ITEM_VIEW_BASE;

        let item_index = process
            .read_pod::<i16>(item_view + offsets::pawn::m_iItemDefinitionIndex)
            .unwrap_or(0);
        if item_index == 0 {
            return;
        }

        let (target_def, paint_kit) = self.resolve_target(skins, item_index);
        if paint_kit == 0 {
            if self.signatures.remove(&weapon).is_some() {
                self.clear_weapon(process, weapon, item_view);
            }
            return;
        }

        let existing_account = process
            .read_pod::<u32>(item_view + offsets::econ::m_iAccountID)
            .unwrap_or(0);
        if existing_account != 0 {
            self.account_id = Some(existing_account);
        }
        let account_id = self.account_id.unwrap_or(existing_account);

        let seed = skins.changer_seed.min(1000);
        let wear = skins.changer_wear.clamp(0.0001, 1.0);
        let signature = skin_signature(paint_kit, seed, wear) ^ (target_def as u64) << 32;
        let changed = self
            .signatures
            .get(&weapon)
            .map_or(true, |current| *current != signature);

        // CRITICAL: CS2 checks m_bInitialized BEFORE reading fallback fields.
        // It must be cleared before writing the fallback values.
        process.write_pod::<u8>(item_view + offsets::econ::m_bInitialized, &0);
        process.write_pod::<u8>(
            item_view + offsets::econ::m_bRestoreCustomMaterialAfterPrecache,
            &0,
        );
        process.write_pod::<u8>(item_view + offsets::econ::m_bAttributesInitialized, &1);
        process.write_pod::<u8>(item_view + offsets::econ::m_bInitializedTags, &0);

        let mut ok = true;
        ok &= process.write_pod::<u32>(weapon + offsets::econ::m_nFallbackPaintKit, &paint_kit);
        ok &= process.write_pod::<f32>(weapon + offsets::econ::m_flFallbackWear, &wear);
        ok &= process.write_pod::<u32>(weapon + offsets::econ::m_nFallbackSeed, &seed);
        ok &= process.write_pod::<u32>(weapon + offsets::econ::m_nFallbackStatTrak, &u32::MAX);
        ok &= process.write_pod::<u32>(weapon + offsets::econ::m_OriginalOwnerXuidLow, &0);
        ok &= process.write_pod::<u32>(weapon + offsets::econ::m_OriginalOwnerXuidHigh, &0);

        ok &= process.write_pod::<u64>(item_view + offsets::econ::m_iItemID, &u64::MAX);
        ok &= process.write_pod::<u32>(item_view + offsets::econ::m_iItemIDHigh, &u32::MAX);
        ok &= process.write_pod::<u32>(item_view + offsets::econ::m_iItemIDLow, &0);
        ok &= process.write_pod::<u32>(item_view + offsets::econ::m_iAccountID, &account_id);
        ok &= process.write_pod::<i32>(item_view + offsets::econ::m_iEntityQuality, &QUALITY_CUSTOM);

        if target_def != item_index {
            ok &= self.apply_knife_model(process, weapon, item_view, target_def);
        }

        let vtable = self.attribute_vtable.unwrap_or(0);
        ok &= self.write_attributes(process, item_view, paint_kit, seed, wear, vtable);
        apply_mesh_mask(process, weapon, MESH_GROUP_DEFAULT);

        if changed {
            self.signatures.insert(weapon, signature);
            info!(
                "Skinchanger: applied paint kit {paint_kit} to weapon {item_index} at {weapon:#x} (write_ok={ok})"
            );
            self.invoke_regen(process, weapon, item_view);
        }

        if !ok {
            debug!("Skinchanger write failed for weapon {item_index} at {weapon:#x}");
        }
    }

    /// Resolves the definition index and paint kit to apply for a weapon.
    ///
    /// A stock knife (42/59) has no entry in the skin map by default: the user picks the
    /// target knife by its definition index (e.g. 515 for the Butterfly Knife), so the
    /// map key is the target knife, not the currently held one.
    fn resolve_target(&self, skins: &SkinConfig, item_index: i16) -> (i16, u32) {
        if let Some(&kit) = skins.changer_paint_kits.get(&item_index) {
            if kit > 0 {
                return (item_index, kit);
            }
        }

        if is_knife_def(item_index) {
            let mut candidates: Vec<(i16, u32)> = skins
                .changer_paint_kits
                .iter()
                .filter(|(&def, &kit)| kit > 0 && is_knife_def(def) && def != item_index)
                .map(|(&def, &kit)| (def, kit))
                .collect();
            candidates.sort_by_key(|&(def, _)| def);
            if let Some(&(def, kit)) = candidates.first() {
                return (def, kit);
            }
        }

        (item_index, 0)
    }

    fn apply_knife_model(
        &mut self,
        process: &Process,
        weapon: usize,
        item_view: usize,
        target_def: i16,
    ) -> bool {
        let Some(knife) = knife_model_for_def(target_def) else {
            warn!("Skinchanger: unknown knife def index {target_def}");
            return false;
        };

        {
            let state = self.states.entry(item_view).or_default();
            if state.original_def == 0 {
                state.original_def = process
                    .read_pod::<i16>(item_view + offsets::pawn::m_iItemDefinitionIndex)
                    .unwrap_or(target_def);
            }

            if state.applied_def == target_def {
                return true;
            }
            state.applied_def = target_def;
        }

        let mut ok = true;
        ok &= process.write_pod::<i16>(
            item_view + offsets::pawn::m_iItemDefinitionIndex,
            &target_def,
        );

        let subclass_hash = murmur_hash2(knife.model_path.as_bytes(), 0);
        ok &= process.write_pod::<u32>(
            weapon + offsets::pawn::m_nSubclassID,
            &subclass_hash,
        );

        let model_path_ptr = self.ensure_model_path(process, item_view, knife.model_path);
        if model_path_ptr == 0 {
            return false;
        }

        let set_model_addr = self.resolve_function(offsets::dynamic().map_or(0, |o| o.set_model));
        if set_model_addr != 0 {
            if process.call_remote(set_model_addr, weapon, model_path_ptr).is_none() {
                debug!("Skinchanger: SetModel call failed for knife {target_def}");
            }
        } else {
            debug!("Skinchanger: SetModel address unavailable, skipping model swap");
        }

        ok
    }

    /// Allocates the model path string inside the target process (cached per weapon).
    ///
    /// The buffer is reused across knife changes, but the string is rewritten so the
    /// remote pointer always matches the currently applied model.
    fn ensure_model_path(&mut self, process: &Process, item_view: usize, path: &str) -> usize {
        let bytes = path.as_bytes();
        {
            let state = self.states.entry(item_view).or_default();
            if state.model_path != 0 {
                if process.write_raw(state.model_path, bytes)
                    && process.write_pod::<u8>(state.model_path + bytes.len(), &0)
                {
                    return state.model_path;
                }
                process.free(state.model_path);
                state.model_path = 0;
            }
        }

        let Some(ptr) = process.alloc(bytes.len() + 1) else {
            return 0;
        };
        if !process.write_raw(ptr, bytes) {
            process.free(ptr);
            return 0;
        }
        process.write_pod::<u8>(ptr + bytes.len(), &0);
        self.states.entry(item_view).or_default().model_path = ptr;
        ptr
    }

    /// Converts a client.dll RVA into an absolute address inside the target process.
    fn resolve_function(&self, rva: usize) -> usize {
        if rva == 0 || self.client_base == 0 {
            return 0;
        }
        self.client_base + rva
    }

    /// Invokes the client-side skin regeneration routines for a weapon.
    ///
    /// `ApplyEconCustomization` and `RegenerateWeaponSkin` read the SOC data without a
    /// null check, so `m_bDisallowSOC` is cleared for the duration of the calls.
    fn invoke_regen(&mut self, process: &Process, weapon: usize, item_view: usize) {
        let Some(dyn_offsets) = offsets::dynamic() else {
            if !self.logged_no_offsets {
                self.logged_no_offsets = true;
                warn!("Skinchanger: dynamic offsets not available, skipping regen calls");
            }
            return;
        };

        if dyn_offsets.apply_econ_customization == 0
            && dyn_offsets.regenerate_weapon_skin == 0
        {
            if !self.logged_no_offsets {
                self.logged_no_offsets = true;
                warn!("Skinchanger: regeneration functions not resolved, skins will not render");
            }
            return;
        }

        process.write_pod::<u8>(item_view + offsets::econ::m_bDisallowSOC, &0);

        if dyn_offsets.apply_econ_customization != 0 {
            let addr = self.resolve_function(dyn_offsets.apply_econ_customization);
            let _ = process.call_remote(addr, weapon, 1);
        }

        if dyn_offsets.regenerate_weapon_skin != 0 {
            let addr = self.resolve_function(dyn_offsets.regenerate_weapon_skin);
            let composite_owner = weapon + offsets::econ::k_composite_owner;
            let _ = process.call_remote(addr, composite_owner, 1);
        }

        process.write_pod::<u8>(item_view + offsets::econ::m_bDisallowSOC, &1);

        info!("Skinchanger: regen invoked for weapon at {weapon:#x}");
    }

    /// Writes the `CEconItemAttribute` array and points the item view at it.
    ///
    /// The game's own array is kept for restore; the vector layout is
    /// `size@0, pad@4, memory@8, alloc@0x10`. Our own array is allocated in the target
    /// process and swapped in, so the game never reads a partially written array.
    fn write_attributes(
        &mut self,
        process: &Process,
        item_view: usize,
        paint_kit: u32,
        seed: u32,
        wear: f32,
        vtable: usize,
    ) -> bool {
        let vector = item_view + ATTRIBUTE_VECTOR_OFFSET;

        let current_size = process
            .read_pod::<u32>(vector + UTL_SIZE_OFFSET)
            .unwrap_or(0);
        let current_mem = process
            .read_ptr(vector + UTL_MEMORY_OFFSET)
            .unwrap_or(0);
        let current_alloc = process
            .read_pod::<u32>(vector + UTL_ALLOC_OFFSET)
            .unwrap_or(0);

        {
            let state = self.states.entry(item_view).or_default();
            if state.own_buffer == 0 {
                state.original_vector = (current_size, current_mem, current_alloc);
            } else if current_mem != state.own_buffer {
                // The game re-initialised the list and owns its array again: the
                // current values become the new restore point, our buffer is stale.
                state.original_vector = (current_size, current_mem, current_alloc);
                process.free(state.own_buffer);
                state.own_buffer = 0;
            }
        }

        let mut buf = vec![0u8; ATTRIBUTE_SIZE * ATTRIBUTE_COUNT];
        if vtable != 0 {
            for i in 0..ATTRIBUTE_COUNT {
                let base = i * ATTRIBUTE_SIZE;
                buf[base + ATTRIBUTE_VTABLE_OFFSET..base + ATTRIBUTE_VTABLE_OFFSET + 8]
                    .copy_from_slice(&(vtable as u64).to_le_bytes());
            }
        }

        let entries: [(u16, f32); ATTRIBUTE_COUNT] = [
            (ATTRIBUTE_DEF_PAINT, paint_kit as f32),
            (ATTRIBUTE_DEF_PATTERN, seed as f32),
            (ATTRIBUTE_DEF_WEAR, wear),
        ];
        for (i, (def, value)) in entries.iter().enumerate() {
            let base = i * ATTRIBUTE_SIZE;
            buf[base + ATTRIBUTE_DEF_OFFSET..base + ATTRIBUTE_DEF_OFFSET + 2]
                .copy_from_slice(&def.to_le_bytes());
            buf[base + ATTRIBUTE_VALUE_OFFSET..base + ATTRIBUTE_VALUE_OFFSET + 4]
                .copy_from_slice(&value.to_le_bytes());
            buf[base + ATTRIBUTE_INIT_VALUE_OFFSET..base + ATTRIBUTE_INIT_VALUE_OFFSET + 4]
                .copy_from_slice(&value.to_le_bytes());
        }

        let buffer = {
            let state = self.states.entry(item_view).or_default();
            if state.own_buffer == 0 {
                let allocated = process.alloc(ATTRIBUTE_SIZE * ATTRIBUTE_COUNT).unwrap_or(0);
                if allocated == 0 {
                    return false;
                }
                self.states.entry(item_view).or_default().own_buffer = allocated;
                allocated
            } else {
                state.own_buffer
            }
        };

        if !process.write_raw(buffer, &buf) {
            return false;
        }

        let mut ok = process.write_pod::<u32>(vector + UTL_SIZE_OFFSET, &(ATTRIBUTE_COUNT as u32));
        ok &= process.write_pod::<usize>(vector + UTL_MEMORY_OFFSET, &buffer);
        ok &= process.write_pod::<u32>(vector + UTL_ALLOC_OFFSET, &(ATTRIBUTE_COUNT as u32));
        ok
    }

    /// Restores the weapon to its stock state.
    fn clear_weapon(&mut self, process: &Process, weapon: usize, item_view: usize) {
        let vector = item_view + ATTRIBUTE_VECTOR_OFFSET;

        let Some(state) = self.states.remove(&item_view) else {
            return;
        };

        if state.own_buffer != 0 {
            let current_mem = process
                .read_ptr(vector + UTL_MEMORY_OFFSET)
                .unwrap_or(0);
            if current_mem == state.own_buffer {
                process.write_pod::<u32>(vector + UTL_SIZE_OFFSET, &state.original_vector.0);
                process.write_pod::<usize>(
                    vector + UTL_MEMORY_OFFSET,
                    &state.original_vector.1,
                );
                process.write_pod::<u32>(
                    vector + UTL_ALLOC_OFFSET,
                    &state.original_vector.2,
                );
            }
            process.free(state.own_buffer);
        }

        if state.applied_def != 0 && state.applied_def != state.original_def && state.original_def != 0 {
            process.write_pod::<i16>(
                item_view + offsets::pawn::m_iItemDefinitionIndex,
                &state.original_def,
            );

            if let Some(stock_knife) = knife_model_for_def(state.original_def) {
                let stock_hash = murmur_hash2(stock_knife.model_path.as_bytes(), 0);
                process.write_pod::<u32>(weapon + offsets::pawn::m_nSubclassID, &stock_hash);

                if state.model_path != 0 {
                    let _ = process.write_raw(state.model_path, stock_knife.model_path.as_bytes());
                    let _ = process.write_pod::<u8>(
                        state.model_path + stock_knife.model_path.len(),
                        &0,
                    );
                    let set_model_addr =
                        self.resolve_function(offsets::dynamic().map_or(0, |o| o.set_model));
                    if set_model_addr != 0 {
                        process.call_remote(set_model_addr, weapon, state.model_path);
                    }
                }
            }
        }

        if state.model_path != 0 {
            process.free(state.model_path);
        }

        process.write_pod::<u8>(item_view + offsets::econ::m_bInitialized, &1);
        process.write_pod::<u8>(
            item_view + offsets::econ::m_bRestoreCustomMaterialAfterPrecache,
            &1,
        );
    }

    /// Restores every tracked weapon and releases all remote allocations.
    fn clear_all(&mut self, process: &Process) {
        if self.signatures.is_empty() && self.states.is_empty() {
            return;
        }
        let item_views: Vec<usize> = self.states.keys().copied().collect();
        for item_view in item_views {
            let weapon = item_view - ITEM_VIEW_BASE;
            self.clear_weapon(process, weapon, item_view);
        }
        self.signatures.clear();
        self.states.clear();
    }
}

fn resolve_entity(process: &Process, entity_list: usize, handle: u32) -> Option<usize> {
    if handle == 0 || handle == 0xFFFF_FFFF {
        return None;
    }
    let index = (handle & 0x7FFF) as usize;
    if index == 0 {
        return None;
    }
    let list_entry = process.read_ptr(entity_list + 0x8 * (index >> 9) + 0x10)?;
    if list_entry == 0 {
        return None;
    }
    let entity = process.read_ptr(list_entry + 0x78 * (index & 0x1FF))?;
    if entity == 0 {
        return None;
    }
    Some(entity)
}

fn apply_mesh_mask(process: &Process, weapon: usize, mask: u64) {
    let Some(node) = process.read_ptr(weapon + offsets::pawn::m_pGameSceneNode) else {
        return;
    };
    if node == 0 {
        return;
    }
    let Some(model_state) = process.read_ptr(node + offsets::pawn::m_modelState) else {
        return;
    };
    if model_state == 0 {
        return;
    }
    process.write_pod::<u64>(model_state + offsets::econ::m_MeshGroupMask, &mask);
}

fn skin_signature(paint_kit: u32, seed: u32, wear: f32) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in paint_kit
        .to_le_bytes()
        .iter()
        .chain(seed.to_le_bytes().iter())
        .chain(wear.to_le_bytes().iter())
    {
        h ^= b as u64;
        h = h.wrapping_mul(0x100_0000_01b3);
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attribute_layout_matches_schema() {
        assert_eq!(ATTRIBUTE_SIZE, 0x48);
        assert_eq!(ATTRIBUTE_DEF_OFFSET, 0x30);
        assert_eq!(ATTRIBUTE_VALUE_OFFSET, 0x34);
        assert_eq!(ATTRIBUTE_INIT_VALUE_OFFSET, 0x38);
    }

    #[test]
    fn utl_vector_layout_matches_schema() {
        assert_eq!(UTL_SIZE_OFFSET, 0x0);
        assert_eq!(UTL_MEMORY_OFFSET, 0x8);
        assert_eq!(UTL_ALLOC_OFFSET, 0x10);
    }

    #[test]
    fn knife_detection() {
        assert!(is_knife_def(42));
        assert!(is_knife_def(59));
        assert!(is_knife_def(515));
        assert!(is_knife_def(507));
        assert!(!is_knife_def(7));
        assert!(!is_knife_def(1));
    }

    #[test]
    fn knife_model_lookup() {
        let km = knife_model_for_def(515).expect("butterfly knife model");
        assert_eq!(km.def_index, 515);
        assert!(km.model_path.contains("butterfly"));
        assert!(knife_model_for_def(999).is_none());
    }

    #[test]
    fn murmur_hash_deterministic() {
        let data = b"weapons/models/knife/knife_butterfly/weapon_knife_butterfly.vmdl";
        let h1 = murmur_hash2(data, 0);
        let h2 = murmur_hash2(data, 0);
        assert_eq!(h1, h2);
        assert_ne!(h1, 0);
        assert_ne!(h1, murmur_hash2(b"weapons/models/knife/knife_karambit/weapon_knife_karambit.vmdl", 0));
    }

    #[test]
    fn signature_changes_with_any_parameter() {
        let base = skin_signature(282, 0, 0.05);
        assert_eq!(base, skin_signature(282, 0, 0.05));
        assert_ne!(base, skin_signature(283, 0, 0.05));
        assert_ne!(base, skin_signature(282, 1, 0.05));
        assert_ne!(base, skin_signature(282, 0, 0.06));
    }
}
