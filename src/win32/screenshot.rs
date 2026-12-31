use crate::renderer::text::{draw_text_onto_pixmap, measure_text};
use crate::renderer::canvas::render_rounded_rect;
use crate::win32::VirtualScreen;
use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::ptr;
use std::time::{SystemTime, UNIX_EPOCH};
use tiny_skia::{Color, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC,
    SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, SRCCOPY,
};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows_sys::Win32::UI::WindowsAndMessaging::HWND_TOPMOST;
use windows_sys::Win32::Foundation::HWND;

const CF_DIB: u32 = 8;

/// Frozen full-screen snapshot taken before entering the region snip overlay.
pub struct ScreenSnapshot {
    pub width: i32,
    pub height: i32,
    /// Top-down 32-bit BGRA pixels.
    pub bgra: Vec<u8>,
}

impl ScreenSnapshot {
    pub fn capture_virtual_screen(vs: VirtualScreen) -> Result<Self, &'static str> {
        let w = vs.width.max(1);
        let h = vs.height.max(1);
        unsafe {
            let screen_dc = GetDC(ptr::null_mut());
            let mem_dc = CreateCompatibleDC(screen_dc);
            if mem_dc.is_null() {
                ReleaseDC(ptr::null_mut(), screen_dc);
                return Err("CreateCompatibleDC failed");
            }
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h, // top-down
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
            if hbm.is_null() || bits.is_null() {
                DeleteDC(mem_dc);
                ReleaseDC(ptr::null_mut(), screen_dc);
                return Err("CreateDIBSection failed");
            }
            let old = SelectObject(mem_dc, hbm);
            let ok = BitBlt(mem_dc, 0, 0, w, h, screen_dc, vs.x, vs.y, SRCCOPY);
            let mut bgra = vec![0u8; (w as usize) * (h as usize) * 4];
            if ok != 0 {
                let src = std::slice::from_raw_parts(bits as *const u8, bgra.len());
                bgra.copy_from_slice(src);
                // Ensure opaque alpha on desktop captures.
                for px in bgra.as_chunks_mut::<4>().0.iter_mut() {
                    px[3] = 255;
                }
            }
            SelectObject(mem_dc, old);
            DeleteObject(hbm);
            DeleteDC(mem_dc);
            ReleaseDC(ptr::null_mut(), screen_dc);
            if ok == 0 {
                return Err("BitBlt failed");
            }
            Ok(Self {
                width: w,
                height: h,
                bgra,
            })
        }
    }

    /// Crops `(x0, y0, x1, y1)` into an RGBA buffer (for PNG export) and a BGRA buffer (for CF_DIB).
    pub fn crop(&self, x0: i32, y0: i32, x1: i32, y1: i32) -> Option<(u32, u32, Vec<u8>)> {
        let lx = x0.min(x1).clamp(0, self.width);
        let rx = x0.max(x1).clamp(0, self.width);
        let ty = y0.min(y1).clamp(0, self.height);
        let by = y0.max(y1).clamp(0, self.height);
        let cw = (rx - lx) as usize;
        let ch = (by - ty) as usize;
        if cw < 2 || ch < 2 {
            return None;
        }
        let sw = self.width as usize;
        let mut rgba = vec![0u8; cw * ch * 4];
        for row in 0..ch {
            let src_y = ty as usize + row;
            for col in 0..cw {
                let src_i = (src_y * sw + (lx as usize + col)) * 4;
                let dst_i = (row * cw + col) * 4;
                rgba[dst_i] = self.bgra[src_i + 2];
                rgba[dst_i + 1] = self.bgra[src_i + 1];
                rgba[dst_i + 2] = self.bgra[src_i];
                rgba[dst_i + 3] = 255;
            }
        }
        Some((cw as u32, ch as u32, rgba))
    }
}

/// Renders the dimmed snipping overlay with bright cutout + sky-blue border + W×H pixel badge.
pub fn render_snip_overlay(
    dst_bgra: &mut [u8],
    snap: &ScreenSnapshot,
    drag_start: Option<(f32, f32)>,
    drag_cur: (f32, f32),
    hint: &str,
    dpi_scale: f32,
) {
    let w = snap.width as usize;
    let h = snap.height as usize;

    let sel = drag_start.map(|s| {
        let x0 = s.0.min(drag_cur.0).round() as i32;
        let y0 = s.1.min(drag_cur.1).round() as i32;
        let x1 = s.0.max(drag_cur.0).round() as i32;
        let y1 = s.1.max(drag_cur.1).round() as i32;
        (x0.clamp(0, snap.width), y0.clamp(0, snap.height), x1.clamp(0, snap.width), y1.clamp(0, snap.height))
    });

    // Write dimmed snapshot (50% brightness) into BGRA DIB, keeping selected cutout at 100%.
    for y in 0..h {
        let row_off = y * w * 4;
        for x in 0..w {
            let i = row_off + x * 4;
            let inside = if let Some((x0, y0, x1, y1)) = sel {
                (x as i32) >= x0 && (x as i32) < x1 && (y as i32) >= y0 && (y as i32) < y1
            } else {
                false
            };
            if inside {
                dst_bgra[i] = snap.bgra[i];
                dst_bgra[i + 1] = snap.bgra[i + 1];
                dst_bgra[i + 2] = snap.bgra[i + 2];
                dst_bgra[i + 3] = 255;
            } else {
                dst_bgra[i] = (snap.bgra[i] as u16 * 120 / 255) as u8;
                dst_bgra[i + 1] = (snap.bgra[i + 1] as u16 * 120 / 255) as u8;
                dst_bgra[i + 2] = (snap.bgra[i + 2] as u16 * 120 / 255) as u8;
                dst_bgra[i + 3] = 255;
            }
        }
    }

    // Draw crisp UI chrome (border, W×H badge, hint pill) on top using tiny-skia.
    let mut ui = Pixmap::new(snap.width as u32, snap.height as u32).unwrap();
    if let Some((x0, y0, x1, y1)) = sel {
        if x1 - x0 >= 2 && y1 - y0 >= 2 {
            if let Some(rect) = Rect::from_ltrb(x0 as f32, y0 as f32, x1 as f32, y1 as f32) {
                let mut pb = PathBuilder::new();
                pb.push_rect(rect);
                if let Some(p) = pb.finish() {
                    let mut paint = Paint::default();
                    paint.set_color_rgba8(56, 189, 248, 255);
                    let st = Stroke {
                        width: 2.0 * dpi_scale.max(1.0),
                        ..Stroke::default()
                    };
                    ui.stroke_path(&p, &paint, &st, Transform::identity(), None);
                }
            }
            // Crisp L-shaped corner brackets for pixel-accurate framing.
            let arm = (14.0 * dpi_scale.max(1.0))
                .min(((x1 - x0) as f32) * 0.35)
                .min(((y1 - y0) as f32) * 0.35);
            let mut bpb = PathBuilder::new();
            let (fx0, fy0, fx1, fy1) = (x0 as f32, y0 as f32, x1 as f32, y1 as f32);
            bpb.move_to(fx0, fy0 + arm); bpb.line_to(fx0, fy0); bpb.line_to(fx0 + arm, fy0);
            bpb.move_to(fx1 - arm, fy0); bpb.line_to(fx1, fy0); bpb.line_to(fx1, fy0 + arm);
            bpb.move_to(fx0, fy1 - arm); bpb.line_to(fx0, fy1); bpb.line_to(fx0 + arm, fy1);
            bpb.move_to(fx1 - arm, fy1); bpb.line_to(fx1, fy1); bpb.line_to(fx1, fy1 - arm);
            if let Some(bp) = bpb.finish() {
                let mut bp_paint = Paint { anti_alias: false, ..Paint::default() };
                bp_paint.set_color_rgba8(248, 250, 252, 245);
                ui.stroke_path(
                    &bp,
                    &bp_paint,
                    &Stroke {
                        width: 3.0 * dpi_scale.max(1.0),
                        ..Stroke::default()
                    },
                    Transform::identity(),
                    None,
                );
            }
            let badge = format!("{} × {}", x1 - x0, y1 - y0);
            let fs = 12.5 * dpi_scale.max(1.0);
            let (tw, th) = measure_text(&badge, fs, "Segoe UI");
            let bw = tw + 16.0 * dpi_scale;
            let bh = th + 8.0 * dpi_scale;
            let bx = x0 as f32;
            let by = if (y0 as f32) > bh + 10.0 {
                y0 as f32 - bh - 6.0
            } else {
                y1 as f32 + 6.0
            };
            render_rounded_rect(
                &mut ui,
                bx,
                by,
                bw,
                bh,
                6.0 * dpi_scale,
                Color::from_rgba8(15, 23, 42, 235),
                Some((Color::from_rgba8(56, 189, 248, 180), 1.0)),
            );
            draw_text_onto_pixmap(
                &mut ui,
                &badge,
                bx + 8.0 * dpi_scale,
                by + 4.0 * dpi_scale,
                fs,
                [248, 250, 252, 255],
                "Segoe UI",
            );
        }
    } else {
        // Subtle live crosshair guide before dragging for pixel-aligned crops.
        if drag_cur.0 >= 0.0
            && drag_cur.1 >= 0.0
            && drag_cur.0 <= snap.width as f32
            && drag_cur.1 <= snap.height as f32
        {
            let mut ch_pb = PathBuilder::new();
            ch_pb.move_to(0.0, drag_cur.1);
            ch_pb.line_to(snap.width as f32, drag_cur.1);
            ch_pb.move_to(drag_cur.0, 0.0);
            ch_pb.line_to(drag_cur.0, snap.height as f32);
            if let Some(ch_p) = ch_pb.finish() {
                let mut ch_paint = Paint { anti_alias: false, ..Paint::default() };
                ch_paint.set_color_rgba8(56, 189, 248, 130);
                ui.stroke_path(
                    &ch_p,
                    &ch_paint,
                    &Stroke {
                        width: 1.0 * dpi_scale.max(1.0),
                        ..Stroke::default()
                    },
                    Transform::identity(),
                    None,
                );
            }
        }
        // Top-center subtle instruction pill.
        let fs = 13.5 * dpi_scale.max(1.0);
        let (tw, th) = measure_text(hint, fs, "Segoe UI");
        let bw = tw + 28.0 * dpi_scale;
        let bh = th + 14.0 * dpi_scale;
        let bx = (snap.width as f32 - bw) * 0.5;
        let by = 28.0 * dpi_scale;
        render_rounded_rect(
            &mut ui,
            bx,
            by,
            bw,
            bh,
            bh * 0.5,
            Color::from_rgba8(15, 23, 42, 235),
            Some((Color::from_rgba8(56, 189, 248, 150), 1.0)),
        );
        draw_text_onto_pixmap(
            &mut ui,
            hint,
            bx + 14.0 * dpi_scale,
            by + 7.0 * dpi_scale,
            fs,
            [248, 250, 252, 255],
            "Segoe UI",
        );
    }

    // Composite UI layer (RGBA) over dst_bgra (BGRA).
    let ui_data = ui.data();
    for (u, d) in ui_data
        .as_chunks::<4>()
        .0
        .iter()
        .zip(dst_bgra.as_chunks_mut::<4>().0.iter_mut())
    {
        let sa = u[3] as u32;
        if sa == 0 {
            continue;
        }
        let inv = 255 - sa;
        let sr = u[0] as u32;
        let sg = u[1] as u32;
        let sb = u[2] as u32;
        d[0] = (sb + (d[0] as u32 * inv + 127) / 255).min(255) as u8;
        d[1] = (sg + (d[1] as u32 * inv + 127) / 255).min(255) as u8;
        d[2] = (sr + (d[2] as u32 * inv + 127) / 255).min(255) as u8;
        d[3] = 255;
    }
}

pub fn save_rgba_png(dir: &str, width: u32, height: u32, rgba: &[u8]) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let stamp = unix_timestamp_string();
    let filename = format!("ZenPen_{stamp}.png");
    let path = Path::new(dir).join(filename);
    let file = File::create(&path).map_err(|e| e.to_string())?;
    let writer = BufWriter::new(file);
    let mut encoder = png::Encoder::new(writer, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut png_writer = encoder.write_header().map_err(|e| e.to_string())?;
    png_writer.write_image_data(rgba).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Copies an RGBA image to the Windows Clipboard as a bottom-up 32-bit `CF_DIB`.
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub fn copy_rgba_to_clipboard(owner: HWND, width: u32, height: u32, rgba: &[u8]) -> bool {
    let header_size = std::mem::size_of::<BITMAPINFOHEADER>();
    let row_bytes = (width as usize) * 4;
    let img_bytes = row_bytes * (height as usize);
    let total = header_size + img_bytes;

    unsafe {
        let hmem = GlobalAlloc(GMEM_MOVEABLE, total);
        if hmem.is_null() {
            return false;
        }
        let ptr_mem = GlobalLock(hmem) as *mut u8;
        if ptr_mem.is_null() {
            windows_sys::Win32::Foundation::GlobalFree(hmem);
            return false;
        }
        let bih = BITMAPINFOHEADER {
            biSize: header_size as u32,
            biWidth: width as i32,
            biHeight: height as i32, // bottom-up DIB for maximum app compatibility
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: img_bytes as u32,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        };
        ptr::copy_nonoverlapping(&bih as *const _ as *const u8, ptr_mem, header_size);
        let dst = std::slice::from_raw_parts_mut(ptr_mem.add(header_size), img_bytes);
        let h = height as usize;
        let w = width as usize;
        for y in 0..h {
            let src_y = h - 1 - y;
            for x in 0..w {
                let si = (src_y * w + x) * 4;
                let di = (y * w + x) * 4;
                dst[di] = rgba[si + 2];
                dst[di + 1] = rgba[si + 1];
                dst[di + 2] = rgba[si];
                dst[di + 3] = 255;
            }
        }
        GlobalUnlock(hmem);

        if OpenClipboard(owner) == 0 {
            windows_sys::Win32::Foundation::GlobalFree(hmem);
            return false;
        }
        EmptyClipboard();
        let res = SetClipboardData(CF_DIB, hmem);
        CloseClipboard();
        if res.is_null() {
            windows_sys::Win32::Foundation::GlobalFree(hmem);
            return false;
        }
        // Keep compiler happy about unused constant if needed.
        let _ = HWND_TOPMOST;
        true
    }
}

fn unix_timestamp_string() -> String {
    // Format local Windows time via GetLocalTime for readable filenames.
    #[repr(C)]
    #[derive(Default)]
    struct SystemTimeWin {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }
    extern "system" {
        fn GetLocalTime(st: *mut SystemTimeWin);
    }
    let mut st = SystemTimeWin::default();
    unsafe { GetLocalTime(&mut st) };
    if st.year >= 2020 {
        format!(
            "{:04}{:02}{:02}_{:02}{:02}{:02}_{:03}",
            st.year, st.month, st.day, st.hour, st.minute, st.second, st.milliseconds
        )
    } else {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        secs.to_string()
    }
}

/// Opens the native Windows folder picker dialog (zero console window, pure Win32).
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub fn browse_for_folder(owner: HWND, title: &str) -> Option<String> {
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::{
        SHBrowseForFolderW, SHGetPathFromIDListW, BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS,
        BROWSEINFOW,
    };

    let title_w = crate::win32::wide_null(title);
    let bi = BROWSEINFOW {
        hwndOwner: owner,
        pidlRoot: ptr::null_mut(),
        pszDisplayName: ptr::null_mut(),
        lpszTitle: title_w.as_ptr(),
        ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE,
        lpfn: None,
        lParam: 0,
        iImage: 0,
    };
    unsafe {
        let pidl = SHBrowseForFolderW(&bi);
        if pidl.is_null() {
            return None;
        }
        let mut buf = [0u16; 260];
        let ok = SHGetPathFromIDListW(pidl, buf.as_mut_ptr());
        CoTaskMemFree(pidl as *const std::ffi::c_void);
        if ok == 0 {
            return None;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let path = String::from_utf16_lossy(&buf[..len]);
        if path.trim().is_empty() {
            None
        } else {
            Some(path)
        }
    }
}
