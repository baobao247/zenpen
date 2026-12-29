use crate::config::{
    AppConfig, HotkeyAction, HotkeySpec, Language, Strings, ToolbarOrientation, MOD_ALT_FLAG,
    MOD_CTRL_FLAG, MOD_SHIFT_FLAG,
};
use crate::state::SPOTLIGHT_PRESETS;
use crate::win32::{app, register_window_class, wide_null};
use std::ptr;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{CreateFontW, DeleteObject, HFONT};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VK_CONTROL, VK_ESCAPE, VK_MENU, VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetSystemMetrics, GetWindowTextLengthW,
    GetWindowTextW, SendMessageW, SetForegroundWindow, SetWindowTextW, ShowWindow, BM_GETCHECK,
    BM_SETCHECK, BS_AUTOCHECKBOX, BS_PUSHBUTTON, CB_ADDSTRING, CB_GETCURSEL, CB_SETCURSEL,
    CBS_DROPDOWNLIST, ES_AUTOHSCROLL, SM_CXSCREEN, SM_CYSCREEN, SW_SHOW, WM_CLOSE, WM_COMMAND,
    WM_KEYDOWN, WM_SETFONT, WM_SYSKEYDOWN, WS_BORDER, WS_CAPTION, WS_CHILD, WS_SYSMENU,
    WS_TABSTOP, WS_VISIBLE,
};

const SETTINGS_CLASS: &str = "ZenPen_SettingsWnd";

const ID_LANG_COMBO: usize = 2001;
const ID_ORIENT_COMBO: usize = 2002;
const ID_FADING_EDIT: usize = 2003;
const ID_HL_OPACITY_EDIT: usize = 2004;
const ID_SPOT_RAD_EDIT: usize = 2005;
const ID_SPOT_COLOR_COMBO: usize = 2006;
const ID_AUTO_COPY_CHK: usize = 2007;
const ID_RESET_BTN: usize = 2010;
const ID_SAVE_BTN: usize = 2011;
const ID_CLOSE_BTN: usize = 2012;
const ID_HOTKEY_BASE: usize = 2100; // 2100..2116

const BST_CHECKED: usize = 1;

pub struct SettingsWindow {
    pub hwnd: HWND,
    font: HFONT,
    lang_combo: HWND,
    orient_combo: HWND,
    fading_edit: HWND,
    hl_edit: HWND,
    spot_rad_edit: HWND,
    spot_color_combo: HWND,
    auto_copy_chk: HWND,
    hk_buttons: Vec<(HotkeyAction, HWND)>,
    pending_hotkeys: crate::config::HotkeyMap,
    capturing_action: Option<HotkeyAction>,
    lang: Language,
}

unsafe extern "system" fn settings_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_COMMAND => {
            let id = wparam & 0xFFFF;
            app::with_app(|a| a.on_settings_command(id));
            return 0;
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let vk = wparam as u32;
            let mut captured = false;
            app::with_app(|a| {
                captured = a.on_settings_key(vk);
            });
            if captured {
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

#[allow(clippy::too_many_arguments)]
fn create_child(
    class: &str,
    text: &str,
    style: u32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    parent: HWND,
    id: usize,
    font: HFONT,
) -> HWND {
    unsafe {
        let hinst = GetModuleHandleW(ptr::null());
        let hwnd = CreateWindowExW(
            0,
            wide_null(class).as_ptr(),
            wide_null(text).as_ptr(),
            WS_CHILD | WS_VISIBLE | style,
            x,
            y,
            w,
            h,
            parent,
            id as _,
            hinst,
            ptr::null(),
        );
        if !hwnd.is_null() && !font.is_null() {
            SendMessageW(hwnd, WM_SETFONT, font as WPARAM, 1);
        }
        hwnd
    }
}

fn read_text(hwnd: HWND) -> String {
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (len + 1) as usize];
        let got = GetWindowTextW(hwnd, buf.as_mut_ptr(), len + 1);
        String::from_utf16_lossy(&buf[..got.max(0) as usize])
    }
}

impl SettingsWindow {
    pub fn open(
        cfg: &AppConfig,
        conflicts: &[HotkeyAction],
        dpi_scale: f32,
    ) -> Result<Self, &'static str> {
        register_window_class(SETTINGS_CLASS, Some(settings_proc))
            .map_err(|_| "register settings class failed")?;
        let st = Strings::for_lang(cfg.language);
        let s = dpi_scale.max(1.0);
        let win_w = (580.0 * s).round() as i32;
        let win_h = (610.0 * s).round() as i32;
        let (sx, sy) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
        let wx = ((sx - win_w) / 2).max(0);
        let wy = ((sy - win_h) / 2).max(0);

        let hinst = unsafe { GetModuleHandleW(ptr::null()) };
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                wide_null(SETTINGS_CLASS).as_ptr(),
                wide_null(st.settings_title).as_ptr(),
                WS_CAPTION | WS_SYSMENU,
                wx,
                wy,
                win_w,
                win_h,
                ptr::null_mut(),
                ptr::null_mut(),
                hinst,
                ptr::null(),
            )
        };
        if hwnd.is_null() {
            return Err("CreateWindowExW settings failed");
        }

        let font = unsafe {
            CreateFontW(
                -((13.5 * s).round() as i32),
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                1,
                0,
                0,
                5,
                0,
                wide_null("Segoe UI").as_ptr(),
            )
        };

        let sc = |v: f32| (v * s).round() as i32;
        let lx = sc(18.0);
        let ix = sc(210.0);
        let iw = sc(160.0);
        let mut y = sc(16.0);
        let rh = sc(28.0);

        // Language
        create_child("STATIC", st.settings_lang, 0, lx, y + sc(4.0), sc(180.0), sc(22.0), hwnd, 0, font);
        let lang_combo = create_child(
            "COMBOBOX",
            "",
            CBS_DROPDOWNLIST as u32 | WS_TABSTOP,
            ix,
            y,
            iw,
            sc(100.0),
            hwnd,
            ID_LANG_COMBO,
            font,
        );
        unsafe {
            SendMessageW(lang_combo, CB_ADDSTRING, 0, wide_null("Tiếng Việt").as_ptr() as LPARAM);
            SendMessageW(lang_combo, CB_ADDSTRING, 0, wide_null("English").as_ptr() as LPARAM);
            SendMessageW(
                lang_combo,
                CB_SETCURSEL,
                if cfg.language == Language::Vi { 0 } else { 1 },
                0,
            );
        }
        y += rh;

        // Orientation
        create_child("STATIC", st.settings_orient, 0, lx, y + sc(4.0), sc(180.0), sc(22.0), hwnd, 0, font);
        let orient_combo = create_child(
            "COMBOBOX",
            "",
            CBS_DROPDOWNLIST as u32 | WS_TABSTOP,
            ix,
            y,
            iw,
            sc(100.0),
            hwnd,
            ID_ORIENT_COMBO,
            font,
        );
        unsafe {
            SendMessageW(
                orient_combo,
                CB_ADDSTRING,
                0,
                wide_null(st.settings_orient_vert).as_ptr() as LPARAM,
            );
            SendMessageW(
                orient_combo,
                CB_ADDSTRING,
                0,
                wide_null(st.settings_orient_horiz).as_ptr() as LPARAM,
            );
            SendMessageW(
                orient_combo,
                CB_SETCURSEL,
                if cfg.orientation == ToolbarOrientation::Vertical {
                    0
                } else {
                    1
                },
                0,
            );
        }
        y += rh;

        // Fading ink duration
        create_child("STATIC", st.settings_fading_sec, 0, lx, y + sc(4.0), sc(185.0), sc(22.0), hwnd, 0, font);
        let fading_edit = create_child(
            "EDIT",
            &format!("{:.1}", cfg.fading_duration_secs),
            WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL as u32,
            ix,
            y,
            sc(80.0),
            sc(22.0),
            hwnd,
            ID_FADING_EDIT,
            font,
        );
        y += rh;

        // Highlighter opacity
        create_child("STATIC", st.settings_hl_opacity, 0, lx, y + sc(4.0), sc(185.0), sc(22.0), hwnd, 0, font);
        let hl_edit = create_child(
            "EDIT",
            &format!("{:.0}", cfg.highlighter_opacity * 100.0),
            WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL as u32,
            ix,
            y,
            sc(80.0),
            sc(22.0),
            hwnd,
            ID_HL_OPACITY_EDIT,
            font,
        );
        y += rh;

        // Spotlight radius + color
        create_child("STATIC", st.settings_spot_radius, 0, lx, y + sc(4.0), sc(185.0), sc(22.0), hwnd, 0, font);
        let spot_rad_edit = create_child(
            "EDIT",
            &format!("{:.0}", cfg.spotlight_radius),
            WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL as u32,
            ix,
            y,
            sc(80.0),
            sc(22.0),
            hwnd,
            ID_SPOT_RAD_EDIT,
            font,
        );
        let spot_color_combo = create_child(
            "COMBOBOX",
            "",
            CBS_DROPDOWNLIST as u32 | WS_TABSTOP,
            ix + sc(96.0),
            y,
            sc(120.0),
            sc(120.0),
            hwnd,
            ID_SPOT_COLOR_COMBO,
            font,
        );
        let cur_spot_idx = SPOTLIGHT_PRESETS
            .iter()
            .position(|p| p[0] == cfg.spotlight_color[0] && p[1] == cfg.spotlight_color[1])
            .unwrap_or(0);
        unsafe {
            for label in &["Vàng / Yellow", "Xanh / Sky", "Hồng / Rose", "Lục / Mint"] {
                SendMessageW(
                    spot_color_combo,
                    CB_ADDSTRING,
                    0,
                    wide_null(label).as_ptr() as LPARAM,
                );
            }
            SendMessageW(spot_color_combo, CB_SETCURSEL, cur_spot_idx, 0);
        }
        y += rh;

        // Auto-copy checkbox
        let auto_copy_chk = create_child(
            "BUTTON",
            st.settings_auto_copy,
            BS_AUTOCHECKBOX as u32 | WS_TABSTOP,
            lx,
            y + sc(2.0),
            sc(360.0),
            sc(22.0),
            hwnd,
            ID_AUTO_COPY_CHK,
            font,
        );
        unsafe {
            SendMessageW(
                auto_copy_chk,
                BM_SETCHECK,
                if cfg.auto_copy_clipboard {
                    BST_CHECKED
                } else {
                    0
                },
                0,
            );
        }
        y += sc(32.0);

        // Hotkeys section header
        create_child(
            "STATIC",
            st.settings_hotkeys,
            0,
            lx,
            y,
            sc(420.0),
            sc(20.0),
            hwnd,
            0,
            font,
        );
        y += sc(24.0);

        let mut hk_buttons = Vec::with_capacity(HotkeyAction::ALL.len());
        let col_w = sc(265.0);
        for (idx, action) in HotkeyAction::ALL.iter().enumerate() {
            let col = idx % 2;
            let row = idx / 2;
            let bx = lx + (col as i32) * (col_w + sc(10.0));
            let by = y + (row as i32) * sc(32.0);
            let label = st.action_label(*action);
            create_child("STATIC", label, 0, bx, by + sc(4.0), sc(142.0), sc(20.0), hwnd, 0, font);
            let spec = action.get(&cfg.hotkeys);
            let mut btext = spec.format();
            if conflicts.contains(action) {
                btext.push(' ');
                btext.push_str(st.settings_conflict);
            }
            let btn = create_child(
                "BUTTON",
                &btext,
                BS_PUSHBUTTON as u32 | WS_TABSTOP,
                bx + sc(144.0),
                by,
                sc(114.0),
                sc(25.0),
                hwnd,
                ID_HOTKEY_BASE + idx,
                font,
            );
            hk_buttons.push((*action, btn));
        }

        let btn_y = y + sc(8.0 * 32.0 + 18.0);
        create_child(
            "BUTTON",
            st.settings_reset,
            BS_PUSHBUTTON as u32 | WS_TABSTOP,
            lx,
            btn_y,
            sc(110.0),
            sc(30.0),
            hwnd,
            ID_RESET_BTN,
            font,
        );
        create_child(
            "BUTTON",
            st.settings_save,
            BS_PUSHBUTTON as u32 | WS_TABSTOP,
            win_w - sc(250.0),
            btn_y,
            sc(104.0),
            sc(30.0),
            hwnd,
            ID_SAVE_BTN,
            font,
        );
        create_child(
            "BUTTON",
            st.settings_close,
            BS_PUSHBUTTON as u32 | WS_TABSTOP,
            win_w - sc(136.0),
            btn_y,
            sc(104.0),
            sc(30.0),
            hwnd,
            ID_CLOSE_BTN,
            font,
        );

        unsafe {
            ShowWindow(hwnd, SW_SHOW);
            SetForegroundWindow(hwnd);
        }

        Ok(Self {
            hwnd,
            font,
            lang_combo,
            orient_combo,
            fading_edit,
            hl_edit,
            spot_rad_edit,
            spot_color_combo,
            auto_copy_chk,
            hk_buttons,
            pending_hotkeys: cfg.hotkeys.clone(),
            capturing_action: None,
            lang: cfg.language,
        })
    }

    pub fn handle_command(&mut self, id: usize) -> SettingsEvent {
        if id == ID_CLOSE_BTN {
            return SettingsEvent::Close;
        }
        if id == ID_RESET_BTN {
            self.pending_hotkeys = crate::config::HotkeyMap::default();
            self.capturing_action = None;
            self.refresh_hotkey_labels(&[]);
            return SettingsEvent::None;
        }
        if id == ID_SAVE_BTN {
            return SettingsEvent::Save;
        }
        if (ID_HOTKEY_BASE..ID_HOTKEY_BASE + HotkeyAction::ALL.len()).contains(&id) {
            let idx = id - ID_HOTKEY_BASE;
            let action = HotkeyAction::ALL[idx];
            self.capturing_action = Some(action);
            self.refresh_hotkey_labels(&[]);
            return SettingsEvent::None;
        }
        SettingsEvent::None
    }

    pub fn handle_key(&mut self, vk: u32) -> bool {
        let Some(action) = self.capturing_action else {
            return false;
        };
        if vk == VK_ESCAPE as u32 {
            self.capturing_action = None;
            self.refresh_hotkey_labels(&[]);
            return true;
        }
        // Ignore pure modifier presses.
        if vk == VK_CONTROL as u32 || vk == VK_SHIFT as u32 || vk == VK_MENU as u32 {
            return true;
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
        // Require at least one modifier so normal typing is never hijacked.
        if mods == 0 {
            return true;
        }
        action.set(&mut self.pending_hotkeys, HotkeySpec::new(mods, vk));
        self.capturing_action = None;
        self.refresh_hotkey_labels(&[]);
        true
    }

    pub fn refresh_hotkey_labels(&self, conflicts: &[HotkeyAction]) {
        let st = Strings::for_lang(self.lang);
        for &(action, btn) in &self.hk_buttons {
            let txt = if self.capturing_action == Some(action) {
                st.settings_press_key.to_string()
            } else {
                let mut s = action.get(&self.pending_hotkeys).format();
                if conflicts.contains(&action) {
                    s.push(' ');
                    s.push_str(st.settings_conflict);
                }
                s
            };
            unsafe {
                SetWindowTextW(btn, wide_null(&txt).as_ptr());
            }
        }
    }

    pub fn read_into_config(&self, cfg: &mut AppConfig) {
        unsafe {
            let lang_sel = SendMessageW(self.lang_combo, CB_GETCURSEL, 0, 0);
            cfg.language = if lang_sel == 1 {
                Language::En
            } else {
                Language::Vi
            };
            let orient_sel = SendMessageW(self.orient_combo, CB_GETCURSEL, 0, 0);
            cfg.orientation = if orient_sel == 1 {
                ToolbarOrientation::Horizontal
            } else {
                ToolbarOrientation::Vertical
            };
            if let Ok(v) = read_text(self.fading_edit).trim().parse::<f32>() {
                cfg.fading_duration_secs = v;
            }
            if let Ok(v) = read_text(self.hl_edit).trim().parse::<f32>() {
                cfg.highlighter_opacity = v / 100.0;
            }
            if let Ok(v) = read_text(self.spot_rad_edit).trim().parse::<f32>() {
                cfg.spotlight_radius = v;
            }
            let sc_idx = SendMessageW(self.spot_color_combo, CB_GETCURSEL, 0, 0) as usize;
            if let Some(c) = SPOTLIGHT_PRESETS.get(sc_idx) {
                cfg.spotlight_color = *c;
            }
            cfg.auto_copy_clipboard =
                SendMessageW(self.auto_copy_chk, BM_GETCHECK, 0, 0) as usize == BST_CHECKED;
        }
        cfg.hotkeys = self.pending_hotkeys.clone();
        cfg.sanitize();
    }
}

pub enum SettingsEvent {
    None,
    Save,
    Close,
}

impl Drop for SettingsWindow {
    fn drop(&mut self) {
        unsafe {
            if !self.hwnd.is_null() {
                DestroyWindow(self.hwnd);
            }
            if !self.font.is_null() {
                DeleteObject(self.font);
            }
        }
    }
}
