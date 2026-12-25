use ime_core::{KeyCode, KeyEvent, Modifiers};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyboardLayout, GetKeyboardState, ToUnicodeEx, VK_BACK, VK_CAPITAL,
    VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT, VK_LSHIFT, VK_LWIN,
    VK_MENU, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_SPACE,
    VK_TAB, VK_UP,
};

#[derive(Default)]
pub struct ShiftTapTracker {
    shift_down_only: bool,
    shift_down_at: Option<std::time::Instant>,
}

impl ShiftTapTracker {
    pub fn on_key_down(&mut self, vk: u16, is_repeat: bool) {
        if is_shift_vk(vk) {
            if is_repeat {
                return;
            }
            if !self.shift_down_only {
                let other_mod = is_async_down(VK_CONTROL.0)
                    || is_async_down(VK_MENU.0)
                    || is_async_down(VK_LWIN.0)
                    || is_async_down(VK_RWIN.0);
                self.shift_down_only = !other_mod;
                self.shift_down_at = if self.shift_down_only {
                    Some(std::time::Instant::now())
                } else {
                    None
                };
            }
        } else {
            self.shift_down_only = false;
            self.shift_down_at = None;
        }
    }

    /// Returns true if a quick pure Left/Right Shift tap (< 450ms) just completed.
    pub fn on_key_up(&mut self, vk: u16) -> bool {
        if is_shift_vk(vk) {
            let other_mod = is_async_down(VK_CONTROL.0)
                || is_async_down(VK_MENU.0)
                || is_async_down(VK_LWIN.0)
                || is_async_down(VK_RWIN.0);
            let fired = !other_mod
                && self.shift_down_only
                && self
                    .shift_down_at
                    .is_some_and(|t| t.elapsed().as_millis() < 450);
            self.shift_down_only = false;
            self.shift_down_at = None;
            fired
        } else {
            self.shift_down_only = false;
            self.shift_down_at = None;
            false
        }
    }
}

#[derive(Default)]
pub struct CapsTapTracker {
    caps_down_only: bool,
    caps_down_at: Option<std::time::Instant>,
}

impl CapsTapTracker {
    pub fn on_key_down(&mut self, vk: u16, is_repeat: bool) {
        if vk == VK_CAPITAL.0 {
            if is_repeat {
                return;
            }
            if !self.caps_down_only {
                let other_mod = is_async_down(VK_SHIFT.0)
                    || is_async_down(VK_LSHIFT.0)
                    || is_async_down(VK_RSHIFT.0)
                    || is_async_down(VK_CONTROL.0)
                    || is_async_down(VK_MENU.0)
                    || is_async_down(VK_LWIN.0)
                    || is_async_down(VK_RWIN.0);
                self.caps_down_only = !other_mod;
                self.caps_down_at = if self.caps_down_only {
                    Some(std::time::Instant::now())
                } else {
                    None
                };
            }
        } else {
            self.caps_down_only = false;
            self.caps_down_at = None;
        }
    }

    pub fn on_key_up(&mut self, vk: u16) -> bool {
        if vk == VK_CAPITAL.0 {
            let other_mod = is_async_down(VK_SHIFT.0)
                || is_async_down(VK_LSHIFT.0)
                || is_async_down(VK_RSHIFT.0)
                || is_async_down(VK_CONTROL.0)
                || is_async_down(VK_MENU.0)
                || is_async_down(VK_LWIN.0)
                || is_async_down(VK_RWIN.0);
            let fired = !other_mod
                && self.caps_down_only
                && self
                    .caps_down_at
                    .is_some_and(|t| t.elapsed().as_millis() < 350);
            self.caps_down_only = false;
            self.caps_down_at = None;
            fired
        } else {
            self.caps_down_only = false;
            self.caps_down_at = None;
            false
        }
    }
}

#[inline]
pub fn is_shift_vk(vk: u16) -> bool {
    vk == VK_SHIFT.0 || vk == VK_LSHIFT.0 || vk == VK_RSHIFT.0
}

#[inline]
fn is_async_down(vk: u16) -> bool {
    unsafe { (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 }
}

pub fn current_modifiers() -> Modifiers {
    Modifiers {
        shift: is_async_down(VK_SHIFT.0) || is_async_down(VK_LSHIFT.0) || is_async_down(VK_RSHIFT.0),
        ctrl: is_async_down(VK_CONTROL.0),
        alt: is_async_down(VK_MENU.0),
        super_key: is_async_down(VK_LWIN.0) || is_async_down(VK_RWIN.0),
    }
}

pub fn translate_vk(vk: u16, lparam: isize) -> Option<KeyEvent> {
    let modifiers = current_modifiers();
    let code = if vk == VK_SPACE.0 {
        KeyCode::Space
    } else if vk == VK_RETURN.0 {
        KeyCode::Return
    } else if vk == VK_BACK.0 {
        KeyCode::BackSpace
    } else if vk == VK_DELETE.0 {
        KeyCode::Delete
    } else if vk == VK_ESCAPE.0 {
        KeyCode::Escape
    } else if vk == VK_TAB.0 {
        KeyCode::Tab
    } else if vk == VK_UP.0 {
        KeyCode::Up
    } else if vk == VK_DOWN.0 {
        KeyCode::Down
    } else if vk == VK_LEFT.0 {
        KeyCode::Left
    } else if vk == VK_RIGHT.0 {
        KeyCode::Right
    } else if vk == VK_PRIOR.0 {
        KeyCode::PageUp
    } else if vk == VK_NEXT.0 {
        KeyCode::PageDown
    } else if vk == VK_HOME.0 {
        KeyCode::Home
    } else if vk == VK_END.0 {
        KeyCode::End
    } else if modifiers.ctrl && !modifiers.alt && !modifiers.super_key && !modifiers.shift && vk == 0xBE {
        // VK_OEM_PERIOD (`Ctrl + .`) — `ToUnicode` returns empty/control when Ctrl is held
        KeyCode::Char('.')
    } else if modifiers.ctrl && modifiers.shift && !modifiers.alt && !modifiers.super_key && vk == 0x46 {
        // 'F' (`Ctrl + Shift + F`)
        KeyCode::Char('f')
    } else {
        let ch = vk_to_ascii(vk, lparam)?;
        KeyCode::Char(ch)
    };
    Some(KeyEvent { code, modifiers })
}

fn vk_to_ascii(vk: u16, lparam: isize) -> Option<char> {
    let mut state = [0u8; 256];
    let mut buf = [0u16; 4];
    unsafe {
        if GetKeyboardState(&mut state).is_err() {
            return None;
        }
        let scancode = ((lparam >> 16) & 0xFF) as u32;
        // Flag 0x4 (Win10+): do not modify kernel keyboard dead-key state
        let hkl = GetKeyboardLayout(0);
        let written = ToUnicodeEx(vk as u32, scancode, &state, &mut buf, 0x4, hkl);
        if written == 1 {
            let ch = char::from_u32(buf[0] as u32)?;
            if ch.is_ascii() && !ch.is_ascii_control() {
                return Some(ch);
            }
        }
    }
    None
}
