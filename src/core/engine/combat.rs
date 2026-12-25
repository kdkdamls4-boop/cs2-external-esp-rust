//! External combat helpers: aimbot, triggerbot and recoil control.
//!
//! Target selection is pure logic driven by the cached ESP snapshot and works
//! entirely through synthetic mouse input (`SendInput`); it never writes to
//! the game process.

use crate::config::{AimTarget, CombatConfig};
use crate::core::engine::bones::BoneId;
use crate::core::engine::cache::Snapshot;
use crate::core::engine::classes::player::Player;
use crate::core::engine::types::{Vec2, ViewMatrix};

/// A player projected onto the screen and within the requested FOV.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TargetHit {
    pub index: usize,
    pub screen: Vec2,
    pub distance_px: f32,
}

/// Picks the best bone of `player` for `target` and projects it onto the screen.
pub fn project_target_bone(
    player: &Player,
    target: AimTarget,
    matrix: &ViewMatrix,
    screen_size: Vec2,
    center: Vec2,
) -> Option<Vec2> {
    if !player.has_bones {
        return None;
    }
    let head = player.bones[BoneId::Head as usize];
    let chest = player.bones[BoneId::Chest as usize];
    match target {
        AimTarget::Head => matrix.world_to_screen(head, screen_size, true),
        AimTarget::Chest => matrix.world_to_screen(chest, screen_size, true),
        AimTarget::Nearest => {
            let head_pos = matrix.world_to_screen(head, screen_size, true);
            let chest_pos = matrix.world_to_screen(chest, screen_size, true);
            match (head_pos, chest_pos) {
                (Some(h), Some(c)) => {
                    if (h - center).len_sqr() <= (c - center).len_sqr() {
                        Some(h)
                    } else {
                        Some(c)
                    }
                }
                (Some(h), None) => Some(h),
                (None, Some(c)) => Some(c),
                (None, None) => None,
            }
        }
    }
}

/// Returns `true` when `player` is a valid target for the local player.
#[allow(clippy::too_many_arguments)]
pub fn is_valid_target(
    player: &Player,
    local: &Player,
    allow_team: bool,
    visible_only: bool,
    max_distance: f32,
) -> bool {
    if player.localplayer || !player.alive || player.health <= 0 || player.index == local.index {
        return false;
    }
    if !allow_team && local.team != 0 && player.team == local.team {
        return false;
    }
    if visible_only && !player.spotted {
        return false;
    }
    if max_distance > 0.0 && player.pos.distance_3d(local.pos) > max_distance {
        return false;
    }
    true
}

/// Finds the closest valid enemy to `center` within `fov_px` screen pixels.
#[allow(clippy::too_many_arguments)]
pub fn select_target(
    snapshot: &Snapshot,
    matrix: &ViewMatrix,
    screen_size: Vec2,
    center: Vec2,
    fov_px: f32,
    aim_target: AimTarget,
    allow_team: bool,
    visible_only: bool,
    max_distance: f32,
) -> Option<TargetHit> {
    if fov_px <= 0.0 {
        return None;
    }
    let fov_sqr = fov_px * fov_px;
    let mut best: Option<TargetHit> = None;

    for player in &snapshot.players {
        if !is_valid_target(
            player,
            &snapshot.local,
            allow_team,
            visible_only,
            max_distance,
        ) {
            continue;
        }
        let Some(screen) = project_target_bone(player, aim_target, matrix, screen_size, center)
        else {
            continue;
        };
        let delta = screen - center;
        let distance_sqr = delta.len_sqr();
        if distance_sqr > fov_sqr {
            continue;
        }
        let hit = TargetHit {
            index: player.index,
            screen,
            distance_px: distance_sqr.sqrt(),
        };
        let is_better = match best {
            Some(current) => hit.distance_px < current.distance_px,
            None => true,
        };
        if is_better {
            best = Some(hit);
        }
    }

    best
}

/// Scales the aim movement towards the target, never moving more than `max_step` pixels.
pub fn aim_step(center: Vec2, target: Vec2, smoothing: f32, max_step: f32) -> Vec2 {
    let smoothing = smoothing.max(1.0);
    let delta = (target - center) * (1.0 / smoothing);
    Vec2::new(
        delta.x.clamp(-max_step, max_step),
        delta.y.clamp(-max_step, max_step),
    )
}

#[cfg(windows)]
mod win {
    use std::mem::size_of;
    use std::time::{Duration, Instant};

    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_LEFTDOWN,
        MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEINPUT, MOUSE_EVENT_FLAGS,
    };

    use super::*;

    const VK_LBUTTON: u8 = 0x01;
    const CLICK_HOLD: Duration = Duration::from_millis(20);

    fn key_down(vk: u8) -> bool {
        if vk == 0 {
            return true;
        }
        unsafe { (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 }
    }

    fn send_mouse_input(dx: i32, dy: i32, flags: MOUSE_EVENT_FLAGS) {
        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx,
                    dy,
                    mouseData: 0,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        unsafe {
            SendInput(&[input], size_of::<INPUT>() as i32);
        }
    }

    /// Stateful combat controller driven once per rendered frame.
    #[derive(Debug, Default)]
    pub struct CombatState {
        trigger_acquired_at: Option<Instant>,
        release_at: Option<Instant>,
        remainder_x: f32,
        remainder_y: f32,
        aim_active: bool,
        aim_key_pressed_last: bool,
        trigger_active: bool,
        trigger_key_pressed_last: bool,
        last_punch: Vec2,
    }

    impl CombatState {
        fn move_mouse_subpixel(&mut self, dx: f32, dy: f32) {
            let total_x = dx + self.remainder_x;
            let total_y = dy + self.remainder_y;
            let move_x = total_x.round();
            let move_y = total_y.round();
            self.remainder_x = total_x - move_x;
            self.remainder_y = total_y - move_y;

            let ix = move_x as i32;
            let iy = move_y as i32;
            if ix != 0 || iy != 0 {
                send_mouse_input(ix, iy, MOUSEEVENTF_MOVE);
            }
        }
        pub fn tick(
            &mut self,
            cfg: &CombatConfig,
            snapshot: &Snapshot,
            matrix: &ViewMatrix,
            screen_size: Vec2,
        ) {
            if !cfg.enabled || screen_size.x <= 1.0 || screen_size.y <= 1.0 {
                self.reset();
                return;
            }

            let center = Vec2::new(screen_size.x * 0.5, screen_size.y * 0.5);

            // Aimbot Activation Logic
            let aim_key_down = key_down(cfg.aim_key);
            let aim_active = match cfg.aim_mode {
                crate::config::ActivationMode::Hold => cfg.aim_key == 0 || aim_key_down,
                crate::config::ActivationMode::Toggle => {
                    if cfg.aim_key != 0 {
                        if aim_key_down && !self.aim_key_pressed_last {
                            self.aim_active = !self.aim_active;
                        }
                    } else {
                        self.aim_active = true;
                    }
                    self.aim_active
                }
                crate::config::ActivationMode::AlwaysOn => true,
            };
            self.aim_key_pressed_last = aim_key_down;

            if cfg.aimbot && aim_active {
                if let Some(hit) = select_target(
                    snapshot,
                    matrix,
                    screen_size,
                    center,
                    cfg.aim_fov,
                    cfg.aim_target,
                    cfg.aim_team,
                    cfg.aim_visible_only,
                    cfg.aim_max_distance,
                ) {
                    let step = aim_step(center, hit.screen, cfg.aim_smoothing, 120.0);
                    self.move_mouse_subpixel(step.x, step.y);
                }
            }

            // Triggerbot Activation Logic
            let trig_key_down = key_down(cfg.trigger_key);
            let lbutton_down = key_down(VK_LBUTTON);
            let trigger_active = match cfg.trigger_mode {
                crate::config::TriggerActivationMode::Hold => cfg.trigger_key == 0 || trig_key_down,
                crate::config::TriggerActivationMode::Toggle => {
                    if cfg.trigger_key != 0 {
                        if trig_key_down && !self.trigger_key_pressed_last {
                            self.trigger_active = !self.trigger_active;
                        }
                    } else {
                        self.trigger_active = true;
                    }
                    self.trigger_active
                }
                crate::config::TriggerActivationMode::AlwaysOn => true,
                crate::config::TriggerActivationMode::LButton => lbutton_down,
            };
            self.trigger_key_pressed_last = trig_key_down;

            if cfg.triggerbot && trigger_active {
                let hit = select_target(
                    snapshot,
                    matrix,
                    screen_size,
                    center,
                    cfg.trigger_fov,
                    cfg.aim_target,
                    cfg.trigger_team,
                    false,
                    cfg.aim_max_distance,
                );
                if hit.is_some() {
                    let now = Instant::now();
                    let acquired = *self.trigger_acquired_at.get_or_insert(now);
                    let delay = Duration::from_millis(cfg.trigger_delay_ms as u64);
                    if now.duration_since(acquired) >= delay {
                        self.click(now);
                    }
                } else {
                    self.trigger_acquired_at = None;
                }
            } else {
                self.trigger_acquired_at = None;
            }

            self.poll_release();

            // RCS Logic
            if cfg.rcs && snapshot.local.alive {
                if lbutton_down {
                    let strength = cfg.rcs_strength.clamp(0.0, 5.0);
                    if strength > 0.0 {
                        let punch = Vec2::ZERO; // Fallback since aim_punch isn't in Player
                        let delta_x = (punch.y - self.last_punch.y) * 2.0 * strength * (screen_size.y / 90.0);
                        let delta_y = (punch.x - self.last_punch.x) * 2.0 * strength * (screen_size.y / 90.0);
                        self.move_mouse_subpixel(-delta_x, delta_y);
                        self.last_punch = punch;
                    }
                } else {
                    let strength = cfg.rcs_strength.clamp(0.0, 5.0);
                    if strength > 0.0 {
                        self.move_mouse_subpixel(0.0, 2.0 * strength);
                    }
                    self.last_punch = Vec2::ZERO;
                }
            }
        }

        fn click(&mut self, now: Instant) {
            // A click is already in progress; wait until the button is released.
            if self.release_at.is_some() {
                return;
            }
            send_mouse_input(0, 0, MOUSEEVENTF_LEFTDOWN);
            self.release_at = Some(now + CLICK_HOLD);
        }

        fn poll_release(&mut self) {
            if let Some(at) = self.release_at {
                if Instant::now() >= at {
                    send_mouse_input(0, 0, MOUSEEVENTF_LEFTUP);
                    self.release_at = None;
                }
            }
        }

        fn reset(&mut self) {
            self.poll_release();
            self.trigger_acquired_at = None;
        }
    }
}

#[cfg(windows)]
pub use win::CombatState;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::engine::classes::player::Player;

    fn identity_matrix() -> ViewMatrix {
        let mut vm = ViewMatrix::default();
        vm.matrix[0][0] = 1.0;
        vm.matrix[1][1] = 1.0;
        vm.matrix[2][2] = 1.0;
        vm.matrix[3][3] = 1.0;
        vm
    }

    fn player_at(index: usize, x: f32, y: f32, z: f32) -> Player {
        let mut player = Player {
            index,
            alive: true,
            health: 100,
            team: 3,
            has_bones: true,
            pos: crate::core::engine::types::Vec3::new(x, y, z),
            ..Player::default()
        };
        player.bones[BoneId::Head as usize] = crate::core::engine::types::Vec3::new(x, y, z);
        player.bones[BoneId::Chest as usize] = crate::core::engine::types::Vec3::new(x, y, z - 0.2);
        player
    }

    fn snapshot_with(players: Vec<Player>) -> Snapshot {
        Snapshot {
            local: Player {
                team: 2,
                ..Player::default()
            },
            players,
            ..Snapshot::default()
        }
    }

    #[test]
    fn picks_target_closest_to_crosshair() {
        let matrix = identity_matrix();
        let screen = Vec2::new(1000.0, 1000.0);
        let center = Vec2::new(500.0, 500.0);
        let near = player_at(1, 0.02, 0.0, 0.0);
        let far = player_at(2, 0.4, 0.0, 0.0);
        let snapshot = snapshot_with(vec![far, near]);

        let hit = select_target(
            &snapshot,
            &matrix,
            screen,
            center,
            200.0,
            AimTarget::Head,
            false,
            false,
            0.0,
        )
        .expect("target within FOV");
        assert_eq!(hit.index, 1);
    }

    #[test]
    fn respects_team_and_fov_filters() {
        let matrix = identity_matrix();
        let screen = Vec2::new(1000.0, 1000.0);
        let center = Vec2::new(500.0, 500.0);
        let mut teammate = player_at(1, 0.0, 0.0, 0.0);
        teammate.team = 2;
        let enemy = player_at(2, 0.8, 0.0, 0.0);
        let snapshot = snapshot_with(vec![teammate, enemy]);

        assert!(select_target(
            &snapshot,
            &matrix,
            screen,
            center,
            50.0,
            AimTarget::Head,
            false,
            false,
            0.0,
        )
        .is_none());

        let hit = select_target(
            &snapshot,
            &matrix,
            screen,
            center,
            3000.0,
            AimTarget::Head,
            true,
            false,
            0.0,
        )
        .expect("teammate allowed");
        assert_eq!(hit.index, 1);
    }

    #[test]
    fn aim_step_respects_smoothing_and_max_step() {
        let center = Vec2::new(500.0, 500.0);
        let target = Vec2::new(600.0, 500.0);
        let step = aim_step(center, target, 2.0, 120.0);
        assert!((step.x - 50.0).abs() < 1e-4);
        assert!(step.y.abs() < 1e-4);

        let capped = aim_step(center, Vec2::new(900.0, 500.0), 1.0, 120.0);
        assert!((capped.x - 120.0).abs() < 1e-4);
    }
}
