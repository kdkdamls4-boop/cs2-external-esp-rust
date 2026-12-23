use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use tracing::{info, warn};

use crate::core::engine::types::{Color, Vec2};

pub const DEFAULT_CONFIG_PATH: &str = "config.json";
pub const CONFIG_DIR: &str = "configs";
pub const DEFAULT_PROFILE_NAME: &str = "default";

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
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SkinConfig {
    /// Maps a weapon item definition index to its skin label.
    pub weapon_overrides: HashMap<i16, String>,
}

impl SkinConfig {
    /// Returns the skin label assigned to `item_index`, if any.
    pub fn skin_for(&self, item_index: i16) -> Option<&str> {
        self.weapon_overrides.get(&item_index).map(String::as_str)
    }

    /// Removes the skin override for `item_index`.
    pub fn remove(&mut self, item_index: i16) {
        self.weapon_overrides.remove(&item_index);
    }

    /// Removes all skin overrides.
    pub fn clear(&mut self) {
        self.weapon_overrides.clear();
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
    pub style: EspStyleConfig,
    pub skins: SkinConfig,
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

/// Thread-safe configuration store with multiple named profiles and atomic JSON persistence.
#[derive(Clone)]
pub struct ConfigStore {
    profiles: Arc<RwLock<HashMap<String, Config>>>,
    active_profile: Arc<RwLock<String>>,
    configs_dir: PathBuf,
}

impl ConfigStore {
    pub fn new(
        configs_dir: impl Into<PathBuf>,
        profiles: HashMap<String, Config>,
        active: String,
    ) -> Self {
        let configs_dir = configs_dir.into();

        // Ensure the directory holding profile files exists so any instance can
        // persist profiles immediately (e.g. stores created via `ConfigStore::new`).
        if let Err(err) = fs::create_dir_all(&configs_dir) {
            warn!(
                "Failed to create configs directory '{}': {err}",
                configs_dir.display()
            );
        }

        Self {
            profiles: Arc::new(RwLock::new(profiles)),
            active_profile: Arc::new(RwLock::new(active)),
            configs_dir,
        }
    }

    pub fn load_or_create(path: impl AsRef<Path>) -> Self {
        let path_ref = path.as_ref();
        let configs_dir = path_ref.parent().unwrap_or(Path::new(".")).join(CONFIG_DIR);

        // Ensure the configs directory exists.
        if let Err(err) = fs::create_dir_all(&configs_dir) {
            warn!(
                "Failed to create configs directory '{}': {err}",
                configs_dir.display()
            );
        }

        let mut profiles: HashMap<String, Config> = HashMap::new();

        // Migrate legacy root config.json if it exists and configs dir is empty.
        if path_ref.exists() && configs_dir.read_dir().map(|d| d.count()).unwrap_or(0) == 0 {
            if let Ok(raw) = fs::read_to_string(path_ref) {
                if let Ok(cfg) = serde_json::from_str::<Config>(&raw) {
                    profiles.insert(DEFAULT_PROFILE_NAME.to_string(), cfg);
                    info!(
                        "Migrated legacy 'config.json' to profile '{}'",
                        DEFAULT_PROFILE_NAME
                    );
                }
            }
        }

        // Load all profiles from the configs directory.
        if configs_dir.exists() {
            if let Ok(entries) = configs_dir.read_dir() {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.extension().is_some_and(|e| e == "json") {
                        if let Some(name) = p.file_stem().and_then(|n| n.to_str()) {
                            if let Ok(raw) = fs::read_to_string(&p) {
                                if let Ok(cfg) = serde_json::from_str::<Config>(&raw) {
                                    profiles.insert(name.to_string(), cfg);
                                }
                            }
                        }
                    }
                }
            }
        }

        // Ensure at least the default profile exists.
        if profiles.is_empty() {
            profiles.insert(DEFAULT_PROFILE_NAME.to_string(), Config::default());
            warn!("No configuration profiles found, created default profile");
        }

        // Determine the active profile: prefer "default", otherwise the first available.
        let active = if profiles.contains_key(DEFAULT_PROFILE_NAME) {
            DEFAULT_PROFILE_NAME.to_string()
        } else {
            profiles
                .keys()
                .next()
                .cloned()
                .unwrap_or_else(|| DEFAULT_PROFILE_NAME.to_string())
        };

        let store = Self::new(configs_dir, profiles, active.clone());

        // Persist the active profile so it exists on disk.
        if let Err(err) = store.save_profile(&active) {
            warn!("Failed to write initial profile '{}': {err}", active);
        }

        store
    }

    /// Returns a snapshot of the currently active profile's config.
    pub fn snapshot(&self) -> Config {
        self.profiles
            .read()
            .get(&*self.active_profile.read())
            .cloned()
            .unwrap_or_default()
    }

    /// Mutates the currently active profile's config.
    pub fn update<F, R>(&self, f: F) -> R
    where
        F: FnOnce(&mut Config) -> R,
    {
        let name = self.active_profile.read().clone();
        let mut guard = self.profiles.write();
        let config = guard.get_mut(&name).expect("active profile must exist");
        f(config)
    }

    /// Atomically writes the active profile to `configs/<name>.json` and to the legacy root `config.json`.
    pub fn save(&self) -> anyhow::Result<()> {
        let name = self.active_profile.read().clone();
        self.save_profile(&name)?;
        // Legacy compatibility: also write the active profile to the root config.json.
        let config = self.snapshot();
        let json = serde_json::to_string_pretty(&config)?;
        let tmp_path = PathBuf::from(DEFAULT_CONFIG_PATH).with_extension("json.tmp");
        fs::write(&tmp_path, format!("{json}\n"))?;
        fs::rename(&tmp_path, DEFAULT_CONFIG_PATH)?;
        Ok(())
    }

    /// Saves a specific profile to `configs/<name>.json`.
    pub fn save_profile(&self, name: &str) -> anyhow::Result<()> {
        let config = self.profiles.read().get(name).cloned();
        let Some(config) = config else {
            anyhow::bail!("Profile '{}' not found", name);
        };
        let json = serde_json::to_string_pretty(&config)?;
        let path = self.configs_dir.join(format!("{name}.json"));
        let tmp_path = path.with_extension("json.tmp");
        fs::write(&tmp_path, format!("{json}\n"))?;
        fs::rename(&tmp_path, &path)?;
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

    /// Returns the name of the currently active profile.
    pub fn active_profile_name(&self) -> String {
        self.active_profile.read().clone()
    }

    /// Returns the names of all loaded profiles.
    pub fn profile_names(&self) -> Vec<String> {
        self.profiles.read().keys().cloned().collect()
    }

    /// Returns a clone of the config for a specific profile, if it exists.
    pub fn profile_config(&self, name: &str) -> Option<Config> {
        self.profiles.read().get(name).cloned()
    }

    /// Switches the active profile to `name`. Returns false if the profile does not exist.
    pub fn switch_profile(&self, name: &str) -> bool {
        if self.profiles.read().contains_key(name) {
            *self.active_profile.write() = name.to_string();
            true
        } else {
            false
        }
    }

    /// Creates a new profile with default config and persists it to disk.
    pub fn create_profile(&self, name: impl Into<String>) -> bool {
        let name = name.into();
        {
            let mut profiles = self.profiles.write();
            if profiles.contains_key(&name) {
                return false;
            }
            profiles.insert(name.clone(), Config::default());
        }
        self.save_profile(&name).is_ok()
    }

    /// Deletes a profile. Cannot delete the last remaining profile.
    pub fn delete_profile(&self, name: &str) -> bool {
        let len = {
            let profiles = self.profiles.read();
            if profiles.len() <= 1 || !profiles.contains_key(name) {
                return false;
            }
            profiles.len()
        };
        if len <= 1 {
            return false;
        }

        let was_active = {
            let active = self.active_profile.read();
            *active == name
        };

        if was_active {
            // Switch to another profile first.
            let replacement: Option<String> =
                self.profiles.read().keys().find(|k| *k != name).cloned();
            if let Some(next) = replacement {
                *self.active_profile.write() = next;
            }
        }

        self.profiles.write().remove(name);

        let path = self.configs_dir.join(format!("{name}.json"));
        let _ = fs::remove_file(&path);
        true
    }

    /// Exports a profile to a JSON file at `path`.
    pub fn export_profile(&self, name: &str, path: impl AsRef<Path>) -> anyhow::Result<()> {
        let config = self.profiles.read().get(name).cloned();
        let Some(config) = config else {
            anyhow::bail!("Profile '{}' not found", name);
        };
        let json = serde_json::to_string_pretty(&config)?;
        fs::write(path.as_ref(), format!("{json}\n"))?;
        Ok(())
    }

    /// Imports a profile from a JSON file. If `name` is None, uses the file stem.
    /// Returns the final profile name (may be auto-renamed if a collision occurs).
    pub fn import_profile(
        &self,
        path: impl AsRef<Path>,
        name: Option<String>,
    ) -> anyhow::Result<String> {
        let raw = fs::read_to_string(path.as_ref())?;
        let config: Config = serde_json::from_str(&raw)?;
        let base = name.unwrap_or_else(|| {
            path.as_ref()
                .file_stem()
                .and_then(|n| n.to_str())
                .unwrap_or("imported")
                .to_string()
        });
        let final_name = self.unique_profile_name(&base);
        self.profiles.write().insert(final_name.clone(), config);
        self.save_profile(&final_name)?;
        Ok(final_name)
    }

    fn unique_profile_name(&self, base: &str) -> String {
        let mut name = base.to_string();
        let mut counter: u32 = 1;
        while self.profiles.read().contains_key(&name) {
            name = format!("{} ({})", base, counter);
            counter += 1;
        }
        name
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
        assert_eq!(
            value["world"]["radar"]["pos"],
            serde_json::json!([10.0, 10.0])
        );
    }

    #[test]
    fn config_store_active_profile_snapshot_and_update() {
        let mut profiles = HashMap::new();
        profiles.insert("alpha".to_string(), Config::default());
        profiles.insert("beta".to_string(), Config::default());

        let mut beta = Config::default();
        beta.enabled = false;
        profiles.insert("beta".to_string(), beta);

        let store = ConfigStore::new(
            std::path::PathBuf::from("/tmp/test_configs"),
            profiles,
            "alpha".to_string(),
        );

        // Snapshot returns active profile config.
        let snap = store.snapshot();
        assert!(snap.enabled);
        assert_eq!(store.active_profile_name(), "alpha");

        // Update mutates active profile.
        store.update(|cfg| cfg.enabled = false);
        let snap = store.snapshot();
        assert!(!snap.enabled);

        // Switching profile returns the other config.
        assert!(store.switch_profile("beta"));
        let snap = store.snapshot();
        assert!(!snap.enabled);
        assert_eq!(store.active_profile_name(), "beta");
    }

    #[test]
    fn config_store_switch_profile_unknown_returns_false() {
        let mut profiles = HashMap::new();
        profiles.insert("alpha".to_string(), Config::default());
        let store = ConfigStore::new(
            std::path::PathBuf::from("/tmp/test_configs"),
            profiles,
            "alpha".to_string(),
        );
        assert!(!store.switch_profile("nonexistent"));
        assert_eq!(store.active_profile_name(), "alpha");
    }

    #[test]
    fn config_store_create_and_delete_profile() {
        let mut profiles = HashMap::new();
        profiles.insert("alpha".to_string(), Config::default());
        let store = ConfigStore::new(
            std::path::PathBuf::from("/tmp/test_configs"),
            profiles,
            "alpha".to_string(),
        );

        // Create new profile.
        assert!(store.create_profile("gamma"));
        assert!(store.profile_names().contains(&"gamma".to_string()));
        let gamma = store
            .profile_config("gamma")
            .expect("gamma profile must exist");
        assert!(gamma.enabled);

        // Cannot create duplicate.
        assert!(!store.create_profile("gamma"));

        // Cannot delete the last profile.
        let store_single = ConfigStore::new(
            std::path::PathBuf::from("/tmp/test_configs_single"),
            HashMap::from([("only".to_string(), Config::default())]),
            "only".to_string(),
        );
        assert!(!store_single.delete_profile("only"));

        // Can delete non-active profile.
        assert!(store.delete_profile("gamma"));
        assert!(!store.profile_names().contains(&"gamma".to_string()));
    }

    #[test]
    fn config_store_delete_active_switches_to_another() {
        let mut profiles = HashMap::new();
        profiles.insert("alpha".to_string(), Config::default());
        profiles.insert("beta".to_string(), Config::default());
        let store = ConfigStore::new(
            std::path::PathBuf::from("/tmp/test_configs"),
            profiles,
            "alpha".to_string(),
        );

        assert!(store.delete_profile("alpha"));
        assert_eq!(store.active_profile_name(), "beta");
        assert!(!store.profile_names().contains(&"alpha".to_string()));
    }

    #[test]
    fn config_store_export_import_roundtrip() {
        use std::fs;

        let mut profiles = HashMap::new();
        profiles.insert("alpha".to_string(), Config::default());
        let store = ConfigStore::new(
            std::path::PathBuf::from("/tmp/test_configs_export"),
            profiles,
            "alpha".to_string(),
        );

        let export_path = std::path::PathBuf::from("/tmp/test_exported_profile.json");
        let _ = fs::remove_file(&export_path);

        // Export active profile.
        assert!(store.export_profile("alpha", &export_path).is_ok());
        assert!(export_path.exists());

        // Import it under a new name.
        let imported = store
            .import_profile(&export_path, Some("imported_alpha".to_string()))
            .unwrap();
        assert_eq!(imported, "imported_alpha");
        assert!(store
            .profile_names()
            .contains(&"imported_alpha".to_string()));
        let imported_cfg = store
            .profile_config("imported_alpha")
            .expect("imported_alpha profile must exist");
        assert!(imported_cfg.enabled);

        // Import without explicit name uses file stem.
        let imported2 = store.import_profile(&export_path, None).unwrap();
        assert_eq!(imported2, "test_exported_profile");

        // Import with colliding name gets auto-renamed.
        let imported3 = store
            .import_profile(&export_path, Some("alpha".to_string()))
            .unwrap();
        assert_eq!(imported3, "alpha (1)");
        assert!(store.profile_names().contains(&"alpha (1)".to_string()));

        let _ = fs::remove_file(&export_path);
    }

    #[test]
    fn config_store_unique_profile_name() {
        let mut profiles = HashMap::new();
        profiles.insert("alpha".to_string(), Config::default());
        let store = ConfigStore::new(
            std::path::PathBuf::from("/tmp/test_configs_unique"),
            profiles,
            "alpha".to_string(),
        );

        assert_eq!(store.unique_profile_name("beta"), "beta");
        assert_eq!(store.unique_profile_name("alpha"), "alpha (1)");
        assert_eq!(store.unique_profile_name("alpha"), "alpha (1)");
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
}
