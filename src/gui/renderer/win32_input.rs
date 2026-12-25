use std::ffi::c_void;
use std::time::Instant;

use egui::{Event, Key, Modifiers, MouseWheelUnit, PointerButton, Pos2, RawInput, Rect};
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND, LPARAM, WPARAM};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VIRTUAL_KEY, VK_ADD, VK_BACK, VK_C,
    VK_CONTROL, VK_DECIMAL, VK_DELETE, VK_DIVIDE, VK_DOWN, VK_END, VK_ESCAPE, VK_F1, VK_F10,
    VK_F11, VK_F12, VK_F2, VK_F3, VK_F4, VK_F5, VK_F6, VK_F7, VK_F8, VK_F9, VK_HOME, VK_INSERT,
    VK_LEFT, VK_MENU, VK_NEXT, VK_NUMPAD0, VK_OEM_1, VK_OEM_2, VK_OEM_3, VK_OEM_4, VK_OEM_5,
    VK_OEM_6, VK_OEM_7, VK_OEM_COMMA, VK_OEM_MINUS, VK_OEM_PERIOD, VK_OEM_PLUS, VK_PRIOR,
    VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_SUBTRACT, VK_TAB, VK_UP, VK_V, VK_X,
};
use windows::Win32::UI::WindowsAndMessaging::{
    SystemParametersInfoW, SPI_GETWHEELSCROLLCHARS, SPI_GETWHEELSCROLLLINES,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WM_CAPTURECHANGED, WM_CHAR, WM_KEYDOWN, WM_KEYUP,
    WM_KILLFOCUS, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEHWHEEL,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SETFOCUS, WM_SETTINGCHANGE,
    WM_SYSCHAR, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_XBUTTONDOWN, WM_XBUTTONUP, XBUTTON1, XBUTTON2,
};

const CF_UNICODETEXT: u32 = 13;
const WHEEL_PAGESCROLL: u32 = u32::MAX;

const BTN_PRIMARY: u8 = 1 << 0;
const BTN_SECONDARY: u8 = 1 << 1;
const BTN_MIDDLE: u8 = 1 << 2;
const BTN_EXTRA1: u8 = 1 << 3;
const BTN_EXTRA2: u8 = 1 << 4;

/// Deferred Win32 mouse capture operation to execute outside `WINDOW_STATE`'s `RefCell` borrow.
/// Calling `SetCapture`/`ReleaseCapture` synchronously dispatches `WM_CAPTURECHANGED`.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum CaptureAction {
    None,
    Set,
    Release,
}

struct ClipboardGuard;

impl Drop for ClipboardGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

pub fn set_clipboard_text(hwnd: HWND, text: &str) -> bool {
    let utf16: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let byte_len = utf16.len() * std::mem::size_of::<u16>();

    unsafe {
        if OpenClipboard(hwnd).is_err() {
            return false;
        }
        let _guard = ClipboardGuard;

        if EmptyClipboard().is_err() {
            return false;
        }

        let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, byte_len) else {
            return false;
        };

        let ptr = GlobalLock(hmem) as *mut u16;
        if ptr.is_null() {
            let _ = GlobalFree(hmem);
            return false;
        }
        std::ptr::copy_nonoverlapping(utf16.as_ptr(), ptr, utf16.len());
        let _ = GlobalUnlock(hmem);

        if SetClipboardData(CF_UNICODETEXT, HANDLE(hmem.0)).is_err() {
            let _ = GlobalFree(hmem);
            return false;
        }

        // On success, the clipboard owns `hmem` — do not free it.
        true
    }
}

pub fn read_clipboard_text(hwnd: HWND) -> Option<String> {
    unsafe {
        OpenClipboard(hwnd).ok()?;
        let _guard = ClipboardGuard;

        let handle = GetClipboardData(CF_UNICODETEXT).ok()?;
        if handle.0.is_null() {
            return None;
        }

        let hmem = HGLOBAL(handle.0);
        let max_bytes = GlobalSize(hmem);
        let max_units = max_bytes / std::mem::size_of::<u16>();
        if max_units == 0 {
            return None;
        }

        let ptr = GlobalLock(hmem) as *const u16;
        if ptr.is_null() {
            return None;
        }

        let slice = std::slice::from_raw_parts(ptr, max_units);
        let len = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
        let text = String::from_utf16_lossy(&slice[..len]);

        let _ = GlobalUnlock(hmem);
        Some(text)
    }
}

pub struct Win32Input {
    events: Vec<Event>,
    start_time: Instant,
    screen_width: f32,
    screen_height: f32,
    pixels_per_point: f32,
    focused: bool,
    tracking_mouse: bool,
    held_buttons: u8,
    last_pointer_pos: Pos2,
    pending_high_surrogate: Option<u16>,
    scroll_lines: u32,
    scroll_chars: u32,
}

impl Win32Input {
    pub fn new(width: u32, height: u32, pixels_per_point: f32) -> Self {
        Self {
            events: Vec::with_capacity(32),
            start_time: Instant::now(),
            screen_width: width.max(1) as f32,
            screen_height: height.max(1) as f32,
            pixels_per_point: pixels_per_point.clamp(0.75, 4.0),
            focused: false,
            tracking_mouse: false,
            held_buttons: 0,
            last_pointer_pos: Pos2::ZERO,
            pending_high_surrogate: None,
            scroll_lines: query_scroll_lines(),
            scroll_chars: query_scroll_chars(),
        }
    }

    pub fn set_size(&mut self, width: u32, height: u32) {
        self.screen_width = width.max(1) as f32;
        self.screen_height = height.max(1) as f32;
    }

    pub fn set_pixels_per_point(&mut self, pixels_per_point: f32) {
        self.pixels_per_point = pixels_per_point.clamp(0.75, 4.0);
    }

    pub fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
    }

    pub fn reset_input_on_close(&mut self) -> bool {
        let had_buttons = self.held_buttons != 0;
        self.release_held_buttons();
        self.tracking_mouse = false;
        self.pending_high_surrogate = None;
        self.focused = false;
        had_buttons
    }

    pub fn handle_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> (bool, CaptureAction) {
        match msg {
            WM_MOUSEMOVE => {
                if !self.tracking_mouse {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    unsafe {
                        if TrackMouseEvent(&mut tme).is_ok() {
                            self.tracking_mouse = true;
                        }
                    }
                }
                let pos = self.lparam_to_pos(lparam);
                self.last_pointer_pos = pos;
                self.events.push(Event::PointerMoved(pos));
                (true, CaptureAction::None)
            }
            WM_MOUSELEAVE => {
                self.tracking_mouse = false;
                self.events.push(Event::PointerGone);
                (true, CaptureAction::None)
            }
            WM_LBUTTONDOWN | WM_LBUTTONUP => {
                let capture = self.push_mouse_button(
                    PointerButton::Primary,
                    BTN_PRIMARY,
                    msg == WM_LBUTTONDOWN,
                    lparam,
                );
                (true, capture)
            }
            WM_RBUTTONDOWN | WM_RBUTTONUP => {
                let capture = self.push_mouse_button(
                    PointerButton::Secondary,
                    BTN_SECONDARY,
                    msg == WM_RBUTTONDOWN,
                    lparam,
                );
                (true, capture)
            }
            WM_MBUTTONDOWN | WM_MBUTTONUP => {
                let capture = self.push_mouse_button(
                    PointerButton::Middle,
                    BTN_MIDDLE,
                    msg == WM_MBUTTONDOWN,
                    lparam,
                );
                (true, capture)
            }
            WM_XBUTTONDOWN | WM_XBUTTONUP => {
                let xbutton = ((wparam.0 >> 16) & 0xFFFF) as u16;
                let pressed = msg == WM_XBUTTONDOWN;
                if xbutton == XBUTTON1 {
                    let capture =
                        self.push_mouse_button(PointerButton::Extra1, BTN_EXTRA1, pressed, lparam);
                    (true, capture)
                } else if xbutton == XBUTTON2 {
                    let capture =
                        self.push_mouse_button(PointerButton::Extra2, BTN_EXTRA2, pressed, lparam);
                    (true, capture)
                } else {
                    (false, CaptureAction::None)
                }
            }
            WM_CAPTURECHANGED => {
                let new_capture = HWND(lparam.0 as *mut c_void);
                if new_capture != hwnd {
                    self.release_held_buttons();
                }
                (true, CaptureAction::None)
            }
            WM_SETFOCUS => {
                self.focused = true;
                self.events.push(Event::WindowFocused(true));
                (true, CaptureAction::None)
            }
            WM_KILLFOCUS => {
                self.focused = false;
                self.tracking_mouse = false;
                self.pending_high_surrogate = None;
                let had_buttons = self.held_buttons != 0;
                self.release_held_buttons();
                self.events.push(Event::WindowFocused(false));
                let capture = if had_buttons {
                    CaptureAction::Release
                } else {
                    CaptureAction::None
                };
                (true, capture)
            }
            WM_SETTINGCHANGE => {
                self.scroll_lines = query_scroll_lines();
                self.scroll_chars = query_scroll_chars();
                (false, CaptureAction::None)
            }
            WM_MOUSEWHEEL => {
                let delta = ((wparam.0 >> 16) as i16) as f32 / 120.0;
                let (unit, amount) = if self.scroll_lines == WHEEL_PAGESCROLL {
                    (MouseWheelUnit::Page, delta)
                } else {
                    (MouseWheelUnit::Line, delta * self.scroll_lines as f32)
                };
                self.events.push(Event::MouseWheel {
                    unit,
                    delta: egui::vec2(0.0, amount),
                    modifiers: current_modifiers(),
                });
                (true, CaptureAction::None)
            }
            WM_MOUSEHWHEEL => {
                let delta = ((wparam.0 >> 16) as i16) as f32 / 120.0;
                let (unit, amount) = if self.scroll_chars == WHEEL_PAGESCROLL {
                    (MouseWheelUnit::Page, -delta)
                } else {
                    (MouseWheelUnit::Line, -delta * self.scroll_chars as f32)
                };
                self.events.push(Event::MouseWheel {
                    unit,
                    delta: egui::vec2(amount, 0.0),
                    modifiers: current_modifiers(),
                });
                (true, CaptureAction::None)
            }
            WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP => {
                let pressed = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
                let repeat = pressed && ((lparam.0 & (1 << 30)) != 0);
                let vk = VIRTUAL_KEY(wparam.0 as u16);
                let modifiers = current_modifiers();

                if pressed && !repeat && modifiers.ctrl && !modifiers.alt {
                    match vk {
                        VK_C => {
                            self.events.push(Event::Copy);
                        }
                        VK_X => {
                            self.events.push(Event::Cut);
                        }
                        VK_V => {
                            if let Some(text) = read_clipboard_text(hwnd) {
                                if !text.is_empty() {
                                    self.events.push(Event::Paste(text));
                                }
                            }
                        }
                        _ => {}
                    }
                }

                if let Some(key) = translate_vk(vk) {
                    self.events.push(Event::Key {
                        key,
                        physical_key: Some(key),
                        pressed,
                        repeat,
                        modifiers,
                    });
                }
                (true, CaptureAction::None)
            }
            WM_CHAR => {
                let code_unit = wparam.0 as u16;
                if (0xD800..=0xDBFF).contains(&code_unit) {
                    self.pending_high_surrogate = Some(code_unit);
                } else if (0xDC00..=0xDFFF).contains(&code_unit) {
                    if let Some(high) = self.pending_high_surrogate.take() {
                        if let Some(Ok(ch)) = char::decode_utf16([high, code_unit]).next() {
                            if !ch.is_control() {
                                self.events.push(Event::Text(ch.to_string()));
                            }
                        }
                    }
                } else {
                    self.pending_high_surrogate = None;
                    if let Some(ch) = char::from_u32(code_unit as u32) {
                        if !ch.is_control() {
                            self.events.push(Event::Text(ch.to_string()));
                        }
                    }
                }
                (true, CaptureAction::None)
            }
            WM_SYSCHAR => {
                // Suppress default Alt+key system beep.
                (true, CaptureAction::None)
            }
            _ => (false, CaptureAction::None),
        }
    }

    pub fn take_raw_input(&mut self) -> RawInput {
        let screen_pts = egui::pos2(
            self.screen_width / self.pixels_per_point,
            self.screen_height / self.pixels_per_point,
        );
        let mut raw = RawInput {
            screen_rect: Some(Rect::from_min_max(Pos2::ZERO, screen_pts)),
            time: Some(self.start_time.elapsed().as_secs_f64()),
            modifiers: current_modifiers(),
            focused: self.focused,
            events: std::mem::take(&mut self.events),
            ..Default::default()
        };
        raw.viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .native_pixels_per_point = Some(self.pixels_per_point);
        raw
    }

    fn lparam_to_pos(&self, lparam: LPARAM) -> Pos2 {
        let x = ((lparam.0 & 0xFFFF) as i16) as f32 / self.pixels_per_point;
        let y = (((lparam.0 >> 16) & 0xFFFF) as i16) as f32 / self.pixels_per_point;
        egui::pos2(x, y)
    }

    fn push_mouse_button(
        &mut self,
        button: PointerButton,
        mask: u8,
        pressed: bool,
        lparam: LPARAM,
    ) -> CaptureAction {
        let pos = self.lparam_to_pos(lparam);
        self.last_pointer_pos = pos;

        let capture = if pressed {
            let prev = self.held_buttons;
            self.held_buttons |= mask;
            if prev == 0 {
                CaptureAction::Set
            } else {
                CaptureAction::None
            }
        } else {
            let prev = self.held_buttons;
            self.held_buttons &= !mask;
            if prev != 0 && self.held_buttons == 0 {
                CaptureAction::Release
            } else {
                CaptureAction::None
            }
        };

        self.events.push(Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: current_modifiers(),
        });

        capture
    }

    fn release_held_buttons(&mut self) {
        if self.held_buttons == 0 {
            return;
        }
        let buttons = [
            (BTN_PRIMARY, PointerButton::Primary),
            (BTN_SECONDARY, PointerButton::Secondary),
            (BTN_MIDDLE, PointerButton::Middle),
            (BTN_EXTRA1, PointerButton::Extra1),
            (BTN_EXTRA2, PointerButton::Extra2),
        ];
        let modifiers = current_modifiers();
        let pos = self.last_pointer_pos;
        for (mask, button) in buttons {
            if (self.held_buttons & mask) != 0 {
                self.events.push(Event::PointerButton {
                    pos,
                    button,
                    pressed: false,
                    modifiers,
                });
            }
        }
        self.held_buttons = 0;
    }
}

fn query_scroll_lines() -> u32 {
    let mut lines: u32 = 3;
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETWHEELSCROLLLINES,
            0,
            Some((&mut lines as *mut u32).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
    };
    if !ok || lines == 0 {
        3
    } else {
        lines
    }
}

fn query_scroll_chars() -> u32 {
    let mut chars: u32 = 3;
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETWHEELSCROLLCHARS,
            0,
            Some((&mut chars as *mut u32).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
    };
    if !ok || chars == 0 {
        3
    } else {
        chars
    }
}

fn current_modifiers() -> Modifiers {
    let down = |vk: VIRTUAL_KEY| unsafe { (GetKeyState(vk.0 as i32) as u16 & 0x8000) != 0 };
    let ctrl = down(VK_CONTROL);
    let shift = down(VK_SHIFT);
    let alt = down(VK_MENU);
    Modifiers {
        alt,
        ctrl,
        shift,
        mac_cmd: false,
        command: ctrl,
    }
}

fn translate_vk(vk: VIRTUAL_KEY) -> Option<Key> {
    Some(match vk {
        VK_DOWN => Key::ArrowDown,
        VK_LEFT => Key::ArrowLeft,
        VK_RIGHT => Key::ArrowRight,
        VK_UP => Key::ArrowUp,
        VK_ESCAPE => Key::Escape,
        VK_TAB => Key::Tab,
        VK_BACK => Key::Backspace,
        VK_RETURN => Key::Enter,
        VK_SPACE => Key::Space,
        VK_INSERT => Key::Insert,
        VK_DELETE => Key::Delete,
        VK_HOME => Key::Home,
        VK_END => Key::End,
        VK_PRIOR => Key::PageUp,
        VK_NEXT => Key::PageDown,
        VK_F1 => Key::F1,
        VK_F2 => Key::F2,
        VK_F3 => Key::F3,
        VK_F4 => Key::F4,
        VK_F5 => Key::F5,
        VK_F6 => Key::F6,
        VK_F7 => Key::F7,
        VK_F8 => Key::F8,
        VK_F9 => Key::F9,
        VK_F10 => Key::F10,
        VK_F11 => Key::F11,
        VK_F12 => Key::F12,
        VK_OEM_COMMA => Key::Comma,
        VK_OEM_PERIOD => Key::Period,
        VK_OEM_MINUS => Key::Minus,
        VK_OEM_PLUS => Key::Equals,
        VK_OEM_1 => Key::Semicolon,
        VK_OEM_2 => Key::Slash,
        VK_OEM_3 => Key::Backtick,
        VK_OEM_4 => Key::OpenBracket,
        VK_OEM_5 => Key::Backslash,
        VK_OEM_6 => Key::CloseBracket,
        VK_OEM_7 => Key::Quote,
        VK_ADD => Key::Plus,
        VK_SUBTRACT => Key::Minus,
        VK_DECIMAL => Key::Period,
        VK_DIVIDE => Key::Slash,
        other => match other.0 {
            0x30 => Key::Num0,
            0x31 => Key::Num1,
            0x32 => Key::Num2,
            0x33 => Key::Num3,
            0x34 => Key::Num4,
            0x35 => Key::Num5,
            0x36 => Key::Num6,
            0x37 => Key::Num7,
            0x38 => Key::Num8,
            0x39 => Key::Num9,
            n if n == VK_NUMPAD0.0 => Key::Num0,
            n if n == VK_NUMPAD0.0 + 1 => Key::Num1,
            n if n == VK_NUMPAD0.0 + 2 => Key::Num2,
            n if n == VK_NUMPAD0.0 + 3 => Key::Num3,
            n if n == VK_NUMPAD0.0 + 4 => Key::Num4,
            n if n == VK_NUMPAD0.0 + 5 => Key::Num5,
            n if n == VK_NUMPAD0.0 + 6 => Key::Num6,
            n if n == VK_NUMPAD0.0 + 7 => Key::Num7,
            n if n == VK_NUMPAD0.0 + 8 => Key::Num8,
            n if n == VK_NUMPAD0.0 + 9 => Key::Num9,
            0x41 => Key::A,
            0x42 => Key::B,
            0x43 => Key::C,
            0x44 => Key::D,
            0x45 => Key::E,
            0x46 => Key::F,
            0x47 => Key::G,
            0x48 => Key::H,
            0x49 => Key::I,
            0x4A => Key::J,
            0x4B => Key::K,
            0x4C => Key::L,
            0x4D => Key::M,
            0x4E => Key::N,
            0x4F => Key::O,
            0x50 => Key::P,
            0x51 => Key::Q,
            0x52 => Key::R,
            0x53 => Key::S,
            0x54 => Key::T,
            0x55 => Key::U,
            0x56 => Key::V,
            0x57 => Key::W,
            0x58 => Key::X,
            0x59 => Key::Y,
            0x5A => Key::Z,
            _ => return None,
        },
    })
}
