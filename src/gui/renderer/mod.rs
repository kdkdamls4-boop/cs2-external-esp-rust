pub mod dx11;
pub mod win32_input;
pub mod window;

use std::ffi::c_void;
use std::fs;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::{FontData, FontDefinitions, FontFamily, OutputCommand};
use tracing::{debug, error, info, warn};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE, RECT};
use windows::Win32::System::Threading::{
    SetWaitableTimer, WaitForSingleObject, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_END, VK_INSERT, VK_RSHIFT};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{SetForegroundWindow, SW_SHOWNORMAL};

use crate::config::{Config, ConfigStore};
use crate::core::engine::combat::CombatState;
use crate::core::engine::types::Vec2;
use crate::core::engine::Engine;
use crate::gui::esp::EspState;
use crate::gui::menu::MenuState;
use crate::gui::overlays::OverlaysState;
use crate::gui::renderer::dx11::{Dx11Renderer, PresentOutcome};
use crate::gui::renderer::window::{client_screen_rect, OverlayWindow, WindowAffinity};
use crate::gui::theme::ThemeManager;
use crate::updater::Status;

const HWND_POLL_INTERVAL: Duration = Duration::from_millis(250);
const TOPMOST_REFRESH_INTERVAL: Duration = Duration::from_secs(1);
const HIDDEN_POLL_INTERVAL: Duration = Duration::from_millis(10);
const FREE_CPU_FRAME_INTERVAL: Duration = Duration::from_millis(4);
const PRESENT_ERROR_BACKOFF: Duration = Duration::from_millis(50);

// Declared directly because `windows::Win32::System::Threading::CreateWaitableTimerExW`
// is gated behind the `Win32_Security` feature (we always pass null attributes).
#[link(name = "kernel32")]
extern "system" {
    fn CreateWaitableTimerExW(
        lp_timer_attributes: *const c_void,
        lp_timer_name: *const u16,
        dw_flags: u32,
        dw_desired_access: u32,
    ) -> HANDLE;
}

struct HighResTimer {
    handle: Option<HANDLE>,
}

impl HighResTimer {
    fn new() -> Self {
        let mut handle = unsafe {
            CreateWaitableTimerExW(
                std::ptr::null(),
                std::ptr::null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS.0,
            )
        };
        if handle.0.is_null() {
            // Fallback for older Windows builds without HIGH_RESOLUTION waitable timers.
            handle = unsafe {
                CreateWaitableTimerExW(std::ptr::null(), std::ptr::null(), 0, TIMER_ALL_ACCESS.0)
            };
        }
        Self {
            handle: (!handle.0.is_null()).then_some(handle),
        }
    }

    fn sleep(&self, duration: Duration) {
        let Some(handle) = self.handle else {
            std::thread::sleep(duration);
            return;
        };
        // Negative value specifies relative time in 100-nanosecond intervals.
        let due_time_100ns = -((duration.as_nanos() / 100).max(1) as i64);
        let ok = unsafe {
            SetWaitableTimer(handle, &due_time_100ns, 0, None, None, false).is_ok()
                && WaitForSingleObject(handle, duration.as_millis().saturating_add(50) as u32).0
                    == 0
        };
        if !ok {
            std::thread::sleep(duration);
        }
    }
}

impl Drop for HighResTimer {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take() {
            unsafe {
                let _ = CloseHandle(handle);
            }
        }
    }
}

pub static ICONS_FONT_BYTES: &[u8] = include_bytes!("../../../assets/fonts/icons.ttf");
pub static WEAPON_ICONS_FONT_BYTES: &[u8] =
    include_bytes!("../../../assets/fonts/weapon_icons.ttf");

pub struct Renderer {
    window: OverlayWindow,
    dx11: Dx11Renderer,
    egui_ctx: egui::Context,
    config: ConfigStore,
    theme: ThemeManager,
    esp: EspState,
    combat: CombatState,
    menu: MenuState,
    overlays: OverlaysState,
    timer: HighResTimer,

    is_open: bool,
    game_focused: bool,
    user_hidden: bool,
    overlay_visible: bool,
    was_holding_toggle: bool,
    was_holding_panic: bool,
    last_game_rect: RECT,
    last_streamproof: bool,
    attempted_streamproof: bool,
    last_hwnd_poll: Instant,
    last_topmost_refresh: Instant,
    last_frame_time: Instant,
    next_frame_deadline: Instant,
}

impl Renderer {
    pub fn init(
        config: ConfigStore,
        engine: &Engine,
        updater_rx: Receiver<anyhow::Result<Status>>,
    ) -> anyhow::Result<Self> {
        let game_hwnd = engine.process().hwnd();
        let initial_game_hwnd = (!game_hwnd.is_null()).then(|| game_hwnd.as_hwnd());
        let initial_rect = initial_game_hwnd
            .and_then(client_screen_rect)
            .unwrap_or_default();

        let window = OverlayWindow::spawn_for_game(initial_game_hwnd)?;
        let dx11 = Dx11Renderer::new(window.hwnd, window.width, window.height)?;

        let egui_ctx = egui::Context::default();
        install_fonts(&egui_ctx);

        let cfg = config.snapshot();
        let theme = ThemeManager::new(cfg.settings.theme);

        let mut last_streamproof = false;
        if cfg.settings.streamproof {
            last_streamproof = window.set_affinity(WindowAffinity::Invisible);
        }

        if let Some(hwnd) = initial_game_hwnd {
            unsafe {
                let _ = SetForegroundWindow(hwnd);
            }
        }

        info!("Successfully initialized renderer...");

        let now = Instant::now();
        let mut renderer = Self {
            window,
            dx11,
            egui_ctx,
            config,
            theme,
            esp: EspState::default(),
            combat: CombatState::default(),
            menu: MenuState::new(),
            overlays: OverlaysState::new(updater_rx),
            timer: HighResTimer::new(),
            is_open: false,
            game_focused: false,
            user_hidden: false,
            overlay_visible: false,
            was_holding_toggle: false,
            was_holding_panic: false,
            last_game_rect: initial_rect,
            last_streamproof,
            attempted_streamproof: cfg.settings.streamproof,
            last_hwnd_poll: now - HWND_POLL_INTERVAL,
            last_topmost_refresh: now - TOPMOST_REFRESH_INTERVAL,
            last_frame_time: now,
            next_frame_deadline: now,
        };
        renderer.sync_hotkey_hold_state(&cfg);
        Ok(renderer)
    }

    pub fn run(&mut self, engine: &Engine) -> anyhow::Result<()> {
        loop {
            let now = Instant::now();
            let dt = (now - self.last_frame_time)
                .as_secs_f32()
                .clamp(0.0001, 0.1);
            self.last_frame_time = now;

            let (should_run, pending_resize, raw_input) = self.window.poll_messages();
            if !should_run {
                break;
            }

            let cfg_snapshot = self.config.snapshot();

            if let Some((w, h)) = pending_resize {
                match self.dx11.resize(w, h) {
                    Ok(true) => {
                        self.recover_device(&cfg_snapshot)?;
                    }
                    Ok(false) => {}
                    Err(err) => {
                        warn!("DX11 resize({w}x{h}) failed: {err}");
                    }
                }
            }

            if cfg_snapshot.settings.streamproof != self.attempted_streamproof {
                self.attempted_streamproof = cfg_snapshot.settings.streamproof;
                let affinity = if self.attempted_streamproof {
                    WindowAffinity::Invisible
                } else {
                    WindowAffinity::Disabled
                };
                if self.window.set_affinity(affinity) {
                    self.last_streamproof = self.attempted_streamproof;
                } else {
                    warn!(
                        "Keeping previous streamproof state ({}) because SetWindowDisplayAffinity failed",
                        self.last_streamproof
                    );
                }
            }

            if !self.handle_window_order(engine, &cfg_snapshot) {
                break;
            }

            if self.game_focused {
                let (keep_running, _toggled) = self.handle_hotkeys(engine, &cfg_snapshot);
                if !keep_running {
                    break;
                }
            }

            self.theme.set_target(cfg_snapshot.settings.theme);
            self.theme.apply(&self.egui_ctx, dt);

            let mut occluded = false;
            let mut present_error = false;
            if self.overlay_visible {
                let snapshot = engine.cache().load_snapshot();
                let view_matrix = engine.cache().load_view_matrix();

                if self.game_focused && !self.user_hidden && !self.is_open && cfg_snapshot.enabled {
                    let screen = self.egui_ctx.screen_rect();
                    let screen_size = Vec2::new(screen.width(), screen.height());
                    self.combat
                        .tick(&cfg_snapshot.combat, &snapshot, &view_matrix, screen_size);
                }

                let full_output = self.egui_ctx.run(raw_input, |ctx| {
                    self.esp
                        .render(ctx, &cfg_snapshot, &snapshot, &view_matrix, dt);
                    self.menu.render_startup_help(ctx, self.is_open);
                    self.menu
                        .render(ctx, &self.config, &mut self.theme, self.is_open);
                    self.overlays.render(
                        ctx,
                        &self.config,
                        &cfg_snapshot,
                        &snapshot,
                        &view_matrix,
                        self.is_open,
                        self.menu.last_rect(),
                        dt,
                    );
                });

                self.handle_platform_output(&full_output.platform_output);

                let clipped_primitives = self
                    .egui_ctx
                    .tessellate(full_output.shapes, full_output.pixels_per_point);
                let mut textures_delta = full_output.textures_delta;

                match self.dx11.render(
                    full_output.pixels_per_point,
                    &clipped_primitives,
                    &mut textures_delta,
                    cfg_snapshot.settings.vsync,
                )? {
                    PresentOutcome::Presented => {}
                    PresentOutcome::Occluded => {
                        occluded = true;
                    }
                    PresentOutcome::DeviceLost => {
                        self.recover_device(&cfg_snapshot)?;
                        occluded = true;
                    }
                    PresentOutcome::Error => {
                        present_error = true;
                    }
                }
            }

            let frame_end = Instant::now();
            if present_error {
                self.timer.sleep(PRESENT_ERROR_BACKOFF);
                self.next_frame_deadline = Instant::now();
            } else if !self.overlay_visible || occluded {
                self.timer.sleep(HIDDEN_POLL_INTERVAL);
                self.next_frame_deadline = Instant::now();
            } else if !cfg_snapshot.settings.vsync && cfg_snapshot.settings.free_cpu {
                let target = self.next_frame_deadline + FREE_CPU_FRAME_INTERVAL;
                if target > frame_end {
                    self.timer.sleep(target - frame_end);
                    self.next_frame_deadline = target;
                } else {
                    self.next_frame_deadline = frame_end;
                }
            } else {
                self.next_frame_deadline = frame_end;
            }
        }

        Ok(())
    }

    fn recover_device(&mut self, cfg_snapshot: &Config) -> anyhow::Result<()> {
        error!("Attempting DX11 device recovery...");
        self.dx11 = Dx11Renderer::new(self.window.hwnd, self.window.width, self.window.height)?;
        self.egui_ctx = egui::Context::default();
        install_fonts(&self.egui_ctx);
        self.theme = ThemeManager::new(cfg_snapshot.settings.theme);
        info!("DX11 device recovery succeeded");
        Ok(())
    }

    fn handle_platform_output(&self, output: &egui::PlatformOutput) {
        self.window
            .set_cursor_icon(output.cursor_icon, self.is_open);

        for cmd in &output.commands {
            match cmd {
                OutputCommand::CopyText(text) => {
                    if !win32_input::set_clipboard_text(self.window.hwnd, text) {
                        warn!("Failed to write text to Win32 clipboard");
                    }
                }
                OutputCommand::OpenUrl(open_url) => {
                    let url = open_url.url.as_str();
                    if url.starts_with("https://") || url.starts_with("http://") {
                        let op: Vec<u16> = "open\0".encode_utf16().collect();
                        let target: Vec<u16> =
                            url.encode_utf16().chain(std::iter::once(0)).collect();
                        unsafe {
                            let res = ShellExecuteW(
                                self.window.hwnd,
                                PCWSTR(op.as_ptr()),
                                PCWSTR(target.as_ptr()),
                                PCWSTR::null(),
                                PCWSTR::null(),
                                SW_SHOWNORMAL,
                            );
                            if (res.0 as isize) <= 32 {
                                warn!("ShellExecuteW failed for URL {url}: {:?}", res.0);
                            }
                        }
                    } else {
                        warn!("Blocked unsupported URL scheme: {url}");
                    }
                }
                OutputCommand::CopyImage(_) => {}
            }
        }
    }

    fn sync_hotkey_hold_state(&mut self, cfg_snapshot: &Config) {
        let pressed_insert = unsafe { (GetAsyncKeyState(VK_INSERT.0 as i32) as u16 & 0x8000) != 0 };
        let pressed_rshift = unsafe { (GetAsyncKeyState(VK_RSHIFT.0 as i32) as u16 & 0x8000) != 0 };
        let panic_vk = cfg_snapshot.settings.panic_key;
        let pressed_panic =
            panic_vk != 0 && unsafe { (GetAsyncKeyState(panic_vk as i32) as u16 & 0x8000) != 0 };

        self.was_holding_toggle = pressed_insert || pressed_rshift;
        self.was_holding_panic = pressed_panic;
    }

    fn handle_hotkeys(&mut self, engine: &Engine, cfg_snapshot: &Config) -> (bool, bool) {
        let capturing = self.menu.is_capturing_key();
        let wants_kb = self.is_open && self.egui_ctx.wants_keyboard_input();

        let pressed_insert = unsafe { (GetAsyncKeyState(VK_INSERT.0 as i32) as u16 & 0x8000) != 0 };
        let pressed_rshift = unsafe { (GetAsyncKeyState(VK_RSHIFT.0 as i32) as u16 & 0x8000) != 0 };
        let pressed_end = unsafe { (GetAsyncKeyState(VK_END.0 as i32) as u16 & 0x8000) != 0 };

        if pressed_end && !capturing && !wants_kb {
            return (false, true);
        }

        let panic_vk = cfg_snapshot.settings.panic_key;
        let pressed_panic =
            panic_vk != 0 && unsafe { (GetAsyncKeyState(panic_vk as i32) as u16 & 0x8000) != 0 };

        let any_toggle = pressed_insert || pressed_rshift;
        let should_toggle = !self.was_holding_toggle && any_toggle && !capturing && !wants_kb;
        self.was_holding_toggle = any_toggle;

        let panic_toggled = !self.was_holding_panic && pressed_panic && !capturing && !wants_kb;
        self.was_holding_panic = pressed_panic;

        if panic_toggled {
            let was_open = self.is_open;
            self.user_hidden = !self.user_hidden;
            self.is_open = false;
            self.window.set_clickthrough(true);
            self.window.reset_cursor();

            let effective_visible = self.game_focused && !self.user_hidden;
            self.overlay_visible = effective_visible;
            self.window.set_visible(effective_visible);

            if effective_visible || was_open {
                let game_hwnd = engine.process().hwnd();
                if !game_hwnd.is_null() {
                    unsafe {
                        let _ = SetForegroundWindow(game_hwnd.as_hwnd());
                    }
                }
            }
            debug!(
                "Panic key toggled user_hidden={}, overlay_visible={}",
                self.user_hidden, self.overlay_visible
            );
            return (true, true);
        }

        if should_toggle && !self.user_hidden {
            self.is_open = !self.is_open;
            self.window.set_clickthrough(!self.is_open);
            if self.is_open {
                self.window.focus();
            } else {
                self.window.reset_cursor();
                let game_hwnd = engine.process().hwnd();
                if !game_hwnd.is_null() {
                    unsafe {
                        let _ = SetForegroundWindow(game_hwnd.as_hwnd());
                    }
                }
            }
            debug!("Menu state toggled to {}", self.is_open);
            return (true, true);
        }

        (true, false)
    }

    fn handle_window_order(&mut self, engine: &Engine, cfg_snapshot: &Config) -> bool {
        let proc = engine.process();
        let mut game_hwnd = proc.hwnd();
        if game_hwnd.is_null() {
            let now = Instant::now();
            if now.duration_since(self.last_hwnd_poll) >= HWND_POLL_INTERVAL {
                self.last_hwnd_poll = now;
                if !proc.update_hwnd() {
                    return true;
                }
                game_hwnd = proc.hwnd();
            } else {
                return true;
            }
        }

        if !game_hwnd.is_valid_window() {
            info!("Game window closed, exiting overlay");
            return false;
        }

        let prev_focused = self.game_focused;
        self.game_focused = self.window.is_foreground_game_or_self(game_hwnd.as_hwnd());

        if prev_focused && !self.game_focused {
            self.was_holding_toggle = false;
            self.was_holding_panic = false;
            if self.is_open {
                self.is_open = false;
                self.window.set_clickthrough(true);
                self.window.reset_cursor();
            }
        } else if !prev_focused && self.game_focused {
            self.sync_hotkey_hold_state(cfg_snapshot);
        }

        let rect_ok = self
            .window
            .sync_to_game_rect(game_hwnd.as_hwnd(), &mut self.last_game_rect);

        let should_be_visible = self.game_focused && !self.user_hidden && rect_ok;
        if should_be_visible != self.overlay_visible {
            self.overlay_visible = should_be_visible;
            self.window.set_visible(should_be_visible);
            debug!(
                "Overlay visibility set to {} (focused={}, user_hidden={}, rect_ok={})",
                should_be_visible, self.game_focused, self.user_hidden, rect_ok
            );
        }

        if should_be_visible {
            let now = Instant::now();
            if !prev_focused
                || now.duration_since(self.last_topmost_refresh) >= TOPMOST_REFRESH_INTERVAL
            {
                self.window.ensure_topmost();
                self.last_topmost_refresh = now;
            }
        }

        true
    }
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    // Embedded icon fonts
    fonts.font_data.insert(
        "ui_icons".to_owned(),
        Arc::new(FontData::from_static(ICONS_FONT_BYTES)),
    );
    fonts.font_data.insert(
        "weapon_icons".to_owned(),
        Arc::new(FontData::from_static(WEAPON_ICONS_FONT_BYTES)),
    );

    let fonts_dir = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
        .join("Fonts");

    // Optional Windows system fonts (Arial & Consolas) with safe fallback to built-in egui fonts
    if let Ok(arial) = fs::read(fonts_dir.join("arial.ttf")) {
        fonts
            .font_data
            .insert("arial".to_owned(), Arc::new(FontData::from_owned(arial)));
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "arial".to_owned());
    }

    if let Ok(consola) = fs::read(fonts_dir.join("consola.ttf")) {
        fonts.font_data.insert(
            "consola".to_owned(),
            Arc::new(FontData::from_owned(consola)),
        );
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .insert(0, "consola".to_owned());
    }

    // Fallback icon glyphs into Proportional and Monospace so inline icons render cleanly
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .push("ui_icons".to_owned());
    fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .push("weapon_icons".to_owned());

    fonts.families.insert(
        FontFamily::Name("icons".into()),
        vec!["ui_icons".to_owned()],
    );
    fonts.families.insert(
        FontFamily::Name("weapons".into()),
        vec!["weapon_icons".to_owned()],
    );

    ctx.set_fonts(fonts);
}
