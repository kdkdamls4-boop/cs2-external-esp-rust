use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use tracing::{error, info};

use crate::config::ConfigStore;
use crate::core::engine::cache::{Cache, CacheUpdater};
use crate::core::memory::{AttachError, Process, ProcessModule};
use crate::core::offsets::dumper;

pub struct Engine {
    process: Arc<Process>,
    client: ProcessModule,
    engine_mod: ProcessModule,
    cache: Arc<Cache>,
    running: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl Engine {
    pub fn init(config: ConfigStore) -> anyhow::Result<Self> {
        let process = Arc::new(await_process()?);
        let (client, engine_mod) = await_modules(&process)?;

        dumper::init(&process, client, engine_mod)?;

        let cache = Arc::new(Cache::new());
        let running = Arc::new(AtomicBool::new(true));

        let worker = {
            let process = Arc::clone(&process);
            let cache = Arc::clone(&cache);
            let running = Arc::clone(&running);
            let client_base = client.base;

            thread::Builder::new()
                .name("engine-cache".to_owned())
                .spawn(move || {
                    let mut updater = CacheUpdater::new();
                    let mut skin_changer = crate::core::engine::skinchanger::SkinChanger::new();
                    while running.load(Ordering::Relaxed) {
                        let loop_start = Instant::now();
                        let cfg = config.snapshot();
                        let refresh_ms = if cfg!(debug_assertions) {
                            cfg.dev.cache_refresh_rate_ms
                        } else {
                            5
                        };

                        updater.refresh(
                            &cache,
                            &process,
                            client_base,
                            Duration::from_millis(refresh_ms.max(1)),
                        );

                        if cfg.esp.skins.changer_enabled {
                            let snapshot = cache.load_snapshot();
                            skin_changer.tick(
                                &process,
                                &snapshot,
                                &cfg.esp.skins,
                                snapshot.game.entity_list,
                                client_base,
                            );
                        }

                        if cfg.settings.free_cpu {
                            let target = loop_start + Duration::from_millis(1);
                            let now = Instant::now();
                            if target > now {
                                thread::sleep(target - now);
                            }
                        }
                    }
                })?
        };

        info!("Successfully initialized engine...");

        Ok(Self {
            process,
            client,
            engine_mod,
            cache,
            running,
            worker: Some(worker),
        })
    }

    pub fn process(&self) -> &Arc<Process> {
        &self.process
    }

    pub fn client(&self) -> ProcessModule {
        self.client
    }

    pub fn engine_module(&self) -> ProcessModule {
        self.engine_mod
    }

    pub fn cache(&self) -> &Arc<Cache> {
        &self.cache
    }

    pub fn stop(&mut self) {
        self.running.store(false, Ordering::Relaxed);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.stop();
    }
}

fn await_process() -> anyhow::Result<Process> {
    for attempt in 0..=10 {
        match Process::attach("cs2.exe") {
            Ok(proc) => return Ok(proc),
            Err(AttachError::InsufficientPermissions(pid)) => {
                error!(
                    "Found cs2.exe (PID {pid}), but insufficient permissions to open handle. Try running as Administrator."
                );
                anyhow::bail!("Insufficient permissions to open cs2.exe");
            }
            Err(AttachError::NotFound) => {
                if attempt == 0 {
                    info!("Waiting 50s for cs2.exe to open...");
                }
                if attempt == 10 {
                    anyhow::bail!("Could not find cs2.exe; please make sure the game is open");
                }
                thread::sleep(Duration::from_secs(5));
            }
        }
    }
    unreachable!()
}

fn await_modules(process: &Process) -> anyhow::Result<(ProcessModule, ProcessModule)> {
    info!("Waiting for client.dll and engine2.dll to load...");
    for attempt in 0..=10 {
        let client = process.get_module("client.dll");
        let engine = process.get_module("engine2.dll");
        if let (Some(c), Some(e)) = (client, engine) {
            if c.base != 0 && e.base != 0 {
                return Ok((c, e));
            }
        }
        if attempt == 10 {
            anyhow::bail!("Game modules took too long to load");
        }
        thread::sleep(Duration::from_secs(5));
    }
    unreachable!()
}
