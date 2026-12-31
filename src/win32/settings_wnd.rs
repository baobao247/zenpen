use crate::config::{
    AppConfig, FadeStyle, HotkeyAction, HotkeySpec, Language, LaserStyle, SpotlightStyle, Strings,
    ThemePalette, ThemePreset, ToolbarOrientation, ACCENT_PRESETS, MOD_ALT_FLAG, MOD_CTRL_FLAG,
    MOD_SHIFT_FLAG,
};
use crate::renderer::canvas::render_rounded_rect;
use crate::renderer::icons::{draw_icon, IconKind};
use crate::renderer::text::{draw_text_onto_pixmap, draw_text_onto_pixmap_styled, measure_text, measure_text_styled};
use crate::state::SPOTLIGHT_PRESETS;
use crate::win32::{app, register_window_class, wide_null, LayeredSurface};
use std::ptr;
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Stroke, Transform};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
    VK_CONTROL, VK_ESCAPE, VK_MENU, VK_SHIFT,
};
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, GetSystemMetrics,
    SetForegroundWindow, SetWindowPos, ShowWindow, HWND_TOPMOST, SM_CXSCREEN, SM_CYSCREEN,
    SWP_NOACTIVATE, SWP_NOSIZE, SW_SHOW, WM_CLOSE, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_SYSKEYDOWN, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP,
};

const SETTINGS_CLASS: &str = "ZenPen_SettingsStudio_V2";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    Appearance,
    Tools,
    Hotkeys,
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SliderKind {
    ToolbarOpacity,
    SpotlightRadius,
    FadingDuration,
    LaserWidth,
    AutoFadeHold,
    AutoFadeDuration,
    HighlighterOpacity,
    CountdownMinutes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CtrlId {
    DragTitle,
    Close,
    Tab(SettingsTab),
    Theme(ThemePreset),
    AccentAuto,
    Accent(usize),
    Slider(SliderKind),
    Scale(usize), // 0=0.9, 1=1.0, 2=1.15
    Orient(ToolbarOrientation),
    Lang(Language),
    SpotStyle(SpotlightStyle),
    SpotColor(usize),
    LaserStyle(LaserStyle),
    ToggleRounded,
    ToggleAutoFadeMode,
    FadeStyle(FadeStyle),
    ToggleNaturalPen,
    ToggleTextBoldPill,
    Hotkey(HotkeyAction),
    ResetHotkeys,
    ToggleAutoCopy,
    ToggleSavePng,
    ToggleShotIncludeInk,
    ShotDelay(u32),
    ToggleStartup,
    CreateShortcuts,
    BrowseShotsFolder,
    OpenShotsFolder,
    ResetAllDefaults,
}

#[derive(Debug, Clone, Copy)]
struct HitRect {
    id: CtrlId,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

#[derive(Debug, Clone)]
pub enum SettingsAction {
    None,
    Close,
    ConfigChanged,
    HotkeysChanged,
    StartupToggled(bool),
    CreateShortcuts,
    BrowseShotsFolder,
    OpenShotsFolder,
    ResetAllDefaults,
}

fn c_rgb(rgb: [u8; 3], a: u8) -> Color {
    Color::from_rgba8(rgb[0], rgb[1], rgb[2], a)
}

fn c_rgba(rgba: [u8; 4]) -> Color {
    Color::from_rgba8(rgba[0], rgba[1], rgba[2], rgba[3])
}

fn rgba_arr(rgb: [u8; 3], a: u8) -> [u8; 4] {
    [rgb[0], rgb[1], rgb[2], a]
}

unsafe extern "system" fn settings_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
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
            app::with_app(|a| a.on_settings_mouse_move(x, y));
            return 0;
        }
        WM_MOUSELEAVE => {
            app::with_app(|a| a.on_settings_mouse_leave());
            return 0;
        }
        WM_LBUTTONDOWN => {
            let x = (lparam & 0xFFFF) as i16 as f32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as f32;
            app::with_app(|a| a.on_settings_mouse_down(x, y));
            return 0;
        }
        WM_LBUTTONUP => {
            app::with_app(|a| a.on_settings_mouse_up());
            return 0;
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let vk = wparam as u32;
            let mut handled = false;
            app::with_app(|a| {
                handled = a.on_settings_key(vk);
            });
            if handled {
                return 0;
            }
        }
        WM_CLOSE => {
            app::with_app(|a| a.close_settings());
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

pub struct SettingsWindow {
    pub hwnd: HWND,
    surface: LayeredSurface,
    width: i32,
    height: i32,
    pos_x: i32,
    pos_y: i32,
    dpi_scale: f32,
    tab: SettingsTab,
    hits: Vec<HitRect>,
    hover: Option<CtrlId>,
    capturing_action: Option<HotkeyAction>,
    active_slider: Option<(SliderKind, f32, f32)>,
    dragging_win: bool,
    drag_anchor: (i32, i32),
    win_anchor: (i32, i32),
}

impl SettingsWindow {
    pub fn open(
        cfg: &AppConfig,
        conflicts: &[HotkeyAction],
        dpi_scale: f32,
    ) -> Result<Self, &'static str> {
        register_window_class(SETTINGS_CLASS, Some(settings_proc))
            .map_err(|_| "register settings class failed")?;
        let s = dpi_scale.max(1.0);
        let width = (720.0 * s).round() as i32;
        let height = (626.0 * s).round() as i32;
        let (sx, sy) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
        let pos_x = ((sx - width) / 2).max(0);
        let pos_y = ((sy - height) / 2).max(0);

        let hinst = unsafe { GetModuleHandleW(ptr::null()) };
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                wide_null(SETTINGS_CLASS).as_ptr(),
                wide_null(Strings::for_lang(cfg.language).settings_title).as_ptr(),
                WS_POPUP,
                pos_x,
                pos_y,
                width,
                height,
                ptr::null_mut(),
                ptr::null_mut(),
                hinst,
                ptr::null(),
            )
        };
        if hwnd.is_null() {
            return Err("CreateWindowExW settings failed");
        }
        let surface = LayeredSurface::new(width, height)?;
        let mut this = Self {
            hwnd,
            surface,
            width,
            height,
            pos_x,
            pos_y,
            dpi_scale: s,
            tab: SettingsTab::Appearance,
            hits: Vec::new(),
            hover: None,
            capturing_action: None,
            active_slider: None,
            dragging_win: false,
            drag_anchor: (0, 0),
            win_anchor: (pos_x, pos_y),
        };
        this.render(cfg, conflicts);
        unsafe {
            ShowWindow(hwnd, SW_SHOW);
            SetForegroundWindow(hwnd);
        }
        Ok(this)
    }

    pub fn focus(&self) {
        unsafe {
            SetForegroundWindow(self.hwnd);
        }
    }

    fn hit_test(&self, x: f32, y: f32) -> Option<HitRect> {
        // Reverse order so interactive controls inside titlebar take priority over DragTitle.
        self.hits
            .iter()
            .rev()
            .find(|h| x >= h.x && x <= h.x + h.w && y >= h.y && y <= h.y + h.h)
            .copied()
    }

    pub fn on_mouse_move(&mut self, x: f32, y: f32, cfg: &mut AppConfig, conflicts: &[HotkeyAction]) -> SettingsAction {
        if self.dragging_win {
            let mut pt = POINT { x: 0, y: 0 };
            unsafe { GetCursorPos(&mut pt) };
            self.pos_x = self.win_anchor.0 + (pt.x - self.drag_anchor.0);
            self.pos_y = self.win_anchor.1 + (pt.y - self.drag_anchor.1);
            unsafe {
                SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    self.pos_x,
                    self.pos_y,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
            return SettingsAction::None;
        }
        if let Some((kind, sx, sw)) = self.active_slider {
            let t = ((x - sx) / sw).clamp(0.0, 1.0);
            Self::apply_slider(kind, t, cfg);
            self.render(cfg, conflicts);
            return SettingsAction::ConfigChanged;
        }
        let next_hover = self.hit_test(x, y).map(|h| h.id);
        let filtered = if matches!(next_hover, Some(CtrlId::DragTitle)) {
            None
        } else {
            next_hover
        };
        if filtered != self.hover {
            self.hover = filtered;
            self.render(cfg, conflicts);
        }
        SettingsAction::None
    }

    pub fn on_mouse_leave(&mut self, cfg: &AppConfig, conflicts: &[HotkeyAction]) {
        if self.hover.is_some() && self.active_slider.is_none() {
            self.hover = None;
            self.render(cfg, conflicts);
        }
    }

    pub fn on_mouse_up(&mut self) {
        if self.dragging_win || self.active_slider.is_some() {
            self.dragging_win = false;
            self.active_slider = None;
            unsafe { ReleaseCapture() };
        }
    }

    pub fn on_mouse_down(&mut self, x: f32, y: f32, cfg: &mut AppConfig, conflicts: &[HotkeyAction]) -> SettingsAction {
        let Some(hit) = self.hit_test(x, y) else {
            return SettingsAction::None;
        };
        match hit.id {
            CtrlId::DragTitle => {
                let mut pt = POINT { x: 0, y: 0 };
                unsafe { GetCursorPos(&mut pt) };
                self.dragging_win = true;
                self.drag_anchor = (pt.x, pt.y);
                self.win_anchor = (self.pos_x, self.pos_y);
                unsafe { SetCapture(self.hwnd) };
                SettingsAction::None
            }
            CtrlId::Close => SettingsAction::Close,
            CtrlId::Tab(tab) => {
                self.tab = tab;
                self.capturing_action = None;
                self.render(cfg, conflicts);
                SettingsAction::None
            }
            CtrlId::Theme(preset) => {
                cfg.theme = preset;
                cfg.custom_accent = None;
                self.render(cfg, conflicts);
                SettingsAction::ConfigChanged
            }
            CtrlId::AccentAuto => {
                cfg.custom_accent = None;
                self.render(cfg, conflicts);
                SettingsAction::ConfigChanged
            }
            CtrlId::Accent(i) => {
                if let Some(&rgb) = ACCENT_PRESETS.get(i) {
                    cfg.custom_accent = Some(rgb);
                    self.render(cfg, conflicts);
                    return SettingsAction::ConfigChanged;
                }
                SettingsAction::None
            }
            CtrlId::Slider(kind) => {
                let t = ((x - hit.x) / hit.w).clamp(0.0, 1.0);
                self.active_slider = Some((kind, hit.x, hit.w));
                unsafe { SetCapture(self.hwnd) };
                Self::apply_slider(kind, t, cfg);
                self.render(cfg, conflicts);
                SettingsAction::ConfigChanged
            }
            CtrlId::Scale(i) => {
                cfg.toolbar_scale = match i {
                    0 => 0.90,
                    2 => 1.15,
                    _ => 1.0,
                };
                self.render(cfg, conflicts);
                SettingsAction::ConfigChanged
            }
            CtrlId::Orient(o) => {
                cfg.orientation = o;
                self.render(cfg, conflicts);
                SettingsAction::ConfigChanged
            }
            CtrlId::Lang(l) => {
                cfg.language = l;
                self.render(cfg, conflicts);
                SettingsAction::ConfigChanged
            }
            CtrlId::SpotStyle(st) => {
                cfg.spotlight_style = st;
                self.render(cfg, conflicts);
                SettingsAction::ConfigChanged
            }
            CtrlId::LaserStyle(ls) => {
                cfg.laser_style = ls;
                self.render(cfg, conflicts);
                SettingsAction::ConfigChanged
            }
            CtrlId::SpotColor(i) => {
                if let Some(&c) = SPOTLIGHT_PRESETS.get(i) {
                    cfg.spotlight_color = c;
                    self.render(cfg, conflicts);
                    return SettingsAction::ConfigChanged;
                }
                SettingsAction::None
            }
            CtrlId::ToggleRounded => {
                cfg.shape_rounded_rect = !cfg.shape_rounded_rect;
                self.render(cfg, conflicts);
                SettingsAction::ConfigChanged
            }
            CtrlId::ToggleAutoFadeMode => {
                cfg.auto_fade_mode = !cfg.auto_fade_mode;
                self.render(cfg, conflicts);
                SettingsAction::ConfigChanged
            }
            CtrlId::FadeStyle(fs) => {
                cfg.fade_style = fs;
                self.render(cfg, conflicts);
                SettingsAction::ConfigChanged
            }
            CtrlId::ToggleNaturalPen => {
                cfg.natural_pen_physics = !cfg.natural_pen_physics;
                self.render(cfg, conflicts);
                SettingsAction::ConfigChanged
            }
            CtrlId::ToggleTextBoldPill => {
                let next = !(cfg.text_bold_default && cfg.text_pill_default);
                cfg.text_bold_default = next;
                cfg.text_pill_default = next;
                self.render(cfg, conflicts);
                SettingsAction::ConfigChanged
            }
            CtrlId::Hotkey(action) => {
                self.capturing_action = Some(action);
                self.render(cfg, conflicts);
                SettingsAction::None
            }
            CtrlId::ResetHotkeys => {
                cfg.hotkeys = crate::config::HotkeyMap::default();
                self.capturing_action = None;
                self.render(cfg, conflicts);
                SettingsAction::HotkeysChanged
            }
            CtrlId::ToggleAutoCopy => {
                cfg.auto_copy_clipboard = !cfg.auto_copy_clipboard;
                self.render(cfg, conflicts);
                SettingsAction::ConfigChanged
            }
            CtrlId::ToggleSavePng => {
                cfg.screenshot_save_file = !cfg.screenshot_save_file;
                self.render(cfg, conflicts);
                SettingsAction::ConfigChanged
            }
            CtrlId::ToggleShotIncludeInk => {
                cfg.screenshot_include_ink = !cfg.screenshot_include_ink;
                self.render(cfg, conflicts);
                SettingsAction::ConfigChanged
            }
            CtrlId::ShotDelay(secs) => {
                cfg.screenshot_delay_secs = secs;
                self.render(cfg, conflicts);
                SettingsAction::ConfigChanged
            }
            CtrlId::ToggleStartup => {
                let next = !cfg.launch_at_startup;
                cfg.launch_at_startup = next;
                self.render(cfg, conflicts);
                SettingsAction::StartupToggled(next)
            }
            CtrlId::CreateShortcuts => SettingsAction::CreateShortcuts,
            CtrlId::BrowseShotsFolder => SettingsAction::BrowseShotsFolder,
            CtrlId::OpenShotsFolder => SettingsAction::OpenShotsFolder,
            CtrlId::ResetAllDefaults => SettingsAction::ResetAllDefaults,
        }
    }

    pub fn on_key(&mut self, vk: u32, cfg: &mut AppConfig, conflicts: &[HotkeyAction]) -> (bool, SettingsAction) {
        if let Some(action) = self.capturing_action {
            if vk == VK_ESCAPE as u32 {
                self.capturing_action = None;
                self.render(cfg, conflicts);
                return (true, SettingsAction::None);
            }
            if vk == VK_CONTROL as u32 || vk == VK_SHIFT as u32 || vk == VK_MENU as u32 {
                return (true, SettingsAction::None);
            }
            let mut mods = 0u32;
            unsafe {
                if (GetKeyState(VK_CONTROL as i32) as u16) & 0x8000 != 0 {
                    mods |= MOD_CTRL_FLAG;
                }
                if (GetKeyState(VK_MENU as i32) as u16) & 0x8000 != 0 {
                    mods |= MOD_ALT_FLAG;
                }
                if (GetKeyState(VK_SHIFT as i32) as u16) & 0x8000 != 0 {
                    mods |= MOD_SHIFT_FLAG;
                }
            }
            if mods == 0 {
                return (true, SettingsAction::None);
            }
            action.set(&mut cfg.hotkeys, HotkeySpec::new(mods, vk));
            self.capturing_action = None;
            self.render(cfg, conflicts);
            return (true, SettingsAction::HotkeysChanged);
        }
        if vk == VK_ESCAPE as u32 {
            return (true, SettingsAction::Close);
        }
        (false, SettingsAction::None)
    }

    fn apply_slider(kind: SliderKind, t: f32, cfg: &mut AppConfig) {
        match kind {
            SliderKind::ToolbarOpacity => cfg.toolbar_opacity = 0.68 + t * 0.32,
            SliderKind::SpotlightRadius => cfg.spotlight_radius = 16.0 + t * 48.0,
            SliderKind::FadingDuration => cfg.fading_duration_secs = 0.8 + t * 7.2,
            SliderKind::LaserWidth => cfg.laser_width_scale = 0.6 + t * 1.6,
            SliderKind::AutoFadeHold => cfg.auto_fade_hold_secs = 0.4 + t * 5.6,
            SliderKind::AutoFadeDuration => cfg.auto_fade_duration_secs = 0.6 + t * 3.4,
            SliderKind::HighlighterOpacity => cfg.highlighter_opacity = 0.15 + t * 0.55,
            SliderKind::CountdownMinutes => {
                cfg.countdown_minutes = (1.0 + t * 59.0).round() as u32;
            }
        }
        cfg.sanitize();
    }

    pub fn render(&mut self, cfg: &AppConfig, conflicts: &[HotkeyAction]) {
        self.hits.clear();
        let s = self.dpi_scale;
        let w = self.width as f32;
        let h = self.height as f32;
        let theme = cfg.resolved_theme();
        let st = Strings::for_lang(cfg.language);
        let mut pm = Pixmap::new(self.width as u32, self.height as u32).unwrap();

        // Main rounded window backdrop.
        render_rounded_rect(
            &mut pm,
            0.5,
            0.5,
            w - 1.0,
            h - 1.0,
            16.0 * s,
            c_rgb(theme.bg, 252),
            Some((c_rgba(theme.border), 1.2 * s)),
        );

        let rail_w = 166.0 * s;
        // Left navigation rail surface.
        render_rounded_rect(
            &mut pm,
            1.5,
            1.5,
            rail_w - 1.0,
            h - 3.0,
            15.0 * s,
            c_rgb(theme.panel, 255),
            None,
        );
        // Clean right edge covering rounded right corners of rail.
        render_rounded_rect(
            &mut pm,
            rail_w - 16.0 * s,
            1.5,
            16.0 * s,
            h - 3.0,
            0.0,
            c_rgb(theme.panel, 255),
            None,
        );
        // Vertical hairline divider.
        render_rounded_rect(
            &mut pm,
            rail_w,
            1.0,
            1.0,
            h - 2.0,
            0.0,
            c_rgba(theme.border),
            None,
        );

        // Brand title inside left rail.
        let mut logo_pb = PathBuilder::new();
        logo_pb.push_circle(26.0 * s, 29.0 * s, 9.0 * s);
        if let Some(p) = logo_pb.finish() {
            let mut fill = Paint::default();
            fill.set_color(c_rgb(theme.accent, 42));
            fill.anti_alias = true;
            pm.fill_path(&p, &fill, FillRule::Winding, Transform::identity(), None);
        }
        draw_icon(&mut pm, IconKind::Pen, 26.0 * s, 29.0 * s, 11.5 * s, c_rgb(theme.accent, 255));
        draw_text_onto_pixmap_styled(
            &mut pm,
            "ZenPen",
            42.0 * s,
            18.5 * s,
            15.5 * s,
            rgba_arr(theme.text, 255),
            "Segoe UI",
            true,
        );

        // Navigation items.
        let nav_items = [
            (SettingsTab::Appearance, IconKind::Palette, st.tab_appearance),
            (SettingsTab::Tools, IconKind::Sliders, st.tab_tools),
            (SettingsTab::Hotkeys, IconKind::Keyboard, st.tab_hotkeys),
            (SettingsTab::System, IconKind::Monitor, st.tab_system),
        ];
        for (i, (tab, icon, label)) in nav_items.iter().enumerate() {
            let nx = 10.0 * s;
            let ny = 64.0 * s + i as f32 * 40.0 * s;
            let nw = rail_w - 20.0 * s;
            let nh = 34.0 * s;
            let active = self.tab == *tab;
            let hov = self.hover == Some(CtrlId::Tab(*tab));
            if active {
                render_rounded_rect(
                    &mut pm,
                    nx,
                    ny,
                    nw,
                    nh,
                    9.0 * s,
                    c_rgb(theme.accent, if theme.is_light { 36 } else { 42 }),
                    Some((c_rgb(theme.accent, 110), 1.0)),
                );
            } else if hov {
                render_rounded_rect(&mut pm, nx, ny, nw, nh, 9.0 * s, c_rgb(theme.surface, 220), None);
            }
            let fg = if active { theme.accent } else { theme.text };
            draw_icon(&mut pm, *icon, nx + 18.0 * s, ny + nh * 0.5, 16.0 * s, c_rgb(fg, 255));
            draw_text_onto_pixmap_styled(
                &mut pm,
                label,
                nx + 36.0 * s,
                ny + 8.0 * s,
                13.0 * s,
                rgba_arr(fg, 255),
                "Segoe UI",
                active,
            );
            self.hits.push(HitRect {
                id: CtrlId::Tab(*tab),
                x: nx,
                y: ny,
                w: nw,
                h: nh,
            });
        }

        // Version tag at bottom of rail.
        draw_text_onto_pixmap(
            &mut pm,
            "betatest004 • Rust",
            18.0 * s,
            h - 28.0 * s,
            10.5 * s,
            rgba_arr(theme.muted, 200),
            "Segoe UI",
        );

        // Draggable header bar.
        let content_x = rail_w + 24.0 * s;
        let content_w = w - content_x - 24.0 * s;
        self.hits.push(HitRect {
            id: CtrlId::DragTitle,
            x: 0.0,
            y: 0.0,
            w,
            h: 48.0 * s,
        });

        let tab_title = match self.tab {
            SettingsTab::Appearance => st.tab_appearance,
            SettingsTab::Tools => st.tab_tools,
            SettingsTab::Hotkeys => st.tab_hotkeys,
            SettingsTab::System => st.tab_system,
        };
        draw_text_onto_pixmap_styled(
            &mut pm,
            tab_title,
            content_x,
            18.0 * s,
            18.0 * s,
            rgba_arr(theme.text, 255),
            "Segoe UI",
            true,
        );

        // Close button (top-right).
        let cl_sz = 28.0 * s;
        let cl_x = w - cl_sz - 14.0 * s;
        let cl_y = 14.0 * s;
        let cl_hov = self.hover == Some(CtrlId::Close);
        if cl_hov {
            render_rounded_rect(
                &mut pm,
                cl_x,
                cl_y,
                cl_sz,
                cl_sz,
                8.0 * s,
                Color::from_rgba8(239, 68, 68, 220),
                None,
            );
        }
        draw_icon(
            &mut pm,
            IconKind::Close,
            cl_x + cl_sz * 0.5,
            cl_y + cl_sz * 0.5,
            14.0 * s,
            if cl_hov {
                Color::WHITE
            } else {
                c_rgb(theme.muted, 255)
            },
        );
        self.hits.push(HitRect {
            id: CtrlId::Close,
            x: cl_x,
            y: cl_y,
            w: cl_sz,
            h: cl_sz,
        });

        // Subtle header underline.
        render_rounded_rect(
            &mut pm,
            content_x,
            52.0 * s,
            content_w,
            1.0,
            0.0,
            c_rgba(theme.border),
            None,
        );

        let body_y = 68.0 * s;
        match self.tab {
            SettingsTab::Appearance => {
                self.render_appearance(&mut pm, cfg, &theme, st, content_x, body_y, content_w);
            }
            SettingsTab::Tools => {
                self.render_tools(&mut pm, cfg, &theme, st, content_x, body_y, content_w);
            }
            SettingsTab::Hotkeys => {
                self.render_hotkeys(&mut pm, cfg, conflicts, &theme, st, content_x, body_y, content_w);
            }
            SettingsTab::System => {
                self.render_system(&mut pm, cfg, &theme, st, content_x, body_y, content_w);
            }
        }

        self.surface.upload_rgba_full(pm.data());
        self.surface.present_full(self.hwnd, self.pos_x, self.pos_y);
    }

    #[allow(clippy::too_many_arguments)]
    fn render_appearance(
        &mut self,
        pm: &mut Pixmap,
        cfg: &AppConfig,
        theme: &ThemePalette,
        st: Strings,
        x: f32,
        mut y: f32,
        w: f32,
    ) {
        let s = self.dpi_scale;
        draw_text_onto_pixmap_styled(pm, st.lbl_theme, x, y, 12.5 * s, rgba_arr(theme.muted, 255), "Segoe UI", true);
        y += 22.0 * s;

        // 5 Theme Preview Cards in a single crisp row.
        let gap = 8.0 * s;
        let card_w = (w - gap * 4.0) / 5.0;
        let card_h = 62.0 * s;
        for (i, preset) in ThemePreset::ALL.iter().enumerate() {
            let cx = x + i as f32 * (card_w + gap);
            let bp = preset.base_palette();
            let active = cfg.theme == *preset;
            let hov = self.hover == Some(CtrlId::Theme(*preset));
            let border = if active {
                (c_rgb(theme.accent, 255), 2.0 * s)
            } else if hov {
                (c_rgb(theme.muted, 160), 1.2 * s)
            } else {
                (c_rgba(theme.border), 1.0 * s)
            };
            render_rounded_rect(pm, cx, y, card_w, card_h, 10.0 * s, c_rgb(bp.bg, 255), Some(border));

            // Mini preview dots inside theme card.
            let mut pb = PathBuilder::new();
            pb.push_circle(cx + 18.0 * s, y + 20.0 * s, 6.0 * s);
            if let Some(p) = pb.finish() {
                let mut paint = Paint::default();
                paint.set_color(c_rgb(bp.accent, 255));
                paint.anti_alias = true;
                pm.fill_path(&p, &paint, FillRule::Winding, Transform::identity(), None);
            }
            render_rounded_rect(pm, cx + 30.0 * s, y + 17.0 * s, card_w - 40.0 * s, 6.0 * s, 3.0 * s, c_rgb(bp.surface, 255), None);
            draw_text_onto_pixmap(pm, preset.name(), cx + 10.0 * s, y + 38.0 * s, 10.5 * s, rgba_arr(bp.text, 255), "Segoe UI");

            self.hits.push(HitRect {
                id: CtrlId::Theme(*preset),
                x: cx,
                y,
                w: card_w,
                h: card_h,
            });
        }
        y += card_h + 22.0 * s;

        // Custom Accent swatches.
        draw_text_onto_pixmap_styled(pm, st.lbl_accent, x, y, 12.5 * s, rgba_arr(theme.muted, 255), "Segoe UI", true);
        y += 24.0 * s;

        let auto_w = 78.0 * s;
        let auto_active = cfg.custom_accent.is_none();
        render_rounded_rect(
            pm,
            x,
            y,
            auto_w,
            28.0 * s,
            14.0 * s,
            if auto_active { c_rgb(theme.accent, 42) } else { c_rgb(theme.surface, 255) },
            Some((if auto_active { c_rgb(theme.accent, 220) } else { c_rgba(theme.border) }, 1.0 * s)),
        );
        let (aw, ah) = measure_text(st.lbl_accent_auto, 11.5 * s, "Segoe UI");
        draw_text_onto_pixmap(
            pm,
            st.lbl_accent_auto,
            x + (auto_w - aw) * 0.5,
            y + (28.0 * s - ah) * 0.5,
            11.5 * s,
            rgba_arr(if auto_active { theme.accent } else { theme.text }, 255),
            "Segoe UI",
        );
        self.hits.push(HitRect {
            id: CtrlId::AccentAuto,
            x,
            y,
            w: auto_w,
            h: 28.0 * s,
        });

        let sw_start = x + auto_w + 14.0 * s;
        for (i, &rgb) in ACCENT_PRESETS.iter().enumerate() {
            let sx = sw_start + i as f32 * 34.0 * s;
            let cy = y + 14.0 * s;
            let active = cfg.custom_accent == Some(rgb);
            let mut pb = PathBuilder::new();
            pb.push_circle(sx + 12.0 * s, cy, 10.5 * s);
            if let Some(p) = pb.finish() {
                let mut f = Paint::default();
                f.set_color(c_rgb(rgb, 255));
                f.anti_alias = true;
                pm.fill_path(&p, &f, FillRule::Winding, Transform::identity(), None);
                if active {
                    let mut r = Paint::default();
                    r.set_color(c_rgb(theme.text, 255));
                    r.anti_alias = true;
                    pm.stroke_path(&p, &r, &Stroke { width: 2.2 * s, ..Stroke::default() }, Transform::identity(), None);
                }
            }
            self.hits.push(HitRect {
                id: CtrlId::Accent(i),
                x: sx,
                y,
                w: 24.0 * s,
                h: 28.0 * s,
            });
        }
        y += 50.0 * s;

        // Toolbar Opacity slider.
        let op_t = (cfg.toolbar_opacity - 0.68) / 0.32;
        self.draw_slider(
            pm,
            theme,
            st.lbl_toolbar_opacity,
            &format!("{:.0}%", cfg.toolbar_opacity * 100.0),
            x,
            y,
            w,
            op_t,
            SliderKind::ToolbarOpacity,
        );
        y += 60.0 * s;

        // Toolbar Scale 3-segment pill.
        let cur_scale = if cfg.toolbar_scale < 0.95 {
            0
        } else if cfg.toolbar_scale > 1.07 {
            2
        } else {
            1
        };
        draw_text_onto_pixmap_styled(pm, st.lbl_toolbar_scale, x, y, 12.5 * s, rgba_arr(theme.muted, 255), "Segoe UI", true);
        y += 22.0 * s;
        let seg_w = (w - 16.0 * s) / 3.0;
        for (i, lbl) in [st.scale_sm, st.scale_md, st.scale_lg].iter().enumerate() {
            let sx = x + i as f32 * (seg_w + 8.0 * s);
            self.draw_pill_btn(pm, theme, sx, y, seg_w, 32.0 * s, lbl, cur_scale == i, CtrlId::Scale(i));
        }
        y += 54.0 * s;

        // Orientation + Language side by side.
        let half = (w - 20.0 * s) * 0.5;
        draw_text_onto_pixmap_styled(pm, st.lbl_orientation, x, y, 12.5 * s, rgba_arr(theme.muted, 255), "Segoe UI", true);
        draw_text_onto_pixmap_styled(pm, st.lbl_language, x + half + 20.0 * s, y, 12.5 * s, rgba_arr(theme.muted, 255), "Segoe UI", true);
        y += 22.0 * s;

        let ow = (half - 8.0 * s) * 0.5;
        self.draw_pill_btn(pm, theme, x, y, ow, 32.0 * s, st.orient_vert, cfg.orientation == ToolbarOrientation::Vertical, CtrlId::Orient(ToolbarOrientation::Vertical));
        self.draw_pill_btn(pm, theme, x + ow + 8.0 * s, y, ow, 32.0 * s, st.orient_horiz, cfg.orientation == ToolbarOrientation::Horizontal, CtrlId::Orient(ToolbarOrientation::Horizontal));

        let lx = x + half + 20.0 * s;
        self.draw_pill_btn(pm, theme, lx, y, ow, 32.0 * s, "Tiếng Việt", cfg.language == Language::Vi, CtrlId::Lang(Language::Vi));
        self.draw_pill_btn(pm, theme, lx + ow + 8.0 * s, y, ow, 32.0 * s, "English", cfg.language == Language::En, CtrlId::Lang(Language::En));
    }

    #[allow(clippy::too_many_arguments)]
    fn render_tools(
        &mut self,
        pm: &mut Pixmap,
        cfg: &AppConfig,
        theme: &ThemePalette,
        st: Strings,
        x: f32,
        mut y: f32,
        w: f32,
    ) {
        let s = self.dpi_scale;
        let half = (w - 18.0 * s) * 0.5;

        // 1. Spotlight Style
        draw_text_onto_pixmap_styled(pm, st.lbl_spot_style, x, y, 12.0 * s, rgba_arr(theme.muted, 255), "Segoe UI", true);
        y += 18.0 * s;
        let sw = (w - 16.0 * s) / 3.0;
        self.draw_pill_btn(pm, theme, x, y, sw, 28.0 * s, st.spot_halo, cfg.spotlight_style == SpotlightStyle::Halo, CtrlId::SpotStyle(SpotlightStyle::Halo));
        self.draw_pill_btn(pm, theme, x + sw + 8.0 * s, y, sw, 28.0 * s, st.spot_stage, cfg.spotlight_style == SpotlightStyle::StageDim, CtrlId::SpotStyle(SpotlightStyle::StageDim));
        self.draw_pill_btn(pm, theme, x + (sw + 8.0 * s) * 2.0, y, sw, 28.0 * s, st.spot_mag, cfg.spotlight_style == SpotlightStyle::Magnifier, CtrlId::SpotStyle(SpotlightStyle::Magnifier));
        y += 38.0 * s;

        // 2. Spotlight Radius + Color swatches (2-column row)
        self.draw_slider(
            pm,
            theme,
            st.lbl_spot_radius,
            &format!("{:.0} px", cfg.spotlight_radius),
            x,
            y,
            half,
            (cfg.spotlight_radius - 16.0) / 48.0,
            SliderKind::SpotlightRadius,
        );
        let col_rx = x + half + 18.0 * s;
        draw_text_onto_pixmap_styled(pm, st.lbl_spot_color, col_rx, y, 12.0 * s, rgba_arr(theme.muted, 255), "Segoe UI", true);
        let sy_sw = y + 20.0 * s;
        for (i, &c) in SPOTLIGHT_PRESETS.iter().enumerate() {
            let cx = col_rx + i as f32 * 34.0 * s;
            let active = cfg.spotlight_color[0] == c[0] && cfg.spotlight_color[1] == c[1] && cfg.spotlight_color[2] == c[2];
            let mut pb = PathBuilder::new();
            pb.push_circle(cx + 10.0 * s, sy_sw + 10.0 * s, 9.5 * s);
            if let Some(p) = pb.finish() {
                let mut f = Paint::default();
                f.set_color_rgba8(c[0], c[1], c[2], 255);
                f.anti_alias = true;
                pm.fill_path(&p, &f, FillRule::Winding, Transform::identity(), None);
                if active {
                    let mut r = Paint::default();
                    r.set_color(c_rgb(theme.text, 255));
                    r.anti_alias = true;
                    pm.stroke_path(&p, &r, &Stroke { width: 2.2 * s, ..Stroke::default() }, Transform::identity(), None);
                }
            }
            self.hits.push(HitRect {
                id: CtrlId::SpotColor(i),
                x: cx,
                y: sy_sw,
                w: 22.0 * s,
                h: 22.0 * s,
            });
        }
        y += 48.0 * s;

        // 3. Laser Style + Thickness/Duration
        draw_text_onto_pixmap_styled(pm, st.lbl_laser_style, x, y, 12.0 * s, rgba_arr(theme.muted, 255), "Segoe UI", true);
        y += 18.0 * s;
        self.draw_pill_btn(pm, theme, x, y, sw, 28.0 * s, st.laser_neon, cfg.laser_style == LaserStyle::NeonGlow, CtrlId::LaserStyle(LaserStyle::NeonGlow));
        self.draw_pill_btn(pm, theme, x + sw + 8.0 * s, y, sw, 28.0 * s, st.laser_crisp, cfg.laser_style == LaserStyle::CrispBeam, CtrlId::LaserStyle(LaserStyle::CrispBeam));
        self.draw_pill_btn(pm, theme, x + (sw + 8.0 * s) * 2.0, y, sw, 28.0 * s, st.laser_comet, cfg.laser_style == LaserStyle::CometTaper, CtrlId::LaserStyle(LaserStyle::CometTaper));
        y += 38.0 * s;

        self.draw_slider(
            pm,
            theme,
            st.lbl_fading_sec,
            &format!("{:.1} s", cfg.fading_duration_secs),
            x,
            y,
            half,
            (cfg.fading_duration_secs - 0.8) / 7.2,
            SliderKind::FadingDuration,
        );
        self.draw_slider(
            pm,
            theme,
            st.lbl_laser_width,
            &format!("{:.1}×", cfg.laser_width_scale),
            col_rx,
            y,
            half,
            (cfg.laser_width_scale - 0.6) / 1.6,
            SliderKind::LaserWidth,
        );
        y += 48.0 * s;

        // 4. Auto-Fade Style + Hold/Fade Duration
        draw_text_onto_pixmap_styled(pm, st.lbl_fade_style, x, y, 12.0 * s, rgba_arr(theme.muted, 255), "Segoe UI", true);
        y += 18.0 * s;
        let fw = (w - 8.0 * s) * 0.5;
        self.draw_pill_btn(pm, theme, x, y, fw, 28.0 * s, st.fade_head_to_tail, cfg.fade_style == FadeStyle::HeadToTail, CtrlId::FadeStyle(FadeStyle::HeadToTail));
        self.draw_pill_btn(pm, theme, x + fw + 8.0 * s, y, fw, 28.0 * s, st.fade_uniform, cfg.fade_style == FadeStyle::Uniform, CtrlId::FadeStyle(FadeStyle::Uniform));
        y += 38.0 * s;

        self.draw_slider(
            pm,
            theme,
            st.lbl_auto_fade_hold,
            &format!("{:.1} s", cfg.auto_fade_hold_secs),
            x,
            y,
            half,
            (cfg.auto_fade_hold_secs - 0.4) / 5.6,
            SliderKind::AutoFadeHold,
        );
        self.draw_slider(
            pm,
            theme,
            st.lbl_auto_fade_dur,
            &format!("{:.1} s", cfg.auto_fade_duration_secs),
            col_rx,
            y,
            half,
            (cfg.auto_fade_duration_secs - 0.6) / 3.4,
            SliderKind::AutoFadeDuration,
        );
        y += 48.0 * s;

        // 5. Highlighter & Timer
        self.draw_slider(
            pm,
            theme,
            st.lbl_hl_opacity,
            &format!("{:.0}%", cfg.highlighter_opacity * 100.0),
            x,
            y,
            half,
            (cfg.highlighter_opacity - 0.15) / 0.55,
            SliderKind::HighlighterOpacity,
        );
        self.draw_slider(
            pm,
            theme,
            st.lbl_timer_min,
            &format!("{} min", cfg.countdown_minutes),
            col_rx,
            y,
            half,
            (cfg.countdown_minutes.saturating_sub(1) as f32) / 59.0,
            SliderKind::CountdownMinutes,
        );
        y += 48.0 * s;

        // 6. Compact 2x2 Toggle Grid
        let tg_gap = 12.0 * s;
        let tg_w = (w - tg_gap) * 0.5;
        self.draw_toggle_row(pm, theme, st.lbl_auto_fade_mode, x, y, tg_w, cfg.auto_fade_mode, CtrlId::ToggleAutoFadeMode);
        self.draw_toggle_row(pm, theme, st.lbl_natural_pen, x + tg_w + tg_gap, y, tg_w, cfg.natural_pen_physics, CtrlId::ToggleNaturalPen);
        y += 48.0 * s;
        self.draw_toggle_row(pm, theme, st.lbl_rounded_rect, x, y, tg_w, cfg.shape_rounded_rect, CtrlId::ToggleRounded);
        self.draw_toggle_row(pm, theme, st.lbl_text_pill_bold, x + tg_w + tg_gap, y, tg_w, cfg.text_bold_default && cfg.text_pill_default, CtrlId::ToggleTextBoldPill);
    }

    #[allow(clippy::too_many_arguments)]
    fn render_hotkeys(
        &mut self,
        pm: &mut Pixmap,
        cfg: &AppConfig,
        conflicts: &[HotkeyAction],
        theme: &ThemePalette,
        st: Strings,
        x: f32,
        mut y: f32,
        w: f32,
    ) {
        let s = self.dpi_scale;
        draw_text_onto_pixmap(pm, st.lbl_hotkeys_hint, x, y, 12.0 * s, rgba_arr(theme.muted, 255), "Segoe UI");
        y += 28.0 * s;

        let gap_x = 16.0 * s;
        let col_w = (w - gap_x) * 0.5;
        for (i, action) in HotkeyAction::ALL.iter().enumerate() {
            let col = i % 2;
            let row = i / 2;
            let rx = x + col as f32 * (col_w + gap_x);
            let ry = y + row as f32 * 40.0 * s;
            let label = st.action_label(*action);
            draw_text_onto_pixmap(pm, label, rx, ry + 7.0 * s, 11.5 * s, rgba_arr(theme.text, 240), "Segoe UI");

            let cap_w = 104.0 * s;
            let cap_x = rx + col_w - cap_w;
            let is_cap = self.capturing_action == Some(*action);
            let is_conflict = conflicts.contains(action);
            let is_hov = self.hover == Some(CtrlId::Hotkey(*action));

            let bg = if is_cap {
                c_rgb(theme.accent, 60)
            } else if is_conflict {
                Color::from_rgba8(239, 68, 68, 52)
            } else if is_hov {
                c_rgb(theme.surface, 255)
            } else {
                c_rgb(theme.panel, 255)
            };
            let bc = if is_cap {
                c_rgb(theme.accent, 255)
            } else if is_conflict {
                Color::from_rgba8(248, 113, 113, 220)
            } else {
                c_rgba(theme.border)
            };
            render_rounded_rect(pm, cap_x, ry + 2.0 * s, cap_w, 26.0 * s, 7.0 * s, bg, Some((bc, 1.0 * s)));

            let txt = if is_cap {
                st.lbl_press_key.to_string()
            } else if is_conflict {
                format!("{} (!)", action.get(&cfg.hotkeys).format())
            } else {
                action.get(&cfg.hotkeys).format()
            };
            let (tw, th) = measure_text_styled(&txt, 10.5 * s, "Segoe UI", is_cap);
            draw_text_onto_pixmap_styled(
                pm,
                &txt,
                cap_x + (cap_w - tw) * 0.5,
                ry + 2.0 * s + (26.0 * s - th) * 0.5,
                10.5 * s,
                rgba_arr(if is_cap { theme.accent } else { theme.text }, 255),
                "Segoe UI",
                is_cap,
            );
            self.hits.push(HitRect {
                id: CtrlId::Hotkey(*action),
                x: cap_x,
                y: ry + 2.0 * s,
                w: cap_w,
                h: 26.0 * s,
            });
        }

        let foot_y = y + 8.0 * 40.0 * s + 18.0 * s;
        draw_text_onto_pixmap(pm, st.quick_colors_hint, x, foot_y + 7.0 * s, 11.5 * s, rgba_arr(theme.muted, 255), "Segoe UI");
        let rw = 140.0 * s;
        self.draw_pill_btn(pm, theme, x + w - rw, foot_y, rw, 32.0 * s, st.lbl_reset_hotkeys, false, CtrlId::ResetHotkeys);
    }

    #[allow(clippy::too_many_arguments)]
    fn render_system(
        &mut self,
        pm: &mut Pixmap,
        cfg: &AppConfig,
        theme: &ThemePalette,
        st: Strings,
        x: f32,
        mut y: f32,
        w: f32,
    ) {
        let s = self.dpi_scale;
        self.draw_toggle_row(pm, theme, st.lbl_auto_copy, x, y, w, cfg.auto_copy_clipboard, CtrlId::ToggleAutoCopy);
        y += 48.0 * s;
        self.draw_toggle_row(pm, theme, st.lbl_save_png, x, y, w, cfg.screenshot_save_file, CtrlId::ToggleSavePng);
        y += 48.0 * s;
        self.draw_toggle_row(pm, theme, st.lbl_shot_include_ink, x, y, w, cfg.screenshot_include_ink, CtrlId::ToggleShotIncludeInk);
        y += 52.0 * s;

        draw_text_onto_pixmap_styled(pm, st.lbl_shot_delay, x, y, 12.0 * s, rgba_arr(theme.muted, 255), "Segoe UI", true);
        y += 20.0 * s;
        let dw = (w - 24.0 * s) / 4.0;
        for (i, &secs) in [0u32, 2, 3, 5].iter().enumerate() {
            let lbl = if secs == 0 { "0 s (ngay)".to_string() } else { format!("{secs} s") };
            self.draw_pill_btn(
                pm,
                theme,
                x + i as f32 * (dw + 8.0 * s),
                y,
                dw,
                30.0 * s,
                &lbl,
                cfg.screenshot_delay_secs == secs,
                CtrlId::ShotDelay(secs),
            );
        }
        y += 44.0 * s;

        draw_text_onto_pixmap_styled(pm, st.lbl_shots_dir, x, y, 12.0 * s, rgba_arr(theme.muted, 255), "Segoe UI", true);
        y += 22.0 * s;
        let browse_w = 78.0 * s;
        let open_w = 64.0 * s;
        let path_w = w - browse_w - open_w - 16.0 * s;
        render_rounded_rect(pm, x, y, path_w, 34.0 * s, 8.0 * s, c_rgb(theme.surface, 220), Some((c_rgba(theme.border), 1.0)));
        draw_text_onto_pixmap(pm, &cfg.screenshot_dir, x + 10.0 * s, y + 9.0 * s, 11.0 * s, rgba_arr(theme.text, 230), "Segoe UI");
        self.draw_pill_btn(pm, theme, x + path_w + 8.0 * s, y, browse_w, 34.0 * s, st.btn_browse_folder, false, CtrlId::BrowseShotsFolder);
        self.draw_pill_btn(pm, theme, x + path_w + browse_w + 16.0 * s, y, open_w, 34.0 * s, st.btn_open_folder, false, CtrlId::OpenShotsFolder);
        y += 52.0 * s;

        render_rounded_rect(pm, x, y, w, 1.0, 0.0, c_rgba(theme.border), None);
        y += 18.0 * s;

        self.draw_toggle_row(pm, theme, st.lbl_startup, x, y, w, cfg.launch_at_startup, CtrlId::ToggleStartup);
        y += 54.0 * s;

        let bw = (w - 12.0 * s) * 0.5;
        self.draw_pill_btn(pm, theme, x, y, bw, 38.0 * s, st.btn_create_shortcuts, true, CtrlId::CreateShortcuts);
        self.draw_pill_btn(pm, theme, x + bw + 12.0 * s, y, bw, 38.0 * s, st.btn_reset_all, false, CtrlId::ResetAllDefaults);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_slider(
        &mut self,
        pm: &mut Pixmap,
        theme: &ThemePalette,
        label: &str,
        value_txt: &str,
        x: f32,
        y: f32,
        w: f32,
        t: f32,
        kind: SliderKind,
    ) {
        let s = self.dpi_scale;
        draw_text_onto_pixmap_styled(pm, label, x, y, 12.5 * s, rgba_arr(theme.muted, 255), "Segoe UI", true);
        let (vw, _) = measure_text_styled(value_txt, 12.5 * s, "Segoe UI", true);
        draw_text_onto_pixmap_styled(pm, value_txt, x + w - vw, y, 12.5 * s, rgba_arr(theme.accent, 255), "Segoe UI", true);

        let track_y = y + 28.0 * s;
        let track_h = 6.0 * s;
        let clamped = t.clamp(0.0, 1.0);
        render_rounded_rect(pm, x, track_y, w, track_h, 3.0 * s, c_rgb(theme.surface, 255), None);
        if clamped > 0.01 {
            render_rounded_rect(pm, x, track_y, w * clamped, track_h, 3.0 * s, c_rgb(theme.accent, 255), None);
        }
        let kx = x + w * clamped;
        let mut pb = PathBuilder::new();
        pb.push_circle(kx, track_y + track_h * 0.5, 8.5 * s);
        if let Some(p) = pb.finish() {
            let mut f = Paint::default();
            f.set_color(Color::WHITE);
            f.anti_alias = true;
            pm.fill_path(&p, &f, FillRule::Winding, Transform::identity(), None);
            let mut b = Paint::default();
            b.set_color(c_rgb(theme.accent, 255));
            b.anti_alias = true;
            pm.stroke_path(&p, &b, &Stroke { width: 2.2 * s, ..Stroke::default() }, Transform::identity(), None);
        }
        self.hits.push(HitRect {
            id: CtrlId::Slider(kind),
            x,
            y: track_y - 10.0 * s,
            w,
            h: 26.0 * s,
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_pill_btn(
        &mut self,
        pm: &mut Pixmap,
        theme: &ThemePalette,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        label: &str,
        active: bool,
        id: CtrlId,
    ) {
        let s = self.dpi_scale;
        let hov = self.hover == Some(id);
        let fill = if active {
            c_rgb(theme.accent, if theme.is_light { 42 } else { 48 })
        } else if hov {
            c_rgb(theme.surface, 255)
        } else {
            c_rgb(theme.panel, 255)
        };
        let border = if active {
            c_rgb(theme.accent, 200)
        } else {
            c_rgba(theme.border)
        };
        render_rounded_rect(pm, x, y, w, h, 9.0 * s, fill, Some((border, 1.0 * s)));
        let (tw, th) = measure_text_styled(label, 12.0 * s, "Segoe UI", active);
        draw_text_onto_pixmap_styled(
            pm,
            label,
            x + (w - tw) * 0.5,
            y + (h - th) * 0.5,
            12.0 * s,
            rgba_arr(if active { theme.accent } else { theme.text }, 255),
            "Segoe UI",
            active,
        );
        self.hits.push(HitRect { id, x, y, w, h });
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_toggle_row(
        &mut self,
        pm: &mut Pixmap,
        theme: &ThemePalette,
        label: &str,
        x: f32,
        y: f32,
        w: f32,
        on: bool,
        id: CtrlId,
    ) {
        let s = self.dpi_scale;
        let rh = 40.0 * s;
        let hov = self.hover == Some(id);
        render_rounded_rect(
            pm,
            x,
            y,
            w,
            rh,
            10.0 * s,
            if hov { c_rgb(theme.surface, 255) } else { c_rgb(theme.panel, 255) },
            Some((c_rgba(theme.border), 1.0 * s)),
        );
        draw_text_onto_pixmap(pm, label, x + 14.0 * s, y + 12.0 * s, 12.5 * s, rgba_arr(theme.text, 255), "Segoe UI");

        let tw = 44.0 * s;
        let th = 24.0 * s;
        let tx = x + w - tw - 14.0 * s;
        let ty = y + (rh - th) * 0.5;
        render_rounded_rect(
            pm,
            tx,
            ty,
            tw,
            th,
            th * 0.5,
            if on { c_rgb(theme.accent, 255) } else { c_rgb(theme.muted, 110) },
            None,
        );
        let kx = if on { tx + tw - th * 0.5 } else { tx + th * 0.5 };
        let mut pb = PathBuilder::new();
        pb.push_circle(kx, ty + th * 0.5, 8.5 * s);
        if let Some(p) = pb.finish() {
            let mut f = Paint::default();
            f.set_color(Color::WHITE);
            f.anti_alias = true;
            pm.fill_path(&p, &f, FillRule::Winding, Transform::identity(), None);
        }
        self.hits.push(HitRect { id, x, y, w, h: rh });
    }
}

impl Drop for SettingsWindow {
    fn drop(&mut self) {
        unsafe {
            if !self.hwnd.is_null() {
                DestroyWindow(self.hwnd);
            }
        }
    }
}
