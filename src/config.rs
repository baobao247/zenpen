use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

// Win32 virtual-key and modifier constants (mirrored here so core logic stays platform-independent).
pub const MOD_ALT_FLAG: u32 = 0x0001;
pub const MOD_CTRL_FLAG: u32 = 0x0002;
pub const MOD_SHIFT_FLAG: u32 = 0x0004;
pub const MOD_NOREPEAT_FLAG: u32 = 0x4000;

pub const ACCENT_PRESETS: [[u8; 3]; 8] = [
    [56, 189, 248],  // Sky
    [129, 140, 248], // Indigo
    [251, 113, 133], // Rose
    [52, 211, 153],  // Emerald
    [251, 191, 36],  // Amber
    [167, 139, 250], // Violet
    [249, 115, 22],  // Coral
    [45, 212, 191],  // Mint
];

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemePreset {
    #[default]
    Obsidian,
    Midnight,
    FrostedLight,
    Nordic,
    WarmStudio,
}

impl ThemePreset {
    pub const ALL: [ThemePreset; 5] = [
        Self::Obsidian,
        Self::Midnight,
        Self::FrostedLight,
        Self::Nordic,
        Self::WarmStudio,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Obsidian => "Obsidian",
            Self::Midnight => "Midnight",
            Self::FrostedLight => "Light Glass",
            Self::Nordic => "Nordic Slate",
            Self::WarmStudio => "Warm Studio",
        }
    }

    pub fn base_palette(self) -> ThemePalette {
        match self {
            Self::Obsidian => ThemePalette {
                bg: [18, 21, 28],
                surface: [28, 33, 44],
                panel: [22, 26, 35],
                text: [241, 245, 249],
                muted: [130, 145, 168],
                border: [255, 255, 255, 38],
                accent: [56, 189, 248],
                is_light: false,
                toolbar_alpha: 238,
            },
            Self::Midnight => ThemePalette {
                bg: [9, 11, 16],
                surface: [18, 21, 30],
                panel: [13, 16, 23],
                text: [248, 250, 252],
                muted: [120, 134, 156],
                border: [255, 255, 255, 30],
                accent: [129, 140, 248],
                is_light: false,
                toolbar_alpha: 244,
            },
            Self::FrostedLight => ThemePalette {
                bg: [248, 250, 252],
                surface: [232, 238, 246],
                panel: [241, 245, 249],
                text: [15, 23, 42],
                muted: [94, 108, 130],
                border: [15, 23, 42, 34],
                accent: [2, 132, 199],
                is_light: true,
                toolbar_alpha: 236,
            },
            Self::Nordic => ThemePalette {
                bg: [30, 37, 48],
                surface: [41, 50, 65],
                panel: [35, 43, 56],
                text: [236, 242, 248],
                muted: [144, 162, 186],
                border: [216, 222, 233, 36],
                accent: [136, 192, 208],
                is_light: false,
                toolbar_alpha: 238,
            },
            Self::WarmStudio => ThemePalette {
                bg: [28, 25, 23],
                surface: [42, 37, 34],
                panel: [34, 30, 28],
                text: [250, 245, 240],
                muted: [168, 162, 158],
                border: [255, 244, 229, 34],
                accent: [245, 158, 11],
                is_light: false,
                toolbar_alpha: 238,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemePalette {
    pub bg: [u8; 3],
    pub surface: [u8; 3],
    pub panel: [u8; 3],
    pub text: [u8; 3],
    pub muted: [u8; 3],
    pub border: [u8; 4],
    pub accent: [u8; 3],
    pub is_light: bool,
    pub toolbar_alpha: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SpotlightStyle {
    #[default]
    Halo,
    StageDim,
    Magnifier,
}

impl SpotlightStyle {
    pub fn next(self) -> Self {
        match self {
            Self::Halo => Self::StageDim,
            Self::StageDim => Self::Magnifier,
            Self::Magnifier => Self::Halo,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum FadeStyle {
    #[default]
    HeadToTail,
    Uniform,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum LaserStyle {
    #[default]
    NeonGlow,
    CrispBeam,
    CometTaper,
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
    pub theme: ThemePreset,
    pub custom_accent: Option<[u8; 3]>,
    pub toolbar_opacity: f32,
    pub toolbar_scale: f32,
    pub spotlight_style: SpotlightStyle,
    pub magnifier_zoom: f32,
    pub countdown_minutes: u32,
    pub fading_duration_secs: f32,
    pub laser_style: LaserStyle,
    pub laser_width_scale: f32,
    pub highlighter_opacity: f32,
    pub spotlight_radius: f32,
    pub spotlight_color: [u8; 4],
    pub shape_rounded_rect: bool,
    pub auto_fade_mode: bool,
    pub fade_style: FadeStyle,
    pub auto_fade_hold_secs: f32,
    pub auto_fade_duration_secs: f32,
    pub natural_pen_physics: bool,
    pub text_bold_default: bool,
    pub text_pill_default: bool,
    pub launch_at_startup: bool,
    pub screenshot_dir: String,
    pub auto_copy_clipboard: bool,
    pub screenshot_save_file: bool,
    pub screenshot_include_ink: bool,
    pub screenshot_delay_secs: u32,
    pub hotkeys: HotkeyMap,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            language: Language::Vi,
            orientation: ToolbarOrientation::Vertical,
            compact_mode: false,
            toolbar_x: -1,
            toolbar_y: -1,
            theme: ThemePreset::Obsidian,
            custom_accent: None,
            toolbar_opacity: 0.95,
            toolbar_scale: 1.0,
            spotlight_style: SpotlightStyle::Halo,
            magnifier_zoom: 2.2,
            countdown_minutes: 5,
            fading_duration_secs: 2.0,
            laser_style: LaserStyle::NeonGlow,
            laser_width_scale: 1.0,
            highlighter_opacity: 0.32,
            spotlight_radius: 34.0,
            spotlight_color: [250, 204, 21, 112],
            shape_rounded_rect: true,
            auto_fade_mode: false,
            fade_style: FadeStyle::HeadToTail,
            auto_fade_hold_secs: 1.4,
            auto_fade_duration_secs: 1.8,
            natural_pen_physics: true,
            text_bold_default: true,
            text_pill_default: true,
            launch_at_startup: false,
            screenshot_dir: default_screenshot_dir().to_string_lossy().into_owned(),
            auto_copy_clipboard: true,
            screenshot_save_file: true,
            screenshot_include_ink: true,
            screenshot_delay_secs: 0,
            hotkeys: HotkeyMap::default(),
        }
    }
}

impl AppConfig {
    pub fn sanitize(&mut self) {
        if !self.fading_duration_secs.is_finite() {
            self.fading_duration_secs = 2.0;
        }
        self.fading_duration_secs = self.fading_duration_secs.clamp(0.8, 10.0);

        if !self.laser_width_scale.is_finite() {
            self.laser_width_scale = 1.0;
        }
        self.laser_width_scale = self.laser_width_scale.clamp(0.6, 2.2);

        if !self.highlighter_opacity.is_finite() {
            self.highlighter_opacity = 0.32;
        }
        self.highlighter_opacity = self.highlighter_opacity.clamp(0.15, 0.70);

        if !self.spotlight_radius.is_finite() {
            self.spotlight_radius = 34.0;
        }
        self.spotlight_radius = self.spotlight_radius.clamp(16.0, 64.0);

        if !self.toolbar_opacity.is_finite() {
            self.toolbar_opacity = 0.95;
        }
        self.toolbar_opacity = self.toolbar_opacity.clamp(0.68, 1.0);

        if !self.toolbar_scale.is_finite() {
            self.toolbar_scale = 1.0;
        }
        self.toolbar_scale = self.toolbar_scale.clamp(0.85, 1.25);

        if !self.magnifier_zoom.is_finite() {
            self.magnifier_zoom = 2.2;
        }
        self.magnifier_zoom = self.magnifier_zoom.clamp(1.5, 4.0);
        self.countdown_minutes = self.countdown_minutes.clamp(1, 60);

        if !self.auto_fade_hold_secs.is_finite() {
            self.auto_fade_hold_secs = 1.4;
        }
        self.auto_fade_hold_secs = self.auto_fade_hold_secs.clamp(0.4, 8.0);

        if !self.auto_fade_duration_secs.is_finite() {
            self.auto_fade_duration_secs = 1.8;
        }
        self.auto_fade_duration_secs = self.auto_fade_duration_secs.clamp(0.6, 4.0);

        self.screenshot_delay_secs = match self.screenshot_delay_secs {
            2 | 3 | 5 => self.screenshot_delay_secs,
            _ => 0,
        };

        if self.screenshot_dir.trim().is_empty() {
            self.screenshot_dir = default_screenshot_dir().to_string_lossy().into_owned();
        }
    }

    pub fn resolved_theme(&self) -> ThemePalette {
        let mut p = self.theme.base_palette();
        if let Some(acc) = self.custom_accent {
            p.accent = acc;
        }
        p.toolbar_alpha = (self.toolbar_opacity.clamp(0.68, 1.0) * 255.0).round() as u8;
        p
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
    pub tool_step_stamp: &'static str,
    pub shape_fill: &'static str,
    pub shape_outline: &'static str,
    pub shape_dashed: &'static str,
    pub shape_solid: &'static str,
    pub chip_fade: &'static str,
    pub step_reset: &'static str,
    pub color_palette: &'static str,
    pub board_cycle: &'static str,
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
    pub toast_copied_only: &'static str,
    pub toast_delay_fmt: &'static str,
    pub toast_cleared: &'static str,
    pub toast_ghost_on: &'static str,
    pub toast_ink_hidden: &'static str,
    pub toast_ink_shown: &'static str,
    pub toast_whiteboard: &'static str,
    pub toast_blackboard: &'static str,
    pub toast_transparent: &'static str,
    pub toast_spot_halo: &'static str,
    pub toast_spot_stage: &'static str,
    pub toast_spot_mag: &'static str,
    pub toast_fade_on: &'static str,
    pub toast_fade_off: &'static str,
    pub toast_mode_fade: &'static str,
    pub toast_welcome: &'static str,
    pub toast_timer_up: &'static str,
    pub toast_page_fmt: &'static str,
    pub toast_shortcuts_ok: &'static str,
    pub toast_shortcuts_err: &'static str,
    pub toast_step_reset: &'static str,
    pub tray_timer_toggle: &'static str,
    pub tray_timer_reset: &'static str,
    pub tray_page_next: &'static str,
    pub tray_auto_fade: &'static str,
    pub settings_title: &'static str,
    pub tab_appearance: &'static str,
    pub tab_tools: &'static str,
    pub tab_hotkeys: &'static str,
    pub tab_system: &'static str,
    pub lbl_theme: &'static str,
    pub lbl_accent: &'static str,
    pub lbl_accent_auto: &'static str,
    pub lbl_toolbar_opacity: &'static str,
    pub lbl_toolbar_scale: &'static str,
    pub scale_sm: &'static str,
    pub scale_md: &'static str,
    pub scale_lg: &'static str,
    pub lbl_orientation: &'static str,
    pub orient_vert: &'static str,
    pub orient_horiz: &'static str,
    pub lbl_language: &'static str,
    pub lbl_spot_style: &'static str,
    pub spot_halo: &'static str,
    pub spot_stage: &'static str,
    pub spot_mag: &'static str,
    pub lbl_timer_min: &'static str,
    pub lbl_spot_radius: &'static str,
    pub lbl_spot_color: &'static str,
    pub lbl_fading_sec: &'static str,
    pub lbl_laser_style: &'static str,
    pub laser_neon: &'static str,
    pub laser_crisp: &'static str,
    pub laser_comet: &'static str,
    pub lbl_laser_width: &'static str,
    pub lbl_hl_opacity: &'static str,
    pub lbl_rounded_rect: &'static str,
    pub lbl_auto_fade_mode: &'static str,
    pub lbl_auto_fade_hold: &'static str,
    pub lbl_auto_fade_dur: &'static str,
    pub lbl_fade_style: &'static str,
    pub fade_head_to_tail: &'static str,
    pub fade_uniform: &'static str,
    pub lbl_natural_pen: &'static str,
    pub lbl_text_pill_bold: &'static str,
    pub lbl_hotkeys_hint: &'static str,
    pub lbl_press_key: &'static str,
    pub lbl_reset_hotkeys: &'static str,
    pub lbl_conflict: &'static str,
    pub lbl_auto_copy: &'static str,
    pub lbl_save_png: &'static str,
    pub lbl_shot_include_ink: &'static str,
    pub lbl_shot_delay: &'static str,
    pub lbl_startup: &'static str,
    pub lbl_shortcuts: &'static str,
    pub btn_create_shortcuts: &'static str,
    pub lbl_shots_dir: &'static str,
    pub btn_browse_folder: &'static str,
    pub btn_open_folder: &'static str,
    pub lbl_reset_all: &'static str,
    pub btn_reset_all: &'static str,
    pub toast_reset_all: &'static str,
    pub quick_colors_hint: &'static str,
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
                tool_step_stamp: "Đánh số bước 1-2-3",
                shape_fill: "Phủ",
                shape_outline: "Viền",
                shape_dashed: "Đứt",
                shape_solid: "Liền",
                chip_fade: "Phai",
                step_reset: "Đặt 1",
                color_palette: "Màu, cỡ nét & hình",
                board_cycle: "Đổi nền Bảng",
                spotlight: "Vòng sáng (Chuột phải đổi kiểu)",
                undo: "Hoàn tác",
                redo: "Làm lại",
                hide_ink: "Ẩn / Hiện mực",
                clear_all: "Xóa sạch màn hình",
                screenshot: "Chụp màn hình",
                ghost_mode: "Chế độ ẩn thanh",
                emergency_quit: "Thoát khẩn cấp",
                flip_orient: "Xoay dọc / ngang",
                collapse: "Thu gọn",
                expand: "Mở thanh • Kéo để di chuyển",
                settings: "Cài đặt",
                drag_hint: "Kéo để di chuyển",
                tray_tooltip: "ZenPen betatest004 — Vẽ màn hình tối giản",
                tray_show_toolbar: "Hiện thanh công cụ",
                tray_hide_toolbar: "Ẩn thanh (Ghost Mode)",
                tray_cursor_mode: "Về chế độ Con trỏ (Esc)",
                tray_hide_ink: "Ẩn mực tạm thời",
                tray_show_ink: "Hiện lại mực",
                tray_clear: "Xóa sạch nét vẽ",
                tray_settings: "Cài đặt & Cá nhân hóa...",
                tray_lang_vi: "Ngôn ngữ: Tiếng Việt",
                tray_lang_en: "Language: English",
                tray_open_screenshots: "Mở thư mục ảnh chụp",
                tray_exit: "Thoát ZenPen",
                toast_saved_copied: "Đã lưu PNG & sao chép ảnh!",
                toast_saved_only: "Đã lưu ảnh chụp màn hình!",
                toast_copied_only: "Đã sao chép ảnh vào Clipboard!",
                toast_delay_fmt: "Chụp màn hình sau",
                toast_cleared: "Đã xóa màn hình (Ctrl+Z khôi phục)",
                toast_ghost_on: "Ghost Mode: đã ẩn thanh công cụ",
                toast_ink_hidden: "Đã ẩn mực tạm thời",
                toast_ink_shown: "Đã hiện lại mực",
                toast_whiteboard: "Bảng trắng",
                toast_blackboard: "Bảng đen",
                toast_transparent: "Nền trong suốt",
                toast_spot_halo: "Vòng sáng Halo (60fps VSync)",
                toast_spot_stage: "Màn tập trung Stage Dim",
                toast_spot_mag: "Kính lúp Magnifier (2.2×)",
                toast_fade_on: "Chế độ tự phai dần: BẬT (Ctrl+Shift+F)",
                toast_fade_off: "Chế độ tự phai dần: TẮT",
                toast_mode_fade: "Tự phai",
                toast_welcome: "ZenPen betatest004 sẵn sàng! Ctrl+1 vẽ • Ctrl+Shift+F phai mượt • Ctrl+6 laser",
                toast_timer_up: "Hết giờ thuyết trình!",
                toast_page_fmt: "Trang",
                toast_shortcuts_ok: "Đã tạo shortcut Desktop & Start Menu!",
                toast_shortcuts_err: "Không thể tạo shortcut",
                toast_step_reset: "Đã đặt lại số bước về 1",
                tray_timer_toggle: "Đồng hồ đếm ngược (Ctrl+Shift+T)",
                tray_timer_reset: "Đặt lại / Ẩn đồng hồ (Ctrl+Alt+Shift+T)",
                tray_page_next: "Chuyển trang vẽ (Ctrl+Alt+→)",
                tray_auto_fade: "Chế độ vẽ tự phai dần (Ctrl+Shift+F)",
                settings_title: "ZenPen — Cài đặt & Cá nhân hóa",
                tab_appearance: "Giao diện",
                tab_tools: "Công cụ",
                tab_hotkeys: "Phím tắt",
                tab_system: "Hệ thống",
                lbl_theme: "Chủ đề (Theme)",
                lbl_accent: "Màu nhấn cá nhân hóa",
                lbl_accent_auto: "Mặc định",
                lbl_toolbar_opacity: "Độ mờ thanh công cụ",
                lbl_toolbar_scale: "Kích thước thanh công cụ",
                scale_sm: "Nhỏ 90%",
                scale_md: "Vừa 100%",
                scale_lg: "Lớn 115%",
                lbl_orientation: "Hướng thanh",
                orient_vert: "Dọc",
                orient_horiz: "Ngang",
                lbl_language: "Ngôn ngữ",
                lbl_spot_style: "Kiểu vòng sáng chuột",
                spot_halo: "Halo Ring",
                spot_stage: "Tập trung",
                spot_mag: "Kính lúp 2.2×",
                lbl_timer_min: "Thời gian đồng hồ thuyết trình",
                lbl_spot_radius: "Bán kính vòng sáng",
                lbl_spot_color: "Màu vòng sáng",
                lbl_fading_sec: "Thời gian laser tự mờ",
                lbl_laser_style: "Kiểu tia Laser",
                laser_neon: "Neon Glow",
                laser_crisp: "Tia gọn",
                laser_comet: "Sao chổi",
                lbl_laser_width: "Độ dày tia Laser",
                lbl_hl_opacity: "Độ đậm dạ quang",
                lbl_rounded_rect: "Bo góc mềm cho hình chữ nhật",
                lbl_auto_fade_mode: "Tự phai mọi công cụ",
                lbl_auto_fade_hold: "Giữ nét trước khi phai",
                lbl_auto_fade_dur: "Thời gian tan mờ",
                lbl_fade_style: "Kiểu tự phai dần",
                fade_head_to_tail: "Đầu → cuối",
                fade_uniform: "Phai đều",
                lbl_natural_pen: "Nét theo tốc độ chuột",
                lbl_text_pill_bold: "Chữ đậm & thẻ Pill",
                lbl_hotkeys_hint: "Nhấp phím tắt để đổi • Esc hủy ghi",
                lbl_press_key: "Nhấn phím...",
                lbl_reset_hotkeys: "Khôi phục mặc định",
                lbl_conflict: "trùng",
                lbl_auto_copy: "Tự sao chép ảnh chụp vào Clipboard",
                lbl_save_png: "Tự lưu ảnh PNG vào thư mục",
                lbl_shot_include_ink: "Bao gồm nét vẽ ZenPen khi chụp",
                lbl_shot_delay: "Độ trễ trước khi chụp",
                lbl_startup: "Khởi động cùng Windows",
                lbl_shortcuts: "Lối tắt truy cập nhanh",
                btn_create_shortcuts: "Tạo shortcut Desktop & Start Menu",
                lbl_shots_dir: "Thư mục lưu ảnh chụp",
                btn_browse_folder: "Chọn...",
                btn_open_folder: "Mở",
                lbl_reset_all: "Khôi phục cài đặt gốc",
                btn_reset_all: "Đặt lại mặc định tối ưu",
                toast_reset_all: "Đã đặt lại toàn bộ cài đặt về mặc định tối ưu!",
                quick_colors_hint: "Mẹo: Alt+1..6 đổi nhanh 6 màu đầu",
                snip_hint: "Kéo chọn vùng (Shift vuông) • Enter toàn màn • C chỉ copy • Esc hủy",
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
                tool_step_stamp: "Step Number 1-2-3",
                shape_fill: "Fill",
                shape_outline: "Line",
                shape_dashed: "Dash",
                shape_solid: "Solid",
                chip_fade: "Fade",
                step_reset: "Reset 1",
                color_palette: "Colors, Size & Shapes",
                board_cycle: "Cycle Board Mode",
                spotlight: "Spotlight (Right-click style)",
                undo: "Undo",
                redo: "Redo",
                hide_ink: "Hide / Show Ink",
                clear_all: "Clear Screen",
                screenshot: "Screenshot",
                ghost_mode: "Ghost Mode",
                emergency_quit: "Emergency Quit",
                flip_orient: "Flip Vertical / Horizontal",
                collapse: "Collapse",
                expand: "Expand • Drag to move",
                settings: "Settings",
                drag_hint: "Drag to move",
                tray_tooltip: "ZenPen betatest004 — Minimal Screen Annotation",
                tray_show_toolbar: "Show Toolbar",
                tray_hide_toolbar: "Hide Toolbar (Ghost Mode)",
                tray_cursor_mode: "Cursor Mode (Esc)",
                tray_hide_ink: "Hide Ink",
                tray_show_ink: "Show Ink",
                tray_clear: "Clear All Ink",
                tray_settings: "Settings & Themes...",
                tray_lang_vi: "Ngôn ngữ: Tiếng Việt",
                tray_lang_en: "Language: English",
                tray_open_screenshots: "Open Screenshots Folder",
                tray_exit: "Exit ZenPen",
                toast_saved_copied: "Saved PNG & copied to clipboard!",
                toast_saved_only: "Screenshot saved!",
                toast_copied_only: "Copied screenshot to Clipboard!",
                toast_delay_fmt: "Capturing in",
                toast_cleared: "Cleared (Ctrl+Z to undo)",
                toast_ghost_on: "Ghost Mode: toolbar hidden",
                toast_ink_hidden: "Ink hidden",
                toast_ink_shown: "Ink visible",
                toast_whiteboard: "Whiteboard",
                toast_blackboard: "Blackboard",
                toast_transparent: "Transparent overlay",
                toast_spot_halo: "Spotlight Halo (60fps VSync)",
                toast_spot_stage: "Focus Stage Dim",
                toast_spot_mag: "Live Magnifier Loupe (2.2×)",
                toast_fade_on: "Auto-Fade Mode: ON (Ctrl+Shift+F)",
                toast_fade_off: "Auto-Fade Mode: OFF",
                toast_mode_fade: "Auto-Fade",
                toast_welcome: "ZenPen betatest004 ready! Ctrl+1 draw • Ctrl+Shift+F smooth fade • Ctrl+6 laser",
                toast_timer_up: "Time's up!",
                toast_page_fmt: "Page",
                toast_shortcuts_ok: "Created Desktop & Start Menu shortcuts!",
                toast_shortcuts_err: "Failed to create shortcuts",
                toast_step_reset: "Step counter reset to 1",
                tray_timer_toggle: "Countdown Timer (Ctrl+Shift+T)",
                tray_timer_reset: "Reset / Hide Timer (Ctrl+Alt+Shift+T)",
                tray_page_next: "Next Canvas Page (Ctrl+Alt+→)",
                tray_auto_fade: "Auto-Fade Mode (Ctrl+Shift+F)",
                settings_title: "ZenPen — Settings & Personalization",
                tab_appearance: "Appearance",
                tab_tools: "Tools",
                tab_hotkeys: "Hotkeys",
                tab_system: "System",
                lbl_theme: "Theme",
                lbl_accent: "Custom Accent Color",
                lbl_accent_auto: "Auto",
                lbl_toolbar_opacity: "Toolbar Opacity",
                lbl_toolbar_scale: "Toolbar Scale",
                scale_sm: "Small 90%",
                scale_md: "Default 100%",
                scale_lg: "Large 115%",
                lbl_orientation: "Orientation",
                orient_vert: "Vertical",
                orient_horiz: "Horizontal",
                lbl_language: "Language",
                lbl_spot_style: "Spotlight Style",
                spot_halo: "Halo Ring",
                spot_stage: "Stage Dim",
                spot_mag: "Magnifier",
                lbl_timer_min: "Presentation Timer Duration",
                lbl_spot_radius: "Spotlight Radius",
                lbl_spot_color: "Spotlight Color",
                lbl_fading_sec: "Laser Fade Duration",
                lbl_laser_style: "Laser Style",
                laser_neon: "Neon Glow",
                laser_crisp: "Crisp Beam",
                laser_comet: "Comet Tail",
                lbl_laser_width: "Laser Thickness",
                lbl_hl_opacity: "Highlighter Opacity",
                lbl_rounded_rect: "Rounded corners on rectangles",
                lbl_auto_fade_mode: "Auto-fade all tools",
                lbl_auto_fade_hold: "Hold before fade",
                lbl_auto_fade_dur: "Fade-Out Duration",
                lbl_fade_style: "Auto-Fade Style",
                fade_head_to_tail: "Head → Tail",
                fade_uniform: "Uniform",
                lbl_natural_pen: "Velocity pen physics",
                lbl_text_pill_bold: "Bold & pill text",
                lbl_hotkeys_hint: "Click a shortcut to rebind • Esc cancels",
                lbl_press_key: "Press keys...",
                lbl_reset_hotkeys: "Reset Defaults",
                lbl_conflict: "conflict",
                lbl_auto_copy: "Auto-copy screenshot to Clipboard",
                lbl_save_png: "Auto-save PNG file to folder",
                lbl_shot_include_ink: "Include ZenPen ink in screenshot",
                lbl_shot_delay: "Capture Delay",
                lbl_startup: "Launch ZenPen at Windows startup",
                lbl_shortcuts: "Quick Access Shortcuts",
                btn_create_shortcuts: "Create Desktop & Start Menu Shortcuts",
                lbl_shots_dir: "Screenshot Directory",
                btn_browse_folder: "Browse...",
                btn_open_folder: "Open",
                lbl_reset_all: "Restore Default Setup",
                btn_reset_all: "Reset Optimal Defaults",
                toast_reset_all: "Restored all settings to optimal defaults!",
                quick_colors_hint: "Tip: Alt+1..6 switches top 6 colors",
                snip_hint: "Drag region (Shift square) • Enter full • C copy-only • Esc cancel",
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
