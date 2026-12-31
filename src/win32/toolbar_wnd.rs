use crate::config::{HotkeyAction, Strings, ThemePalette, ToolbarOrientation};
use crate::renderer::canvas::render_rounded_rect;
use crate::renderer::icons::{draw_icon, IconKind};
use crate::renderer::text::{draw_text_onto_pixmap, measure_text, measure_text_styled};
use crate::state::{
    AppState, BoardMode, ShapeKind, Tool, PALETTE_COLORS, PRESET_WIDTHS,
};
use crate::win32::{app, register_window_class, wide_null, LayeredSurface, VirtualScreen};
use std::ptr;
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Stroke, Transform};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, GetWindowRect, SetWindowPos,
    ShowWindow, HWND_TOPMOST, MA_NOACTIVATE, SWP_NOACTIVATE, SWP_NOSIZE, SW_HIDE,
    SW_SHOWNOACTIVATE, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE,
    WM_RBUTTONDOWN, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

const TOOLBAR_CLASS: &str = "ZenPen_ToolbarWnd";
const POPOUT_CLASS: &str = "ZenPen_PopoutWnd";
const TOOLTIP_CLASS: &str = "ZenPen_TooltipWnd";

fn c_rgb(rgb: [u8; 3], a: u8) -> Color {
    Color::from_rgba8(rgb[0], rgb[1], rgb[2], a)
}

fn c_rgba(rgba: [u8; 4]) -> Color {
    Color::from_rgba8(rgba[0], rgba[1], rgba[2], rgba[3])
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolbarSlot {
    DragGrip,
    Cursor,
    Pen,
    Highlighter,
    Eraser,
    Shape,
    Text,
    Laser,
    ColorDot,
    Board,
    Spotlight,
    Undo,
    Redo,
    HideInk,
    Clear,
    Screenshot,
    FlipOrient,
    Collapse,
    Settings,
}

#[derive(Debug, Clone, Copy)]
pub struct SlotHit {
    pub slot: ToolbarSlot,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PopoutItem {
    Color(usize),
    Width(usize),
    Shape(ShapeKind),
    StepStamp,
    ToggleFill,
    ToggleDash,
    ToggleAutoFade,
    ResetStep,
}

#[derive(Debug, Clone, Copy)]
pub struct PopoutHit {
    pub item: PopoutItem,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

unsafe extern "system" fn toolbar_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
        WM_MOUSEMOVE => {
            let x = (lparam & 0xFFFF) as i16 as f32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as f32;
            let mut tme = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            TrackMouseEvent(&mut tme);
            app::with_app(|a| a.on_toolbar_mouse_move(x, y));
            return 0;
        }
        WM_MOUSELEAVE => {
            app::with_app(|a| a.on_toolbar_mouse_leave());
            return 0;
        }
        WM_LBUTTONDOWN => {
            let x = (lparam & 0xFFFF) as i16 as f32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as f32;
            app::with_app(|a| a.on_toolbar_mouse_down(x, y));
            return 0;
        }
        WM_LBUTTONUP => {
            app::with_app(|a| a.on_toolbar_mouse_up());
            return 0;
        }
        WM_RBUTTONDOWN => {
            let x = (lparam & 0xFFFF) as i16 as f32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as f32;
            app::with_app(|a| a.on_toolbar_right_click(x, y));
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn popout_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
        WM_MOUSEMOVE => {
            let x = (lparam & 0xFFFF) as i16 as f32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as f32;
            let mut tme = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            TrackMouseEvent(&mut tme);
            app::with_app(|a| a.on_popout_mouse_move(x, y));
            return 0;
        }
        WM_MOUSELEAVE => {
            app::with_app(|a| a.on_popout_mouse_leave());
            return 0;
        }
        WM_LBUTTONDOWN => {
            let x = (lparam & 0xFFFF) as i16 as f32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as f32;
            app::with_app(|a| a.on_popout_click(x, y));
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn tooltip_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_MOUSEACTIVATE {
        return MA_NOACTIVATE as LRESULT;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

pub struct ToolbarWindow {
    pub hwnd: HWND,
    popout_hwnd: HWND,
    tooltip_hwnd: HWND,
    surface: LayeredSurface,
    popout_surface: LayeredSurface,
    tooltip_surface: LayeredSurface,
    pub pos_x: i32,
    pub pos_y: i32,
    pub width: i32,
    pub height: i32,
    pub dpi_scale: f32,
    pub ui_scale: f32,
    pub slots: Vec<SlotHit>,
    pub dividers: Vec<(f32, f32, f32, f32)>,
    pub popout_hits: Vec<PopoutHit>,
    pub popout_open: bool,
    pub hover_slot: Option<ToolbarSlot>,
    pub hover_popout: Option<PopoutItem>,
    dragging: bool,
    compact_pressing: bool,
    compact_dragged: bool,
    drag_anchor: (i32, i32),
    win_anchor: (i32, i32),
    visible: bool,
}

impl ToolbarWindow {
    pub fn new(x: i32, y: i32, dpi_scale: f32) -> Result<Self, &'static str> {
        register_window_class(TOOLBAR_CLASS, Some(toolbar_proc))
            .map_err(|_| "register toolbar class failed")?;
        register_window_class(POPOUT_CLASS, Some(popout_proc))
            .map_err(|_| "register popout class failed")?;
        register_window_class(TOOLTIP_CLASS, Some(tooltip_proc))
            .map_err(|_| "register tooltip class failed")?;

        let hinst = unsafe { GetModuleHandleW(ptr::null()) };
        let ex_style = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let tip_ex = ex_style | windows_sys::Win32::UI::WindowsAndMessaging::WS_EX_TRANSPARENT;

        let hwnd = unsafe {
            CreateWindowExW(
                ex_style,
                wide_null(TOOLBAR_CLASS).as_ptr(),
                wide_null("ZenPen Toolbar").as_ptr(),
                WS_POPUP,
                x,
                y,
                64,
                400,
                ptr::null_mut(),
                ptr::null_mut(),
                hinst,
                ptr::null(),
            )
        };
        let popout_hwnd = unsafe {
            CreateWindowExW(
                ex_style,
                wide_null(POPOUT_CLASS).as_ptr(),
                wide_null("ZenPen Palette").as_ptr(),
                WS_POPUP,
                x + 60,
                y,
                190,
                250,
                ptr::null_mut(),
                ptr::null_mut(),
                hinst,
                ptr::null(),
            )
        };
        let tooltip_hwnd = unsafe {
            CreateWindowExW(
                tip_ex,
                wide_null(TOOLTIP_CLASS).as_ptr(),
                wide_null("ZenPen Tooltip").as_ptr(),
                WS_POPUP,
                -400,
                -400,
                180,
                32,
                ptr::null_mut(),
                ptr::null_mut(),
                hinst,
                ptr::null(),
            )
        };
        if hwnd.is_null() || popout_hwnd.is_null() || tooltip_hwnd.is_null() {
            return Err("CreateWindowExW toolbar failed");
        }

        Ok(Self {
            hwnd,
            popout_hwnd,
            tooltip_hwnd,
            surface: LayeredSurface::new(64, 64)?,
            popout_surface: LayeredSurface::new(190, 220)?,
            tooltip_surface: LayeredSurface::new(180, 32)?,
            pos_x: x,
            pos_y: y,
            width: 64,
            height: 64,
            dpi_scale: dpi_scale.max(1.0),
            ui_scale: 1.0,
            slots: Vec::new(),
            dividers: Vec::new(),
            popout_hits: Vec::new(),
            popout_open: false,
            hover_slot: None,
            hover_popout: None,
            dragging: false,
            compact_pressing: false,
            compact_dragged: false,
            drag_anchor: (0, 0),
            win_anchor: (x, y),
            visible: false,
        })
    }

    fn effective_scale(&self) -> f32 {
        self.dpi_scale * self.ui_scale.clamp(0.85, 1.25)
    }

    pub fn set_visible(&mut self, visible: bool) {
        self.visible = visible;
        unsafe {
            if visible {
                ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    self.pos_x,
                    self.pos_y,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOACTIVATE,
                );
            } else {
                ShowWindow(self.hwnd, SW_HIDE);
                ShowWindow(self.popout_hwnd, SW_HIDE);
                ShowWindow(self.tooltip_hwnd, SW_HIDE);
                self.popout_open = false;
            }
        }
    }

    pub fn is_visible(&self) -> bool {
        self.visible
    }

    pub fn begin_drag(&mut self) {
        let mut pt = POINT { x: 0, y: 0 };
        unsafe { GetCursorPos(&mut pt) };
        self.dragging = true;
        self.compact_pressing = false;
        self.compact_dragged = false;
        self.drag_anchor = (pt.x, pt.y);
        self.win_anchor = (self.pos_x, self.pos_y);
        self.hide_tooltip();
        unsafe { SetCapture(self.hwnd) };
    }

    pub fn begin_compact_press(&mut self) {
        let mut pt = POINT { x: 0, y: 0 };
        unsafe { GetCursorPos(&mut pt) };
        self.compact_pressing = true;
        self.compact_dragged = false;
        self.dragging = false;
        self.drag_anchor = (pt.x, pt.y);
        self.win_anchor = (self.pos_x, self.pos_y);
        unsafe { SetCapture(self.hwnd) };
    }

    pub fn update_drag(
        &mut self,
        vs: VirtualScreen,
        state: &AppState,
        strings: Strings,
        theme: &ThemePalette,
    ) -> bool {
        if !self.dragging && !self.compact_pressing {
            return false;
        }
        let mut pt = POINT { x: 0, y: 0 };
        unsafe { GetCursorPos(&mut pt) };
        let dx = pt.x - self.drag_anchor.0;
        let dy = pt.y - self.drag_anchor.1;
        if self.compact_pressing && !self.dragging {
            let threshold = (5.0 * self.dpi_scale).round() as i32;
            if dx.abs().max(dy.abs()) < threshold {
                return true;
            }
            self.dragging = true;
            self.compact_dragged = true;
            self.hide_tooltip();
        }
        let mut nx = self.win_anchor.0 + dx;
        let mut ny = self.win_anchor.1 + dy;
        // Gentle magnetic edge snap within 14px margin.
        let snap = (14.0 * self.dpi_scale).round() as i32;
        if (nx - vs.x).abs() <= snap {
            nx = vs.x + snap;
        } else if (vs.x + vs.width - (nx + self.width)).abs() <= snap {
            nx = vs.x + vs.width - self.width - snap;
        }
        if (ny - vs.y).abs() <= snap {
            ny = vs.y + snap;
        } else if (vs.y + vs.height - (ny + self.height)).abs() <= snap {
            ny = vs.y + vs.height - self.height - snap;
        }
        let (cx, cy) = vs.clamp_window_pos(nx, ny, self.width, self.height);
        if cx != self.pos_x || cy != self.pos_y {
            self.pos_x = cx;
            self.pos_y = cy;
            unsafe {
                SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    cx,
                    cy,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
            if self.popout_open {
                self.render_popout(state, strings, theme, vs);
            }
        }
        true
    }

    /// Returns `Some(true)` if the collapsed orb was dragged, `Some(false)` if clicked,
    /// or `None` if no compact press was active.
    pub fn end_compact_press(&mut self) -> Option<bool> {
        if !self.compact_pressing {
            return None;
        }
        let was_dragged = self.compact_dragged;
        self.compact_pressing = false;
        self.compact_dragged = false;
        self.dragging = false;
        unsafe { ReleaseCapture() };
        Some(was_dragged)
    }

    pub fn end_drag(&mut self) -> bool {
        if !self.dragging {
            return false;
        }
        self.dragging = false;
        unsafe { ReleaseCapture() };
        true
    }

    pub fn hit_test(&self, x: f32, y: f32) -> Option<ToolbarSlot> {
        self.slots
            .iter()
            .find(|s| x >= s.x && x <= s.x + s.w && y >= s.y && y <= s.y + s.h)
            .map(|s| s.slot)
    }

    pub fn hit_test_popout(&self, x: f32, y: f32) -> Option<PopoutItem> {
        self.popout_hits
            .iter()
            .find(|h| x >= h.x && x <= h.x + h.w && y >= h.y && y <= h.y + h.h)
            .map(|h| h.item)
    }

    pub fn toggle_popout(
        &mut self,
        state: &AppState,
        strings: Strings,
        theme: &ThemePalette,
        vs: VirtualScreen,
    ) {
        self.popout_open = !self.popout_open;
        if self.popout_open {
            self.hide_tooltip();
            self.render_popout(state, strings, theme, vs);
            unsafe { ShowWindow(self.popout_hwnd, SW_SHOWNOACTIVATE) };
        } else {
            unsafe { ShowWindow(self.popout_hwnd, SW_HIDE) };
        }
    }

    pub fn close_popout(&mut self) {
        if self.popout_open {
            self.popout_open = false;
            unsafe { ShowWindow(self.popout_hwnd, SW_HIDE) };
        }
    }

    pub fn hide_tooltip(&self) {
        unsafe { ShowWindow(self.tooltip_hwnd, SW_HIDE) };
    }

    pub fn show_tooltip(
        &mut self,
        slot: ToolbarSlot,
        label: &str,
        hotkey: Option<String>,
        orient: ToolbarOrientation,
        theme: &ThemePalette,
        vs: VirtualScreen,
    ) {
        let Some(hit) = self.slots.iter().find(|s| s.slot == slot) else {
            self.hide_tooltip();
            return;
        };
        if self.dragging || self.popout_open {
            self.hide_tooltip();
            return;
        }
        let s = self.dpi_scale;
        let text = match hotkey {
            Some(hk) => format!("{label}  [{hk}]"),
            None => label.to_string(),
        };
        let fs = 11.5 * s;
        let (tw, th) = measure_text(&text, fs, "Segoe UI");
        let pw = (tw + 18.0 * s).ceil() as i32;
        let ph = (th + 10.0 * s).ceil() as i32;

        let _ = self.tooltip_surface.resize(pw, ph);
        let mut pm = Pixmap::new(pw as u32, ph as u32).unwrap();
        render_rounded_rect(
            &mut pm,
            0.5,
            0.5,
            pw as f32 - 1.0,
            ph as f32 - 1.0,
            7.0 * s,
            c_rgb(theme.bg, 242),
            Some((c_rgba(theme.border), 1.0)),
        );
        draw_text_onto_pixmap(
            &mut pm,
            &text,
            9.0 * s,
            5.0 * s,
            fs,
            [theme.text[0], theme.text[1], theme.text[2], 255],
            "Segoe UI",
        );

        let tx_raw = match orient {
            ToolbarOrientation::Vertical => {
                if self.pos_x + self.width + pw + 12 > vs.x + vs.width {
                    self.pos_x - pw - (8.0 * s) as i32
                } else {
                    self.pos_x + self.width + (8.0 * s) as i32
                }
            }
            ToolbarOrientation::Horizontal => {
                self.pos_x + (hit.x + hit.w * 0.5) as i32 - pw / 2
            }
        };
        let ty_raw = match orient {
            ToolbarOrientation::Vertical => self.pos_y + (hit.y + hit.h * 0.5) as i32 - ph / 2,
            ToolbarOrientation::Horizontal => {
                if self.pos_y + self.height + ph + 12 > vs.y + vs.height {
                    self.pos_y - ph - (8.0 * s) as i32
                } else {
                    self.pos_y + self.height + (8.0 * s) as i32
                }
            }
        };
        let (tx, ty) = vs.clamp_window_pos(tx_raw, ty_raw, pw, ph);
        self.tooltip_surface.upload_rgba_full(pm.data());
        self.tooltip_surface.present_full(self.tooltip_hwnd, tx, ty);
        unsafe {
            SetWindowPos(
                self.tooltip_hwnd,
                HWND_TOPMOST,
                tx,
                ty,
                pw,
                ph,
                SWP_NOACTIVATE,
            );
            ShowWindow(self.tooltip_hwnd, SW_SHOWNOACTIVATE);
        }
    }

    fn compute_layout(&mut self, orient: ToolbarOrientation, compact: bool) {
        self.slots.clear();
        self.dividers.clear();
        let s = self.effective_scale();

        if compact {
            let sz = (40.0 * s).round();
            let pad = (4.0 * s).round();
            self.width = (sz + pad * 2.0) as i32;
            self.height = (sz + pad * 2.0) as i32;
            self.slots.push(SlotHit {
                slot: ToolbarSlot::Collapse,
                x: pad,
                y: pad,
                w: sz,
                h: sz,
            });
            return;
        }

        let btn = (32.0 * s).round();
        let grip = (18.0 * s).round();
        let pad = (6.0 * s).round();
        let gap = (3.0 * s).round();
        let div_gap = (7.0 * s).round();

        let groups: &[&[ToolbarSlot]] = &[
            &[
                ToolbarSlot::Cursor,
                ToolbarSlot::Pen,
                ToolbarSlot::Highlighter,
                ToolbarSlot::Eraser,
                ToolbarSlot::Shape,
                ToolbarSlot::Text,
                ToolbarSlot::Laser,
            ],
            &[ToolbarSlot::ColorDot],
            &[
                ToolbarSlot::Board,
                ToolbarSlot::Spotlight,
                ToolbarSlot::Undo,
                ToolbarSlot::Redo,
                ToolbarSlot::HideInk,
                ToolbarSlot::Clear,
                ToolbarSlot::Screenshot,
            ],
            &[
                ToolbarSlot::FlipOrient,
                ToolbarSlot::Collapse,
                ToolbarSlot::Settings,
            ],
        ];

        match orient {
            ToolbarOrientation::Vertical => {
                let w = btn + pad * 2.0;
                let mut cur = pad;
                self.slots.push(SlotHit {
                    slot: ToolbarSlot::DragGrip,
                    x: pad,
                    y: cur,
                    w: btn,
                    h: grip,
                });
                cur += grip + gap;

                for (gi, group) in groups.iter().enumerate() {
                    if gi > 0 {
                        let dy = cur + (div_gap - 1.0) * 0.5;
                        self.dividers
                            .push((pad + 5.0 * s, dy, w - pad * 2.0 - 10.0 * s, 1.0));
                        cur += div_gap;
                    }
                    for &slot in *group {
                        self.slots.push(SlotHit {
                            slot,
                            x: pad,
                            y: cur,
                            w: btn,
                            h: btn,
                        });
                        cur += btn + gap;
                    }
                }
                self.width = w.round() as i32;
                self.height = (cur - gap + pad).round() as i32;
            }
            ToolbarOrientation::Horizontal => {
                let h = btn + pad * 2.0;
                let mut cur = pad;
                self.slots.push(SlotHit {
                    slot: ToolbarSlot::DragGrip,
                    x: cur,
                    y: pad,
                    w: grip,
                    h: btn,
                });
                cur += grip + gap;

                for (gi, group) in groups.iter().enumerate() {
                    if gi > 0 {
                        let dx = cur + (div_gap - 1.0) * 0.5;
                        self.dividers
                            .push((dx, pad + 5.0 * s, 1.0, h - pad * 2.0 - 10.0 * s));
                        cur += div_gap;
                    }
                    for &slot in *group {
                        self.slots.push(SlotHit {
                            slot,
                            x: cur,
                            y: pad,
                            w: btn,
                            h: btn,
                        });
                        cur += btn + gap;
                    }
                }
                self.width = (cur - gap + pad).round() as i32;
                self.height = h.round() as i32;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        state: &AppState,
        orient: ToolbarOrientation,
        compact: bool,
        ui_scale: f32,
        theme: &ThemePalette,
        strings: Strings,
        vs: VirtualScreen,
    ) {
        self.ui_scale = ui_scale.clamp(0.85, 1.25);
        self.compute_layout(orient, compact);
        let (cx, cy) = vs.clamp_window_pos(self.pos_x, self.pos_y, self.width, self.height);
        self.pos_x = cx;
        self.pos_y = cy;

        let _ = self.surface.resize(self.width, self.height);
        let mut pm = Pixmap::new(self.width as u32, self.height as u32).unwrap();
        let s = self.effective_scale();

        let radius = if compact {
            self.width as f32 * 0.5
        } else {
            14.0 * s
        };
        render_rounded_rect(
            &mut pm,
            0.5,
            0.5,
            self.width as f32 - 1.0,
            self.height as f32 - 1.0,
            radius,
            c_rgb(theme.bg, theme.toolbar_alpha),
            Some((c_rgba(theme.border), 1.0 * s)),
        );

        for &(dx, dy, dw, dh) in &self.dividers {
            render_rounded_rect(&mut pm, dx, dy, dw, dh, 0.5, c_rgba(theme.border), None);
        }

        let accent = c_rgb(theme.accent, 255);
        let accent_bg = c_rgb(theme.accent, if theme.is_light { 40 } else { 52 });
        let active_ring = c_rgb(theme.accent, 175);
        let hover_bg = if theme.is_light {
            Color::from_rgba8(15, 23, 42, 18)
        } else {
            Color::from_rgba8(255, 255, 255, 26)
        };
        let icon_fg = c_rgb(theme.text, 245);
        let muted_fg = c_rgb(theme.muted, 200);

        for hit in &self.slots {
            let is_hover = self.hover_slot == Some(hit.slot);
            let is_active = match hit.slot {
                ToolbarSlot::Cursor => state.tool == Tool::Cursor,
                ToolbarSlot::Pen => state.tool == Tool::Pen,
                ToolbarSlot::Highlighter => state.tool == Tool::Highlighter,
                ToolbarSlot::Eraser => state.tool == Tool::Eraser,
                ToolbarSlot::Shape => state.tool.is_shape() || state.tool == Tool::StepStamp,
                ToolbarSlot::Text => state.tool == Tool::Text,
                ToolbarSlot::Laser => state.tool == Tool::FadingInk,
                ToolbarSlot::ColorDot => self.popout_open,
                ToolbarSlot::Board => state.board_mode != BoardMode::Transparent,
                ToolbarSlot::Spotlight => state.spotlight_enabled,
                ToolbarSlot::HideInk => state.ink_hidden,
                _ => false,
            };

            if hit.slot != ToolbarSlot::DragGrip {
                if is_active {
                    render_rounded_rect(
                        &mut pm,
                        hit.x,
                        hit.y,
                        hit.w,
                        hit.h,
                        9.0 * s,
                        accent_bg,
                        Some((active_ring, 1.0 * s)),
                    );
                } else if is_hover {
                    render_rounded_rect(
                        &mut pm,
                        hit.x,
                        hit.y,
                        hit.w,
                        hit.h,
                        9.0 * s,
                        hover_bg,
                        None,
                    );
                }
            }

            let cx_i = hit.x + hit.w * 0.5;
            let cy_i = hit.y + hit.h * 0.5;
            let isz = 18.0 * s;

            if hit.slot == ToolbarSlot::ColorDot {
                let r = 8.5 * s;
                let mut pb = PathBuilder::new();
                pb.push_circle(cx_i, cy_i, r);
                if let Some(p) = pb.finish() {
                    let mut fill = Paint::default();
                    fill.set_color_rgba8(state.color[0], state.color[1], state.color[2], 255);
                    fill.anti_alias = true;
                    pm.fill_path(&p, &fill, FillRule::Winding, Transform::identity(), None);

                    let mut ring = Paint::default();
                    ring.set_color(c_rgb(theme.text, 210));
                    ring.anti_alias = true;
                    pm.stroke_path(
                        &p,
                        &ring,
                        &Stroke {
                            width: 1.6 * s,
                            ..Stroke::default()
                        },
                        Transform::identity(),
                        None,
                    );
                }
                continue;
            }

            let (kind, fg) = match hit.slot {
                ToolbarSlot::DragGrip => (IconKind::DragGrip, muted_fg),
                ToolbarSlot::Cursor => (IconKind::Cursor, if is_active { accent } else { icon_fg }),
                ToolbarSlot::Pen => (IconKind::Pen, if is_active { accent } else { icon_fg }),
                ToolbarSlot::Highlighter => (
                    IconKind::Highlighter,
                    if is_active { accent } else { icon_fg },
                ),
                ToolbarSlot::Eraser => (IconKind::Eraser, if is_active { accent } else { icon_fg }),
                ToolbarSlot::Shape => {
                    let sk = if state.tool == Tool::StepStamp {
                        IconKind::StepBadge
                    } else {
                        match state.active_shape {
                            ShapeKind::Arrow => IconKind::Arrow,
                            ShapeKind::Line => IconKind::Line,
                            ShapeKind::Rectangle => IconKind::Rect,
                            ShapeKind::Ellipse => IconKind::Ellipse,
                        }
                    };
                    (sk, if is_active { accent } else { icon_fg })
                }
                ToolbarSlot::Text => (IconKind::Text, if is_active { accent } else { icon_fg }),
                ToolbarSlot::Laser => (IconKind::Laser, if is_active { accent } else { icon_fg }),
                ToolbarSlot::Board => (IconKind::Board, if is_active { accent } else { icon_fg }),
                ToolbarSlot::Spotlight => {
                    (IconKind::Spotlight, if is_active { accent } else { icon_fg })
                }
                ToolbarSlot::Undo => (
                    IconKind::Undo,
                    if state.can_undo() { icon_fg } else { muted_fg },
                ),
                ToolbarSlot::Redo => (
                    IconKind::Redo,
                    if state.can_redo() { icon_fg } else { muted_fg },
                ),
                ToolbarSlot::HideInk => (
                    if state.ink_hidden {
                        IconKind::EyeClosed
                    } else {
                        IconKind::EyeOpen
                    },
                    if is_active { accent } else { icon_fg },
                ),
                ToolbarSlot::Clear => (
                    IconKind::Trash,
                    if state.items.is_empty() {
                        muted_fg
                    } else {
                        Color::from_rgba8(248, 113, 113, 255)
                    },
                ),
                ToolbarSlot::Screenshot => (IconKind::Camera, icon_fg),
                ToolbarSlot::FlipOrient => (IconKind::FlipOrient, icon_fg),
                ToolbarSlot::Collapse => (
                    if compact {
                        IconKind::Pen
                    } else {
                        IconKind::Collapse
                    },
                    if compact { accent } else { icon_fg },
                ),
                ToolbarSlot::Settings => (IconKind::Settings, icon_fg),
                ToolbarSlot::ColorDot => unreachable!(),
            };

            let draw_sz = if compact { 20.0 * s } else { isz };
            draw_icon(&mut pm, kind, cx_i, cy_i, draw_sz, fg);

            // Subtle amber indicator dot on the active drawing tool when Universal Auto-Fade is ON.
            if state.auto_fade_mode
                && is_active
                && matches!(
                    hit.slot,
                    ToolbarSlot::Pen
                        | ToolbarSlot::Highlighter
                        | ToolbarSlot::Shape
                        | ToolbarSlot::Text
                )
            {
                let mut dot = PathBuilder::new();
                dot.push_circle(hit.x + hit.w - 6.0 * s, hit.y + 6.0 * s, 2.7 * s);
                if let Some(dp) = dot.finish() {
                    let mut dp_paint = Paint {
                        anti_alias: true,
                        ..Paint::default()
                    };
                    dp_paint.set_color_rgba8(251, 191, 36, 255);
                    pm.fill_path(&dp, &dp_paint, FillRule::Winding, Transform::identity(), None);
                }
            }
        }

        self.surface.upload_rgba_full(pm.data());
        self.surface.present_full(self.hwnd, self.pos_x, self.pos_y);

        if self.popout_open {
            self.render_popout(state, strings, theme, vs);
        }
    }

    pub fn render_popout(
        &mut self,
        state: &AppState,
        strings: Strings,
        theme: &ThemePalette,
        vs: VirtualScreen,
    ) {
        let s = self.dpi_scale;
        let pad = 12.0 * s;
        let swatch = 24.0 * s;
        let gap = 7.0 * s;
        let cols = 4usize;
        let rows = 3usize;

        let inner_w = (cols as f32 * swatch + (cols - 1) as f32 * gap).max(176.0 * s);
        let w = (inner_w + pad * 2.0).ceil() as i32;
        let color_block_h = rows as f32 * swatch + (rows - 1) as f32 * gap;
        let size_row_y = pad + color_block_h + 12.0 * s;
        let size_row_h = 28.0 * s;
        let shape_row_y = size_row_y + size_row_h + 10.0 * s;
        let shape_row_h = 28.0 * s;
        let style_row_y = shape_row_y + shape_row_h + 8.0 * s;
        let style_row_h = 24.0 * s;
        let h = (style_row_y + style_row_h + pad).ceil() as i32;

        self.popout_hits.clear();
        let _ = self.popout_surface.resize(w, h);
        let mut pm = Pixmap::new(w as u32, h as u32).unwrap();

        render_rounded_rect(
            &mut pm,
            0.5,
            0.5,
            w as f32 - 1.0,
            h as f32 - 1.0,
            12.0 * s,
            c_rgb(theme.bg, 246),
            Some((c_rgba(theme.border), 1.0 * s)),
        );

        let accent_bg = c_rgb(theme.accent, if theme.is_light { 42 } else { 56 });
        let hov_bg = if theme.is_light {
            Color::from_rgba8(15, 23, 42, 18)
        } else {
            Color::from_rgba8(255, 255, 255, 24)
        };

        // 12 color swatches (4×3).
        let sw_cell = inner_w / cols as f32;
        for (idx, rgb) in PALETTE_COLORS.iter().enumerate() {
            let col = idx % cols;
            let row = idx / cols;
            let x = pad + col as f32 * sw_cell;
            let y = pad + row as f32 * (swatch + gap);
            let cx = x + sw_cell * 0.5;
            let cy = y + swatch * 0.5;
            let is_sel = state.color_index == idx;
            let is_hov = self.hover_popout == Some(PopoutItem::Color(idx));

            let mut pb = PathBuilder::new();
            pb.push_circle(cx, cy, swatch * 0.42);
            if let Some(p) = pb.finish() {
                let mut fill = Paint::default();
                fill.set_color_rgba8(rgb[0], rgb[1], rgb[2], 255);
                fill.anti_alias = true;
                pm.fill_path(&p, &fill, FillRule::Winding, Transform::identity(), None);

                let mut border = Paint::default();
                if is_sel {
                    border.set_color(c_rgb(theme.text, 255));
                } else if is_hov {
                    border.set_color(c_rgb(theme.accent, 230));
                } else {
                    border.set_color(c_rgba(theme.border));
                }
                border.anti_alias = true;
                pm.stroke_path(
                    &p,
                    &border,
                    &Stroke {
                        width: if is_sel { 2.2 * s } else { 1.0 * s },
                        ..Stroke::default()
                    },
                    Transform::identity(),
                    None,
                );
            }
            self.popout_hits.push(PopoutHit {
                item: PopoutItem::Color(idx),
                x,
                y,
                w: sw_cell,
                h: swatch,
            });
        }

        // Divider
        render_rounded_rect(&mut pm, pad, size_row_y - 6.0 * s, inner_w, 1.0, 0.5, c_rgba(theme.border), None);

        // 4 brush width dots.
        let cell_w = inner_w / 4.0;
        for (i, &bw) in PRESET_WIDTHS.iter().enumerate() {
            let x = pad + i as f32 * cell_w;
            let y = size_row_y;
            let is_sel = (state.pen_width - bw).abs() < 1.2;
            let is_hov = self.hover_popout == Some(PopoutItem::Width(i));
            if is_sel || is_hov {
                render_rounded_rect(
                    &mut pm,
                    x + 1.0,
                    y,
                    cell_w - 2.0,
                    size_row_h,
                    7.0 * s,
                    if is_sel { accent_bg } else { hov_bg },
                    None,
                );
            }
            let r = (2.2 + i as f32 * 2.0) * s;
            let mut pb = PathBuilder::new();
            pb.push_circle(x + cell_w * 0.5, y + size_row_h * 0.5, r);
            if let Some(p) = pb.finish() {
                let mut fill = Paint::default();
                fill.set_color(c_rgb(theme.text, 245));
                fill.anti_alias = true;
                pm.fill_path(&p, &fill, FillRule::Winding, Transform::identity(), None);
            }
            self.popout_hits.push(PopoutHit {
                item: PopoutItem::Width(i),
                x,
                y,
                w: cell_w,
                h: size_row_h,
            });
        }

        // Divider
        render_rounded_rect(&mut pm, pad, shape_row_y - 5.0 * s, inner_w, 1.0, 0.5, c_rgba(theme.border), None);

        // 5 shape quick-pickers: Arrow, Line, Rect, Ellipse, StepBadge (1-2-3!).
        let sh_w = inner_w / 5.0;
        let shape_items: [(PopoutItem, IconKind, bool); 5] = [
            (
                PopoutItem::Shape(ShapeKind::Arrow),
                IconKind::Arrow,
                state.active_shape == ShapeKind::Arrow && state.tool.is_shape(),
            ),
            (
                PopoutItem::Shape(ShapeKind::Line),
                IconKind::Line,
                state.active_shape == ShapeKind::Line && state.tool.is_shape(),
            ),
            (
                PopoutItem::Shape(ShapeKind::Rectangle),
                IconKind::Rect,
                state.active_shape == ShapeKind::Rectangle && state.tool.is_shape(),
            ),
            (
                PopoutItem::Shape(ShapeKind::Ellipse),
                IconKind::Ellipse,
                state.active_shape == ShapeKind::Ellipse && state.tool.is_shape(),
            ),
            (
                PopoutItem::StepStamp,
                IconKind::StepBadge,
                state.tool == Tool::StepStamp,
            ),
        ];
        for (i, (item, icon, is_sel)) in shape_items.iter().enumerate() {
            let x = pad + i as f32 * sh_w;
            let y = shape_row_y;
            let is_hov = self.hover_popout == Some(*item);
            if *is_sel || is_hov {
                render_rounded_rect(
                    &mut pm,
                    x + 1.0,
                    y,
                    sh_w - 2.0,
                    shape_row_h,
                    7.0 * s,
                    if *is_sel { accent_bg } else { hov_bg },
                    None,
                );
            }
            draw_icon(
                &mut pm,
                *icon,
                x + sh_w * 0.5,
                y + shape_row_h * 0.5,
                15.5 * s,
                if *is_sel {
                    c_rgb(theme.accent, 255)
                } else {
                    c_rgb(theme.text, 240)
                },
            );
            self.popout_hits.push(PopoutHit {
                item: *item,
                x,
                y,
                w: sh_w,
                h: shape_row_h,
            });
        }

        // Compact style chips row: Fill/Outline | Dash/Solid | Auto-Fade | Reset Step #1.
        let chip_gap = 4.0 * s;
        let chip_w = (inner_w - chip_gap * 3.0) / 4.0;
        let chips: [(PopoutItem, &str, bool); 4] = [
            (
                PopoutItem::ToggleFill,
                if state.shape_style.filled {
                    strings.shape_fill
                } else {
                    strings.shape_outline
                },
                state.shape_style.filled,
            ),
            (
                PopoutItem::ToggleDash,
                if state.shape_style.dashed {
                    strings.shape_dashed
                } else {
                    strings.shape_solid
                },
                state.shape_style.dashed,
            ),
            (
                PopoutItem::ToggleAutoFade,
                strings.chip_fade,
                state.auto_fade_mode,
            ),
            (PopoutItem::ResetStep, strings.step_reset, false),
        ];
        for (i, (item, lbl, active)) in chips.iter().enumerate() {
            let x = pad + i as f32 * (chip_w + chip_gap);
            let y = style_row_y;
            let is_hov = self.hover_popout == Some(*item);
            render_rounded_rect(
                &mut pm,
                x,
                y,
                chip_w,
                style_row_h,
                6.0 * s,
                if *active {
                    accent_bg
                } else if is_hov {
                    hov_bg
                } else {
                    c_rgb(theme.surface, 180)
                },
                Some((
                    if *active {
                        c_rgb(theme.accent, 180)
                    } else {
                        c_rgba(theme.border)
                    },
                    1.0,
                )),
            );
            let (tw, th) = measure_text_styled(lbl, 10.2 * s, "Segoe UI", *active);
            draw_text_onto_pixmap(
                &mut pm,
                lbl,
                x + (chip_w - tw) * 0.5,
                y + (style_row_h - th) * 0.5,
                10.2 * s,
                [
                    if *active { theme.accent[0] } else { theme.text[0] },
                    if *active { theme.accent[1] } else { theme.text[1] },
                    if *active { theme.accent[2] } else { theme.text[2] },
                    255,
                ],
                "Segoe UI",
            );
            self.popout_hits.push(PopoutHit {
                item: *item,
                x,
                y,
                w: chip_w,
                h: style_row_h,
            });
        }

        let mut rc = windows_sys::Win32::Foundation::RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        unsafe { GetWindowRect(self.hwnd, &mut rc) };
        let px_raw = if rc.right + w + 10 <= vs.x + vs.width {
            rc.right + (8.0 * s) as i32
        } else {
            rc.left - w - (8.0 * s) as i32
        };
        let py_raw = rc.top + (120.0 * s) as i32;
        let (px, py) = vs.clamp_window_pos(px_raw, py_raw, w, h);

        self.popout_surface.upload_rgba_full(pm.data());
        self.popout_surface.present_full(self.popout_hwnd, px, py);
        unsafe {
            SetWindowPos(
                self.popout_hwnd,
                HWND_TOPMOST,
                px,
                py,
                w,
                h,
                SWP_NOACTIVATE,
            );
        }
    }

    pub fn slot_tooltip(
        slot: ToolbarSlot,
        compact: bool,
        strings: Strings,
        hotkeys: &crate::config::HotkeyMap,
    ) -> (&'static str, Option<String>) {
        match slot {
            ToolbarSlot::DragGrip => (strings.drag_hint, None),
            ToolbarSlot::Cursor => (strings.tool_cursor, Some(hotkeys.cursor.format())),
            ToolbarSlot::Pen => (strings.tool_pen, Some(hotkeys.pen.format())),
            ToolbarSlot::Highlighter => (strings.tool_highlighter, Some(hotkeys.highlighter.format())),
            ToolbarSlot::Eraser => (strings.tool_eraser, Some(hotkeys.eraser.format())),
            ToolbarSlot::Shape => (strings.tool_shape, Some(hotkeys.shape.format())),
            ToolbarSlot::Text => (strings.tool_text, Some(hotkeys.text.format())),
            ToolbarSlot::Laser => (strings.tool_fading, Some(hotkeys.fading_ink.format())),
            ToolbarSlot::ColorDot => (strings.color_palette, None),
            ToolbarSlot::Board => (strings.board_cycle, Some(hotkeys.board_cycle.format())),
            ToolbarSlot::Spotlight => (strings.spotlight, Some(hotkeys.spotlight.format())),
            ToolbarSlot::Undo => (strings.undo, Some(HotkeyAction::Undo.get(hotkeys).format())),
            ToolbarSlot::Redo => (strings.redo, Some(HotkeyAction::Redo.get(hotkeys).format())),
            ToolbarSlot::HideInk => (strings.hide_ink, Some(hotkeys.hide_ink.format())),
            ToolbarSlot::Clear => (strings.clear_all, Some(hotkeys.clear.format())),
            ToolbarSlot::Screenshot => (strings.screenshot, Some(hotkeys.screenshot.format())),
            ToolbarSlot::FlipOrient => (strings.flip_orient, None),
            ToolbarSlot::Collapse => (
                if compact {
                    strings.expand
                } else {
                    strings.collapse
                },
                None,
            ),
            ToolbarSlot::Settings => (strings.settings, None),
        }
    }
}

impl Drop for ToolbarWindow {
    fn drop(&mut self) {
        unsafe {
            if !self.tooltip_hwnd.is_null() {
                DestroyWindow(self.tooltip_hwnd);
            }
            if !self.popout_hwnd.is_null() {
                DestroyWindow(self.popout_hwnd);
            }
            if !self.hwnd.is_null() {
                DestroyWindow(self.hwnd);
            }
        }
    }
}
