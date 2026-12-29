use crate::config::{Language, Strings};
use crate::win32::wide_null;
use std::ptr;
use tiny_skia::{Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::Graphics::Gdi::{
    CreateBitmap, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
};
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, DestroyIcon, DestroyMenu, GetCursorPos,
    SetForegroundWindow, TrackPopupMenu, HICON, ICONINFO, MF_CHECKED, MF_SEPARATOR, MF_STRING,
    TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_NONOTIFY, TPM_RETURNCMD, WM_APP,
};

pub const WM_TRAY_CALLBACK: u32 = WM_APP + 77;
pub const TRAY_ICON_ID: u32 = 1001;

pub const MENU_TOGGLE_TOOLBAR: usize = 101;
pub const MENU_CURSOR_MODE: usize = 102;
pub const MENU_TOGGLE_INK: usize = 103;
pub const MENU_CLEAR: usize = 104;
pub const MENU_SETTINGS: usize = 105;
pub const MENU_LANG_VI: usize = 106;
pub const MENU_LANG_EN: usize = 107;
pub const MENU_OPEN_SHOTS: usize = 108;
pub const MENU_EXIT: usize = 109;
pub const MENU_PAGE_NEXT: usize = 110;
pub const MENU_TIMER_TOGGLE: usize = 111;
pub const MENU_TIMER_RESET: usize = 112;
pub const MENU_AUTO_FADE: usize = 113;

pub struct TrayIcon {
    hwnd: HWND,
    hicon: HICON,
    added: bool,
}

fn generate_pen_hicon() -> HICON {
    let size = 32usize;
    let mut pm = Pixmap::new(size as u32, size as u32).unwrap();

    // Rounded dark circle badge with vibrant sky-blue border + crisp white pen nib.
    let mut bg = PathBuilder::new();
    bg.push_circle(16.0, 16.0, 14.5);
    if let Some(p) = bg.finish() {
        let mut paint = Paint::default();
        paint.set_color(Color::from_rgba8(17, 24, 39, 255));
        paint.anti_alias = true;
        pm.fill_path(&p, &paint, FillRule::Winding, Transform::identity(), None);

        let mut border = Paint::default();
        border.set_color(Color::from_rgba8(56, 189, 248, 255));
        border.anti_alias = true;
        let st = Stroke {
            width: 2.0,
            ..Stroke::default()
        };
        pm.stroke_path(&p, &border, &st, Transform::identity(), None);
    }

    let mut pen = PathBuilder::new();
    pen.move_to(20.5, 8.5);
    pen.line_to(24.0, 12.0);
    pen.line_to(13.0, 23.0);
    pen.line_to(8.0, 24.0);
    pen.line_to(9.0, 19.0);
    pen.close();
    if let Some(p) = pen.finish() {
        let mut paint = Paint::default();
        paint.set_color(Color::from_rgba8(248, 250, 252, 255));
        paint.anti_alias = true;
        let st = Stroke {
            width: 2.0,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        pm.stroke_path(&p, &paint, &st, Transform::identity(), None);
    }

    // Accent dot
    let mut dot = PathBuilder::new();
    dot.push_circle(21.5, 22.0, 2.5);
    if let Some(p) = dot.finish() {
        let mut paint = Paint::default();
        paint.set_color(Color::from_rgba8(56, 189, 248, 255));
        paint.anti_alias = true;
        pm.fill_path(&p, &paint, FillRule::Winding, Transform::identity(), None);
    }

    unsafe {
        let screen_dc = GetDC(ptr::null_mut());
        let mem_dc = CreateCompatibleDC(screen_dc);
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size as i32,
                biHeight: -(size as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [std::mem::zeroed(); 1],
        };
        let mut bits: *mut std::ffi::c_void = ptr::null_mut();
        let hbm_color =
            CreateDIBSection(screen_dc, &bmi, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
        if !hbm_color.is_null() && !bits.is_null() {
            let dst = std::slice::from_raw_parts_mut(bits as *mut u8, size * size * 4);
            let src = pm.data();
            for (s, d) in src
                .as_chunks::<4>()
                .0
                .iter()
                .zip(dst.as_chunks_mut::<4>().0.iter_mut())
            {
                d[0] = s[2];
                d[1] = s[1];
                d[2] = s[0];
                d[3] = s[3];
            }
        }
        let mask_bytes = vec![0u8; (size * size) / 8];
        let hbm_mask = CreateBitmap(size as i32, size as i32, 1, 1, mask_bytes.as_ptr() as *const _);
        let ii = ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: hbm_mask,
            hbmColor: hbm_color,
        };
        let hicon = CreateIconIndirect(&ii);
        if !hbm_color.is_null() {
            DeleteObject(hbm_color);
        }
        if !hbm_mask.is_null() {
            DeleteObject(hbm_mask);
        }
        DeleteDC(mem_dc);
        ReleaseDC(ptr::null_mut(), screen_dc);
        hicon
    }
}

fn fill_tip(nid: &mut NOTIFYICONDATAW, text: &str) {
    let encoded: Vec<u16> = text.encode_utf16().collect();
    let max_len = nid.szTip.len().saturating_sub(1);
    let n = encoded.len().min(max_len);
    nid.szTip.fill(0);
    nid.szTip[..n].copy_from_slice(&encoded[..n]);
}

impl TrayIcon {
    pub fn new(hwnd: HWND, lang: Language) -> Self {
        let hicon = generate_pen_hicon();
        let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = TRAY_ICON_ID;
        nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        nid.uCallbackMessage = WM_TRAY_CALLBACK;
        nid.hIcon = hicon;
        fill_tip(&mut nid, Strings::for_lang(lang).tray_tooltip);
        let added = unsafe { Shell_NotifyIconW(NIM_ADD, &nid) != 0 };
        Self { hwnd, hicon, added }
    }

    pub fn update_language(&self, lang: Language) {
        if !self.added {
            return;
        }
        let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = self.hwnd;
        nid.uID = TRAY_ICON_ID;
        nid.uFlags = NIF_TIP;
        fill_tip(&mut nid, Strings::for_lang(lang).tray_tooltip);
        unsafe {
            Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    pub fn show_context_menu(
        &self,
        lang: Language,
        ghost_mode: bool,
        ink_hidden: bool,
        auto_fade_mode: bool,
    ) -> usize {
        let st = Strings::for_lang(lang);
        unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                return 0;
            }
            let add = |id: usize, text: &str, flags: u32| {
                let w = wide_null(text);
                AppendMenuW(menu, flags, id, w.as_ptr());
            };

            add(
                MENU_TOGGLE_TOOLBAR,
                if ghost_mode {
                    st.tray_show_toolbar
                } else {
                    st.tray_hide_toolbar
                },
                MF_STRING,
            );
            add(MENU_CURSOR_MODE, st.tray_cursor_mode, MF_STRING);
            add(
                MENU_TOGGLE_INK,
                if ink_hidden {
                    st.tray_show_ink
                } else {
                    st.tray_hide_ink
                },
                MF_STRING,
            );
            add(MENU_CLEAR, st.tray_clear, MF_STRING);
            AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
            add(MENU_PAGE_NEXT, st.tray_page_next, MF_STRING);
            add(
                MENU_AUTO_FADE,
                st.tray_auto_fade,
                MF_STRING | if auto_fade_mode { MF_CHECKED } else { 0 },
            );
            add(MENU_TIMER_TOGGLE, st.tray_timer_toggle, MF_STRING);
            add(MENU_TIMER_RESET, st.tray_timer_reset, MF_STRING);
            AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
            add(MENU_SETTINGS, st.tray_settings, MF_STRING);
            add(MENU_OPEN_SHOTS, st.tray_open_screenshots, MF_STRING);
            AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
            add(
                MENU_LANG_VI,
                st.tray_lang_vi,
                MF_STRING | if lang == Language::Vi { MF_CHECKED } else { 0 },
            );
            add(
                MENU_LANG_EN,
                st.tray_lang_en,
                MF_STRING | if lang == Language::En { MF_CHECKED } else { 0 },
            );
            AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
            add(MENU_EXIT, st.tray_exit, MF_STRING);

            let mut pt = POINT { x: 0, y: 0 };
            GetCursorPos(&mut pt);
            SetForegroundWindow(self.hwnd);
            let cmd = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_NONOTIFY | TPM_LEFTALIGN | TPM_BOTTOMALIGN,
                pt.x,
                pt.y,
                0,
                self.hwnd,
                ptr::null(),
            );
            DestroyMenu(menu);
            cmd as usize
        }
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        if self.added {
            let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = self.hwnd;
            nid.uID = TRAY_ICON_ID;
            unsafe {
                Shell_NotifyIconW(NIM_DELETE, &nid);
            }
        }
        if !self.hicon.is_null() {
            unsafe {
                DestroyIcon(self.hicon);
            }
        }
    }
}
