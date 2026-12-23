use egui::{
    Align2, Color32, CornerRadius, FontFamily, FontId, LayerId, Painter, Pos2, Rect, Stroke,
    StrokeKind,
};

use crate::config::{Config, ConfigStore};
use crate::core::engine::cache::Snapshot;
use crate::core::engine::classes::observer::ObserverMode;
use crate::core::engine::classes::player::Player;
use crate::core::engine::types::{Vec2, ViewMatrix};
use crate::core::engine::weapons::weapon_icons;
use crate::updater::Status;

pub struct OverlaysState {
    updater_status: Option<Status>,
    vel_buffer: Vec<i32>,
    vel_index: usize,
    vel_accumulator: f32,
    prev_sample_rate: i32,
    prev_sample_length: f32,
    fps_smoothed: f32,
}

impl OverlaysState {
    pub fn new(updater_status: Option<Status>) -> Self {
        Self {
            updater_status,
            vel_buffer: vec![0; 35 * 5],
            vel_index: 0,
            vel_accumulator: 0.0,
            prev_sample_rate: 35,
            prev_sample_length: 5.0,
            fps_smoothed: 60.0,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        ctx: &egui::Context,
        store: &ConfigStore,
        cfg: &Config,
        snapshot: &Snapshot,
        matrix: &ViewMatrix,
        is_menu_open: bool,
        menu_rect: Option<Rect>,
        dt: f32,
    ) {
        if dt > 0.0001 {
            let inst_fps = 1.0 / dt;
            self.fps_smoothed += (inst_fps - self.fps_smoothed) * (dt * 6.0).clamp(0.02, 1.0);
        }

        let painter = ctx.layer_painter(LayerId::background());
        let screen_rect = ctx.screen_rect();
        let screen = Vec2::new(screen_rect.width(), screen_rect.height());

        self.render_watermark(ctx, &painter, cfg, snapshot, screen);

        if is_menu_open {
            if let Some(mrect) = menu_rect {
                self.render_notice(&painter, mrect);
                if !cfg.enabled {
                    render_esp_status(&painter, mrect);
                }
            }
        }

        if cfg!(debug_assertions) || cfg.dev.show_debug_window {
            render_debug_window(&painter, cfg, snapshot, screen);
        }

        self.render_spectator_list(ctx, store, cfg, snapshot, is_menu_open);
        self.render_speed_chart(ctx, &painter, store, cfg, snapshot, is_menu_open, dt);
        self.render_radar(ctx, &painter, store, cfg, snapshot, matrix, is_menu_open);
        self.render_bomb(
            ctx,
            &painter,
            store,
            cfg,
            snapshot,
            matrix,
            screen,
            is_menu_open,
        );
    }

    fn render_watermark(
        &self,
        ctx: &egui::Context,
        painter: &Painter,
        cfg: &Config,
        snapshot: &Snapshot,
        screen: Vec2,
    ) {
        if !cfg.settings.watermark {
            return;
        }

        let mut text = format!("cs2-external-esp | {}fps", self.fps_smoothed.round() as i32);
        if snapshot.globals.in_match && !snapshot.globals.map_name.is_empty() {
            text.push_str(&format!(" | {}", snapshot.globals.map_name));
        }

        let font = FontId::new(12.0, FontFamily::Monospace);
        let galley = painter.layout_no_wrap(text, font, ctx.style().visuals.text_color());

        let margin = 10.0;
        let pad_x = 10.0;
        let pad_y = 6.0;
        let rect = Rect::from_min_max(
            egui::pos2(screen.x - margin - pad_x * 2.0 - galley.size().x, margin),
            egui::pos2(screen.x - margin, margin + galley.size().y + pad_y * 2.0),
        );

        let style = ctx.style();
        let visuals = &style.visuals;
        painter.rect_filled(
            rect,
            CornerRadius::same(8),
            visuals.window_fill.gamma_multiply(0.8),
        );
        painter.rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(1.0_f32, visuals.window_stroke.color.gamma_multiply(0.8)),
            StrokeKind::Inside,
        );
        painter.galley(
            egui::pos2(rect.min.x + pad_x, rect.min.y + pad_y),
            galley,
            visuals.text_color(),
        );
    }

    fn render_notice(&self, painter: &Painter, menu_rect: Rect) {
        let Some(status) = &self.updater_status else {
            return;
        };
        if status.notice.is_empty() {
            return;
        }

        let margin = 10.0;
        let padding = 10.0;
        let max_width = (menu_rect.width() - padding * 2.0).max(80.0);
        let font = FontId::new(12.0, FontFamily::Monospace);
        let galley = painter.layout(
            status.notice.clone(),
            font.clone(),
            Color32::WHITE,
            max_width,
        );

        let rect = Rect::from_min_max(
            egui::pos2(
                menu_rect.min.x,
                menu_rect.min.y - margin - padding * 2.0 - galley.size().y - 16.0,
            ),
            egui::pos2(menu_rect.max.x, menu_rect.min.y - margin),
        );

        painter.rect_filled(
            rect,
            CornerRadius::same(10),
            Color32::from_rgba_unmultiplied(0, 0, 0, 200),
        );
        painter.rect_stroke(
            rect,
            CornerRadius::same(10),
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(100, 100, 100, 200)),
            StrokeKind::Inside,
        );
        painter.text(
            egui::pos2(rect.min.x + padding, rect.min.y + padding * 0.6),
            Align2::LEFT_TOP,
            "Notice",
            font,
            Color32::from_rgb(255, 200, 0),
        );
        painter.galley(
            egui::pos2(rect.min.x + padding, rect.min.y + padding + 14.0),
            galley,
            Color32::WHITE,
        );
    }

    fn render_spectator_list(
        &self,
        ctx: &egui::Context,
        store: &ConfigStore,
        cfg: &Config,
        snapshot: &Snapshot,
        is_menu_open: bool,
    ) {
        if !cfg.world.spectators.enabled {
            return;
        }

        let detailed = cfg.world.spectators.detailed;
        let self_only = cfg.world.spectators.self_only;

        let mut spectators: Vec<(&Player, Option<&Player>)> = Vec::new();
        for p in &snapshot.players {
            if p.alive || p.observer_services.target == 0 {
                continue;
            }
            let target = find_player_by_pawn_handle(&snapshot.players, p.observer_services.target);
            if self_only && !target.is_some_and(|t| t.localplayer) {
                continue;
            }
            spectators.push((p, target));
        }

        if spectators.is_empty() && !is_menu_open {
            return;
        }

        let resp = egui::Window::new("Spectator list")
            .default_pos(cfg.world.spectators.pos.to_pos2())
            .collapsible(false)
            .resizable(false)
            .min_size(egui::vec2(150.0, 50.0))
            .show(ctx, |ui| {
                if spectators.is_empty() {
                    ui.weak("No spectators");
                    return;
                }

                if detailed {
                    egui::Grid::new("spectators_grid")
                        .striped(true)
                        .min_col_width(60.0)
                        .show(ui, |ui| {
                            ui.strong("Name");
                            ui.strong("Mode");
                            ui.strong("Target");
                            ui.end_row();

                            for (player, target) in &spectators {
                                ui.label(player.name.as_str());
                                ui.label(player.observer_services.mode.as_str());
                                let target_name = if self_only {
                                    "You"
                                } else if player.observer_services.mode == ObserverMode::Free {
                                    "No One"
                                } else {
                                    target.map_or("Invalid/bomb", |t| t.name.as_str())
                                };
                                ui.label(target_name);
                                ui.end_row();
                            }
                        });
                } else {
                    for (player, _) in &spectators {
                        ui.label(player.name.as_str());
                    }
                }
            });

        if is_menu_open {
            if let Some(inner) = resp {
                let new_pos = Vec2::from(inner.response.rect.min);
                if new_pos.distance(cfg.world.spectators.pos) > 0.5 {
                    store.update(|c| c.world.spectators.pos = new_pos);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_speed_chart(
        &mut self,
        ctx: &egui::Context,
        painter: &Painter,
        store: &ConfigStore,
        cfg: &Config,
        snapshot: &Snapshot,
        is_menu_open: bool,
        dt: f32,
    ) {
        if !cfg.world.velocity.enabled {
            return;
        }
        if !is_menu_open && !snapshot.local.alive {
            return;
        }

        let mut pos = cfg.world.velocity.pos;
        let mut size = cfg.world.velocity.size;

        if is_menu_open {
            let resp = egui::Window::new("Velocity Graph")
                .default_pos(pos.to_pos2())
                .default_size(size.to_egui_vec2())
                .collapsible(false)
                .frame(
                    egui::Frame::window(&ctx.style())
                        .fill(Color32::from_rgba_unmultiplied(15, 15, 15, 80)),
                )
                .show(ctx, |ui| {
                    ui.allocate_space(ui.available_size());
                });
            if let Some(inner) = resp {
                let rect = inner.response.rect;
                let np = Vec2::from(rect.min);
                let ns = Vec2::from(rect.size());
                if np.distance(pos) > 0.5 || ns.distance(size) > 0.5 {
                    pos = np;
                    size = ns;
                    store.update(|c| {
                        c.world.velocity.pos = np;
                        c.world.velocity.size = ns;
                    });
                }
            }
        }

        let rate = cfg.world.velocity.sample_rate.max(1);
        let length = cfg.world.velocity.sample_length.max(0.5);
        if self.prev_sample_rate != rate || (self.prev_sample_length - length).abs() > 0.01 {
            self.prev_sample_rate = rate;
            self.prev_sample_length = length;
            let new_len = ((rate as f32) * length).round().max(2.0) as usize;
            self.vel_buffer.resize(new_len, 0);
            self.vel_index = 0;
        }

        let speed = snapshot.local.vel.length_2d().floor() as i32;
        let buff_len = self.vel_buffer.len().max(2);
        let sample_interval = 1.0 / (rate as f32);
        self.vel_accumulator += dt;
        while self.vel_accumulator >= sample_interval {
            self.vel_accumulator -= sample_interval;
            let slot = self.vel_index % buff_len;
            self.vel_buffer[slot] = speed;
            self.vel_index = (self.vel_index + 1) % buff_len;
        }

        let pad = 10.0;
        let left = pos.x + pad;
        let right = (pos.x + size.x - pad).max(left + 1.0);
        let top = pos.y + pad;
        let bottom = (pos.y + size.y - pad).max(top + 1.0);
        let width = right - left;
        let height = bottom - top;

        let max_speed = self.vel_buffer.iter().copied().max().unwrap_or(1).max(1) as f32;
        let mut points: Vec<Pos2> = Vec::with_capacity(buff_len);
        for i in 0..buff_len {
            let t = i as f32 / (buff_len - 1) as f32;
            let x = left + t * width;
            let sample = self.vel_buffer[(i + self.vel_index) % buff_len] as f32;
            let y = bottom - (sample / max_speed) * height;
            points.push(egui::pos2(x, y));
        }

        painter.add(egui::Shape::line(
            points,
            Stroke::new(1.2_f32, Color32::WHITE),
        ));
        painter.text(
            egui::pos2(pos.x + size.x * 0.5, pos.y + size.y - 4.0),
            Align2::CENTER_BOTTOM,
            speed.to_string(),
            FontId::new(13.0, FontFamily::Monospace),
            Color32::WHITE,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn render_radar(
        &self,
        ctx: &egui::Context,
        painter: &Painter,
        store: &ConfigStore,
        cfg: &Config,
        snapshot: &Snapshot,
        matrix: &ViewMatrix,
        is_menu_open: bool,
    ) {
        if !cfg.world.radar.enabled {
            return;
        }
        if !is_menu_open && !snapshot.local.alive {
            return;
        }

        let mut pos = cfg.world.radar.pos;
        let mut size = cfg.world.radar.size;

        if is_menu_open {
            let resp = egui::Window::new("Radar")
                .default_pos(pos.to_pos2())
                .default_size(size.to_egui_vec2())
                .collapsible(false)
                .frame(egui::Frame::window(&ctx.style()).fill(Color32::TRANSPARENT))
                .show(ctx, |ui| {
                    ui.allocate_space(ui.available_size());
                });
            if let Some(inner) = resp {
                let rect = inner.response.rect;
                let np = Vec2::from(rect.min);
                let ns = Vec2::from(rect.size());
                if np.distance(pos) > 0.5 || ns.distance(size) > 0.5 {
                    pos = np;
                    size = ns;
                    store.update(|c| {
                        c.world.radar.pos = np;
                        c.world.radar.size = ns;
                    });
                }
            }
        }

        let rect = Rect::from_min_size(pos.to_pos2(), size.to_egui_vec2());
        let cx = pos.x + size.x * 0.5;
        let cy = pos.y + size.y * 0.5;
        let radius = (size.x * 0.5).min(size.y * 0.5);

        painter.rect_filled(
            rect,
            CornerRadius::same(6),
            Color32::from_rgba_unmultiplied(0, 0, 0, 50),
        );
        painter.rect_stroke(
            rect,
            CornerRadius::same(6),
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(80, 80, 80, 100)),
            StrokeKind::Inside,
        );

        let grid_stroke = Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(50, 50, 50, 120));
        painter.circle_stroke(egui::pos2(cx, cy), radius * 0.333, grid_stroke);
        painter.circle_stroke(egui::pos2(cx, cy), radius * 0.666, grid_stroke);
        painter.line_segment(
            [
                egui::pos2(pos.x + 4.0, cy),
                egui::pos2(pos.x + size.x - 4.0, cy),
            ],
            grid_stroke,
        );
        painter.line_segment(
            [
                egui::pos2(cx, pos.y + 4.0),
                egui::pos2(cx, pos.y + size.y - 4.0),
            ],
            grid_stroke,
        );

        let range = cfg.world.radar.range.max(100.0);
        let local = &snapshot.local;

        for player in &snapshot.players {
            if !player.alive || player.localplayer {
                continue;
            }
            let delta = player.pos - local.pos;
            if delta.length_2d() > range {
                continue;
            }

            let nx = delta.x / range;
            let ny = delta.y / range;

            let (sx, sy) = if !cfg.world.radar.no_rotate {
                let mut rx = matrix.matrix[0][0];
                let mut ry = matrix.matrix[0][1];
                let len = (rx * rx + ry * ry).sqrt();
                if len > 0.001 {
                    rx /= len;
                    ry /= len;
                }
                let fx = -ry;
                let fy = rx;
                let rad_x = nx * rx + ny * ry;
                let rad_y = nx * fx + ny * fy;
                (
                    cx + rad_x * (size.x * 0.5 - 6.0),
                    cy - rad_y * (size.y * 0.5 - 6.0),
                )
            } else {
                (
                    cx + nx * (size.x * 0.5 - 6.0),
                    cy - ny * (size.y * 0.5 - 6.0),
                )
            };

            let mate = player.team == local.team;
            let dot_col = if mate {
                Color32::from_rgb(0, 220, 80)
            } else {
                Color32::from_rgb(220, 50, 50)
            };
            painter.circle_filled(egui::pos2(sx, sy), 4.0, dot_col);
            painter.circle_stroke(
                egui::pos2(sx, sy),
                4.0,
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0, 0, 0, 180)),
            );
        }

        painter.circle_filled(egui::pos2(cx, cy), 5.0, Color32::from_rgb(100, 180, 255));
        painter.circle_stroke(
            egui::pos2(cx, cy),
            5.0,
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0, 0, 0, 180)),
        );
        painter.text(
            egui::pos2(pos.x + 6.0, pos.y + 4.0),
            Align2::LEFT_TOP,
            "Radar",
            FontId::new(12.0, FontFamily::Proportional),
            Color32::from_rgba_unmultiplied(180, 180, 180, 200),
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn render_bomb(
        &self,
        ctx: &egui::Context,
        painter: &Painter,
        store: &ConfigStore,
        cfg: &Config,
        snapshot: &Snapshot,
        matrix: &ViewMatrix,
        screen: Vec2,
        is_menu_open: bool,
    ) {
        if !cfg.world.bomb.location && !cfg.world.bomb.timer {
            return;
        }

        let bomb = &snapshot.bomb;
        let local = &snapshot.local;

        let duration_str = format!(
            "{:.1}s",
            if bomb.is_planted {
                bomb.time_left
            } else {
                40.0
            }
        );
        let site_str = if !bomb.is_planted {
            "A"
        } else {
            bomb.site.label()
        };

        let mut bomb_text = String::new();
        if cfg.world.bomb.location {
            bomb_text.push_str("SITE ");
            bomb_text.push_str(site_str);
        }
        if cfg.world.bomb.timer {
            if cfg.world.bomb.location {
                bomb_text.push_str(" | ");
            }
            bomb_text.push_str(&duration_str);
        }

        let text_font = FontId::new(14.0, FontFamily::Proportional);
        let icon_font = FontId::new(16.0, FontFamily::Name("weapons".into()));
        let text_galley =
            painter.layout_no_wrap(bomb_text, text_font, ctx.style().visuals.text_color());
        let icon_galley = painter.layout_no_wrap(
            weapon_icons::C4.to_owned(),
            icon_font,
            ctx.style().visuals.selection.bg_fill,
        );

        let padding = 6.0;
        let bar_height = 3.0;
        let gap = 6.0;
        let content_w = icon_galley.size().x + gap + text_galley.size().x;
        let content_h = icon_galley.size().y.max(text_galley.size().y);
        let width = content_w + padding * 2.0;
        let height = content_h
            + padding * 2.0
            + if cfg.world.bomb.timer {
                bar_height + 2.0
            } else {
                0.0
            };

        let mut hud_pos = cfg.world.bomb.pos;
        if is_menu_open {
            let resp = egui::Window::new("Bomb Window")
                .default_pos(hud_pos.to_pos2())
                .fixed_size(egui::vec2(width, height + 24.0))
                .collapsible(false)
                .resizable(false)
                .frame(egui::Frame::window(&ctx.style()).fill(Color32::TRANSPARENT))
                .show(ctx, |ui| {
                    ui.allocate_space(egui::vec2(width, height));
                });
            if let Some(inner) = resp {
                let np = Vec2::from(inner.response.rect.min);
                if np.distance(hud_pos) > 0.5 {
                    hud_pos = np;
                    store.update(|c| c.world.bomb.pos = np);
                }
            }
        }

        if !bomb.is_planted && !is_menu_open {
            return;
        }
        if bomb.is_planted && bomb.pos.is_zero() && !is_menu_open {
            return;
        }
        if !local.alive && !is_menu_open {
            return;
        }

        let world_screen = if bomb.is_planted && !is_menu_open && !cfg.world.bomb.hud {
            let dist = local.pos.distance_2d(bomb.pos);
            if dist <= 1500.0 {
                matrix.world_to_screen(bomb.pos, screen, true)
            } else {
                None
            }
        } else {
            None
        };

        let (rx, ry) = if let Some(sp) = world_screen {
            (sp.x - width * 0.5, sp.y + 4.0)
        } else {
            (hud_pos.x, hud_pos.y + 24.0)
        };

        let rect = Rect::from_min_size(egui::pos2(rx, ry), egui::vec2(width, height));
        let style = ctx.style();
        let visuals = &style.visuals;

        painter.rect_filled(
            rect,
            CornerRadius::same(4),
            visuals.window_fill.gamma_multiply(0.86),
        );
        painter.rect_stroke(
            rect,
            CornerRadius::same(4),
            Stroke::new(1.0_f32, visuals.window_stroke.color),
            StrokeKind::Inside,
        );

        let icon_pos = egui::pos2(
            rx + padding,
            ry + padding + (content_h - icon_galley.size().y) * 0.5,
        );
        let text_pos = egui::pos2(
            rx + padding + icon_galley.size().x + gap,
            ry + padding + (content_h - text_galley.size().y) * 0.5,
        );

        painter.galley(icon_pos, icon_galley, visuals.selection.bg_fill);
        painter.galley(text_pos, text_galley, visuals.text_color());

        if cfg.world.bomb.timer {
            let time_left = if bomb.is_planted {
                bomb.time_left
            } else {
                40.0
            };
            let progress = (time_left / 40.0).clamp(0.0, 1.0);
            let urgent = Color32::from_rgb(255, 70, 50);
            let safe = Color32::from_rgb(230, 180, 0);
            let bar_col = lerp_color32(urgent, safe, progress);

            let bar_y = ry + height - bar_height - 4.0;
            let bar_start = egui::pos2(rx + 4.0, bar_y);
            let bar_end = egui::pos2(rx + width - 4.0, bar_y);
            painter.line_segment(
                [bar_start, bar_end],
                Stroke::new(bar_height, visuals.widgets.inactive.bg_fill),
            );
            if progress > 0.0 {
                let filled_x = bar_start.x + (bar_end.x - bar_start.x) * progress;
                painter.line_segment(
                    [bar_start, egui::pos2(filled_x, bar_y)],
                    Stroke::new(bar_height, bar_col),
                );
            }
        }
    }
}

fn find_player_by_pawn_handle(players: &[Player], target_handle: i32) -> Option<&Player> {
    if target_handle <= 0 {
        return None;
    }
    players
        .iter()
        .find(|p| p.pawn_handle == target_handle as u32)
}

fn render_esp_status(painter: &Painter, menu_rect: Rect) {
    let margin = 10.0;
    let padding = 10.0;
    let message = "Settings can be changed now and will take effect when ESP is enabled.";
    let max_width = (menu_rect.width() - padding * 2.0).max(80.0);
    let font = FontId::new(12.0, FontFamily::Monospace);
    let galley = painter.layout(message.to_owned(), font, Color32::WHITE, max_width);

    let rect = Rect::from_min_max(
        egui::pos2(menu_rect.min.x, menu_rect.max.y + margin),
        egui::pos2(
            menu_rect.max.x,
            menu_rect.max.y + margin + padding * 2.0 + galley.size().y,
        ),
    );

    painter.rect_filled(
        rect,
        CornerRadius::same(10),
        Color32::from_rgba_unmultiplied(0, 0, 0, 200),
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(10),
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(100, 100, 100, 200)),
        StrokeKind::Inside,
    );
    painter.galley(
        egui::pos2(rect.min.x + padding, rect.min.y + padding),
        galley,
        Color32::WHITE,
    );
}

fn render_debug_window(painter: &Painter, cfg: &Config, snapshot: &Snapshot, screen: Vec2) {
    let mut text = format!(
        "> Game Debug Window\nMap: {}\nMax Clients: {}\nCache Refresh: {}ms (actual {:.2}ms)\n",
        snapshot.globals.map_name,
        snapshot.globals.max_clients,
        cfg.dev.cache_refresh_rate_ms,
        snapshot.refresh_duration_ms
    );

    if snapshot.bomb.is_planted {
        text.push_str(&format!(
            "Bomb:\n- Planted Site: {} ({:.1}s)\n",
            snapshot.bomb.site.label(),
            snapshot.bomb.time_left
        ));
    }

    if !snapshot.players.is_empty() {
        text.push_str(&format!("Players ({}):\n", snapshot.players.len()));
        for p in &snapshot.players {
            text.push_str(&format!(
                "- [{}] {} {}hp {}\n",
                p.index, p.name, p.health, p.weapon.name
            ));
        }
    }

    let font = FontId::new(12.0, FontFamily::Monospace);
    let galley = painter.layout_no_wrap(text, font, Color32::WHITE);
    let margin = 10.0;
    let pad = 10.0;

    let rect = Rect::from_min_max(
        egui::pos2(
            margin,
            screen.y - galley.size().y - 20.0 - margin - pad * 2.0,
        ),
        egui::pos2(
            margin + galley.size().x + pad * 2.0,
            screen.y - 20.0 - margin,
        ),
    );
    painter.rect_filled(
        rect,
        CornerRadius::same(10),
        Color32::from_rgba_unmultiplied(0, 0, 0, 200),
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(10),
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(100, 100, 100, 200)),
        StrokeKind::Inside,
    );
    painter.galley(
        egui::pos2(rect.min.x + pad, rect.min.y + pad),
        galley,
        Color32::WHITE,
    );
}

fn lerp_color32(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let [ar, ag, ab, aa] = a.to_srgba_unmultiplied();
    let [br, bg, bb, ba] = b.to_srgba_unmultiplied();
    Color32::from_rgba_unmultiplied(
        (ar as f32 + (br as f32 - ar as f32) * t).round() as u8,
        (ag as f32 + (bg as f32 - ag as f32) * t).round() as u8,
        (ab as f32 + (bb as f32 - ab as f32) * t).round() as u8,
        (aa as f32 + (ba as f32 - aa as f32) * t).round() as u8,
    )
}
