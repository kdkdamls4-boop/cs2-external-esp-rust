#[cfg(windows)]
use std::time::Instant;

use crate::core::engine::types::Vec3;
#[cfg(windows)]
use crate::core::memory::Process;
#[cfg(windows)]
use crate::core::offsets;

#[derive(Debug, Default, Copy, Clone, PartialEq, Eq)]
pub enum BombSite {
    #[default]
    Unknown,
    A,
    B,
}

impl BombSite {
    pub fn label(self) -> &'static str {
        match self {
            Self::A => "A",
            Self::B => "B",
            Self::Unknown => "?",
        }
    }
}

#[derive(Debug, Default, Copy, Clone)]
pub struct BombState {
    pub pos: Vec3,
    pub carrier_handle: u32,
    pub time_left: f32,
    pub is_planted: bool,
    pub site: BombSite,
}

#[cfg(windows)]
#[derive(Default)]
pub struct BombTracker {
    plant_instant: Option<Instant>,
}

#[cfg(windows)]
impl BombTracker {
    pub fn update(&mut self, process: &Process, client_base: usize) -> BombState {
        let mut state = BombState::default();
        let Some(dyn_off) = offsets::dynamic() else {
            return state;
        };

        if dyn_off.weapon_c4 != 0 {
            if let Some(c4_ptr) = process.read_ptr(client_base + dyn_off.weapon_c4) {
                if c4_ptr != 0 {
                    if let Some(entity) = process.read_ptr(c4_ptr) {
                        if entity != 0 {
                            // m_hOwnerEntity at 0x520
                            state.carrier_handle =
                                process.read_pod::<u32>(entity + 0x520).unwrap_or(0);
                        }
                    }
                }
            }
        }

        if dyn_off.planted_c4 == 0 {
            self.plant_instant = None;
            return state;
        }

        let planted_addr = process
            .read_ptr(client_base + dyn_off.planted_c4)
            .unwrap_or(0);
        state.is_planted = planted_addr != 0;

        if !state.is_planted {
            self.plant_instant = None;
            return state;
        }

        let site_raw = process
            .read_pod::<u32>(planted_addr + offsets::bomb::m_nBombSite)
            .unwrap_or(0);
        state.site = if site_raw == 1 {
            BombSite::B
        } else {
            BombSite::A
        };

        if let Some(node) = process.read_ptr(planted_addr + offsets::pawn::m_pGameSceneNode) {
            if node != 0 {
                state.pos = process
                    .read_pod::<Vec3>(node + offsets::bomb::m_vecAbsOrigin)
                    .unwrap_or_default();
            }
        }

        let planted_at = *self.plant_instant.get_or_insert_with(Instant::now);
        state.time_left = (41.0 - planted_at.elapsed().as_secs_f32()).max(0.0);

        state
    }
}
