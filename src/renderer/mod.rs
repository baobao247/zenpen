pub mod canvas;
pub mod icons;
pub mod text;

pub use canvas::CanvasRenderer;
pub use icons::{draw_icon, IconKind};
pub use text::{draw_text_onto_pixmap, measure_text, GdiPlusGuard};

/// Copies a dirty rectangle from a premultiplied RGBA `tiny_skia::Pixmap`
/// into a top-down 32-bit premultiplied BGRA DIB buffer (for Win32 `UpdateLayeredWindowIndirect`).
#[allow(clippy::too_many_arguments)]
pub fn copy_rgba_to_bgra_rect(
    src_rgba: &[u8],
    dst_bgra: &mut [u8],
    width: usize,
    height: usize,
    min_x: usize,
    min_y: usize,
    max_x: usize,
    max_y: usize,
) {
    if width == 0 || height == 0 {
        return;
    }
    let x0 = min_x.min(width);
    let y0 = min_y.min(height);
    let x1 = max_x.min(width);
    let y1 = max_y.min(height);
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    for y in y0..y1 {
        let row_start = (y * width + x0) * 4;
        let row_end = (y * width + x1) * 4;
        let src_row = &src_rgba[row_start..row_end];
        let dst_row = &mut dst_bgra[row_start..row_end];
        for (s, d) in src_row
            .as_chunks::<4>()
            .0
            .iter()
            .zip(dst_row.as_chunks_mut::<4>().0.iter_mut())
        {
            d[0] = s[2]; // B
            d[1] = s[1]; // G
            d[2] = s[0]; // R
            d[3] = s[3]; // A
        }
    }
}

/// Copies the entire premultiplied RGBA pixmap into a premultiplied BGRA DIB buffer.
pub fn copy_rgba_to_bgra_full(src_rgba: &[u8], dst_bgra: &mut [u8]) {
    let len = src_rgba.len().min(dst_bgra.len()) & !3;
    for (s, d) in src_rgba[..len]
        .as_chunks::<4>()
        .0
        .iter()
        .zip(dst_bgra[..len].as_chunks_mut::<4>().0.iter_mut())
    {
        d[0] = s[2];
        d[1] = s[1];
        d[2] = s[0];
        d[3] = s[3];
    }
}
