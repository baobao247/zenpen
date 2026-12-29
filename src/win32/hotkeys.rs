use crate::config::{HotkeyAction, HotkeyMap, MOD_ALT_FLAG, MOD_NOREPEAT_FLAG};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey};

pub const QUICK_COLOR_BASE_ID: i32 = 101;
pub const QUICK_COLOR_COUNT: usize = 6;

#[derive(Default)]
pub struct HotkeyManager {
    pub conflicts: Vec<HotkeyAction>,
}

impl HotkeyManager {
    pub fn new() -> Self {
        Self::default()
    }

    #[allow(clippy::not_unsafe_ptr_arg_deref)]
    pub fn register_all(&mut self, hwnd: HWND, map: &HotkeyMap) {
        self.unregister_all(hwnd);
        self.conflicts.clear();
        for action in HotkeyAction::ALL {
            let spec = action.get(map);
            let ok = unsafe {
                RegisterHotKey(
                    hwnd,
                    action as i32,
                    spec.modifiers | MOD_NOREPEAT_FLAG,
                    spec.vk,
                )
            };
            if ok == 0 {
                self.conflicts.push(action);
            }
        }
        // Quick color hotkeys: Alt+1..6 (non-fatal if reserved by another app).
        for i in 0..QUICK_COLOR_COUNT {
            let vk = (b'1' + i as u8) as u32;
            unsafe {
                RegisterHotKey(
                    hwnd,
                    QUICK_COLOR_BASE_ID + i as i32,
                    MOD_ALT_FLAG | MOD_NOREPEAT_FLAG,
                    vk,
                );
            }
        }
    }

    #[allow(clippy::not_unsafe_ptr_arg_deref)]
    pub fn unregister_all(&self, hwnd: HWND) {
        for action in HotkeyAction::ALL {
            unsafe {
                UnregisterHotKey(hwnd, action as i32);
            }
        }
        for i in 0..QUICK_COLOR_COUNT {
            unsafe {
                UnregisterHotKey(hwnd, QUICK_COLOR_BASE_ID + i as i32);
            }
        }
    }
}
