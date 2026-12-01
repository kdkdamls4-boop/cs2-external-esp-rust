use std::sync::Arc;
#[cfg(windows)]
use std::time::{Duration, Instant};

use arc_swap::ArcSwap;

#[cfg(windows)]
use crate::core::engine::classes::bomb::BombTracker;
use crate::core::engine::classes::bomb::BombState;
use crate::core::engine::classes::game::GameState;
use crate::core::engine::classes::globals::GlobalsState;
use crate::core::engine::classes::player::Player;
use crate::core::engine::types::ViewMatrix;
#[cfg(windows)]
use crate::core::memory::Process;

#[cfg(windows)]
const MAX_CLIENTS: usize = 64;

#[derive(Debug, Default, Clone)]
pub struct Snapshot {
    pub game: GameState,
    pub bomb: BombState,
    pub local: Player,
    pub globals: GlobalsState,
    pub players: Vec<Player>,
    pub refresh_duration_ms: f32,
}

/// Lock-free entity & view-matrix cache shared between Engine (writer) and Renderer (reader).
pub struct Cache {
    snapshot: ArcSwap<Snapshot>,
    view_matrix: ArcSwap<ViewMatrix>,
}

impl Default for Cache {
    fn default() -> Self {
        Self::new()
    }
}

impl Cache {
    pub fn new() -> Self {
        Self {
            snapshot: ArcSwap::from_pointee(Snapshot::default()),
            view_matrix: ArcSwap::from_pointee(ViewMatrix::default()),
        }
    }

    #[inline]
    pub fn load_snapshot(&self) -> Arc<Snapshot> {
        self.snapshot.load_full()
    }

    #[inline]
    pub fn load_view_matrix(&self) -> ViewMatrix {
        **self.view_matrix.load()
    }
}

#[cfg(windows)]
pub struct CacheUpdater {
    game: GameState,
    globals: GlobalsState,
    bomb_tracker: BombTracker,
    last_full_scan: Option<Instant>,
}

#[cfg(windows)]
impl Default for CacheUpdater {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(windows)]
impl CacheUpdater {
    pub fn new() -> Self {
        Self {
            game: GameState::default(),
            globals: GlobalsState::default(),
            bomb_tracker: BombTracker::default(),
            last_full_scan: None,
        }
    }

    pub fn refresh(
        &mut self,
        cache: &Cache,
        process: &Process,
        client_base: usize,
        refresh_interval: Duration,
    ) -> bool {
        if !self.game.update_matrix(process, client_base) {
            return false;
        }
        cache.view_matrix.store(Arc::new(self.game.view_matrix));

        let now = Instant::now();
        if let Some(last) = self.last_full_scan {
            if now.duration_since(last) < refresh_interval {
                return true;
            }
        }

        let scan_start = Instant::now();
        self.game.update_entity_list(process, client_base);
        self.globals.update(process, client_base);
        let bomb = self.bomb_tracker.update(process, client_base);

        let mut players = Vec::with_capacity(MAX_CLIENTS);
        let mut local = Player::default();

        if self.game.entity_list != 0 && self.game.list_entry != 0 {
            for i in 0..MAX_CLIENTS {
                let Some(mut player) =
                    Player::read(process, i, self.game.entity_list, self.game.list_entry)
                else {
                    continue;
                };

                player.has_c4 =
                    bomb.carrier_handle != 0 && player.pawn_handle == bomb.carrier_handle;

                if player.localplayer {
                    local = player.clone();
                }

                players.push(player);
            }
        }

        let elapsed_ms = scan_start.elapsed().as_secs_f32() * 1000.0;
        self.last_full_scan = Some(now);

        cache.snapshot.store(Arc::new(Snapshot {
            game: self.game,
            bomb,
            local,
            globals: self.globals.clone(),
            players,
            refresh_duration_ms: elapsed_ms,
        }));

        true
    }
}
