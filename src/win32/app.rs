use crate::config::{
    AppConfig, HotkeyAction, Language, SpotlightStyle, Strings, ToolbarOrientation,
};
use crate::geometry::{constrain_freehand_line, constrain_shape_end, shape_exact_bounds};
use crate::renderer::canvas::{BrushRing, CanvasToast, LivePreview};
use crate::renderer::{copy_rgba_to_bgra_rect, CanvasRenderer, GdiPlusGuard};
use crate::state::{
    AppState, BoardMode, BoundingBox, DrawableItem, FadingStroke, StrokePoint, Tool, PRESET_WIDTHS,
};
use crate::win32::canvas_wnd::CanvasWindow;
use crate::win32::hotkeys::{
    HotkeyManager, PAGE_NEXT_ID, PAGE_PREV_ID, QUICK_COLOR_BASE_ID, QUICK_COLOR_COUNT,
    TIMER_RESET_ID, TIMER_TOGGLE_ID,
};
use crate::win32::screenshot::{
    copy_rgba_to_clipboard, render_snip_overlay, save_rgba_png, ScreenSnapshot,
};
use crate::win32::settings_wnd::{SettingsAction, SettingsWindow};
use crate::win32::shortcuts;
use crate::win32::spotlight_wnd::SpotlightWindow;
use crate::win32::toolbar_wnd::{PopoutItem, ToolbarSlot, ToolbarWindow};
use crate::win32::tray::{
    TrayIcon, MENU_CLEAR, MENU_CURSOR_MODE, MENU_EXIT, MENU_LANG_EN, MENU_LANG_VI,
    MENU_OPEN_SHOTS, MENU_PAGE_NEXT, MENU_SETTINGS, MENU_TIMER_RESET, MENU_TIMER_TOGGLE,
    MENU_TOGGLE_INK, MENU_TOGGLE_TOOLBAR, WM_TRAY_CALLBACK,
};
use crate::win32::{register_window_class, system_dpi_scale, wide_null, VirtualScreen};
use std::cell::RefCell;
use std::ptr;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
    PostQuitMessage, TranslateMessage, HWND_MESSAGE, MSG, WM_HOTKEY, WM_LBUTTONUP, WM_RBUTTONUP,
};

const MSG_CLASS: &str = "ZenPen_MessageHost";

thread_local! {
    static APP_INSTANCE: RefCell<Option<AppController>> = const { RefCell::new(None) };
}

pub fn with_app<F: FnOnce(&mut AppController)>(f: F) {
    APP_INSTANCE.with(|cell| {
        if let Ok(mut borrow) = cell.try_borrow_mut() {
            if let Some(app) = borrow.as_mut() {
                f(app);
            }
        }
    });
}

enum DragState {
    None,
    Freehand {
        points: Vec<StrokePoint>,
        is_highlighter: bool,
        is_fading: bool,
    },
    Shape {
        start: (f32, f32),
        cur: (f32, f32),
    },
    Eraser,
    Snip {
        start: Option<(f32, f32)>,
        cur: (f32, f32),
    },
}

unsafe extern "system" fn msg_host_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_HOTKEY => {
            let id = wparam as i32;
            if (QUICK_COLOR_BASE_ID..QUICK_COLOR_BASE_ID + QUICK_COLOR_COUNT as i32).contains(&id) {
                let idx = (id - QUICK_COLOR_BASE_ID) as usize;
                with_app(|a| a.quick_select_color(idx));
                return 0;
            }
            match id {
                PAGE_PREV_ID => {
                    with_app(|a| a.action_switch_page_delta(-1));
                    return 0;
                }
                PAGE_NEXT_ID => {
                    with_app(|a| a.action_switch_page_delta(1));
                    return 0;
                }
                TIMER_TOGGLE_ID => {
                    with_app(|a| a.action_toggle_timer());
                    return 0;
                }
                TIMER_RESET_ID => {
                    with_app(|a| a.action_reset_timer());
                    return 0;
                }
                _ => {}
            }
            if let Some(action) = HotkeyAction::from_id(id) {
                with_app(|a| a.handle_hotkey(action));
            }
            return 0;
        }
        WM_TRAY_CALLBACK => {
            let ev = (lparam & 0xFFFF) as u32;
            if ev == WM_LBUTTONUP {
                with_app(|a| a.on_tray_left_click());
                return 0;
            }
            if ev == WM_RBUTTONUP {
                with_app(|a| a.on_tray_right_click());
                return 0;
            }
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

struct CountdownTimer {
    remaining_secs: u32,
    running: bool,
    visible: bool,
    last_tick: Instant,
}

pub struct AppController {
    pub config: AppConfig,
    pub state: AppState,
    pub dpi_scale: f32,
    pub vscreen: VirtualScreen,
    _gdiplus: GdiPlusGuard,
    msg_hwnd: HWND,
    renderer: CanvasRenderer,
    canvas: CanvasWindow,
    toolbar: ToolbarWindow,
    spotlight: SpotlightWindow,
    hotkeys: HotkeyManager,
    tray: TrayIcon,
    settings: Option<SettingsWindow>,
    drag: DragState,
    last_live_bounds: Option<BoundingBox>,
    last_pen_pressure: f32,
    brush_ring: Option<BrushRing>,
    toast: Option<CanvasToast>,
    timer: CountdownTimer,
    snip_snapshot: Option<ScreenSnapshot>,
}

impl AppController {
    pub fn start() -> Result<(), &'static str> {
        let gdiplus = GdiPlusGuard::init().map_err(|_| "GdiplusStartup failed")?;
        let first_run = !AppConfig::config_path().exists();
        let mut config = AppConfig::load();
        config.sanitize();
        config.launch_at_startup = shortcuts::is_windows_startup_enabled();
        let dpi_scale = system_dpi_scale();
        let vscreen = VirtualScreen::query();

        register_window_class(MSG_CLASS, Some(msg_host_proc))
            .map_err(|_| "register msg host class failed")?;
        let hinst = unsafe { GetModuleHandleW(ptr::null()) };
        let msg_hwnd = unsafe {
            CreateWindowExW(
                0,
                wide_null(MSG_CLASS).as_ptr(),
                wide_null("ZenPen Host").as_ptr(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                ptr::null_mut(),
                hinst,
                ptr::null(),
            )
        };
        if msg_hwnd.is_null() {
            return Err("CreateWindowExW message host failed");
        }

        let renderer = CanvasRenderer::new(vscreen.width as u32, vscreen.height as u32);
        let canvas = CanvasWindow::new(vscreen)?;
        let (tx, ty) = vscreen.clamp_window_pos(
            config.toolbar_x,
            config.toolbar_y,
            (48.0 * dpi_scale) as i32,
            (420.0 * dpi_scale) as i32,
        );
        let toolbar = ToolbarWindow::new(tx, ty, dpi_scale)?;
        let spotlight = SpotlightWindow::new(
            config.spotlight_radius,
            config.magnifier_zoom,
            config.spotlight_color,
            config.spotlight_style,
            dpi_scale,
            vscreen,
        )?;
        let mut hotkeys = HotkeyManager::new();
        hotkeys.register_all(msg_hwnd, &config.hotkeys);
        let tray = TrayIcon::new(msg_hwnd, config.language);
        let initial_secs = config.countdown_minutes.saturating_mul(60);

        let mut controller = Self {
            config,
            state: AppState::new(),
            dpi_scale,
            vscreen,
            _gdiplus: gdiplus,
            msg_hwnd,
            renderer,
            canvas,
            toolbar,
            spotlight,
            hotkeys,
            tray,
            settings: None,
            drag: DragState::None,
            last_live_bounds: None,
            last_pen_pressure: 1.0,
            brush_ring: None,
            toast: None,
            timer: CountdownTimer {
                remaining_secs: initial_secs,
                running: false,
                visible: false,
                last_tick: Instant::now(),
            },
            snip_snapshot: None,
        };
        controller.render_canvas(None);
        controller.render_toolbar();
        controller.toolbar.set_visible(true);
        if first_run {
            let msg = controller.strings().toast_welcome;
            controller.toast = Some(CanvasToast {
                text: msg.to_string(),
                expires_at: Instant::now() + Duration::from_millis(4200),
            });
            controller.ensure_anim_timer();
            controller.render_canvas(None);
        }

        APP_INSTANCE.with(|cell| {
            *cell.borrow_mut() = Some(controller);
        });

        unsafe {
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        APP_INSTANCE.with(|cell| {
            if let Some(mut app) = cell.borrow_mut().take() {
                app.shutdown();
            }
        });
        Ok(())
    }

    fn shutdown(&mut self) {
        self.hotkeys.unregister_all(self.msg_hwnd);
        self.config.toolbar_x = self.toolbar.pos_x;
        self.config.toolbar_y = self.toolbar.pos_y;
        let _ = self.config.save();
        if !self.msg_hwnd.is_null() {
            unsafe { DestroyWindow(self.msg_hwnd) };
            self.msg_hwnd = ptr::null_mut();
        }
    }

    fn strings(&self) -> Strings {
        Strings::for_lang(self.config.language)
    }

    pub fn snip_active(&self) -> bool {
        self.snip_snapshot.is_some()
    }

    pub fn set_last_pen_pressure(&mut self, pressure: f32) {
        self.last_pen_pressure = pressure.clamp(0.3, 1.75);
    }

    fn show_toast(&mut self, text: impl Into<String>) {
        self.toast = Some(CanvasToast {
            text: text.into(),
            expires_at: Instant::now() + Duration::from_millis(2000),
        });
        self.ensure_anim_timer();
        self.render_canvas(None);
    }

    fn ensure_anim_timer(&self) {
        let now = Instant::now();
        let active = !self.state.fading_strokes.is_empty()
            || self.brush_ring.as_ref().is_some_and(|r| now < r.expires_at)
            || self.toast.as_ref().is_some_and(|t| now < t.expires_at)
            || self.timer.running;
        self.canvas.set_anim_timer(active);
    }

    fn render_toolbar(&mut self) {
        let theme = self.config.resolved_theme();
        let strings = self.strings();
        self.toolbar.render(
            &self.state,
            self.config.orientation,
            self.config.compact_mode,
            self.config.toolbar_scale,
            &theme,
            strings,
            self.vscreen,
        );
    }

    fn render_canvas(&mut self, dirty: Option<BoundingBox>) {
        if self.snip_snapshot.is_some() {
            self.render_snip_frame();
            return;
        }
        let now = Instant::now();
        let preview = match &self.drag {
            DragState::Freehand {
                points,
                is_highlighter,
                is_fading,
            } => Some(LivePreview::Freehand {
                points: points.clone(),
                color: self.state.color,
                width: self.state.effective_width(),
                is_highlighter: *is_highlighter,
                is_fading: *is_fading,
            }),
            DragState::Shape { start, cur } => Some(LivePreview::Shape {
                kind: self.state.active_shape,
                start: *start,
                end: *cur,
                color: self.state.color,
                width: self.state.effective_width(),
                filled: self.state.shape_style.filled,
                dashed: self.state.shape_style.dashed,
                rounded: self.config.shape_rounded_rect,
            }),
            _ => None,
        };

        let clip = dirty.and_then(|bb| bb.to_clamped_i32(self.renderer.width, self.renderer.height));
        let timer_buf = if self.timer.visible {
            let mins = self.timer.remaining_secs / 60;
            let secs = self.timer.remaining_secs % 60;
            Some((
                format!("{mins:02}:{secs:02}"),
                self.timer.remaining_secs <= 30,
            ))
        } else {
            None
        };
        let timer_pill = timer_buf.as_ref().map(|(s, u)| (s.as_str(), *u));

        self.renderer.render_frame_region(
            &self.state,
            preview.as_ref(),
            self.brush_ring.as_ref(),
            self.toast.as_ref(),
            self.config.highlighter_opacity,
            now,
            self.dpi_scale,
            clip,
            timer_pill,
        );

        let src = self.renderer.composite.data();
        let w = self.renderer.width as usize;
        let h = self.renderer.height as usize;

        if let Some((x0, y0, x1, y1)) = clip {
            if self.state.fading_strokes.is_empty()
                && self.brush_ring.is_none()
                && self.toast.is_none()
                && timer_pill.is_none()
            {
                copy_rgba_to_bgra_rect(
                    src,
                    self.canvas.surface.pixels_mut(),
                    w,
                    h,
                    x0 as usize,
                    y0 as usize,
                    x1 as usize,
                    y1 as usize,
                );
                let r = RECT {
                    left: x0,
                    top: y0,
                    right: x1,
                    bottom: y1,
                };
                self.canvas.present_dirty(Some(r));
                if self.toolbar.is_visible() {
                    self.canvas.ensure_below_toolbar(self.toolbar.hwnd);
                }
                return;
            }
        }

        self.canvas.surface.upload_rgba_full(src);
        self.canvas.present_full();
        if self.toolbar.is_visible() {
            self.canvas.ensure_below_toolbar(self.toolbar.hwnd);
        }
    }

    fn render_snip_frame(&mut self) {
        let Some(snap) = &self.snip_snapshot else {
            return;
        };
        let (start, cur) = match &self.drag {
            DragState::Snip { start, cur } => (*start, *cur),
            _ => (None, (0.0, 0.0)),
        };
        let hint = self.strings().snip_hint;
        render_snip_overlay(
            self.canvas.surface.pixels_mut(),
            snap,
            start,
            cur,
            hint,
            self.dpi_scale,
        );
        self.canvas.present_full();
    }

    fn quick_select_color(&mut self, idx: usize) {
        self.state.set_color_index(idx);
        if self.toolbar.popout_open {
            let theme = self.config.resolved_theme();
            let strings = self.strings();
            self.toolbar
                .render_popout(&self.state, strings, &theme, self.vscreen);
        }
        self.render_toolbar();
    }

    pub fn select_tool(&mut self, tool: Tool) {
        if self.snip_active() {
            self.cancel_snip();
        }
        if self.canvas.has_active_edit() {
            self.canvas.destroy_inline_edit();
        }
        self.drag = DragState::None;
        self.last_live_bounds = None;
        let prev_ct = self.state.tool.is_click_through();
        self.state.tool = tool;
        let next_ct = tool.is_click_through();
        if prev_ct != next_ct || self.state.board_mode != BoardMode::Transparent {
            let effective_ct = next_ct && self.state.board_mode == BoardMode::Transparent;
            self.canvas.set_click_through(effective_ct);
        }
        self.render_canvas(None);
        self.render_toolbar();
    }

    pub fn handle_hotkey(&mut self, action: HotkeyAction) {
        match action {
            HotkeyAction::Cursor => {
                if self.state.board_mode != BoardMode::Transparent {
                    self.state.board_mode = BoardMode::Transparent;
                    self.renderer.invalidate_static();
                }
                self.select_tool(Tool::Cursor);
            }
            HotkeyAction::Pen => self.select_tool(Tool::Pen),
            HotkeyAction::Highlighter => self.select_tool(Tool::Highlighter),
            HotkeyAction::Eraser => self.select_tool(Tool::Eraser),
            HotkeyAction::Shape => {
                if self.state.tool.is_shape() {
                    self.state.active_shape = self.state.active_shape.next();
                }
                self.select_tool(Tool::Shape(self.state.active_shape));
            }
            HotkeyAction::Text => self.select_tool(Tool::Text),
            HotkeyAction::FadingInk => self.select_tool(Tool::FadingInk),
            HotkeyAction::BoardCycle => self.action_cycle_board(),
            HotkeyAction::Spotlight => self.action_toggle_spotlight(),
            HotkeyAction::Undo => self.action_undo(),
            HotkeyAction::Redo => self.action_redo(),
            HotkeyAction::HideInk => self.action_toggle_hide_ink(),
            HotkeyAction::Clear => self.action_clear(),
            HotkeyAction::Screenshot => self.action_start_snip(),
            HotkeyAction::GhostMode => self.action_toggle_ghost_mode(),
            HotkeyAction::EmergencyQuit => unsafe { PostQuitMessage(0) },
        }
    }

    pub fn on_escape_pressed(&mut self) {
        if self.snip_active() {
            self.cancel_snip();
            return;
        }
        if self.canvas.has_active_edit() {
            self.canvas.destroy_inline_edit();
            return;
        }
        self.select_tool(Tool::Cursor);
    }

    pub fn action_undo(&mut self) {
        if self.state.undo() {
            self.renderer.invalidate_static();
            self.render_canvas(None);
            self.render_toolbar();
        }
    }

    pub fn action_redo(&mut self) {
        if self.state.redo() {
            self.renderer.invalidate_static();
            self.render_canvas(None);
            self.render_toolbar();
        }
    }

    pub fn action_clear(&mut self) {
        if self.state.clear_all() {
            self.renderer.invalidate_static();
            let msg = self.strings().toast_cleared;
            self.show_toast(msg);
            self.render_toolbar();
        }
    }

    pub fn action_toggle_hide_ink(&mut self) {
        self.state.ink_hidden = !self.state.ink_hidden;
        self.renderer.invalidate_static();
        let msg = if self.state.ink_hidden {
            self.strings().toast_ink_hidden
        } else {
            self.strings().toast_ink_shown
        };
        self.show_toast(msg);
        self.render_toolbar();
    }

    pub fn action_cycle_board(&mut self) {
        let mode = self.state.cycle_board_mode();
        if mode != BoardMode::Transparent && self.state.tool.is_click_through() {
            self.state.tool = Tool::Pen;
        }
        let ct = self.state.tool.is_click_through() && mode == BoardMode::Transparent;
        self.canvas.set_click_through(ct);
        let msg = match mode {
            BoardMode::Transparent => self.strings().toast_transparent,
            BoardMode::Whiteboard => self.strings().toast_whiteboard,
            BoardMode::Blackboard => self.strings().toast_blackboard,
        };
        self.show_toast(msg);
        self.render_toolbar();
    }

    pub fn action_toggle_spotlight(&mut self) {
        self.state.spotlight_enabled = !self.state.spotlight_enabled;
        self.spotlight.set_enabled(self.state.spotlight_enabled);
        self.render_toolbar();
    }

    fn toggle_spotlight_style(&mut self) {
        self.config.spotlight_style = self.config.spotlight_style.next();
        self.spotlight.update_style(
            self.config.spotlight_radius,
            self.config.magnifier_zoom,
            self.config.spotlight_color,
            self.config.spotlight_style,
            self.dpi_scale,
        );
        if !self.state.spotlight_enabled {
            self.state.spotlight_enabled = true;
            self.spotlight.set_enabled(true);
        }
        let msg = match self.config.spotlight_style {
            SpotlightStyle::Halo => self.strings().toast_spot_halo,
            SpotlightStyle::StageDim => self.strings().toast_spot_stage,
            SpotlightStyle::Magnifier => self.strings().toast_spot_mag,
        };
        let _ = self.config.save();
        self.show_toast(msg);
        self.render_toolbar();
    }

    pub fn action_switch_page_delta(&mut self, delta: i32) {
        let idx = if delta < 0 {
            self.state.prev_page()
        } else {
            self.state.next_page()
        };
        self.renderer.invalidate_static();
        let label = format!("{} {} / 3", self.strings().toast_page_fmt, idx + 1);
        self.show_toast(label);
        self.render_toolbar();
    }

    pub fn action_toggle_timer(&mut self) {
        if !self.timer.visible || self.timer.remaining_secs == 0 {
            self.timer.remaining_secs = self.config.countdown_minutes.saturating_mul(60);
            self.timer.visible = true;
            self.timer.running = true;
            self.timer.last_tick = Instant::now();
        } else {
            self.timer.running = !self.timer.running;
            self.timer.last_tick = Instant::now();
        }
        self.ensure_anim_timer();
        self.render_canvas(None);
    }

    pub fn action_reset_timer(&mut self) {
        self.timer.running = false;
        self.timer.visible = false;
        self.timer.remaining_secs = self.config.countdown_minutes.saturating_mul(60);
        self.ensure_anim_timer();
        self.render_canvas(None);
    }

    pub fn action_toggle_ghost_mode(&mut self) {
        self.state.ghost_mode = !self.state.ghost_mode;
        self.toolbar.set_visible(!self.state.ghost_mode);
        if self.state.ghost_mode {
            let msg = self.strings().toast_ghost_on;
            self.show_toast(msg);
        } else {
            self.render_toolbar();
        }
    }

    pub fn action_start_snip(&mut self) {
        if self.snip_active() {
            return;
        }
        self.toolbar.close_popout();
        self.toolbar.hide_tooltip();
        let was_toolbar_vis = self.toolbar.is_visible();
        if was_toolbar_vis {
            self.toolbar.set_visible(false);
        }
        self.spotlight.hide_temporarily();
        unsafe { windows_sys::Win32::Graphics::Gdi::UpdateWindow(self.canvas.hwnd) };
        let snap = ScreenSnapshot::capture_virtual_screen(self.vscreen);
        match snap {
            Ok(s) => {
                self.snip_snapshot = Some(s);
                self.drag = DragState::Snip {
                    start: None,
                    cur: (0.0, 0.0),
                };
                self.canvas.set_click_through(false);
                self.render_snip_frame();
            }
            Err(_) => {
                if was_toolbar_vis && !self.state.ghost_mode {
                    self.toolbar.set_visible(true);
                }
                self.spotlight.restore_after_capture();
            }
        }
    }

    pub fn cancel_snip(&mut self) {
        self.snip_snapshot = None;
        self.drag = DragState::None;
        let ct = self.state.tool.is_click_through() && self.state.board_mode == BoardMode::Transparent;
        self.canvas.set_click_through(ct);
        if !self.state.ghost_mode {
            self.toolbar.set_visible(true);
            self.render_toolbar();
        }
        self.spotlight.restore_after_capture();
        self.render_canvas(None);
    }

    pub fn confirm_snip_fullscreen(&mut self) {
        let Some(snap) = &self.snip_snapshot else {
            return;
        };
        let (w, h) = (snap.width, snap.height);
        self.finish_snip_rect(0, 0, w, h);
    }

    fn finish_snip_rect(&mut self, x0: i32, y0: i32, x1: i32, y1: i32) {
        let Some(snap) = self.snip_snapshot.take() else {
            return;
        };
        self.drag = DragState::None;
        let cropped = snap.crop(x0, y0, x1, y1);
        let ct = self.state.tool.is_click_through() && self.state.board_mode == BoardMode::Transparent;
        self.canvas.set_click_through(ct);
        if !self.state.ghost_mode {
            self.toolbar.set_visible(true);
            self.render_toolbar();
        }
        self.spotlight.restore_after_capture();

        if let Some((cw, ch, rgba)) = cropped {
            let copied = if self.config.auto_copy_clipboard {
                copy_rgba_to_clipboard(self.msg_hwnd, cw, ch, &rgba)
            } else {
                false
            };
            let saved = save_rgba_png(&self.config.screenshot_dir, cw, ch, &rgba).is_ok();
            if saved {
                let msg = if copied {
                    self.strings().toast_saved_copied
                } else {
                    self.strings().toast_saved_only
                };
                self.show_toast(msg);
                return;
            }
        }
        self.render_canvas(None);
    }

    pub fn on_canvas_mouse_down(&mut self, x: f32, y: f32) {
        self.toolbar.close_popout();
        if self.snip_active() {
            self.drag = DragState::Snip {
                start: Some((x, y)),
                cur: (x, y),
            };
            self.canvas.capture_mouse();
            self.render_snip_frame();
            return;
        }
        if self.canvas.has_active_edit() {
            return;
        }
        match self.state.tool {
            Tool::Cursor => {}
            Tool::Pen | Tool::Highlighter | Tool::FadingInk => {
                let p = StrokePoint::new(x, y, self.last_pen_pressure);
                let pad = self.state.effective_width() * 2.2 + 16.0;
                self.last_live_bounds = Some(BoundingBox::from_rect(x, y, x, y, pad));
                self.drag = DragState::Freehand {
                    points: vec![p],
                    is_highlighter: self.state.tool == Tool::Highlighter,
                    is_fading: self.state.tool == Tool::FadingInk,
                };
                self.canvas.capture_mouse();
                self.render_canvas(self.last_live_bounds);
            }
            Tool::Shape(_) => {
                let bb = shape_exact_bounds(
                    self.state.active_shape,
                    (x, y),
                    (x, y),
                    self.state.effective_width(),
                );
                self.last_live_bounds = Some(bb);
                self.drag = DragState::Shape {
                    start: (x, y),
                    cur: (x, y),
                };
                self.canvas.capture_mouse();
            }
            Tool::StepStamp => {
                let bb = self.state.place_step_badge(x, y, self.dpi_scale);
                self.renderer.invalidate_static();
                self.render_canvas(Some(bb));
                self.render_toolbar();
            }
            Tool::Eraser => {
                self.state.begin_erase_gesture();
                self.drag = DragState::Eraser;
                self.canvas.capture_mouse();
                if let Some(bb) = self.state.erase_at(x, y, self.state.effective_width() * 0.5) {
                    self.renderer.invalidate_static();
                    self.render_canvas(Some(bb));
                }
            }
            Tool::Text => {
                let fs = self.state.text_font_size(self.dpi_scale);
                let bg_light = self.state.board_mode == BoardMode::Whiteboard;
                self.canvas.spawn_inline_edit(x, y, fs, self.state.color, bg_light);
            }
        }
    }

    pub fn on_canvas_mouse_move(&mut self, x: f32, y: f32, shift: bool) {
        match &mut self.drag {
            DragState::None => {}
            DragState::Freehand {
                points,
                is_highlighter,
                is_fading,
            } => {
                let width = self.state.effective_width();
                // Hold Shift in Pen / Highlighter mode to draw a clean straight snapped line!
                if shift && !*is_fading {
                    let start = points[0];
                    let snapped = constrain_freehand_line((start.x, start.y), (x, y));
                    let p_end = StrokePoint::new(snapped.0, snapped.1, 1.0);
                    points.truncate(1);
                    points.push(p_end);
                    let cur_bb = BoundingBox::from_points(points, width * 2.0 + 16.0);
                    let dirty = match self.last_live_bounds {
                        Some(prev) => prev.union(&cur_bb),
                        None => cur_bb,
                    };
                    self.last_live_bounds = Some(cur_bb);
                    self.render_canvas(Some(dirty));
                    return;
                }

                // Coalesce sub-pixel mouse jitter (great for 1000Hz gaming mice).
                if let Some(last) = points.last() {
                    let dx = x - last.x;
                    let dy = y - last.y;
                    if dx * dx + dy * dy < 2.25 {
                        return;
                    }
                }
                let p = StrokePoint::new(x, y, self.last_pen_pressure);
                let prev = points.last().copied().unwrap_or(p);
                points.push(p);
                let cur_bb = if *is_highlighter {
                    BoundingBox::from_points(points, width * 1.9 + 14.0)
                } else {
                    BoundingBox::from_rect(prev.x, prev.y, p.x, p.y, width * 2.2 + 16.0)
                };
                let dirty = if *is_highlighter {
                    match self.last_live_bounds {
                        Some(prev_b) => prev_b.union(&cur_bb),
                        None => cur_bb,
                    }
                } else {
                    cur_bb
                };
                self.last_live_bounds = Some(BoundingBox::from_points(points, width * 2.2 + 16.0));
                self.render_canvas(Some(dirty));
            }
            DragState::Shape { start, cur } => {
                let next = constrain_shape_end(self.state.active_shape, *start, (x, y), shift);
                *cur = next;
                let cur_bb = shape_exact_bounds(
                    self.state.active_shape,
                    *start,
                    next,
                    self.state.effective_width(),
                );
                let dirty = match self.last_live_bounds {
                    Some(prev) => prev.union(&cur_bb),
                    None => cur_bb,
                };
                self.last_live_bounds = Some(cur_bb);
                self.render_canvas(Some(dirty));
            }
            DragState::Eraser => {
                let rad = self.state.effective_width() * 0.5;
                if let Some(bb) = self.state.erase_at(x, y, rad) {
                    self.renderer.invalidate_static();
                    self.render_canvas(Some(bb));
                }
            }
            DragState::Snip { start, cur } => {
                if start.is_some() {
                    *cur = (x, y);
                    self.render_snip_frame();
                }
            }
        }
    }

    pub fn on_canvas_mouse_up(&mut self, x: f32, y: f32, shift: bool) {
        let prev_drag = std::mem::replace(&mut self.drag, DragState::None);
        let prev_live_bb = self.last_live_bounds.take();
        if !matches!(prev_drag, DragState::None) {
            self.canvas.release_mouse();
        }
        match prev_drag {
            DragState::None => {}
            DragState::Freehand {
                mut points,
                is_highlighter,
                is_fading,
            } => {
                if shift && !is_fading && !points.is_empty() {
                    let s = points[0];
                    let snapped = constrain_freehand_line((s.x, s.y), (x, y));
                    points.truncate(1);
                    points.push(StrokePoint::new(snapped.0, snapped.1, 1.0));
                } else {
                    points.push(StrokePoint::new(x, y, self.last_pen_pressure));
                }
                let width = self.state.effective_width();
                if is_fading {
                    let fs = FadingStroke::new(
                        points,
                        self.state.color,
                        width,
                        Instant::now(),
                        self.config.fading_duration_secs,
                    );
                    self.state.fading_strokes.push(fs);
                    self.ensure_anim_timer();
                    self.render_canvas(None);
                } else {
                    let item =
                        DrawableItem::new_freehand(points, self.state.color, width, is_highlighter);
                    let dirty = match prev_live_bb {
                        Some(p) => p.union(&item.bounds()),
                        None => item.bounds(),
                    };
                    self.state.push_item(item);
                    self.renderer.invalidate_static();
                    self.render_canvas(Some(dirty));
                    self.render_toolbar();
                }
            }
            DragState::Shape { start, .. } => {
                let end = constrain_shape_end(self.state.active_shape, start, (x, y), shift);
                let dx = end.0 - start.0;
                let dy = end.1 - start.1;
                if dx * dx + dy * dy >= 4.0 {
                    let item = DrawableItem::new_shape_styled(
                        self.state.active_shape,
                        start,
                        end,
                        self.state.color,
                        self.state.effective_width(),
                        self.state.shape_style.filled,
                        self.state.shape_style.dashed,
                        self.config.shape_rounded_rect,
                    );
                    let dirty = match prev_live_bb {
                        Some(p) => p.union(&item.bounds()),
                        None => item.bounds(),
                    };
                    self.state.push_item(item);
                    self.renderer.invalidate_static();
                    self.render_canvas(Some(dirty));
                    self.render_toolbar();
                } else {
                    self.render_canvas(prev_live_bb);
                }
            }
            DragState::Eraser => {
                self.state.end_erase_gesture();
                self.render_toolbar();
            }
            DragState::Snip { start, cur } => {
                if let Some(s) = start {
                    let dx = (cur.0 - s.0).abs();
                    let dy = (cur.1 - s.1).abs();
                    if dx < 6.0 && dy < 6.0 {
                        self.confirm_snip_fullscreen();
                    } else {
                        self.finish_snip_rect(
                            s.0.round() as i32,
                            s.1.round() as i32,
                            cur.0.round() as i32,
                            cur.1.round() as i32,
                        );
                    }
                }
            }
        }
        self.last_pen_pressure = 1.0;
    }

    pub fn on_canvas_right_click(&mut self) {
        if self.snip_active() {
            self.cancel_snip();
            return;
        }
        if !matches!(self.drag, DragState::None) {
            self.drag = DragState::None;
            let bb = self.last_live_bounds.take();
            self.canvas.release_mouse();
            self.render_canvas(bb);
            return;
        }
        self.select_tool(Tool::Cursor);
    }

    pub fn on_canvas_wheel(&mut self, steps: f32, screen_x: i32, screen_y: i32) {
        if self.snip_active() || self.state.tool.is_click_through() {
            return;
        }
        self.state.adjust_brush_width_by_wheel(steps);
        let lx = (screen_x - self.vscreen.x) as f32;
        let ly = (screen_y - self.vscreen.y) as f32;
        self.brush_ring = Some(BrushRing {
            x: lx,
            y: ly,
            diameter: self.state.effective_width(),
            color: self.state.color,
            expires_at: Instant::now() + Duration::from_millis(750),
        });
        self.ensure_anim_timer();
        self.render_canvas(None);
    }

    pub fn commit_inline_text(&mut self, edit_hwnd: HWND) {
        if let Some((x, y, text, font_size, mw, mh)) = self.canvas.take_inline_edit_result(edit_hwnd)
        {
            let item = DrawableItem::new_text(x, y, text, self.state.color, font_size, mw, mh);
            let bb = item.bounds();
            self.state.push_item(item);
            self.renderer.invalidate_static();
            self.render_canvas(Some(bb));
            self.render_toolbar();
        }
    }

    pub fn cancel_inline_text(&mut self) {
        self.canvas.destroy_inline_edit();
    }

    pub fn on_animation_tick(&mut self) {
        let now = Instant::now();
        let mut changed = !self.state.fading_strokes.is_empty();
        let still_fading = self.state.prune_fading_strokes(now);

        if let Some(r) = &self.brush_ring {
            if now >= r.expires_at {
                self.brush_ring = None;
                changed = true;
            }
        }
        if let Some(t) = &self.toast {
            if now >= t.expires_at {
                self.toast = None;
                changed = true;
            }
        }
        if self.timer.running && now.duration_since(self.timer.last_tick) >= Duration::from_secs(1) {
            self.timer.last_tick = now;
            if self.timer.remaining_secs > 0 {
                self.timer.remaining_secs -= 1;
                changed = true;
                if self.timer.remaining_secs == 0 {
                    self.timer.running = false;
                    let msg = self.strings().toast_timer_up;
                    self.toast = Some(CanvasToast {
                        text: msg.to_string(),
                        expires_at: now + Duration::from_millis(3500),
                    });
                }
            }
        }

        if changed {
            self.render_canvas(None);
        }
        if !still_fading
            && self.brush_ring.is_none()
            && self.toast.is_none()
            && !self.timer.running
        {
            self.canvas.set_anim_timer(false);
        }
    }

    pub fn on_toolbar_mouse_move(&mut self, x: f32, y: f32) {
        let strings = self.strings();
        let theme = self.config.resolved_theme();
        if self.toolbar.update_drag(self.vscreen, &self.state, strings, &theme) {
            return;
        }
        let hit = self.toolbar.hit_test(x, y);
        if hit != self.toolbar.hover_slot {
            self.toolbar.hover_slot = hit;
            self.render_toolbar();
            if let Some(slot) = hit {
                let (label, hk) = ToolbarWindow::slot_tooltip(
                    slot,
                    self.config.compact_mode,
                    strings,
                    &self.config.hotkeys,
                );
                self.toolbar.show_tooltip(
                    slot,
                    label,
                    hk,
                    self.config.orientation,
                    &theme,
                    self.vscreen,
                );
            } else {
                self.toolbar.hide_tooltip();
            }
        }
    }

    pub fn on_toolbar_mouse_leave(&mut self) {
        if self.toolbar.hover_slot.is_some() {
            self.toolbar.hover_slot = None;
            self.toolbar.hide_tooltip();
            self.render_toolbar();
        }
    }

    pub fn on_toolbar_mouse_down(&mut self, x: f32, y: f32) {
        self.toolbar.hide_tooltip();
        let Some(slot) = self.toolbar.hit_test(x, y) else {
            self.toolbar.begin_drag();
            return;
        };
        match slot {
            ToolbarSlot::DragGrip => self.toolbar.begin_drag(),
            ToolbarSlot::Cursor => {
                self.toolbar.close_popout();
                self.select_tool(Tool::Cursor);
            }
            ToolbarSlot::Pen => {
                self.toolbar.close_popout();
                self.select_tool(Tool::Pen);
            }
            ToolbarSlot::Highlighter => {
                self.toolbar.close_popout();
                self.select_tool(Tool::Highlighter);
            }
            ToolbarSlot::Eraser => {
                self.toolbar.close_popout();
                self.select_tool(Tool::Eraser);
            }
            ToolbarSlot::Shape => {
                if self.state.tool.is_shape() {
                    self.state.active_shape = self.state.active_shape.next();
                }
                self.select_tool(Tool::Shape(self.state.active_shape));
            }
            ToolbarSlot::Text => {
                self.toolbar.close_popout();
                self.select_tool(Tool::Text);
            }
            ToolbarSlot::Laser => {
                self.toolbar.close_popout();
                self.select_tool(Tool::FadingInk);
            }
            ToolbarSlot::ColorDot => {
                let strings = self.strings();
                let theme = self.config.resolved_theme();
                self.toolbar
                    .toggle_popout(&self.state, strings, &theme, self.vscreen);
                self.render_toolbar();
            }
            ToolbarSlot::Board => self.action_cycle_board(),
            ToolbarSlot::Spotlight => self.action_toggle_spotlight(),
            ToolbarSlot::Undo => self.action_undo(),
            ToolbarSlot::Redo => self.action_redo(),
            ToolbarSlot::HideInk => self.action_toggle_hide_ink(),
            ToolbarSlot::Clear => self.action_clear(),
            ToolbarSlot::Screenshot => self.action_start_snip(),
            ToolbarSlot::FlipOrient => {
                self.config.orientation = match self.config.orientation {
                    ToolbarOrientation::Vertical => ToolbarOrientation::Horizontal,
                    ToolbarOrientation::Horizontal => ToolbarOrientation::Vertical,
                };
                self.toolbar.close_popout();
                self.render_toolbar();
                let _ = self.config.save();
            }
            ToolbarSlot::Collapse => {
                self.config.compact_mode = !self.config.compact_mode;
                self.toolbar.close_popout();
                self.render_toolbar();
                let _ = self.config.save();
            }
            ToolbarSlot::Settings => {
                self.toolbar.close_popout();
                self.open_settings();
            }
        }
    }

    pub fn on_toolbar_right_click(&mut self, x: f32, y: f32) {
        match self.toolbar.hit_test(x, y) {
            Some(ToolbarSlot::Shape) => {
                let strings = self.strings();
                let theme = self.config.resolved_theme();
                self.toolbar
                    .toggle_popout(&self.state, strings, &theme, self.vscreen);
                self.render_toolbar();
            }
            Some(ToolbarSlot::Spotlight) => {
                self.toggle_spotlight_style();
            }
            _ => self.on_tray_right_click(),
        }
    }

    pub fn on_toolbar_mouse_up(&mut self) {
        if self.toolbar.end_drag() {
            self.config.toolbar_x = self.toolbar.pos_x;
            self.config.toolbar_y = self.toolbar.pos_y;
            let _ = self.config.save();
        }
    }

    pub fn on_popout_mouse_move(&mut self, x: f32, y: f32) {
        let hit = self.toolbar.hit_test_popout(x, y);
        if hit != self.toolbar.hover_popout {
            self.toolbar.hover_popout = hit;
            let strings = self.strings();
            let theme = self.config.resolved_theme();
            self.toolbar
                .render_popout(&self.state, strings, &theme, self.vscreen);
        }
    }

    pub fn on_popout_mouse_leave(&mut self) {
        if self.toolbar.hover_popout.is_some() {
            self.toolbar.hover_popout = None;
            let strings = self.strings();
            let theme = self.config.resolved_theme();
            self.toolbar
                .render_popout(&self.state, strings, &theme, self.vscreen);
        }
    }

    pub fn on_popout_click(&mut self, x: f32, y: f32) {
        let Some(item) = self.toolbar.hit_test_popout(x, y) else {
            return;
        };
        match item {
            PopoutItem::Color(idx) => {
                self.state.set_color_index(idx);
                if self.state.tool.is_click_through() {
                    self.select_tool(Tool::Pen);
                }
            }
            PopoutItem::Width(idx) => {
                if let Some(&w) = PRESET_WIDTHS.get(idx) {
                    self.state.set_brush_width(w);
                }
            }
            PopoutItem::Shape(kind) => {
                self.state.active_shape = kind;
                self.select_tool(Tool::Shape(kind));
            }
            PopoutItem::StepStamp => {
                self.select_tool(Tool::StepStamp);
            }
            PopoutItem::ToggleFill => {
                self.state.shape_style.filled = !self.state.shape_style.filled;
            }
            PopoutItem::ToggleDash => {
                self.state.shape_style.dashed = !self.state.shape_style.dashed;
            }
            PopoutItem::ResetStep => {
                self.state.reset_step_counter();
                let msg = self.strings().toast_step_reset;
                self.show_toast(msg);
            }
        }
        let strings = self.strings();
        let theme = self.config.resolved_theme();
        self.toolbar
            .render_popout(&self.state, strings, &theme, self.vscreen);
        self.render_toolbar();
    }

    pub fn on_tray_left_click(&mut self) {
        if self.state.ghost_mode {
            self.state.ghost_mode = false;
        }
        self.toolbar.set_visible(true);
        self.render_toolbar();
    }

    pub fn on_tray_right_click(&mut self) {
        let cmd = self.tray.show_context_menu(
            self.config.language,
            self.state.ghost_mode,
            self.state.ink_hidden,
        );
        match cmd {
            MENU_TOGGLE_TOOLBAR => self.action_toggle_ghost_mode(),
            MENU_CURSOR_MODE => self.handle_hotkey(HotkeyAction::Cursor),
            MENU_TOGGLE_INK => self.action_toggle_hide_ink(),
            MENU_CLEAR => self.action_clear(),
            MENU_PAGE_NEXT => self.action_switch_page_delta(1),
            MENU_TIMER_TOGGLE => self.action_toggle_timer(),
            MENU_TIMER_RESET => self.action_reset_timer(),
            MENU_SETTINGS => self.open_settings(),
            MENU_LANG_VI => self.set_language(Language::Vi),
            MENU_LANG_EN => self.set_language(Language::En),
            MENU_OPEN_SHOTS => self.open_screenshots_folder(),
            MENU_EXIT => unsafe { PostQuitMessage(0) },
            _ => {}
        }
    }

    fn open_screenshots_folder(&self) {
        let _ = std::fs::create_dir_all(&self.config.screenshot_dir);
        unsafe {
            ShellExecuteW(
                ptr::null_mut(),
                wide_null("open").as_ptr(),
                wide_null(&self.config.screenshot_dir).as_ptr(),
                ptr::null(),
                ptr::null(),
                1,
            );
        }
    }

    fn set_language(&mut self, lang: Language) {
        self.config.language = lang;
        self.tray.update_language(lang);
        self.render_toolbar();
        if let Some(ref mut dlg) = self.settings {
            dlg.render(&self.config, &self.hotkeys.conflicts);
        }
        let _ = self.config.save();
    }

    pub fn open_settings(&mut self) {
        if let Some(s) = &self.settings {
            s.focus();
            return;
        }
        if let Ok(win) = SettingsWindow::open(&self.config, &self.hotkeys.conflicts, self.dpi_scale)
        {
            self.settings = Some(win);
        }
    }

    pub fn close_settings(&mut self) {
        self.settings = None;
    }

    fn apply_settings_action(&mut self, action: SettingsAction) {
        match action {
            SettingsAction::None => {}
            SettingsAction::Close => self.settings = None,
            SettingsAction::ConfigChanged => {
                self.tray.update_language(self.config.language);
                self.spotlight.update_style(
                    self.config.spotlight_radius,
                    self.config.magnifier_zoom,
                    self.config.spotlight_color,
                    self.config.spotlight_style,
                    self.dpi_scale,
                );
                if !self.timer.running && !self.timer.visible {
                    self.timer.remaining_secs = self.config.countdown_minutes.saturating_mul(60);
                }
                let _ = self.config.save();
                self.renderer.invalidate_static();
                self.render_canvas(None);
                self.render_toolbar();
            }
            SettingsAction::HotkeysChanged => {
                self.hotkeys.register_all(self.msg_hwnd, &self.config.hotkeys);
                let _ = self.config.save();
                if let Some(ref mut dlg) = self.settings {
                    dlg.render(&self.config, &self.hotkeys.conflicts);
                }
            }
            SettingsAction::StartupToggled(enabled) => {
                if shortcuts::set_windows_startup(enabled).is_err() {
                    self.config.launch_at_startup = !enabled;
                    if let Some(ref mut dlg) = self.settings {
                        dlg.render(&self.config, &self.hotkeys.conflicts);
                    }
                }
                let _ = self.config.save();
            }
            SettingsAction::CreateShortcuts => {
                let msg = if shortcuts::create_desktop_and_start_menu_shortcuts().is_ok() {
                    self.strings().toast_shortcuts_ok
                } else {
                    self.strings().toast_shortcuts_err
                };
                self.show_toast(msg);
            }
            SettingsAction::OpenShotsFolder => self.open_screenshots_folder(),
        }
    }

    pub fn on_settings_mouse_move(&mut self, x: f32, y: f32) {
        let action = if let Some(ref mut dlg) = self.settings {
            dlg.on_mouse_move(x, y, &mut self.config, &self.hotkeys.conflicts)
        } else {
            SettingsAction::None
        };
        self.apply_settings_action(action);
    }

    pub fn on_settings_mouse_leave(&mut self) {
        if let Some(ref mut dlg) = self.settings {
            dlg.on_mouse_leave(&self.config, &self.hotkeys.conflicts);
        }
    }

    pub fn on_settings_mouse_down(&mut self, x: f32, y: f32) {
        let action = if let Some(ref mut dlg) = self.settings {
            dlg.on_mouse_down(x, y, &mut self.config, &self.hotkeys.conflicts)
        } else {
            SettingsAction::None
        };
        self.apply_settings_action(action);
    }

    pub fn on_settings_mouse_up(&mut self) {
        if let Some(ref mut dlg) = self.settings {
            dlg.on_mouse_up();
        }
    }

    pub fn on_settings_key(&mut self, vk: u32) -> bool {
        let (handled, action) = if let Some(ref mut dlg) = self.settings {
            dlg.on_key(vk, &mut self.config, &self.hotkeys.conflicts)
        } else {
            (false, SettingsAction::None)
        };
        self.apply_settings_action(action);
        handled
    }
}
