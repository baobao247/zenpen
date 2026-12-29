use crate::win32::wide_null;
use std::io::Cursor;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr;
use tiny_skia::{Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_SZ,
};

const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_VALUE_NAME: &str = "ZenPen";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Renders the ZenPen vector pen-nib badge at `size × size`.
pub fn render_app_icon_pixmap(size: u32) -> Pixmap {
    let mut pm = Pixmap::new(size, size).expect("icon pixmap");
    let scale = size as f32 / 32.0;
    let tf = Transform::from_scale(scale, scale);

    // Sleek dark squircle-circle background + vivid cyan border.
    let mut bg = PathBuilder::new();
    bg.push_circle(16.0, 16.0, 14.5);
    if let Some(p) = bg.finish() {
        let mut paint = Paint::default();
        paint.set_color(Color::from_rgba8(15, 20, 30, 255));
        paint.anti_alias = true;
        pm.fill_path(&p, &paint, FillRule::Winding, tf, None);

        let mut border = Paint::default();
        border.set_color(Color::from_rgba8(56, 189, 248, 255));
        border.anti_alias = true;
        let st = Stroke {
            width: 2.0,
            ..Stroke::default()
        };
        pm.stroke_path(&p, &border, &st, tf, None);
    }

    // Crisp white pen silhouette.
    let mut pen = PathBuilder::new();
    pen.move_to(20.5, 8.2);
    pen.line_to(24.2, 11.9);
    pen.line_to(13.0, 23.1);
    pen.line_to(7.8, 24.2);
    pen.line_to(8.9, 19.0);
    pen.close();
    if let Some(p) = pen.finish() {
        let mut paint = Paint::default();
        paint.set_color(Color::from_rgba8(248, 250, 252, 255));
        paint.anti_alias = true;
        let st = Stroke {
            width: 2.0,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        pm.stroke_path(&p, &paint, &st, tf, None);
    }

    // Luminous ink dot accent.
    let mut dot = PathBuilder::new();
    dot.push_circle(21.6, 22.0, 2.6);
    if let Some(p) = dot.finish() {
        let mut paint = Paint::default();
        paint.set_color(Color::from_rgba8(56, 189, 248, 255));
        paint.anti_alias = true;
        pm.fill_path(&p, &paint, FillRule::Winding, tf, None);
    }
    pm
}

fn encode_pixmap_png(pm: &Pixmap) -> Result<Vec<u8>, String> {
    let mut buf = Vec::new();
    {
        let mut enc = png::Encoder::new(Cursor::new(&mut buf), pm.width(), pm.height());
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().map_err(|e| e.to_string())?;
        // Un-premultiply RGBA for standard PNG.
        let mut unpre = pm.data().to_vec();
        for px in unpre.as_chunks_mut::<4>().0.iter_mut() {
            let a = px[3] as u32;
            if a > 0 && a < 255 {
                px[0] = ((px[0] as u32 * 255) / a).min(255) as u8;
                px[1] = ((px[1] as u32 * 255) / a).min(255) as u8;
                px[2] = ((px[2] as u32 * 255) / a).min(255) as u8;
            }
        }
        writer.write_image_data(&unpre).map_err(|e| e.to_string())?;
    }
    Ok(buf)
}

/// Writes a valid multi-resolution PNG-compressed Windows `.ico` file (16, 32, 48, 256 px).
pub fn write_ico_file(path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let sizes: [u32; 4] = [16, 32, 48, 256];
    let mut entries: Vec<(u32, Vec<u8>)> = Vec::with_capacity(sizes.len());
    for sz in sizes {
        let pm = render_app_icon_pixmap(sz);
        entries.push((sz, encode_pixmap_png(&pm)?));
    }

    let count = entries.len() as u16;
    let mut out = Vec::new();
    // ICONDIR header
    out.extend_from_slice(&0u16.to_le_bytes()); // reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // type = icon
    out.extend_from_slice(&count.to_le_bytes());

    let mut offset = 6u32 + (entries.len() as u32) * 16;
    for (sz, data) in &entries {
        let b = if *sz >= 256 { 0u8 } else { *sz as u8 };
        out.push(b); // width
        out.push(b); // height
        out.push(0); // color count
        out.push(0); // reserved
        out.extend_from_slice(&1u16.to_le_bytes()); // planes
        out.extend_from_slice(&32u16.to_le_bytes()); // bit count
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += data.len() as u32;
    }
    for (_, data) in &entries {
        out.extend_from_slice(data);
    }

    std::fs::write(path, out).map_err(|e| e.to_string())
}

pub fn default_ico_path() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            // If running from target\release\, place assets alongside repo root when present.
            if let Some(target_dir) = dir.parent() {
                if target_dir.file_name().is_some_and(|n| n == "target") {
                    if let Some(repo) = target_dir.parent() {
                        return repo.join("assets").join("zenpen.ico");
                    }
                }
            }
            return dir.join("assets").join("zenpen.ico");
        }
    }
    PathBuf::from("assets").join("zenpen.ico")
}

fn create_single_lnk(lnk_path: &Path, target_exe: &Path, ico_path: &Path) -> Result<(), String> {
    let lnk = lnk_path.to_string_lossy().replace('\'', "''");
    let exe = target_exe.to_string_lossy().replace('\'', "''");
    let work = target_exe
        .parent()
        .map(|p| p.to_string_lossy().replace('\'', "''"))
        .unwrap_or_default();
    let ico = ico_path.to_string_lossy().replace('\'', "''");

    let script = format!(
        "$ws = New-Object -ComObject WScript.Shell; \
         $s = $ws.CreateShortcut('{lnk}'); \
         $s.TargetPath = '{exe}'; \
         $s.WorkingDirectory = '{work}'; \
         $s.IconLocation = '{ico},0'; \
         $s.Description = 'ZenPen - Minimal Screen Annotation'; \
         $s.Save()"
    );
    let status = Command::new("powershell.exe")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("shortcut creation failed: {status}"))
    }
}

/// Generates `assets/zenpen.ico` and creates both Desktop and Start Menu shortcuts.
pub fn create_desktop_and_start_menu_shortcuts() -> Result<(PathBuf, PathBuf), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let ico = default_ico_path();
    write_ico_file(&ico)?;

    let userprofile = std::env::var("USERPROFILE").map_err(|_| "USERPROFILE unset")?;
    let appdata = std::env::var("APPDATA").map_err(|_| "APPDATA unset")?;

    let desktop_lnk = PathBuf::from(userprofile).join("Desktop").join("ZenPen.lnk");
    let start_lnk = PathBuf::from(appdata)
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
        .join("ZenPen.lnk");

    create_single_lnk(&desktop_lnk, &exe, &ico)?;
    if let Some(parent) = start_lnk.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    create_single_lnk(&start_lnk, &exe, &ico)?;
    Ok((desktop_lnk, start_lnk))
}

/// Reads whether ZenPen is configured to start with Windows in `HKCU\...\Run`.
pub fn is_windows_startup_enabled() -> bool {
    unsafe {
        let mut hkey: HKEY = ptr::null_mut();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            wide_null(RUN_SUBKEY).as_ptr(),
            0,
            KEY_READ,
            &mut hkey,
        ) != 0
        {
            return false;
        }
        let mut val_type: u32 = 0;
        let mut size: u32 = 0;
        let rc = RegQueryValueExW(
            hkey,
            wide_null(RUN_VALUE_NAME).as_ptr(),
            ptr::null(),
            &mut val_type,
            ptr::null_mut(),
            &mut size,
        );
        RegCloseKey(hkey);
        rc == 0 && size > 0
    }
}

/// Safely enables or disables user-space Windows startup (no Admin required).
pub fn set_windows_startup(enabled: bool) -> Result<(), String> {
    unsafe {
        let mut hkey: HKEY = ptr::null_mut();
        let rc = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            wide_null(RUN_SUBKEY).as_ptr(),
            0,
            KEY_WRITE,
            &mut hkey,
        );
        if rc != 0 {
            return Err(format!("RegOpenKeyExW failed: {rc}"));
        }
        let result = if enabled {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let quoted = format!("\"{}\"", exe.to_string_lossy());
            let wide = wide_null(&quoted);
            let bytes = (wide.len() * 2) as u32;
            let s = RegSetValueExW(
                hkey,
                wide_null(RUN_VALUE_NAME).as_ptr(),
                0,
                REG_SZ,
                wide.as_ptr() as *const u8,
                bytes,
            );
            if s == 0 {
                Ok(())
            } else {
                Err(format!("RegSetValueExW failed: {s}"))
            }
        } else {
            let s = RegDeleteValueW(hkey, wide_null(RUN_VALUE_NAME).as_ptr());
            if s == 0 || s == 2 {
                Ok(())
            } else {
                Err(format!("RegDeleteValueW failed: {s}"))
            }
        };
        RegCloseKey(hkey);
        result
    }
}
