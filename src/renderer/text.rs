use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicUsize, Ordering};
use tiny_skia::Pixmap;

const PIXEL_FORMAT_32BPP_PARGB: i32 = 0x000E_200B;
const UNIT_PIXEL: i32 = 2;
const FONT_STYLE_REGULAR: i32 = 0;
const FONT_STYLE_BOLD: i32 = 1;
const TEXT_RENDERING_HINT_ANTI_ALIAS: i32 = 4;
const STRING_FORMAT_MEASURE_TRAILING_SPACES: i32 = 0x0000_0800;
const STRING_FORMAT_NO_WRAP: i32 = 0x0000_1000;

#[repr(C)]
struct GdiplusStartupInput {
    gdiplus_version: u32,
    debug_event_callback: usize,
    suppress_background_thread: i32,
    suppress_external_codecs: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct RectF {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

#[link(name = "gdiplus")]
extern "system" {
    fn GdiplusStartup(
        token: *mut usize,
        input: *const GdiplusStartupInput,
        output: *mut c_void,
    ) -> i32;
    fn GdiplusShutdown(token: usize);
    fn GdipCreateBitmapFromScan0(
        width: i32,
        height: i32,
        stride: i32,
        format: i32,
        scan0: *mut u8,
        bitmap: *mut *mut c_void,
    ) -> i32;
    fn GdipDisposeImage(image: *mut c_void) -> i32;
    fn GdipGetImageGraphicsContext(image: *mut c_void, graphics: *mut *mut c_void) -> i32;
    fn GdipDeleteGraphics(graphics: *mut c_void) -> i32;
    fn GdipGraphicsClear(graphics: *mut c_void, color: u32) -> i32;
    fn GdipSetTextRenderingHint(graphics: *mut c_void, mode: i32) -> i32;
    fn GdipCreateFontFamilyFromName(
        name: *const u16,
        font_collection: *mut c_void,
        font_family: *mut *mut c_void,
    ) -> i32;
    fn GdipDeleteFontFamily(font_family: *mut c_void) -> i32;
    fn GdipCreateFont(
        font_family: *const c_void,
        em_size: f32,
        style: i32,
        unit: i32,
        font: *mut *mut c_void,
    ) -> i32;
    fn GdipDeleteFont(font: *mut c_void) -> i32;
    fn GdipCreateSolidFill(color: u32, brush: *mut *mut c_void) -> i32;
    fn GdipDeleteBrush(brush: *mut c_void) -> i32;
    fn GdipCreateStringFormat(
        format_attributes: i32,
        language: u16,
        format: *mut *mut c_void,
    ) -> i32;
    fn GdipDeleteStringFormat(format: *mut c_void) -> i32;
    fn GdipMeasureString(
        graphics: *mut c_void,
        string: *const u16,
        length: i32,
        font: *const c_void,
        layout_rect: *const RectF,
        string_format: *const c_void,
        bounding_box: *mut RectF,
        codepoints_fitted: *mut i32,
        lines_filled: *mut i32,
    ) -> i32;
    fn GdipDrawString(
        graphics: *mut c_void,
        string: *const u16,
        length: i32,
        font: *const c_void,
        layout_rect: *const RectF,
        string_format: *const c_void,
        brush: *const c_void,
    ) -> i32;
}

static GDIPLUS_REFCOUNT: AtomicUsize = AtomicUsize::new(0);
static GDIPLUS_TOKEN: AtomicUsize = AtomicUsize::new(0);

/// Ref-counted RAII guard for Windows GDI+ initialization.
/// Safe to construct in both `main()` and unit tests.
pub struct GdiPlusGuard;

impl GdiPlusGuard {
    pub fn init() -> Result<Self, i32> {
        let prev = GDIPLUS_REFCOUNT.fetch_add(1, Ordering::SeqCst);
        if prev == 0 {
            let input = GdiplusStartupInput {
                gdiplus_version: 1,
                debug_event_callback: 0,
                suppress_background_thread: 0,
                suppress_external_codecs: 0,
            };
            let mut token: usize = 0;
            let status = unsafe { GdiplusStartup(&mut token, &input, ptr::null_mut()) };
            if status != 0 {
                GDIPLUS_REFCOUNT.fetch_sub(1, Ordering::SeqCst);
                return Err(status);
            }
            GDIPLUS_TOKEN.store(token, Ordering::SeqCst);
        }
        Ok(Self)
    }
}

impl Drop for GdiPlusGuard {
    fn drop(&mut self) {
        if GDIPLUS_REFCOUNT.fetch_sub(1, Ordering::SeqCst) == 1 {
            let token = GDIPLUS_TOKEN.swap(0, Ordering::SeqCst);
            if token != 0 {
                unsafe { GdiplusShutdown(token) };
            }
        }
    }
}

fn ensure_gdiplus_for_call() -> Option<GdiPlusGuard> {
    if GDIPLUS_REFCOUNT.load(Ordering::SeqCst) > 0 {
        None
    } else {
        GdiPlusGuard::init().ok()
    }
}

fn utf16_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

struct GpFontHandles {
    family: *mut c_void,
    font: *mut c_void,
    fmt: *mut c_void,
}

impl GpFontHandles {
    fn create(font_name: &str, font_size: f32, bold: bool) -> Option<Self> {
        let name_w = utf16_null(font_name);
        let mut family: *mut c_void = ptr::null_mut();
        unsafe {
            if GdipCreateFontFamilyFromName(name_w.as_ptr(), ptr::null_mut(), &mut family) != 0
                || family.is_null()
            {
                let fallback = utf16_null("Segoe UI");
                if GdipCreateFontFamilyFromName(fallback.as_ptr(), ptr::null_mut(), &mut family)
                    != 0
                    || family.is_null()
                {
                    return None;
                }
            }
            let style = if bold {
                FONT_STYLE_BOLD
            } else {
                FONT_STYLE_REGULAR
            };
            let mut font: *mut c_void = ptr::null_mut();
            if GdipCreateFont(family, font_size.max(8.0), style, UNIT_PIXEL, &mut font) != 0
                || font.is_null()
            {
                GdipDeleteFontFamily(family);
                return None;
            }
            let mut fmt: *mut c_void = ptr::null_mut();
            let flags = STRING_FORMAT_MEASURE_TRAILING_SPACES | STRING_FORMAT_NO_WRAP;
            if GdipCreateStringFormat(flags, 0, &mut fmt) != 0 || fmt.is_null() {
                GdipDeleteFont(font);
                GdipDeleteFontFamily(family);
                return None;
            }
            Some(Self { family, font, fmt })
        }
    }
}

impl Drop for GpFontHandles {
    fn drop(&mut self) {
        unsafe {
            if !self.fmt.is_null() {
                GdipDeleteStringFormat(self.fmt);
            }
            if !self.font.is_null() {
                GdipDeleteFont(self.font);
            }
            if !self.family.is_null() {
                GdipDeleteFontFamily(self.family);
            }
        }
    }
}

/// Measures text width and height in pixels using GDI+ Segoe UI.
pub fn measure_text(text: &str, font_size: f32, font_name: &str) -> (f32, f32) {
    measure_text_styled(text, font_size, font_name, false)
}

pub fn measure_text_styled(text: &str, font_size: f32, font_name: &str, bold: bool) -> (f32, f32) {
    if text.is_empty() {
        return (0.0, font_size * 1.35);
    }
    let _temp_guard = ensure_gdiplus_for_call();
    let Some(handles) = GpFontHandles::create(font_name, font_size, bold) else {
        let approx_w = text.chars().count() as f32 * font_size * 0.56;
        return (approx_w, font_size * 1.35);
    };

    let mut dummy = [0u8; 4];
    let text_w: Vec<u16> = text.encode_utf16().collect();
    let layout = RectF {
        x: 0.0,
        y: 0.0,
        width: 16384.0,
        height: 4096.0,
    };
    let mut bbox = RectF::default();

    unsafe {
        let mut bmp: *mut c_void = ptr::null_mut();
        if GdipCreateBitmapFromScan0(1, 1, 4, PIXEL_FORMAT_32BPP_PARGB, dummy.as_mut_ptr(), &mut bmp)
            != 0
            || bmp.is_null()
        {
            return (text.chars().count() as f32 * font_size * 0.56, font_size * 1.35);
        }
        let mut g: *mut c_void = ptr::null_mut();
        if GdipGetImageGraphicsContext(bmp, &mut g) == 0 && !g.is_null() {
            let mut fitted = 0i32;
            let mut lines = 0i32;
            GdipMeasureString(
                g,
                text_w.as_ptr(),
                text_w.len() as i32,
                handles.font,
                &layout,
                handles.fmt,
                &mut bbox,
                &mut fitted,
                &mut lines,
            );
            GdipDeleteGraphics(g);
        }
        GdipDisposeImage(bmp);
    }

    let w = bbox.width.max(4.0).ceil();
    let h = bbox.height.max(font_size * 1.25).ceil();
    (w, h)
}

/// Renders antialiased Unicode / Vietnamese text via GDI+ directly onto a `tiny_skia::Pixmap`
/// using premultiplied alpha compositing. Returns `(width, height)`.
pub fn draw_text_onto_pixmap(
    pixmap: &mut Pixmap,
    text: &str,
    x: f32,
    y: f32,
    font_size: f32,
    color: [u8; 4],
    font_name: &str,
) -> (f32, f32) {
    draw_text_onto_pixmap_styled(pixmap, text, x, y, font_size, color, font_name, false)
}

#[allow(clippy::too_many_arguments)]
pub fn draw_text_onto_pixmap_styled(
    pixmap: &mut Pixmap,
    text: &str,
    x: f32,
    y: f32,
    font_size: f32,
    color: [u8; 4],
    font_name: &str,
    bold: bool,
) -> (f32, f32) {
    if text.is_empty() || color[3] == 0 {
        return (0.0, 0.0);
    }
    let _temp_guard = ensure_gdiplus_for_call();
    let (mw, mh) = measure_text_styled(text, font_size, font_name, bold);
    let pad = 6;
    let bw = ((mw.ceil() as i32) + pad * 2).clamp(1, 4096);
    let bh = ((mh.ceil() as i32) + pad * 2).clamp(1, 1024);

    let mut bgra = vec![0u8; (bw as usize) * (bh as usize) * 4];
    let Some(handles) = GpFontHandles::create(font_name, font_size, bold) else {
        return (mw, mh);
    };

    let argb: u32 = ((color[3] as u32) << 24)
        | ((color[0] as u32) << 16)
        | ((color[1] as u32) << 8)
        | (color[2] as u32);
    let text_w: Vec<u16> = text.encode_utf16().collect();
    let layout = RectF {
        x: pad as f32,
        y: pad as f32,
        width: (bw - pad) as f32,
        height: (bh - pad) as f32,
    };

    unsafe {
        let mut bmp: *mut c_void = ptr::null_mut();
        if GdipCreateBitmapFromScan0(
            bw,
            bh,
            bw * 4,
            PIXEL_FORMAT_32BPP_PARGB,
            bgra.as_mut_ptr(),
            &mut bmp,
        ) != 0
            || bmp.is_null()
        {
            return (mw, mh);
        }
        let mut g: *mut c_void = ptr::null_mut();
        if GdipGetImageGraphicsContext(bmp, &mut g) == 0 && !g.is_null() {
            GdipGraphicsClear(g, 0x0000_0000);
            GdipSetTextRenderingHint(g, TEXT_RENDERING_HINT_ANTI_ALIAS);
            let mut brush: *mut c_void = ptr::null_mut();
            if GdipCreateSolidFill(argb, &mut brush) == 0 && !brush.is_null() {
                GdipDrawString(
                    g,
                    text_w.as_ptr(),
                    text_w.len() as i32,
                    handles.font,
                    &layout,
                    handles.fmt,
                    brush,
                );
                GdipDeleteBrush(brush);
            }
            GdipDeleteGraphics(g);
        }
        GdipDisposeImage(bmp);
    }

    // Premultiplied source-over composite (BGRA -> RGBA) onto target pixmap.
    let dst_w = pixmap.width() as i32;
    let dst_h = pixmap.height() as i32;
    let origin_x = x.round() as i32 - pad;
    let origin_y = y.round() as i32 - pad;
    let dst_data = pixmap.data_mut();

    for sy in 0..bh {
        let dy = origin_y + sy;
        if dy < 0 || dy >= dst_h {
            continue;
        }
        for sx in 0..bw {
            let dx = origin_x + sx;
            if dx < 0 || dx >= dst_w {
                continue;
            }
            let si = ((sy * bw + sx) * 4) as usize;
            let sa = bgra[si + 3] as u32;
            if sa == 0 {
                continue;
            }
            let sr = bgra[si + 2] as u32;
            let sg = bgra[si + 1] as u32;
            let sb = bgra[si] as u32;

            let di = ((dy * dst_w + dx) * 4) as usize;
            let inv_a = 255 - sa;
            let dr = sr + ((dst_data[di] as u32 * inv_a + 127) / 255);
            let dg = sg + ((dst_data[di + 1] as u32 * inv_a + 127) / 255);
            let db = sb + ((dst_data[di + 2] as u32 * inv_a + 127) / 255);
            let da = sa + ((dst_data[di + 3] as u32 * inv_a + 127) / 255);

            dst_data[di] = dr.min(255) as u8;
            dst_data[di + 1] = dg.min(255) as u8;
            dst_data[di + 2] = db.min(255) as u8;
            dst_data[di + 3] = da.min(255) as u8;
        }
    }

    (mw, mh)
}

/// Measures a multi-line Unicode string (split on `\n`).
pub fn measure_multiline_text(text: &str, font_size: f32, font_name: &str, bold: bool) -> (f32, f32) {
    let line_h = (font_size * 1.28).ceil();
    let lines: Vec<&str> = text.split('\n').map(|l| l.trim_end_matches('\r')).collect();
    if lines.is_empty() {
        return (0.0, line_h);
    }
    let mut max_w = 4.0f32;
    for line in &lines {
        if !line.is_empty() {
            let (lw, _) = measure_text_styled(line, font_size, font_name, bold);
            max_w = max_w.max(lw);
        }
    }
    (max_w.ceil(), (lines.len() as f32 * line_h).ceil())
}

/// Renders crisp multi-line Vietnamese text with either a sleek translucent tag pill backdrop
/// or a subtle drop shadow for maximum readability over any wallpaper or webpage.
#[allow(clippy::too_many_arguments)]
pub fn draw_multiline_text_styled(
    pixmap: &mut Pixmap,
    text: &str,
    x: f32,
    y: f32,
    font_size: f32,
    color: [u8; 4],
    font_name: &str,
    bold: bool,
    has_pill: bool,
) -> (f32, f32) {
    if text.is_empty() || color[3] == 0 {
        return (0.0, 0.0);
    }
    let line_h = (font_size * 1.28).ceil();
    let (mw, mh) = measure_multiline_text(text, font_size, font_name, bold);
    let luma = 0.299 * color[0] as f32 + 0.587 * color[1] as f32 + 0.114 * color[2] as f32;

    if has_pill {
        let pad_x = (font_size * 0.45).clamp(8.0, 18.0);
        let pad_y = (font_size * 0.25).clamp(5.0, 12.0);
        let (bg, border) = if luma > 135.0 {
            (
                tiny_skia::Color::from_rgba8(16, 19, 27, 224),
                tiny_skia::Color::from_rgba8(255, 255, 255, 42),
            )
        } else {
            (
                tiny_skia::Color::from_rgba8(248, 250, 252, 232),
                tiny_skia::Color::from_rgba8(15, 23, 42, 34),
            )
        };
        crate::renderer::canvas::render_rounded_rect(
            pixmap,
            x - pad_x,
            y - pad_y,
            mw + pad_x * 2.0,
            mh + pad_y * 2.0,
            (font_size * 0.36).clamp(7.0, 14.0),
            bg,
            Some((border, 1.0)),
        );
    }

    let shadow_color = if luma > 135.0 {
        [0, 0, 0, ((color[3] as f32) * 0.55) as u8]
    } else {
        [255, 255, 255, ((color[3] as f32) * 0.55) as u8]
    };

    for (idx, raw_line) in text.split('\n').enumerate() {
        let line = raw_line.trim_end_matches('\r');
        if line.is_empty() {
            continue;
        }
        let ly = y + idx as f32 * line_h;
        if !has_pill && color[3] >= 40 {
            draw_text_onto_pixmap_styled(
                pixmap,
                line,
                x + 1.2,
                ly + 1.2,
                font_size,
                shadow_color,
                font_name,
                bold,
            );
        }
        draw_text_onto_pixmap_styled(pixmap, line, x, ly, font_size, color, font_name, bold);
    }
    (mw, mh)
}
