use crate::config::{HotkeyAction, HotkeyMap, MOD_ALT_FLAG, MOD_CTRL_FLAG, MOD_NOREPEAT_FLAG, MOD_SHIFT_FLAG};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey};

pub const QUICK_COLOR_BASE_ID: i32 = 101;
pub const QUICK_COLOR_COUNT: usize = 6;

pub const PAGE_PREV_ID: i32 = 201;
pub const PAGE_NEXT_ID: i32 = 202;
pub const TIMER_TOGGLE_ID: i32 = 203;
pub const TIMER_RESET_ID: i32 = 204;
pub const AUTO_FADE_TOGGLE_ID: i32 = 205;

const VK_LEFT: u32 = 0x25;
const VK_RIGHT: u32 = 0x27;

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
        // Multi-page scratchpad & presentation timer shortcuts (non-fatal).
        unsafe {
            RegisterHotKey(
                hwnd,
                PAGE_PREV_ID,
                MOD_CTRL_FLAG | MOD_ALT_FLAG | MOD_NOREPEAT_FLAG,
                VK_LEFT,
            );
            RegisterHotKey(
                hwnd,
                PAGE_NEXT_ID,
                MOD_CTRL_FLAG | MOD_ALT_FLAG | MOD_NOREPEAT_FLAG,
                VK_RIGHT,
            );
            RegisterHotKey(
                hwnd,
                TIMER_TOGGLE_ID,
                MOD_CTRL_FLAG | MOD_SHIFT_FLAG | MOD_NOREPEAT_FLAG,
                b'T' as u32,
            );
            RegisterHotKey(
                hwnd,
                TIMER_RESET_ID,
                MOD_CTRL_FLAG | MOD_ALT_FLAG | MOD_SHIFT_FLAG | MOD_NOREPEAT_FLAG,
                b'T' as u32,
            );
            RegisterHotKey(
                hwnd,
                AUTO_FADE_TOGGLE_ID,
                MOD_CTRL_FLAG | MOD_SHIFT_FLAG | MOD_NOREPEAT_FLAG,
                b'F' as u32,
            );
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
        for id in [
            PAGE_PREV_ID,
            PAGE_NEXT_ID,
            TIMER_TOGGLE_ID,
            TIMER_RESET_ID,
            AUTO_FADE_TOGGLE_ID,
        ] {
            unsafe {
                UnregisterHotKey(hwnd, id);
            }
        }
    }
}
