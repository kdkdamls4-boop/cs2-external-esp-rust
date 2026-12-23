// External CS2 overlay rewritten in Rust.
// Non-commercial fork licensed under CC BY-NC 4.0.
// Original C++ project: https://github.com/IMXNOOBX/cs2-external-esp (© IMXNOOBX and contributors).

#[cfg(not(windows))]
fn main() {
    eprintln!(
        "cs2-external-esp is a Windows-only overlay application. \
         Build for Windows with: cargo build --release --target x86_64-pc-windows-msvc"
    );
    std::process::exit(1);
}

#[cfg(windows)]
fn main() {
    win_main::run();
}

#[cfg(windows)]
mod win_main {
    use std::backtrace::Backtrace;
    use std::fs;
    use std::io::{self, BufRead};

    use tracing::{error, info, warn};
    use windows::Win32::System::Diagnostics::Debug::{
        SetUnhandledExceptionFilter, EXCEPTION_POINTERS,
    };
    use windows::Win32::System::Threading::{
        GetCurrentProcess, SetPriorityClass, HIGH_PRIORITY_CLASS,
    };

    use cs2_external_esp::config::{ConfigStore, DEFAULT_CONFIG_PATH};
    use cs2_external_esp::core::engine::Engine;
    use cs2_external_esp::gui::renderer::Renderer;
    use cs2_external_esp::{logger, updater};

    unsafe extern "system" fn unhandled_exception_filter(info: *const EXCEPTION_POINTERS) -> i32 {
        if !info.is_null() {
            let record = (*info).ExceptionRecord;
            if !record.is_null() {
                let code = (*record).ExceptionCode.0 as u32;
                let addr = (*record).ExceptionAddress as usize;
                let msg =
                    format!("Unhandled Windows exception: code=0x{code:08X}, address=0x{addr:X}\n");
                let _ = fs::write("crashlog.txt", &msg);
                eprintln!("{msg}");
            }
        }
        0 // EXCEPTION_CONTINUE_SEARCH
    }

    fn setup_crash_handlers() {
        std::panic::set_hook(Box::new(|panic_info| {
            let bt = Backtrace::force_capture();
            let msg = format!("Application panicked: {panic_info}\n\nBacktrace:\n{bt}\n");
            let _ = fs::write("crashlog.txt", &msg);
            error!("{msg}");
        }));

        unsafe {
            SetUnhandledExceptionFilter(Some(unhandled_exception_filter));
        }
    }

    fn wait_for_enter() {
        let mut line = String::new();
        let _ = io::stdin().lock().read_line(&mut line);
    }

    pub fn run() {
        setup_crash_handlers();
        logger::init();

        info!("Welcome to cs2-external-esp (Rust fork)!");

        unsafe {
            if SetPriorityClass(GetCurrentProcess(), HIGH_PRIORITY_CLASS).is_err() {
                warn!("Could not set application process priority to HIGH (try running as Administrator)");
            }
        }

        let updater_status = match updater::fetch_status() {
            Ok(status) => {
                if !updater::confirm_if_risky(&status) {
                    info!("Exiting due to updater warning.");
                    wait_for_enter();
                    return;
                }
                Some(status)
            }
            Err(err) => {
                error!("Updater failed to verify status: {err}");
                info!("Press Enter to ignore and continue execution...");
                wait_for_enter();
                None
            }
        };

        let config = ConfigStore::load_or_create(DEFAULT_CONFIG_PATH);

        if cfg!(debug_assertions) && !config.snapshot().dev.console {
            logger::free_console();
        }

        let mut engine = match Engine::init(config.clone()) {
            Ok(engine) => engine,
            Err(err) => {
                error!("Engine failed to initialize: {err}");
                wait_for_enter();
                return;
            }
        };

        let mut renderer = match Renderer::init(config.clone(), &engine, updater_status) {
            Ok(renderer) => renderer,
            Err(err) => {
                error!("Renderer failed to initialize: {err}");
                engine.stop();
                wait_for_enter();
                return;
            }
        };

        info!(
            "Everything setup and ready — make sure CS2 is in Windowed / Fullscreen Windowed mode!"
        );

        if let Err(err) = renderer.run(&engine) {
            error!("Renderer loop exited with error: {err}");
        }

        engine.stop();
        if let Err(err) = config.save() {
            warn!("Failed to save configuration on exit: {err}");
        }

        info!("Thats it, im done, hope you had a great time!");
        wait_for_enter();
    }
}
