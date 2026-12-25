use egui::{
    Align2, Color32, CornerRadius, FontFamily, FontId, Id, LayerId, Rect, Stroke, StrokeKind, Ui,
};
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;

use crate::config::{AimTarget, Config, ConfigStore, ThemePreset};
use crate::core::engine::skin_changer_db;
use crate::core::engine::types::Color;
use crate::core::engine::weapons::{ui_icons, weapon_icons, weapon_info};
use crate::gui::skin_images::SkinImageCache;
use crate::gui::theme::ThemeManager;

const VK_END_CODE: u8 = 0x23;
const VK_INSERT_CODE: u8 = 0x2D;
const VK_RSHIFT_CODE: u8 = 0xA1;
const VK_ESCAPE_CODE: u8 = 0x1B;

const NOTE_COLOR: Color32 = Color32::from_rgb(235, 185, 75);
const DANGER_COLOR: Color32 = Color32::from_rgb(220, 75, 75);
const SUCCESS_COLOR: Color32 = Color32::from_rgb(80, 210, 110);

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
enum MenuTab {
    Player,
    Combat,
    Skins,
    World,
    Settings,
    Profiles,
}

impl MenuTab {
    const ALL: [MenuTab; 6] = [
        MenuTab::Player,
        MenuTab::Combat,
        MenuTab::Skins,
        MenuTab::World,
        MenuTab::Settings,
        MenuTab::Profiles,
    ];

    fn label(self) -> &'static str {
        match self {
            MenuTab::Player => "Player",
            MenuTab::Combat => "Combat",
            MenuTab::Skins => "Skins",
            MenuTab::World => "World",
            MenuTab::Settings => "Settings",
            MenuTab::Profiles => "Profiles",
        }
    }

    fn icon(self) -> (&'static str, FontFamily) {
        match self {
            MenuTab::Player => (ui_icons::PERSON, FontFamily::Name("icons".into())),
            MenuTab::Combat => (ui_icons::RELOAD, FontFamily::Name("icons".into())),
            MenuTab::Skins => (
                weapon_icons::KNIFE_KARAMBIT,
                FontFamily::Name("weapons".into()),
            ),
            MenuTab::World => (ui_icons::GLOBE, FontFamily::Name("icons".into())),
            MenuTab::Settings => (ui_icons::SETTINGS, FontFamily::Name("icons".into())),
            MenuTab::Profiles => (ui_icons::PEOPLE, FontFamily::Name("icons".into())),
        }
    }
}

/// Hotkeys that can be rebound from the menu.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
enum KeyBind {
    Panic,
    Aim,
    Trigger,
}

pub struct MenuState {
    active_tab: MenuTab,
    has_opened_menu: bool,
    last_rect: Option<Rect>,
    new_profile_name: String,
    export_path: String,
    import_path: String,
    import_profile_name: String,
    profile_status: Option<(bool, String)>,
    confirm_delete_profile: Option<String>,
    skin_weapon_index: i16,
    skin_search: String,
    pending_skin: Option<(i16, u32)>,
    skin_images: SkinImageCache,
    confirm_clear_skins: bool,
    capturing_key: Option<KeyBind>,
    capture_held_vks: [bool; 256],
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
            profile_status: None,
            confirm_delete_profile: None,
            skin_weapon_index: 7,
            skin_search: String::new(),
            pending_skin: None,
            skin_images: SkinImageCache::default(),
            confirm_clear_skins: false,
            capturing_key: None,
            capture_held_vks: [false; 256],
        }
    }

    pub fn last_rect(&self) -> Option<Rect> {
        self.last_rect
    }

    pub fn is_capturing_key(&self) -> bool {
        self.capturing_key.is_some()
    }

    fn begin_key_capture(&mut self, target: KeyBind) {
        self.capturing_key = Some(target);
        for vk in 0x01u8..=0xFEu8 {
            self.capture_held_vks[vk as usize] = is_vk_down(vk);
        }
    }

    fn poll_captured_key(&mut self, ctx: &egui::Context) -> Option<(KeyBind, u8)> {
        let target = self.capturing_key?;
        ctx.request_repaint();

        for vk in 0x01u8..=0xFEu8 {
            // Skip generic modifier placeholders so L/R specific VK codes are captured.
            if matches!(vk, 0x10..=0x12) {
                continue;
            }
            let down = is_vk_down(vk);
            let was_down = self.capture_held_vks[vk as usize];
            self.capture_held_vks[vk as usize] = down;

            if down && !was_down {
                self.capturing_key = None;
                if vk == VK_ESCAPE_CODE {
                    return None;
                }
                return Some((target, vk));
            }
        }
        None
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
        let text = "To OPEN the menu, press Insert or Right Shift\nTo EXIT, press End";
        let font = FontId::new(14.0, FontFamily::Proportional);
        let galley = painter.layout(
            text.to_owned(),
            font,
            Color32::WHITE.gamma_multiply(alpha),
            screen.width().max(200.0) - 40.0,
        );

        let pad_x = 14.0;
        let pad_y = 8.0;
        let size = egui::vec2(galley.size().x + pad_x * 2.0, galley.size().y + pad_y * 2.0);
        let rect = Rect::from_center_size(egui::pos2(screen.center().x, 80.0 + size.y * 0.5), size);

        painter.rect_filled(
            rect,
            CornerRadius::same(8),
            Color32::from_rgba_unmultiplied(10, 10, 14, (195.0 * alpha).round() as u8),
        );
        painter.rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(
                1.0_f32,
                Color32::from_rgba_unmultiplied(110, 110, 120, (180.0 * alpha).round() as u8),
            ),
            StrokeKind::Inside,
        );
        painter.galley(
            egui::pos2(rect.min.x + pad_x, rect.min.y + pad_y),
            galley,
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
        if !is_open || !matches!(self.active_tab, MenuTab::Settings | MenuTab::Combat) {
            self.capturing_key = None;
        }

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
        let min_w = 640.0_f32.min((screen.width() - 20.0).max(240.0));
        let min_h = 420.0_f32.min((screen.height() - 20.0).max(200.0));
        let default_size = egui::vec2(
            720.0_f32.min((screen.width() - 20.0).max(min_w)),
            520.0_f32.min((screen.height() - 20.0).max(min_h)),
        );
        let default_pos = egui::pos2(
            (screen.center().x - default_size.x * 0.5).max(10.0),
            (screen.center().y - default_size.y * 0.5).max(10.0),
        );
        let max_size = egui::vec2(
            (screen.width() - 20.0).max(min_w),
            (screen.height() - 20.0).max(min_h),
        );

        let palette = theme.palette();
        let frame = egui::Frame::window(&ctx.style())
            .fill(palette.window_bg.to_color32().gamma_multiply(open_anim))
            .stroke(Stroke::new(
                1.0_f32,
                palette.border.to_color32().gamma_multiply(open_anim),
            ))
            .corner_radius(CornerRadius::same(12));

        let initial_profile_revision = store.profile_revision();
        let mut cfg = store.snapshot();
        let mut cfg_changed = false;

        let resp = egui::Window::new(title)
            .id(Id::new("main_menu_window"))
            .default_pos(default_pos)
            .default_size(default_size)
            .min_size(egui::vec2(min_w, min_h))
            .max_size(max_size)
            .collapsible(false)
            .resizable(true)
            .interactable(is_open)
            .frame(frame)
            .show(ctx, |ui| {
                ui.multiply_opacity(open_anim);

                let content_w = ui.available_width().max(min_w - 24.0);
                let content_h = ui.available_height().max(min_h - 48.0);
                let sidebar_w = 142.0_f32;
                let right_w = (content_w - sidebar_w - 16.0).max(360.0);

                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(sidebar_w, content_h),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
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
                                let stroke_col =
                                    palette.border.lerp(palette.accent, tab_anim).to_color32();
                                let text_col = palette.text.to_color32();

                                let (rect, response) = ui.allocate_exact_size(
                                    egui::vec2(132.0, 30.0),
                                    egui::Sense::click(),
                                );
                                if response.hovered() && !is_active {
                                    ui.painter().rect_filled(
                                        rect,
                                        CornerRadius::same(5),
                                        palette.widget_hovered.to_color32(),
                                    );
                                } else {
                                    ui.painter().rect_filled(rect, CornerRadius::same(5), fill);
                                }
                                ui.painter().rect_stroke(
                                    rect,
                                    CornerRadius::same(5),
                                    Stroke::new(1.0_f32, stroke_col),
                                    StrokeKind::Inside,
                                );
                                if tab_anim > 0.01 {
                                    let bar_rect = Rect::from_min_max(
                                        egui::pos2(rect.min.x + 1.0, rect.min.y + 5.0),
                                        egui::pos2(rect.min.x + 4.0, rect.max.y - 5.0),
                                    );
                                    ui.painter().rect_filled(
                                        bar_rect,
                                        CornerRadius::same(2),
                                        palette.accent.to_color32().gamma_multiply(tab_anim),
                                    );
                                }

                                let (icon, icon_family) = tab.icon();
                                ui.painter().text(
                                    egui::pos2(rect.min.x + 18.0, rect.center().y),
                                    Align2::CENTER_CENTER,
                                    icon,
                                    FontId::new(13.0, icon_family),
                                    text_col,
                                );
                                ui.painter().text(
                                    egui::pos2(rect.min.x + 34.0, rect.center().y),
                                    Align2::LEFT_CENTER,
                                    tab.label(),
                                    FontId::new(13.5, FontFamily::Proportional),
                                    text_col,
                                );

                                if response.clicked() {
                                    if self.active_tab != tab {
                                        self.capturing_key = None;
                                    }
                                    self.active_tab = tab;
                                }
                                ui.add_space(2.0);
                            }

                            ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                                cfg_changed |= ui.checkbox(&mut cfg.enabled, "Enable").changed();
                                ui.separator();
                                ui.horizontal(|ui| {
                                    ui.add_space(10.0);
                                    ui.hyperlink_to(
                                        ui_icons::DISCORD,
                                        "https://discord.gg/pRew8ZDkyp",
                                    )
                                    .on_hover_text("Join Discord");
                                    ui.add_space(10.0);
                                    ui.hyperlink_to(
                                        ui_icons::GITHUB,
                                        "https://github.com/IMXNOOBX/cs2-external-esp",
                                    )
                                    .on_hover_text("Open GitHub repository");
                                });
                            });
                        },
                    );

                    ui.separator();

                    ui.allocate_ui_with_layout(
                        egui::vec2(right_w, content_h),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("menu_tab_content")
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    match self.active_tab {
                                        MenuTab::Player => {
                                            cfg_changed |= render_player_tab(ui, &mut cfg);
                                        }
                                        MenuTab::Combat => {
                                            cfg_changed |=
                                                render_combat_tab(ctx, ui, &mut cfg, self);
                                        }
                                        MenuTab::Skins => {
                                            cfg_changed |= render_skins_tab(ui, &mut cfg, self);
                                        }
                                        MenuTab::World => {
                                            cfg_changed |= render_world_tab(ui, &mut cfg);
                                        }
                                        MenuTab::Settings => {
                                            cfg_changed |=
                                                render_settings_tab(ctx, ui, &mut cfg, theme, self);
                                        }
                                        MenuTab::Profiles => {
                                            // Profile actions mutate `store` directly; never overwrite
                                            // the newly activated profile with the pre-render `cfg`.
                                            render_profiles_tab(ui, store, self);
                                        }
                                    }
                                });
                        },
                    );
                });
            });

        self.last_rect = resp.map(|r| r.response.rect);

        if cfg_changed && store.profile_revision() == initial_profile_revision {
            store.update(|c| *c = cfg);
            store.save_in_background();
        }
    }
}

fn is_vk_down(vk: u8) -> bool {
    unsafe { (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 }
}

fn vk_key_name(vk: u8) -> String {
    match vk {
        0 => "None".to_owned(),
        0x01 => "LMB".to_owned(),
        0x02 => "RMB".to_owned(),
        0x03 => "CANCEL".to_owned(),
        0x04 => "MMB".to_owned(),
        0x05 => "XBUTTON1".to_owned(),
        0x06 => "XBUTTON2".to_owned(),
        0x08 => "BACKSPACE".to_owned(),
        0x09 => "TAB".to_owned(),
        0x0D => "ENTER".to_owned(),
        0x13 => "PAUSE".to_owned(),
        0x14 => "CAPSLOCK".to_owned(),
        0x1B => "ESC".to_owned(),
        0x20 => "SPACE".to_owned(),
        0x21 => "PGUP".to_owned(),
        0x22 => "PGDN".to_owned(),
        0x23 => "END".to_owned(),
        0x24 => "HOME".to_owned(),
        0x25 => "LEFT".to_owned(),
        0x26 => "UP".to_owned(),
        0x27 => "RIGHT".to_owned(),
        0x28 => "DOWN".to_owned(),
        0x2C => "PRTSCR".to_owned(),
        0x2D => "INSERT".to_owned(),
        0x2E => "DELETE".to_owned(),
        0x30..=0x39 | 0x41..=0x5A => (vk as char).to_string(),
        0x60..=0x69 => format!("NUM{}", vk - 0x60),
        0x70..=0x7B => format!("F{}", vk - 0x6F),
        0x90 => "NUMLOCK".to_owned(),
        0x91 => "SCROLLLOCK".to_owned(),
        0xA0 => "LSHIFT".to_owned(),
        0xA1 => "RSHIFT".to_owned(),
        0xA2 => "LCTRL".to_owned(),
        0xA3 => "RCTRL".to_owned(),
        0xA4 => "LALT".to_owned(),
        0xA5 => "RALT".to_owned(),
        _ => format!("0x{vk:02X}"),
    }
}

fn contrast_text_for(bg: Color32) -> Color32 {
    let [r, g, b, _] = bg.to_srgba_unmultiplied();
    let lum = (0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32) / 255.0;
    if lum > 0.50 {
        Color32::from_rgb(18, 20, 24)
    } else {
        Color32::from_rgb(245, 245, 248)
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

fn team_enemy_pickers(
    ui: &mut Ui,
    enabled: bool,
    team_label: &str,
    team: &mut Color,
    enemy_label: &str,
    enemy: &mut Color,
) -> bool {
    let mut changed = false;
    ui.add_enabled_ui(enabled, |ui| {
        ui.small("T");
        changed |= color_picker(ui, team_label, team);
        ui.small("E");
        changed |= color_picker(ui, enemy_label, enemy);
    });
    changed
}

fn render_player_tab(ui: &mut Ui, cfg: &mut Config) -> bool {
    let mut changed = false;

    ui.heading("Visuals");
    ui.separator();

    ui.columns(2, |cols| {
        cols[0].horizontal(|ui| {
            changed |= ui.checkbox(&mut cfg.esp.box_esp, "Box").changed();
            changed |= team_enemy_pickers(
                ui,
                cfg.esp.box_esp,
                "Team box color",
                &mut cfg.esp.colors.box_team,
                "Enemy box color",
                &mut cfg.esp.colors.box_enemy,
            );
        });

        cols[0].horizontal(|ui| {
            changed |= ui.checkbox(&mut cfg.esp.skeleton, "Skeleton").changed();
            changed |= team_enemy_pickers(
                ui,
                cfg.esp.skeleton,
                "Team skeleton color",
                &mut cfg.esp.colors.skeleton_team,
                "Enemy skeleton color",
                &mut cfg.esp.colors.skeleton_enemy,
            );
        });

        cols[0].horizontal(|ui| {
            changed |= ui
                .checkbox(&mut cfg.esp.head_tracker, "Head Tracker")
                .changed();
            changed |= team_enemy_pickers(
                ui,
                cfg.esp.head_tracker,
                "Team head tracker color",
                &mut cfg.esp.colors.tracker_team,
                "Enemy head tracker color",
                &mut cfg.esp.colors.tracker_enemy,
            );
        });

        cols[0].horizontal(|ui| {
            changed |= ui.checkbox(&mut cfg.esp.tracers, "Tracers").changed();
            changed |= team_enemy_pickers(
                ui,
                cfg.esp.tracers,
                "Team tracer color",
                &mut cfg.esp.colors.tracer_team,
                "Enemy tracer color",
                &mut cfg.esp.colors.tracer_enemy,
            );
        });

        changed |= cols[1].checkbox(&mut cfg.esp.health, "Health").changed();
        cols[1].add_enabled_ui(cfg.esp.health, |ui| {
            ui.horizontal(|ui| {
                ui.add_space(16.0);
                changed |= ui
                    .checkbox(&mut cfg.esp.health_number, "Health Number")
                    .changed();
            });
        });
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
            changed |= team_enemy_pickers(
                ui,
                cfg.esp.flags.flashed,
                "Team flashed color",
                &mut cfg.esp.colors.flags.flashed_team,
                "Enemy flashed color",
                &mut cfg.esp.colors.flags.flashed_enemy,
            );
        });

        cols[0].horizontal(|ui| {
            changed |= ui
                .checkbox(&mut cfg.esp.flags.reloading, "Reloading")
                .changed();
            changed |= team_enemy_pickers(
                ui,
                cfg.esp.flags.reloading,
                "Team reloading color",
                &mut cfg.esp.colors.flags.reloading_team,
                "Enemy reloading color",
                &mut cfg.esp.colors.flags.reloading_enemy,
            );
        });

        cols[0].horizontal(|ui| {
            changed |= ui
                .checkbox(&mut cfg.esp.flags.defusing, "Defusing")
                .changed();
            changed |= team_enemy_pickers(
                ui,
                cfg.esp.flags.defusing,
                "Team defusing color",
                &mut cfg.esp.colors.flags.defusing_team,
                "Enemy defusing color",
                &mut cfg.esp.colors.flags.defusing_enemy,
            );
        });

        cols[0].horizontal(|ui| {
            changed |= ui.checkbox(&mut cfg.esp.flags.scoped, "Scoped").changed();
            changed |= team_enemy_pickers(
                ui,
                cfg.esp.flags.scoped,
                "Team scoped color",
                &mut cfg.esp.colors.flags.scoped_team,
                "Enemy scoped color",
                &mut cfg.esp.colors.flags.scoped_enemy,
            );
        });

        cols[0].horizontal(|ui| {
            changed |= ui.checkbox(&mut cfg.esp.flags.has_c4, "Has C4").changed();
            changed |= team_enemy_pickers(
                ui,
                cfg.esp.flags.has_c4,
                "Team C4 color",
                &mut cfg.esp.colors.flags.c4_team,
                "Enemy C4 color",
                &mut cfg.esp.colors.flags.c4_enemy,
            );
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
    ui.spacing_mut().slider_width = 220.0;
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
    changed |= ui
        .add(
            egui::Slider::new(&mut cfg.esp.style.global_alpha, 0.1..=1.0)
                .text("Global ESP alpha")
                .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                .custom_parser(|s| {
                    s.trim()
                        .trim_end_matches('%')
                        .trim()
                        .parse::<f64>()
                        .ok()
                        .map(|v| v / 100.0)
                }),
        )
        .changed();

    ui.add_space(8.0);
    ui.heading("ViewModel");
    ui.separator();
    changed |= ui
        .checkbox(&mut cfg.esp.viewmodel.enabled, "Enabled")
        .changed();
    ui.add_enabled_ui(cfg.esp.viewmodel.enabled, |ui| {
        ui.spacing_mut().slider_width = 220.0;
        changed |= ui
            .add(
                egui::Slider::new(&mut cfg.esp.viewmodel.fov, 40.0..=120.0)
                    .text("FOV")
                    .suffix("°"),
            )
            .changed();
        changed |= ui
            .add(
                egui::Slider::new(&mut cfg.esp.viewmodel.offset_x, -20.0..=20.0)
                    .text("Offset X")
                    .suffix(" u"),
            )
            .changed();
        changed |= ui
            .add(
                egui::Slider::new(&mut cfg.esp.viewmodel.offset_y, -20.0..=20.0)
                    .text("Offset Y")
                    .suffix(" u"),
            )
            .changed();
        changed |= ui
            .add(
                egui::Slider::new(&mut cfg.esp.viewmodel.offset_z, -20.0..=20.0)
                    .text("Offset Z")
                    .suffix(" u"),
            )
            .changed();
        changed |= ui
            .add(
                egui::Slider::new(&mut cfg.esp.viewmodel.roll, -90.0..=90.0)
                    .text("Roll")
                    .suffix("°"),
            )
            .changed();
        changed |= ui
            .add(
                egui::Slider::new(&mut cfg.esp.viewmodel.yaw, -90.0..=90.0)
                    .text("Yaw")
                    .suffix("°"),
            )
            .changed();
        changed |= ui
            .add(
                egui::Slider::new(&mut cfg.esp.viewmodel.pitch, -90.0..=90.0)
                    .text("Pitch")
                    .suffix("°"),
            )
            .changed();
        ui.colored_label(
            NOTE_COLOR,
            "Note: viewmodel changes require writing to local player viewmodel services in memory.",
        );
    });

    changed
}

fn render_world_tab(ui: &mut Ui, cfg: &mut Config) -> bool {
    let mut changed = false;

    ui.heading("Bomb");
    ui.separator();
    ui.horizontal(|ui| {
        changed |= ui.checkbox(&mut cfg.esp.bomb, "Bomb ESP").changed();
        ui.add_enabled_ui(cfg.esp.bomb, |ui| {
            changed |= color_picker(ui, "Bomb color", &mut cfg.esp.bomb_color);
        });
    });
    changed |= ui
        .checkbox(&mut cfg.world.bomb.location, "Bomb Location")
        .changed();
    changed |= ui
        .checkbox(&mut cfg.world.bomb.timer, "Bomb Timer")
        .changed();
    ui.add_enabled_ui(cfg.world.bomb.location || cfg.world.bomb.timer, |ui| {
        changed |= ui
            .checkbox(&mut cfg.world.bomb.hud, "Bomb HUD Only")
            .changed();
    });

    ui.add_space(6.0);
    ui.heading("Spectator list");
    ui.separator();
    changed |= ui
        .checkbox(&mut cfg.world.spectators.enabled, "Enable")
        .changed();
    ui.add_enabled_ui(cfg.world.spectators.enabled, |ui| {
        ui.horizontal(|ui| {
            ui.add_space(16.0);
            changed |= ui
                .checkbox(&mut cfg.world.spectators.detailed, "Detailed")
                .changed();
            changed |= ui
                .checkbox(&mut cfg.world.spectators.self_only, "Only Self")
                .on_hover_text("Only display users spectating you")
                .changed();
        });
    });

    ui.add_space(6.0);
    ui.heading("Misc");
    ui.separator();
    changed |= ui
        .checkbox(&mut cfg.world.crosshair.enabled, "Crosshair")
        .changed();
    changed |= ui
        .checkbox(&mut cfg.world.velocity.enabled, "Velocity Graph")
        .changed();
    ui.add_enabled_ui(cfg.world.velocity.enabled, |ui| {
        ui.horizontal(|ui| {
            ui.add_space(16.0);
            ui.vertical(|ui| {
                changed |= ui
                    .add(
                        egui::Slider::new(&mut cfg.world.velocity.sample_rate, 1..=100)
                            .text("Sample rate")
                            .suffix(" Hz"),
                    )
                    .changed();
                changed |= ui
                    .add(
                        egui::Slider::new(&mut cfg.world.velocity.sample_length, 1.0..=20.0)
                            .text("Sample length")
                            .suffix(" s"),
                    )
                    .changed();
            });
        });
    });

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
        ui.horizontal(|ui| {
            changed |= ui
                .checkbox(&mut cfg.world.radar.no_rotate, "Disable Rotation")
                .changed();
            changed |= ui
                .checkbox(&mut cfg.world.radar.clamp_to_edge, "Clamp to Edge")
                .on_hover_text("Pin players beyond radar range to the outer edge")
                .changed();
        });
        ui.horizontal(|ui| {
            ui.label("Dot colors:");
            ui.small("T");
            changed |= color_picker(ui, "Radar team color", &mut cfg.world.radar.team_color);
            ui.small("E");
            changed |= color_picker(ui, "Radar enemy color", &mut cfg.world.radar.enemy_color);
        });
    });

    ui.add_space(6.0);
    ui.heading("World Darkness");
    ui.separator();
    changed |= ui
        .checkbox(&mut cfg.world.darkness.enabled, "Enabled")
        .on_hover_text("Dims the game world via overlay (external dimming).")
        .changed();
    ui.add_enabled_ui(cfg.world.darkness.enabled, |ui| {
        changed |= ui
            .add(
                egui::Slider::new(&mut cfg.world.darkness.amount, 0.0..=1.0)
                    .text("Darkness amount")
                    .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                    .custom_parser(|s| {
                        s.trim()
                            .trim_end_matches('%')
                            .trim()
                            .parse::<f64>()
                            .ok()
                            .map(|v| v / 100.0)
                    }),
            )
            .changed();
    });

    ui.add_space(6.0);
    ui.heading("Custom Fog");
    ui.separator();
    changed |= ui.checkbox(&mut cfg.world.fog.enabled, "Enabled").changed();
    ui.add_enabled_ui(cfg.world.fog.enabled, |ui| {
        ui.spacing_mut().slider_width = 220.0;
        changed |= color_picker(ui, "Fog color", &mut cfg.world.fog.color);
        changed |= ui
            .add(egui::Slider::new(&mut cfg.world.fog.density, 0.0..=1.0).text("Density"))
            .changed();
        let start_changed = ui
            .add(
                egui::Slider::new(&mut cfg.world.fog.start, 0.0..=1000.0)
                    .text("Start")
                    .suffix(" u"),
            )
            .changed();
        let end_changed = ui
            .add(
                egui::Slider::new(&mut cfg.world.fog.end, 100.0..=10000.0)
                    .text("End")
                    .suffix(" u"),
            )
            .changed();
        if start_changed && cfg.world.fog.start > cfg.world.fog.end {
            cfg.world.fog.end = cfg.world.fog.start;
        } else if end_changed && cfg.world.fog.end < cfg.world.fog.start {
            cfg.world.fog.start = cfg.world.fog.end;
        }
        changed |= start_changed || end_changed;
        ui.colored_label(
            NOTE_COLOR,
            "Note: fog changes require writing to environment lighting entities in memory.",
        );
    });

    ui.add_space(6.0);
    ui.heading("Custom Sky");
    ui.separator();
    changed |= ui.checkbox(&mut cfg.world.sky.enabled, "Enabled").changed();
    ui.add_enabled_ui(cfg.world.sky.enabled, |ui| {
        changed |= color_picker(ui, "Sky color", &mut cfg.world.sky.color);
        ui.colored_label(
            NOTE_COLOR,
            "Note: sky changes require writing to skybox/environment entities in memory.",
        );
    });

    changed
}

fn render_settings_tab(
    ctx: &egui::Context,
    ui: &mut Ui,
    cfg: &mut Config,
    theme: &mut ThemeManager,
    state: &mut MenuState,
) -> bool {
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

    if let Some((KeyBind::Panic, captured_vk)) = state.poll_captured_key(ctx) {
        cfg.settings.panic_key = captured_vk;
        changed = true;
    }

    ui.horizontal(|ui| {
        ui.label("Panic key:");
        let capturing = state.capturing_key == Some(KeyBind::Panic);
        let btn_text = if capturing {
            "Press any key (Esc cancels)...".to_owned()
        } else {
            vk_key_name(cfg.settings.panic_key)
        };
        let btn = egui::Button::new(btn_text).min_size(egui::vec2(140.0, 22.0));
        if ui
            .add(btn)
            .on_hover_text(
                "Click to bind the panic hotkey.\n\
                 Press it to instantly hide the overlay and close the menu.\n\
                 Press again to restore.",
            )
            .clicked()
        {
            if capturing {
                state.capturing_key = None;
            } else {
                state.begin_key_capture(KeyBind::Panic);
            }
        }
        if ui
            .add_enabled(cfg.settings.panic_key != 0, egui::Button::new("Clear"))
            .clicked()
        {
            cfg.settings.panic_key = 0;
            state.capturing_key = None;
            changed = true;
        }
    });

    if matches!(
        cfg.settings.panic_key,
        VK_INSERT_CODE | VK_RSHIFT_CODE | VK_END_CODE
    ) {
        ui.colored_label(
            NOTE_COLOR,
            "Warning: conflicts with Insert / Right Shift (menu toggle) or End (exit).",
        );
    }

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

fn render_profiles_tab(ui: &mut Ui, store: &ConfigStore, state: &mut MenuState) {
    ui.heading("Profiles");
    ui.separator();

    let active = store.active_profile_name();
    let names: Vec<String> = store.profile_names();

    if state
        .confirm_delete_profile
        .as_deref()
        .is_some_and(|pending| pending != active)
    {
        state.confirm_delete_profile = None;
    }

    egui::ScrollArea::vertical()
        .id_salt("profiles_list")
        .max_height(150.0)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            for name in &names {
                let is_active = name == &active;
                let label = if is_active {
                    format!("●  {name}")
                } else {
                    format!("○  {name}")
                };
                if ui.selectable_label(is_active, label).clicked() && !is_active {
                    if store.switch_profile(name) {
                        state.profile_status =
                            Some((false, format!("Switched to profile '{name}'.")));
                        state.confirm_delete_profile = None;
                    } else {
                        state.profile_status =
                            Some((true, format!("Failed to switch to profile '{name}'.")));
                    }
                }
            }
        });

    ui.add_space(6.0);

    let can_delete = names.len() > 1;
    let confirming_active = state.confirm_delete_profile.as_deref() == Some(active.as_str());
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut state.new_profile_name)
                .hint_text("New profile name...")
                .desired_width(220.0),
        );
        if ui.button("Create").clicked() {
            let name = state.new_profile_name.trim().to_string();
            if name.is_empty() {
                state.profile_status = Some((true, "Profile name cannot be empty.".to_owned()));
            } else if store.create_profile(&name) {
                state.profile_status = Some((false, format!("Created profile '{name}'.")));
                state.new_profile_name.clear();
            } else {
                state.profile_status = Some((
                    true,
                    format!("Could not create profile '{name}' (duplicate or invalid name)."),
                ));
            }
        }

        if confirming_active {
            if ui
                .button(egui::RichText::new("Confirm").color(DANGER_COLOR))
                .clicked()
            {
                if store.delete_profile(&active) {
                    state.profile_status = Some((false, format!("Deleted profile '{active}'.")));
                } else {
                    state.profile_status =
                        Some((true, format!("Failed to delete profile '{active}'.")));
                }
                state.confirm_delete_profile = None;
            }
            if ui.button("Cancel").clicked() {
                state.confirm_delete_profile = None;
            }
        } else {
            let delete_resp = ui.add_enabled(can_delete, egui::Button::new("Delete"));
            if !can_delete {
                delete_resp.on_disabled_hover_text("Cannot delete the last profile");
            } else if delete_resp.clicked() {
                state.confirm_delete_profile = Some(active.clone());
            }
        }
    });

    ui.add_space(6.0);

    egui::CollapsingHeader::new("Import / Export")
        .default_open(false)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut state.export_path)
                        .hint_text("C:\\path\\to\\profile.json")
                        .desired_width(280.0),
                );
                if ui.button("Export").clicked() {
                    let path = state.export_path.trim().to_string();
                    if path.is_empty() {
                        state.profile_status =
                            Some((true, "Export path cannot be empty.".to_owned()));
                    } else {
                        match store.export_profile(&active, &path) {
                            Ok(()) => {
                                state.profile_status =
                                    Some((false, format!("Exported '{active}' to {path}")));
                                state.export_path.clear();
                            }
                            Err(err) => {
                                state.profile_status =
                                    Some((true, format!("Export failed: {err}")));
                            }
                        }
                    }
                }
            });

            ui.add_space(4.0);

            egui::Grid::new("import_profile_grid")
                .num_columns(2)
                .spacing([8.0, 4.0])
                .show(ui, |ui| {
                    ui.label("File:");
                    ui.add(
                        egui::TextEdit::singleline(&mut state.import_path)
                            .hint_text("C:\\path\\to\\profile.json")
                            .desired_width(280.0),
                    );
                    ui.end_row();

                    ui.label("Name:");
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut state.import_profile_name)
                                .hint_text("Optional")
                                .desired_width(180.0),
                        );
                        if ui.button("Import").clicked() {
                            let path = state.import_path.trim().to_string();
                            let name = if state.import_profile_name.trim().is_empty() {
                                None
                            } else {
                                Some(state.import_profile_name.trim().to_string())
                            };
                            if path.is_empty() {
                                state.profile_status =
                                    Some((true, "Import file path cannot be empty.".to_owned()));
                            } else {
                                match store.import_profile(&path, name) {
                                    Ok(imported_name) => {
                                        state.profile_status = Some((
                                            false,
                                            format!(
                                                "Imported profile '{imported_name}' successfully."
                                            ),
                                        ));
                                        state.import_path.clear();
                                        state.import_profile_name.clear();
                                    }
                                    Err(err) => {
                                        state.profile_status =
                                            Some((true, format!("Import failed: {err}")));
                                    }
                                }
                            }
                        }
                    });
                    ui.end_row();
                });
        });

    if let Some((is_err, msg)) = &state.profile_status {
        ui.add_space(6.0);
        let color = if *is_err { DANGER_COLOR } else { SUCCESS_COLOR };
        ui.colored_label(color, msg);
    }
}

fn key_bind_control(
    ui: &mut Ui,
    value: &mut u8,
    state: &mut MenuState,
    bind: KeyBind,
    tooltip: &str,
) -> bool {
    let mut changed = false;
    let capturing = state.capturing_key == Some(bind);
    let btn_text = if capturing {
        "Press a key...".to_owned()
    } else {
        vk_key_name(*value)
    };
    let btn = egui::Button::new(btn_text).min_size(egui::vec2(110.0, 20.0));
    if ui.add(btn).on_hover_text(tooltip).clicked() {
        if capturing {
            state.capturing_key = None;
        } else {
            state.begin_key_capture(bind);
        }
    }
    if ui
        .add_enabled(*value != 0, egui::Button::new("Clear"))
        .on_hover_text("Hold no key (always active)")
        .clicked()
    {
        *value = 0;
        if capturing {
            state.capturing_key = None;
        }
        changed = true;
    }
    changed
}

fn render_combat_tab(
    ctx: &egui::Context,
    ui: &mut Ui,
    cfg: &mut Config,
    state: &mut MenuState,
) -> bool {
    let mut changed = false;

    if let Some((target, vk)) = state.poll_captured_key(ctx) {
        match target {
            KeyBind::Aim => {
                cfg.combat.aim_key = vk;
                changed = true;
            }
            KeyBind::Trigger => {
                cfg.combat.trigger_key = vk;
                changed = true;
            }
            KeyBind::Panic => {}
        }
    }

    ui.heading("Combat");
    ui.separator();
    ui.label("External mouse helpers driven by the ESP snapshot. They never modify game memory.");
    ui.colored_label(
        NOTE_COLOR,
        "Keep CS2 focused and the menu closed while a combat feature is active.",
    );
    ui.add_space(6.0);

    ui.heading("Aimbot");
    changed |= ui.checkbox(&mut cfg.combat.aimbot, "Enable aimbot").changed();

    ui.horizontal(|ui| {
        ui.label("Activation:");
        egui::ComboBox::from_id_salt("aim_mode_combo")
            .selected_text(cfg.combat.aim_mode.label())
            .show_ui(ui, |ui| {
                for mode in crate::config::ActivationMode::ALL {
                    changed |= ui
                        .selectable_value(&mut cfg.combat.aim_mode, mode, mode.label())
                        .changed();
                }
            });
    });

    if cfg.combat.aim_mode != crate::config::ActivationMode::AlwaysOn {
        ui.horizontal(|ui| {
            ui.label("Aim key:");
            changed |= key_bind_control(
                ui,
                &mut cfg.combat.aim_key,
                state,
                KeyBind::Aim,
                "Key to activate the aimbot.",
            );
        });
    }

    changed |= ui
        .add(
            egui::Slider::new(&mut cfg.combat.aim_fov, 10.0..=600.0)
                .text("FOV radius (px)")
                .fixed_decimals(0),
        )
        .changed();
    changed |= ui
        .add(
            egui::Slider::new(&mut cfg.combat.aim_smoothing, 1.0..=15.0)
                .text("Smoothing")
                .fixed_decimals(1),
        )
        .on_hover_text("1 = instant snap, higher values move slower and smoother.")
        .changed();

    ui.horizontal(|ui| {
        ui.label("Target bone:");
        egui::ComboBox::from_id_salt("aim_target_combo")
            .selected_text(cfg.combat.aim_target.label())
            .show_ui(ui, |ui| {
                for target in AimTarget::ALL {
                    changed |= ui
                        .selectable_value(&mut cfg.combat.aim_target, target, target.label())
                        .changed();
                }
            });
    });

    changed |= ui
        .add(
            egui::Slider::new(&mut cfg.combat.aim_max_distance, 0.0..=3000.0)
                .text("Max distance (0 = unlimited)")
                .fixed_decimals(0),
        )
        .changed();
    changed |= ui
        .checkbox(&mut cfg.combat.aim_team, "Target teammates")
        .changed();
    changed |= ui
        .checkbox(&mut cfg.combat.aim_visible_only, "Only spotted enemies")
        .changed();
    changed |= ui
        .checkbox(&mut cfg.combat.aim_show_fov, "Show FOV circle")
        .changed();

    ui.add_space(8.0);
    ui.heading("Triggerbot");
    changed |= ui
        .checkbox(&mut cfg.combat.triggerbot, "Enable triggerbot")
        .changed();

    ui.horizontal(|ui| {
        ui.label("Activation:");
        egui::ComboBox::from_id_salt("trigger_mode_combo")
            .selected_text(cfg.combat.trigger_mode.label())
            .show_ui(ui, |ui| {
                for mode in crate::config::TriggerActivationMode::ALL {
                    changed |= ui
                        .selectable_value(&mut cfg.combat.trigger_mode, mode, mode.label())
                        .changed();
                }
            });
    });

    if cfg.combat.trigger_mode == crate::config::TriggerActivationMode::Hold || cfg.combat.trigger_mode == crate::config::TriggerActivationMode::Toggle {
        ui.horizontal(|ui| {
            ui.label("Trigger key:");
            changed |= key_bind_control(
                ui,
                &mut cfg.combat.trigger_key,
                state,
                KeyBind::Trigger,
                "Key to activate triggerbot.",
            );
        });
    }

    changed |= ui
        .add(
            egui::Slider::new(&mut cfg.combat.trigger_fov, 1.0..=40.0)
                .text("Trigger radius (px)")
                .fixed_decimals(1),
        )
        .changed();
    changed |= ui
        .add(
            egui::Slider::new(&mut cfg.combat.trigger_delay_ms, 0..=250)
                .text("Trigger delay (ms)"),
        )
        .changed();
    changed |= ui
        .checkbox(&mut cfg.combat.trigger_team, "Trigger on teammates")
        .changed();

    ui.add_space(8.0);
    ui.heading("Recoil control");
    changed |= ui
        .checkbox(&mut cfg.combat.rcs, "Enable RCS (pull down while firing)")
        .changed();
    changed |= ui
        .add(
            egui::Slider::new(&mut cfg.combat.rcs_strength, 0.0..=3.0)
                .text("RCS strength")
                .fixed_decimals(1),
        )
        .changed();

    changed
}

fn render_skins_tab(ui: &mut Ui, cfg: &mut Config, state: &mut MenuState) -> bool {
    let mut changed = false;

    // Modern Header with Card Styling
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.heading("🎨 Skin Manager Pro");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            changed |= ui.checkbox(
                &mut cfg.esp.skins.changer_enabled,
                "Enable In-Game Skinchanger",
            ).changed();
        });
    });
    
    ui.add_space(2.0);
    ui.label(egui::RichText::new("Configure weapon paint kits, wear, seed values, custom ESP colors, and live preview.").color(egui::Color32::from_gray(170)));
    ui.colored_label(
        NOTE_COLOR,
        "⚠ Skinchanger writes directly to game memory; offsets can break after a CS2 update.",
    );
    ui.add_space(8.0);

    // Global Settings Bar (Wear, Seed) in a neat panel
    egui::Frame::group(ui.style())
        .fill(ui.style().visuals.faint_bg_color)
        .inner_margin(egui::Margin::same(10))
        .corner_radius(CornerRadius::same(6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.strong("Global Parameters");
                ui.add_space(16.0);
                ui.add_enabled_ui(cfg.esp.skins.changer_enabled, |ui| {
                    ui.label("Wear:");
                    changed |= ui.add(
                        egui::Slider::new(&mut cfg.esp.skins.changer_wear, 0.0..=1.0)
                            .show_value(true)
                    ).changed();
                    ui.add_space(12.0);
                    ui.label("Seed:");
                    changed |= ui.add(
                        egui::DragValue::new(&mut cfg.esp.skins.changer_seed).range(0..=1000)
                    ).changed();
                });
            });
        });

    ui.add_space(8.0);

    // Layout split into Two Columns or Sections: Left for Config / Weapon Selector & Preview, Right for Assigned / Table or Grid
    ui.horizontal(|ui| {
        // Search bar
        ui.label("🔍 Search:");
        changed |= ui
            .add(egui::TextEdit::singleline(&mut state.skin_search).desired_width(220.0).hint_text("Filter weapon or skin..."))
            .changed();
        if ui.button("Clear").clicked() && !state.skin_search.is_empty() {
            state.skin_search.clear();
            changed = true;
        }
    });

    ui.add_space(6.0);

    // Main Selection & Configuration Area
    egui::Grid::new("skins_main_layout_grid")
        .num_columns(2)
        .spacing([12.0, 12.0])
        .show(ui, |ui| {
            // Left Column: Weapon & Skin Picker + Custom Color + Preview
            ui.vertical(|ui| {
                ui.set_width((ui.available_width() * 0.5).max(300.0));

                // Weapon Selector
                if !skin_changer_db::is_supported(state.skin_weapon_index) {
                    state.skin_weapon_index = 7;
                }
                ui.horizontal(|ui| {
                    ui.strong("Weapon:");
                    let current_name = weapon_info(state.skin_weapon_index).0;
                    egui::ComboBox::from_id_salt("skin_weapon_combo")
                        .selected_text(format!("{current_name} ({})", state.skin_weapon_index))
                        .show_ui(ui, |ui| {
                            egui::ScrollArea::vertical()
                                .max_height(250.0)
                                .show(ui, |ui| {
                                    for &index in skin_changer_db::SUPPORTED_WEAPONS {
                                        let name = weapon_info(index).0;
                                        if ui
                                            .selectable_label(
                                                state.skin_weapon_index == index,
                                                format!("{name} ({index})"),
                                            )
                                            .clicked()
                                        {
                                            state.skin_weapon_index = index;
                                            state.skin_search.clear();
                                            state.pending_skin = None;
                                        }
                                    }
                                });
                        });
                });

                let item_index = state.skin_weapon_index;
                let search = state.skin_search.trim().to_lowercase();
                let skins = skin_changer_db::skins_for_weapon(item_index);
                let current_kit = cfg
                    .esp
                    .skins
                    .changer_paint_kits
                    .get(&item_index)
                    .copied()
                    .unwrap_or(0);
                let staged_kit = state
                    .pending_skin
                    .filter(|(idx, _)| *idx == item_index)
                    .map(|(_, kit)| kit);
                let selected_kit = staged_kit.unwrap_or(current_kit);
                let selected_skin = skin_changer_db::find_skin(item_index, selected_kit);
                let selected_skin_text = selected_skin.map(|s| s.name).unwrap_or("Custom");
                let dirty = selected_kit != current_kit;

                // Skin Selector
                ui.horizontal(|ui| {
                    ui.strong("Skin:");
                    egui::ComboBox::from_id_salt("skin_name_combo")
                        .selected_text(selected_skin_text)
                        .width(220.0)
                        .show_ui(ui, |ui| {
                            egui::ScrollArea::vertical()
                                .max_height(280.0)
                                .show(ui, |ui| {
                                    for skin in skins {
                                        if !search.is_empty()
                                            && skin.paint_kit != 0
                                            && !skin.name.to_lowercase().contains(&search)
                                        {
                                            continue;
                                        }
                                        let label = if skin.paint_kit == 0 {
                                            "Default".to_owned()
                                        } else {
                                            format!("{}  (#{})", skin.name, skin.paint_kit)
                                        };
                                        let text =
                                            egui::RichText::new(label).color(skin.rarity_color.to_color32());
                                        if ui
                                            .selectable_label(selected_kit == skin.paint_kit, text)
                                            .clicked()
                                        {
                                            state.pending_skin = if skin.paint_kit == current_kit {
                                                None
                                            } else {
                                                Some((item_index, skin.paint_kit))
                                            };
                                        }
                                    }
                                });
                        });

                    let apply = ui
                        .add_enabled(dirty, egui::Button::new("Apply"))
                        .on_hover_text("Apply selected skin in-game and in ESP");
                    if apply.clicked() {
                        if selected_kit == 0 {
                            cfg.esp.skins.remove(item_index);
                        } else {
                            cfg.esp
                                .skins
                                .changer_paint_kits
                                .insert(item_index, selected_kit);
                            if let Some(skin) = skin_changer_db::find_skin(item_index, selected_kit) {
                                cfg.esp
                                    .skins
                                    .weapon_overrides
                                    .insert(item_index, skin.name.to_string());
                            }
                            cfg.esp.flags.skin = true;
                        }
                        state.pending_skin = None;
                        changed = true;
                    }
                });
                if dirty {
                    ui.colored_label(NOTE_COLOR, "⚠ Pending selection — click Apply");
                }

                // Custom ESP Color
                let effective_color = cfg
                    .esp
                    .skins
                    .custom_color_for(item_index)
                    .unwrap_or_else(|| {
                        selected_skin
                            .map(|s| s.rarity_color)
                            .unwrap_or(Color::WHITE)
                    });
                let mut color_c32 = effective_color.to_color32();
                ui.horizontal(|ui| {
                    ui.label("ESP color override:");
                    if ui
                        .color_edit_button_srgba(&mut color_c32)
                        .on_hover_text("Custom color override for this weapon in ESP")
                        .changed()
                    {
                        cfg.esp
                            .skins
                            .set_custom_color(item_index, Color::from_color32(color_c32));
                        changed = true;
                    }
                    if cfg.esp.skins.custom_color_for(item_index).is_some()
                        && ui.button("Reset").clicked()
                    {
                        cfg.esp.skins.remove_custom_color(item_index);
                        changed = true;
                    }
                });

                ui.add_space(4.0);

                // Preview Card
                let fill = effective_color.to_color32();
                let fg = contrast_text_for(fill);
                egui::Frame::group(ui.style())
                    .fill(fill.gamma_multiply(0.20))
                    .inner_margin(egui::Margin::symmetric(10, 8))
                    .corner_radius(CornerRadius::same(6))
                    .stroke(Stroke::new(1.0_f32, fg.gamma_multiply(0.55)))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            egui::RichText::new(format!(
                                "Preview: {} — {}",
                                weapon_info(item_index).0,
                                selected_skin_text
                            ))
                            .color(fg)
                            .strong()
                            .size(14.0),
                        );
                        let image_url = selected_skin.map(|s| s.image_url).unwrap_or("");
                        if !image_url.is_empty() && !state.skin_images.is_failed(image_url) {
                            state.skin_images.request(image_url);
                        }
                        state.skin_images.poll(ui.ctx());
                        ui.add_space(4.0);
                        if image_url.is_empty() {
                            ui.centered_and_justified(|ui| {
                                ui.colored_label(fg, "Default skin image");
                            });
                        } else if let Some(texture) = state.skin_images.texture(image_url) {
                            let size = state.skin_images.size(image_url).unwrap_or([1, 1]);
                            let aspect = size[0] as f32 / size[1].max(1) as f32;
                            let max_width = (ui.available_width() - 12.0).max(80.0);
                            let height = 130.0_f32;
                            let width = (height * aspect).min(max_width);
                            let height = width / aspect.max(0.01);
                            ui.centered_and_justified(|ui| {
                                ui.add(
                                    egui::Image::new((texture.id(), egui::vec2(width, height)))
                                        .fit_to_exact_size(egui::vec2(width, height)),
                                );
                            });
                        } else if state.skin_images.is_failed(image_url) {
                            ui.centered_and_justified(|ui| {
                                ui.colored_label(fg, "Image unavailable");
                            });
                        } else {
                            ui.centered_and_justified(|ui| {
                                ui.add(egui::Spinner::new());
                            });
                        }
                    });
            });

            ui.end_row();

            // Right Column: Assigned Skins Management Table
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let overrides: Vec<(i16, String)> = cfg
                        .esp
                        .skins
                        .weapon_overrides
                        .iter()
                        .map(|(idx, skin)| (*idx, skin.clone()))
                        .collect();
                    let search = state.skin_search.trim().to_lowercase();
                    let filtered_overrides: Vec<(i16, String)> = overrides
                        .into_iter()
                        .filter(|(idx, skin)| {
                            if search.is_empty() {
                                return true;
                            }
                            weapon_info(*idx).0.to_lowercase().contains(&search)
                                || skin.to_lowercase().contains(&search)
                        })
                        .collect();

                    ui.strong(format!("Assigned Skins ({})", filtered_overrides.len()));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if !filtered_overrides.is_empty() {
                            if state.confirm_clear_skins {
                                if ui.button(egui::RichText::new("Confirm Clear").color(DANGER_COLOR)).clicked() {
                                    cfg.esp.skins.clear();
                                    cfg.esp.flags.skin = false;
                                    state.confirm_clear_skins = false;
                                    changed = true;
                                }
                                if ui.button("Cancel").clicked() {
                                    state.confirm_clear_skins = false;
                                }
                            } else if ui.button("Clear All").clicked() {
                                state.confirm_clear_skins = true;
                            }
                        }
                    });
                });

                ui.add_space(4.0);

                let overrides: Vec<(i16, String)> = cfg
                    .esp
                    .skins
                    .weapon_overrides
                    .iter()
                    .map(|(idx, skin)| (*idx, skin.clone()))
                    .collect();
                let search = state.skin_search.trim().to_lowercase();
                let filtered_overrides: Vec<(i16, String)> = overrides
                    .into_iter()
                    .filter(|(idx, skin)| {
                        if search.is_empty() {
                            return true;
                        }
                        weapon_info(*idx).0.to_lowercase().contains(&search)
                            || skin.to_lowercase().contains(&search)
                    })
                    .collect();

                if filtered_overrides.is_empty() {
                    ui.weak("No skin overrides assigned yet.");
                } else {
                    egui::ScrollArea::vertical().max_height(350.0).show(ui, |ui| {
                        egui::Grid::new("skin_overrides_grid_pro")
                            .striped(true)
                            .spacing([10.0, 6.0])
                            .show(ui, |ui| {
                                ui.strong("Weapon");
                                ui.strong("Skin");
                                ui.strong("Kit");
                                ui.strong("Color");
                                ui.label("");
                                ui.end_row();

                                let mut remove_index: Option<i16> = None;
                                for (idx, skin_name) in &filtered_overrides {
                                    let weapon_name = weapon_info(*idx).0;
                                    let custom_col = cfg.esp.skins.custom_color_for(*idx);
                                    let paint_kit = cfg
                                        .esp
                                        .skins
                                        .changer_paint_kits
                                        .get(idx)
                                        .copied()
                                        .unwrap_or(0);
                                    let db_entry = skin_changer_db::find_skin(*idx, paint_kit).or_else(|| {
                                        skin_changer_db::skins_for_weapon(*idx)
                                            .iter()
                                            .find(|s| s.name == *skin_name)
                                    });
                                    let effective_col = custom_col
                                        .or_else(|| db_entry.map(|s| s.rarity_color))
                                        .unwrap_or(Color::WHITE);
                                    let fill = effective_col.to_color32();
                                    let fg = contrast_text_for(fill);

                                    ui.label(weapon_name);
                                    ui.label(skin_name);
                                    ui.label(if paint_kit != 0 {
                                        format!("#{paint_kit}")
                                    } else {
                                        "—".to_owned()
                                    });
                                    let (swatch_rect, _) =
                                        ui.allocate_exact_size(egui::vec2(20.0, 12.0), egui::Sense::hover());
                                    ui.painter()
                                        .rect_filled(swatch_rect, CornerRadius::same(3), fill);
                                    ui.painter().rect_stroke(
                                        swatch_rect,
                                        CornerRadius::same(3),
                                        Stroke::new(1.0_f32, fg.gamma_multiply(0.55)),
                                        egui::StrokeKind::Inside,
                                    );
                                    if ui.small_button("✕").clicked() {
                                        remove_index = Some(*idx);
                                    }
                                    ui.end_row();
                                }
                                if let Some(idx) = remove_index {
                                    cfg.esp.skins.remove(idx);
                                    changed = true;
                                }
                            });
                    });
                }
            });

            ui.end_row();
        });

    ui.add_space(8.0);
    ui.weak(
        "Skins and in-game paint kits are saved automatically with profile configuration.",
    );

    changed
}
