use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use tracing::{info, warn};

use crate::core::engine::types::{Color, Vec2};

pub const DEFAULT_CONFIG_PATH: &str = "config.json";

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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub enabled: bool,
    pub esp: EspConfig,
    pub world: WorldConfig,
    #[serde(rename = "utils")]
    pub settings: UtilsConfig,
    #[serde(skip)]
    pub dev: DevConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: true,
            esp: EspConfig::default(),
            world: WorldConfig::default(),
            settings: UtilsConfig::default(),
            dev: DevConfig::default(),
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
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct EspFlagsConfig {
    pub name: bool,
    pub ping: bool,
    pub weapon: bool,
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

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WorldConfig {
    pub spectators: SpectatorsConfig,
    pub bomb: BombWorldConfig,
    pub crosshair: CrosshairConfig,
    pub radar: RadarConfig,
    pub velocity: VelocityConfig,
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
}

impl Default for RadarConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            no_rotate: false,
            range: 2000.0,
            pos: Vec2::new(10.0, 10.0),
            size: Vec2::new(200.0, 200.0),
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct UtilsConfig {
    pub watermark: bool,
    pub streamproof: bool,
    pub vsync: bool,
    pub free_cpu: bool,
    pub theme: ThemePreset,
}

impl Default for UtilsConfig {
    fn default() -> Self {
        Self {
            watermark: true,
            streamproof: false,
            vsync: false,
            free_cpu: true,
            theme: ThemePreset::Default,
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

/// Thread-safe configuration store with atomic JSON persistence.
#[derive(Clone)]
pub struct ConfigStore {
    inner: Arc<RwLock<Config>>,
    path: PathBuf,
}

impl ConfigStore {
    pub fn new(path: impl Into<PathBuf>, config: Config) -> Self {
        Self {
            inner: Arc::new(RwLock::new(config)),
            path: path.into(),
        }
    }

    pub fn load_or_create(path: impl AsRef<Path>) -> Self {
        let path_ref = path.as_ref();
        if !path_ref.exists() {
            warn!(
                "Configuration file '{}' does not exist, creating default",
                path_ref.display()
            );
            let store = Self::new(path_ref.to_path_buf(), Config::default());
            if let Err(err) = store.save() {
                warn!("Failed to write initial configuration: {err}");
            }
            return store;
        }

        match fs::read_to_string(path_ref) {
            Ok(raw) => match serde_json::from_str::<Config>(&raw) {
                Ok(cfg) => {
                    info!("Successfully parsed configuration from '{}'", path_ref.display());
                    Self::new(path_ref.to_path_buf(), cfg)
                }
                Err(err) => {
                    warn!(
                        "Failed to parse configuration '{}': {err}; resetting to defaults",
                        path_ref.display()
                    );
                    let store = Self::new(path_ref.to_path_buf(), Config::default());
                    let _ = store.save();
                    store
                }
            },
            Err(err) => {
                warn!("Failed to read '{}': {err}; using defaults", path_ref.display());
                Self::new(path_ref.to_path_buf(), Config::default())
            }
        }
    }

    pub fn snapshot(&self) -> Config {
        self.inner.read().clone()
    }

    pub fn update<F, R>(&self, f: F) -> R
    where
        F: FnOnce(&mut Config) -> R,
    {
        let mut guard = self.inner.write();
        f(&mut guard)
    }

    /// Atomically writes `config.json` via a temporary file and rename.
    pub fn save(&self) -> anyhow::Result<()> {
        let snapshot = self.snapshot();
        let json = serde_json::to_string_pretty(&snapshot)?;
        let tmp_path = self.path.with_extension("json.tmp");
        fs::write(&tmp_path, format!("{json}\n"))?;
        fs::rename(&tmp_path, &self.path)?;
        Ok(())
    }

    pub fn save_in_background(&self) {
        let cloned = self.clone();
        std::thread::Builder::new()
            .name("config-save".to_owned())
            .spawn(move || {
                if let Err(err) = cloned.save() {
                    warn!("Failed to save configuration: {err}");
                }
            })
            .ok();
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
        assert!(!cfg.enabled);
        assert!(!cfg.esp.box_esp);
        assert_eq!(cfg.esp.colors.box_enemy, Color::rgba(0.2, 0.3, 0.4, 0.9));
        assert_eq!(
            cfg.esp.colors.flags.flashed_enemy,
            Color::rgba(0.9, 0.8, 0.7, 0.6)
        );
        assert_eq!(cfg.world.radar.pos, Vec2::new(42.0, 84.0));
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
        assert!(value.get("utils").is_some());
        assert!(value.get("settings").is_none());
        assert!(value["esp"].get("box").is_some());
        assert_eq!(
            value["esp"]["colors"]["box_team"],
            serde_json::json!([0.0f32, 1.0f32, 0.29f32, 0.5f32])
        );
        assert_eq!(value["world"]["radar"]["pos"], serde_json::json!([10.0, 10.0]));
    }
}
