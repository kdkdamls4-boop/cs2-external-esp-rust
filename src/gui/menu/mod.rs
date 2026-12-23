use egui::{Align2, Color32, CornerRadius, FontFamily, FontId, Id, LayerId, Rect, Stroke, Ui};

use crate::config::{Config, ConfigStore, ThemePreset, DEFAULT_PANIC_KEY};
use crate::core::engine::types::Color;
use crate::core::engine::weapons::{ui_icons, weapon_info, WEAPON_INDICES};
use crate::gui::theme::ThemeManager;

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
enum MenuTab {
    Player,
    Skins,
    World,
    Settings,
    Profiles,
}

impl MenuTab {
    const ALL: [MenuTab; 5] = [
        MenuTab::Player,
        MenuTab::Skins,
        MenuTab::World,
        MenuTab::Settings,
        MenuTab::Profiles,
    ];

    fn label(self) -> &'static str {
        match self {
            MenuTab::Player => "Player",
            MenuTab::Skins => "Skins",
            MenuTab::World => "World",
            MenuTab::Settings => "Settings",
            MenuTab::Profiles => "Profiles",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            MenuTab::Player => ui_icons::PERSON,
            MenuTab::Skins => "",
            MenuTab::World => ui_icons::GLOBE,
            MenuTab::Settings => ui_icons::SETTINGS,
            MenuTab::Profiles => ui_icons::PEOPLE,
        }
    }
}

pub struct MenuState {
    active_tab: MenuTab,
    has_opened_menu: bool,
    last_rect: Option<Rect>,
    new_profile_name: String,
    export_path: String,
    import_path: String,
    import_profile_name: String,
    skin_weapon_index: i16,
    skin_name: String,
}

impl Default for MenuState {
    fn default() -> Self {
        Self::new()
    }
}

impl MenuState {
    pub fn new() -> Self {
        Self {
            active_tab: MenuTab::Player,
            has_opened_menu: false,
            last_rect: None,
            new_profile_name: String::new(),
            export_path: String::new(),
            import_path: String::new(),
            import_profile_name: String::new(),
            skin_weapon_index: 7,
            skin_name: String::new(),
        }
    }

    pub fn last_rect(&self) -> Option<Rect> {
        self.last_rect
    }

    pub fn render_startup_help(&mut self, ctx: &egui::Context, is_open: bool) {
        if is_open {
            self.has_opened_menu = true;
        }
        let alpha = ctx.animate_bool_with_time(
            Id::new("startup_help_visible"),
            !self.has_opened_menu,
            0.35,
        );
        if alpha <= 0.01 {
            return;
        }

        let screen = ctx.screen_rect();
        let painter = ctx.layer_painter(LayerId::background());
        let text = "To OPEN the menu, Use Insert or Right Shift keys\nTo CLOSE, press the End key";
        painter.text(
            egui::pos2(screen.center().x, 80.0),
            Align2::CENTER_TOP,
            text,
            FontId::new(14.0, FontFamily::Proportional),
            Color32::WHITE.gamma_multiply(alpha),
        );
    }

    pub fn render(
        &mut self,
        ctx: &egui::Context,
        store: &ConfigStore,
        theme: &mut ThemeManager,
        is_open: bool,
    ) {
        let open_anim = ctx.animate_bool_with_time(Id::new("main_menu_open"), is_open, 0.16);
        if open_anim <= 0.01 {
            self.last_rect = None;
            return;
        }

        let title = if cfg!(debug_assertions) {
            "github.com/IMXNOOBX/cs2-external-esp (rust) [DEV]"
        } else {
            "cs2-external-esp | rust"
        };

        let screen = ctx.screen_rect();
        let default_pos = egui::pos2(screen.center().x - 300.0, screen.center().y - 185.0);
        let y_slide = (1.0 - open_anim) * 10.0;

        let palette = theme.palette();
        let frame = egui::Frame::window(&ctx.style())
            .fill(palette.window_bg.to_color32().gamma_multiply(open_anim))
            .stroke(Stroke::new(
                1.0_f32,
                palette.border.to_color32().gamma_multiply(open_anim),
            ))
            .corner_radius(CornerRadius::same(12));

        let mut cfg = store.snapshot();
        let mut changed = false;

        let resp = egui::Window::new(title)
            .default_pos(egui::pos2(default_pos.x, default_pos.y + y_slide))
            .fixed_size(egui::vec2(600.0, 370.0))
            .collapsible(false)
            .resizable(false)
            .interactable(is_open)
            .frame(frame)
            .show(ctx, |ui| {
                ui.multiply_opacity(open_anim);

                ui.horizontal(|ui| {
                    // Left sidebar
                    ui.vertical(|ui| {
                        ui.set_width(126.0);
                        ui.set_min_height(330.0);

                        for tab in MenuTab::ALL {
                            let is_active = self.active_tab == tab;
                            let tab_anim = ctx.animate_bool_with_time(
                                Id::new(("tab_anim", tab as u8)),
                                is_active,
                                0.14,
                            );
                            let fill = palette
                                .widget_bg
                                .lerp(palette.header, tab_anim)
                                .to_color32();
                            let btn = egui::Button::new(format!("{}  {}", tab.icon(), tab.label()))
                                .fill(fill)
                                .min_size(egui::vec2(120.0, 28.0));

                            if ui.add(btn).clicked() {
                                self.active_tab = tab;
                            }
                        }

                        ui.add_space(120.0);
                        ui.horizontal(|ui| {
                            ui.add_space(10.0);
                            ui.hyperlink_to(ui_icons::DISCORD, "https://discord.gg/pRew8ZDkyp");
                            ui.add_space(10.0);
                            ui.hyperlink_to(
                                ui_icons::GITHUB,
                                "https://github.com/IMXNOOBX/cs2-external-esp",
                            );
                        });
                        ui.separator();
                        changed |= ui.checkbox(&mut cfg.enabled, "Enable").changed();
                    });

                    ui.separator();

                    // Right tab content
                    egui::ScrollArea::vertical()
                        .id_salt("menu_tab_content")
                        .show(ui, |ui| {
                            ui.set_min_width(440.0);
                            match self.active_tab {
                                MenuTab::Player => changed |= render_player_tab(ui, &mut cfg),
                                MenuTab::Skins => changed |= render_skins_tab(ui, &mut cfg, self),
                                MenuTab::World => changed |= render_world_tab(ui, &mut cfg),
                                MenuTab::Settings => {
                                    changed |= render_settings_tab(ui, &mut cfg, theme);
                                }
                                MenuTab::Profiles => {
                                    changed |= render_profiles_tab(ui, store, self);
                                }
                            }
                        });
                });
            });

        self.last_rect = resp.map(|r| r.response.rect);

        if changed {
            store.update(|c| *c = cfg);
        }
    }
}

fn color_picker(ui: &mut Ui, label: &str, color: &mut Color) -> bool {
    let mut c32 = color.to_color32();
    let resp = ui.color_edit_button_srgba(&mut c32).on_hover_text(label);
    if resp.changed() {
        *color = Color::from_color32(c32);
        true
    } else {
        false
    }
}

fn render_player_tab(ui: &mut Ui, cfg: &mut Config) -> bool {
    let mut changed = false;

    ui.heading("Visuals");
    ui.separator();

    ui.columns(2, |cols| {
        cols[0].horizontal(|ui| {
            changed |= ui.checkbox(&mut cfg.esp.box_esp, "Box").changed();
            ui.add_enabled_ui(cfg.esp.box_esp, |ui| {
                changed |= color_picker(ui, "Team box color", &mut cfg.esp.colors.box_team);
                changed |= color_picker(ui, "Enemy box color", &mut cfg.esp.colors.box_enemy);
            });
        });

        cols[0].horizontal(|ui| {
            changed |= ui.checkbox(&mut cfg.esp.skeleton, "Skeleton").changed();
            ui.add_enabled_ui(cfg.esp.skeleton, |ui| {
                changed |=
                    color_picker(ui, "Team skeleton color", &mut cfg.esp.colors.skeleton_team);
                changed |= color_picker(
                    ui,
                    "Enemy skeleton color",
                    &mut cfg.esp.colors.skeleton_enemy,
                );
            });
        });

        cols[0].horizontal(|ui| {
            changed |= ui
                .checkbox(&mut cfg.esp.head_tracker, "Head Tracker")
                .changed();
            ui.add_enabled_ui(cfg.esp.head_tracker, |ui| {
                changed |= color_picker(
                    ui,
                    "Team head tracker color",
                    &mut cfg.esp.colors.tracker_team,
                );
                changed |= color_picker(
                    ui,
                    "Enemy head tracker color",
                    &mut cfg.esp.colors.tracker_enemy,
                );
            });
        });

        cols[0].horizontal(|ui| {
            changed |= ui.checkbox(&mut cfg.esp.tracers, "Tracers").changed();
            ui.add_enabled_ui(cfg.esp.tracers, |ui| {
                changed |= color_picker(ui, "Team tracer color", &mut cfg.esp.colors.tracer_team);
                changed |= color_picker(ui, "Enemy tracer color", &mut cfg.esp.colors.tracer_enemy);
            });
        });

        changed |= cols[1].checkbox(&mut cfg.esp.health, "Health").changed();
        if cfg.esp.health {
            changed |= cols[1]
                .checkbox(&mut cfg.esp.health_number, "Health Number")
                .changed();
        }
        changed |= cols[1].checkbox(&mut cfg.esp.armor, "Armor").changed();
        changed |= cols[1]
            .checkbox(&mut cfg.esp.spotted, "Spotted")
            .on_hover_text("ESP will only be visible if the player has been spotted by you")
            .changed();
        changed |= cols[1].checkbox(&mut cfg.esp.team, "Show Team").changed();
    });

    ui.add_space(8.0);
    ui.heading("Flags");
    ui.separator();

    ui.columns(2, |cols| {
        cols[0].horizontal(|ui| {
            changed |= ui.checkbox(&mut cfg.esp.flags.flashed, "Flashed").changed();
            ui.add_enabled_ui(cfg.esp.flags.flashed, |ui| {
                changed |= color_picker(
                    ui,
                    "Team flashed color",
                    &mut cfg.esp.colors.flags.flashed_team,
                );
                changed |= color_picker(
                    ui,
                    "Enemy flashed color",
                    &mut cfg.esp.colors.flags.flashed_enemy,
                );
            });
        });

        cols[0].horizontal(|ui| {
            changed |= ui
                .checkbox(&mut cfg.esp.flags.reloading, "Reloading")
                .changed();
            ui.add_enabled_ui(cfg.esp.flags.reloading, |ui| {
                changed |= color_picker(
                    ui,
                    "Team reloading color",
                    &mut cfg.esp.colors.flags.reloading_team,
                );
                changed |= color_picker(
                    ui,
                    "Enemy reloading color",
                    &mut cfg.esp.colors.flags.reloading_enemy,
                );
            });
        });

        cols[0].horizontal(|ui| {
            changed |= ui
                .checkbox(&mut cfg.esp.flags.defusing, "Defusing")
                .changed();
            ui.add_enabled_ui(cfg.esp.flags.defusing, |ui| {
                changed |= color_picker(
                    ui,
                    "Team defusing color",
                    &mut cfg.esp.colors.flags.defusing_team,
                );
                changed |= color_picker(
                    ui,
                    "Enemy defusing color",
                    &mut cfg.esp.colors.flags.defusing_enemy,
                );
            });
        });

        cols[0].horizontal(|ui| {
            changed |= ui.checkbox(&mut cfg.esp.flags.scoped, "Scoped").changed();
            ui.add_enabled_ui(cfg.esp.flags.scoped, |ui| {
                changed |= color_picker(
                    ui,
                    "Team scoped color",
                    &mut cfg.esp.colors.flags.scoped_team,
                );
                changed |= color_picker(
                    ui,
                    "Enemy scoped color",
                    &mut cfg.esp.colors.flags.scoped_enemy,
                );
            });
        });

        cols[0].horizontal(|ui| {
            changed |= ui.checkbox(&mut cfg.esp.flags.has_c4, "Has C4").changed();
            ui.add_enabled_ui(cfg.esp.flags.has_c4, |ui| {
                changed |= color_picker(ui, "Team C4 color", &mut cfg.esp.colors.flags.c4_team);
                changed |= color_picker(ui, "Enemy C4 color", &mut cfg.esp.colors.flags.c4_enemy);
            });
        });

        changed |= cols[1].checkbox(&mut cfg.esp.flags.name, "Name").changed();
        changed |= cols[1]
            .checkbox(&mut cfg.esp.flags.money, "Money")
            .changed();
        changed |= cols[1]
            .checkbox(&mut cfg.esp.flags.weapon, "Weapon")
            .changed();
        changed |= cols[1]
            .checkbox(&mut cfg.esp.flags.skin, "Skin")
            .on_hover_text("Show the skin label assigned in the Skins tab.")
            .changed();
        changed |= cols[1].checkbox(&mut cfg.esp.flags.ammo, "Ammo").changed();
        changed |= cols[1].checkbox(&mut cfg.esp.flags.ping, "Ping").changed();
    });

    ui.add_space(8.0);
    ui.heading("ESP Style");
    ui.separator();
    ui.horizontal(|ui| {
        changed |= ui
            .add(
                egui::Slider::new(&mut cfg.esp.style.box_thickness, 0.5..=4.0)
                    .text("Box thickness")
                    .suffix(" px"),
            )
            .changed();
        changed |= ui
            .add(
                egui::Slider::new(&mut cfg.esp.style.skeleton_thickness, 0.5..=4.0)
                    .text("Skeleton thickness")
                    .suffix(" px"),
            )
            .changed();
    });
    ui.horizontal(|ui| {
        changed |= ui
            .add(
                egui::Slider::new(&mut cfg.esp.style.head_tracker_radius, 0.5..=4.0)
                    .text("Head tracker radius")
                    .suffix(" px"),
            )
            .changed();
        changed |= ui
            .add(
                egui::Slider::new(&mut cfg.esp.style.flag_font_size, 8.0..=24.0)
                    .text("Flag font size")
                    .suffix(" px"),
            )
            .changed();
    });
    ui.horizontal(|ui| {
        changed |= ui
            .add(
                egui::Slider::new(&mut cfg.esp.style.global_alpha, 0.1..=1.0)
                    .text("Global ESP alpha")
                    .suffix(" %"),
            )
            .changed();
    });

    changed
}

fn render_world_tab(ui: &mut Ui, cfg: &mut Config) -> bool {
    let mut changed = false;

    ui.heading("Bomb");
    ui.separator();
    ui.horizontal(|ui| {
        changed |= ui.checkbox(&mut cfg.esp.bomb, "Bomb ESP").changed();
        changed |= color_picker(ui, "Bomb color", &mut cfg.esp.bomb_color);
    });
    changed |= ui
        .checkbox(&mut cfg.world.bomb.location, "Bomb Location")
        .changed();
    changed |= ui
        .checkbox(&mut cfg.world.bomb.timer, "Bomb Timer")
        .changed();
    changed |= ui
        .checkbox(&mut cfg.world.bomb.hud, "Bomb HUD Only")
        .changed();

    ui.add_space(6.0);
    ui.heading("Spectator list");
    ui.separator();
    changed |= ui
        .checkbox(&mut cfg.world.spectators.enabled, "Enable")
        .changed();
    if cfg.world.spectators.enabled {
        changed |= ui
            .checkbox(&mut cfg.world.spectators.detailed, "Detailed")
            .changed();
        changed |= ui
            .checkbox(&mut cfg.world.spectators.self_only, "Only Self")
            .on_hover_text("Only display users spectating you")
            .changed();
    }

    ui.add_space(6.0);
    ui.heading("Misc");
    ui.separator();
    changed |= ui
        .checkbox(&mut cfg.world.crosshair.enabled, "Crosshair")
        .changed();
    changed |= ui
        .checkbox(&mut cfg.world.velocity.enabled, "Velocity Graph")
        .changed();
    if cfg!(debug_assertions) && cfg.world.velocity.enabled {
        changed |= ui
            .add(
                egui::Slider::new(&mut cfg.world.velocity.sample_rate, 1..=100).text("Sample rate"),
            )
            .changed();
        changed |= ui
            .add(
                egui::Slider::new(&mut cfg.world.velocity.sample_length, 1.0..=20.0)
                    .text("Sample length"),
            )
            .changed();
    }

    ui.add_space(6.0);
    ui.heading("Radar");
    ui.separator();
    ui.horizontal(|ui| {
        changed |= ui.checkbox(&mut cfg.world.radar.enabled, "Radar").changed();
        ui.add_enabled_ui(cfg.world.radar.enabled, |ui| {
            changed |= ui
                .add(
                    egui::Slider::new(&mut cfg.world.radar.range, 100.0..=8000.0)
                        .suffix(" u")
                        .text("Range"),
                )
                .changed();
        });
    });
    ui.add_enabled_ui(cfg.world.radar.enabled, |ui| {
        changed |= ui
            .checkbox(&mut cfg.world.radar.no_rotate, "Disable Rotation")
            .changed();
    });

    changed
}

fn render_settings_tab(ui: &mut Ui, cfg: &mut Config, theme: &mut ThemeManager) -> bool {
    let mut changed = false;

    ui.heading("Appearance");
    ui.separator();
    ui.horizontal(|ui| {
        ui.label("Theme:");
        for preset in ThemePreset::ALL {
            if ui
                .selectable_label(cfg.settings.theme == preset, preset.label())
                .clicked()
            {
                cfg.settings.theme = preset;
                theme.set_target(preset);
                changed = true;
            }
        }
    });

    ui.add_space(6.0);
    ui.heading("Misc");
    ui.separator();
    changed |= ui
        .checkbox(&mut cfg.settings.streamproof, "Streamproof")
        .changed();
    changed |= ui
        .checkbox(&mut cfg.settings.watermark, "Watermark")
        .changed();
    changed |= ui.checkbox(&mut cfg.settings.vsync, "VSync").changed();
    changed |= ui
        .checkbox(&mut cfg.settings.free_cpu, "Free CPU")
        .on_hover_text("Let the CPU sleep to free resources")
        .changed();

    ui.horizontal(|ui| {
        ui.label("Panic key:");
        ui.add(
            egui::DragValue::new(&mut cfg.settings.panic_key)
                .range(0..=255)
                .speed(1.0),
        )
        .on_hover_text(
            "Virtual-key code for the panic hotkey (default: 0x24 = HOME).\n\
                         Press it to instantly hide the overlay and close the menu.\n\
                         Press again to restore.",
        );
        if cfg.settings.panic_key == DEFAULT_PANIC_KEY {
            ui.label("(HOME)");
        }
    });

    ui.add_space(6.0);
    ui.heading("Notes");
    ui.separator();
    ui.label(
        "If you experience bad performance/lag try the following:\n\
         - Disable ESP VSync\n\
         - Disable VSync in game\n\
         - Disable \"Free CPU\" for lowest latency",
    );

    if cfg!(debug_assertions) {
        ui.add_space(6.0);
        ui.heading("Dev");
        ui.separator();
        changed |= ui.checkbox(&mut cfg.dev.console, "Console").changed();
        let mut rate = cfg.dev.cache_refresh_rate_ms as i32;
        if ui
            .add(
                egui::Slider::new(&mut rate, 1..=100)
                    .suffix("ms")
                    .text("Cache Refresh Rate"),
            )
            .changed()
        {
            cfg.dev.cache_refresh_rate_ms = rate as u64;
            changed = true;
        }
        changed |= ui
            .checkbox(&mut cfg.dev.force_show_flags, "Force Show Flags")
            .changed();
        changed |= ui
            .checkbox(&mut cfg.dev.show_debug_window, "Show Debug Window")
            .changed();
    }

    changed
}

fn render_profiles_tab(ui: &mut Ui, store: &ConfigStore, state: &mut MenuState) -> bool {
    let mut changed = false;

    ui.heading("Configuration Profiles");
    ui.separator();

    let active = store.active_profile_name();
    let names: Vec<String> = store.profile_names();

    // Profile list with switch buttons.
    egui::ScrollArea::vertical()
        .max_height(180.0)
        .show(ui, |ui| {
            for name in &names {
                let is_active = name == &active;
                let label = if is_active {
                    format!("{}  ●", name)
                } else {
                    format!("{}  ○", name)
                };
                let btn = egui::Button::new(label);
                if !is_active && ui.add(btn).clicked() && store.switch_profile(name) {
                    changed = true;
                }
                if is_active {
                    ui.label("Active profile — changes below apply to this profile.");
                }
            }
        });

    ui.add_space(8.0);

    // Create new profile.
    ui.heading("Create Profile");
    ui.separator();
    ui.horizontal(|ui| {
        ui.text_edit_singleline(&mut state.new_profile_name);
        if ui.button("Create").clicked() {
            let name = state.new_profile_name.trim().to_string();
            if !name.is_empty() && store.create_profile(&name) {
                state.new_profile_name.clear();
                changed = true;
            }
        }
    });

    ui.add_space(8.0);

    // Delete profile.
    ui.heading("Delete Profile");
    ui.separator();
    ui.horizontal(|ui| {
        if ui.button("Delete Active").clicked() && names.len() > 1 && store.delete_profile(&active)
        {
            changed = true;
        }
        if names.len() <= 1 {
            ui.label("(cannot delete the last profile)");
        }
    });

    ui.add_space(8.0);

    // Export profile.
    ui.heading("Export Profile");
    ui.separator();
    ui.horizontal(|ui| {
        ui.text_edit_singleline(&mut state.export_path);
        if ui.button("Export to File").clicked() {
            let path = state.export_path.trim();
            if !path.is_empty() {
                if let Err(err) = store.export_profile(&active, path) {
                    // Silently ignore; in a real build we'd show a tooltip.
                    let _ = err;
                } else {
                    state.export_path.clear();
                }
            }
        }
    });

    ui.add_space(8.0);

    // Import profile.
    ui.heading("Import Profile");
    ui.separator();
    ui.horizontal(|ui| {
        ui.text_edit_singleline(&mut state.import_path);
        ui.label("as:");
        ui.text_edit_singleline(&mut state.import_profile_name);
        if ui.button("Import from File").clicked() {
            let path = state.import_path.trim();
            let name = if state.import_profile_name.trim().is_empty() {
                None
            } else {
                Some(state.import_profile_name.trim().to_string())
            };
            if !path.is_empty() {
                match store.import_profile(path, name) {
                    Ok(_) => {
                        state.import_path.clear();
                        state.import_profile_name.clear();
                        changed = true;
                    }
                    Err(_) => {
                        // Ignore import errors silently.
                    }
                }
            }
        }
    });

    changed
}

fn render_skins_tab(ui: &mut Ui, cfg: &mut Config, state: &mut MenuState) -> bool {
    let mut changed = false;

    ui.heading("Weapon Skins");
    ui.separator();
    ui.label(
        "Assign a skin label to a weapon. The ESP shows the label and colors the weapon icon.",
    );
    ui.label(
        "Note: this only changes the overlay's ESP rendering. It does not change weapon models in the game.",
    );

    ui.add_space(8.0);

    let selected_name = weapon_info(state.skin_weapon_index).0.to_string();
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt("skin_weapon_combo")
            .selected_text(selected_name)
            .show_ui(ui, |ui| {
                for &idx in WEAPON_INDICES {
                    ui.selectable_value(&mut state.skin_weapon_index, idx, weapon_info(idx).0);
                }
            });
        ui.text_edit_singleline(&mut state.skin_name);
        if ui.button("Apply").clicked() {
            let skin = state.skin_name.trim();
            if !skin.is_empty() {
                cfg.esp
                    .skins
                    .weapon_overrides
                    .insert(state.skin_weapon_index, skin.to_string());
                cfg.esp.flags.skin = true;
                state.skin_name.clear();
                changed = true;
            }
        }
    });

    ui.add_space(8.0);

    ui.horizontal(|ui| {
        ui.label("Assigned skins:");
        if ui.button("Clear all").clicked() {
            cfg.esp.skins.clear();
            changed = true;
        }
    });

    let mut overrides: Vec<(i16, String)> = cfg
        .esp
        .skins
        .weapon_overrides
        .iter()
        .map(|(idx, skin)| (*idx, skin.clone()))
        .collect();
    overrides.sort_by_key(|(idx, _)| *idx);

    if overrides.is_empty() {
        ui.label("No skin overrides assigned.");
    } else {
        for (idx, skin) in overrides {
            let name = weapon_info(idx).0;
            ui.horizontal(|ui| {
                ui.label(format!("{name} ({idx})"));
                ui.label(skin);
                if ui.button("Remove").clicked() {
                    cfg.esp.skins.remove(idx);
                    changed = true;
                }
            });
        }
    }

    ui.add_space(6.0);
    ui.label("Profiles save these overrides together with the rest of the configuration.");

    changed
}
