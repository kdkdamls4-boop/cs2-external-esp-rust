use std::sync::mpsc::{Receiver, TryRecvError};

use egui::{
    Align2, Color32, CornerRadius, FontFamily, FontId, Id, LayerId, Order, Painter, Pos2, Rect,
    Stroke, StrokeKind,
};

use crate::config::{Config, ConfigStore};
use crate::core::engine::cache::Snapshot;
use crate::core::engine::classes::observer::ObserverMode;
use crate::core::engine::classes::player::Player;
use crate::core::engine::types::{Vec2, ViewMatrix};
use crate::core::engine::weapons::weapon_icons;
use crate::updater::Status;

const MIN_SPEED_SCALE: f32 = 250.0;
const SAVE_DEBOUNCE_SECS: f64 = 0.25;

#[derive(Default)]
struct PendingSave {
    pos: Vec2,
    size: Option<Vec2>,
    dirty_since: f64,
}

pub struct OverlaysState {
    updater_rx: Option<Receiver<anyhow::Result<Status>>>,
    updater_status: Option<Status>,
    notice_dismissed: bool,
    vel_buffer: Vec<i32>,
    vel_index: usize,
    vel_accumulator: f32,
    prev_sample_rate: i32,
    prev_sample_length: f32,
    fps_smoothed: f32,
    last_profile_revision: u64,
    sync_positions_frames: u8,
    spectators_pending: Option<PendingSave>,
    velocity_pending: Option<PendingSave>,
    radar_pending: Option<PendingSave>,
    bomb_pending: Option<PendingSave>,
}

impl OverlaysState {
    pub fn new(updater_rx: Receiver<anyhow::Result<Status>>) -> Self {
        Self {
            updater_rx: Some(updater_rx),
            updater_status: None,
            notice_dismissed: false,
            vel_buffer: vec![0; 35 * 5],
            vel_index: 0,
            vel_accumulator: 0.0,
            prev_sample_rate: 35,
            prev_sample_length: 5.0,
            fps_smoothed: 60.0,
            last_profile_revision: u64::MAX,
            sync_positions_frames: 1,
            spectators_pending: None,
            velocity_pending: None,
            radar_pending: None,
            bomb_pending: None,
        }
    }

    fn poll_updater(&mut self) {
        let Some(rx) = &self.updater_rx else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(status)) => {
                self.updater_status = Some(status);
                self.updater_rx = None;
            }
            Ok(Err(_)) | Err(TryRecvError::Disconnected) => {
                self.updater_rx = None;
            }
            Err(TryRecvError::Empty) => {}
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
        self.poll_updater();

        let rev = store.profile_revision();
        if rev != self.last_profile_revision {
            self.last_profile_revision = rev;
            self.sync_positions_frames = 2;
            self.spectators_pending = None;
            self.velocity_pending = None;
            self.radar_pending = None;
            self.bomb_pending = None;
        }
        let sync_now = self.sync_positions_frames > 0;
        if sync_now {
            self.sync_positions_frames -= 1;
        }

        if dt > 0.0001 {
            let inst_fps = 1.0 / dt;
            self.fps_smoothed += (inst_fps - self.fps_smoothed) * (dt * 6.0).clamp(0.02, 1.0);
        }

        let painter = ctx.layer_painter(LayerId::background());
        let screen_rect = ctx.screen_rect();
        let screen = Vec2::new(screen_rect.width(), screen_rect.height());
        let now = ctx.input(|i| i.time);
        let pointer_down = ctx.input(|i| i.pointer.any_down());

        self.render_watermark(ctx, &painter, cfg, snapshot, screen);

        if is_menu_open {
            if let Some(mrect) = menu_rect {
                let notice_rect = self.render_notice(ctx, screen_rect, mrect);
                if !cfg.enabled {
                    render_esp_status(&painter, screen_rect, mrect, notice_rect);
                }
            }
        }

        if cfg.dev.show_debug_window {
            render_debug_window(ctx, cfg, snapshot, screen_rect, is_menu_open);
        }

        self.render_spectator_list(
            ctx,
            store,
            cfg,
            snapshot,
            screen_rect,
            is_menu_open,
            sync_now,
            now,
            pointer_down,
        );
        self.render_speed_chart(
            ctx,
            store,
            cfg,
            snapshot,
            screen_rect,
            is_menu_open,
            sync_now,
            dt,
            now,
            pointer_down,
        );
        self.render_radar(
            ctx,
            store,
            cfg,
            snapshot,
            matrix,
            screen_rect,
            is_menu_open,
            sync_now,
            now,
            pointer_down,
        );
        self.render_bomb(
            ctx,
            &painter,
            store,
            cfg,
            snapshot,
            matrix,
            screen_rect,
            screen,
            is_menu_open,
            sync_now,
            now,
            pointer_down,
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

    fn render_notice(
        &mut self,
        ctx: &egui::Context,
        screen_rect: Rect,
        menu_rect: Rect,
    ) -> Option<Rect> {
        let (is_unsafe, notice_text) = {
            let status = self.updater_status.as_ref()?;
            let show_notice = !status.notice.is_empty() && !self.notice_dismissed;
            if !status.is_unsafe && !show_notice {
                return None;
            }
            (status.is_unsafe, status.notice.clone())
        };

        let margin = 10.0;
        let est_height = if is_unsafe && !notice_text.is_empty() {
            84.0
        } else {
            58.0
        };
        let place_above = menu_rect.min.y - margin - est_height >= screen_rect.min.y;
        let (pivot, anchor_y) = if place_above {
            (Align2::LEFT_BOTTOM, menu_rect.min.y - margin)
        } else {
            (
                Align2::LEFT_TOP,
                (menu_rect.max.y + margin)
                    .min((screen_rect.max.y - est_height).max(screen_rect.min.y)),
            )
        };

        let bg = if is_unsafe {
            Color32::from_rgba_unmultiplied(65, 16, 16, 230)
        } else {
            Color32::from_rgba_unmultiplied(0, 0, 0, 210)
        };
        let border = if is_unsafe {
            Color32::from_rgb(235, 85, 75)
        } else {
            Color32::from_rgba_unmultiplied(110, 110, 115, 210)
        };
        let header_text = if is_unsafe {
            "WARNING: Version marked UNSAFE"
        } else {
            "Notice"
        };
        let header_color = if is_unsafe {
            Color32::from_rgb(255, 120, 100)
        } else {
            Color32::from_rgb(255, 200, 0)
        };

        let width = menu_rect.width().max(220.0);
        let resp = egui::Area::new(Id::new("updater_notice_area"))
            .order(Order::Foreground)
            .pivot(pivot)
            .fixed_pos(egui::pos2(menu_rect.min.x, anchor_y))
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(bg)
                    .stroke(Stroke::new(1.0_f32, border))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_width((width - 20.0).max(160.0));
                        ui.horizontal(|ui| {
                            ui.colored_label(header_color, header_text);
                            if !is_unsafe {
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.small_button("×").on_hover_text("Dismiss").clicked()
                                        {
                                            self.notice_dismissed = true;
                                        }
                                    },
                                );
                            }
                        });
                        if !notice_text.is_empty() {
                            ui.colored_label(Color32::WHITE, &notice_text);
                        } else if is_unsafe {
                            ui.colored_label(
                                Color32::WHITE,
                                "Check the repository for updates before continuing.",
                            );
                        }
                    });
            });

        Some(resp.response.rect)
    }

    #[allow(clippy::too_many_arguments)]
    fn render_spectator_list(
        &mut self,
        ctx: &egui::Context,
        store: &ConfigStore,
        cfg: &Config,
        snapshot: &Snapshot,
        screen_rect: Rect,
        is_menu_open: bool,
        sync_now: bool,
        now: f64,
        pointer_down: bool,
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

        let min_size = egui::vec2(150.0, 50.0);
        let (clamped_pos, _) =
            clamp_pos_size(cfg.world.spectators.pos, Vec2::from(min_size), screen_rect);

        let mut win = egui::Window::new("Spectator list")
            .id(Id::new("spectator_list_window"))
            .default_pos(clamped_pos.to_pos2())
            .collapsible(false)
            .resizable(false)
            .interactable(is_menu_open)
            .min_size(min_size);
        if sync_now {
            win = win.current_pos(clamped_pos.to_pos2());
        }

        let resp = win.show(ctx, |ui| {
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
                                target.map_or("Unknown", |t| t.name.as_str())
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

        if is_menu_open && !sync_now {
            if let Some(inner) = resp {
                let np = Vec2::from(inner.response.rect.min);
                update_pending_save(
                    &mut self.spectators_pending,
                    np,
                    None,
                    cfg.world.spectators.pos,
                    None,
                    now,
                    pointer_down,
                    |pos, _| {
                        store.update(|c| c.world.spectators.pos = pos);
                        store.save_in_background();
                    },
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_speed_chart(
        &mut self,
        ctx: &egui::Context,
        store: &ConfigStore,
        cfg: &Config,
        snapshot: &Snapshot,
        screen_rect: Rect,
        is_menu_open: bool,
        sync_now: bool,
        dt: f32,
        now: f64,
        pointer_down: bool,
    ) {
        if !cfg.world.velocity.enabled {
            return;
        }
        if !is_menu_open && !snapshot.local.alive {
            return;
        }

        let rate = cfg.world.velocity.sample_rate.max(1);
        let length = cfg.world.velocity.sample_length.max(0.5);
        if self.prev_sample_rate != rate || (self.prev_sample_length - length).abs() > 0.01 {
            self.prev_sample_rate = rate;
            self.prev_sample_length = length;
            self.resize_vel_buffer(((rate as f32) * length).round().max(2.0) as usize);
        }

        let speed = snapshot.local.vel.length_2d().floor() as i32;
        let buff_len = self.vel_buffer.len().max(2);
        let sample_interval = 1.0 / (rate as f32);
        self.vel_accumulator = (self.vel_accumulator + dt).min(sample_interval * 4.0);
        while self.vel_accumulator >= sample_interval {
            self.vel_accumulator -= sample_interval;
            let slot = self.vel_index % buff_len;
            self.vel_buffer[slot] = speed;
            self.vel_index = (self.vel_index + 1) % buff_len;
        }

        let min_size = egui::vec2(120.0, 60.0);
        let raw_size = Vec2::new(
            cfg.world.velocity.size.x.max(min_size.x),
            cfg.world.velocity.size.y.max(min_size.y),
        );
        let (clamped_pos, clamped_size) =
            clamp_pos_size(cfg.world.velocity.pos, raw_size, screen_rect);

        let (window_fill, text_color) = {
            let style = ctx.style();
            (style.visuals.window_fill, style.visuals.text_color())
        };
        let frame = if is_menu_open {
            egui::Frame::window(&ctx.style())
                .fill(window_fill.gamma_multiply(0.80))
                .inner_margin(egui::Margin::same(6))
        } else {
            egui::Frame::NONE
                .fill(window_fill.gamma_multiply(0.45))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(egui::Margin::same(6))
        };

        let mut win = egui::Window::new("Velocity Graph")
            .id(Id::new("velocity_graph_window"))
            .title_bar(is_menu_open)
            .collapsible(false)
            .resizable(is_menu_open)
            .interactable(is_menu_open)
            .min_size(min_size)
            .default_pos(clamped_pos.to_pos2())
            .default_size(clamped_size.to_egui_vec2())
            .frame(frame);
        if sync_now {
            win = win
                .current_pos(clamped_pos.to_pos2())
                .fixed_size(clamped_size.to_egui_vec2());
        }

        let resp = win.show(ctx, |ui| {
            let rect = ui.available_rect_before_wrap();
            let (_resp, painter) = ui.allocate_painter(rect.size(), egui::Sense::hover());

            let pad = 6.0;
            let left = rect.min.x + pad;
            let right = (rect.max.x - pad).max(left + 1.0);
            let top = rect.min.y + pad;
            let bottom = (rect.max.y - 18.0).max(top + 1.0);
            let width = right - left;
            let height = bottom - top;

            let max_speed =
                (self.vel_buffer.iter().copied().max().unwrap_or(0) as f32).max(MIN_SPEED_SCALE);
            let mut points: Vec<Pos2> = Vec::with_capacity(buff_len);
            for i in 0..buff_len {
                let t = i as f32 / (buff_len - 1) as f32;
                let x = left + t * width;
                let sample = self.vel_buffer[(i + self.vel_index) % buff_len] as f32;
                let y = bottom - (sample / max_speed).clamp(0.0, 1.0) * height;
                points.push(egui::pos2(x, y));
            }

            painter.add(egui::Shape::line(points, Stroke::new(1.2_f32, text_color)));
            painter.text(
                egui::pos2(rect.center().x, rect.max.y - 2.0),
                Align2::CENTER_BOTTOM,
                speed.to_string(),
                FontId::new(13.0, FontFamily::Monospace),
                text_color,
            );

            rect.size()
        });

        if is_menu_open && !sync_now {
            if let Some(inner) = resp {
                if let Some(content_size) = inner.inner {
                    update_pending_save(
                        &mut self.velocity_pending,
                        Vec2::from(inner.response.rect.min),
                        Some(Vec2::from(content_size)),
                        cfg.world.velocity.pos,
                        Some(cfg.world.velocity.size),
                        now,
                        pointer_down,
                        |pos, size| {
                            store.update(|c| {
                                c.world.velocity.pos = pos;
                                if let Some(s) = size {
                                    c.world.velocity.size = s;
                                }
                            });
                            store.save_in_background();
                        },
                    );
                }
            }
        }
    }

    fn resize_vel_buffer(&mut self, new_len: usize) {
        let old_len = self.vel_buffer.len();
        let mut ordered = Vec::with_capacity(old_len);
        for i in 0..old_len {
            ordered.push(self.vel_buffer[(self.vel_index + i) % old_len]);
        }

        let mut new_buf = vec![0; new_len];
        if new_len >= ordered.len() {
            let offset = new_len - ordered.len();
            new_buf[offset..].copy_from_slice(&ordered);
        } else {
            let start = ordered.len() - new_len;
            new_buf.copy_from_slice(&ordered[start..]);
        }
        self.vel_buffer = new_buf;
        self.vel_index = 0;
    }

    #[allow(clippy::too_many_arguments)]
    fn render_radar(
        &mut self,
        ctx: &egui::Context,
        store: &ConfigStore,
        cfg: &Config,
        snapshot: &Snapshot,
        matrix: &ViewMatrix,
        screen_rect: Rect,
        is_menu_open: bool,
        sync_now: bool,
        now: f64,
        pointer_down: bool,
    ) {
        if !cfg.world.radar.enabled {
            return;
        }
        if !is_menu_open && !snapshot.local.alive {
            return;
        }

        let min_size = egui::vec2(100.0, 100.0);
        let raw_size = Vec2::new(
            cfg.world.radar.size.x.max(min_size.x),
            cfg.world.radar.size.y.max(min_size.y),
        );
        let (clamped_pos, clamped_size) =
            clamp_pos_size(cfg.world.radar.pos, raw_size, screen_rect);

        let (window_fill, window_stroke_col, text_color) = {
            let style = ctx.style();
            (
                style.visuals.window_fill,
                style.visuals.window_stroke.color,
                style.visuals.text_color(),
            )
        };
        let frame = if is_menu_open {
            egui::Frame::window(&ctx.style())
                .fill(window_fill.gamma_multiply(0.70))
                .inner_margin(egui::Margin::same(4))
        } else {
            egui::Frame::NONE
                .fill(window_fill.gamma_multiply(0.45))
                .stroke(Stroke::new(1.0_f32, window_stroke_col.gamma_multiply(0.8)))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(egui::Margin::same(4))
        };

        let mut win = egui::Window::new("Radar")
            .id(Id::new("radar_window"))
            .title_bar(is_menu_open)
            .collapsible(false)
            .resizable(is_menu_open)
            .interactable(is_menu_open)
            .min_size(min_size)
            .default_pos(clamped_pos.to_pos2())
            .default_size(clamped_size.to_egui_vec2())
            .frame(frame);
        if sync_now {
            win = win
                .current_pos(clamped_pos.to_pos2())
                .fixed_size(clamped_size.to_egui_vec2());
        }

        let resp = win.show(ctx, |ui| {
            let rect = ui.available_rect_before_wrap();
            let (_resp, painter) = ui.allocate_painter(rect.size(), egui::Sense::hover());

            let cx = rect.center().x;
            let cy = rect.center().y;
            let radius = (rect.width() * 0.5).min(rect.height() * 0.5);
            let scale = (radius - 6.0).max(1.0);

            let grid_stroke = Stroke::new(1.0_f32, text_color.gamma_multiply(0.35));
            painter.circle_stroke(egui::pos2(cx, cy), radius * 0.333, grid_stroke);
            painter.circle_stroke(egui::pos2(cx, cy), radius * 0.666, grid_stroke);
            painter.circle_stroke(egui::pos2(cx, cy), scale, grid_stroke);
            painter.line_segment(
                [
                    egui::pos2(rect.min.x + 2.0, cy),
                    egui::pos2(rect.max.x - 2.0, cy),
                ],
                grid_stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(cx, rect.min.y + 2.0),
                    egui::pos2(cx, rect.max.y - 2.0),
                ],
                grid_stroke,
            );

            let range = cfg.world.radar.range.max(100.0);
            let local = &snapshot.local;
            let team_col = cfg.world.radar.team_color.to_color32();
            let enemy_col = cfg.world.radar.enemy_color.to_color32();

            for player in &snapshot.players {
                if !player.alive || player.localplayer {
                    continue;
                }
                let delta = player.pos - local.pos;
                let dist = delta.length_2d();
                if dist > range && !cfg.world.radar.clamp_to_edge {
                    continue;
                }

                let (mut nx, mut ny) = (delta.x / range, delta.y / range);
                if dist > range && dist > 0.001 {
                    let norm = dist / range;
                    nx /= norm;
                    ny /= norm;
                }

                let (rad_x, rad_y) = if !cfg.world.radar.no_rotate {
                    let mut rx = matrix.matrix[0][0];
                    let mut ry = matrix.matrix[0][1];
                    let len = (rx * rx + ry * ry).sqrt();
                    if len > 0.001 {
                        rx /= len;
                        ry /= len;
                        let fx = -ry;
                        let fy = rx;
                        (nx * rx + ny * ry, nx * fx + ny * fy)
                    } else {
                        (nx, ny)
                    }
                } else {
                    (nx, ny)
                };

                let sx = cx + rad_x * scale;
                let sy = cy - rad_y * scale;
                let dot_col = if player.team == local.team {
                    team_col
                } else {
                    enemy_col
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
            if !is_menu_open {
                painter.text(
                    egui::pos2(rect.min.x + 2.0, rect.min.y),
                    Align2::LEFT_TOP,
                    "Radar",
                    FontId::new(12.0, FontFamily::Proportional),
                    text_color.gamma_multiply(0.80),
                );
            }

            rect.size()
        });

        if is_menu_open && !sync_now {
            if let Some(inner) = resp {
                if let Some(content_size) = inner.inner {
                    update_pending_save(
                        &mut self.radar_pending,
                        Vec2::from(inner.response.rect.min),
                        Some(Vec2::from(content_size)),
                        cfg.world.radar.pos,
                        Some(cfg.world.radar.size),
                        now,
                        pointer_down,
                        |pos, size| {
                            store.update(|c| {
                                c.world.radar.pos = pos;
                                if let Some(s) = size {
                                    c.world.radar.size = s;
                                }
                            });
                            store.save_in_background();
                        },
                    );
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_bomb(
        &mut self,
        ctx: &egui::Context,
        painter: &Painter,
        store: &ConfigStore,
        cfg: &Config,
        snapshot: &Snapshot,
        matrix: &ViewMatrix,
        screen_rect: Rect,
        screen: Vec2,
        is_menu_open: bool,
        sync_now: bool,
        now: f64,
        pointer_down: bool,
    ) {
        if !cfg.world.bomb.location && !cfg.world.bomb.timer {
            return;
        }

        let bomb = &snapshot.bomb;
        let local = &snapshot.local;

        let time_left = if bomb.is_planted {
            bomb.time_left
        } else {
            40.0
        };
        let duration_str = format!("{time_left:.1}s");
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

        let style = ctx.style();
        let visuals = &style.visuals;
        let text_font = FontId::new(14.0, FontFamily::Proportional);
        let icon_font = FontId::new(16.0, FontFamily::Name("weapons".into()));
        let text_galley = painter.layout_no_wrap(bomb_text, text_font, visuals.text_color());
        let icon_galley = painter.layout_no_wrap(
            weapon_icons::C4.to_owned(),
            icon_font,
            visuals.selection.bg_fill,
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

        if is_menu_open {
            let (clamped_pos, _) = clamp_pos_size(
                cfg.world.bomb.pos,
                Vec2::new(width, height + 24.0),
                screen_rect,
            );
            let mut win = egui::Window::new("Bomb")
                .id(Id::new("bomb_hud_window"))
                .title_bar(true)
                .collapsible(false)
                .resizable(false)
                .interactable(true)
                .default_pos(clamped_pos.to_pos2())
                .frame(egui::Frame::window(&style).inner_margin(egui::Margin::same(0)));
            if sync_now {
                win = win.current_pos(clamped_pos.to_pos2());
            }

            let resp = win.show(ctx, |ui| {
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
                draw_bomb_card(
                    ui.painter(),
                    rect,
                    icon_galley,
                    text_galley,
                    content_h,
                    padding,
                    gap,
                    bar_height,
                    cfg.world.bomb.timer,
                    time_left,
                    visuals,
                );
            });

            if !sync_now {
                if let Some(inner) = resp {
                    let np = Vec2::from(inner.response.rect.min);
                    update_pending_save(
                        &mut self.bomb_pending,
                        np,
                        None,
                        cfg.world.bomb.pos,
                        None,
                        now,
                        pointer_down,
                        |pos, _| {
                            store.update(|c| c.world.bomb.pos = pos);
                            store.save_in_background();
                        },
                    );
                }
            }
            return;
        }

        if !bomb.is_planted {
            return;
        }

        let world_screen = if !cfg.world.bomb.hud
            && local.alive
            && !bomb.pos.is_zero()
            && local.pos.distance_2d(bomb.pos) <= 1500.0
        {
            matrix.world_to_screen(bomb.pos, screen, true)
        } else {
            None
        };

        let rect = if let Some(sp) = world_screen {
            Rect::from_min_size(
                egui::pos2(sp.x - width * 0.5, sp.y + 4.0),
                egui::vec2(width, height),
            )
        } else {
            let (clamped_pos, _) =
                clamp_pos_size(cfg.world.bomb.pos, Vec2::new(width, height), screen_rect);
            Rect::from_min_size(clamped_pos.to_pos2(), egui::vec2(width, height))
        };

        draw_bomb_card(
            painter,
            rect,
            icon_galley,
            text_galley,
            content_h,
            padding,
            gap,
            bar_height,
            cfg.world.bomb.timer,
            time_left,
            visuals,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_bomb_card(
    painter: &Painter,
    rect: Rect,
    icon_galley: std::sync::Arc<egui::Galley>,
    text_galley: std::sync::Arc<egui::Galley>,
    content_h: f32,
    padding: f32,
    gap: f32,
    bar_height: f32,
    show_timer: bool,
    time_left: f32,
    visuals: &egui::Visuals,
) {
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

    let icon_w = icon_galley.size().x;
    let icon_pos = egui::pos2(
        rect.min.x + padding,
        rect.min.y + padding + (content_h - icon_galley.size().y) * 0.5,
    );
    let text_pos = egui::pos2(
        rect.min.x + padding + icon_w + gap,
        rect.min.y + padding + (content_h - text_galley.size().y) * 0.5,
    );

    painter.galley(icon_pos, icon_galley, visuals.selection.bg_fill);
    painter.galley(text_pos, text_galley, visuals.text_color());

    if show_timer {
        let progress = (time_left / 40.0).clamp(0.0, 1.0);
        let urgent = Color32::from_rgb(255, 70, 50);
        let safe = Color32::from_rgb(230, 180, 0);
        let bar_col = lerp_color32(urgent, safe, progress);

        let bar_y = rect.max.y - bar_height - 4.0;
        let bar_start = egui::pos2(rect.min.x + 4.0, bar_y);
        let bar_end = egui::pos2(rect.max.x - 4.0, bar_y);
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

fn clamp_pos_size(pos: Vec2, size: Vec2, screen_rect: Rect) -> (Vec2, Vec2) {
    let w = size.x.min(screen_rect.width().max(1.0)).max(1.0);
    let h = size.y.min(screen_rect.height().max(1.0)).max(1.0);
    let max_x = (screen_rect.max.x - w).max(screen_rect.min.x);
    let max_y = (screen_rect.max.y - h).max(screen_rect.min.y);
    let x = pos.x.clamp(screen_rect.min.x, max_x);
    let y = pos.y.clamp(screen_rect.min.y, max_y);
    (Vec2::new(x, y), Vec2::new(w, h))
}

#[allow(clippy::too_many_arguments)]
fn update_pending_save(
    pending: &mut Option<PendingSave>,
    current_pos: Vec2,
    current_size: Option<Vec2>,
    saved_pos: Vec2,
    saved_size: Option<Vec2>,
    now: f64,
    pointer_down: bool,
    commit: impl FnOnce(Vec2, Option<Vec2>),
) {
    let pos_changed = current_pos.distance(saved_pos) > 0.5;
    let size_changed = match (current_size, saved_size) {
        (Some(cs), Some(ss)) => cs.distance(ss) > 0.5,
        _ => false,
    };

    if pos_changed || size_changed {
        match pending {
            Some(p) => {
                p.pos = current_pos;
                p.size = current_size;
                if pointer_down {
                    p.dirty_since = now;
                }
            }
            None => {
                *pending = Some(PendingSave {
                    pos: current_pos,
                    size: current_size,
                    dirty_since: now,
                });
            }
        }
    }

    let should_commit = pending
        .as_ref()
        .is_some_and(|p| !pointer_down || (now - p.dirty_since) >= SAVE_DEBOUNCE_SECS);
    if should_commit {
        if let Some(p) = pending.take() {
            commit(p.pos, p.size);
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

fn render_esp_status(
    painter: &Painter,
    screen_rect: Rect,
    menu_rect: Rect,
    notice_rect: Option<Rect>,
) {
    let margin = 10.0;
    let padding = 10.0;
    let message = "Settings can be changed now and will take effect when ESP is enabled.";
    let max_width = (menu_rect.width() - padding * 2.0).max(80.0);
    let font = FontId::new(12.0, FontFamily::Monospace);
    let galley = painter.layout(message.to_owned(), font, Color32::WHITE, max_width);
    let box_h = padding * 2.0 + galley.size().y;

    let mut top_y = menu_rect.max.y + margin;
    if let Some(nr) = notice_rect {
        if nr.min.y >= menu_rect.max.y - 1.0 && top_y < nr.max.y + margin {
            top_y = nr.max.y + margin;
        }
    }
    if top_y + box_h > screen_rect.max.y {
        top_y = menu_rect.min.y - margin - box_h;
        if let Some(nr) = notice_rect {
            if nr.max.y <= menu_rect.min.y + 1.0 && top_y + box_h > nr.min.y - margin {
                top_y = nr.min.y - margin - box_h;
            }
        }
        top_y = top_y.max(screen_rect.min.y);
    }

    let rect = Rect::from_min_max(
        egui::pos2(menu_rect.min.x, top_y),
        egui::pos2(menu_rect.max.x, top_y + box_h),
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

fn render_debug_window(
    ctx: &egui::Context,
    cfg: &Config,
    snapshot: &Snapshot,
    screen_rect: Rect,
    is_menu_open: bool,
) {
    let default_pos = egui::pos2(
        screen_rect.min.x + 10.0,
        (screen_rect.max.y - 260.0).max(10.0),
    );
    egui::Window::new("Game Debug Window")
        .id(Id::new("game_debug_window"))
        .default_pos(default_pos)
        .default_width(320.0)
        .max_width(420.0)
        .collapsible(false)
        .resizable(is_menu_open)
        .interactable(is_menu_open)
        .frame(
            egui::Frame::window(&ctx.style())
                .fill(ctx.style().visuals.window_fill.gamma_multiply(0.88))
                .corner_radius(CornerRadius::same(8)),
        )
        .show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("debug_window_scroll")
                .max_height(280.0)
                .show(ui, |ui| {
                    ui.monospace(format!("Map: {}", snapshot.globals.map_name));
                    ui.monospace(format!("Max Clients: {}", snapshot.globals.max_clients));
                    ui.monospace(format!(
                        "Cache Refresh: {}ms (actual {:.2}ms)",
                        cfg.dev.cache_refresh_rate_ms, snapshot.refresh_duration_ms
                    ));
                    if snapshot.bomb.is_planted {
                        ui.monospace(format!(
                            "Bomb: Site {} ({:.1}s)",
                            snapshot.bomb.site.label(),
                            snapshot.bomb.time_left
                        ));
                    }
                    if !snapshot.players.is_empty() {
                        ui.separator();
                        ui.monospace(format!("Players ({}):", snapshot.players.len()));
                        for p in &snapshot.players {
                            ui.monospace(format!(
                                "- [{}] {} {}hp {}",
                                p.index, p.name, p.health, p.weapon.name
                            ));
                        }
                    }
                });
        });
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
