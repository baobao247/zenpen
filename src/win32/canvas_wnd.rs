use crate::win32::{app, register_window_class, wide_null, LayeredSurface, VirtualScreen};
use std::ptr;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, SetFocus, VK_CONTROL, VK_ESCAPE, VK_RETURN, VK_SHIFT,
    VK_Y, VK_Z,
};
use windows_sys::Win32::UI::Input::Pointer::{GetPointerPenInfo, POINTER_PEN_INFO};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowLongPtrW, LoadCursorW, SetCursor,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, GWL_EXSTYLE, HWND_TOPMOST, IDC_CROSS, IDC_IBEAM,
    IDC_NO, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_SHOWNA,
    WM_DISPLAYCHANGE, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_POINTERUPDATE, WM_RBUTTONDOWN, WM_SETCURSOR, WM_TIMER, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

pub const CANVAS_CLASS: &str = "ZenPen_CanvasWnd";
pub const TIMER_ANIMATE: usize = 3001;

fn get_xy_lparam(lparam: LPARAM) -> (f32, f32) {
    let x = (lparam & 0xFFFF) as i16 as f32;
    let y = ((lparam >> 16) & 0xFFFF) as i16 as f32;
    (x, y)
}

unsafe extern "system" fn canvas_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_SETCURSOR => {
            let mut handled = false;
            app::with_app(|a| {
                if a.state.tool.is_click_through() && !a.snip_active() {
                    return;
                }
                let cursor_id = if a.snip_active() {
                    IDC_CROSS
                } else {
                    match a.state.tool {
                        crate::state::Tool::Cursor => IDC_NO,
                        crate::state::Tool::Text => IDC_IBEAM,
                        _ => IDC_CROSS,
                    }
                };
                SetCursor(LoadCursorW(ptr::null_mut(), cursor_id));
                handled = true;
            });
            if handled {
                return 1;
            }
        }
        WM_LBUTTONDOWN => {
            let (x, y) = get_xy_lparam(lparam);
            app::with_app(|a| a.on_canvas_mouse_down(x, y));
            return 0;
        }
        WM_MOUSEMOVE => {
            let (x, y) = get_xy_lparam(lparam);
            let shift = (GetKeyState(VK_SHIFT as i32) as u16) & 0x8000 != 0;
            app::with_app(|a| a.on_canvas_mouse_move(x, y, shift));
            return 0;
        }
        WM_LBUTTONUP => {
            let (x, y) = get_xy_lparam(lparam);
            let shift = (GetKeyState(VK_SHIFT as i32) as u16) & 0x8000 != 0;
            app::with_app(|a| a.on_canvas_mouse_up(x, y, shift));
            return 0;
        }
        WM_POINTERUPDATE => {
            let pointer_id = (wparam & 0xFFFF) as u32;
            let mut pen_info: POINTER_PEN_INFO = std::mem::zeroed();
            if GetPointerPenInfo(pointer_id, &mut pen_info) != 0 {
                let normalized = (pen_info.pressure as f32 / 512.0).clamp(0.35, 1.75);
                app::with_app(|a| a.set_hardware_pen_pressure(normalized));
            }
        }
        WM_RBUTTONDOWN => {
            app::with_app(|a| a.on_canvas_right_click());
            return 0;
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) & 0xFFFF) as i16 as f32 / 120.0;
            let mut pt = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
            windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut pt);
            app::with_app(|a| a.on_canvas_wheel(delta, pt.x, pt.y));
            return 0;
        }
        WM_KEYDOWN => {
            let vk = wparam as u16;
            let ctrl = (GetKeyState(VK_CONTROL as i32) as u16) & 0x8000 != 0;
            if vk == VK_ESCAPE {
                app::with_app(|a| a.on_escape_pressed());
                return 0;
            }
            if vk == VK_RETURN {
                let mut handled = false;
                app::with_app(|a| {
                    if a.snip_active() {
                        a.confirm_snip_fullscreen();
                        handled = true;
                    }
                });
                if handled {
                    return 0;
                }
            }
            if vk == b'C' as u16 {
                let mut handled = false;
                app::with_app(|a| {
                    if a.snip_active() {
                        a.confirm_snip_copy_only();
                        handled = true;
                    }
                });
                if handled {
                    return 0;
                }
            }
            if ctrl && vk == VK_Z {
                app::with_app(|a| a.action_undo());
                return 0;
            }
            if ctrl && vk == VK_Y {
                app::with_app(|a| a.action_redo());
                return 0;
            }
        }
        WM_TIMER if wparam == TIMER_ANIMATE => {
            app::with_app(|a| a.on_animation_tick());
            return 0;
        }
        WM_DISPLAYCHANGE => {
            app::with_app(|a| a.on_display_change());
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

pub struct CanvasWindow {
    pub hwnd: HWND,
    pub surface: LayeredSurface,
    pub vscreen: VirtualScreen,
}

impl CanvasWindow {
    pub fn new(vscreen: VirtualScreen) -> Result<Self, &'static str> {
        register_window_class(CANVAS_CLASS, Some(canvas_proc))
            .map_err(|_| "register canvas class failed")?;
        let class_w = wide_null(CANVAS_CLASS);
        let title_w = wide_null("ZenPen Canvas");
        let hinst = unsafe { GetModuleHandleW(ptr::null()) };
        let ex_style =
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let hwnd = unsafe {
            CreateWindowExW(
                ex_style,
                class_w.as_ptr(),
                title_w.as_ptr(),
                WS_POPUP,
                vscreen.x,
                vscreen.y,
                vscreen.width,
                vscreen.height,
                ptr::null_mut(),
                ptr::null_mut(),
                hinst,
                ptr::null(),
            )
        };
        if hwnd.is_null() {
            return Err("CreateWindowExW canvas failed");
        }
        let surface = LayeredSurface::new(vscreen.width, vscreen.height)?;
        unsafe {
            ShowWindow(hwnd, SW_SHOWNA);
        }
        Ok(Self {
            hwnd,
            surface,
            vscreen,
        })
    }

    pub fn resize_to_virtual_screen(&mut self, vs: VirtualScreen) {
        self.vscreen = vs;
        let _ = self.surface.resize(vs.width, vs.height);
        unsafe {
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                vs.x,
                vs.y,
                vs.width,
                vs.height,
                SWP_NOACTIVATE,
            );
        }
    }

    pub fn set_click_through(&self, click_through: bool) {
        unsafe {
            let mut ex = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            if click_through {
                ex |= (WS_EX_TRANSPARENT | WS_EX_NOACTIVATE) as isize;
            } else {
                ex &= !((WS_EX_TRANSPARENT | WS_EX_NOACTIVATE) as isize);
            }
            SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, ex);
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
            if !click_through {
                windows_sys::Win32::UI::WindowsAndMessaging::SetForegroundWindow(self.hwnd);
                SetFocus(self.hwnd);
            }
        }
    }

    pub fn present_full(&self) {
        self.surface
            .present_full(self.hwnd, self.vscreen.x, self.vscreen.y);
    }

    pub fn present_dirty(&self, dirty: Option<RECT>) {
        self.surface
            .present_dirty(self.hwnd, self.vscreen.x, self.vscreen.y, dirty);
    }

    pub fn capture_mouse(&self) {
        unsafe { SetCapture(self.hwnd) };
    }

    pub fn release_mouse(&self) {
        unsafe { ReleaseCapture() };
    }

    pub fn set_anim_timer(&self, active: bool) {
        unsafe {
            if active {
                windows_sys::Win32::UI::WindowsAndMessaging::SetTimer(
                    self.hwnd,
                    TIMER_ANIMATE,
                    16,
                    None,
                );
            } else {
                windows_sys::Win32::UI::WindowsAndMessaging::KillTimer(self.hwnd, TIMER_ANIMATE);
            }
        }
    }

    #[allow(clippy::not_unsafe_ptr_arg_deref)]
    pub fn ensure_below_toolbar(&self, toolbar_hwnd: HWND) {
        unsafe {
            SetWindowPos(
                toolbar_hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
}

impl Drop for CanvasWindow {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::KillTimer(self.hwnd, TIMER_ANIMATE);
            if !self.hwnd.is_null() {
                DestroyWindow(self.hwnd);
            }
        }
    }
}
