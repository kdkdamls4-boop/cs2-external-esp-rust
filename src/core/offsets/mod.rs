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
    pub apply_econ_customization: usize,
    pub regenerate_weapon_skin: usize,
    pub set_model: usize,
    pub create_weapon_composite: usize,
    pub item_has_custom_visuals: usize,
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
    pub const m_hMyWeapons: usize = 0x48;
    pub const m_hMyWeaponsData: usize = 0x50;
    pub const m_hActiveWeapon: usize = 0x60;
    pub const m_AttributeManager: usize = 0x1290;
    pub const m_Item: usize = 0x50;
    pub const m_iItemDefinitionIndex: usize = 0x1BA;
    pub const m_iClip1: usize = 0x1928;
    pub const m_bInReload: usize = 0x1A7C;
    pub const m_pObserverServices: usize = 0x1308;
    pub const m_nSubclassID: usize = 0x380;
    pub const m_modelState: usize = 0x140;
    pub const m_MeshGroupMask: usize = 0x208;
}

/// Offsets on `C_EconEntity` / `C_EconItemView` used by the skinchanger.
/// An item view starts at `weapon + pawn::m_AttributeManager + pawn::m_Item`.
#[allow(non_upper_case_globals)]
pub mod econ {
    // C_EconItemView fields (relative to the item view base).
    pub const m_bRestoreCustomMaterialAfterPrecache: usize = 0x1B8;
    pub const m_iEntityQuality: usize = 0x1BC;
    pub const m_iItemID: usize = 0x1C8;
    pub const m_iItemIDHigh: usize = 0x1D0;
    pub const m_iItemIDLow: usize = 0x1D4;
    pub const m_iAccountID: usize = 0x1D8;
    pub const m_bInitialized: usize = 0x1E8;
    // C_EconItemView additional fields (relative to item view base).
    pub const m_bDisallowSOC: usize = 0x1E9;
    pub const m_bAttributesInitialized: usize = 0x1EA;
    pub const m_bInitializedTags: usize = 0x1EB;
    pub const m_szCustomName: usize = 0x268;
    pub const m_AttributeList: usize = 0x208;
    // CAttributeList / C_UtlVectorEmbeddedNetworkVar fields (relative to the attribute list).
    pub const m_Attributes: usize = 0x8;
    // CAttributeList CUtlVector full layout (relative to m_AttributeList).
    pub const m_nAllocCount: usize = 0x10;
    // CModelState field (relative to the scene node's model state).
    pub const m_MeshGroupMask: usize = 0x208;
    // C_EconEntity fallback fields (relative to the weapon entity base).
    pub const m_OriginalOwnerXuidLow: usize = 0x18A0;
    pub const m_OriginalOwnerXuidHigh: usize = 0x18A4;
    pub const m_nFallbackPaintKit: usize = 0x18A8;
    pub const m_nFallbackSeed: usize = 0x18AC;
    pub const m_flFallbackWear: usize = 0x18B0;
    pub const m_nFallbackStatTrak: usize = 0x18B4;
    // C_EconEntity additional fallback.
    pub const m_nFallbackItemID: usize = 0x18B8;
    // Composite material owner offset from weapon entity base.
    pub const k_composite_owner: usize = 0x610;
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

/// Signatures for client.dll functions used by the skinchanger to apply skins/models.
pub mod skin_signatures {
    pub const APPLY_ECON_CUSTOMIZATION: &str =
        "48 89 5C 24 08 57 48 83 EC 20 8B FA 48 8B D9 E8 ? ? ? ? 48 8B CB E8 ? ? ? ? 48 85 C0";
    pub const REGENERATE_WEAPON_SKIN: &str =
        "48 89 5C 24 10 48 89 6C 24 18 48 89 74 24 20 57 41 56 41 57 48 83 EC 20 44 0F B6 F2 48 8B F9 E8 ? ? ? ? 45 33 FF";
    pub const SET_MODEL: &str =
        "40 53 48 83 EC ? 48 8B D9 4C 8B C2 48 8B 0D ? ? ? ? 48 8D 54 24";
    pub const CREATE_WEAPON_COMPOSITE: &str =
        "48 85 C9 0F 84 ? ? ? ? 55 56 57 41 56 41 57 48 8D AC 24 ? ? ? ? 48 81 EC ? ? ? ? 48 8B 05 ? ? ? ? 45 0F B6";
    pub const ITEM_HAS_CUSTOM_VISUALS: &str =
        "48 89 5C 24 08 57 48 83 EC 20 48 8B D9 E8 ? ? ? ? 8B F8";
}
