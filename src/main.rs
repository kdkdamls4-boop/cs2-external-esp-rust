// External CS2 overlay rewritten in Rust.
// Non-commercial fork licensed under CC BY-NC 4.0.
// Original C++ project: https://github.com/IMXNOOBX/cs2-external-esp (© IMXNOOBX and contributors).

#[cfg(not(windows))]
fn main() -> std::process::ExitCode {
    eprintln!(
        "cs2-external-esp is a Windows-only overlay application. \
         Build for Windows with: cargo build --release --target x86_64-pc-windows-msvc"
    );
    std::process::ExitCode::FAILURE
}

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    win_main::run()
}

#[cfg(windows)]
mod win_main {
    use std::backtrace::Backtrace;
    use std::cell::Cell;
    use std::fs::OpenOptions;
    use std::io::{self, BufRead, Write};
    use std::os::windows::ffi::OsStrExt;
    use std::path::PathBuf;
    use std::process::ExitCode;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::OnceLock;
    use std::time::{SystemTime, UNIX_EPOCH};

    use tracing::{error, info, warn};
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, WriteFile, FILE_APPEND_DATA, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_DELETE,
        FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_ALWAYS,
    };
    use windows::Win32::System::Diagnostics::Debug::{
        SetUnhandledExceptionFilter, EXCEPTION_POINTERS,
    };
    use windows::Win32::System::Threading::{
        CreateMutexW, GetCurrentProcess, SetPriorityClass, ABOVE_NORMAL_PRIORITY_CLASS,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MB_TOPMOST,
    };

    use cs2_external_esp::config::{default_config_path, ConfigStore};
    use cs2_external_esp::core::engine::Engine;
    use cs2_external_esp::gui::renderer::Renderer;
    use cs2_external_esp::{logger, updater};

    const CRASHLOG_FILE_NAME: &str = "crashlog.txt";
    const SINGLE_INSTANCE_MUTEX_NAME: &str = "Local\\cs2_external_esp_rust_mutex";

    static CRASHLOG_PATH: OnceLock<PathBuf> = OnceLock::new();
    static CRASHLOG_PATH_W: OnceLock<Vec<u16>> = OnceLock::new();
    static LOGGER_READY: AtomicBool = AtomicBool::new(false);

    thread_local! {
        static IN_PANIC: Cell<bool> = const { Cell::new(false) };
    }

    struct PanicGuard;

    impl PanicGuard {
        fn enter() -> Option<Self> {
            IN_PANIC.with(|flag| if flag.replace(true) { None } else { Some(Self) })
        }
    }

    impl Drop for PanicGuard {
        fn drop(&mut self) {
            IN_PANIC.with(|flag| flag.set(false));
        }
    }

    struct SingleInstanceGuard(HANDLE);

    impl SingleInstanceGuard {
        fn acquire() -> windows::core::Result<Option<Self>> {
            let name_w: Vec<u16> = SINGLE_INSTANCE_MUTEX_NAME
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let handle = unsafe { CreateMutexW(None, false, PCWSTR(name_w.as_ptr())) }?;
            if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
                unsafe {
                    let _ = CloseHandle(handle);
                }
                return Ok(None);
            }
            Ok(Some(Self(handle)))
        }
    }

    impl Drop for SingleInstanceGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }

    fn resolve_crashlog_path() -> PathBuf {
        std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| dir.join(CRASHLOG_FILE_NAME)))
            .unwrap_or_else(|| PathBuf::from(CRASHLOG_FILE_NAME))
    }

    fn write_bytes(buf: &mut [u8], pos: &mut usize, bytes: &[u8]) {
        let avail = buf.len().saturating_sub(*pos);
        let len = bytes.len().min(avail);
        buf[*pos..*pos + len].copy_from_slice(&bytes[..len]);
        *pos += len;
    }

    fn write_hex(buf: &mut [u8], pos: &mut usize, mut value: u64, min_digits: usize) {
        const HEX: &[u8; 16] = b"0123456789ABCDEF";
        let mut tmp = [0u8; 16];
        let mut digits = 0usize;
        while value != 0 || digits < min_digits {
            tmp[digits] = HEX[(value & 0xF) as usize];
            value >>= 4;
            digits += 1;
            if digits == tmp.len() {
                break;
            }
        }
        while digits > 0 {
            digits -= 1;
            write_bytes(buf, pos, &tmp[digits..digits + 1]);
        }
    }

    /// Allocation-free, lock-free Windows SEH filter writing directly via Win32 file APIs.
    unsafe extern "system" fn unhandled_exception_filter(info: *const EXCEPTION_POINTERS) -> i32 {
        if !info.is_null() {
            let record = (*info).ExceptionRecord;
            if !record.is_null() {
                let code = (*record).ExceptionCode.0 as u32 as u64;
                let addr = (*record).ExceptionAddress as usize as u64;

                let mut buf = [0u8; 256];
                let mut pos = 0usize;
                write_bytes(&mut buf, &mut pos, b"Unhandled Windows exception: code=0x");
                write_hex(&mut buf, &mut pos, code, 8);
                write_bytes(&mut buf, &mut pos, b", address=0x");
                write_hex(&mut buf, &mut pos, addr, 1);
                write_bytes(&mut buf, &mut pos, b"\r\n");

                if let Some(path_w) = CRASHLOG_PATH_W.get() {
                    if let Ok(file) = CreateFileW(
                        PCWSTR(path_w.as_ptr()),
                        FILE_APPEND_DATA.0,
                        FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                        None,
                        OPEN_ALWAYS,
                        FILE_ATTRIBUTE_NORMAL,
                        None,
                    ) {
                        if !file.is_invalid() {
                            let mut written = 0u32;
                            let _ = WriteFile(file, Some(&buf[..pos]), Some(&mut written), None);
                            let _ = CloseHandle(file);
                        }
                    }
                }
            }
        }
        0 // EXCEPTION_CONTINUE_SEARCH
    }

    fn setup_crash_handlers() {
        let path = resolve_crashlog_path();
        let path_w: Vec<u16> = path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let _ = CRASHLOG_PATH.set(path);
        let _ = CRASHLOG_PATH_W.set(path_w);

        std::panic::set_hook(Box::new(|panic_info| {
            let Some(_panic_guard) = PanicGuard::enter() else {
                return;
            };

            let ts = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let thread = std::thread::current();
            let thread_name = thread.name().unwrap_or("<unnamed>");
            let bt = Backtrace::force_capture();
            let msg = format!(
                "=== Panic (ts={ts}, version={}, thread={thread_name}) ===\n{panic_info}\n\nBacktrace:\n{bt}\n",
                env!("CARGO_PKG_VERSION"),
            );

            let log_path = CRASHLOG_PATH
                .get()
                .cloned()
                .unwrap_or_else(|| PathBuf::from(CRASHLOG_FILE_NAME));
            if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&log_path) {
                let _ = file.write_all(msg.as_bytes());
            }

            if LOGGER_READY.load(Ordering::Acquire) {
                error!("{msg}");
            }

            if logger::is_console_freed() {
                let title_w: Vec<u16> = "cs2-external-esp | Crash"
                    .encode_utf16()
                    .chain(std::iter::once(0))
                    .collect();
                let body = format!(
                    "The application encountered a fatal error.\nDetails were written to:\n{}",
                    log_path.display()
                );
                let body_w: Vec<u16> = body.encode_utf16().chain(std::iter::once(0)).collect();
                unsafe {
                    MessageBoxW(
                        None,
                        PCWSTR(body_w.as_ptr()),
                        PCWSTR(title_w.as_ptr()),
                        MB_ICONERROR | MB_OK | MB_TOPMOST | MB_SETFOREGROUND,
                    );
                }
            }
        }));

        unsafe {
            SetUnhandledExceptionFilter(Some(unhandled_exception_filter));
        }
    }

    fn wait_for_enter_if_console() {
        if !logger::has_interactive_console() {
            return;
        }
        let mut line = String::new();
        let _ = io::stdin().lock().read_line(&mut line);
    }

    pub fn run() -> ExitCode {
        setup_crash_handlers();

        let _instance_guard = match SingleInstanceGuard::acquire() {
            Ok(Some(guard)) => guard,
            Ok(None) => {
                eprintln!("Another instance of cs2-external-esp is already running.");
                wait_for_enter_if_console();
                return ExitCode::FAILURE;
            }
            Err(err) => {
                eprintln!("Failed to acquire single-instance mutex: {err}");
                wait_for_enter_if_console();
                return ExitCode::FAILURE;
            }
        };

        logger::init();
        let _console_restore = logger::ConsoleRestoreGuard;
        LOGGER_READY.store(true, Ordering::Release);

        info!("Welcome to cs2-external-esp (Rust fork)!");

        unsafe {
            if SetPriorityClass(GetCurrentProcess(), ABOVE_NORMAL_PRIORITY_CLASS).is_err() {
                warn!("Could not set application process priority to ABOVE_NORMAL");
            }
        }

        let updater_rx = updater::spawn_status_check();
        let config = ConfigStore::load_or_create(default_config_path());

        let mut engine = match Engine::init(config.clone()) {
            Ok(engine) => engine,
            Err(err) => {
                error!("Engine failed to initialize: {err}");
                wait_for_enter_if_console();
                return ExitCode::FAILURE;
            }
        };

        let mut renderer = match Renderer::init(config.clone(), &engine, updater_rx) {
            Ok(renderer) => renderer,
            Err(err) => {
                error!("Renderer failed to initialize: {err}");
                engine.stop();
                wait_for_enter_if_console();
                return ExitCode::FAILURE;
            }
        };

        info!(
            "Everything setup and ready — make sure CS2 is in Windowed / Fullscreen Windowed mode!"
        );

        let mut exit_code = ExitCode::SUCCESS;
        if let Err(err) = renderer.run(&engine) {
            error!("Renderer loop exited with error: {err}");
            exit_code = ExitCode::FAILURE;
        }

        engine.stop();
        config.flush();
        if let Err(err) = config.save() {
            warn!("Failed to save configuration on exit: {err}");
        }

        info!("Thats it, im done, hope you had a great time!");
        if exit_code != ExitCode::SUCCESS {
            wait_for_enter_if_console();
        }
        exit_code
    }
}
