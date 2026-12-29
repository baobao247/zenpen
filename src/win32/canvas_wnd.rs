use crate::renderer::text::measure_text;
use crate::win32::{app, register_window_class, wide_null, LayeredSurface, VirtualScreen};
use std::ptr;
use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateFontW, CreateSolidBrush, DeleteObject, SetBkColor, SetTextColor, HBRUSH, HDC, HFONT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, SetFocus, VK_CONTROL, VK_ESCAPE, VK_RETURN, VK_SHIFT,
    VK_Y, VK_Z,
};
use windows_sys::Win32::UI::Input::Pointer::{GetPointerPenInfo, POINTER_PEN_INFO};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowLongPtrW,
    GetWindowTextLengthW, GetWindowTextW, LoadCursorW, SendMessageW, SetCursor, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, ES_AUTOHSCROLL, ES_LEFT, GWL_EXSTYLE, GWLP_WNDPROC, HWND_TOPMOST,
    IDC_CROSS, IDC_IBEAM, IDC_NO, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SW_SHOWNA, WM_CHAR, WM_CTLCOLOREDIT, WM_KEYDOWN, WM_KILLFOCUS, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_POINTERUPDATE, WM_RBUTTONDOWN, WM_SETCURSOR,
    WM_SETFONT, WM_TIMER, WNDPROC, WS_CHILD, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP, WS_VISIBLE,
};

pub const CANVAS_CLASS: &str = "ZenPen_CanvasWnd";
pub const TIMER_ANIMATE: usize = 3001;

// Thread-local state for the inline Win32 EDIT control subclass.
thread_local! {
    static ORIG_EDIT_PROC: std::cell::Cell<WNDPROC> = const { std::cell::Cell::new(None) };
    static EDIT_BG_BRUSH: std::cell::Cell<HBRUSH> = const { std::cell::Cell::new(ptr::null_mut()) };
    static EDIT_FONT: std::cell::Cell<HFONT> = const { std::cell::Cell::new(ptr::null_mut()) };
    static EDIT_FG_COLOR: std::cell::Cell<COLORREF> = const { std::cell::Cell::new(0x00FFFFFF) };
    static EDIT_BG_COLOR: std::cell::Cell<COLORREF> = const { std::cell::Cell::new(0x001E222A) };
    static EDIT_POS: std::cell::Cell<(f32, f32, f32)> = const { std::cell::Cell::new((0.0, 0.0, 24.0)) };
    static EDIT_COMMITTING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn rgb_to_colorref(rgb: [u8; 3]) -> COLORREF {
    (rgb[0] as u32) | ((rgb[1] as u32) << 8) | ((rgb[2] as u32) << 16)
}

fn get_xy_lparam(lparam: LPARAM) -> (f32, f32) {
    let x = (lparam & 0xFFFF) as i16 as f32;
    let y = ((lparam >> 16) & 0xFFFF) as i16 as f32;
    (x, y)
}

unsafe extern "system" fn edit_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_KEYDOWN => {
            let vk = wparam as u16;
            if vk == VK_RETURN {
                app::with_app(|a| a.commit_inline_text(hwnd));
                return 0;
            }
            if vk == VK_ESCAPE {
                app::with_app(|a| a.cancel_inline_text());
                return 0;
            }
        }
        WM_CHAR => {
            // Suppress system beep on Enter/Escape.
            if wparam == VK_RETURN as usize || wparam == VK_ESCAPE as usize {
                return 0;
            }
        }
        WM_KILLFOCUS => {
            let already = EDIT_COMMITTING.with(|c| c.get());
            if !already {
                app::with_app(|a| a.commit_inline_text(hwnd));
            }
            return 0;
        }
        _ => {}
    }
    let orig = ORIG_EDIT_PROC.with(|p| p.get());
    CallWindowProcW(orig, hwnd, msg, wparam, lparam)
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
        WM_CTLCOLOREDIT => {
            let hdc = wparam as HDC;
            SetTextColor(hdc, EDIT_FG_COLOR.with(|c| c.get()));
            SetBkColor(hdc, EDIT_BG_COLOR.with(|c| c.get()));
            return EDIT_BG_BRUSH.with(|b| b.get()) as LRESULT;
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
                // Standard pressure range is 0..=1024.
                let normalized = (pen_info.pressure as f32 / 512.0).clamp(0.35, 1.75);
                app::with_app(|a| a.set_last_pen_pressure(normalized));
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
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

pub struct CanvasWindow {
    pub hwnd: HWND,
    pub surface: LayeredSurface,
    pub vscreen: VirtualScreen,
    edit_hwnd: HWND,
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
            edit_hwnd: ptr::null_mut(),
        })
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
        self.surface.present_full(self.hwnd, self.vscreen.x, self.vscreen.y);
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

    pub fn has_active_edit(&self) -> bool {
        !self.edit_hwnd.is_null()
    }

    pub fn spawn_inline_edit(
        &mut self,
        x: f32,
        y: f32,
        font_size: f32,
        color: [u8; 3],
        bg_is_light: bool,
    ) {
        self.destroy_inline_edit();
        EDIT_COMMITTING.with(|c| c.set(false));

        let fg = rgb_to_colorref(color);
        let bg_rgb = if bg_is_light || (color[0] as u16 + color[1] as u16 + color[2] as u16) < 200 {
            [248, 250, 252]
        } else {
            [20, 22, 28]
        };
        let bg = rgb_to_colorref(bg_rgb);
        EDIT_FG_COLOR.with(|c| c.set(fg));
        EDIT_BG_COLOR.with(|c| c.set(bg));
        EDIT_POS.with(|p| p.set((x, y, font_size)));

        unsafe {
            let brush = CreateSolidBrush(bg);
            let old_brush = EDIT_BG_BRUSH.with(|b| b.replace(brush));
            if !old_brush.is_null() {
                DeleteObject(old_brush);
            }
            let face = wide_null("Segoe UI");
            let font = CreateFontW(
                -(font_size.round() as i32),
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                1,
                0,
                0,
                5, // CLEARTYPE_QUALITY
                0,
                face.as_ptr(),
            );
            let old_font = EDIT_FONT.with(|f| f.replace(font));
            if !old_font.is_null() {
                DeleteObject(old_font);
            }

            let class_w = wide_null("EDIT");
            let empty_w = wide_null("");
            let hinst = GetModuleHandleW(ptr::null());
            let box_w = ((font_size * 14.0) as i32).clamp(240, 620);
            let box_h = ((font_size * 1.48) as i32).clamp(32, 120);
            let px = (x.round() as i32).clamp(0, (self.vscreen.width - box_w).max(0));
            let py = (y.round() as i32).clamp(0, (self.vscreen.height - box_h).max(0));

            let edit = CreateWindowExW(
                0,
                class_w.as_ptr(),
                empty_w.as_ptr(),
                WS_CHILD | WS_VISIBLE | ES_LEFT as u32 | ES_AUTOHSCROLL as u32,
                px,
                py,
                box_w,
                box_h,
                self.hwnd,
                ptr::null_mut(),
                hinst,
                ptr::null(),
            );
            if !edit.is_null() {
                SendMessageW(edit, WM_SETFONT, font as WPARAM, 1);
                let orig = SetWindowLongPtrW(
                    edit,
                    GWLP_WNDPROC,
                    edit_subclass_proc as *const () as isize,
                );
                ORIG_EDIT_PROC.with(|p| {
                    p.set(std::mem::transmute::<isize, WNDPROC>(orig));
                });
                SetWindowPos(
                    edit,
                    ptr::null_mut(),
                    px,
                    py,
                    box_w,
                    box_h,
                    SWP_NOZORDER,
                );
                SetFocus(edit);
                self.edit_hwnd = edit;
            }
        }
    }

    #[allow(clippy::not_unsafe_ptr_arg_deref)]
    pub fn take_inline_edit_result(&mut self, hwnd: HWND) -> Option<(f32, f32, String, f32, f32, f32)> {
        if self.edit_hwnd.is_null() || self.edit_hwnd != hwnd {
            return None;
        }
        EDIT_COMMITTING.with(|c| c.set(true));
        let text = unsafe {
            let len = GetWindowTextLengthW(hwnd);
            if len <= 0 {
                String::new()
            } else {
                let mut buf = vec![0u16; (len + 1) as usize];
                let got = GetWindowTextW(hwnd, buf.as_mut_ptr(), len + 1);
                String::from_utf16_lossy(&buf[..got.max(0) as usize])
            }
        };
        let (x, y, font_size) = EDIT_POS.with(|p| p.get());
        self.destroy_inline_edit();
        let trimmed = text.trim_end();
        if trimmed.is_empty() {
            return None;
        }
        let (mw, mh) = measure_text(trimmed, font_size, "Segoe UI");
        Some((x, y, trimmed.to_string(), font_size, mw, mh))
    }

    pub fn destroy_inline_edit(&mut self) {
        EDIT_COMMITTING.with(|c| c.set(true));
        if !self.edit_hwnd.is_null() {
            let h = self.edit_hwnd;
            self.edit_hwnd = ptr::null_mut();
            unsafe {
                DestroyWindow(h);
            }
        }
        EDIT_COMMITTING.with(|c| c.set(false));
    }
}

impl Drop for CanvasWindow {
    fn drop(&mut self) {
        self.destroy_inline_edit();
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::KillTimer(self.hwnd, TIMER_ANIMATE);
            if !self.hwnd.is_null() {
                DestroyWindow(self.hwnd);
            }
            let b = EDIT_BG_BRUSH.with(|b| b.replace(ptr::null_mut()));
            if !b.is_null() {
                DeleteObject(b);
            }
            let f = EDIT_FONT.with(|f| f.replace(ptr::null_mut()));
            if !f.is_null() {
                DeleteObject(f);
            }
        }
    }
}
