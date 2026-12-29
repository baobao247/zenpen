use crate::config::SpotlightStyle;
use crate::win32::{register_window_class, wide_null, LayeredSurface, VirtualScreen};
use std::ptr;
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use tiny_skia::{
    Color, FillRule, GradientStop, Paint, PathBuilder, Pixmap, Point, RadialGradient, SpreadMode,
    Stroke, Transform,
};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC,
    SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, SRCCOPY,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos, PeekMessageW,
    SetWindowPos, ShowWindow, TranslateMessage, HWND_TOPMOST, MSG, PM_REMOVE, SWP_NOACTIVATE,
    SWP_NOREDRAW, SWP_NOSIZE, SW_HIDE, SW_SHOWNOACTIVATE, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

const CLASS_NAME: &str = "ZenPen_SpotlightWnd_V2";
const WDA_EXCLUDEFROMCAPTURE: u32 = 0x0000_0011;

type DwmFlushFn = unsafe extern "system" fn() -> i32;
type SetWindowDisplayAffinityFn = unsafe extern "system" fn(HWND, u32) -> i32;

fn load_dwm_flush() -> Option<DwmFlushFn> {
    unsafe {
        let lib = LoadLibraryW(wide_null("dwmapi.dll").as_ptr());
        if lib.is_null() {
            return None;
        }
        let proc = GetProcAddress(lib, c"DwmFlush".as_ptr() as *const u8)?;
        Some(std::mem::transmute::<
            unsafe extern "system" fn() -> isize,
            DwmFlushFn,
        >(proc))
    }
}

fn exclude_window_from_capture(hwnd: HWND) {
    unsafe {
        let lib = LoadLibraryW(wide_null("user32.dll").as_ptr());
        if lib.is_null() {
            return;
        }
        if let Some(proc) = GetProcAddress(lib, c"SetWindowDisplayAffinity".as_ptr() as *const u8) {
            let f: SetWindowDisplayAffinityFn = std::mem::transmute(proc);
            f(hwnd, WDA_EXCLUDEFROMCAPTURE);
        }
    }
}

struct SpotlightShared {
    enabled: bool,
    temp_hidden: bool,
    quit: bool,
    style: SpotlightStyle,
    radius_px: f32,
    zoom: f32,
    color: [u8; 4],
    dpi_scale: f32,
    vscreen: VirtualScreen,
    dirty_graphic: bool,
}

pub struct SpotlightWindow {
    shared: Arc<(Mutex<SpotlightShared>, Condvar)>,
    thread: Option<JoinHandle<()>>,
}

unsafe extern "system" fn spotlight_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn render_halo_pixmap(size: i32, radius: f32, color: [u8; 4], dpi_scale: f32) -> Pixmap {
    let mut pm = Pixmap::new(size as u32, size as u32).unwrap();
    let c = size as f32 * 0.5;
    let outer_r = (radius + 14.0 * dpi_scale).min(c - 1.0);

    let stops = vec![
        GradientStop::new(
            0.0,
            Color::from_rgba8(color[0], color[1], color[2], (color[3] as f32 * 0.65) as u8),
        ),
        GradientStop::new(
            0.72,
            Color::from_rgba8(color[0], color[1], color[2], (color[3] as f32 * 0.48) as u8),
        ),
        GradientStop::new(0.90, Color::from_rgba8(color[0], color[1], color[2], 24)),
        GradientStop::new(1.0, Color::TRANSPARENT),
    ];
    if let Some(grad) = RadialGradient::new(
        Point::from_xy(c, c),
        Point::from_xy(c, c),
        outer_r.max(4.0),
        stops,
        SpreadMode::Pad,
        Transform::identity(),
    ) {
        let mut pb = PathBuilder::new();
        pb.push_circle(c, c, outer_r);
        if let Some(p) = pb.finish() {
            let paint = Paint {
                shader: grad,
                anti_alias: true,
                ..Paint::default()
            };
            pm.fill_path(&p, &paint, FillRule::Winding, Transform::identity(), None);
        }
    }

    let mut ring_pb = PathBuilder::new();
    ring_pb.push_circle(c, c, radius);
    if let Some(p) = ring_pb.finish() {
        let mut ring = Paint::default();
        ring.set_color(Color::from_rgba8(color[0], color[1], color[2], 230));
        ring.anti_alias = true;
        let st = Stroke {
            width: 2.0 * dpi_scale.max(1.0),
            ..Stroke::default()
        };
        pm.stroke_path(&p, &ring, &st, Transform::identity(), None);
    }
    pm
}

fn fill_stage_dim_bgra(
    bgra: &mut [u8],
    width: i32,
    height: i32,
    cx: i32,
    cy: i32,
    radius: f32,
) {
    let w = width as usize;
    let dim_alpha: u8 = 128;
    let r_inner = radius.max(18.0);
    let feather = 22.0f32;
    let r_outer = r_inner + feather;
    let r_in_sq = r_inner * r_inner;
    let r_out_sq = r_outer * r_outer;

    for y in 0..height {
        let dy = (y - cy) as f32;
        let dy_sq = dy * dy;
        let row = &mut bgra[(y as usize) * w * 4..((y as usize) + 1) * w * 4];
        if dy_sq >= r_out_sq {
            for px in row.as_chunks_mut::<4>().0.iter_mut() {
                px[0] = 0;
                px[1] = 0;
                px[2] = 0;
                px[3] = dim_alpha;
            }
            continue;
        }
        for (x, px) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let dx = (x as i32 - cx) as f32;
            let d_sq = dx * dx + dy_sq;
            let a = if d_sq <= r_in_sq {
                0
            } else if d_sq >= r_out_sq {
                dim_alpha
            } else {
                let t = ((d_sq.sqrt() - r_inner) / feather).clamp(0.0, 1.0);
                let s = t * t * (3.0 - 2.0 * t);
                (s * dim_alpha as f32).round() as u8
            };
            px[0] = 0;
            px[1] = 0;
            px[2] = 0;
            px[3] = a;
        }
    }
}

/// Captures desktop region around `(cx, cy)` and renders a sleek circular zoomed loupe.
fn render_magnifier_frame(
    dst_bgra: &mut [u8],
    lens_size: i32,
    cx: i32,
    cy: i32,
    zoom: f32,
    ring_color: [u8; 4],
    dpi_scale: f32,
) {
    let src_w = ((lens_size as f32) / zoom.clamp(1.5, 4.0)).round().max(16.0) as i32;
    let src_h = src_w;
    let src_x = cx - src_w / 2;
    let src_y = cy - src_h / 2;

    let mut src_bgra = vec![0u8; (src_w as usize) * (src_h as usize) * 4];
    unsafe {
        let screen_dc = GetDC(ptr::null_mut());
        let mem_dc = CreateCompatibleDC(screen_dc);
        if !mem_dc.is_null() {
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: src_w,
                    biHeight: -src_h,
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
            let hbm = CreateDIBSection(
                screen_dc,
                &bmi,
                DIB_RGB_COLORS,
                &mut bits,
                ptr::null_mut(),
                0,
            );
            if !hbm.is_null() && !bits.is_null() {
                let old = SelectObject(mem_dc, hbm);
                BitBlt(mem_dc, 0, 0, src_w, src_h, screen_dc, src_x, src_y, SRCCOPY);
                let slice = std::slice::from_raw_parts(bits as *const u8, src_bgra.len());
                src_bgra.copy_from_slice(slice);
                SelectObject(mem_dc, old);
                DeleteObject(hbm);
            }
            DeleteDC(mem_dc);
        }
        ReleaseDC(ptr::null_mut(), screen_dc);
    }

    let sz = lens_size as usize;
    let half = lens_size as f32 * 0.5;
    let ring_w = 3.0 * dpi_scale.max(1.0);
    let inner_r = half - ring_w - 1.5;
    let outer_r = half - 1.0;

    for y in 0..sz {
        let dy = y as f32 + 0.5 - half;
        for x in 0..sz {
            let dx = x as f32 + 0.5 - half;
            let dist = (dx * dx + dy * dy).sqrt();
            let di = (y * sz + x) * 4;
            if dist > outer_r {
                dst_bgra[di] = 0;
                dst_bgra[di + 1] = 0;
                dst_bgra[di + 2] = 0;
                dst_bgra[di + 3] = 0;
                continue;
            }
            if dist >= inner_r {
                // Smooth antialiased ring border.
                let edge_aa = (outer_r - dist).clamp(0.0, 1.0);
                let a = (edge_aa * 245.0).round() as u8;
                let af = a as f32 / 255.0;
                dst_bgra[di] = (ring_color[2] as f32 * af) as u8;
                dst_bgra[di + 1] = (ring_color[1] as f32 * af) as u8;
                dst_bgra[di + 2] = (ring_color[0] as f32 * af) as u8;
                dst_bgra[di + 3] = a;
                continue;
            }

            // Crisp nearest-center zoom with subtle center reticle dot.
            if dist <= 2.2 * dpi_scale.max(1.0) {
                dst_bgra[di] = ring_color[2];
                dst_bgra[di + 1] = ring_color[1];
                dst_bgra[di + 2] = ring_color[0];
                dst_bgra[di + 3] = 255;
                continue;
            }

            let sx = (((x as f32) / lens_size as f32) * src_w as f32)
                .floor()
                .clamp(0.0, (src_w - 1) as f32) as usize;
            let sy = (((y as f32) / lens_size as f32) * src_h as f32)
                .floor()
                .clamp(0.0, (src_h - 1) as f32) as usize;
            let si = (sy * src_w as usize + sx) * 4;
            dst_bgra[di] = src_bgra[si];
            dst_bgra[di + 1] = src_bgra[si + 1];
            dst_bgra[di + 2] = src_bgra[si + 2];
            dst_bgra[di + 3] = 255;
        }
    }
}

fn spotlight_thread_main(shared: Arc<(Mutex<SpotlightShared>, Condvar)>) {
    if register_window_class(CLASS_NAME, Some(spotlight_proc)).is_err() {
        return;
    }
    let hinst = unsafe { GetModuleHandleW(ptr::null()) };
    let ex_style = WS_EX_LAYERED
        | WS_EX_TRANSPARENT
        | WS_EX_TOPMOST
        | WS_EX_NOACTIVATE
        | WS_EX_TOOLWINDOW;
    let hwnd = unsafe {
        CreateWindowExW(
            ex_style,
            wide_null(CLASS_NAME).as_ptr(),
            wide_null("ZenPen Spotlight").as_ptr(),
            WS_POPUP,
            -500,
            -500,
            128,
            128,
            ptr::null_mut(),
            ptr::null_mut(),
            hinst,
            ptr::null(),
        )
    };
    if hwnd.is_null() {
        return;
    }
    // Critical for Magnifier: prevents capturing the lens itself (zero feedback loop!).
    exclude_window_from_capture(hwnd);

    let dwm_flush = load_dwm_flush();
    let mut halo_surface: Option<LayeredSurface> = None;
    let mut stage_surface: Option<LayeredSurface> = None;
    let mut mag_surface: Option<LayeredSurface> = None;
    let mut visible = false;
    let mut last_cursor = (i32::MIN, i32::MIN);
    let mut halo_size = 128i32;
    let mut mag_size = 180i32;
    let mut frame_counter: u32 = 0;
    let mut active_style = SpotlightStyle::Halo;

    let (lock, cvar) = &*shared;
    loop {
        unsafe {
            let mut msg: MSG = std::mem::zeroed();
            while PeekMessageW(&mut msg, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        let snapshot = {
            let mut st = lock.lock().unwrap();
            while !st.quit && (!st.enabled || st.temp_hidden) {
                if visible {
                    unsafe { ShowWindow(hwnd, SW_HIDE) };
                    visible = false;
                    last_cursor = (i32::MIN, i32::MIN);
                    stage_surface = None;
                    mag_surface = None;
                }
                st = cvar.wait(st).unwrap();
            }
            if st.quit {
                break;
            }
            let dirty = st.dirty_graphic;
            st.dirty_graphic = false;
            (
                st.style,
                st.radius_px,
                st.zoom,
                st.color,
                st.dpi_scale,
                st.vscreen,
                dirty,
            )
        };

        let (style, radius_px, zoom, color, dpi_scale, vscreen, dirty) = snapshot;
        let style_changed = style != active_style;
        active_style = style;

        if dirty || style_changed || !visible {
            match style {
                SpotlightStyle::Halo => {
                    stage_surface = None;
                    mag_surface = None;
                    let r = (radius_px * dpi_scale).clamp(16.0, 88.0);
                    let needed = ((r * 2.0 + 34.0 * dpi_scale).ceil() as i32).max(64);
                    halo_size = needed;
                    let surf = halo_surface.get_or_insert_with(|| {
                        LayeredSurface::new(needed, needed).expect("halo surface")
                    });
                    let _ = surf.resize(needed, needed);
                    let pm = render_halo_pixmap(needed, r, color, dpi_scale);
                    surf.upload_rgba_full(pm.data());
                    let mut pt = POINT { x: 0, y: 0 };
                    unsafe { GetCursorPos(&mut pt) };
                    let half = halo_size / 2;
                    surf.present_full(hwnd, pt.x - half, pt.y - half);
                    last_cursor = (pt.x, pt.y);
                }
                SpotlightStyle::StageDim => {
                    halo_surface = None;
                    mag_surface = None;
                    let surf = stage_surface.get_or_insert_with(|| {
                        LayeredSurface::new(vscreen.width, vscreen.height).expect("stage surface")
                    });
                    let _ = surf.resize(vscreen.width, vscreen.height);
                    let mut pt = POINT { x: 0, y: 0 };
                    unsafe { GetCursorPos(&mut pt) };
                    let r = (radius_px * dpi_scale * 2.2).clamp(48.0, 220.0);
                    fill_stage_dim_bgra(
                        surf.pixels_mut(),
                        vscreen.width,
                        vscreen.height,
                        pt.x - vscreen.x,
                        pt.y - vscreen.y,
                        r,
                    );
                    surf.present_full(hwnd, vscreen.x, vscreen.y);
                    last_cursor = (pt.x, pt.y);
                }
                SpotlightStyle::Magnifier => {
                    halo_surface = None;
                    stage_surface = None;
                    let needed = ((176.0 * dpi_scale).round() as i32).clamp(120, 280);
                    mag_size = needed;
                    let surf = mag_surface.get_or_insert_with(|| {
                        LayeredSurface::new(needed, needed).expect("mag surface")
                    });
                    let _ = surf.resize(needed, needed);
                    let mut pt = POINT { x: 0, y: 0 };
                    unsafe { GetCursorPos(&mut pt) };
                    render_magnifier_frame(
                        surf.pixels_mut(),
                        mag_size,
                        pt.x,
                        pt.y,
                        zoom,
                        color,
                        dpi_scale,
                    );
                    let half = mag_size / 2;
                    surf.present_full(hwnd, pt.x - half, pt.y - half);
                    last_cursor = (pt.x, pt.y);
                }
            }
            if !visible {
                unsafe {
                    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                }
                visible = true;
            }
        }

        let mut pt = POINT { x: 0, y: 0 };
        if unsafe { GetCursorPos(&mut pt) } != 0 {
            let moved = pt.x != last_cursor.0 || pt.y != last_cursor.1;
            frame_counter = frame_counter.wrapping_add(1);
            match style {
                SpotlightStyle::Halo => {
                    if moved || frame_counter.is_multiple_of(12) {
                        let half = halo_size / 2;
                        unsafe {
                            SetWindowPos(
                                hwnd,
                                HWND_TOPMOST,
                                pt.x - half,
                                pt.y - half,
                                0,
                                0,
                                SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOREDRAW,
                            );
                        }
                        last_cursor = (pt.x, pt.y);
                    }
                }
                SpotlightStyle::StageDim => {
                    if moved {
                        if let Some(surf) = stage_surface.as_mut() {
                            let r = (radius_px * dpi_scale * 2.2).clamp(48.0, 220.0);
                            fill_stage_dim_bgra(
                                surf.pixels_mut(),
                                vscreen.width,
                                vscreen.height,
                                pt.x - vscreen.x,
                                pt.y - vscreen.y,
                                r,
                            );
                            surf.present_full(hwnd, vscreen.x, vscreen.y);
                            if frame_counter.is_multiple_of(12) {
                                unsafe {
                                    SetWindowPos(
                                        hwnd,
                                        HWND_TOPMOST,
                                        vscreen.x,
                                        vscreen.y,
                                        0,
                                        0,
                                        SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOREDRAW,
                                    );
                                }
                            }
                        }
                        last_cursor = (pt.x, pt.y);
                    }
                }
                SpotlightStyle::Magnifier => {
                    // Refresh live lens every frame when moving or every 4th frame for live video/canvas under lens.
                    if moved || frame_counter.is_multiple_of(4) {
                        if let Some(surf) = mag_surface.as_mut() {
                            render_magnifier_frame(
                                surf.pixels_mut(),
                                mag_size,
                                pt.x,
                                pt.y,
                                zoom,
                                color,
                                dpi_scale,
                            );
                            let half = mag_size / 2;
                            surf.present_full(hwnd, pt.x - half, pt.y - half);
                            if frame_counter.is_multiple_of(12) {
                                unsafe {
                                    SetWindowPos(
                                        hwnd,
                                        HWND_TOPMOST,
                                        pt.x - half,
                                        pt.y - half,
                                        0,
                                        0,
                                        SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOREDRAW,
                                    );
                                }
                            }
                        }
                        last_cursor = (pt.x, pt.y);
                    }
                }
            }
        }

        let flushed = match dwm_flush {
            Some(f) => unsafe { f() == 0 },
            None => false,
        };
        if !flushed {
            thread::sleep(Duration::from_millis(8));
        }
    }

    unsafe {
        DestroyWindow(hwnd);
    }
}

impl SpotlightWindow {
    pub fn new(
        radius_px: f32,
        zoom: f32,
        color: [u8; 4],
        style: SpotlightStyle,
        dpi_scale: f32,
        vscreen: VirtualScreen,
    ) -> Result<Self, &'static str> {
        let shared = Arc::new((
            Mutex::new(SpotlightShared {
                enabled: false,
                temp_hidden: false,
                quit: false,
                style,
                radius_px,
                zoom,
                color,
                dpi_scale: dpi_scale.max(1.0),
                vscreen,
                dirty_graphic: true,
            }),
            Condvar::new(),
        ));
        let shared_bg = Arc::clone(&shared);
        let thread = thread::Builder::new()
            .name("zenpen-spotlight".to_string())
            .spawn(move || spotlight_thread_main(shared_bg))
            .map_err(|_| "spawn spotlight thread failed")?;
        Ok(Self {
            shared,
            thread: Some(thread),
        })
    }

    pub fn update_style(
        &mut self,
        radius_px: f32,
        zoom: f32,
        color: [u8; 4],
        style: SpotlightStyle,
        dpi_scale: f32,
    ) {
        let (lock, cvar) = &*self.shared;
        if let Ok(mut st) = lock.lock() {
            st.radius_px = radius_px;
            st.zoom = zoom;
            st.color = color;
            st.style = style;
            st.dpi_scale = dpi_scale.max(1.0);
            st.dirty_graphic = true;
            cvar.notify_all();
        }
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        let (lock, cvar) = &*self.shared;
        if let Ok(mut st) = lock.lock() {
            st.enabled = enabled;
            cvar.notify_all();
        }
    }

    pub fn set_virtual_screen(&mut self, vscreen: VirtualScreen) {
        let (lock, cvar) = &*self.shared;
        if let Ok(mut st) = lock.lock() {
            st.vscreen = vscreen;
            st.dirty_graphic = true;
            cvar.notify_all();
        }
    }

    pub fn hide_temporarily(&self) {
        let (lock, cvar) = &*self.shared;
        if let Ok(mut st) = lock.lock() {
            st.temp_hidden = true;
            cvar.notify_all();
        }
    }

    pub fn restore_after_capture(&self) {
        let (lock, cvar) = &*self.shared;
        if let Ok(mut st) = lock.lock() {
            st.temp_hidden = false;
            cvar.notify_all();
        }
    }
}

impl Drop for SpotlightWindow {
    fn drop(&mut self) {
        {
            let (lock, cvar) = &*self.shared;
            if let Ok(mut st) = lock.lock() {
                st.quit = true;
                cvar.notify_all();
            }
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}
