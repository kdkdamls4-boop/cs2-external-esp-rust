use crate::core::engine::weapons::weapon_icons;
#[cfg(windows)]
use crate::core::engine::weapons::weapon_info;
#[cfg(windows)]
use crate::core::memory::Process;
#[cfg(windows)]
use crate::core::offsets;

#[derive(Debug, Copy, Clone)]
pub struct WeaponInfo {
    pub item_index: i16,
    pub ammo: i32,
    pub is_reloading: bool,
    pub name: &'static str,
    pub icon: &'static str,
    /// Address of the active weapon entity (0 when unavailable).
    pub entity: usize,
}

impl Default for WeaponInfo {
    fn default() -> Self {
        Self {
            item_index: 0,
            ammo: 0,
            is_reloading: false,
            name: "unknown",
            icon: weapon_icons::UNKNOWN,
            entity: 0,
        }
    }
}

#[cfg(windows)]
impl WeaponInfo {
    pub fn read(process: &Process, entity_list: usize, slot_index: u32) -> Option<Self> {
        if entity_list == 0 || slot_index == 0 {
            return None;
        }
        let idx = slot_index as usize;
        let bucket_ptr = process.read_ptr(entity_list + 0x10 + 0x8 * ((idx & 0x7FFF) >> 9))?;
        if bucket_ptr == 0 {
            return None;
        }

        let weapon_ptr = process.read_ptr(bucket_ptr + 0x70 * (idx & 0x1FF))?;
        if weapon_ptr == 0 {
            return None;
        }

        let item_index = process.read_pod::<i16>(
            weapon_ptr
                + offsets::pawn::m_AttributeManager
                + offsets::pawn::m_Item
                + offsets::pawn::m_iItemDefinitionIndex,
        )?;
        if item_index == 0 {
            return None;
        }

        let (name, icon) = weapon_info(item_index);
        let ammo = process
            .read_pod::<i32>(weapon_ptr + offsets::pawn::m_iClip1)
            .unwrap_or(0);
        let is_reloading = process
            .read_bool(weapon_ptr + offsets::pawn::m_bInReload)
            .unwrap_or(false);

        Some(Self {
            item_index,
            ammo,
            is_reloading,
            name,
            icon,
            entity: weapon_ptr,
        })
    }
}
