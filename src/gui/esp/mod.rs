use std::collections::HashMap;

use egui::{
    Align2, Color32, CornerRadius, FontFamily, FontId, LayerId, Painter, Rect, Stroke, StrokeKind,
};

use crate::config::Config;
use crate::config::SkinDisplayFormat;
use crate::core::engine::bones::{BoneId, BONE_CONNECTIONS};
use crate::core::engine::cache::Snapshot;
use crate::core::engine::classes::bomb::BombState;
use crate::core::engine::classes::observer::ObserverMode;
use crate::core::engine::classes::player::Player;
use crate::core::engine::skin_changer_db;
use crate::core::engine::skins::skins_for_weapon;
use crate::core::engine::types::{Color, Vec2, Vec3, ViewMatrix};
use crate::core::engine::weapons::{ui_icons, weapon_icons};

#[derive(Default)]
pub struct EspState {
    smoothed_hp: HashMap<usize, f32>,
    smoothed_armor: HashMap<usize, f32>,
}

impl EspState {
    pub fn render(
        &mut self,
        ctx: &egui::Context,
        cfg: &Config,
        snapshot: &Snapshot,
        matrix: &ViewMatrix,
        dt: f32,
    ) {
        if !cfg.enabled {
            return;
        }

        let screen_rect = ctx.screen_rect();
        let screen = Vec2::new(screen_rect.width(), screen_rect.height());
        let painter = ctx.layer_painter(LayerId::background());
        let time_secs = ctx.input(|i| i.time) as f32;

        if cfg.combat.enabled && cfg.combat.aimbot && cfg.combat.aim_show_fov {
            painter.circle_stroke(
                screen_rect.center(),
                cfg.combat.aim_fov,
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 90)),
            );
        }

        let local = &snapshot.local;

        for player in &snapshot.players {
            if !player.alive || player.localplayer {
                continue;
            }

            let mate = player.team == local.team;
            if !cfg.esp.team && mate {
                continue;
            }
            if cfg.esp.spotted && !player.spotted {
                continue;
            }
            if local.observer_services.target == player.pawn_handle as i32
                && local.observer_services.mode == ObserverMode::First
            {
                continue;
            }

            if cfg.esp.tracers {
                render_player_tracer(&painter, cfg, matrix, screen, local, player, mate);
            }

            self.render_player(&painter, cfg, matrix, screen, player, mate, dt, time_secs);
        }

        render_crosshair(&painter, cfg, screen, local);
        render_bomb_box(&painter, cfg, matrix, screen, &snapshot.bomb);
    }

    #[allow(clippy::too_many_arguments)]
    fn render_player(
        &mut self,
        painter: &Painter,
        cfg: &Config,
        matrix: &ViewMatrix,
        screen: Vec2,
        player: &Player,
        mate: bool,
        dt: f32,
        time_secs: f32,
    ) {
        let Some((top, bottom)) = player.get_bounds(matrix, screen) else {
            return;
        };

        if cfg.esp.box_esp {
            let color = if mate {
                cfg.esp.colors.box_team
            } else {
                cfg.esp.colors.box_enemy
            };
            let draw_col = color.to_color32_with_alpha(cfg.esp.style.global_alpha);
            painter.rect_stroke(
                Rect::from_min_max(top.to_pos2(), bottom.to_pos2()),
                CornerRadius::ZERO,
                Stroke::new(cfg.esp.style.box_thickness, draw_col),
                StrokeKind::Middle,
            );
        }

        if cfg.esp.skeleton {
            let color = if mate {
                cfg.esp.colors.skeleton_team
            } else {
                cfg.esp.colors.skeleton_enemy
            }
            .to_color32();

            for (a, b) in BONE_CONNECTIONS {
                if let (Some(p1), Some(p2)) = (
                    matrix.world_to_screen(player.bones[a], screen, true),
                    matrix.world_to_screen(player.bones[b], screen, true),
                ) {
                    painter.line_segment(
                        [p1.to_pos2(), p2.to_pos2()],
                        Stroke::new(cfg.esp.style.skeleton_thickness, color),
                    );
                }
            }
        }

        if cfg.esp.head_tracker && player.has_bones {
            if let Some(head) =
                matrix.world_to_screen(player.bones[BoneId::Head as usize], screen, true)
            {
                let width = (bottom.x - top.x).abs();
                let color = if mate {
                    cfg.esp.colors.tracker_team
                } else {
                    cfg.esp.colors.tracker_enemy
                };
                let draw_col = color.to_color32_with_alpha(cfg.esp.style.global_alpha);
                painter.circle_stroke(
                    head.to_pos2(),
                    (width / 6.0).max(cfg.esp.style.head_tracker_radius),
                    Stroke::new(cfg.esp.style.box_thickness, draw_col),
                );
            }
        }

        self.render_player_bars(painter, cfg, player, top, bottom, dt);
        render_player_flags(painter, cfg, player, top, bottom, mate, time_secs);
    }

    fn render_player_bars(
        &mut self,
        painter: &Painter,
        cfg: &Config,
        player: &Player,
        top: Vec2,
        bottom: Vec2,
        dt: f32,
    ) {
        let lerp_t = (dt * 14.0).clamp(0.05, 1.0);

        if cfg.esp.health {
            let target_hp = (player.health.clamp(0, 100) as f32) / 100.0;
            let smooth_hp = self
                .smoothed_hp
                .entry(player.index)
                .and_modify(|v| *v += (target_hp - *v) * lerp_t)
                .or_insert(target_hp);

            let x_right = top.x - 4.0;
            let x_left = x_right - 2.0;
            let height = bottom.y - top.y;
            let filled_h = height * smooth_hp.clamp(0.0, 1.0);

            painter.rect_filled(
                Rect::from_min_max(
                    egui::pos2(x_left, bottom.y - filled_h),
                    egui::pos2(x_right, bottom.y),
                ),
                CornerRadius::ZERO,
                Color32::from_rgb(100, 255, 100),
            );
            let bar_outline = Stroke::new(
                cfg.esp.style.box_thickness.max(1.0),
                Color32::from_rgba_unmultiplied(0, 0, 0, 50),
            );
            painter.rect_stroke(
                Rect::from_min_max(egui::pos2(x_left, top.y), egui::pos2(x_right, bottom.y)),
                CornerRadius::ZERO,
                bar_outline,
                StrokeKind::Outside,
            );

            if cfg.esp.health_number {
                painter.text(
                    egui::pos2((x_left + x_right) * 0.5, bottom.y - filled_h),
                    Align2::CENTER_CENTER,
                    player.health.to_string(),
                    FontId::new(cfg.esp.style.flag_font_size, FontFamily::Monospace),
                    Color32::WHITE,
                );
            }
        }

        if cfg.esp.armor {
            let target_armor = (player.armor.clamp(0, 100) as f32) / 100.0;
            let smooth_armor = self
                .smoothed_armor
                .entry(player.index)
                .and_modify(|v| *v += (target_armor - *v) * lerp_t)
                .or_insert(target_armor);

            let y_top = bottom.y + 4.0;
            let y_bottom = y_top + 2.0;
            let width = bottom.x - top.x;
            let filled_w = width * smooth_armor.clamp(0.0, 1.0);

            painter.rect_filled(
                Rect::from_min_max(
                    egui::pos2(top.x, y_top),
                    egui::pos2(top.x + filled_w, y_bottom),
                ),
                CornerRadius::ZERO,
                Color32::from_rgb(150, 150, 255),
            );
            let bar_outline = Stroke::new(
                cfg.esp.style.box_thickness.max(1.0),
                Color32::from_rgba_unmultiplied(0, 0, 0, 50),
            );
            painter.rect_stroke(
                Rect::from_min_max(egui::pos2(top.x, y_top), egui::pos2(bottom.x, y_bottom)),
                CornerRadius::ZERO,
                bar_outline,
                StrokeKind::Outside,
            );
        }
    }
}

const SKIN_COLORS: [Color32; 8] = [
    Color32::from_rgb(232, 61, 61),
    Color32::from_rgb(232, 148, 61),
    Color32::from_rgb(232, 214, 61),
    Color32::from_rgb(94, 200, 99),
    Color32::from_rgb(61, 178, 232),
    Color32::from_rgb(128, 94, 232),
    Color32::from_rgb(232, 94, 190),
    Color32::from_rgb(94, 224, 214),
];

/// Derives a stable accent color for a skin label.
fn skin_color(skin: &str) -> Color32 {
    let mut hash: u32 = 2166136261;
    for byte in skin.bytes() {
        hash ^= byte as u32;
        hash = hash.wrapping_mul(16777619);
    }
    SKIN_COLORS[(hash % SKIN_COLORS.len() as u32) as usize]
}

fn render_player_flags(
    painter: &Painter,
    cfg: &Config,
    player: &Player,
    top: Vec2,
    bottom: Vec2,
    mate: bool,
    time_secs: f32,
) {
    let mono_font = FontId::new(cfg.esp.style.flag_font_size, FontFamily::Monospace);
    let ui_icon_font = FontId::new(15.0, FontFamily::Name("icons".into()));
    let weapon_icon_font = FontId::new(16.0, FontFamily::Name("weapons".into()));
    let center_x = (top.x + bottom.x) * 0.5;

    if cfg.esp.flags.name {
        let label = if player.bot {
            format!("{} (Bot)", player.name)
        } else {
            player.name.to_string()
        };
        painter.text(
            egui::pos2(center_x, top.y - 14.0),
            Align2::CENTER_CENTER,
            label,
            mono_font.clone(),
            Color32::WHITE,
        );
    }

    if cfg.esp.flags.ammo && player.weapon.ammo != -1 {
        painter.text(
            egui::pos2(center_x, bottom.y + 8.0),
            Align2::CENTER_TOP,
            player.weapon.ammo.to_string(),
            mono_font.clone(),
            Color32::WHITE,
        );
    }

    let mut y_offset = 0.0f32;
    let step = 15.0f32;
    let flag_x = bottom.x + 6.0;

    if cfg.esp.flags.money && player.money != 0 {
        painter.text(
            egui::pos2(flag_x, top.y + y_offset),
            Align2::LEFT_TOP,
            format!("{}$", player.money),
            mono_font.clone(),
            Color32::WHITE,
        );
        y_offset += step;
    }

    if cfg.esp.flags.ping && player.ping != 0 {
        painter.text(
            egui::pos2(flag_x, top.y + y_offset),
            Align2::LEFT_TOP,
            format!("{}ms", player.ping),
            mono_font.clone(),
            Color32::WHITE,
        );
        y_offset += step;
    }

    let force = cfg.dev.force_show_flags;

    if (cfg.esp.flags.flashed && player.flashed) || force {
        let col = if mate {
            cfg.esp.colors.flags.flashed_team
        } else {
            cfg.esp.colors.flags.flashed_enemy
        };
        painter.text(
            egui::pos2(flag_x, top.y + y_offset),
            Align2::LEFT_TOP,
            ui_icons::BLIND,
            ui_icon_font.clone(),
            col.to_color32(),
        );
        y_offset += step;
    }

    if (cfg.esp.flags.reloading && player.weapon.is_reloading) || force {
        let col = if mate {
            cfg.esp.colors.flags.reloading_team
        } else {
            cfg.esp.colors.flags.reloading_enemy
        };
        painter.text(
            egui::pos2(flag_x, top.y + y_offset),
            Align2::LEFT_TOP,
            ui_icons::RELOAD,
            ui_icon_font,
            col.to_color32(),
        );
        y_offset += step;
    }

    if (cfg.esp.flags.defusing && player.defusing) || force {
        let col = if mate {
            cfg.esp.colors.flags.defusing_team
        } else {
            cfg.esp.colors.flags.defusing_enemy
        };
        painter.text(
            egui::pos2(flag_x, top.y + y_offset),
            Align2::LEFT_TOP,
            weapon_icons::CUTTERS,
            weapon_icon_font.clone(),
            col.to_color32(),
        );
        y_offset += step;
    }

    if (cfg.esp.flags.scoped && player.scoped) || force {
        let col = if mate {
            cfg.esp.colors.flags.scoped_team
        } else {
            cfg.esp.colors.flags.scoped_enemy
        };
        painter.text(
            egui::pos2(flag_x, top.y + y_offset),
            Align2::LEFT_TOP,
            weapon_icons::SCOPE,
            weapon_icon_font.clone(),
            col.to_color32(),
        );
    }

    let skin = cfg.esp.skins.skin_for(player.weapon.item_index);
    let custom_color = cfg.esp.skins.custom_color_for(player.weapon.item_index);

    let show_icon = match cfg.esp.skin_display_format {
        SkinDisplayFormat::IconOnly | SkinDisplayFormat::IconAndName => cfg.esp.flags.weapon,
        SkinDisplayFormat::NameOnly => false,
    };
    let show_name = match cfg.esp.skin_display_format {
        SkinDisplayFormat::NameOnly | SkinDisplayFormat::IconAndName => {
            cfg.esp.flags.skin && skin.is_some()
        }
        SkinDisplayFormat::IconOnly => false,
    };

    if show_icon || show_name {
        let icon_y = bottom.y + 24.0;
        let name_y = icon_y + 20.0;
        let (skin_label, color) = match skin {
            Some(s) => {
                let entry_color = cfg
                    .esp
                    .skins
                    .changer_paint_kits
                    .get(&player.weapon.item_index)
                    .and_then(|&kit| skin_changer_db::find_skin(player.weapon.item_index, kit))
                    .or_else(|| {
                        skin_changer_db::skins_for_weapon(player.weapon.item_index)
                            .iter()
                            .find(|e| e.name == s)
                    })
                    .map(|e| e.rarity_color)
                    .or_else(|| {
                        skins_for_weapon(player.weapon.item_index)
                            .iter()
                            .find(|e| e.name == s)
                            .map(|e| e.rarity_color)
                    })
                    .unwrap_or_else(|| Color::from_color32(skin_color(s)));
                let effective = custom_color.unwrap_or(entry_color);
                (s, effective.to_color32())
            }
            None => ("", Color32::WHITE),
        };

        if show_icon {
            painter.text(
                egui::pos2(center_x, icon_y),
                Align2::CENTER_TOP,
                player.weapon.icon,
                weapon_icon_font.clone(),
                color,
            );
        }

        if show_name {
            // Draw with a dark outline/shadow for contrast on bright colors.
            let shadow = Color32::from_black_alpha(180);
            for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
                painter.text(
                    egui::pos2(center_x + dx, name_y + dy),
                    Align2::CENTER_TOP,
                    skin_label,
                    mono_font.clone(),
                    shadow,
                );
            }
            painter.text(
                egui::pos2(center_x, name_y),
                Align2::CENTER_TOP,
                skin_label,
                mono_font.clone(),
                color,
            );
        }
    }

    if (cfg.esp.flags.has_c4 && player.has_c4) || force {
        let base_col = if mate {
            cfg.esp.colors.flags.c4_team
        } else {
            cfg.esp.colors.flags.c4_enemy
        };
        let draw_col = if player.weapon.item_index == 49 {
            let alpha = 0.5 + 0.5 * (time_secs * 8.0).sin();
            base_col.to_color32_with_alpha(alpha)
        } else {
            base_col.to_color32()
        };

        painter.text(
            egui::pos2(center_x, top.y - 30.0),
            Align2::CENTER_CENTER,
            weapon_icons::C4,
            weapon_icon_font,
            draw_col,
        );
    }
}

fn render_bomb_box(
    painter: &Painter,
    cfg: &Config,
    matrix: &ViewMatrix,
    screen: Vec2,
    bomb: &BombState,
) {
    if !cfg.esp.bomb || !bomb.is_planted {
        return;
    }

    let half = Vec3::new(5.0, 5.0, 2.5);
    let corners = [
        Vec3::new(
            bomb.pos.x - half.x,
            bomb.pos.y - half.y,
            bomb.pos.z - half.z,
        ),
        Vec3::new(
            bomb.pos.x + half.x,
            bomb.pos.y - half.y,
            bomb.pos.z - half.z,
        ),
        Vec3::new(
            bomb.pos.x + half.x,
            bomb.pos.y - half.y,
            bomb.pos.z + half.z,
        ),
        Vec3::new(
            bomb.pos.x - half.x,
            bomb.pos.y - half.y,
            bomb.pos.z + half.z,
        ),
        Vec3::new(
            bomb.pos.x - half.x,
            bomb.pos.y + half.y,
            bomb.pos.z - half.z,
        ),
        Vec3::new(
            bomb.pos.x + half.x,
            bomb.pos.y + half.y,
            bomb.pos.z - half.z,
        ),
        Vec3::new(
            bomb.pos.x + half.x,
            bomb.pos.y + half.y,
            bomb.pos.z + half.z,
        ),
        Vec3::new(
            bomb.pos.x - half.x,
            bomb.pos.y + half.y,
            bomb.pos.z + half.z,
        ),
    ];

    let projected: [Option<Vec2>; 8] =
        std::array::from_fn(|i| matrix.world_to_screen(corners[i], screen, true));

    if projected.iter().all(Option::is_none) {
        return;
    }

    const EDGES: [(usize, usize); 12] = [
        (0, 1),
        (1, 2),
        (2, 3),
        (3, 0),
        (4, 5),
        (5, 6),
        (6, 7),
        (7, 4),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
    ];

    let color = cfg.esp.bomb_color.to_color32();
    for (i, j) in EDGES {
        if let (Some(a), Some(b)) = (projected[i], projected[j]) {
            painter.line_segment(
                [a.to_pos2(), b.to_pos2()],
                Stroke::new(cfg.esp.style.box_thickness, color),
            );
        }
    }

    if let Some(pos) = matrix.world_to_screen(bomb.pos + Vec3::new(0.0, 0.0, 8.0), screen, true) {
        painter.text(
            pos.to_pos2(),
            Align2::CENTER_CENTER,
            weapon_icons::C4,
            FontId::new(16.0, FontFamily::Name("weapons".into())),
            Color32::WHITE,
        );
    }
}

fn render_crosshair(painter: &Painter, cfg: &Config, screen: Vec2, local: &Player) {
    if !cfg.world.crosshair.enabled || local.scoped {
        return;
    }
    // SSG 08 (40), AWP (9), G3SG1 (11), SCAR-20 (38)
    if !matches!(local.weapon.item_index, 40 | 9 | 11 | 38) {
        return;
    }

    let cx = (screen.x * 0.5).floor();
    let cy = (screen.y * 0.5).floor();
    let size = 6.0;
    let stroke = Stroke::new(1.0_f32, Color32::WHITE);

    painter.line_segment(
        [egui::pos2(cx - size, cy), egui::pos2(cx + size + 1.0, cy)],
        stroke,
    );
    painter.line_segment(
        [egui::pos2(cx, cy - size), egui::pos2(cx, cy + size + 1.0)],
        stroke,
    );
}

fn render_player_tracer(
    painter: &Painter,
    cfg: &Config,
    matrix: &ViewMatrix,
    screen: Vec2,
    local: &Player,
    player: &Player,
    mate: bool,
) {
    let screen_pos = if let Some(p) = matrix.world_to_screen(player.pos, screen, false) {
        p
    } else {
        let dir = player.pos - local.pos;
        let mut vx =
            matrix.matrix[0][0] * dir.x + matrix.matrix[0][1] * dir.y + matrix.matrix[0][2] * dir.z;
        let mut vy =
            matrix.matrix[1][0] * dir.x + matrix.matrix[1][1] * dir.y + matrix.matrix[1][2] * dir.z;
        let vz =
            matrix.matrix[2][0] * dir.x + matrix.matrix[2][1] * dir.y + matrix.matrix[2][2] * dir.z;

        if vz > 0.0 {
            vx = -vx;
            vy = -vy;
        }
        let len = (vx * vx + vy * vy).sqrt();
        if len > 0.001 {
            vx /= len;
            vy /= len;
        }
        let margin = 10.0;
        let x =
            (screen.x * 0.5 + vx * screen.x * 0.5).clamp(margin, (screen.x - margin).max(margin));
        let y =
            (screen.y * 0.5 - vy * screen.y * 0.5).clamp(margin, (screen.y - margin).max(margin));
        Vec2::new(x, y)
    };

    let color = if mate {
        cfg.esp.colors.tracer_team
    } else {
        cfg.esp.colors.tracer_enemy
    };

    painter.line_segment(
        [
            egui::pos2(screen.x * 0.5, screen.y * 0.5),
            screen_pos.to_pos2(),
        ],
        Stroke::new(cfg.esp.style.box_thickness, color.to_color32()),
    );
}
