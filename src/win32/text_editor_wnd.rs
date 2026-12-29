use crate::config::ThemePalette;
use crate::renderer::text::measure_multiline_text;
use crate::win32::{app, register_window_class, wide_null, VirtualScreen};
use std::ptr;
use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreateSolidBrush, DeleteObject, EndPaint, FillRect, InvalidateRect,
    SelectObject, SetBkColor, SetBkMode, SetTextColor, TextOutW, HBRUSH, HDC, HFONT, PAINTSTRUCT,
    TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, SetFocus, VK_CONTROL, VK_ESCAPE, VK_RETURN, VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos,
    GetWindowTextLengthW, GetWindowTextW, SendMessageW, SetForegroundWindow,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, EN_CHANGE, ES_AUTOHSCROLL, ES_AUTOVSCROLL,
    ES_LEFT, ES_MULTILINE, ES_WANTRETURN, GWLP_WNDPROC, HWND_TOPMOST, SW_SHOW, WA_INACTIVE,
    WM_ACTIVATE, WM_CHAR, WM_COMMAND, WM_CTLCOLOREDIT, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_SETFONT, WNDPROC, WS_BORDER, WS_CHILD,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};

const EDITOR_CLASS: &str = "ZenPen_FloatingTextEditor";
const HEADER_PX: f32 = 24.0;
const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
const DWMWCP_ROUND: u32 = 2;

type DwmSetAttrFn = unsafe extern "system" fn(HWND, u32, *const core::ffi::c_void, u32) -> i32;

fn apply_win11_round_corners(hwnd: HWND) {
    unsafe {
        let lib = LoadLibraryW(wide_null("dwmapi.dll").as_ptr());
        if lib.is_null() {
            return;
        }
        if let Some(proc) = GetProcAddress(lib, c"DwmSetWindowAttribute".as_ptr() as *const u8) {
            let f: DwmSetAttrFn = std::mem::transmute(proc);
            let pref = DWMWCP_ROUND;
            f(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &pref as *const u32 as *const core::ffi::c_void,
                std::mem::size_of::<u32>() as u32,
            );
        }
    }
}

fn rgb_to_colorref(rgb: [u8; 3]) -> COLORREF {
    (rgb[0] as u32) | ((rgb[1] as u32) << 8) | ((rgb[2] as u32) << 16)
}

#[derive(Debug, Clone)]
pub struct TextEditorResult {
    pub canvas_x: f32,
    pub canvas_y: f32,
    pub text: String,
    pub font_size: f32,
    pub bold: bool,
    pub has_pill: bool,
    pub measured_w: f32,
    pub measured_h: f32,
}

thread_local! {
    static ORIG_EDIT_PROC: std::cell::Cell<WNDPROC> = const { std::cell::Cell::new(None) };
    static EDITOR_FG: std::cell::Cell<COLORREF> = const { std::cell::Cell::new(0x00FFFFFF) };
    static EDITOR_BG: std::cell::Cell<COLORREF> = const { std::cell::Cell::new(0x001E222A) };
    static EDITOR_BRUSH: std::cell::Cell<HBRUSH> = const { std::cell::Cell::new(ptr::null_mut()) };
    static EDITOR_FONT: std::cell::Cell<HFONT> = const { std::cell::Cell::new(ptr::null_mut()) };
    static HEADER_FONT: std::cell::Cell<HFONT> = const { std::cell::Cell::new(ptr::null_mut()) };
    static EDITOR_BUSY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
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
            let shift = (GetKeyState(VK_SHIFT as i32) as u16) & 0x8000 != 0;
            let ctrl = (GetKeyState(VK_CONTROL as i32) as u16) & 0x8000 != 0;
            if vk == VK_ESCAPE {
                app::with_app(|a| a.cancel_text_editor());
                return 0;
            }
            if vk == VK_RETURN && !shift {
                app::with_app(|a| a.commit_text_editor());
                return 0;
            }
            if ctrl && vk == b'B' as u16 {
                app::with_app(|a| a.text_editor_toggle_bold());
                return 0;
            }
            if ctrl && vk == b'P' as u16 {
                app::with_app(|a| a.text_editor_toggle_pill());
                return 0;
            }
            if ctrl && vk == b'A' as u16 {
                SendMessageW(hwnd, 0x00B1 /* EM_SETSEL */, 0, -1);
                return 0;
            }
        }
        WM_CHAR => {
            let shift = (GetKeyState(VK_SHIFT as i32) as u16) & 0x8000 != 0;
            let ctrl = (GetKeyState(VK_CONTROL as i32) as u16) & 0x8000 != 0;
            // Suppress beep on handled shortcuts and bare Enter.
            if wparam == VK_ESCAPE as usize
                || (wparam == VK_RETURN as usize && !shift)
                || (ctrl && (wparam == 2 || wparam == 16 || wparam == 1))
            {
                return 0;
            }
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) & 0xFFFF) as i16 as f32 / 120.0;
            app::with_app(|a| a.text_editor_wheel(delta));
            return 0;
        }
        _ => {}
    }
    let orig = ORIG_EDIT_PROC.with(|p| p.get());
    CallWindowProcW(orig, hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn editor_host_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CTLCOLOREDIT => {
            let hdc = wparam as HDC;
            SetTextColor(hdc, EDITOR_FG.with(|c| c.get()));
            SetBkColor(hdc, EDITOR_BG.with(|c| c.get()));
            return EDITOR_BRUSH.with(|b| b.get()) as LRESULT;
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            app::with_app(|a| a.paint_text_editor_header(hdc));
            EndPaint(hwnd, &ps);
            return 0;
        }
        WM_COMMAND => {
            let notify = ((wparam >> 16) & 0xFFFF) as u32;
            if notify == EN_CHANGE {
                app::with_app(|a| a.text_editor_auto_resize());
                return 0;
            }
        }
        WM_LBUTTONDOWN => {
            app::with_app(|a| a.text_editor_begin_drag());
            return 0;
        }
        WM_MOUSEMOVE => {
            app::with_app(|a| a.text_editor_update_drag());
            return 0;
        }
        WM_LBUTTONUP => {
            app::with_app(|a| a.text_editor_end_drag());
            return 0;
        }
        WM_ACTIVATE => {
            let active = (wparam & 0xFFFF) as u32;
            if active == WA_INACTIVE && !EDITOR_BUSY.with(|b| b.get()) {
                app::with_app(|a| a.commit_text_editor());
            }
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

pub struct TextEditorWindow {
    hwnd: HWND,
    edit_hwnd: HWND,
    win_x: i32,
    win_y: i32,
    win_w: i32,
    win_h: i32,
    header_h: i32,
    dpi_scale: f32,
    vscreen: VirtualScreen,
    font_size: f32,
    pub bold: bool,
    pub has_pill: bool,
    theme: ThemePalette,
    dragging: bool,
    drag_anchor: (i32, i32),
    win_anchor: (i32, i32),
}

impl TextEditorWindow {
    #[allow(clippy::too_many_arguments)]
    pub fn open(
        screen_x: i32,
        screen_y: i32,
        font_size: f32,
        color: [u8; 3],
        bold: bool,
        has_pill: bool,
        bg_is_light: bool,
        theme: ThemePalette,
        dpi_scale: f32,
        vscreen: VirtualScreen,
    ) -> Result<Self, &'static str> {
        register_window_class(EDITOR_CLASS, Some(editor_host_proc))
            .map_err(|_| "register text editor class failed")?;

        EDITOR_BUSY.with(|b| b.set(true));
        let s = dpi_scale.max(1.0);
        let header_h = (HEADER_PX * s).round() as i32;
        let win_w = ((font_size * 11.5) as i32).clamp((280.0 * s) as i32, (460.0 * s) as i32);
        let edit_h = ((font_size * 1.65) as i32).clamp((40.0 * s) as i32, 160);
        let win_h = header_h + edit_h + 6;
        let (wx, wy) = vscreen.clamp_window_pos(screen_x, (screen_y - header_h).max(vscreen.y), win_w, win_h);

        let hinst = unsafe { GetModuleHandleW(ptr::null()) };
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                wide_null(EDITOR_CLASS).as_ptr(),
                wide_null("ZenPen Text").as_ptr(),
                WS_POPUP | WS_BORDER,
                wx,
                wy,
                win_w,
                win_h,
                ptr::null_mut(),
                ptr::null_mut(),
                hinst,
                ptr::null(),
            )
        };
        if hwnd.is_null() {
            EDITOR_BUSY.with(|b| b.set(false));
            return Err("CreateWindowExW text editor failed");
        }
        apply_win11_round_corners(hwnd);

        let luma = 0.299 * color[0] as f32 + 0.587 * color[1] as f32 + 0.114 * color[2] as f32;
        let editor_bg_rgb = if bg_is_light || luma < 120.0 {
            [248, 250, 252]
        } else {
            [18, 21, 28]
        };
        EDITOR_FG.with(|c| c.set(rgb_to_colorref(color)));
        EDITOR_BG.with(|c| c.set(rgb_to_colorref(editor_bg_rgb)));

        unsafe {
            let brush = CreateSolidBrush(rgb_to_colorref(editor_bg_rgb));
            let old_b = EDITOR_BRUSH.with(|b| b.replace(brush));
            if !old_b.is_null() {
                DeleteObject(old_b);
            }
            let hfont = CreateFontW(
                -((11.5 * s).round() as i32),
                0,
                0,
                0,
                600,
                0,
                0,
                0,
                1,
                0,
                0,
                5,
                0,
                wide_null("Segoe UI").as_ptr(),
            );
            let old_hf = HEADER_FONT.with(|f| f.replace(hfont));
            if !old_hf.is_null() {
                DeleteObject(old_hf);
            }
        }

        let edit_hwnd = unsafe {
            CreateWindowExW(
                0,
                wide_null("EDIT").as_ptr(),
                wide_null("").as_ptr(),
                WS_CHILD
                    | WS_VISIBLE
                    | ES_LEFT as u32
                    | ES_MULTILINE as u32
                    | ES_WANTRETURN as u32
                    | ES_AUTOHSCROLL as u32
                    | ES_AUTOVSCROLL as u32,
                8,
                header_h + 2,
                win_w - 16,
                win_h - header_h - 6,
                hwnd,
                ptr::null_mut(),
                hinst,
                ptr::null(),
            )
        };

        let this = Self {
            hwnd,
            edit_hwnd,
            win_x: wx,
            win_y: wy,
            win_w,
            win_h,
            header_h,
            dpi_scale: s,
            vscreen,
            font_size: font_size.clamp(14.0, 72.0),
            bold,
            has_pill,
            theme,
            dragging: false,
            drag_anchor: (0, 0),
            win_anchor: (wx, wy),
        };
        this.rebuild_edit_font();

        unsafe {
            if !edit_hwnd.is_null() {
                let orig = SetWindowLongPtrW(
                    edit_hwnd,
                    GWLP_WNDPROC,
                    edit_subclass_proc as *const () as isize,
                );
                ORIG_EDIT_PROC.with(|p| {
                    p.set(std::mem::transmute::<isize, WNDPROC>(orig));
                });
            }
            ShowWindow(hwnd, SW_SHOW);
            SetForegroundWindow(hwnd);
            if !edit_hwnd.is_null() {
                SetFocus(edit_hwnd);
            }
        }
        EDITOR_BUSY.with(|b| b.set(false));
        Ok(this)
    }

    fn rebuild_edit_font(&self) {
        unsafe {
            let font = CreateFontW(
                -(self.font_size.round() as i32),
                0,
                0,
                0,
                if self.bold { 700 } else { 400 },
                0,
                0,
                0,
                1,
                0,
                0,
                5, // CLEARTYPE_QUALITY
                0,
                wide_null("Segoe UI").as_ptr(),
            );
            let old_f = EDITOR_FONT.with(|f| f.replace(font));
            if !self.edit_hwnd.is_null() {
                SendMessageW(self.edit_hwnd, WM_SETFONT, font as WPARAM, 1);
            }
            if !old_f.is_null() {
                DeleteObject(old_f);
            }
        }
    }

    pub fn read_text(&self) -> String {
        if self.edit_hwnd.is_null() {
            return String::new();
        }
        unsafe {
            let len = GetWindowTextLengthW(self.edit_hwnd);
            if len <= 0 {
                return String::new();
            }
            let mut buf = vec![0u16; (len + 1) as usize];
            let got = GetWindowTextW(self.edit_hwnd, buf.as_mut_ptr(), len + 1);
            String::from_utf16_lossy(&buf[..got.max(0) as usize])
        }
    }

    pub fn toggle_bold(&mut self) -> bool {
        self.bold = !self.bold;
        self.rebuild_edit_font();
        self.auto_resize();
        unsafe { InvalidateRect(self.hwnd, ptr::null(), 1) };
        self.bold
    }

    pub fn toggle_pill(&mut self) -> bool {
        self.has_pill = !self.has_pill;
        unsafe { InvalidateRect(self.hwnd, ptr::null(), 1) };
        self.has_pill
    }

    pub fn adjust_font_size(&mut self, steps: f32) {
        self.font_size = (self.font_size + steps * 2.5).clamp(14.0, 72.0);
        self.rebuild_edit_font();
        self.auto_resize();
        unsafe { InvalidateRect(self.hwnd, ptr::null(), 1) };
    }

    pub fn auto_resize(&mut self) {
        let text = self.read_text();
        let (mw, mh) = if text.is_empty() {
            (240.0 * self.dpi_scale, self.font_size * 1.4)
        } else {
            measure_multiline_text(&text, self.font_size, "Segoe UI", self.bold)
        };
        let min_w = (280.0 * self.dpi_scale) as i32;
        let max_w = (760.0 * self.dpi_scale).min(self.vscreen.width as f32 - 40.0) as i32;
        let max_h = (420.0 * self.dpi_scale).min(self.vscreen.height as f32 - 80.0) as i32;

        let new_w = ((mw + 44.0 * self.dpi_scale).ceil() as i32).clamp(min_w, max_w.max(min_w));
        let edit_h = ((mh + 14.0 * self.dpi_scale).ceil() as i32)
            .clamp((self.font_size * 1.65) as i32, max_h);
        let new_h = self.header_h + edit_h + 6;
        if new_w != self.win_w || new_h != self.win_h {
            self.win_w = new_w;
            self.win_h = new_h;
            let (cx, cy) = self.vscreen.clamp_window_pos(self.win_x, self.win_y, new_w, new_h);
            self.win_x = cx;
            self.win_y = cy;
            unsafe {
                SetWindowPos(self.hwnd, HWND_TOPMOST, cx, cy, new_w, new_h, 0);
                if !self.edit_hwnd.is_null() {
                    SetWindowPos(
                        self.edit_hwnd,
                        ptr::null_mut(),
                        8,
                        self.header_h + 2,
                        new_w - 16,
                        edit_h,
                        0,
                    );
                }
                InvalidateRect(self.hwnd, ptr::null(), 1);
            }
        }
    }

    pub fn begin_drag(&mut self) {
        let mut pt = POINT { x: 0, y: 0 };
        unsafe { GetCursorPos(&mut pt) };
        self.dragging = true;
        self.drag_anchor = (pt.x, pt.y);
        self.win_anchor = (self.win_x, self.win_y);
        unsafe { SetCapture(self.hwnd) };
    }

    pub fn update_drag(&mut self) {
        if !self.dragging {
            return;
        }
        let mut pt = POINT { x: 0, y: 0 };
        unsafe { GetCursorPos(&mut pt) };
        let nx = self.win_anchor.0 + (pt.x - self.drag_anchor.0);
        let ny = self.win_anchor.1 + (pt.y - self.drag_anchor.1);
        let (cx, cy) = self.vscreen.clamp_window_pos(nx, ny, self.win_w, self.win_h);
        if cx != self.win_x || cy != self.win_y {
            self.win_x = cx;
            self.win_y = cy;
            unsafe {
                SetWindowPos(self.hwnd, HWND_TOPMOST, cx, cy, self.win_w, self.win_h, 0);
            }
        }
    }

    pub fn end_drag(&mut self) {
        if self.dragging {
            self.dragging = false;
            unsafe {
                ReleaseCapture();
                if !self.edit_hwnd.is_null() {
                    SetFocus(self.edit_hwnd);
                }
            }
        }
    }

    #[allow(clippy::not_unsafe_ptr_arg_deref)]
    pub fn paint_header(&self, hdc: HDC) {
        unsafe {
            let bg_ref = EDITOR_BG.with(|c| c.get());
            let body_brush = CreateSolidBrush(bg_ref);
            let full_rc = RECT {
                left: 0,
                top: 0,
                right: self.win_w,
                bottom: self.win_h,
            };
            FillRect(hdc, &full_rc, body_brush);
            DeleteObject(body_brush);

            let hdr_brush = CreateSolidBrush(rgb_to_colorref(self.theme.panel));
            let hdr_rc = RECT {
                left: 0,
                top: 0,
                right: self.win_w,
                bottom: self.header_h,
            };
            FillRect(hdc, &hdr_rc, hdr_brush);
            DeleteObject(hdr_brush);

            let acc_brush = CreateSolidBrush(rgb_to_colorref(self.theme.accent));
            let line_rc = RECT {
                left: 0,
                top: self.header_h - 1,
                right: self.win_w,
                bottom: self.header_h,
            };
            FillRect(hdc, &line_rc, acc_brush);
            DeleteObject(acc_brush);

            let hf = HEADER_FONT.with(|f| f.get());
            if !hf.is_null() {
                SelectObject(hdc, hf);
            }
            SetBkMode(hdc, TRANSPARENT as i32);
            SetTextColor(hdc, rgb_to_colorref(self.theme.text));

            let b_tag = if self.bold { "[B ✓]" } else { "[B]" };
            let p_tag = if self.has_pill { "[Pill ✓]" } else { "[Pill]" };
            let info = format!(
                "{}px  •  Ctrl+B {}  •  Ctrl+P {}  •  Enter ✓  Shift+Enter ↵",
                self.font_size.round() as i32,
                b_tag,
                p_tag
            );
            let info_w: Vec<u16> = info.encode_utf16().collect();
            TextOutW(hdc, 10, (self.header_h - (14.0 * self.dpi_scale) as i32) / 2, info_w.as_ptr(), info_w.len() as i32);
        }
    }

    pub fn take_result(&self) -> Option<TextEditorResult> {
        let raw = self.read_text();
        let normalized = raw.replace("\r\n", "\n");
        let trimmed = normalized.trim_end();
        if trimmed.is_empty() {
            return None;
        }
        let (mw, mh) = measure_multiline_text(trimmed, self.font_size, "Segoe UI", self.bold);
        // Align committed text directly to the visible text origin inside the editor.
        let canvas_x = (self.win_x + 8 - self.vscreen.x) as f32;
        let canvas_y = (self.win_y + self.header_h + 2 - self.vscreen.y) as f32;
        Some(TextEditorResult {
            canvas_x,
            canvas_y,
            text: trimmed.to_string(),
            font_size: self.font_size,
            bold: self.bold,
            has_pill: self.has_pill,
            measured_w: mw,
            measured_h: mh,
        })
    }
}

impl Drop for TextEditorWindow {
    fn drop(&mut self) {
        EDITOR_BUSY.with(|b| b.set(true));
        unsafe {
            if !self.hwnd.is_null() {
                DestroyWindow(self.hwnd);
            }
            let b = EDITOR_BRUSH.with(|b| b.replace(ptr::null_mut()));
            if !b.is_null() {
                DeleteObject(b);
            }
            let f = EDITOR_FONT.with(|f| f.replace(ptr::null_mut()));
            if !f.is_null() {
                DeleteObject(f);
            }
            let hf = HEADER_FONT.with(|f| f.replace(ptr::null_mut()));
            if !hf.is_null() {
                DeleteObject(hf);
            }
        }
        EDITOR_BUSY.with(|b| b.set(false));
    }
}
