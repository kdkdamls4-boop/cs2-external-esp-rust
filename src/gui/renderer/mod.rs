pub mod dx11;
pub mod win32_input;
pub mod window;

use std::fs;
use std::sync::Arc;
use std::time::Instant;

use egui::{FontData, FontDefinitions, FontFamily};
use tracing::{debug, info};
use windows::Win32::Foundation::RECT;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_END, VK_INSERT, VK_RSHIFT};
use windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow;

use crate::config::ConfigStore;
use crate::core::engine::Engine;
use crate::gui::esp::EspState;
use crate::gui::menu::MenuState;
use crate::gui::overlays::OverlaysState;
use crate::gui::renderer::dx11::Dx11Renderer;
use crate::gui::renderer::window::{OverlayWindow, WindowAffinity};
use crate::gui::theme::ThemeManager;
use crate::updater::Status;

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
    menu: MenuState,
    overlays: OverlaysState,

    is_open: bool,
    is_focused: bool,
    overlay_visible: bool,
    was_holding_toggle: bool,
    was_holding_panic: bool,
    last_game_rect: RECT,
    last_streamproof: bool,
    last_frame_time: Instant,
}

impl Renderer {
    pub fn init(
        config: ConfigStore,
        engine: &Engine,
        updater_status: Option<Status>,
    ) -> anyhow::Result<Self> {
        let window = OverlayWindow::spawn()?;
        let dx11 = Dx11Renderer::new(window.hwnd, window.width, window.height)?;

        let egui_ctx = egui::Context::default();
        install_fonts(&egui_ctx);

        let cfg = config.snapshot();
        let theme = ThemeManager::new(cfg.settings.theme);

        let game_hwnd = engine.process().hwnd();
        if !game_hwnd.is_null() {
            unsafe {
                let _ = SetForegroundWindow(game_hwnd.as_hwnd());
            }
        }

        if cfg.settings.streamproof {
            window.set_affinity(WindowAffinity::Invisible);
        }

        info!("Successfully initialized renderer...");

        Ok(Self {
            window,
            dx11,
            egui_ctx,
            config,
            theme,
            esp: EspState::default(),
            menu: MenuState::new(),
            overlays: OverlaysState::new(updater_status),
            is_open: false,
            is_focused: false,
            overlay_visible: true,
            was_holding_toggle: false,
            was_holding_panic: false,
            last_game_rect: RECT::default(),
            last_streamproof: cfg.settings.streamproof,
            last_frame_time: Instant::now(),
        })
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

            if let Some((w, h)) = pending_resize {
                self.dx11.resize(w, h)?;
            }

            let cfg_snapshot = self.config.snapshot();
            if cfg!(debug_assertions) && !cfg_snapshot.dev.console {
                crate::logger::free_console();
            }
            if cfg_snapshot.settings.streamproof != self.last_streamproof {
                self.last_streamproof = cfg_snapshot.settings.streamproof;
                let affinity = if self.last_streamproof {
                    WindowAffinity::Invisible
                } else {
                    WindowAffinity::Disabled
                };
                self.window.set_affinity(affinity);
            }

            self.theme.set_target(cfg_snapshot.settings.theme);
            self.theme.apply(&self.egui_ctx, dt);

            let snapshot = engine.cache().load_snapshot();
            let view_matrix = engine.cache().load_view_matrix();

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

            let clipped_primitives = self
                .egui_ctx
                .tessellate(full_output.shapes, full_output.pixels_per_point);
            let mut textures_delta = full_output.textures_delta;

            self.dx11.render(
                full_output.pixels_per_point,
                &clipped_primitives,
                &mut textures_delta,
                cfg_snapshot.settings.vsync,
            )?;

            if self.is_focused {
                let (keep_running, toggled) = self.handle_hotkeys(engine);
                if !keep_running {
                    break;
                }
                if toggled {
                    continue;
                }
            }

            if !self.handle_window_order(engine) {
                break;
            }
        }

        Ok(())
    }

    fn handle_hotkeys(&mut self, engine: &Engine) -> (bool, bool) {
        let pressed_insert = unsafe { (GetAsyncKeyState(VK_INSERT.0 as i32) as u16 & 0x8000) != 0 };
        let pressed_rshift = unsafe { (GetAsyncKeyState(VK_RSHIFT.0 as i32) as u16 & 0x8000) != 0 };
        let pressed_end = unsafe { (GetAsyncKeyState(VK_END.0 as i32) as u16 & 0x8000) != 0 };

        let cfg_snapshot = self.config.snapshot();
        let pressed_panic = unsafe {
            (GetAsyncKeyState(cfg_snapshot.settings.panic_key as i32) as u16 & 0x8000) != 0
        };

        let any_toggle = pressed_insert || pressed_rshift;
        let should_toggle = !self.was_holding_toggle && any_toggle;
        self.was_holding_toggle = any_toggle;

        if should_toggle || pressed_end {
            self.is_open = !self.is_open;
            if self.is_open {
                self.window.focus();
            } else {
                let game_hwnd = engine.process().hwnd();
                if !game_hwnd.is_null() {
                    unsafe {
                        let _ = SetForegroundWindow(game_hwnd.as_hwnd());
                    }
                }
            }
            self.window.set_clickthrough(!self.is_open);
            debug!("Menu state toggled to {}", self.is_open);
            self.config.save_in_background();
        }

        // Panic key: instantly hide overlay and close menu. Press again to restore.
        let panic_toggled = !self.was_holding_panic && pressed_panic;
        self.was_holding_panic = pressed_panic;

        if panic_toggled {
            self.overlay_visible = !self.overlay_visible;
            self.is_open = false;
            self.window.set_visible(self.overlay_visible);
            self.window.set_clickthrough(!self.overlay_visible);
            if self.overlay_visible {
                let game_hwnd = engine.process().hwnd();
                if !game_hwnd.is_null() {
                    unsafe {
                        let _ = SetForegroundWindow(game_hwnd.as_hwnd());
                    }
                }
                self.window.focus();
            }
            debug!("Panic key toggled overlay to {}", self.overlay_visible);
            self.config.save_in_background();
        }

        if pressed_end {
            return (false, true);
        }

        (true, should_toggle || panic_toggled)
    }

    fn handle_window_order(&mut self, engine: &Engine) -> bool {
        let proc = engine.process();
        let mut game_hwnd = proc.hwnd();
        if game_hwnd.is_null() {
            if !proc.update_hwnd() {
                return true;
            }
            game_hwnd = proc.hwnd();
        }

        if !game_hwnd.is_valid_window() {
            info!("Game window closed, exiting overlay");
            return false;
        }

        self.is_focused = self.window.is_foreground_game_or_self(game_hwnd.as_hwnd());

        if !self.is_focused && self.overlay_visible {
            debug!("Hiding overlay window because game is not focused");
            self.window.set_visible(false);
            self.overlay_visible = false;
            return true;
        }

        if self.is_focused && !self.overlay_visible {
            debug!("Showing overlay window because game is focused");
            self.window.set_visible(true);
            self.overlay_visible = true;
            return true;
        }

        self.window
            .sync_to_game_rect(game_hwnd.as_hwnd(), &mut self.last_game_rect);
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

    // Optional Windows system fonts (Arial & Consolas) with safe fallback to built-in egui fonts
    if let Ok(arial) = fs::read("C:\\Windows\\Fonts\\arial.ttf") {
        fonts
            .font_data
            .insert("arial".to_owned(), Arc::new(FontData::from_owned(arial)));
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "arial".to_owned());
    }

    if let Ok(consola) = fs::read("C:\\Windows\\Fonts\\consola.ttf") {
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
