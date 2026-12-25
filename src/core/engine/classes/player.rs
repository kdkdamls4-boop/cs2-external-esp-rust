use arrayvec::ArrayString;
#[cfg(windows)]
use bytemuck::bytes_of_mut;
#[cfg(windows)]
use tracing::warn;

use crate::core::engine::bones::BoneId;
#[cfg(windows)]
use crate::core::engine::bones::RawBoneData;
use crate::core::engine::classes::observer::ObserverServices;
use crate::core::engine::classes::weapon::WeaponInfo;
use crate::core::engine::types::{Vec2, Vec3, ViewMatrix};
#[cfg(windows)]
use crate::core::memory::Process;
#[cfg(windows)]
use crate::core::offsets;

#[derive(Debug, Clone)]
pub struct Player {
    pub index: usize,
    pub pos: Vec3,
    pub vel: Vec3,

    pub ping: i32,
    pub team: u8,
    pub health: i32,
    pub armor: i32,
    pub money: i32,

    pub bot: bool,
    pub alive: bool,
    pub scoped: bool,
    pub flashed: bool,
    pub spotted: bool,
    pub defusing: bool,
    pub localplayer: bool,
    pub has_c4: bool,

    pub name: ArrayString<64>,
    pub steam_id: u64,

    pub weapon: WeaponInfo,
    pub pawn_handle: u32,
    /// Resolved address of the player pawn entity (0 when unavailable).
    pub pawn: usize,
    pub observer_services: ObserverServices,

    pub bones: [Vec3; 30],
    pub has_bones: bool,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            index: 0,
            pos: Vec3::ZERO,
            vel: Vec3::ZERO,
            ping: 0,
            team: 0,
            health: 0,
            armor: 0,
            money: 0,
            bot: true,
            alive: false,
            scoped: false,
            flashed: false,
            spotted: false,
            defusing: false,
            localplayer: false,
            has_c4: false,
            name: ArrayString::new(),
            steam_id: 0,
            weapon: WeaponInfo::default(),
            pawn_handle: 0,
            pawn: 0,
            observer_services: ObserverServices::default(),
            bones: [Vec3::ZERO; 30],
            has_bones: false,
        }
    }
}

impl Player {
    #[cfg(windows)]
    pub fn read(
        process: &Process,
        index: usize,
        entity_list: usize,
        list_entry: usize,
    ) -> Option<Self> {
        let controller = process.read_ptr(list_entry + (index + 1) * 0x70)?;
        if controller == 0 {
            return None;
        }

        let pawn_handle = process.read_pod::<u32>(controller + offsets::controller::m_hPawn)?;
        if pawn_handle == 0 {
            return None;
        }

        let handle_usize = pawn_handle as usize;
        let pawn_list_entry =
            process.read_ptr(entity_list + 0x10 + 0x8 * ((handle_usize & 0x7FFF) >> 9))?;
        if pawn_list_entry == 0 {
            return None;
        }

        let pawn = process.read_ptr(pawn_list_entry + 0x70 * (handle_usize & 0x1FF))?;
        if pawn == 0 {
            return None;
        }

        let steam_id = process
            .read_pod::<u64>(controller + offsets::controller::m_steamID)
            .unwrap_or(0);
        let bot = steam_id == 0;
        let name = process.read_cstr::<64>(controller + offsets::controller::m_iszPlayerName)?;
        let localplayer = process
            .read_bool(controller + offsets::controller::m_bIsLocalPlayerController)
            .unwrap_or(false);
        let ping = process
            .read_pod::<i32>(controller + offsets::controller::m_iPing)
            .unwrap_or(0);

        let money = process
            .read_ptr(controller + offsets::controller::m_pInGameMoneyServices)
            .filter(|&addr| addr != 0)
            .and_then(|addr| process.read_pod::<i32>(addr + offsets::controller::m_iAccount))
            .unwrap_or(0);

        let health = process
            .read_pod::<i32>(pawn + offsets::pawn::m_iHealth)
            .unwrap_or(0);
        let alive = health > 0;
        let observer_services = ObserverServices::read(process, pawn).unwrap_or_default();

        let mut player = Self {
            index,
            steam_id,
            bot,
            name,
            localplayer,
            ping,
            money,
            health,
            alive,
            pawn_handle,
            pawn,
            observer_services,
            ..Self::default()
        };

        if !alive {
            return Some(player);
        }

        let team = process
            .read_pod::<u8>(pawn + offsets::pawn::m_iTeamNum)
            .unwrap_or(0);
        if !(2..=3).contains(&team) {
            warn!(
                "Invalid player team ({team}) for entity index ({index}); game structures may have changed"
            );
            return None;
        }
        player.team = team;

        let pos = process.read_pod::<Vec3>(pawn + offsets::pawn::m_vOldOrigin)?;
        if pos.is_zero() {
            return None;
        }
        player.pos = pos;

        player.vel = process
            .read_pod::<Vec3>(pawn + offsets::pawn::m_vecAbsVelocity)
            .unwrap_or_default();
        player.armor = process
            .read_pod::<i32>(pawn + offsets::pawn::m_ArmorValue)
            .unwrap_or(0);
        player.defusing = process
            .read_bool(pawn + offsets::pawn::m_bIsDefusing)
            .unwrap_or(false);
        player.spotted = process
            .read_bool(pawn + offsets::pawn::m_entitySpottedState + offsets::pawn::m_bSpottedByMask)
            .unwrap_or(false);
        player.flashed = process
            .read_pod::<f32>(pawn + offsets::pawn::m_flFlashOverlayAlpha)
            .unwrap_or(0.0)
            > 0.0;
        player.scoped = process
            .read_bool(pawn + offsets::pawn::m_bIsScoped)
            .unwrap_or(false);

        player.bones = read_skeleton(process, pawn)?;
        player.has_bones = true;

        let weapon_services = process.read_ptr(pawn + offsets::pawn::m_pWeaponServices)?;
        if weapon_services == 0 {
            return None;
        }
        let active_weapon =
            process.read_pod::<u32>(weapon_services + offsets::pawn::m_hActiveWeapon)?;
        if active_weapon == 0 {
            return None;
        }
        player.weapon = WeaponInfo::read(process, entity_list, active_weapon)?;

        Some(player)
    }

    pub fn get_bounds(&self, matrix: &ViewMatrix, screen_size: Vec2) -> Option<(Vec2, Vec2)> {
        let mut origin = Vec2::ZERO;
        let pt1 = if let Some(p) = matrix.world_to_screen(self.pos, screen_size, true) {
            origin = p;
            true
        } else {
            false
        };

        let top_world = if self.has_bones {
            self.bones[BoneId::Head as usize]
        } else {
            self.pos + Vec3::new(0.0, 0.0, 65.0)
        };

        let mut top = Vec2::ZERO;
        let pt2 = if let Some(p) = matrix.world_to_screen(top_world, screen_size, true) {
            top = p;
            true
        } else {
            false
        };

        if !pt1 && !pt2 {
            return None;
        }

        // Re-project without clipping if one endpoint fell outside screen bounds
        if !pt1 {
            origin = matrix.world_to_screen(self.pos, screen_size, false)?;
        }
        if !pt2 {
            top = matrix.world_to_screen(top_world, screen_size, false)?;
        }

        let height = origin.y - top.y;
        let width = height / 2.4;

        top.x -= width * 0.5;
        origin.x += width * 0.5;
        top.y -= width * 0.25;

        Some((top, origin))
    }
}

#[cfg(windows)]
fn read_skeleton(process: &Process, pawn: usize) -> Option<[Vec3; 30]> {
    let game_scene = process.read_ptr(pawn + offsets::pawn::m_pGameSceneNode)?;
    if game_scene == 0 {
        return None;
    }

    let bone_array = process.read_ptr(game_scene + offsets::bone::m_modelState + 0x80)?;
    if bone_array == 0 {
        return None;
    }

    let mut raw = [RawBoneData::default(); 30];
    if !process.read_raw(bone_array, bytes_of_mut(&mut raw)) {
        return None;
    }

    let mut out = [Vec3::ZERO; 30];
    for (dst, src) in out.iter_mut().zip(raw.iter()) {
        *dst = src.pos;
    }
    Some(out)
}
