/// Database of CS2 weapon skins mapped by `m_iItemDefinitionIndex`.
///
/// Each entry pairs a skin display name with its representative rarity tint color
/// and a category used for grouping in the menu.
/// The overlay does NOT modify in-game weapon models; this only changes its
/// own ESP drawing.
use crate::core::engine::types::Color;

/// Weapon category used for grouping skins in the menu selector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SkinCategory {
    Knives,
    Pistols,
    Rifles,
    Snipers,
    SMGs,
    Shotguns,
    MGs,
    Grenades,
    Gloves,
}

impl SkinCategory {
    pub const ALL: [SkinCategory; 9] = [
        SkinCategory::Knives,
        SkinCategory::Pistols,
        SkinCategory::Rifles,
        SkinCategory::Snipers,
        SkinCategory::SMGs,
        SkinCategory::Shotguns,
        SkinCategory::MGs,
        SkinCategory::Grenades,
        SkinCategory::Gloves,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SkinCategory::Knives => "Knives",
            SkinCategory::Pistols => "Pistols",
            SkinCategory::Rifles => "Rifles",
            SkinCategory::Snipers => "Snipers",
            SkinCategory::SMGs => "SMGs",
            SkinCategory::Shotguns => "Shotguns",
            SkinCategory::MGs => "MGs",
            SkinCategory::Grenades => "Grenades",
            SkinCategory::Gloves => "Gloves",
        }
    }

    pub fn all_with_all() -> Vec<(&'static str, SkinCategory)> {
        let mut v: Vec<(&'static str, SkinCategory)> = vec![("All", SkinCategory::Knives)];
        for cat in Self::ALL {
            v.push((cat.label(), cat));
        }
        v
    }
}

/// A single skin entry in the database.
pub struct SkinEntry {
    pub name: &'static str,
    pub rarity_color: Color,
    pub category: SkinCategory,
}

impl SkinEntry {
    pub const fn new(name: &'static str, color: Color, category: SkinCategory) -> Self {
        Self {
            name,
            rarity_color: color,
            category,
        }
    }

    /// The default display color (rarity tint) for this skin.
    pub fn color(&self) -> Color {
        self.rarity_color
    }
}

/// Default (no skin override) — plain weapon color.
pub const DEFAULT_SKIN: SkinEntry = SkinEntry::new("Default", Color::WHITE, SkinCategory::Knives);

/// Knives.
const KNIFE_SKINS: &[SkinEntry] = &[
    SkinEntry::new("Default", Color::WHITE, SkinCategory::Knives),
    SkinEntry::new(
        "Fade",
        Color::rgba(1.0, 0.3, 0.9, 1.0),
        SkinCategory::Knives,
    ),
    SkinEntry::new(
        "Doppler",
        Color::rgba(0.2, 0.2, 0.8, 1.0),
        SkinCategory::Knives,
    ),
    SkinEntry::new(
        "Marble Fade",
        Color::rgba(0.9, 0.2, 0.3, 1.0),
        SkinCategory::Knives,
    ),
    SkinEntry::new(
        "Tiger Tooth",
        Color::rgba(0.9, 0.8, 0.1, 1.0),
        SkinCategory::Knives,
    ),
    SkinEntry::new(
        "Slaughter",
        Color::rgba(0.9, 0.1, 0.1, 1.0),
        SkinCategory::Knives,
    ),
    SkinEntry::new(
        "Case Hardened",
        Color::rgba(0.6, 0.6, 0.9, 1.0),
        SkinCategory::Knives,
    ),
    SkinEntry::new(
        "Crimson Web",
        Color::rgba(0.7, 0.05, 0.05, 1.0),
        SkinCategory::Knives,
    ),
    SkinEntry::new(
        "Lore",
        Color::rgba(0.8, 0.6, 0.2, 1.0),
        SkinCategory::Knives,
    ),
    SkinEntry::new(
        "Rust Coat",
        Color::rgba(0.7, 0.4, 0.2, 1.0),
        SkinCategory::Knives,
    ),
    SkinEntry::new(
        "Safari Mesh",
        Color::rgba(0.2, 0.5, 0.2, 1.0),
        SkinCategory::Knives,
    ),
];

/// Pistols.
const PISTOL_SKINS: &[SkinEntry] = &[
    SkinEntry::new("Default", Color::WHITE, SkinCategory::Pistols),
    SkinEntry::new(
        "Redline",
        Color::rgba(0.15, 0.15, 0.2, 1.0),
        SkinCategory::Pistols,
    ),
    SkinEntry::new(
        "Asiimov",
        Color::rgba(1.0, 0.35, 0.05, 1.0),
        SkinCategory::Pistols,
    ),
    SkinEntry::new(
        "Dragon Lore",
        Color::rgba(0.85, 0.6, 0.15, 1.0),
        SkinCategory::Pistols,
    ),
    SkinEntry::new(
        "Fade",
        Color::rgba(1.0, 0.3, 0.9, 1.0),
        SkinCategory::Pistols,
    ),
    SkinEntry::new(
        "Medusa",
        Color::rgba(0.7, 0.8, 0.2, 1.0),
        SkinCategory::Pistols,
    ),
    SkinEntry::new(
        "Howl",
        Color::rgba(1.0, 1.0, 1.0, 1.0),
        SkinCategory::Pistols,
    ),
    SkinEntry::new(
        "Poseidon",
        Color::rgba(0.1, 0.4, 0.9, 1.0),
        SkinCategory::Pistols,
    ),
    SkinEntry::new(
        "Reactive",
        Color::rgba(0.2, 0.9, 0.2, 1.0),
        SkinCategory::Pistols,
    ),
    SkinEntry::new(
        "Crimson Web",
        Color::rgba(0.7, 0.05, 0.05, 1.0),
        SkinCategory::Pistols,
    ),
];

/// Rifles (AK-47, M4A1, M4A1-S, AUG, SG553, FAMAS, Galil).
const RIFLE_SKINS: &[SkinEntry] = &[
    SkinEntry::new("Default", Color::WHITE, SkinCategory::Rifles),
    SkinEntry::new(
        "Redline",
        Color::rgba(0.15, 0.15, 0.2, 1.0),
        SkinCategory::Rifles,
    ),
    SkinEntry::new(
        "Asiimov",
        Color::rgba(1.0, 0.35, 0.05, 1.0),
        SkinCategory::Rifles,
    ),
    SkinEntry::new(
        "Dragon Lore",
        Color::rgba(0.85, 0.6, 0.15, 1.0),
        SkinCategory::Rifles,
    ),
    SkinEntry::new(
        "Howl",
        Color::rgba(1.0, 1.0, 1.0, 1.0),
        SkinCategory::Rifles,
    ),
    SkinEntry::new(
        "Medusa",
        Color::rgba(0.7, 0.8, 0.2, 1.0),
        SkinCategory::Rifles,
    ),
    SkinEntry::new(
        "Fade",
        Color::rgba(1.0, 0.3, 0.9, 1.0),
        SkinCategory::Rifles,
    ),
    SkinEntry::new(
        "Neptune",
        Color::rgba(0.1, 0.4, 0.9, 1.0),
        SkinCategory::Rifles,
    ),
    SkinEntry::new(
        "Reactive",
        Color::rgba(0.2, 0.9, 0.2, 1.0),
        SkinCategory::Rifles,
    ),
    SkinEntry::new(
        "Crimson Web",
        Color::rgba(0.7, 0.05, 0.05, 1.0),
        SkinCategory::Rifles,
    ),
    SkinEntry::new(
        "Hyper Beast",
        Color::rgba(0.9, 0.2, 0.9, 1.0),
        SkinCategory::Rifles,
    ),
    SkinEntry::new(
        "Poseidon",
        Color::rgba(0.1, 0.4, 0.9, 1.0),
        SkinCategory::Rifles,
    ),
];

/// Snipers (AWP, SSG 08, SCAR-20, G3SG1).
const SNIPER_SKINS: &[SkinEntry] = &[
    SkinEntry::new("Default", Color::WHITE, SkinCategory::Snipers),
    SkinEntry::new(
        "Redline",
        Color::rgba(0.15, 0.15, 0.2, 1.0),
        SkinCategory::Snipers,
    ),
    SkinEntry::new(
        "Asiimov",
        Color::rgba(1.0, 0.35, 0.05, 1.0),
        SkinCategory::Snipers,
    ),
    SkinEntry::new(
        "Dragon Lore",
        Color::rgba(0.85, 0.6, 0.15, 1.0),
        SkinCategory::Snipers,
    ),
    SkinEntry::new(
        "Medusa",
        Color::rgba(0.7, 0.8, 0.2, 1.0),
        SkinCategory::Snipers,
    ),
    SkinEntry::new(
        "Howl",
        Color::rgba(1.0, 1.0, 1.0, 1.0),
        SkinCategory::Snipers,
    ),
    SkinEntry::new(
        "Fade",
        Color::rgba(1.0, 0.3, 0.9, 1.0),
        SkinCategory::Snipers,
    ),
    SkinEntry::new(
        "Neptune",
        Color::rgba(0.1, 0.4, 0.9, 1.0),
        SkinCategory::Snipers,
    ),
    SkinEntry::new(
        "Reactive",
        Color::rgba(0.2, 0.9, 0.2, 1.0),
        SkinCategory::Snipers,
    ),
    SkinEntry::new(
        "Crimson Web",
        Color::rgba(0.7, 0.05, 0.05, 1.0),
        SkinCategory::Snipers,
    ),
];

/// SMGs (MP9, MP7, UMP-45, P90, PP-Bizon, MAC-10).
const SMG_SKINS: &[SkinEntry] = &[
    SkinEntry::new("Default", Color::WHITE, SkinCategory::SMGs),
    SkinEntry::new(
        "Redline",
        Color::rgba(0.15, 0.15, 0.2, 1.0),
        SkinCategory::SMGs,
    ),
    SkinEntry::new(
        "Asiimov",
        Color::rgba(1.0, 0.35, 0.05, 1.0),
        SkinCategory::SMGs,
    ),
    SkinEntry::new("Fade", Color::rgba(1.0, 0.3, 0.9, 1.0), SkinCategory::SMGs),
    SkinEntry::new(
        "Neptune",
        Color::rgba(0.1, 0.4, 0.9, 1.0),
        SkinCategory::SMGs,
    ),
    SkinEntry::new(
        "Reactive",
        Color::rgba(0.2, 0.9, 0.2, 1.0),
        SkinCategory::SMGs,
    ),
    SkinEntry::new(
        "Crimson Web",
        Color::rgba(0.7, 0.05, 0.05, 1.0),
        SkinCategory::SMGs,
    ),
];

/// Shotguns (Nova, XM1014, Sawed-Off, MAG-7).
const SHOTGUN_SKINS: &[SkinEntry] = &[
    SkinEntry::new("Default", Color::WHITE, SkinCategory::Shotguns),
    SkinEntry::new(
        "Redline",
        Color::rgba(0.15, 0.15, 0.2, 1.0),
        SkinCategory::Shotguns,
    ),
    SkinEntry::new(
        "Fade",
        Color::rgba(1.0, 0.3, 0.9, 1.0),
        SkinCategory::Shotguns,
    ),
    SkinEntry::new(
        "Reactive",
        Color::rgba(0.2, 0.9, 0.2, 1.0),
        SkinCategory::Shotguns,
    ),
    SkinEntry::new(
        "Crimson Web",
        Color::rgba(0.7, 0.05, 0.05, 1.0),
        SkinCategory::Shotguns,
    ),
];

/// MGs (Negev, M249).
const MG_SKINS: &[SkinEntry] = &[
    SkinEntry::new("Default", Color::WHITE, SkinCategory::MGs),
    SkinEntry::new(
        "Redline",
        Color::rgba(0.15, 0.15, 0.2, 1.0),
        SkinCategory::MGs,
    ),
    SkinEntry::new(
        "Reactive",
        Color::rgba(0.2, 0.9, 0.2, 1.0),
        SkinCategory::MGs,
    ),
    SkinEntry::new(
        "Crimson Web",
        Color::rgba(0.7, 0.05, 0.05, 1.0),
        SkinCategory::MGs,
    ),
];

/// Grenades & equipment.
const GRENADE_SKINS: &[SkinEntry] = &[
    SkinEntry::new("Default", Color::WHITE, SkinCategory::Grenades),
    SkinEntry::new(
        "Fade",
        Color::rgba(1.0, 0.3, 0.9, 1.0),
        SkinCategory::Grenades,
    ),
];

/// Gloves.
const GLOVE_SKINS: &[SkinEntry] = &[
    SkinEntry::new("Default", Color::WHITE, SkinCategory::Gloves),
    SkinEntry::new(
        "Fade",
        Color::rgba(1.0, 0.3, 0.9, 1.0),
        SkinCategory::Gloves,
    ),
    SkinEntry::new(
        "Doppler",
        Color::rgba(0.2, 0.2, 0.8, 1.0),
        SkinCategory::Gloves,
    ),
    SkinEntry::new(
        "Meteorite",
        Color::rgba(0.3, 0.3, 0.5, 1.0),
        SkinCategory::Gloves,
    ),
];

/// Return the full list of available skins for a weapon item definition index.
pub fn skins_for_weapon(item_index: i16) -> &'static [SkinEntry] {
    match item_index {
        // Knives (42 = CT default knife, 59 = T default knife, 500+ = named knives)
        42 | 59 | 500 | 503 | 505 | 506 | 507 | 508 | 509 | 512 | 514 | 515 | 516 | 517 | 518
        | 519 | 520 | 521 | 522 | 523 | 525 | 526 => KNIFE_SKINS,

        // Gloves
        5023..=5050 => GLOVE_SKINS,

        // Pistols
        1 | 2 | 3 | 4 | 23 | 30 | 32 | 36 | 61 | 63 | 64 => PISTOL_SKINS,

        // Rifles (AK-47, M4A1, M4A1-S, AUG, SG553, FAMAS, Galil)
        7 | 8 | 10 | 13 | 16 | 39 | 60 => RIFLE_SKINS,

        // Snipers
        9 | 38 | 40 => SNIPER_SKINS,

        // SMGs (MP9, MP7, UMP-45, P90, PP-Bizon, MAC-10)
        17 | 19 | 24 | 26 | 33 | 34 => SMG_SKINS,

        // Shotguns (Nova, XM1014, Sawed-Off, MAG-7)
        25 | 29 | 35 => SHOTGUN_SKINS,

        // MGs
        14 | 28 => MG_SKINS,

        // Grenades & equipment
        43..=49 => GRENADE_SKINS,

        _ => &[DEFAULT_SKIN],
    }
}

/// Return a flat list of all weapon indices that have dedicated skin lists
/// (used to populate the skin selector in the menu).
pub fn all_weapon_indices() -> &'static [i16] {
    &[
        1, 2, 3, 4, 7, 8, 9, 10, 11, 13, 14, 16, 17, 19, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32,
        33, 34, 35, 36, 38, 39, 40, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51, 55, 59, 60, 61, 63, 64,
        80, 500, 503, 505, 506, 507, 508, 509, 512, 514, 515, 516, 517, 518, 519, 520, 521, 522,
        523, 525, 526,
    ]
}

/// Return all weapon indices grouped by category for quick filtering.
pub fn weapons_by_category() -> Vec<(SkinCategory, &'static [i16])> {
    let knives: &[i16] = &[
        42, 59, 500, 503, 505, 506, 507, 508, 509, 512, 514, 515, 516, 517, 518, 519, 520, 521,
        522, 523, 525, 526,
    ];
    let pistols: &[i16] = &[1, 2, 3, 4, 23, 30, 32, 36, 61, 63, 64];
    let rifles: &[i16] = &[7, 8, 10, 13, 16, 39, 60];
    let snipers: &[i16] = &[9, 38, 40];
    let smgs: &[i16] = &[17, 19, 24, 26, 33, 34];
    let shotguns: &[i16] = &[25, 29, 35];
    let mgs: &[i16] = &[14, 28];
    let grenades: &[i16] = &[43, 44, 45, 46, 47, 48, 49];
    let gloves: &[i16] = &[
        5023, 5024, 5025, 5026, 5027, 5028, 5029, 5030, 5031, 5032, 5033, 5034, 5035, 5036, 5037,
        5038, 5039, 5040, 5041, 5042, 5043, 5044, 5045, 5046, 5047, 5048, 5049, 5050,
    ];

    vec![
        (SkinCategory::Knives, knives),
        (SkinCategory::Pistols, pistols),
        (SkinCategory::Rifles, rifles),
        (SkinCategory::Snipers, snipers),
        (SkinCategory::SMGs, smgs),
        (SkinCategory::Shotguns, shotguns),
        (SkinCategory::MGs, mgs),
        (SkinCategory::Grenades, grenades),
        (SkinCategory::Gloves, gloves),
    ]
}
