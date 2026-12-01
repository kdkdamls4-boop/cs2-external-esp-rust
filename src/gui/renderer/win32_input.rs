use std::time::Instant;

use egui::{Event, Key, Modifiers, MouseWheelUnit, PointerButton, Pos2, RawInput, Rect};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VIRTUAL_KEY, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F1,
    VK_F10, VK_F11, VK_F12, VK_F2, VK_F3, VK_F4, VK_F5, VK_F6, VK_F7, VK_F8, VK_F9, VK_HOME,
    VK_INSERT, VK_LEFT, VK_MENU, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE,
    VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    WM_CHAR, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP,
    WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSKEYDOWN,
    WM_SYSKEYUP,
};

pub struct Win32Input {
    events: Vec<Event>,
    start_time: Instant,
    screen_width: f32,
    screen_height: f32,
    pixels_per_point: f32,
}

impl Win32Input {
    pub fn new(width: u32, height: u32, pixels_per_point: f32) -> Self {
        Self {
            events: Vec::with_capacity(32),
            start_time: Instant::now(),
            screen_width: width as f32,
            screen_height: height as f32,
            pixels_per_point: pixels_per_point.max(0.5),
        }
    }

    pub fn set_size(&mut self, width: u32, height: u32) {
        self.screen_width = width.max(1) as f32;
        self.screen_height = height.max(1) as f32;
    }

    pub fn handle_message(&mut self, msg: u32, wparam: WPARAM, lparam: LPARAM) -> bool {
        match msg {
            WM_MOUSEMOVE => {
                let pos = self.lparam_to_pos(lparam);
                self.events.push(Event::PointerMoved(pos));
                true
            }
            WM_LBUTTONDOWN | WM_LBUTTONUP => {
                self.push_mouse_button(PointerButton::Primary, msg == WM_LBUTTONDOWN, lparam);
                true
            }
            WM_RBUTTONDOWN | WM_RBUTTONUP => {
                self.push_mouse_button(PointerButton::Secondary, msg == WM_RBUTTONDOWN, lparam);
                true
            }
            WM_MBUTTONDOWN | WM_MBUTTONUP => {
                self.push_mouse_button(PointerButton::Middle, msg == WM_MBUTTONDOWN, lparam);
                true
            }
            WM_MOUSEWHEEL => {
                let delta = ((wparam.0 >> 16) as i16) as f32 / 120.0;
                self.events.push(Event::MouseWheel {
                    unit: MouseWheelUnit::Line,
                    delta: egui::vec2(0.0, delta * 3.0),
                    modifiers: current_modifiers(),
                });
                true
            }
            WM_MOUSEHWHEEL => {
                let delta = ((wparam.0 >> 16) as i16) as f32 / 120.0;
                self.events.push(Event::MouseWheel {
                    unit: MouseWheelUnit::Line,
                    delta: egui::vec2(-delta * 3.0, 0.0),
                    modifiers: current_modifiers(),
                });
                true
            }
            WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP => {
                let pressed = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
                let vk = VIRTUAL_KEY(wparam.0 as u16);
                if let Some(key) = translate_vk(vk) {
                    self.events.push(Event::Key {
                        key,
                        physical_key: Some(key),
                        pressed,
                        repeat: false,
                        modifiers: current_modifiers(),
                    });
                }
                true
            }
            WM_CHAR => {
                if let Some(ch) = char::from_u32(wparam.0 as u32) {
                    if !ch.is_control() {
                        self.events.push(Event::Text(ch.to_string()));
                    }
                }
                true
            }
            _ => false,
        }
    }

    pub fn take_raw_input(&mut self) -> RawInput {
        let screen_pts = egui::pos2(
            self.screen_width / self.pixels_per_point,
            self.screen_height / self.pixels_per_point,
        );
        RawInput {
            screen_rect: Some(Rect::from_min_max(Pos2::ZERO, screen_pts)),
            time: Some(self.start_time.elapsed().as_secs_f64()),
            modifiers: current_modifiers(),
            events: std::mem::take(&mut self.events),
            ..Default::default()
        }
    }

    fn lparam_to_pos(&self, lparam: LPARAM) -> Pos2 {
        let x = ((lparam.0 & 0xFFFF) as i16) as f32 / self.pixels_per_point;
        let y = (((lparam.0 >> 16) & 0xFFFF) as i16) as f32 / self.pixels_per_point;
        egui::pos2(x, y)
    }

    fn push_mouse_button(&mut self, button: PointerButton, pressed: bool, lparam: LPARAM) {
        self.events.push(Event::PointerButton {
            pos: self.lparam_to_pos(lparam),
            button,
            pressed,
            modifiers: current_modifiers(),
        });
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
