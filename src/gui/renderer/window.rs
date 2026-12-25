use std::cell::RefCell;
use std::mem::size_of;
use std::time::{Duration, Instant};

use egui::CursorIcon;
use tracing::{debug, error, warn};
use windows::core::{Error as WinError, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::DwmExtendFrameIntoClientArea;
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::HiDpi::{
    GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetAncestor, GetClientRect,
    GetForegroundWindow, GetSystemMetrics, GetWindowLongPtrW, GetWindowThreadProcessId, IsIconic,
    LoadCursorW, PeekMessageW, RegisterClassExW, SetCursor, SetForegroundWindow,
    SetLayeredWindowAttributes, SetWindowDisplayAffinity, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, TranslateMessage, UnregisterClassW, GA_ROOTOWNER, GWL_EXSTYLE, HCURSOR, HTCLIENT,
    HWND_TOPMOST, IDC_ARROW, IDC_CROSS, IDC_HAND, IDC_IBEAM, IDC_NO, IDC_SIZEALL, IDC_SIZENESW,
    IDC_SIZENS, IDC_SIZENWSE, IDC_SIZEWE, IDC_WAIT, LWA_ALPHA, MSG, PM_REMOVE, SC_KEYMENU,
    SIZE_MINIMIZED, SM_CXSCREEN, SM_CYSCREEN, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SWP_NOZORDER, SW_HIDE, SW_SHOW, WDA_EXCLUDEFROMCAPTURE, WDA_MONITOR, WDA_NONE,
    WM_CLOSE, WM_DESTROY, WM_DPICHANGED, WM_QUIT, WM_SETCURSOR, WM_SIZE, WM_SYSCOMMAND,
    WM_XBUTTONDOWN, WM_XBUTTONUP, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};

use crate::gui::renderer::win32_input::{CaptureAction, Win32Input};

const NULL_FG_DEBOUNCE: Duration = Duration::from_millis(150);

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum WindowAffinity {
    Disabled,
    Black,
    Invisible,
}

struct WindowSharedState {
    input: Win32Input,
    should_run: bool,
    pending_resize: Option<(u32, u32)>,
    cursor: CursorIcon,
}

thread_local! {
    static WINDOW_STATE: RefCell<Option<WindowSharedState>> = const { RefCell::new(None) };
}

struct SpawnCleanup<'a> {
    hinstance: HINSTANCE,
    class_name: &'a [u16],
    active: bool,
}

impl Drop for SpawnCleanup<'_> {
    fn drop(&mut self) {
        if self.active {
            unsafe {
                let _ = UnregisterClassW(PCWSTR(self.class_name.as_ptr()), self.hinstance);
            }
            WINDOW_STATE.with(|slot| {
                *slot.borrow_mut() = None;
            });
        }
    }
}

pub struct OverlayWindow {
    pub hwnd: HWND,
    pub hinstance: HINSTANCE,
    class_name: Vec<u16>,
    pub width: u32,
    pub height: u32,
    last_fg_ok: bool,
    null_fg_since: Option<Instant>,
}

impl OverlayWindow {
    pub fn spawn() -> anyhow::Result<Self> {
        Self::spawn_for_game(None)
    }

    pub fn spawn_for_game(game_hwnd: Option<HWND>) -> anyhow::Result<Self> {
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }

        let hinstance: HINSTANCE = unsafe { GetModuleHandleW(None)? }.into();
        let class_name: Vec<u16> = "cs2_overlay_rs\0".encode_utf16().collect();
        let title_name: Vec<u16> = "Overlay\0".encode_utf16().collect();

        let default_cursor = unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default();
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: Default::default(),
            lpfnWndProc: Some(window_procedure),
            hInstance: hinstance,
            hCursor: default_cursor,
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };

        let atom = unsafe { RegisterClassExW(&wc) };
        if atom == 0 {
            let err = WinError::from_win32();
            anyhow::bail!("RegisterClassExW failed: {err}");
        }

        let mut cleanup = SpawnCleanup {
            hinstance,
            class_name: &class_name,
            active: true,
        };

        let (x, y, width, height) = game_hwnd
            .and_then(client_screen_rect)
            .map(|r| {
                (
                    r.left,
                    r.top,
                    (r.right - r.left).max(1) as u32,
                    (r.bottom - r.top).max(1) as u32,
                )
            })
            .unwrap_or_else(|| {
                let w = unsafe { GetSystemMetrics(SM_CXSCREEN) }.max(1) as u32;
                let h = unsafe { GetSystemMetrics(SM_CYSCREEN) }.max(1) as u32;
                (0, 0, w, h)
            });

        WINDOW_STATE.with(|slot| {
            *slot.borrow_mut() = Some(WindowSharedState {
                input: Win32Input::new(width, height, 1.0),
                should_run: true,
                pending_resize: None,
                cursor: CursorIcon::Default,
            });
        });

        // Omit WS_VISIBLE so the window isn't flashed before DWM alpha margins and first render.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_TOOLWINDOW,
                PCWSTR(class_name.as_ptr()),
                PCWSTR(title_name.as_ptr()),
                WS_POPUP,
                x,
                y,
                width as i32,
                height as i32,
                None,
                None,
                hinstance,
                None,
            )?
        };

        let dpi_scale = dpi_scale_for_hwnd(hwnd);
        WINDOW_STATE.with(|slot| {
            if let Some(st) = slot.borrow_mut().as_mut() {
                st.input.set_pixels_per_point(dpi_scale);
            }
        });

        unsafe {
            if let Err(err) = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA) {
                let _ = DestroyWindow(hwnd);
                return Err(err.into());
            }
            let margins = MARGINS {
                cxLeftWidth: -1,
                cxRightWidth: -1,
                cyTopHeight: -1,
                cyBottomHeight: -1,
            };
            if let Err(err) = DwmExtendFrameIntoClientArea(hwnd, &margins) {
                warn!("DwmExtendFrameIntoClientArea failed: {err}");
            }
        }

        cleanup.active = false;
        drop(cleanup);
        debug!(
            "Overlay window created at ({x}, {y}) size ({width}x{height}), dpi_scale={dpi_scale:.2}"
        );

        Ok(Self {
            hwnd,
            hinstance,
            class_name,
            width,
            height,
            last_fg_ok: false,
            null_fg_since: None,
        })
    }

    pub fn poll_messages(&mut self) -> (bool, Option<(u32, u32)>, egui::RawInput) {
        let mut msg = MSG::default();
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
                if msg.message == WM_QUIT {
                    WINDOW_STATE.with(|slot| {
                        if let Some(st) = slot.borrow_mut().as_mut() {
                            st.should_run = false;
                        }
                    });
                }
            }
        }

        WINDOW_STATE.with(|slot| {
            let mut borrow = slot.borrow_mut();
            let Some(st) = borrow.as_mut() else {
                return (false, None, egui::RawInput::default());
            };
            let resize = st.pending_resize.take();
            if let Some((w, h)) = resize {
                self.width = w;
                self.height = h;
                st.input.set_size(w, h);
            }
            (st.should_run, resize, st.input.take_raw_input())
        })
    }

    pub fn set_clickthrough(&self, clickthrough: bool) {
        if clickthrough {
            self.release_input_capture();
        }
        unsafe {
            let mut style = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            style |= WS_EX_LAYERED.0 as isize;
            if clickthrough {
                style |= WS_EX_TRANSPARENT.0 as isize;
            } else {
                style &= !(WS_EX_TRANSPARENT.0 as isize);
            }
            SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, style);
            let _ = SetWindowPos(
                self.hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
    }

    pub fn release_input_capture(&self) {
        let had_buttons = WINDOW_STATE.with(|slot| {
            if let Some(st) = slot.borrow_mut().as_mut() {
                st.input.reset_input_on_close()
            } else {
                false
            }
        });
        if had_buttons {
            unsafe {
                let _ = ReleaseCapture();
            }
        }
    }

    pub fn reset_cursor(&self) {
        WINDOW_STATE.with(|slot| {
            if let Some(st) = slot.borrow_mut().as_mut() {
                st.cursor = CursorIcon::Default;
            }
        });
    }

    pub fn set_cursor_icon(&self, icon: CursorIcon, interactive: bool) {
        let target = if interactive {
            icon
        } else {
            CursorIcon::Default
        };
        let changed = WINDOW_STATE.with(|slot| {
            if let Some(st) = slot.borrow_mut().as_mut() {
                if st.cursor != target {
                    st.cursor = target;
                    return true;
                }
            }
            false
        });
        if changed && interactive {
            apply_cursor(target);
        }
    }

    pub fn ensure_topmost(&self) {
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }

    pub fn set_input_focused(&self, focused: bool) {
        WINDOW_STATE.with(|slot| {
            if let Some(st) = slot.borrow_mut().as_mut() {
                st.input.set_focused(focused);
            }
        });
    }

    pub fn set_affinity(&self, affinity: WindowAffinity) -> bool {
        let mode = match affinity {
            WindowAffinity::Disabled => WDA_NONE,
            WindowAffinity::Black => WDA_MONITOR,
            WindowAffinity::Invisible => WDA_EXCLUDEFROMCAPTURE,
        };
        let ok = unsafe { SetWindowDisplayAffinity(self.hwnd, mode) }.is_ok();
        if !ok {
            error!("Failed to set WindowAffinity({:?})", affinity);
        } else {
            debug!("WindowAffinity set to {:?}", affinity);
        }
        ok
    }

    pub fn focus(&self) {
        unsafe {
            let _ = SetForegroundWindow(self.hwnd);
        }
    }

    pub fn set_visible(&self, visible: bool) {
        unsafe {
            let _ = ShowWindow(self.hwnd, if visible { SW_SHOW } else { SW_HIDE });
        }
    }

    pub fn is_foreground_game_or_self(&mut self, game_hwnd: HWND) -> bool {
        let fg = unsafe { GetForegroundWindow() };
        if fg.0.is_null() {
            // Avoid 1-frame overlay flicker during Alt+Tab / transient desktop switches.
            let since = self.null_fg_since.get_or_insert_with(Instant::now);
            if since.elapsed() < NULL_FG_DEBOUNCE {
                return self.last_fg_ok;
            }
            self.last_fg_ok = false;
            return false;
        }
        self.null_fg_since = None;

        let ok = if fg == self.hwnd || fg == game_hwnd {
            true
        } else {
            let root = unsafe { GetAncestor(fg, GA_ROOTOWNER) };
            if root == self.hwnd || root == game_hwnd {
                true
            } else {
                let mut fg_pid = 0u32;
                let mut game_pid = 0u32;
                unsafe {
                    GetWindowThreadProcessId(fg, Some(&mut fg_pid));
                    GetWindowThreadProcessId(game_hwnd, Some(&mut game_pid));
                }
                game_pid != 0 && fg_pid == game_pid
            }
        };

        self.last_fg_ok = ok;
        ok
    }

    pub fn sync_to_game_rect(&mut self, game_hwnd: HWND, last_client_rect: &mut RECT) -> bool {
        let Some(screen_client) = client_screen_rect(game_hwnd) else {
            return false;
        };

        if screen_client == *last_client_rect {
            return true;
        }

        let w = screen_client.right - screen_client.left;
        let h = screen_client.bottom - screen_client.top;
        if w <= 0 || h <= 0 {
            return false;
        }

        // Do NOT pass SWP_SHOWWINDOW — otherwise moving/resizing the game overrides panic hide.
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                screen_client.left,
                screen_client.top,
                w,
                h,
                SWP_NOACTIVATE,
            );
        }

        let dpi_scale = dpi_scale_for_hwnd(self.hwnd);
        WINDOW_STATE.with(|slot| {
            if let Some(st) = slot.borrow_mut().as_mut() {
                st.input.set_pixels_per_point(dpi_scale);
            }
        });

        *last_client_rect = screen_client;
        true
    }
}

impl Drop for OverlayWindow {
    fn drop(&mut self) {
        unsafe {
            if !self.hwnd.0.is_null() {
                let _ = DestroyWindow(self.hwnd);
            }
            let _ = UnregisterClassW(PCWSTR(self.class_name.as_ptr()), self.hinstance);
        }
        WINDOW_STATE.with(|slot| {
            *slot.borrow_mut() = None;
        });
    }
}

pub fn client_screen_rect(game_hwnd: HWND) -> Option<RECT> {
    if unsafe { IsIconic(game_hwnd) }.as_bool() {
        return None;
    }

    let mut client_rect = RECT::default();
    if unsafe { GetClientRect(game_hwnd, &mut client_rect) }.is_err() {
        return None;
    }

    let mut top_left = POINT {
        x: client_rect.left,
        y: client_rect.top,
    };
    let mut bottom_right = POINT {
        x: client_rect.right,
        y: client_rect.bottom,
    };
    unsafe {
        if !ClientToScreen(game_hwnd, &mut top_left).as_bool()
            || !ClientToScreen(game_hwnd, &mut bottom_right).as_bool()
        {
            return None;
        }
    }

    if bottom_right.x <= top_left.x || bottom_right.y <= top_left.y {
        return None;
    }

    Some(RECT {
        left: top_left.x,
        top: top_left.y,
        right: bottom_right.x,
        bottom: bottom_right.y,
    })
}

unsafe extern "system" fn window_procedure(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let (handled, capture_action) = WINDOW_STATE.with(|slot| {
        if let Some(st) = slot.borrow_mut().as_mut() {
            st.input.handle_message(hwnd, msg, wparam, lparam)
        } else {
            (false, CaptureAction::None)
        }
    });

    // Execute capture changes after releasing `WINDOW_STATE`'s RefCell borrow,
    // because Win32 synchronously dispatches `WM_CAPTURECHANGED`.
    match capture_action {
        CaptureAction::None => {}
        CaptureAction::Set => unsafe {
            let _ = SetCapture(hwnd);
        },
        CaptureAction::Release => unsafe {
            let _ = ReleaseCapture();
        },
    }

    if handled {
        if msg == WM_XBUTTONDOWN || msg == WM_XBUTTONUP {
            return LRESULT(1);
        }
        return LRESULT(0);
    }

    match msg {
        WM_SYSCOMMAND => {
            if (wparam.0 & 0xFFF0) == SC_KEYMENU as usize {
                return LRESULT(0);
            }
        }
        WM_SETCURSOR => {
            if (lparam.0 & 0xFFFF) as u32 == HTCLIENT {
                let icon = WINDOW_STATE.with(|slot| {
                    slot.borrow()
                        .as_ref()
                        .map(|st| st.cursor)
                        .unwrap_or(CursorIcon::Default)
                });
                apply_cursor(icon);
                return LRESULT(1);
            }
        }
        WM_CLOSE => {
            WINDOW_STATE.with(|slot| {
                if let Some(st) = slot.borrow_mut().as_mut() {
                    st.should_run = false;
                }
            });
            return LRESULT(0);
        }
        WM_SIZE => {
            if wparam.0 != SIZE_MINIMIZED as usize {
                let w = (lparam.0 & 0xFFFF) as u32;
                let h = ((lparam.0 >> 16) & 0xFFFF) as u32;
                if w > 0 && h > 0 {
                    WINDOW_STATE.with(|slot| {
                        if let Some(st) = slot.borrow_mut().as_mut() {
                            st.pending_resize = Some((w, h));
                        }
                    });
                }
            }
            return LRESULT(0);
        }
        WM_DPICHANGED => {
            let new_dpi = (wparam.0 & 0xFFFF) as u32;
            if new_dpi > 0 {
                let scale = (new_dpi as f32 / 96.0).clamp(0.75, 4.0);
                WINDOW_STATE.with(|slot| {
                    if let Some(st) = slot.borrow_mut().as_mut() {
                        st.input.set_pixels_per_point(scale);
                    }
                });
            }
            // Do not apply `lparam`'s suggested rect: the overlay is strictly bound
            // to the game's client rect via `sync_to_game_rect`.
            return LRESULT(0);
        }
        WM_DESTROY => {
            warn!("Overlay WM_DESTROY received");
            WINDOW_STATE.with(|slot| {
                if let Some(st) = slot.borrow_mut().as_mut() {
                    st.should_run = false;
                }
            });
            return LRESULT(0);
        }
        _ => {}
    }

    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn apply_cursor(icon: CursorIcon) {
    let cursor_id = match icon {
        CursorIcon::None => {
            unsafe {
                SetCursor(HCURSOR::default());
            }
            return;
        }
        CursorIcon::Text | CursorIcon::VerticalText => IDC_IBEAM,
        CursorIcon::PointingHand | CursorIcon::Grab | CursorIcon::Grabbing => IDC_HAND,
        CursorIcon::Crosshair | CursorIcon::Cell => IDC_CROSS,
        CursorIcon::Wait | CursorIcon::Progress => IDC_WAIT,
        CursorIcon::NotAllowed | CursorIcon::NoDrop => IDC_NO,
        CursorIcon::Move | CursorIcon::AllScroll => IDC_SIZEALL,
        CursorIcon::ResizeHorizontal
        | CursorIcon::ResizeEast
        | CursorIcon::ResizeWest
        | CursorIcon::ResizeColumn => IDC_SIZEWE,
        CursorIcon::ResizeVertical
        | CursorIcon::ResizeNorth
        | CursorIcon::ResizeSouth
        | CursorIcon::ResizeRow => IDC_SIZENS,
        CursorIcon::ResizeNwSe | CursorIcon::ResizeNorthWest | CursorIcon::ResizeSouthEast => {
            IDC_SIZENWSE
        }
        CursorIcon::ResizeNeSw | CursorIcon::ResizeNorthEast | CursorIcon::ResizeSouthWest => {
            IDC_SIZENESW
        }
        _ => IDC_ARROW,
    };

    unsafe {
        if let Ok(hcursor) = LoadCursorW(None, cursor_id) {
            SetCursor(hcursor);
        }
    }
}

fn dpi_scale_for_hwnd(hwnd: HWND) -> f32 {
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi > 0 {
        (dpi as f32 / 96.0).clamp(0.75, 4.0)
    } else {
        1.0
    }
}
