use std::fs::OpenOptions;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{fmt, EnvFilter};
use windows::core::PCSTR;
use windows::Win32::System::Console::{
    FreeConsole, GetConsoleMode, GetConsoleOutputCP, GetStdHandle, SetConsoleMode,
    SetConsoleOutputCP, SetConsoleTitleA, CONSOLE_MODE, DISABLE_NEWLINE_AUTO_RETURN,
    ENABLE_EXTENDED_FLAGS, ENABLE_QUICK_EDIT_MODE, ENABLE_VIRTUAL_TERMINAL_PROCESSING,
    STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
};

const LOG_FILE_NAME: &str = "cs2-external-esp.log";

static LOGGER_INITIALIZED: AtomicBool = AtomicBool::new(false);
static CONSOLE_FREED: AtomicBool = AtomicBool::new(false);
static SAVED_CONSOLE: OnceLock<SavedConsoleState> = OnceLock::new();

struct SavedConsoleState {
    output_cp: u32,
    output_mode: Option<CONSOLE_MODE>,
    input_mode: Option<CONSOLE_MODE>,
}

/// Restores console code page and input/output modes when dropped (if still attached).
pub struct ConsoleRestoreGuard;

impl Drop for ConsoleRestoreGuard {
    fn drop(&mut self) {
        restore_console();
    }
}

fn default_log_path() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join(LOG_FILE_NAME)))
        .unwrap_or_else(|| PathBuf::from(LOG_FILE_NAME))
}

pub fn init() {
    if LOGGER_INITIALIZED.swap(true, Ordering::AcqRel) {
        return;
    }

    let mut ansi_ok = false;

    unsafe {
        let prev_output_cp = GetConsoleOutputCP();
        let mut prev_output_mode = None;
        let mut prev_input_mode = None;

        let _ = SetConsoleOutputCP(65001);
        let _ = SetConsoleTitleA(PCSTR(c"cs2-external-esp | rust".as_ptr().cast()));

        if let Ok(handle) = GetStdHandle(STD_OUTPUT_HANDLE) {
            if !handle.is_invalid() && !handle.0.is_null() {
                let mut mode = CONSOLE_MODE(0);
                if GetConsoleMode(handle, &mut mode).is_ok() {
                    prev_output_mode = Some(mode);
                    let new_mode = CONSOLE_MODE(
                        (mode.0 | ENABLE_VIRTUAL_TERMINAL_PROCESSING.0)
                            & !DISABLE_NEWLINE_AUTO_RETURN.0,
                    );
                    if SetConsoleMode(handle, new_mode).is_ok() {
                        ansi_ok = true;
                    }
                }
            }
        }

        if let Ok(in_handle) = GetStdHandle(STD_INPUT_HANDLE) {
            if !in_handle.is_invalid() && !in_handle.0.is_null() {
                let mut in_mode = CONSOLE_MODE(0);
                if GetConsoleMode(in_handle, &mut in_mode).is_ok() {
                    prev_input_mode = Some(in_mode);
                    let new_in_mode = CONSOLE_MODE(
                        (in_mode.0 & !ENABLE_QUICK_EDIT_MODE.0) | ENABLE_EXTENDED_FLAGS.0,
                    );
                    let _ = SetConsoleMode(in_handle, new_in_mode);
                }
            }
        }

        let _ = SAVED_CONSOLE.set(SavedConsoleState {
            output_cp: prev_output_cp,
            output_mode: prev_output_mode,
            input_mode: prev_input_mode,
        });
    }

    let default_level = "debug";
    let filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(default_level));

    let stdout_layer = fmt::layer().with_ansi(ansi_ok).with_target(false);

    let log_file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(default_log_path())
        .ok();

    let file_layer = log_file.map(|file| {
        fmt::layer()
            .with_ansi(false)
            .with_target(true)
            .with_writer(Mutex::new(file))
    });

    let _ = tracing_subscriber::registry()
        .with(filter)
        .with(stdout_layer)
        .with(file_layer)
        .try_init();
}

pub fn restore_console() {
    if is_console_freed() {
        return;
    }
    let Some(saved) = SAVED_CONSOLE.get() else {
        return;
    };
    unsafe {
        if saved.output_cp != 0 {
            let _ = SetConsoleOutputCP(saved.output_cp);
        }
        if let Some(out_mode) = saved.output_mode {
            if let Ok(handle) = GetStdHandle(STD_OUTPUT_HANDLE) {
                if !handle.is_invalid() && !handle.0.is_null() {
                    let _ = SetConsoleMode(handle, out_mode);
                }
            }
        }
        if let Some(in_mode) = saved.input_mode {
            if let Ok(in_handle) = GetStdHandle(STD_INPUT_HANDLE) {
                if !in_handle.is_invalid() && !in_handle.0.is_null() {
                    let _ = SetConsoleMode(in_handle, in_mode);
                }
            }
        }
    }
}

pub fn free_console() {
    if CONSOLE_FREED.load(Ordering::Acquire) {
        return;
    }
    unsafe {
        if FreeConsole().is_ok() {
            CONSOLE_FREED.store(true, Ordering::Release);
        }
    }
}

pub fn is_console_freed() -> bool {
    CONSOLE_FREED.load(Ordering::Acquire)
}

/// Returns `true` when the process has an attached interactive console stdin.
pub fn has_interactive_console() -> bool {
    if is_console_freed() {
        return false;
    }
    unsafe {
        let Ok(in_handle) = GetStdHandle(STD_INPUT_HANDLE) else {
            return false;
        };
        if in_handle.is_invalid() || in_handle.0.is_null() {
            return false;
        }
        let mut mode = CONSOLE_MODE(0);
        GetConsoleMode(in_handle, &mut mode).is_ok()
    }
}
