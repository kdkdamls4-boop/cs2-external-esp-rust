use std::sync::atomic::{AtomicBool, Ordering};

use tracing_subscriber::EnvFilter;
use windows::core::PCSTR;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Console::{
    FreeConsole, GetConsoleMode, GetConsoleWindow, GetStdHandle, SetConsoleMode,
    SetConsoleOutputCP, SetConsoleTitleA, CONSOLE_MODE, DISABLE_NEWLINE_AUTO_RETURN,
    ENABLE_QUICK_EDIT_MODE, ENABLE_VIRTUAL_TERMINAL_PROCESSING, STD_OUTPUT_HANDLE,
};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};

static CONSOLE_FREED: AtomicBool = AtomicBool::new(false);

pub fn init() {
    unsafe {
        let _ = SetConsoleOutputCP(65001);
        let _ = SetConsoleTitleA(PCSTR(b"cs2-external-esp | rust\0".as_ptr()));

        if let Ok(handle) = GetStdHandle(STD_OUTPUT_HANDLE) {
            if !handle.is_invalid() {
                let mut mode = CONSOLE_MODE(0);
                if GetConsoleMode(handle, &mut mode).is_ok() {
                    mode |= ENABLE_VIRTUAL_TERMINAL_PROCESSING | DISABLE_NEWLINE_AUTO_RETURN;
                    mode &= !ENABLE_QUICK_EDIT_MODE;
                    let _ = SetConsoleMode(handle, mode);
                }
            }
        }
    }

    let default_level = if cfg!(debug_assertions) {
        "debug"
    } else {
        "info"
    };
    let filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(default_level));

    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(true)
        .with_target(false)
        .try_init();
}

pub fn free_console() {
    if CONSOLE_FREED.swap(true, Ordering::AcqRel) {
        return;
    }
    unsafe {
        let console = GetConsoleWindow();
        if !console.0.is_null() {
            let _ = FreeConsole();
            let _ = PostMessageW(console, WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}
