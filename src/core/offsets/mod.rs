#[cfg(windows)]
pub mod dumper;
pub mod pattern;

use std::sync::OnceLock;

/// Dynamically resolved RVA offsets from `client.dll` and `engine2.dll`.
#[derive(Debug, Default, Copy, Clone)]
pub struct DynamicOffsets {
    pub entity_list: usize,
    pub view_matrix: usize,
    pub local_player_controller: usize,
    pub global_vars: usize,
    pub planted_c4: usize,
    pub weapon_c4: usize,
    pub build_number: usize,
}

static DYNAMIC_OFFSETS: OnceLock<DynamicOffsets> = OnceLock::new();

#[inline]
pub fn dynamic() -> Option<&'static DynamicOffsets> {
    DYNAMIC_OFFSETS.get()
}

pub fn set_dynamic(offsets: DynamicOffsets) -> Result<(), DynamicOffsets> {
    DYNAMIC_OFFSETS.set(offsets)
}

#[allow(non_upper_case_globals)]
pub mod controller {
    pub const m_iPing: usize = 0x838;
    pub const m_hPawn: usize = 0x6BC;
    pub const m_steamID: usize = 0x788;
    pub const m_iszPlayerName: usize = 0x6FC;
    pub const m_bIsLocalPlayerController: usize = 0x790;
    pub const m_pInGameMoneyServices: usize = 0x818;
    pub const m_iAccount: usize = 0x40;
}

#[allow(non_upper_case_globals)]
pub mod pawn {
    pub const m_vOldOrigin: usize = 0x14A4;
    pub const m_iHealth: usize = 0x34C;
    pub const m_iTeamNum: usize = 0x3E7;
    pub const m_bIsScoped: usize = 0x1EA0;
    pub const m_ArmorValue: usize = 0x1ED0;
    pub const m_bIsDefusing: usize = 0x1EA2;
    pub const m_vecAbsVelocity: usize = 0x3F8;
    pub const m_pGameSceneNode: usize = 0x330;
    pub const m_entitySpottedState: usize = 0x1E88;
    pub const m_bSpottedByMask: usize = 0xC;
    pub const m_flFlashOverlayAlpha: usize = 0x1504;
    pub const m_pWeaponServices: usize = 0x12F0;
    pub const m_hActiveWeapon: usize = 0x60;
    pub const m_AttributeManager: usize = 0x1290;
    pub const m_Item: usize = 0x50;
    pub const m_iItemDefinitionIndex: usize = 0x1BA;
    pub const m_iClip1: usize = 0x1928;
    pub const m_bInReload: usize = 0x1A7C;
    pub const m_pObserverServices: usize = 0x1308;
}

#[allow(non_upper_case_globals)]
pub mod bomb {
    pub const m_isPlanted: usize = 0x8;
    pub const m_bC4Activated: usize = 0x12D0;
    pub const m_nBombSite: usize = 0x128C;
    pub const m_vecAbsOrigin: usize = 0xC8;
}

#[allow(non_upper_case_globals)]
pub mod bone {
    pub const m_modelState: usize = 0x140;
}

#[allow(non_upper_case_globals)]
pub mod observer_services {
    pub const m_iObserverMode: usize = 0x48;
    pub const m_hObserverTarget: usize = 0x4C;
}

#[allow(non_upper_case_globals)]
pub mod global {
    pub const maxClients: usize = 0x10;
    pub const currentMapName: usize = 0x180;
    pub const currentTime: usize = 0x2C;
}

pub mod signatures {
    pub const VIEW_MATRIX: &str = "48 8D 0D ?? ?? ?? ?? 48 C1 E0 06";
    pub const GLOBAL_VARS: &str = "48 89 15 ?? ?? ?? ?? 48 89 42";
    pub const ENTITY_LIST: &str = "48 89 0D ?? ?? ?? ?? E9 ?? ?? ?? ?? CC";
    pub const LOCAL_PLAYER_CONTROLLER: &str = "48 8B 05 ?? ?? ?? ?? 41 89 BE";
    pub const PLANTED_C4: &str = "48 8B 05 ?? ?? ?? ?? 45 32 C0 48 85 C0 74 ?? 44 38 80";
    pub const WEAPON_C4: &str = concat!(
        "48 89 05 ?? ?? ?? ?? ",
        "F7 C1 ?? ?? ?? ?? ",
        "74 ?? ",
        "81 E1 ?? ?? ?? ?? ",
        "89 0D ?? ?? ?? ?? ",
        "8B 05 ?? ?? ?? ?? ",
        "89 1D ?? ?? ?? ?? ",
        "EB ?? ",
        "48 8B 15 ?? ?? ?? ?? ",
        "48 8B 5C 24 ?? ",
        "FF C0 ",
        "89 05 ?? ?? ?? ?? ",
        "48 8B C6 48 89 34 EA 80 BE"
    );
    pub const BUILD_NUMBER: &str =
        "89 05 ?? ?? ?? ?? 48 8d 0d ?? ?? ?? ?? ff 15 ?? ?? ?? ?? 48 8b 0d";
}
