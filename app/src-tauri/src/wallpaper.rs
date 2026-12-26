use serde::Serialize;
use std::collections::HashSet;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;
use windows::Win32::UI::WindowsAndMessaging::{
    SystemParametersInfoW, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SPI_SETDESKWALLPAPER,
};

#[derive(Serialize, Clone)]
pub struct WallpaperItem {
    pub path: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Serialize, Clone, Default)]
pub struct DesktopState {
    pub wallpaper: String,
    pub style: String,
    pub tile: String,
    pub has_backup: bool,
}

pub fn home() -> PathBuf {
    PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default())
}

pub fn app_data_dir() -> PathBuf {
    let appdata = std::env::var("APPDATA").unwrap_or_default();
    Path::new(&appdata).join("WallpaperRadio")
}

fn backup_file() -> PathBuf {
    app_data_dir().join("original-wallpaper.json")
}

fn read_head(path: &Path, limit: u64) -> Option<Vec<u8>> {
    let f = fs::File::open(path).ok()?;
    let mut buf = Vec::with_capacity(limit as usize);
    f.take(limit).read_to_end(&mut buf).ok()?;
    Some(buf)
}

fn jpeg_size(buf: &[u8]) -> Option<(u32, u32)> {
    let mut i = 2usize;
    while i + 9 < buf.len() {
        if buf[i] != 0xFF {
            i += 1;
            continue;
        }
        let m = buf[i + 1];
        if m == 0xD8 || m == 0x01 || (0xD0..=0xD7).contains(&m) {
            i += 2;
            continue;
        }
        let len = ((buf[i + 2] as usize) << 8) | buf[i + 3] as usize;
        let is_sof = matches!(m, 0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF);
        if is_sof && i + 9 < buf.len() {
            let h = ((buf[i + 5] as u32) << 8) | buf[i + 6] as u32;
            let w = ((buf[i + 7] as u32) << 8) | buf[i + 8] as u32;
            return Some((w, h));
        }
        if len < 2 {
            i += 2;
        } else {
            i += 2 + len;
        }
    }
    None
}

pub fn image_size(path: &Path) -> Option<(u32, u32)> {
    let buf = read_head(path, 256 * 1024)?;
    if buf.len() < 24 {
        return None;
    }
    if buf[0] == 0xFF && buf[1] == 0xD8 {
        return jpeg_size(&buf);
    }
    if &buf[1..4] == b"PNG" {
        let w = u32::from_be_bytes([buf[16], buf[17], buf[18], buf[19]]);
        let h = u32::from_be_bytes([buf[20], buf[21], buf[22], buf[23]]);
        return Some((w, h));
    }
    if &buf[0..2] == b"BM" {
        let w = u32::from_le_bytes([buf[18], buf[19], buf[20], buf[21]]);
        let h = u32::from_le_bytes([buf[22], buf[23], buf[24], buf[25]]);
        return Some((w, h));
    }
    None
}

fn scan_dir(dir: &Path, seen: &mut HashSet<String>, out: &mut Vec<WallpaperItem>) {
    let rd = match fs::read_dir(dir) {
        Ok(rd) => rd,
        Err(_) => return,
    };
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir() {
            scan_dir(&p, seen, out);
            continue;
        }
        let ext = p
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "bmp") {
            continue;
        }
        let canonical = p.to_string_lossy().to_lowercase();
        if !seen.insert(canonical) {
            continue;
        }
        if let Some((w, h)) = image_size(&p) {
            if w == 0 || h == 0 {
                continue;
            }
            out.push(WallpaperItem {
                path: p.to_string_lossy().into_owned(),
                name: p
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                width: w,
                height: h,
            });
        }
    }
}

pub fn list_local_wallpapers() -> Vec<WallpaperItem> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    scan_dir(
        &home().join("Pictures").join("Saved Pictures"),
        &mut seen,
        &mut out,
    );
    scan_dir(
        &home().join("Pictures").join("Wallpapers"),
        &mut seen,
        &mut out,
    );
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

fn reg_get(name: &str) -> String {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey("Control Panel\\Desktop")
        .ok()
        .and_then(|k| k.get_value::<String, _>(name).ok())
        .unwrap_or_default()
}

fn reg_get_at(key: &str, name: &str) -> String {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(key)
        .ok()
        .and_then(|k| k.get_value::<String, _>(name).ok())
        .unwrap_or_default()
}

fn reg_set(name: &str, value: &str) -> Result<(), String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu
        .create_subkey("Control Panel\\Desktop")
        .map_err(|e| e.to_string())?;
    key.set_value(name, &value).map_err(|e| e.to_string())
}

pub fn current_state() -> DesktopState {
    DesktopState {
        wallpaper: reg_get("WallPaper"),
        style: reg_get("WallpaperStyle"),
        tile: reg_get("TileWallpaper"),
        has_backup: backup_file().exists(),
    }
}

fn apply_wallpaper_raw(path: &str) -> Result<(), String> {
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        SystemParametersInfoW(
            SPI_SETDESKWALLPAPER,
            0,
            Some(wide.as_ptr() as *mut _),
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn apply_wallpaper(path: &str) -> Result<(), String> {
    let p = Path::new(path);
    if !p.is_file() {
        return Err(format!("文件不存在：{path}"));
    }
    match image_size(p) {
        Some((w, h)) if w > 0 && h > 0 => {}
        _ => return Err("这不是一张能识别的图片（jpg/png/bmp）".into()),
    }
    apply_wallpaper_raw(path)?;
    let written = reg_get("WallPaper");
    if !written.eq_ignore_ascii_case(path) {
        return Err(format!("系统没有接受这个壁纸（当前为：{written}）"));
    }
    Ok(())
}

/// 备份原始壁纸：
/// 1) `WallPaper` 常指向 `...\Themes\TranscodedWallpaper`（系统缓存，会被覆盖），所以必须复制字节
/// 2) 真实原图优先从 Explorer\Wallpapers\BackgroundHistoryPath0 取
fn write_backup_once() -> Result<(), String> {
    if backup_file().exists() {
        return Ok(());
    }
    let state = current_state();
    if state.wallpaper.is_empty() {
        return Err("读不到当前系统壁纸，已中止（不会覆盖你的设置）".into());
    }
    let mut source = reg_get_at(
        "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Wallpapers",
        "BackgroundHistoryPath0",
    );
    if source.is_empty() || !Path::new(&source).is_file() {
        source = state.wallpaper.clone();
    }
    if source.is_empty() || !Path::new(&source).is_file() {
        return Err("读不到当前壁纸文件，已中止".into());
    }

    let needs_copy = source.to_ascii_lowercase().contains("\\themes\\");
    let final_path = if needs_copy {
        fs::create_dir_all(app_data_dir()).map_err(|e| e.to_string())?;
        let ext = Path::new(&source)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("jpg")
            .to_string();
        let dst = app_data_dir().join(format!("original-wallpaper.{ext}"));
        fs::copy(&source, &dst).map_err(|e| format!("复制原始壁纸失败：{e}"))?;
        dst.to_string_lossy().into_owned()
    } else {
        source
    };

    let payload = serde_json::json!({
        "wallpaper": final_path,
        "style": state.style,
        "tile": state.tile,
        "backgroundType": reg_get_at(
            "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Wallpapers",
            "BackgroundType"
        ),
        "originalPathSeen": state.wallpaper,
        "savedAt": crate::playback::now_secs(),
    });
    fs::create_dir_all(app_data_dir()).map_err(|e| e.to_string())?;
    fs::write(backup_file(), payload.to_string()).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn set_wallpaper_checked(path: &str) -> Result<(), String> {
    let p = Path::new(path);
    if !p.is_file() {
        return Err(format!("文件不存在：{path}"));
    }
    if image_size(p).is_none() {
        return Err("这不是一张能识别的图片（jpg/png/bmp）".into());
    }
    write_backup_once()?;
    reg_set("WallpaperStyle", "10")?;
    reg_set("TileWallpaper", "0")?;
    apply_wallpaper(path)
}

pub fn restore_wallpaper() -> Result<(), String> {
    let raw = fs::read_to_string(backup_file())
        .map_err(|_| "还没有记录原始壁纸，无法还原".to_string())?;
    let raw = raw.trim_start_matches('\u{feff}');
    let v: serde_json::Value = serde_json::from_str(raw)
        .map_err(|e| format!("备份文件不是有效 JSON（可能损坏）：{e}"))?;
    let wallpaper = v
        .get("wallpaper")
        .or_else(|| v.get("original"))
        .and_then(|x| x.as_str())
        .unwrap_or_default()
        .to_string();
    if wallpaper.is_empty() {
        return Err("备份里没有壁纸路径".into());
    }
    if !Path::new(&wallpaper).is_file() {
        return Err(format!(
            "原始壁纸文件已不存在：{wallpaper}（原壁纸若指向系统缓存 TranscodedWallpaper，该备份已作废）"
        ));
    }
    let style = v.get("style").and_then(|x| x.as_str()).unwrap_or("10");
    let tile = v.get("tile").and_then(|x| x.as_str()).unwrap_or("0");
    reg_set("WallpaperStyle", style)?;
    reg_set("TileWallpaper", tile)?;
    apply_wallpaper(&wallpaper)
}
