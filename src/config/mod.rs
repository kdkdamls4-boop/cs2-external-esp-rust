use std::collections::{HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use parking_lot::{Mutex, RwLock};
use serde::{Deserialize, Serialize};
use tracing::{info, warn};

use crate::core::engine::types::{Color, Vec2};

pub const DEFAULT_CONFIG_PATH: &str = "config.json";
pub const CONFIG_DIR: &str = "configs";
pub const DEFAULT_PROFILE_NAME: &str = "default";
pub const ACTIVE_PROFILE_FILE: &str = ".active";
pub const SCHEMA_VERSION: u32 = 1;

const SAVE_DEBOUNCE_DURATION: Duration = Duration::from_millis(300);
const MAX_PROFILE_NAME_LEN: usize = 64;

static TMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(0);

fn default_schema_version() -> u32 {
    SCHEMA_VERSION
}

/// Resolves the default `config.json` path relative to the executable directory,
/// falling back to the current working directory if the executable path is unavailable.
pub fn default_config_path() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join(DEFAULT_CONFIG_PATH)))
        .unwrap_or_else(|| PathBuf::from(DEFAULT_CONFIG_PATH))
}

#[derive(Debug, Default, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemePreset {
    #[default]
    Default,
    Midnight,
    Light,
    Matrix,
}

impl ThemePreset {
    pub const ALL: [ThemePreset; 4] = [
        ThemePreset::Default,
        ThemePreset::Midnight,
        ThemePreset::Light,
        ThemePreset::Matrix,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ThemePreset::Default => "Default",
            ThemePreset::Midnight => "Midnight",
            ThemePreset::Light => "Light",
            ThemePreset::Matrix => "Matrix",
        }
    }
}

/// Per-weapon skin labels shown by the ESP overlay.
///
/// The key is the CS2 `m_iItemDefinitionIndex`; the value is the label displayed
/// instead of the base weapon name. The overlay cannot modify in-game weapon
/// models, this only changes its own ESP drawing.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SkinConfig {
    /// Maps a weapon item definition index to its skin label.
    #[serde(default)]
    pub weapon_overrides: HashMap<i16, String>,
    /// Optional custom color override per weapon index. When present, this
    /// overrides the skin's default rarity color in the ESP overlay.
    #[serde(default)]
    pub custom_colors: HashMap<i16, Color>,
    /// Enables the in-game skinchanger (writes fallback paint kit data to game memory).
    #[serde(default)]
    pub changer_enabled: bool,
    /// Wear value applied by the skinchanger (0.0 = Factory New, 1.0 = Battle-Scarred).
    #[serde(default = "default_changer_wear")]
    pub changer_wear: f32,
    /// Pattern seed applied by the skinchanger.
    #[serde(default)]
    pub changer_seed: u32,
    /// Maps a weapon item definition index to the paint kit ID applied in-game.
    /// Only BOTH the weapon and paint kit need to be valid for the skinchanger to act.
    #[serde(default)]
    pub changer_paint_kits: HashMap<i16, u32>,
}

pub fn default_changer_wear() -> f32 {
    0.05
}

impl Default for SkinConfig {
    fn default() -> Self {
        Self {
            weapon_overrides: HashMap::new(),
            custom_colors: HashMap::new(),
            changer_enabled: false,
            changer_wear: default_changer_wear(),
            changer_seed: 0,
            changer_paint_kits: HashMap::new(),
        }
    }
}

impl SkinConfig {
    /// Returns the skin label assigned to `item_index`, if any.
    pub fn skin_for(&self, item_index: i16) -> Option<&str> {
        self.weapon_overrides.get(&item_index).map(String::as_str)
    }

    /// Returns the custom color override for `item_index`, if any.
    pub fn custom_color_for(&self, item_index: i16) -> Option<Color> {
        self.custom_colors.get(&item_index).copied()
    }

    /// Sets a custom color override for `item_index`.
    pub fn set_custom_color(&mut self, item_index: i16, color: Color) {
        self.custom_colors.insert(item_index, color);
    }

    /// Removes the custom color override for `item_index`.
    pub fn remove_custom_color(&mut self, item_index: i16) {
        self.custom_colors.remove(&item_index);
    }

    /// Removes the skin override for `item_index` (label, paint kit and custom color).
    pub fn remove(&mut self, item_index: i16) {
        self.weapon_overrides.remove(&item_index);
        self.changer_paint_kits.remove(&item_index);
        self.custom_colors.remove(&item_index);
    }

    /// Removes all skin overrides, paint kits and custom colors.
    pub fn clear(&mut self) {
        self.weapon_overrides.clear();
        self.changer_paint_kits.clear();
        self.custom_colors.clear();
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    pub enabled: bool,
    pub esp: EspConfig,
    pub world: WorldConfig,
    #[serde(default)]
    pub combat: CombatConfig,
    #[serde(rename = "utils")]
    pub settings: UtilsConfig,
    #[serde(skip)]
    pub dev: DevConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            enabled: true,
            esp: EspConfig::default(),
            world: WorldConfig::default(),
            combat: CombatConfig::default(),
            settings: UtilsConfig::default(),
            dev: DevConfig::default(),
        }
    }
}

fn sanitize_f32(value: &mut f32, default: f32, min: f32, max: f32) {
    if !value.is_finite() {
        *value = default;
    } else {
        *value = value.clamp(min, max);
    }
}

fn sanitize_color(color: &mut Color, default: Color) {
    sanitize_f32(&mut color.r, default.r, 0.0, 1.0);
    sanitize_f32(&mut color.g, default.g, 0.0, 1.0);
    sanitize_f32(&mut color.b, default.b, 0.0, 1.0);
    sanitize_f32(&mut color.a, default.a, 0.0, 1.0);
}

fn sanitize_vec2(vec: &mut Vec2, default: Vec2, min: Vec2, max: Vec2) {
    sanitize_f32(&mut vec.x, default.x, min.x, max.x);
    sanitize_f32(&mut vec.y, default.y, min.y, max.y);
}

impl Config {
    /// Clamps numeric fields and replaces non-finite values with safe defaults.
    pub fn sanitize(&mut self) {
        if self.schema_version == 0 {
            self.schema_version = SCHEMA_VERSION;
        }

        let def = Config::default();

        // ESP colors
        sanitize_color(&mut self.esp.bomb_color, def.esp.bomb_color);
        sanitize_color(&mut self.esp.colors.box_team, def.esp.colors.box_team);
        sanitize_color(&mut self.esp.colors.box_enemy, def.esp.colors.box_enemy);
        sanitize_color(
            &mut self.esp.colors.skeleton_team,
            def.esp.colors.skeleton_team,
        );
        sanitize_color(
            &mut self.esp.colors.skeleton_enemy,
            def.esp.colors.skeleton_enemy,
        );
        sanitize_color(
            &mut self.esp.colors.tracker_team,
            def.esp.colors.tracker_team,
        );
        sanitize_color(
            &mut self.esp.colors.tracker_enemy,
            def.esp.colors.tracker_enemy,
        );
        sanitize_color(&mut self.esp.colors.tracer_team, def.esp.colors.tracer_team);
        sanitize_color(
            &mut self.esp.colors.tracer_enemy,
            def.esp.colors.tracer_enemy,
        );

        let df = &def.esp.colors.flags;
        let cf = &mut self.esp.colors.flags;
        sanitize_color(&mut cf.flashed_team, df.flashed_team);
        sanitize_color(&mut cf.flashed_enemy, df.flashed_enemy);
        sanitize_color(&mut cf.reloading_team, df.reloading_team);
        sanitize_color(&mut cf.reloading_enemy, df.reloading_enemy);
        sanitize_color(&mut cf.defusing_team, df.defusing_team);
        sanitize_color(&mut cf.defusing_enemy, df.defusing_enemy);
        sanitize_color(&mut cf.scoped_team, df.scoped_team);
        sanitize_color(&mut cf.scoped_enemy, df.scoped_enemy);
        sanitize_color(&mut cf.c4_team, df.c4_team);
        sanitize_color(&mut cf.c4_enemy, df.c4_enemy);

        // ESP style
        sanitize_f32(
            &mut self.esp.style.box_thickness,
            def.esp.style.box_thickness,
            0.5,
            10.0,
        );
        sanitize_f32(
            &mut self.esp.style.skeleton_thickness,
            def.esp.style.skeleton_thickness,
            0.5,
            10.0,
        );
        sanitize_f32(
            &mut self.esp.style.head_tracker_radius,
            def.esp.style.head_tracker_radius,
            0.5,
            20.0,
        );
        sanitize_f32(
            &mut self.esp.style.flag_font_size,
            def.esp.style.flag_font_size,
            6.0,
            48.0,
        );
        sanitize_f32(
            &mut self.esp.style.global_alpha,
            def.esp.style.global_alpha,
            0.05,
            1.0,
        );

        // Viewmodel
        sanitize_f32(
            &mut self.esp.viewmodel.fov,
            def.esp.viewmodel.fov,
            20.0,
            150.0,
        );
        sanitize_f32(
            &mut self.esp.viewmodel.offset_x,
            def.esp.viewmodel.offset_x,
            -20.0,
            20.0,
        );
        sanitize_f32(
            &mut self.esp.viewmodel.offset_y,
            def.esp.viewmodel.offset_y,
            -20.0,
            20.0,
        );
        sanitize_f32(
            &mut self.esp.viewmodel.offset_z,
            def.esp.viewmodel.offset_z,
            -20.0,
            20.0,
        );
        sanitize_f32(
            &mut self.esp.viewmodel.roll,
            def.esp.viewmodel.roll,
            -180.0,
            180.0,
        );
        sanitize_f32(
            &mut self.esp.viewmodel.yaw,
            def.esp.viewmodel.yaw,
            -180.0,
            180.0,
        );
        sanitize_f32(
            &mut self.esp.viewmodel.pitch,
            def.esp.viewmodel.pitch,
            -180.0,
            180.0,
        );

        // Skin custom colors
        let default_colors = &def.esp.skins.custom_colors;
        for color in self.esp.skins.custom_colors.values_mut() {
            sanitize_color(
                color,
                *default_colors.values().next().unwrap_or(&Color::WHITE),
            );
        }

        // Skinchanger
        sanitize_f32(
            &mut self.esp.skins.changer_wear,
            def.esp.skins.changer_wear,
            0.0,
            1.0,
        );
        self.esp
            .skins
            .changer_paint_kits
            .retain(|&index, paint_kit| index > 0 && *paint_kit < 100_000);

        // Combat
        sanitize_f32(&mut self.combat.aim_fov, def.combat.aim_fov, 1.0, 2000.0);
        sanitize_f32(
            &mut self.combat.aim_smoothing,
            def.combat.aim_smoothing,
            1.0,
            50.0,
        );
        sanitize_f32(
            &mut self.combat.aim_max_distance,
            def.combat.aim_max_distance,
            0.0,
            20_000.0,
        );
        sanitize_f32(
            &mut self.combat.trigger_fov,
            def.combat.trigger_fov,
            0.5,
            200.0,
        );
        self.combat.trigger_delay_ms = self.combat.trigger_delay_ms.min(2000);
        sanitize_f32(
            &mut self.combat.rcs_strength,
            def.combat.rcs_strength,
            0.0,
            5.0,
        );

        // World
        sanitize_f32(
            &mut self.world.darkness.amount,
            def.world.darkness.amount,
            0.0,
            1.0,
        );
        sanitize_color(&mut self.world.fog.color, def.world.fog.color);
        sanitize_f32(&mut self.world.fog.density, def.world.fog.density, 0.0, 1.0);
        sanitize_f32(
            &mut self.world.fog.start,
            def.world.fog.start,
            0.0,
            50_000.0,
        );
        sanitize_f32(&mut self.world.fog.end, def.world.fog.end, 0.0, 50_000.0);
        if self.world.fog.start > self.world.fog.end {
            self.world.fog.end = self.world.fog.start;
        }
        sanitize_color(&mut self.world.sky.color, def.world.sky.color);

        let pos_min = Vec2::new(-10_000.0, -10_000.0);
        let pos_max = Vec2::new(20_000.0, 20_000.0);
        sanitize_vec2(
            &mut self.world.spectators.pos,
            def.world.spectators.pos,
            pos_min,
            pos_max,
        );
        sanitize_vec2(
            &mut self.world.bomb.pos,
            def.world.bomb.pos,
            pos_min,
            pos_max,
        );

        sanitize_f32(
            &mut self.world.radar.range,
            def.world.radar.range,
            100.0,
            20_000.0,
        );
        sanitize_vec2(
            &mut self.world.radar.pos,
            def.world.radar.pos,
            pos_min,
            pos_max,
        );
        sanitize_vec2(
            &mut self.world.radar.size,
            def.world.radar.size,
            Vec2::new(60.0, 60.0),
            Vec2::new(2_000.0, 2_000.0),
        );
        sanitize_color(&mut self.world.radar.team_color, def.world.radar.team_color);
        sanitize_color(
            &mut self.world.radar.enemy_color,
            def.world.radar.enemy_color,
        );

        self.world.velocity.sample_rate = self.world.velocity.sample_rate.clamp(1, 240);
        sanitize_f32(
            &mut self.world.velocity.sample_length,
            def.world.velocity.sample_length,
            0.5,
            60.0,
        );
        sanitize_vec2(
            &mut self.world.velocity.size,
            def.world.velocity.size,
            Vec2::new(80.0, 40.0),
            Vec2::new(2_000.0, 2_000.0),
        );
        sanitize_vec2(
            &mut self.world.velocity.pos,
            def.world.velocity.pos,
            pos_min,
            pos_max,
        );
    }
}

/// Bone targeted by the aimbot.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AimTarget {
    #[default]
    Head,
    Chest,
    Nearest,
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ActivationMode {
    #[default]
    Hold,
    Toggle,
    AlwaysOn,
}

impl ActivationMode {
    pub const ALL: [ActivationMode; 3] = [ActivationMode::Hold, ActivationMode::Toggle, ActivationMode::AlwaysOn];
    pub fn label(self) -> &'static str {
        match self {
            ActivationMode::Hold => "Hold",
            ActivationMode::Toggle => "Toggle",
            ActivationMode::AlwaysOn => "Always On",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TriggerActivationMode {
    #[default]
    Hold,
    Toggle,
    AlwaysOn,
    LButton,
}

impl TriggerActivationMode {
    pub const ALL: [TriggerActivationMode; 4] = [
        TriggerActivationMode::Hold,
        TriggerActivationMode::Toggle,
        TriggerActivationMode::AlwaysOn,
        TriggerActivationMode::LButton,
    ];
    pub fn label(self) -> &'static str {
        match self {
            TriggerActivationMode::Hold => "Hold",
            TriggerActivationMode::Toggle => "Toggle",
            TriggerActivationMode::AlwaysOn => "Always On",
            TriggerActivationMode::LButton => "Hold LButton",
        }
    }
}

impl AimTarget {
    pub const ALL: [AimTarget; 3] = [AimTarget::Head, AimTarget::Chest, AimTarget::Nearest];

    pub fn label(self) -> &'static str {
        match self {
            AimTarget::Head => "Head",
            AimTarget::Chest => "Chest",
            AimTarget::Nearest => "Nearest",
        }
    }
}

/// External combat helpers (aimbot, triggerbot and recoil control).
///
/// These work purely through synthetic mouse input and the read-only ESP
/// snapshot; no game memory is modified by this section.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CombatConfig {
    pub enabled: bool,
    pub aimbot: bool,
    /// Virtual-key code that must be held to activate the aimbot (0 = always on).
    pub aim_key: u8,
    /// Aim assist radius around the crosshair in screen pixels.
    pub aim_fov: f32,
    /// Higher values make the aim movement slower and smoother (1 = instant).
    pub aim_smoothing: f32,
    pub aim_target: AimTarget,
    pub aim_team: bool,
    pub aim_visible_only: bool,
    /// Maximum target distance in world units (0 = unlimited).
    pub aim_max_distance: f32,
    pub aim_show_fov: bool,
    pub triggerbot: bool,
    /// Virtual-key code held to activate the triggerbot (0 = always on).
    pub trigger_key: u8,
    /// Crosshair radius in screen pixels for triggering a shot.
    pub trigger_fov: f32,
    pub trigger_delay_ms: u32,
    pub trigger_team: bool,
    pub rcs: bool,
    pub rcs_strength: f32,
    pub aim_mode: ActivationMode,
    pub trigger_mode: TriggerActivationMode,
}

impl Default for CombatConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            aimbot: false,
            aim_key: 0x12,
            aim_fov: 110.0,
            aim_smoothing: 2.5,
            aim_target: AimTarget::Head,
            aim_team: false,
            aim_visible_only: false,
            aim_max_distance: 0.0,
            aim_show_fov: true,
            triggerbot: false,
            trigger_key: 0x06,
            trigger_fov: 6.0,
            trigger_delay_ms: 30,
            trigger_team: false,
            rcs: false,
            rcs_strength: 1.0,
            aim_mode: ActivationMode::Hold,
            trigger_mode: TriggerActivationMode::Hold,
        }
    }
}

/// Controls how skin information is displayed in the ESP overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SkinDisplayFormat {
    IconOnly,
    NameOnly,
    #[default]
    IconAndName,
}

impl SkinDisplayFormat {
    pub const ALL: [SkinDisplayFormat; 3] = [
        SkinDisplayFormat::IconOnly,
        SkinDisplayFormat::NameOnly,
        SkinDisplayFormat::IconAndName,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SkinDisplayFormat::IconOnly => "Icon only",
            SkinDisplayFormat::NameOnly => "Name only",
            SkinDisplayFormat::IconAndName => "Icon + name",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct EspConfig {
    pub team: bool,
    #[serde(rename = "box")]
    pub box_esp: bool,
    pub armor: bool,
    pub health: bool,
    pub skeleton: bool,
    pub head_tracker: bool,
    pub health_number: bool,
    pub spotted: bool,
    pub bomb: bool,
    pub bomb_color: Color,
    pub tracers: bool,
    pub flags: EspFlagsConfig,
    pub colors: EspColorsConfig,
    pub style: EspStyleConfig,
    pub skins: SkinConfig,
    #[serde(default)]
    pub viewmodel: ViewModelConfig,
    #[serde(default)]
    pub skin_display_format: SkinDisplayFormat,
}

impl Default for EspConfig {
    fn default() -> Self {
        Self {
            team: true,
            box_esp: true,
            armor: true,
            health: true,
            skeleton: true,
            head_tracker: true,
            health_number: false,
            spotted: false,
            bomb: true,
            bomb_color: Color::rgba(1.0, 0.84, 0.0, 1.0),
            tracers: false,
            flags: EspFlagsConfig::default(),
            colors: EspColorsConfig::default(),
            style: EspStyleConfig::default(),
            skins: SkinConfig::default(),
            viewmodel: ViewModelConfig::default(),
            skin_display_format: SkinDisplayFormat::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct EspFlagsConfig {
    pub name: bool,
    pub ping: bool,
    pub weapon: bool,
    pub skin: bool,
    pub ammo: bool,
    pub reloading: bool,
    pub defusing: bool,
    pub money: bool,
    pub flashed: bool,
    pub scoped: bool,
    pub has_c4: bool,
}

impl Default for EspFlagsConfig {
    fn default() -> Self {
        Self {
            name: true,
            ping: false,
            weapon: false,
            skin: true,
            ammo: false,
            reloading: false,
            defusing: false,
            money: false,
            flashed: false,
            scoped: false,
            has_c4: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct EspColorsConfig {
    pub box_team: Color,
    pub box_enemy: Color,
    pub skeleton_team: Color,
    pub skeleton_enemy: Color,
    pub tracker_team: Color,
    pub tracker_enemy: Color,
    pub tracer_team: Color,
    pub tracer_enemy: Color,
    pub flags: EspFlagColorsConfig,
}

impl Default for EspColorsConfig {
    fn default() -> Self {
        Self {
            box_team: Color::rgba(0.0, 1.0, 0.29, 0.5),
            box_enemy: Color::rgba(1.0, 0.0, 0.0, 0.5),
            skeleton_team: Color::rgba(0.0, 1.0, 0.0, 0.5),
            skeleton_enemy: Color::rgba(1.0, 0.0, 0.0, 0.5),
            tracker_team: Color::rgba(1.0, 1.0, 1.0, 0.3),
            tracker_enemy: Color::rgba(1.0, 1.0, 1.0, 0.3),
            tracer_team: Color::rgba(0.0, 1.0, 0.0, 0.5),
            tracer_enemy: Color::rgba(1.0, 0.0, 0.0, 0.5),
            flags: EspFlagColorsConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct EspFlagColorsConfig {
    #[serde(alias = "blinded_team")]
    pub flashed_team: Color,
    #[serde(alias = "blinded_enemy")]
    pub flashed_enemy: Color,
    pub reloading_team: Color,
    pub reloading_enemy: Color,
    pub defusing_team: Color,
    pub defusing_enemy: Color,
    pub scoped_team: Color,
    pub scoped_enemy: Color,
    pub c4_team: Color,
    pub c4_enemy: Color,
}

impl Default for EspFlagColorsConfig {
    fn default() -> Self {
        Self {
            flashed_team: Color::rgba(1.0, 1.0, 1.0, 0.5),
            flashed_enemy: Color::rgba(1.0, 1.0, 1.0, 0.8),
            reloading_team: Color::rgba(1.0, 1.0, 1.0, 0.5),
            reloading_enemy: Color::rgba(1.0, 1.0, 1.0, 0.8),
            defusing_team: Color::rgba(1.0, 1.0, 1.0, 0.5),
            defusing_enemy: Color::rgba(1.0, 1.0, 1.0, 0.8),
            scoped_team: Color::rgba(1.0, 1.0, 1.0, 0.5),
            scoped_enemy: Color::rgba(1.0, 1.0, 1.0, 0.8),
            c4_team: Color::rgba(1.0, 0.84, 0.0, 1.0),
            c4_enemy: Color::rgba(1.0, 0.84, 0.0, 1.0),
        }
    }
}

/// Visual style settings for ESP rendering (line thickness, font size, alpha).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct EspStyleConfig {
    pub box_thickness: f32,
    pub skeleton_thickness: f32,
    pub head_tracker_radius: f32,
    pub flag_font_size: f32,
    pub global_alpha: f32,
}

impl Default for EspStyleConfig {
    fn default() -> Self {
        Self {
            box_thickness: 1.0,
            skeleton_thickness: 1.5,
            head_tracker_radius: 1.0,
            flag_font_size: 12.0,
            global_alpha: 1.0,
        }
    }
}

/// Viewmodel customization (FOV and view/offset angles for the local player's weapon).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct ViewModelConfig {
    pub enabled: bool,
    pub fov: f32,
    pub offset_x: f32,
    pub offset_y: f32,
    pub offset_z: f32,
    pub roll: f32,
    pub yaw: f32,
    pub pitch: f32,
}

impl Default for ViewModelConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            fov: 60.0,
            offset_x: 0.0,
            offset_y: 0.0,
            offset_z: 0.0,
            roll: 0.0,
            yaw: 0.0,
            pitch: 0.0,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WorldConfig {
    pub spectators: SpectatorsConfig,
    pub bomb: BombWorldConfig,
    pub crosshair: CrosshairConfig,
    pub radar: RadarConfig,
    pub velocity: VelocityConfig,
    pub darkness: WorldDarknessConfig,
    pub fog: CustomFogConfig,
    pub sky: CustomSkyConfig,
}

/// Darkens the game world overlay (external dimming, not internal light change).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct WorldDarknessConfig {
    pub enabled: bool,
    pub amount: f32,
}

impl Default for WorldDarknessConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            amount: 0.5,
        }
    }
}

/// Custom fog overlay color and density.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomFogConfig {
    pub enabled: bool,
    pub color: Color,
    pub density: f32,
    pub start: f32,
    pub end: f32,
}

impl Default for CustomFogConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            color: Color::rgba(0.0, 0.0, 0.0, 0.3),
            density: 0.5,
            start: 100.0,
            end: 5000.0,
        }
    }
}

/// Custom sky tint overlay.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomSkyConfig {
    pub enabled: bool,
    pub color: Color,
}

impl Default for CustomSkyConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            color: Color::rgba(0.1, 0.1, 0.2, 0.5),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SpectatorsConfig {
    pub enabled: bool,
    pub detailed: bool,
    pub self_only: bool,
    pub pos: Vec2,
}

impl Default for SpectatorsConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            detailed: false,
            self_only: true,
            pos: Vec2::new(10.0, 100.0),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BombWorldConfig {
    pub location: bool,
    pub timer: bool,
    pub hud: bool,
    pub pos: Vec2,
}

impl Default for BombWorldConfig {
    fn default() -> Self {
        Self {
            location: true,
            timer: true,
            hud: false,
            pos: Vec2::new(10.0, 300.0),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CrosshairConfig {
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct RadarConfig {
    pub enabled: bool,
    pub no_rotate: bool,
    pub range: f32,
    pub pos: Vec2,
    pub size: Vec2,
    pub clamp_to_edge: bool,
    pub team_color: Color,
    pub enemy_color: Color,
}

impl Default for RadarConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            no_rotate: false,
            range: 2000.0,
            pos: Vec2::new(10.0, 10.0),
            size: Vec2::new(200.0, 200.0),
            clamp_to_edge: true,
            team_color: Color::rgba(0.0, 220.0 / 255.0, 80.0 / 255.0, 1.0),
            enemy_color: Color::rgba(220.0 / 255.0, 50.0 / 255.0, 50.0 / 255.0, 1.0),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct VelocityConfig {
    pub enabled: bool,
    pub sample_rate: i32,
    pub sample_length: f32,
    pub size: Vec2,
    pub pos: Vec2,
}

impl Default for VelocityConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            sample_rate: 35,
            sample_length: 5.0,
            size: Vec2::new(400.0, 100.0),
            pos: Vec2::new(10.0, 400.0),
        }
    }
}

/// Virtual-key code for the panic hotkey (default: `VK_HOME` = 0x24).
pub const DEFAULT_PANIC_KEY: u8 = 0x24;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct UtilsConfig {
    pub watermark: bool,
    pub streamproof: bool,
    pub vsync: bool,
    pub free_cpu: bool,
    pub theme: ThemePreset,
    pub panic_key: u8,
}

impl Default for UtilsConfig {
    fn default() -> Self {
        Self {
            watermark: true,
            streamproof: false,
            vsync: false,
            free_cpu: true,
            theme: ThemePreset::Default,
            panic_key: DEFAULT_PANIC_KEY,
        }
    }
}

#[derive(Debug, Clone)]
pub struct DevConfig {
    pub console: bool,
    pub cache_refresh_rate_ms: u64,
    pub force_show_flags: bool,
    pub show_debug_window: bool,
}

impl Default for DevConfig {
    fn default() -> Self {
        Self {
            console: true,
            cache_refresh_rate_ms: 1,
            force_show_flags: false,
            show_debug_window: cfg!(debug_assertions),
        }
    }
}

/// A named configuration profile.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfigProfile {
    pub name: String,
    pub config: Config,
}

impl ConfigProfile {
    pub fn new(name: impl Into<String>, config: Config) -> Self {
        Self {
            name: name.into(),
            config,
        }
    }
}

/// Validates that a profile name is safe to use as a filename on Windows and Unix.
pub fn validate_profile_name(name: &str) -> anyhow::Result<()> {
    if name.is_empty() || name.trim().is_empty() {
        anyhow::bail!("Profile name cannot be empty");
    }
    if name.chars().count() > MAX_PROFILE_NAME_LEN {
        anyhow::bail!("Profile name exceeds maximum length of {MAX_PROFILE_NAME_LEN} characters");
    }
    if name == "." || name == ".." || name.contains("..") {
        anyhow::bail!("Profile name cannot contain '..'");
    }
    if name.ends_with('.') || name.ends_with(' ') {
        anyhow::bail!("Profile name cannot end with a dot or space");
    }
    if name.chars().any(|c| {
        matches!(c, '/' | '\\' | '<' | '>' | ':' | '"' | '|' | '?' | '*') || c.is_control()
    }) {
        anyhow::bail!("Profile name contains invalid path or control characters");
    }

    let stem = name
        .split('.')
        .next()
        .unwrap_or(name)
        .trim_end_matches(' ')
        .to_ascii_uppercase();
    let is_reserved = matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || matches!(
        stem.as_bytes(),
        [b'C', b'O', b'M', b'1'..=b'9'] | [b'L', b'P', b'T', b'1'..=b'9']
    );
    if is_reserved {
        anyhow::bail!("Profile name '{name}' is reserved on Windows");
    }

    Ok(())
}

fn unix_timestamp_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn backup_corrupt_file(path: &Path) {
    let ts = unix_timestamp_secs();
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("config.json");
    let mut backup_path = path.with_file_name(format!("{file_name}.corrupt.{ts}.bak"));
    let mut counter: u32 = 1;
    while backup_path.exists() {
        backup_path = path.with_file_name(format!("{file_name}.corrupt.{ts}.{counter}.bak"));
        counter += 1;
    }
    match fs::rename(path, &backup_path) {
        Ok(()) => warn!(
            "Backed up corrupt config '{}' to '{}'",
            path.display(),
            backup_path.display()
        ),
        Err(err) => warn!(
            "Failed to back up corrupt config '{}' to '{}': {err}",
            path.display(),
            backup_path.display()
        ),
    }
}

fn atomic_write(path: &Path, contents: &[u8]) -> anyhow::Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("config");
    let pid = std::process::id();

    let mut tmp_path = None;
    let mut file = None;
    let mut last_create_err = None;
    for _ in 0..8 {
        let seq = TMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let candidate = path.with_file_name(format!(".{file_name}.{pid}.{seq}.tmp"));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(f) => {
                tmp_path = Some(candidate);
                file = Some(f);
                break;
            }
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
                last_create_err = Some(err);
                continue;
            }
            Err(err) => return Err(err.into()),
        }
    }

    let (Some(tmp_path), Some(mut file)) = (tmp_path, file) else {
        return Err(last_create_err
            .expect("create_new attempts exhausted on AlreadyExists")
            .into());
    };

    let write_res = (|| -> anyhow::Result<()> {
        file.write_all(contents)?;
        file.sync_all()?;
        drop(file);

        let mut last_err = None;
        for attempt in 0..3 {
            match fs::rename(&tmp_path, path) {
                Ok(()) => return Ok(()),
                Err(err) => {
                    last_err = Some(err);
                    if attempt < 2 {
                        std::thread::sleep(Duration::from_millis(15));
                    }
                }
            }
        }
        Err(last_err.expect("rename attempts failed").into())
    })();

    if write_res.is_err() {
        let _ = fs::remove_file(&tmp_path);
    }

    write_res
}

fn find_profile_key<'a>(profiles: &'a HashMap<String, Config>, name: &str) -> Option<&'a str> {
    if let Some((k, _)) = profiles.get_key_value(name) {
        return Some(k.as_str());
    }
    let needle = name.to_lowercase();
    profiles
        .keys()
        .find(|k| k.to_lowercase() == needle)
        .map(String::as_str)
}

fn truncate_to_chars(s: &str, max_chars: usize) -> &str {
    match s.char_indices().nth(max_chars) {
        Some((idx, _)) => &s[..idx],
        None => s,
    }
}

struct ConfigState {
    profiles: HashMap<String, Config>,
    active_profile: String,
    profile_revision: u64,
}

enum SaveCommand {
    Dirty,
    Flush(mpsc::Sender<()>),
    Shutdown,
}

struct SaverHandle {
    tx: mpsc::Sender<SaveCommand>,
    worker: Mutex<Option<std::thread::JoinHandle<()>>>,
}

impl Drop for SaverHandle {
    fn drop(&mut self) {
        let _ = self.tx.send(SaveCommand::Shutdown);
        if let Some(handle) = self.worker.lock().take() {
            let _ = handle.join();
        }
    }
}

/// Thread-safe configuration store with multiple named profiles, atomic JSON persistence,
/// debounced background saving, and strict lock ordering (`io_lock` -> `state`).
#[derive(Clone)]
pub struct ConfigStore {
    state: Arc<RwLock<ConfigState>>,
    configs_dir: PathBuf,
    legacy_config_path: Option<PathBuf>,
    io_lock: Arc<Mutex<()>>,
    dirty: Arc<AtomicBool>,
    saver: Arc<Mutex<Option<SaverHandle>>>,
}

impl ConfigStore {
    pub fn new(
        configs_dir: impl Into<PathBuf>,
        profiles: HashMap<String, Config>,
        active: String,
    ) -> Self {
        Self::with_legacy_path(configs_dir, None, profiles, active)
    }

    fn with_legacy_path(
        configs_dir: impl Into<PathBuf>,
        legacy_config_path: Option<PathBuf>,
        mut profiles: HashMap<String, Config>,
        mut active: String,
    ) -> Self {
        let configs_dir = configs_dir.into();

        if let Err(err) = fs::create_dir_all(&configs_dir) {
            warn!(
                "Failed to create configs directory '{}': {err}",
                configs_dir.display()
            );
        }

        if profiles.is_empty() {
            profiles.insert(DEFAULT_PROFILE_NAME.to_string(), Config::default());
        }

        // Deduplicate case-insensitive collisions deterministically.
        let mut entries: Vec<(String, Config)> = profiles.into_iter().collect();
        entries.sort_by(|(a, _), (b, _)| a.cmp(b));
        let mut seen_lower = HashSet::new();
        let mut deduped = HashMap::new();
        for (k, v) in entries {
            if seen_lower.insert(k.to_lowercase()) {
                deduped.insert(k, v);
            } else {
                warn!("Skipping duplicate case-insensitive profile name '{k}'");
            }
        }
        let profiles = deduped;

        if let Some(existing) = find_profile_key(&profiles, &active).map(str::to_string) {
            active = existing;
        } else {
            let mut keys: Vec<String> = profiles.keys().cloned().collect();
            keys.sort();
            active = keys
                .into_iter()
                .next()
                .unwrap_or_else(|| DEFAULT_PROFILE_NAME.to_string());
        }

        Self {
            state: Arc::new(RwLock::new(ConfigState {
                profiles,
                active_profile: active,
                profile_revision: 0,
            })),
            configs_dir,
            legacy_config_path,
            io_lock: Arc::new(Mutex::new(())),
            dirty: Arc::new(AtomicBool::new(false)),
            saver: Arc::new(Mutex::new(None)),
        }
    }

    pub fn load_or_create(path: impl AsRef<Path>) -> Self {
        let path_ref = path.as_ref();
        let configs_dir = match path_ref.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => parent.join(CONFIG_DIR),
            _ => PathBuf::from(CONFIG_DIR),
        };

        if let Err(err) = fs::create_dir_all(&configs_dir) {
            warn!(
                "Failed to create configs directory '{}': {err}",
                configs_dir.display()
            );
        }

        let mut profiles: HashMap<String, Config> = HashMap::new();

        // Load all valid profile JSON files from the configs directory first.
        if configs_dir.exists() {
            match configs_dir.read_dir() {
                Ok(entries) => {
                    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
                    paths.sort();
                    for p in paths {
                        if !p.is_file() {
                            continue;
                        }
                        if !p
                            .extension()
                            .and_then(|e| e.to_str())
                            .is_some_and(|e| e.eq_ignore_ascii_case("json"))
                        {
                            continue;
                        }
                        let Some(name) = p.file_stem().and_then(|n| n.to_str()) else {
                            warn!("Skipping profile with non-UTF-8 name: '{}'", p.display());
                            continue;
                        };
                        if let Err(err) = validate_profile_name(name) {
                            warn!("Skipping invalid profile filename '{}': {err}", p.display());
                            continue;
                        }
                        if find_profile_key(&profiles, name).is_some() {
                            warn!(
                                "Skipping case-insensitive duplicate profile filename '{}'",
                                p.display()
                            );
                            continue;
                        }
                        match fs::read_to_string(&p) {
                            Ok(raw) => match serde_json::from_str::<Config>(&raw) {
                                Ok(mut cfg) => {
                                    cfg.sanitize();
                                    profiles.insert(name.to_string(), cfg);
                                }
                                Err(err) => {
                                    warn!("Failed to parse profile '{}': {err}", p.display());
                                    backup_corrupt_file(&p);
                                }
                            },
                            Err(err) => {
                                warn!("Failed to read profile '{}': {err}", p.display());
                            }
                        }
                    }
                }
                Err(err) => {
                    warn!(
                        "Failed to read configs directory '{}': {err}",
                        configs_dir.display()
                    );
                }
            }
        }

        // Migrate legacy root config.json if no valid profiles were loaded from configs/.
        if profiles.is_empty() && path_ref.exists() {
            match fs::read_to_string(path_ref) {
                Ok(raw) => match serde_json::from_str::<Config>(&raw) {
                    Ok(mut cfg) => {
                        cfg.sanitize();
                        profiles.insert(DEFAULT_PROFILE_NAME.to_string(), cfg);
                        info!(
                            "Migrated legacy '{}' to profile '{}'",
                            path_ref.display(),
                            DEFAULT_PROFILE_NAME
                        );
                    }
                    Err(err) => {
                        warn!(
                            "Failed to parse legacy config '{}': {err}",
                            path_ref.display()
                        );
                        backup_corrupt_file(path_ref);
                    }
                },
                Err(err) => {
                    warn!(
                        "Failed to read legacy config '{}': {err}",
                        path_ref.display()
                    );
                }
            }
        }

        // Ensure at least the default profile exists.
        if profiles.is_empty() {
            profiles.insert(DEFAULT_PROFILE_NAME.to_string(), Config::default());
            warn!("No valid configuration profiles found, created default profile");
        }

        // Restore last active profile if valid; otherwise prefer "default", then first sorted.
        let saved_active = fs::read_to_string(configs_dir.join(ACTIVE_PROFILE_FILE))
            .ok()
            .and_then(|s| {
                let name = s.trim();
                if validate_profile_name(name).is_err() {
                    return None;
                }
                find_profile_key(&profiles, name).map(str::to_string)
            });

        let active = saved_active.unwrap_or_else(|| {
            find_profile_key(&profiles, DEFAULT_PROFILE_NAME)
                .map(str::to_string)
                .unwrap_or_else(|| {
                    let mut names: Vec<String> = profiles.keys().cloned().collect();
                    names.sort();
                    names
                        .into_iter()
                        .next()
                        .unwrap_or_else(|| DEFAULT_PROFILE_NAME.to_string())
                })
        });

        let store = Self::with_legacy_path(
            configs_dir,
            Some(path_ref.to_path_buf()),
            profiles,
            active.clone(),
        );

        let active_path = store.configs_dir.join(format!("{active}.json"));
        if !active_path.exists() {
            if let Err(err) = store.save_profile(&active) {
                warn!("Failed to write initial profile '{active}': {err}");
            }
        }
        if let Err(err) = store.persist_active_profile(&active) {
            warn!("Failed to persist active profile '{active}': {err}");
        }

        store
    }

    fn persist_active_profile(&self, name: &str) -> anyhow::Result<()> {
        let path = self.configs_dir.join(ACTIVE_PROFILE_FILE);
        atomic_write(&path, name.as_bytes())
    }

    fn save_locked(&self) -> anyhow::Result<()> {
        let (name, config) = {
            let state = self.state.read();
            let name = state.active_profile.clone();
            let config = state.profiles.get(&name).cloned().unwrap_or_default();
            (name, config)
        };
        validate_profile_name(&name)?;
        let json = format!("{}\n", serde_json::to_string_pretty(&config)?);
        let profile_path = self.configs_dir.join(format!("{name}.json"));
        atomic_write(&profile_path, json.as_bytes())?;
        if let Some(ref legacy_path) = self.legacy_config_path {
            atomic_write(legacy_path, json.as_bytes())?;
        }
        self.persist_active_profile(&name)?;
        Ok(())
    }

    /// Returns a snapshot of the currently active profile's config.
    pub fn snapshot(&self) -> Config {
        let state = self.state.read();
        state
            .profiles
            .get(&state.active_profile)
            .cloned()
            .unwrap_or_default()
    }

    /// Mutates the currently active profile's config without panicking on concurrent profile changes.
    pub fn update<F, R>(&self, f: F) -> R
    where
        F: FnOnce(&mut Config) -> R,
    {
        let mut state = self.state.write();
        let active = state.active_profile.clone();
        let config = state.profiles.entry(active).or_default();
        f(config)
    }

    /// Returns a monotonically increasing revision counter bumped when the active profile
    /// or profile list changes (`switch_profile`, `create_profile`, `delete_profile`, `import_profile`).
    pub fn profile_revision(&self) -> u64 {
        self.state.read().profile_revision
    }

    /// Atomically writes the active profile to `configs/<name>.json`, updates `.active`,
    /// and (when configured via `load_or_create`) writes the legacy root config file using one snapshot.
    pub fn save(&self) -> anyhow::Result<()> {
        let _io = self.io_lock.lock();
        self.dirty.store(false, Ordering::Release);
        self.save_locked()
    }

    /// Saves a specific profile to `configs/<name>.json`.
    pub fn save_profile(&self, name: &str) -> anyhow::Result<()> {
        validate_profile_name(name)?;
        let _io = self.io_lock.lock();
        let entry = {
            let state = self.state.read();
            find_profile_key(&state.profiles, name).and_then(|key| {
                state
                    .profiles
                    .get(key)
                    .cloned()
                    .map(|cfg| (key.to_string(), cfg))
            })
        };
        let Some((key, config)) = entry else {
            anyhow::bail!("Profile '{name}' not found");
        };
        let json = format!("{}\n", serde_json::to_string_pretty(&config)?);
        let path = self.configs_dir.join(format!("{key}.json"));
        atomic_write(&path, json.as_bytes())
    }

    fn ensure_saver_started(&self) -> Option<mpsc::Sender<SaveCommand>> {
        let mut guard = self.saver.lock();
        if let Some(handle) = guard.as_ref() {
            return Some(handle.tx.clone());
        }

        let (tx, rx) = mpsc::channel::<SaveCommand>();
        let state = Arc::clone(&self.state);
        let configs_dir = self.configs_dir.clone();
        let legacy_config_path = self.legacy_config_path.clone();
        let io_lock = Arc::clone(&self.io_lock);
        let dirty = Arc::clone(&self.dirty);

        let save_once = move || {
            let _io = io_lock.lock();
            if !dirty.swap(false, Ordering::AcqRel) {
                return;
            }
            let (name, config) = {
                let s = state.read();
                let name = s.active_profile.clone();
                let config = s.profiles.get(&name).cloned().unwrap_or_default();
                (name, config)
            };
            if let Err(err) = validate_profile_name(&name) {
                warn!("Skipping background save for invalid profile name '{name}': {err}");
                return;
            }
            let json = match serde_json::to_string_pretty(&config) {
                Ok(j) => format!("{j}\n"),
                Err(err) => {
                    warn!("Failed to serialize configuration: {err}");
                    return;
                }
            };
            let profile_path = configs_dir.join(format!("{name}.json"));
            if let Err(err) = atomic_write(&profile_path, json.as_bytes()) {
                warn!("Failed to save profile '{name}': {err}");
            }
            if let Some(ref legacy_path) = legacy_config_path {
                if let Err(err) = atomic_write(legacy_path, json.as_bytes()) {
                    warn!(
                        "Failed to save legacy config '{}': {err}",
                        legacy_path.display()
                    );
                }
            }
            let active_path = configs_dir.join(ACTIVE_PROFILE_FILE);
            if let Err(err) = atomic_write(&active_path, name.as_bytes()) {
                warn!("Failed to save active profile marker: {err}");
            }
        };

        let worker = match std::thread::Builder::new()
            .name("config-save".to_owned())
            .spawn(move || {
                while let Ok(cmd) = rx.recv() {
                    match cmd {
                        SaveCommand::Dirty => {
                            let deadline = Instant::now() + SAVE_DEBOUNCE_DURATION;
                            let mut shutdown = false;
                            let mut flush_ack: Option<mpsc::Sender<()>> = None;

                            loop {
                                let remaining = deadline.saturating_duration_since(Instant::now());
                                if remaining.is_zero() {
                                    break;
                                }
                                match rx.recv_timeout(remaining) {
                                    Ok(SaveCommand::Dirty) => continue,
                                    Ok(SaveCommand::Flush(ack)) => {
                                        flush_ack = Some(ack);
                                        break;
                                    }
                                    Ok(SaveCommand::Shutdown)
                                    | Err(mpsc::RecvTimeoutError::Disconnected) => {
                                        shutdown = true;
                                        break;
                                    }
                                    Err(mpsc::RecvTimeoutError::Timeout) => break,
                                }
                            }

                            save_once();

                            if let Some(ack) = flush_ack {
                                let _ = ack.send(());
                            }
                            if shutdown {
                                return;
                            }
                        }
                        SaveCommand::Flush(ack) => {
                            let _ = ack.send(());
                        }
                        SaveCommand::Shutdown => return,
                    }
                }
            }) {
            Ok(h) => h,
            Err(err) => {
                warn!("Failed to spawn config-save worker thread: {err}");
                return None;
            }
        };

        let tx_clone = tx.clone();
        *guard = Some(SaverHandle {
            tx,
            worker: Mutex::new(Some(worker)),
        });
        Some(tx_clone)
    }

    /// Schedules a debounced background save on the single dedicated saver thread.
    pub fn save_in_background(&self) {
        self.dirty.store(true, Ordering::Release);
        if let Some(tx) = self.ensure_saver_started() {
            let _ = tx.send(SaveCommand::Dirty);
        }
    }

    /// Blocks until any pending debounced background save has been written to disk.
    pub fn flush(&self) {
        let tx = self.saver.lock().as_ref().map(|h| h.tx.clone());
        if let Some(tx) = tx {
            let (ack_tx, ack_rx) = mpsc::channel();
            if tx.send(SaveCommand::Flush(ack_tx)).is_ok() {
                let _ = ack_rx.recv();
            }
        }
    }

    /// Returns the name of the currently active profile.
    pub fn active_profile_name(&self) -> String {
        self.state.read().active_profile.clone()
    }

    /// Returns the sorted names of all loaded profiles.
    pub fn profile_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.state.read().profiles.keys().cloned().collect();
        names.sort();
        names
    }

    /// Returns a clone of the config for a specific profile, if it exists.
    pub fn profile_config(&self, name: &str) -> Option<Config> {
        let state = self.state.read();
        let key = find_profile_key(&state.profiles, name)?;
        state.profiles.get(key).cloned()
    }

    /// Switches the active profile to `name`. Flushes any pending debounced save for
    /// the outgoing profile before changing `active_profile`. Returns `false` if the profile does not exist.
    pub fn switch_profile(&self, name: &str) -> bool {
        let _io = self.io_lock.lock();
        let target_opt = {
            let state = self.state.read();
            let Some(target) = find_profile_key(&state.profiles, name).map(str::to_string) else {
                return false;
            };
            if state.active_profile == target {
                None
            } else {
                Some(target)
            }
        };

        let Some(target) = target_opt else {
            return true;
        };

        if self.dirty.swap(false, Ordering::AcqRel) {
            if let Err(err) = self.save_locked() {
                warn!("Failed to flush outgoing profile before switch: {err}");
            }
        }

        {
            let mut state = self.state.write();
            if !state.profiles.contains_key(&target) {
                return false;
            }
            if state.active_profile != target {
                state.active_profile = target.clone();
                state.profile_revision = state.profile_revision.wrapping_add(1);
            }
        }

        if let Err(err) = self.persist_active_profile(&target) {
            warn!("Failed to persist active profile '{target}': {err}");
        }
        true
    }

    /// Creates a new profile with default config and persists it before updating memory state.
    pub fn create_profile(&self, name: impl Into<String>) -> bool {
        let name = name.into();
        if let Err(err) = validate_profile_name(&name) {
            warn!("Rejected invalid profile name '{name}': {err}");
            return false;
        }

        let _io = self.io_lock.lock();
        if find_profile_key(&self.state.read().profiles, &name).is_some() {
            return false;
        }

        let config = Config::default();
        let json = match serde_json::to_string_pretty(&config) {
            Ok(j) => format!("{j}\n"),
            Err(err) => {
                warn!("Failed to serialize new profile '{name}': {err}");
                return false;
            }
        };
        let path = self.configs_dir.join(format!("{name}.json"));
        if let Err(err) = atomic_write(&path, json.as_bytes()) {
            warn!("Failed to write new profile '{name}': {err}");
            return false;
        }

        let mut state = self.state.write();
        if find_profile_key(&state.profiles, &name).is_some() {
            return false;
        }
        state.profiles.insert(name, config);
        state.profile_revision = state.profile_revision.wrapping_add(1);
        true
    }

    /// Deletes a profile. Cannot delete the last remaining profile.
    /// Removes the backing file before updating memory state.
    pub fn delete_profile(&self, name: &str) -> bool {
        if let Err(err) = validate_profile_name(name) {
            warn!("Rejected delete for invalid profile name '{name}': {err}");
            return false;
        }

        let _io = self.io_lock.lock();
        let canonical = {
            let state = self.state.read();
            if state.profiles.len() <= 1 {
                return false;
            }
            find_profile_key(&state.profiles, name).map(str::to_string)
        };
        let Some(canonical) = canonical else {
            return false;
        };

        let path = self.configs_dir.join(format!("{canonical}.json"));
        if let Err(err) = fs::remove_file(&path) {
            if err.kind() != std::io::ErrorKind::NotFound {
                warn!("Failed to remove profile file '{}': {err}", path.display());
                return false;
            }
        }

        let new_active = {
            let mut state = self.state.write();
            if state.profiles.len() <= 1 || !state.profiles.contains_key(&canonical) {
                return false;
            }
            state.profiles.remove(&canonical);
            let switched_to = if state.active_profile == canonical {
                self.dirty.store(false, Ordering::Release);
                let mut keys: Vec<String> = state.profiles.keys().cloned().collect();
                keys.sort();
                let next = keys
                    .into_iter()
                    .next()
                    .expect("at least one profile remains");
                state.active_profile = next.clone();
                Some(next)
            } else {
                None
            };
            state.profile_revision = state.profile_revision.wrapping_add(1);
            switched_to
        };

        if let Some(next) = new_active {
            if let Err(err) = self.persist_active_profile(&next) {
                warn!("Failed to persist active profile '{next}': {err}");
            }
        }
        true
    }

    /// Atomically exports a profile to a JSON file at `path`.
    pub fn export_profile(&self, name: &str, path: impl AsRef<Path>) -> anyhow::Result<()> {
        validate_profile_name(name)?;
        let _io = self.io_lock.lock();
        let config = {
            let state = self.state.read();
            find_profile_key(&state.profiles, name).and_then(|key| state.profiles.get(key).cloned())
        };
        let Some(config) = config else {
            anyhow::bail!("Profile '{name}' not found");
        };
        let json = format!("{}\n", serde_json::to_string_pretty(&config)?);
        atomic_write(path.as_ref(), json.as_bytes())
    }

    /// Imports a profile from a JSON file. If `name` is `None`, uses the file stem.
    /// Sanitizes the loaded config, validates the target name, writes to disk before
    /// updating memory, and returns the final profile name (auto-suffixed on collision).
    pub fn import_profile(
        &self,
        path: impl AsRef<Path>,
        name: Option<String>,
    ) -> anyhow::Result<String> {
        let raw = fs::read_to_string(path.as_ref())?;
        let mut config: Config = serde_json::from_str(&raw)?;
        config.sanitize();

        let base = match name {
            Some(explicit) => explicit,
            None => path
                .as_ref()
                .file_stem()
                .and_then(|n| n.to_str())
                .unwrap_or("imported")
                .to_string(),
        };
        validate_profile_name(&base)?;

        let _io = self.io_lock.lock();
        let final_name = self.unique_profile_name(&base);
        validate_profile_name(&final_name)?;

        let json = format!("{}\n", serde_json::to_string_pretty(&config)?);
        let dest_path = self.configs_dir.join(format!("{final_name}.json"));
        atomic_write(&dest_path, json.as_bytes())?;

        let mut state = self.state.write();
        state.profiles.insert(final_name.clone(), config);
        state.profile_revision = state.profile_revision.wrapping_add(1);
        Ok(final_name)
    }

    fn unique_profile_name(&self, base: &str) -> String {
        let state = self.state.read();
        let existing: HashSet<String> = state.profiles.keys().map(|k| k.to_lowercase()).collect();
        if !existing.contains(&base.to_lowercase()) {
            return base.to_string();
        }
        let mut counter: u32 = 1;
        loop {
            let suffix = format!(" ({counter})");
            let max_base_chars = MAX_PROFILE_NAME_LEN.saturating_sub(suffix.chars().count());
            let trimmed = truncate_to_chars(base, max_base_chars).trim_end_matches([' ', '.']);
            let candidate = if trimmed.is_empty() {
                format!("profile{suffix}")
            } else {
                format!("{trimmed}{suffix}")
            };
            if !existing.contains(&candidate.to_lowercase()) {
                return candidate;
            }
            counter += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_legacy_cpp_config_json() {
        let legacy_json = r#"{
            "enabled": false,
            "esp": {
                "box": false,
                "colors": {
                    "box_enemy": [0.2, 0.3, 0.4, 0.9],
                    "flags": {
                        "blinded_enemy": [0.9, 0.8, 0.7, 0.6]
                    }
                }
            },
            "world": {
                "radar": {
                    "pos": [42.0, 84.0]
                }
            },
            "utils": {
                "watermark": false,
                "streamproof": true,
                "vsync": true
            }
        }"#;

        let cfg: Config = serde_json::from_str(legacy_json).unwrap();
        assert_eq!(cfg.schema_version, SCHEMA_VERSION);
        assert!(!cfg.enabled);
        assert!(!cfg.esp.box_esp);
        assert_eq!(cfg.esp.colors.box_enemy, Color::rgba(0.2, 0.3, 0.4, 0.9));
        assert_eq!(
            cfg.esp.colors.flags.flashed_enemy,
            Color::rgba(0.9, 0.8, 0.7, 0.6)
        );
        assert_eq!(cfg.world.radar.pos, Vec2::new(42.0, 84.0));
        assert!(cfg.world.radar.clamp_to_edge);
        assert!(!cfg.settings.watermark);
        assert!(cfg.settings.streamproof);
        assert!(cfg.settings.vsync);
        // Unspecified fields keep unified defaults
        assert!(!cfg.esp.flags.ping);
        assert!(!cfg.world.spectators.enabled);
        assert_eq!(cfg.world.velocity.sample_rate, 35);
    }

    #[test]
    fn serializes_with_cpp_compatible_keys() {
        let cfg = Config::default();
        let value = serde_json::to_value(&cfg).unwrap();
        assert_eq!(value["schema_version"], SCHEMA_VERSION);
        assert!(value.get("utils").is_some());
        assert!(value.get("settings").is_none());
        assert!(value["esp"].get("box").is_some());
        assert_eq!(
            value["esp"]["colors"]["box_team"],
            serde_json::json!([0.0f32, 1.0f32, 0.29f32, 0.5f32])
        );
        assert_eq!(
            value["world"]["radar"]["pos"],
            serde_json::json!([10.0, 10.0])
        );
        assert_eq!(value["world"]["radar"]["clamp_to_edge"], true);
    }

    #[test]
    fn validates_profile_names() {
        assert!(validate_profile_name("default").is_ok());
        assert!(validate_profile_name("legit-v2 (1)").is_ok());

        for bad in [
            "",
            "   ",
            ".",
            "..",
            "../evil",
            "foo/bar",
            "foo\\bar",
            "bad:name",
            "bad*name",
            "bad?name",
            "bad\"name",
            "bad<name>",
            "bad|name",
            "trailing.",
            "trailing ",
            "CON",
            "nul",
            "COM1",
            "lpt9.json",
            "line\nbreak",
        ] {
            assert!(
                validate_profile_name(bad).is_err(),
                "expected '{bad}' to be rejected"
            );
        }
        assert!(validate_profile_name(&"a".repeat(MAX_PROFILE_NAME_LEN + 1)).is_err());
    }

    #[test]
    fn sanitizes_invalid_and_non_finite_config_values() {
        let mut cfg = Config {
            schema_version: 0,
            ..Default::default()
        };
        cfg.esp.style.box_thickness = f32::NAN;
        cfg.esp.style.global_alpha = 5.0;
        cfg.esp.viewmodel.fov = -20.0;
        cfg.world.radar.range = 0.0;
        cfg.world.radar.size = Vec2::new(10.0, f32::INFINITY);
        cfg.world.velocity.sample_rate = -5;
        cfg.world.fog.start = 800.0;
        cfg.world.fog.end = 200.0;

        cfg.sanitize();

        assert_eq!(cfg.schema_version, SCHEMA_VERSION);
        assert_eq!(
            cfg.esp.style.box_thickness,
            EspStyleConfig::default().box_thickness
        );
        assert_eq!(cfg.esp.style.global_alpha, 1.0);
        assert_eq!(cfg.esp.viewmodel.fov, 20.0);
        assert_eq!(cfg.world.radar.range, 100.0);
        assert_eq!(cfg.world.radar.size.x, 60.0);
        assert_eq!(cfg.world.radar.size.y, RadarConfig::default().size.y);
        assert_eq!(cfg.world.velocity.sample_rate, 1);
        assert_eq!(cfg.world.fog.end, cfg.world.fog.start);
    }

    #[test]
    fn config_store_active_profile_snapshot_update_and_revision() {
        let tmp = tempfile::tempdir().unwrap();
        let beta = Config {
            enabled: false,
            ..Default::default()
        };
        let profiles = HashMap::from([
            ("alpha".to_string(), Config::default()),
            ("beta".to_string(), beta),
        ]);

        let store = ConfigStore::new(tmp.path().join("configs"), profiles, "alpha".to_string());
        assert_eq!(store.profile_revision(), 0);
        assert_eq!(store.profile_names(), vec!["alpha", "beta"]);

        assert!(store.snapshot().enabled);
        assert_eq!(store.active_profile_name(), "alpha");

        store.update(|cfg| cfg.enabled = false);
        assert!(!store.snapshot().enabled);

        assert!(store.switch_profile("beta"));
        assert_eq!(store.profile_revision(), 1);
        assert!(!store.snapshot().enabled);
        assert_eq!(store.active_profile_name(), "beta");

        // Switching to already active profile does not bump revision.
        assert!(store.switch_profile("beta"));
        assert_eq!(store.profile_revision(), 1);

        assert!(!store.switch_profile("nonexistent"));
        assert_eq!(store.active_profile_name(), "beta");
    }

    #[test]
    fn config_store_create_and_delete_profile() {
        let tmp = tempfile::tempdir().unwrap();
        let profiles = HashMap::from([("alpha".to_string(), Config::default())]);
        let store = ConfigStore::new(tmp.path().join("configs"), profiles, "alpha".to_string());

        assert!(store.create_profile("gamma"));
        assert_eq!(store.profile_revision(), 1);
        assert!(store.profile_names().contains(&"gamma".to_string()));
        assert!(store.profile_config("gamma").expect("gamma exists").enabled);

        // Cannot create duplicate or invalid name (and memory stays clean).
        assert!(!store.create_profile("gamma"));
        assert!(!store.create_profile("../escape"));
        assert_eq!(store.profile_names(), vec!["alpha", "gamma"]);

        // Cannot delete the last profile.
        let tmp_single = tempfile::tempdir().unwrap();
        let store_single = ConfigStore::new(
            tmp_single.path().join("configs"),
            HashMap::from([("only".to_string(), Config::default())]),
            "only".to_string(),
        );
        assert!(!store_single.delete_profile("only"));

        // Can delete non-active profile.
        assert!(store.delete_profile("gamma"));
        assert_eq!(store.profile_revision(), 2);
        assert!(!store.profile_names().contains(&"gamma".to_string()));
    }

    #[test]
    fn config_store_delete_active_switches_to_another() {
        let tmp = tempfile::tempdir().unwrap();
        let profiles = HashMap::from([
            ("alpha".to_string(), Config::default()),
            ("beta".to_string(), Config::default()),
        ]);
        let store = ConfigStore::new(tmp.path().join("configs"), profiles, "alpha".to_string());

        assert!(store.delete_profile("alpha"));
        assert_eq!(store.active_profile_name(), "beta");
        assert!(!store.profile_names().contains(&"alpha".to_string()));
    }

    #[test]
    fn config_store_export_import_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let profiles = HashMap::from([("alpha".to_string(), Config::default())]);
        let store = ConfigStore::new(tmp.path().join("configs"), profiles, "alpha".to_string());

        let export_path = tmp.path().join("test_exported_profile.json");
        assert!(store.export_profile("alpha", &export_path).is_ok());
        assert!(export_path.exists());

        let imported = store
            .import_profile(&export_path, Some("imported_alpha".to_string()))
            .unwrap();
        assert_eq!(imported, "imported_alpha");
        assert!(store
            .profile_names()
            .contains(&"imported_alpha".to_string()));

        let imported2 = store.import_profile(&export_path, None).unwrap();
        assert_eq!(imported2, "test_exported_profile");

        let imported3 = store
            .import_profile(&export_path, Some("alpha".to_string()))
            .unwrap();
        assert_eq!(imported3, "alpha (1)");

        assert!(store
            .import_profile(&export_path, Some("../bad".to_string()))
            .is_err());
    }

    #[test]
    fn config_store_load_or_create_migrates_legacy_and_persists_active_profile() {
        let tmp = tempfile::tempdir().unwrap();
        let legacy_path = tmp.path().join("config.json");
        let configs_dir = tmp.path().join(CONFIG_DIR);
        fs::create_dir_all(&configs_dir).unwrap();
        // Unrelated non-json file must not block legacy migration.
        fs::write(configs_dir.join("README.txt"), "note").unwrap();
        fs::write(&legacy_path, r#"{ "enabled": false }"#).unwrap();

        let store = ConfigStore::load_or_create(&legacy_path);
        assert!(!store.snapshot().enabled);
        assert_eq!(store.active_profile_name(), "default");
        assert!(configs_dir.join("default.json").exists());

        assert!(store.create_profile("alt"));
        assert!(store.switch_profile("alt"));
        store.update(|c| c.world.radar.clamp_to_edge = false);
        store.save().unwrap();

        let reloaded = ConfigStore::load_or_create(&legacy_path);
        assert_eq!(reloaded.active_profile_name(), "alt");
        assert!(!reloaded.snapshot().world.radar.clamp_to_edge);
    }

    #[test]
    fn config_store_backs_up_corrupt_profile_instead_of_silently_overwriting() {
        let tmp = tempfile::tempdir().unwrap();
        let legacy_path = tmp.path().join("config.json");
        let configs_dir = tmp.path().join(CONFIG_DIR);
        fs::create_dir_all(&configs_dir).unwrap();
        fs::write(configs_dir.join("default.json"), "{ broken json").unwrap();

        let store = ConfigStore::load_or_create(&legacy_path);
        assert_eq!(store.active_profile_name(), "default");
        assert!(store.snapshot().enabled);

        let has_backup = fs::read_dir(&configs_dir)
            .unwrap()
            .flatten()
            .any(|e| e.file_name().to_string_lossy().contains(".corrupt."));
        assert!(has_backup, "corrupt profile should be backed up");
    }

    #[test]
    fn config_store_debounced_background_save_and_flush() {
        let tmp = tempfile::tempdir().unwrap();
        let legacy_path = tmp.path().join("config.json");
        let store = ConfigStore::load_or_create(&legacy_path);

        store.update(|c| c.enabled = false);
        store.save_in_background();
        store.update(|c| c.world.radar.range = 3333.0);
        store.save_in_background();
        store.flush();

        let raw = fs::read_to_string(&legacy_path).unwrap();
        let parsed: Config = serde_json::from_str(&raw).unwrap();
        assert!(!parsed.enabled);
        assert_eq!(parsed.world.radar.range, 3333.0);
    }

    #[test]
    fn skin_config_defaults_to_no_overrides() {
        let skins = SkinConfig::default();
        assert!(skins.weapon_overrides.is_empty());
        assert_eq!(skins.skin_for(7), None);
    }

    #[test]
    fn skin_config_assign_remove_and_clear() {
        let mut skins = SkinConfig::default();
        skins.weapon_overrides.insert(7, "Fire Serpent".to_string());

        assert_eq!(skins.skin_for(7), Some("Fire Serpent"));
        assert_eq!(skins.skin_for(16), None);

        skins.remove(7);
        assert_eq!(skins.skin_for(7), None);

        skins.weapon_overrides.insert(16, "Anubis".to_string());
        skins.clear();
        assert!(skins.weapon_overrides.is_empty());
    }

    #[test]
    fn skin_overrides_roundtrip_through_json() {
        let mut cfg = Config::default();
        cfg.esp
            .skins
            .weapon_overrides
            .insert(7, "Fire Serpent".to_string());

        let json = serde_json::to_string_pretty(&cfg).unwrap();
        let parsed: Config = serde_json::from_str(&json).unwrap();

        assert_eq!(parsed.esp.skins.skin_for(7), Some("Fire Serpent"));
        assert!(parsed.esp.flags.skin);
    }

    #[test]
    fn legacy_config_without_skins_field_defaults_to_empty() {
        let json = r#"{
            "enabled": true,
            "esp": { "box": true },
            "world": {},
            "utils": {}
        }"#;

        let cfg: Config = serde_json::from_str(json).unwrap();
        assert!(cfg.esp.skins.weapon_overrides.is_empty());
        assert!(cfg.esp.flags.skin);
    }

    #[test]
    fn switch_profile_flushes_pending_background_save() {
        let tmp = tempfile::tempdir().unwrap();
        let legacy_path = tmp.path().join("config.json");
        let configs_dir = tmp.path().join(CONFIG_DIR);
        let store = ConfigStore::load_or_create(&legacy_path);
        assert!(store.create_profile("beta"));

        store.update(|c| c.enabled = false);
        store.save_in_background();
        assert!(store.switch_profile("beta"));
        store.flush();
        store.save().unwrap();

        let default_raw = fs::read_to_string(configs_dir.join("default.json")).unwrap();
        let default_cfg: Config = serde_json::from_str(&default_raw).unwrap();
        assert!(!default_cfg.enabled);
    }

    #[test]
    fn case_insensitive_profile_collisions_are_prevented() {
        let tmp = tempfile::tempdir().unwrap();
        let legacy_path = tmp.path().join("config.json");
        let configs_dir = tmp.path().join(CONFIG_DIR);
        let store = ConfigStore::load_or_create(&legacy_path);

        store.update(|c| c.enabled = false);
        store.save().unwrap();

        assert!(!store.create_profile("Default"));
        assert_eq!(store.profile_names(), vec!["default"]);

        assert!(store.switch_profile("DEFAULT"));
        assert_eq!(store.active_profile_name(), "default");
        assert!(store.profile_config("DEFAULT").is_some());

        let export_path = tmp.path().join("export.json");
        store.export_profile("DEFAULT", &export_path).unwrap();
        let imported = store
            .import_profile(&export_path, Some("DEFAULT".to_string()))
            .unwrap();
        assert_eq!(imported, "DEFAULT (1)");

        let default_raw = fs::read_to_string(configs_dir.join("default.json")).unwrap();
        let default_cfg: Config = serde_json::from_str(&default_raw).unwrap();
        assert!(!default_cfg.enabled);

        assert!(store.delete_profile("default (1)"));
        assert_eq!(store.profile_names(), vec!["default"]);
    }

    #[test]
    fn validates_windows_reserved_names_with_spaces_and_conin_conout() {
        for bad in ["CON .v1", "NUL   .cfg", "CONIN$", "CONOUT$", "conin$.json"] {
            assert!(
                validate_profile_name(bad).is_err(),
                "expected '{bad}' to be rejected"
            );
        }
    }

    #[test]
    fn import_profile_truncates_64_char_name_on_collision() {
        let tmp = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(
            tmp.path().join(CONFIG_DIR),
            HashMap::from([("alpha".to_string(), Config::default())]),
            "alpha".to_string(),
        );
        let export_path = tmp.path().join("export.json");
        store.export_profile("alpha", &export_path).unwrap();

        let long_name = "a".repeat(MAX_PROFILE_NAME_LEN);
        let first = store
            .import_profile(&export_path, Some(long_name.clone()))
            .unwrap();
        assert_eq!(first, long_name);

        let second = store.import_profile(&export_path, Some(long_name)).unwrap();
        assert!(second.chars().count() <= MAX_PROFILE_NAME_LEN);
        assert!(validate_profile_name(&second).is_ok());
        assert!(second.ends_with(" (1)"));
    }

    #[test]
    fn load_or_create_migrates_when_configs_has_only_corrupt_json_and_reads_uppercase_ext() {
        let tmp = tempfile::tempdir().unwrap();
        let legacy_path = tmp.path().join("config.json");
        let configs_dir = tmp.path().join(CONFIG_DIR);
        fs::create_dir_all(&configs_dir).unwrap();
        fs::write(configs_dir.join("broken.json"), "{ bad").unwrap();
        fs::write(&legacy_path, r#"{ "enabled": false }"#).unwrap();

        let migrated = ConfigStore::load_or_create(&legacy_path);
        assert!(!migrated.snapshot().enabled);
        assert_eq!(migrated.active_profile_name(), "default");

        let tmp2 = tempfile::tempdir().unwrap();
        let legacy2 = tmp2.path().join("config.json");
        let configs2 = tmp2.path().join(CONFIG_DIR);
        fs::create_dir_all(&configs2).unwrap();
        fs::write(configs2.join("UPPER.JSON"), r#"{ "enabled": false }"#).unwrap();
        fs::write(&legacy2, r#"{ "enabled": true }"#).unwrap();

        let upper = ConfigStore::load_or_create(&legacy2);
        assert!(upper.profile_names().contains(&"UPPER".to_string()));
        assert!(!upper.snapshot().enabled);
    }

    #[test]
    fn legacy_config_without_combat_and_changer_fields_uses_defaults() {
        let cfg: Config = serde_json::from_str(r#"{"enabled":true}"#).unwrap();
        assert_eq!(cfg.combat.aim_key, 0x12);
        assert!(!cfg.combat.aimbot);
        assert!(!cfg.combat.triggerbot);
        assert_eq!(cfg.esp.skins.changer_wear, default_changer_wear());
        assert!(!cfg.esp.skins.changer_enabled);
        assert!(cfg.esp.skins.changer_paint_kits.is_empty());
    }

    #[test]
    fn combat_and_changer_roundtrip_and_sanitize() {
        let mut cfg = Config::default();
        cfg.combat.aimbot = true;
        cfg.combat.aim_fov = 95.0;
        cfg.combat.aim_target = AimTarget::Nearest;
        cfg.esp.skins.changer_enabled = true;
        cfg.esp.skins.changer_paint_kits.insert(7, 282);
        cfg.esp.skins.changer_wear = 2.0;

        let json = serde_json::to_string(&cfg).unwrap();
        let mut decoded: Config = serde_json::from_str(&json).unwrap();
        assert!(decoded.combat.aimbot);
        assert_eq!(decoded.combat.aim_target, AimTarget::Nearest);
        assert_eq!(decoded.esp.skins.changer_paint_kits.get(&7), Some(&282));

        decoded.sanitize();
        assert_eq!(decoded.esp.skins.changer_wear, 1.0);
        decoded.combat.aim_smoothing = 999.0;
        decoded.sanitize();
        assert_eq!(decoded.combat.aim_smoothing, 50.0);
    }
}
