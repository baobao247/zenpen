use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

// Win32 virtual-key and modifier constants (mirrored here so core logic stays platform-independent).
pub const MOD_ALT_FLAG: u32 = 0x0001;
pub const MOD_CTRL_FLAG: u32 = 0x0002;
pub const MOD_SHIFT_FLAG: u32 = 0x0004;
pub const MOD_NOREPEAT_FLAG: u32 = 0x4000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Language {
    #[default]
    Vi,
    En,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ToolbarOrientation {
    #[default]
    Vertical,
    Horizontal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HotkeySpec {
    pub modifiers: u32,
    pub vk: u32,
}

impl HotkeySpec {
    pub const fn new(modifiers: u32, vk: u32) -> Self {
        Self { modifiers, vk }
    }

    pub fn format(&self) -> String {
        let mut parts: Vec<String> = Vec::with_capacity(4);
        if self.modifiers & MOD_CTRL_FLAG != 0 {
            parts.push("Ctrl".to_string());
        }
        if self.modifiers & MOD_ALT_FLAG != 0 {
            parts.push("Alt".to_string());
        }
        if self.modifiers & MOD_SHIFT_FLAG != 0 {
            parts.push("Shift".to_string());
        }
        parts.push(vk_to_name(self.vk));
        parts.join("+")
    }

    pub fn parse(s: &str) -> Option<Self> {
        let mut modifiers = 0u32;
        let mut vk: Option<u32> = None;
        for raw in s.split('+') {
            let tok = raw.trim();
            if tok.is_empty() {
                return None;
            }
            match tok.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => modifiers |= MOD_CTRL_FLAG,
                "alt" => modifiers |= MOD_ALT_FLAG,
                "shift" => modifiers |= MOD_SHIFT_FLAG,
                other => {
                    if vk.is_some() {
                        return None;
                    }
                    vk = name_to_vk(other);
                    vk?;
                }
            }
        }
        Some(Self {
            modifiers,
            vk: vk?,
        })
    }
}

pub fn vk_to_name(vk: u32) -> String {
    match vk {
        0x30..=0x39 => ((vk as u8) as char).to_string(),
        0x41..=0x5A => ((vk as u8) as char).to_string(),
        0x70..=0x7B => format!("F{}", vk - 0x6F),
        0x1B => "Esc".to_string(),
        0x20 => "Space".to_string(),
        0x0D => "Enter".to_string(),
        0x09 => "Tab".to_string(),
        0x08 => "Backspace".to_string(),
        0x2E => "Delete".to_string(),
        0x2D => "Insert".to_string(),
        0x24 => "Home".to_string(),
        0x23 => "End".to_string(),
        0x21 => "PageUp".to_string(),
        0x22 => "PageDown".to_string(),
        0x25 => "Left".to_string(),
        0x26 => "Up".to_string(),
        0x27 => "Right".to_string(),
        0x28 => "Down".to_string(),
        0xC0 => "`".to_string(),
        0xBD => "-".to_string(),
        0xBB => "=".to_string(),
        _ => format!("VK_{vk:02X}"),
    }
}

pub fn name_to_vk(name: &str) -> Option<u32> {
    let lower = name.trim().to_ascii_lowercase();
    if lower.len() == 1 {
        let b = lower.as_bytes()[0];
        if b.is_ascii_digit() {
            return Some(b as u32);
        }
        if b.is_ascii_lowercase() {
            return Some(b.to_ascii_uppercase() as u32);
        }
    }
    if let Some(rest) = lower.strip_prefix('f') {
        if let Ok(num) = rest.parse::<u32>() {
            if (1..=12).contains(&num) {
                return Some(0x6F + num);
            }
        }
    }
    match lower.as_str() {
        "esc" | "escape" => Some(0x1B),
        "space" => Some(0x20),
        "enter" | "return" => Some(0x0D),
        "tab" => Some(0x09),
        "backspace" | "bksp" => Some(0x08),
        "delete" | "del" => Some(0x2E),
        "insert" | "ins" => Some(0x2D),
        "home" => Some(0x24),
        "end" => Some(0x23),
        "pageup" | "pgup" => Some(0x21),
        "pagedown" | "pgdn" => Some(0x22),
        "left" => Some(0x25),
        "up" => Some(0x26),
        "right" => Some(0x27),
        "down" => Some(0x28),
        "`" | "tilde" => Some(0xC0),
        "-" | "minus" => Some(0xBD),
        "=" | "equal" => Some(0xBB),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HotkeyMap {
    pub cursor: HotkeySpec,
    pub pen: HotkeySpec,
    pub highlighter: HotkeySpec,
    pub eraser: HotkeySpec,
    pub shape: HotkeySpec,
    pub text: HotkeySpec,
    pub fading_ink: HotkeySpec,
    pub board_cycle: HotkeySpec,
    pub spotlight: HotkeySpec,
    pub undo: HotkeySpec,
    pub redo: HotkeySpec,
    pub hide_ink: HotkeySpec,
    pub clear: HotkeySpec,
    pub screenshot: HotkeySpec,
    pub ghost_mode: HotkeySpec,
    pub emergency_quit: HotkeySpec,
}

impl Default for HotkeyMap {
    fn default() -> Self {
        let c = MOD_CTRL_FLAG;
        let cs = MOD_CTRL_FLAG | MOD_SHIFT_FLAG;
        let cas = MOD_CTRL_FLAG | MOD_ALT_FLAG | MOD_SHIFT_FLAG;
        Self {
            cursor: HotkeySpec::new(cs, b'C' as u32),
            pen: HotkeySpec::new(c, b'1' as u32),
            highlighter: HotkeySpec::new(c, b'2' as u32),
            eraser: HotkeySpec::new(c, b'3' as u32),
            shape: HotkeySpec::new(c, b'4' as u32),
            text: HotkeySpec::new(c, b'5' as u32),
            fading_ink: HotkeySpec::new(c, b'6' as u32),
            board_cycle: HotkeySpec::new(c, b'7' as u32),
            spotlight: HotkeySpec::new(c, b'8' as u32),
            undo: HotkeySpec::new(cs, b'Z' as u32),
            redo: HotkeySpec::new(cs, b'Y' as u32),
            hide_ink: HotkeySpec::new(cs, b'H' as u32),
            clear: HotkeySpec::new(cs, b'X' as u32),
            screenshot: HotkeySpec::new(cs, b'S' as u32),
            ghost_mode: HotkeySpec::new(cs, b'G' as u32),
            emergency_quit: HotkeySpec::new(cas, b'Q' as u32),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyAction {
    Cursor = 1,
    Pen = 2,
    Highlighter = 3,
    Eraser = 4,
    Shape = 5,
    Text = 6,
    FadingInk = 7,
    BoardCycle = 8,
    Spotlight = 9,
    Undo = 10,
    Redo = 11,
    HideInk = 12,
    Clear = 13,
    Screenshot = 14,
    GhostMode = 15,
    EmergencyQuit = 16,
}

impl HotkeyAction {
    pub const ALL: [HotkeyAction; 16] = [
        Self::Cursor,
        Self::Pen,
        Self::Highlighter,
        Self::Eraser,
        Self::Shape,
        Self::Text,
        Self::FadingInk,
        Self::BoardCycle,
        Self::Spotlight,
        Self::Undo,
        Self::Redo,
        Self::HideInk,
        Self::Clear,
        Self::Screenshot,
        Self::GhostMode,
        Self::EmergencyQuit,
    ];

    pub fn from_id(id: i32) -> Option<Self> {
        Self::ALL.into_iter().find(|a| *a as i32 == id)
    }

    pub fn get(self, map: &HotkeyMap) -> HotkeySpec {
        match self {
            Self::Cursor => map.cursor,
            Self::Pen => map.pen,
            Self::Highlighter => map.highlighter,
            Self::Eraser => map.eraser,
            Self::Shape => map.shape,
            Self::Text => map.text,
            Self::FadingInk => map.fading_ink,
            Self::BoardCycle => map.board_cycle,
            Self::Spotlight => map.spotlight,
            Self::Undo => map.undo,
            Self::Redo => map.redo,
            Self::HideInk => map.hide_ink,
            Self::Clear => map.clear,
            Self::Screenshot => map.screenshot,
            Self::GhostMode => map.ghost_mode,
            Self::EmergencyQuit => map.emergency_quit,
        }
    }

    pub fn set(self, map: &mut HotkeyMap, spec: HotkeySpec) {
        match self {
            Self::Cursor => map.cursor = spec,
            Self::Pen => map.pen = spec,
            Self::Highlighter => map.highlighter = spec,
            Self::Eraser => map.eraser = spec,
            Self::Shape => map.shape = spec,
            Self::Text => map.text = spec,
            Self::FadingInk => map.fading_ink = spec,
            Self::BoardCycle => map.board_cycle = spec,
            Self::Spotlight => map.spotlight = spec,
            Self::Undo => map.undo = spec,
            Self::Redo => map.redo = spec,
            Self::HideInk => map.hide_ink = spec,
            Self::Clear => map.clear = spec,
            Self::Screenshot => map.screenshot = spec,
            Self::GhostMode => map.ghost_mode = spec,
            Self::EmergencyQuit => map.emergency_quit = spec,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub language: Language,
    pub orientation: ToolbarOrientation,
    pub compact_mode: bool,
    pub toolbar_x: i32,
    pub toolbar_y: i32,
    pub fading_duration_secs: f32,
    pub highlighter_opacity: f32,
    pub spotlight_radius: f32,
    pub spotlight_color: [u8; 4],
    pub screenshot_dir: String,
    pub auto_copy_clipboard: bool,
    pub hotkeys: HotkeyMap,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            language: Language::Vi,
            orientation: ToolbarOrientation::Vertical,
            compact_mode: false,
            toolbar_x: 24,
            toolbar_y: 120,
            fading_duration_secs: 2.5,
            highlighter_opacity: 0.36,
            spotlight_radius: 28.0,
            spotlight_color: [250, 204, 21, 140],
            screenshot_dir: default_screenshot_dir().to_string_lossy().into_owned(),
            auto_copy_clipboard: true,
            hotkeys: HotkeyMap::default(),
        }
    }
}

impl AppConfig {
    pub fn sanitize(&mut self) {
        if !self.fading_duration_secs.is_finite() {
            self.fading_duration_secs = 2.5;
        }
        self.fading_duration_secs = self.fading_duration_secs.clamp(0.8, 10.0);

        if !self.highlighter_opacity.is_finite() {
            self.highlighter_opacity = 0.36;
        }
        self.highlighter_opacity = self.highlighter_opacity.clamp(0.15, 0.70);

        if !self.spotlight_radius.is_finite() {
            self.spotlight_radius = 28.0;
        }
        self.spotlight_radius = self.spotlight_radius.clamp(16.0, 64.0);

        if self.screenshot_dir.trim().is_empty() {
            self.screenshot_dir = default_screenshot_dir().to_string_lossy().into_owned();
        }
    }

    pub fn config_path() -> PathBuf {
        if let Ok(appdata) = std::env::var("APPDATA") {
            PathBuf::from(appdata).join("ZenPen").join("config.toml")
        } else {
            PathBuf::from("zenpen_config.toml")
        }
    }

    pub fn load_from(path: &Path) -> Self {
        let Ok(raw) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        let mut cfg: Self = toml::from_str(&raw).unwrap_or_default();
        cfg.sanitize();
        cfg
    }

    pub fn load() -> Self {
        Self::load_from(&Self::config_path())
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        let mut clean = self.clone();
        clean.sanitize();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let body = toml::to_string_pretty(&clean).map_err(|e| e.to_string())?;
        std::fs::write(path, body.as_bytes()).map_err(|e| e.to_string())
    }

    pub fn save(&self) -> Result<(), String> {
        self.save_to(&Self::config_path())
    }
}

pub fn default_screenshot_dir() -> PathBuf {
    if let Ok(profile) = std::env::var("USERPROFILE") {
        PathBuf::from(profile).join("Pictures").join("ZenPen")
    } else {
        PathBuf::from("ZenPen_Screenshots")
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Strings {
    pub app_title: &'static str,
    pub tool_cursor: &'static str,
    pub tool_pen: &'static str,
    pub tool_highlighter: &'static str,
    pub tool_eraser: &'static str,
    pub tool_shape: &'static str,
    pub tool_text: &'static str,
    pub tool_fading: &'static str,
    pub shape_arrow: &'static str,
    pub shape_line: &'static str,
    pub shape_rect: &'static str,
    pub shape_ellipse: &'static str,
    pub color_palette: &'static str,
    pub board_cycle: &'static str,
    pub board_transparent: &'static str,
    pub board_white: &'static str,
    pub board_black: &'static str,
    pub spotlight: &'static str,
    pub undo: &'static str,
    pub redo: &'static str,
    pub hide_ink: &'static str,
    pub clear_all: &'static str,
    pub screenshot: &'static str,
    pub ghost_mode: &'static str,
    pub emergency_quit: &'static str,
    pub flip_orient: &'static str,
    pub collapse: &'static str,
    pub expand: &'static str,
    pub settings: &'static str,
    pub drag_hint: &'static str,
    pub tray_tooltip: &'static str,
    pub tray_show_toolbar: &'static str,
    pub tray_hide_toolbar: &'static str,
    pub tray_cursor_mode: &'static str,
    pub tray_hide_ink: &'static str,
    pub tray_show_ink: &'static str,
    pub tray_clear: &'static str,
    pub tray_settings: &'static str,
    pub tray_lang_vi: &'static str,
    pub tray_lang_en: &'static str,
    pub tray_open_screenshots: &'static str,
    pub tray_exit: &'static str,
    pub toast_saved_copied: &'static str,
    pub toast_saved_only: &'static str,
    pub toast_cleared: &'static str,
    pub toast_ghost_on: &'static str,
    pub toast_ink_hidden: &'static str,
    pub toast_ink_shown: &'static str,
    pub toast_whiteboard: &'static str,
    pub toast_blackboard: &'static str,
    pub toast_transparent: &'static str,
    pub settings_title: &'static str,
    pub settings_lang: &'static str,
    pub settings_fading_sec: &'static str,
    pub settings_hl_opacity: &'static str,
    pub settings_spot_radius: &'static str,
    pub settings_spot_color: &'static str,
    pub settings_orient: &'static str,
    pub settings_orient_vert: &'static str,
    pub settings_orient_horiz: &'static str,
    pub settings_auto_copy: &'static str,
    pub settings_hotkeys: &'static str,
    pub settings_press_key: &'static str,
    pub settings_reset: &'static str,
    pub settings_save: &'static str,
    pub settings_close: &'static str,
    pub settings_conflict: &'static str,
    pub size_label: &'static str,
    pub text_hint: &'static str,
    pub snip_hint: &'static str,
}

impl Strings {
    pub fn for_lang(lang: Language) -> Self {
        match lang {
            Language::Vi => Self {
                app_title: "ZenPen",
                tool_cursor: "Con trỏ (Xuyên thấu)",
                tool_pen: "Bút vẽ",
                tool_highlighter: "Bút dạ quang",
                tool_eraser: "Tẩy nét",
                tool_shape: "Hình & Mũi tên",
                tool_text: "Gõ chữ",
                tool_fading: "Bút laser tự mờ",
                shape_arrow: "Mũi tên",
                shape_line: "Đường thẳng",
                shape_rect: "Hình chữ nhật",
                shape_ellipse: "Hình tròn / Ellipse",
                color_palette: "Màu & cỡ nét",
                board_cycle: "Đổi nền Bảng",
                board_transparent: "Trong suốt",
                board_white: "Bảng trắng",
                board_black: "Bảng đen",
                spotlight: "Vòng sáng chuột",
                undo: "Hoàn tác",
                redo: "Làm lại",
                hide_ink: "Ẩn / Hiện mực",
                clear_all: "Xóa sạch màn hình",
                screenshot: "Chụp màn hình",
                ghost_mode: "Chế độ ẩn thanh",
                emergency_quit: "Thoát khẩn cấp",
                flip_orient: "Xoay dọc / ngang",
                collapse: "Thu gọn",
                expand: "Mở thanh công cụ",
                settings: "Cài đặt",
                drag_hint: "Kéo để di chuyển",
                tray_tooltip: "ZenPen — Vẽ màn hình tối giản",
                tray_show_toolbar: "Hiện thanh công cụ",
                tray_hide_toolbar: "Ẩn thanh (Ghost Mode)",
                tray_cursor_mode: "Về chế độ Con trỏ (Esc)",
                tray_hide_ink: "Ẩn mực tạm thời",
                tray_show_ink: "Hiện lại mực",
                tray_clear: "Xóa sạch nét vẽ",
                tray_settings: "Cài đặt & Phím tắt...",
                tray_lang_vi: "Ngôn ngữ: Tiếng Việt",
                tray_lang_en: "Language: English",
                tray_open_screenshots: "Mở thư mục ảnh chụp",
                tray_exit: "Thoát ZenPen",
                toast_saved_copied: "Đã lưu PNG & sao chép ảnh!",
                toast_saved_only: "Đã lưu ảnh chụp màn hình!",
                toast_cleared: "Đã xóa màn hình (Ctrl+Z để khôi phục)",
                toast_ghost_on: "Ghost Mode: đã ẩn thanh công cụ",
                toast_ink_hidden: "Đã ẩn mực tạm thời",
                toast_ink_shown: "Đã hiện lại mực",
                toast_whiteboard: "Bảng trắng",
                toast_blackboard: "Bảng đen",
                toast_transparent: "Nền trong suốt",
                settings_title: "Cài đặt ZenPen",
                settings_lang: "Ngôn ngữ:",
                settings_fading_sec: "Thời gian tự mờ (giây):",
                settings_hl_opacity: "Độ đậm dạ quang (%):",
                settings_spot_radius: "Bán kính vòng sáng (px):",
                settings_spot_color: "Màu vòng sáng:",
                settings_orient: "Hướng thanh:",
                settings_orient_vert: "Dọc",
                settings_orient_horiz: "Ngang",
                settings_auto_copy: "Tự sao chép ảnh chụp vào Clipboard",
                settings_hotkeys: "Phím tắt toàn cục (nhấp để đổi):",
                settings_press_key: "Nhấn tổ hợp...",
                settings_reset: "Mặc định",
                settings_save: "Lưu",
                settings_close: "Đóng",
                settings_conflict: "(!) trùng phím",
                size_label: "Cỡ nét",
                text_hint: "Enter để xong • Esc hủy",
                snip_hint: "Kéo chọn vùng • Enter toàn màn hình • Esc hủy",
            },
            Language::En => Self {
                app_title: "ZenPen",
                tool_cursor: "Cursor (Click-through)",
                tool_pen: "Pen",
                tool_highlighter: "Highlighter",
                tool_eraser: "Stroke Eraser",
                tool_shape: "Shapes & Arrows",
                tool_text: "Text Tool",
                tool_fading: "Fading Laser Ink",
                shape_arrow: "Arrow",
                shape_line: "Line",
                shape_rect: "Rectangle",
                shape_ellipse: "Ellipse / Circle",
                color_palette: "Colors & Brush Size",
                board_cycle: "Cycle Board Mode",
                board_transparent: "Transparent",
                board_white: "Whiteboard",
                board_black: "Blackboard",
                spotlight: "Cursor Spotlight",
                undo: "Undo",
                redo: "Redo",
                hide_ink: "Hide / Show Ink",
                clear_all: "Clear Screen",
                screenshot: "Screenshot",
                ghost_mode: "Ghost Mode",
                emergency_quit: "Emergency Quit",
                flip_orient: "Flip Vertical / Horizontal",
                collapse: "Collapse",
                expand: "Expand Toolbar",
                settings: "Settings",
                drag_hint: "Drag to move",
                tray_tooltip: "ZenPen — Minimal Screen Annotation",
                tray_show_toolbar: "Show Toolbar",
                tray_hide_toolbar: "Hide Toolbar (Ghost Mode)",
                tray_cursor_mode: "Cursor Mode (Esc)",
                tray_hide_ink: "Hide Ink",
                tray_show_ink: "Show Ink",
                tray_clear: "Clear All Ink",
                tray_settings: "Settings & Hotkeys...",
                tray_lang_vi: "Ngôn ngữ: Tiếng Việt",
                tray_lang_en: "Language: English",
                tray_open_screenshots: "Open Screenshots Folder",
                tray_exit: "Exit ZenPen",
                toast_saved_copied: "Saved PNG & copied to clipboard!",
                toast_saved_only: "Screenshot saved!",
                toast_cleared: "Cleared (Ctrl+Z to undo)",
                toast_ghost_on: "Ghost Mode: toolbar hidden",
                toast_ink_hidden: "Ink hidden",
                toast_ink_shown: "Ink visible",
                toast_whiteboard: "Whiteboard",
                toast_blackboard: "Blackboard",
                toast_transparent: "Transparent overlay",
                settings_title: "ZenPen Settings",
                settings_lang: "Language:",
                settings_fading_sec: "Fading ink duration (s):",
                settings_hl_opacity: "Highlighter opacity (%):",
                settings_spot_radius: "Spotlight radius (px):",
                settings_spot_color: "Spotlight color:",
                settings_orient: "Orientation:",
                settings_orient_vert: "Vertical",
                settings_orient_horiz: "Horizontal",
                settings_auto_copy: "Auto-copy screenshot to Clipboard",
                settings_hotkeys: "Global hotkeys (click to rebind):",
                settings_press_key: "Press keys...",
                settings_reset: "Reset",
                settings_save: "Save",
                settings_close: "Close",
                settings_conflict: "(!) conflict",
                size_label: "Size",
                text_hint: "Enter to commit • Esc cancel",
                snip_hint: "Drag region • Enter full screen • Esc cancel",
            },
        }
    }

    pub fn action_label(self, action: HotkeyAction) -> &'static str {
        match action {
            HotkeyAction::Cursor => self.tool_cursor,
            HotkeyAction::Pen => self.tool_pen,
            HotkeyAction::Highlighter => self.tool_highlighter,
            HotkeyAction::Eraser => self.tool_eraser,
            HotkeyAction::Shape => self.tool_shape,
            HotkeyAction::Text => self.tool_text,
            HotkeyAction::FadingInk => self.tool_fading,
            HotkeyAction::BoardCycle => self.board_cycle,
            HotkeyAction::Spotlight => self.spotlight,
            HotkeyAction::Undo => self.undo,
            HotkeyAction::Redo => self.redo,
            HotkeyAction::HideInk => self.hide_ink,
            HotkeyAction::Clear => self.clear_all,
            HotkeyAction::Screenshot => self.screenshot,
            HotkeyAction::GhostMode => self.ghost_mode,
            HotkeyAction::EmergencyQuit => self.emergency_quit,
        }
    }
}
