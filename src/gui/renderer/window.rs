use std::cell::RefCell;
use std::mem::size_of;

use tracing::{debug, error, warn};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::DwmExtendFrameIntoClientArea;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect,
    GetForegroundWindow, GetSystemMetrics, GetWindowLongPtrW, GetWindowRect, PeekMessageW,
    RegisterClassExW, SetForegroundWindow, SetLayeredWindowAttributes, SetWindowDisplayAffinity,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, TranslateMessage, UnregisterClassW, GWL_EXSTYLE,
    HWND_TOPMOST, LWA_ALPHA, MSG, PM_REMOVE, SC_KEYMENU, SIZE_MINIMIZED, SM_CXSCREEN, SM_CYSCREEN,
    SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, SW_SHOW, WDA_EXCLUDEFROMCAPTURE, WDA_MONITOR,
    WDA_NONE, WM_CLOSE, WM_DESTROY, WM_QUIT, WM_SIZE, WM_SYSCOMMAND, WNDCLASSEXW, WS_EX_LAYERED,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP, WS_VISIBLE,
};

use crate::gui::renderer::win32_input::Win32Input;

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
}

thread_local! {
    static WINDOW_STATE: RefCell<Option<WindowSharedState>> = const { RefCell::new(None) };
}

pub struct OverlayWindow {
    pub hwnd: HWND,
    pub hinstance: HINSTANCE,
    class_name: Vec<u16>,
    pub width: u32,
    pub height: u32,
}

impl OverlayWindow {
    pub fn spawn() -> anyhow::Result<Self> {
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }

        let hinstance: HINSTANCE = unsafe { GetModuleHandleW(None)? }.into();
        let class_name: Vec<u16> = "cs2_overlay_rs\0".encode_utf16().collect();
        let title_name: Vec<u16> = "Overlay\0".encode_utf16().collect();

        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: Default::default(),
            lpfnWndProc: Some(window_procedure),
            hInstance: hinstance,
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };

        let atom = unsafe { RegisterClassExW(&wc) };
        if atom == 0 {
            anyhow::bail!("RegisterClassExW failed");
        }

        let width = unsafe { GetSystemMetrics(SM_CXSCREEN) }.max(1) as u32;
        let height = unsafe { GetSystemMetrics(SM_CYSCREEN) }.max(1) as u32;

        WINDOW_STATE.with(|slot| {
            *slot.borrow_mut() = Some(WindowSharedState {
                input: Win32Input::new(width, height, 1.0),
                should_run: true,
                pending_resize: None,
            });
        });

        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_TOOLWINDOW,
                PCWSTR(class_name.as_ptr()),
                PCWSTR(title_name.as_ptr()),
                WS_POPUP | WS_VISIBLE,
                0,
                0,
                width as i32,
                height as i32,
                None,
                None,
                Some(hinstance),
                None,
            )?
        };

        unsafe {
            SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)?;
            let margins = MARGINS {
                cxLeftWidth: -1,
                cxRightWidth: -1,
                cyTopHeight: -1,
                cyBottomHeight: -1,
            };
            let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
            let _ = ShowWindow(hwnd, SW_SHOW);
        }

        debug!("Overlay window created ({}x{})", width, height);

        Ok(Self {
            hwnd,
            hinstance,
            class_name,
            width,
            height,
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
            let st = borrow.as_mut().expect("WINDOW_STATE initialized");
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
        unsafe {
            let mut style = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            style |= WS_EX_LAYERED.0 as isize;
            if clickthrough {
                style |= WS_EX_TRANSPARENT.0 as isize;
            } else {
                style &= !(WS_EX_TRANSPARENT.0 as isize);
            }
            SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, style);
        }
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

    pub fn is_foreground_game_or_self(&self, game_hwnd: HWND) -> bool {
        let fg = unsafe { GetForegroundWindow() };
        fg == self.hwnd || fg == game_hwnd
    }

    pub fn sync_to_game_rect(&mut self, game_hwnd: HWND, last_rect: &mut RECT) -> bool {
        let mut win_rect = RECT::default();
        if unsafe { GetWindowRect(game_hwnd, &mut win_rect) }.is_err() {
            return false;
        }
        if win_rect == *last_rect {
            return true;
        }

        let mut client_rect = RECT::default();
        if unsafe { GetClientRect(game_hwnd, &mut client_rect) }.is_err() {
            return false;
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
            if !windows::Win32::Graphics::Gdi::ClientToScreen(game_hwnd, &mut top_left).as_bool()
                || !windows::Win32::Graphics::Gdi::ClientToScreen(game_hwnd, &mut bottom_right)
                    .as_bool()
            {
                return false;
            }
        }

        let w = (bottom_right.x - top_left.x).max(1);
        let h = (bottom_right.y - top_left.y).max(1);

        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                top_left.x,
                top_left.y,
                w,
                h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }

        *last_rect = win_rect;
        true
    }
}

impl Drop for OverlayWindow {
    fn drop(&mut self) {
        unsafe {
            if !self.hwnd.0.is_null() {
                let _ = DestroyWindow(self.hwnd);
            }
            let _ = UnregisterClassW(PCWSTR(self.class_name.as_ptr()), Some(self.hinstance));
        }
        WINDOW_STATE.with(|slot| {
            *slot.borrow_mut() = None;
        });
    }
}

unsafe extern "system" fn window_procedure(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let handled = WINDOW_STATE.with(|slot| {
        if let Some(st) = slot.borrow_mut().as_mut() {
            st.input.handle_message(msg, wparam, lparam)
        } else {
            false
        }
    });

    if handled {
        return LRESULT(0);
    }

    match msg {
        WM_SYSCOMMAND => {
            if (wparam.0 & 0xFFF0) == SC_KEYMENU as usize {
                return LRESULT(0);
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
        WM_DESTROY => {
            warn!("Overlay WM_DESTROY received");
            return LRESULT(0);
        }
        _ => {}
    }

    DefWindowProcW(hwnd, msg, wparam, lparam)
}
