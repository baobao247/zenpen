use crate::config::{HotkeyAction, HotkeyMap, MOD_NOREPEAT_FLAG};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey};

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
    }

    #[allow(clippy::not_unsafe_ptr_arg_deref)]
    pub fn unregister_all(&self, hwnd: HWND) {
        for action in HotkeyAction::ALL {
            unsafe {
                UnregisterHotKey(hwnd, action as i32);
            }
        }
    }
}
