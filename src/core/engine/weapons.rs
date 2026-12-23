/// UI icon glyphs from `assets/fonts/icons.ttf` (PUA U+E100..U+E108).
pub mod ui_icons {
    pub const UNKNOWN: &str = "?";
    pub const DISCORD: &str = "\u{E100}";
    pub const PERSON: &str = "\u{E101}";
    pub const RELOAD: &str = "\u{E102}";
    pub const GLOBE: &str = "\u{E103}";
    pub const GITLAB: &str = "\u{E104}";
    pub const GITHUB: &str = "\u{E105}";
    pub const BLIND: &str = "\u{E106}";
    pub const SETTINGS: &str = "\u{E107}";
    pub const PEOPLE: &str = "\u{E108}";
}

/// Weapon & equipment icon glyphs from `assets/fonts/weapon_icons.ttf` (PUA U+E000..U+E046).
pub mod weapon_icons {
    pub const UNKNOWN: &str = "?";

    pub const KNIFE_FALCHION: &str = "\u{E000}";
    pub const KNIFE_CORD: &str = "\u{E001}";
    pub const KNIFE_FLIP: &str = "\u{E002}";
    pub const KNIFE_GUT: &str = "\u{E003}";
    pub const KNIFE_KARAMBIT: &str = "\u{E004}";
    pub const KNIFE_BAYONET: &str = "\u{E005}";
    pub const KNIFE_TACTICAL: &str = "\u{E006}";
    pub const KNIFE_BOWIE: &str = "\u{E007}";
    pub const KNIFE_BUTTERFLY: &str = "\u{E008}";
    pub const KNIFE_PUSH: &str = "\u{E009}";
    pub const KNIFE_M9_BAYONET: &str = "\u{E00A}";
    pub const KNIFE_CANIS: &str = "\u{E00B}";
    pub const KNIFE_CSS: &str = "\u{E00C}";
    pub const KNIFE_GYPSY_JACKKNIFE: &str = "\u{E00D}";
    pub const KNIFE_URSUS: &str = "\u{E00E}";
    pub const KNIFE_STILLETO: &str = "\u{E00F}";
    pub const KNIFE_WIDOWMAKER: &str = "\u{E010}";
    pub const KNIFE_SKELETON: &str = "\u{E011}";
    pub const KNIFE_KUKRI: &str = "\u{E012}";
    pub const KNIFE_OUTDOOR: &str = "\u{E013}";

    pub const DEAGLE: &str = "\u{E014}";
    pub const ELITE: &str = "\u{E015}";
    pub const FIVESEVEN: &str = "\u{E016}";
    pub const GLOCK: &str = "\u{E017}";
    pub const HKP2000: &str = "\u{E018}";
    pub const P250: &str = "\u{E019}";
    pub const USP_SILENCER: &str = "\u{E01A}";
    pub const TEC9: &str = "\u{E01B}";
    pub const CZ75A: &str = "\u{E01C}";
    pub const REVOLVER: &str = "\u{E01D}";
    pub const MAC10: &str = "\u{E01E}";
    pub const UMP45: &str = "\u{E01F}";
    pub const BIZON: &str = "\u{E020}";
    pub const MP7: &str = "\u{E021}";
    pub const MP9: &str = "\u{E022}";
    pub const P90: &str = "\u{E023}";
    pub const GALILAR: &str = "\u{E024}";
    pub const FAMAS: &str = "\u{E025}";
    pub const M4A1: &str = "\u{E026}";
    pub const M4A1_SILENCER: &str = "\u{E027}";
    pub const AUG: &str = "\u{E028}";
    pub const SG556: &str = "\u{E029}";
    pub const AK47: &str = "\u{E02A}";
    pub const G3SG1: &str = "\u{E02B}";
    pub const SCAR20: &str = "\u{E02C}";
    pub const AWP: &str = "\u{E02D}";
    pub const KNIFE_T: &str = "\u{E02E}";
    pub const KNIFE_CT: &str = "\u{E02F}";

    pub const SSG08: &str = "\u{E030}";
    pub const XM1014: &str = "\u{E031}";
    pub const SAWEDOFF: &str = "\u{E032}";
    pub const MAG7: &str = "\u{E033}";
    pub const NOVA: &str = "\u{E034}";
    pub const NEGEV: &str = "\u{E035}";
    pub const M249: &str = "\u{E036}";
    pub const TASER: &str = "\u{E037}";
    pub const FLASHBANG: &str = "\u{E038}";
    pub const FRAG_GRENADE: &str = "\u{E039}";
    pub const SMOKEGRENADE: &str = "\u{E03A}";
    pub const MOLOTOV: &str = "\u{E03B}";
    pub const DECOY: &str = "\u{E03C}";
    pub const INCGRENADE: &str = "\u{E03D}";
    pub const C4: &str = "\u{E03E}";
    pub const KEVLAR: &str = "\u{E03F}";
    pub const ASSAULTSUIT: &str = "\u{E040}";
    pub const CUTTERS: &str = "\u{E041}";
    pub const DEFUSER: &str = "\u{E042}";

    pub const SCOPE: &str = "\u{E043}";
    pub const LIGHT: &str = "\u{E044}";
    pub const WRENCH: &str = "\u{E045}";
    pub const GEARS: &str = "\u{E046}";
}

/// Maps CS2 `m_iItemDefinitionIndex` (`i16`) to `(display_name, icon_glyph)`.
pub fn weapon_info(item_index: i16) -> (&'static str, &'static str) {
    use weapon_icons as ic;
    match item_index {
        1 => ("Deagle", ic::DEAGLE),
        2 => ("Dual Berettas", ic::ELITE),
        3 => ("Five-Seven", ic::FIVESEVEN),
        4 => ("Glock-18", ic::GLOCK),
        7 => ("AK-47", ic::AK47),
        8 => ("AUG", ic::AUG),
        9 => ("AWP", ic::AWP),
        10 => ("FAMAS", ic::FAMAS),
        11 => ("G3SG1", ic::G3SG1),
        13 => ("Galil AR", ic::GALILAR),
        14 => ("M249", ic::M249),
        16 => ("M4A1", ic::M4A1),
        17 => ("MAC-10", ic::MAC10),
        19 => ("P90", ic::P90),
        20 => ("zone_repulsor", ic::UNKNOWN),
        23 => ("MP5-SD", ic::UNKNOWN),
        24 => ("UMP-45", ic::UMP45),
        25 => ("XM1014", ic::XM1014),
        26 => ("PP-Bizon", ic::BIZON),
        27 => ("MAG-7", ic::MAG7),
        28 => ("Negev", ic::NEGEV),
        29 => ("Sawed-Off", ic::SAWEDOFF),
        30 => ("Tec-9", ic::TEC9),
        31 => ("Zeus x27", ic::TASER),
        32 => ("P2000", ic::HKP2000),
        33 => ("MP7", ic::MP7),
        34 => ("MP9", ic::MP9),
        35 => ("Nova", ic::NOVA),
        36 => ("P250", ic::P250),
        37 => ("shield", ic::UNKNOWN),
        38 => ("SCAR-20", ic::SCAR20),
        39 => ("SG 556", ic::SG556),
        40 => ("SSG 08", ic::SSG08),
        41 => ("knifegg", ic::UNKNOWN),
        42 => ("Knife", ic::KNIFE_CT),
        43 => ("Flashbang", ic::FLASHBANG),
        44 => ("HE Grenade", ic::FRAG_GRENADE),
        45 => ("Smoke Grenade", ic::SMOKEGRENADE),
        46 => ("Molotov", ic::MOLOTOV),
        47 => ("Decoy", ic::DECOY),
        48 => ("Incendiary Grenade", ic::INCGRENADE),
        49 => ("C4", ic::C4),
        50 => ("Kevlar", ic::KEVLAR),
        51 => ("Kevlar with helmet", ic::ASSAULTSUIT),
        52 => ("heavyassaultsuit", ic::UNKNOWN),
        54 => ("nvg", ic::UNKNOWN),
        55 => ("Defuser", ic::DEFUSER),
        56 => ("cutters", ic::CUTTERS),
        57 => ("Healthshot", ic::UNKNOWN),
        59 => ("Knife", ic::KNIFE_T),
        60 => ("M4A1-S", ic::M4A1_SILENCER),
        61 => ("USP-S", ic::USP_SILENCER),
        63 => ("CZ75A", ic::CZ75A),
        64 => ("Revolver", ic::REVOLVER),
        68 => ("tagrenade", ic::UNKNOWN),
        69 => ("Fists", ic::UNKNOWN),
        70 => ("breachcharge", ic::UNKNOWN),
        72 => ("tablet", ic::UNKNOWN),
        74 => ("melee", ic::UNKNOWN),
        75 => ("axe", ic::UNKNOWN),
        76 => ("hammer", ic::UNKNOWN),
        78 => ("spanner", ic::UNKNOWN),
        80 => ("knife_ghost", ic::KNIFE_T),
        81 => ("firebomb", ic::UNKNOWN),
        82 => ("diversion", ic::UNKNOWN),
        83 => ("Grenade", ic::FRAG_GRENADE),
        84 => ("snowball", ic::UNKNOWN),
        85 => ("bumpmine", ic::UNKNOWN),
        500 => ("Bayonet", ic::KNIFE_BAYONET),
        503 => ("Classic Knife", ic::KNIFE_CSS),
        505 => ("Flip Knife", ic::KNIFE_FLIP),
        506 => ("Gut Knife", ic::KNIFE_GUT),
        507 => ("Karambit", ic::KNIFE_KARAMBIT),
        508 => ("M9 Bayonet", ic::KNIFE_M9_BAYONET),
        509 => ("Huntsman Knife", ic::KNIFE_TACTICAL),
        512 => ("Falchion Knife", ic::KNIFE_FALCHION),
        514 => ("Bowie Knife", ic::KNIFE_BOWIE),
        515 => ("Butterfly Knife", ic::KNIFE_BUTTERFLY),
        516 => ("Shadow Daggers", ic::KNIFE_PUSH),
        517 => ("Paracord Knife", ic::KNIFE_CORD),
        518 => ("Survival Knife", ic::KNIFE_CANIS),
        519 => ("Ursus Knife", ic::KNIFE_URSUS),
        520 => ("Navaja Knife", ic::KNIFE_GYPSY_JACKKNIFE),
        521 => ("Nomad Knife", ic::KNIFE_OUTDOOR),
        522 => ("Stiletto Knife", ic::KNIFE_STILLETO),
        523 => ("Talon Knife", ic::KNIFE_WIDOWMAKER),
        525 => ("Skeleton Knife", ic::KNIFE_SKELETON),
        526 => ("Kukri Knife", ic::KNIFE_KUKRI),
        -1 => ("unknown", ic::SCOPE),
        -2 => ("unknown", ic::LIGHT),
        -3 => ("unknown", ic::WRENCH),
        -4 => ("unknown", ic::GEARS),
        _ => ("unknown", ic::UNKNOWN),
    }
}

/// Weapon item definition indexes offered by the in-menu skin selector.
///
/// This is a convenience list; `weapon_info` remains the source of truth for
/// names and icons and also handles every other index.
pub const WEAPON_INDICES: &[i16] = &[
    1, 2, 3, 4, 7, 8, 9, 10, 11, 13, 14, 16, 17, 19, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33,
    34, 35, 36, 38, 39, 40, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51, 55, 59, 60, 61, 63, 64, 80,
    500, 503, 505, 506, 507, 508, 509, 512, 514, 515, 516, 517, 518, 519, 520, 521, 522, 523, 525,
    526,
];
