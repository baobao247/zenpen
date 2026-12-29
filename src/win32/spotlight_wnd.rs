use crate::win32::{register_window_class, wide_null, LayeredSurface};
use std::ptr;
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Stroke, Transform};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, KillTimer, SetTimer,
    SetWindowPos, ShowWindow, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOSIZE, SW_HIDE, SW_SHOWNOACTIVATE,
    WM_TIMER, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
    WS_POPUP,
};

const CLASS_NAME: &str = "ZenPen_SpotlightWnd";
const TIMER_SPOTLIGHT: usize = 4001;

pub struct SpotlightWindow {
    pub hwnd: HWND,
    surface: LayeredSurface,
    size: i32,
    enabled: bool,
    last_pos: (i32, i32),
}

unsafe extern "system" fn spotlight_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_TIMER && wparam == TIMER_SPOTLIGHT {
        let mut pt = POINT { x: 0, y: 0 };
        if GetCursorPos(&mut pt) != 0 {
            let mut rc = windows_sys::Win32::Foundation::RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            if windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd, &mut rc) != 0 {
                let size = rc.right - rc.left;
                let half = size / 2;
                let tx = pt.x - half;
                let ty = pt.y - half;
                if tx != rc.left || ty != rc.top {
                    SetWindowPos(
                        hwnd,
                        HWND_TOPMOST,
                        tx,
                        ty,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                }
            }
        }
        return 0;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

impl SpotlightWindow {
    pub fn new(radius_px: f32, color: [u8; 4], dpi_scale: f32) -> Result<Self, &'static str> {
        register_window_class(CLASS_NAME, Some(spotlight_proc))
            .map_err(|_| "register spotlight class failed")?;
        let r_scaled = (radius_px * dpi_scale).clamp(16.0, 96.0);
        let size = ((r_scaled * 2.0 + 24.0 * dpi_scale).ceil() as i32).max(64);
        let class_w = wide_null(CLASS_NAME);
        let title_w = wide_null("ZenPen Spotlight");
        let hinst = unsafe { GetModuleHandleW(ptr::null()) };
        let ex_style = WS_EX_LAYERED
            | WS_EX_TRANSPARENT
            | WS_EX_TOPMOST
            | WS_EX_NOACTIVATE
            | WS_EX_TOOLWINDOW;
        let hwnd = unsafe {
            CreateWindowExW(
                ex_style,
                class_w.as_ptr(),
                title_w.as_ptr(),
                WS_POPUP,
                -size * 2,
                -size * 2,
                size,
                size,
                ptr::null_mut(),
                ptr::null_mut(),
                hinst,
                ptr::null(),
            )
        };
        if hwnd.is_null() {
            return Err("CreateWindowExW spotlight failed");
        }
        let surface = LayeredSurface::new(size, size)?;
        let mut this = Self {
            hwnd,
            surface,
            size,
            enabled: false,
            last_pos: (i32::MIN, i32::MIN),
        };
        this.render_graphic(radius_px, color, dpi_scale);
        Ok(this)
    }

    pub fn render_graphic(&mut self, radius_px: f32, color: [u8; 4], dpi_scale: f32) {
        let r = (radius_px * dpi_scale).clamp(16.0, 96.0);
        let needed = ((r * 2.0 + 24.0 * dpi_scale).ceil() as i32).max(64);
        if needed != self.size {
            self.size = needed;
            let _ = self.surface.resize(needed, needed);
            unsafe {
                SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    needed,
                    needed,
                    windows_sys::Win32::UI::WindowsAndMessaging::SWP_NOMOVE | SWP_NOACTIVATE,
                );
            }
        }

        let mut pm = Pixmap::new(self.size as u32, self.size as u32).unwrap();
        let c = self.size as f32 * 0.5;

        // Soft translucent halo disc
        let mut pb = PathBuilder::new();
        pb.push_circle(c, c, r);
        if let Some(p) = pb.finish() {
            let mut fill = Paint::default();
            fill.set_color(Color::from_rgba8(
                color[0],
                color[1],
                color[2],
                color[3].min(170),
            ));
            fill.anti_alias = true;
            pm.fill_path(&p, &fill, FillRule::Winding, Transform::identity(), None);

            let mut ring = Paint::default();
            ring.set_color(Color::from_rgba8(color[0], color[1], color[2], 220));
            ring.anti_alias = true;
            let st = Stroke {
                width: 2.0 * dpi_scale.max(1.0),
                ..Stroke::default()
            };
            pm.stroke_path(&p, &ring, &st, Transform::identity(), None);
        }

        self.surface.upload_rgba_full(pm.data());
        let (x, y) = if self.last_pos.0 > i32::MIN + 1000 {
            self.last_pos
        } else {
            (-self.size * 2, -self.size * 2)
        };
        self.surface.present_full(self.hwnd, x, y);
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        if self.enabled == enabled {
            return;
        }
        self.enabled = enabled;
        unsafe {
            if enabled {
                let mut pt = POINT { x: 0, y: 0 };
                GetCursorPos(&mut pt);
                let half = self.size / 2;
                let tx = pt.x - half;
                let ty = pt.y - half;
                self.last_pos = (tx, ty);
                SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    tx,
                    ty,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOACTIVATE,
                );
                ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                SetTimer(self.hwnd, TIMER_SPOTLIGHT, 16, None);
            } else {
                KillTimer(self.hwnd, TIMER_SPOTLIGHT);
                ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }

    pub fn hide_temporarily(&self) {
        if self.enabled {
            unsafe { ShowWindow(self.hwnd, SW_HIDE) };
        }
    }

    pub fn restore_after_capture(&self) {
        if self.enabled {
            unsafe { ShowWindow(self.hwnd, SW_SHOWNOACTIVATE) };
        }
    }
}

impl Drop for SpotlightWindow {
    fn drop(&mut self) {
        unsafe {
            KillTimer(self.hwnd, TIMER_SPOTLIGHT);
            if !self.hwnd.is_null() {
                DestroyWindow(self.hwnd);
            }
        }
    }
}
