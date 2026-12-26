use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};

use crate::store::{EpisodeView, Store};
use crate::wallpaper;

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Sequential,
    Random,
    Daily,
}

impl Default for Mode {
    fn default() -> Self {
        Mode::Daily
    }
}

impl Mode {
    pub fn label(&self) -> &'static str {
        match self {
            Mode::Sequential => "顺序轮播",
            Mode::Random => "随机轮播",
            Mode::Daily => "每日一张",
        }
    }
}

#[derive(Clone, Serialize)]
pub struct PlaybackState {
    pub mode: Mode,
    pub interval_secs: u64,
    pub paused: bool,
    pub running: bool,
    pub current_path: String,
    pub next_switch_at: i64,
    pub mode_label: String,
    pub interval_label: String,
}

#[derive(Clone, Serialize, Deserialize)]
struct Settings {
    mode: Mode,
    interval_secs: u64,
    paused: bool,
    running: bool,
    current_path: String,
    last_switch_ts: i64,
    last_day: String,
    autostart_done: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            mode: Mode::Daily,
            interval_secs: 7200,
            paused: false,
            running: true,
            current_path: String::new(),
            last_switch_ts: 0,
            last_day: String::new(),
            autostart_done: false,
        }
    }
}

pub struct PlaybackHandle {
    inner: Mutex<Settings>,
}

fn settings_file() -> std::path::PathBuf {
    wallpaper::app_data_dir().join("settings.json")
}

fn load_settings() -> Settings {
    std::fs::read_to_string(settings_file())
        .ok()
        .and_then(|raw| serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok())
        .unwrap_or_default()
}

fn save_settings(s: &Settings) {
    let _ = std::fs::create_dir_all(wallpaper::app_data_dir());
    if let Ok(txt) = serde_json::to_string_pretty(s) {
        let _ = std::fs::write(settings_file(), txt);
    }
}

pub fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn today_key() -> String {
    let st = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!("{:04}-{:02}-{:02}", st.wYear, st.wMonth, st.wDay)
}

fn fmt_interval(secs: u64) -> String {
    if secs % 3600 == 0 {
        format!("每 {} 小时", secs / 3600)
    } else if secs % 60 == 0 {
        format!("每 {} 分钟", secs / 60)
    } else {
        format!("每 {} 秒", secs)
    }
}

fn dto(s: &Settings) -> PlaybackState {
    let next_switch_at = if s.mode == Mode::Daily {
        0
    } else if s.running && !s.paused {
        s.last_switch_ts + s.interval_secs as i64
    } else {
        0
    };
    PlaybackState {
        mode: s.mode,
        interval_secs: s.interval_secs,
        paused: s.paused,
        running: s.running,
        current_path: s.current_path.clone(),
        next_switch_at,
        mode_label: s.mode.label().to_string(),
        interval_label: if s.mode == Mode::Daily {
            "每天第一次运行时换一期".to_string()
        } else {
            fmt_interval(s.interval_secs)
        },
    }
}

pub fn current(app: &AppHandle) -> PlaybackState {
    let handle = app.state::<PlaybackHandle>();
    let s = handle.inner.lock().unwrap();
    dto(&s)
}

pub fn current_episode(app: &AppHandle) -> Option<EpisodeView> {
    let store = app.state::<Store>();
    let handle = app.state::<PlaybackHandle>();
    let path = handle.inner.lock().unwrap().current_path.clone();
    let ch = store.active_channel();
    // 先按"桌面真正在显示的那张"对齐，避免 UI 和桌面不一致
    let desktop = wallpaper::current_state().wallpaper;
    if let Some(img) = store.image_by_path(&ch, &desktop) {
        return Some(store.view(&img));
    }
    if let Some(img) = store.image_by_path(&ch, &path) {
        if std::path::Path::new(&img.path).is_file() {
            return Some(store.view(&img));
        }
    }
    store.pick_episode(&ch).map(|i| store.view(&i))
}

pub fn ensure_episode(app: &AppHandle) -> Result<EpisodeView, String> {
    if let Some(ep) = current_episode(app) {
        let handle = app.state::<PlaybackHandle>();
        let mut s = handle.inner.lock().unwrap();
        if s.current_path.eq_ignore_ascii_case(&ep.path) && s.running && !s.paused {
            return Ok(ep);
        }
    }
    switch_next(app)
}

/// 换一幅：应用下一张到桌面并记录
pub fn switch_next(app: &AppHandle) -> Result<EpisodeView, String> {
    let store = app.state::<Store>();
    let ch_id = store.active_channel();
    let handle = app.state::<PlaybackHandle>();
    let cur_path = handle.inner.lock().unwrap().current_path.clone();
    let cur_id = store
        .image_by_path(&ch_id, &cur_path)
        .map(|i| i.id)
        .unwrap_or_default();
    let next = store
        .pick_next(&ch_id, &cur_id)
        .or_else(|| store.pick_episode(&ch_id))
        .ok_or_else(|| "这个台还没有图".to_string())?;
    wallpaper::set_wallpaper_checked(&next.path)?;
    store.mark_played(&next.id);
    {
        let mut s = handle.inner.lock().unwrap();
        s.current_path = next.path.clone();
        s.last_switch_ts = now_secs();
        s.last_day = today_key();
        save_settings(&s);
    }
    let view = store.view(&next);
    let _ = app.emit("episode-changed", view.clone());
    let _ = app.emit("playback-state", current(app));
    Ok(view)
}

/// 把当前这期重新铺到桌面（比如用户手动改了壁纸后）
pub fn apply_current(app: &AppHandle) -> Result<EpisodeView, String> {
    let store = app.state::<Store>();
    let ch = store.active_channel();
    let ep = current_episode(app).ok_or_else(|| "这个频道还没有图".to_string())?;
    let img = store
        .image_by_path(&ch, &ep.path)
        .ok_or_else(|| "节目信息失效".to_string())?;
    wallpaper::set_wallpaper_checked(&img.path)?;
    store.mark_played(&img.id);
    let handle = app.state::<PlaybackHandle>();
    {
        let mut s = handle.inner.lock().unwrap();
        s.current_path = img.path.clone();
        s.last_switch_ts = now_secs();
        s.last_day = today_key();
        save_settings(&s);
    }
    let view = store.view(&img);
    let _ = app.emit("episode-changed", view.clone());
    Ok(view)
}

fn tick(app: &AppHandle) {
    let handle = app.state::<PlaybackHandle>();
    let (running, paused, mode, interval, last_switch, last_day, current_path) = {
        let s = handle.inner.lock().unwrap();
        (
            s.running,
            s.paused,
            s.mode,
            s.interval_secs,
            s.last_switch_ts,
            s.last_day.clone(),
            s.current_path.clone(),
        )
    };
    if !running || paused {
        return;
    }
    let now = now_secs();
    let due = match mode {
        Mode::Daily => today_key() != last_day,
        _ => current_path.is_empty() || now - last_switch >= interval as i64,
    };
    if !due {
        return;
    }
    // 频道空了就先补货（Bing 源只保留最近几张，Wallhaven 多存一些）
    let store = app.state::<Store>();
    let ch_id = store.active_channel();
    if store.images(&ch_id).is_empty() {
        if let Some(ch) = store.channel(&ch_id) {
            let (target, low) = if ch.query.source == "bing" {
                (6, 2)
            } else {
                (18, 4)
            };
            if crate::sources::ensure_pool(&store, &ch, target, low).is_err() {
                // 进货失败就别每 15 秒重试，今天先算了
                let mut s = handle.inner.lock().unwrap();
                s.last_day = today_key();
                save_settings(&s);
                return;
            }
        }
    }
    if let Err(e) = switch_next(app) {
        eprintln!("[playback] 换一期失败: {e}");
        let mut s = handle.inner.lock().unwrap();
        s.last_switch_ts = now;
        save_settings(&s);
    }
}

pub fn start_worker(app: AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(4));
        loop {
            tick(&app);
            std::thread::sleep(std::time::Duration::from_secs(15));
        }
    });
}

pub fn init_state() -> PlaybackHandle {
    PlaybackHandle {
        inner: Mutex::new(load_settings()),
    }
}

pub fn apply_config(app: &AppHandle, mode: Mode, interval_secs: u64) -> PlaybackState {
    let handle = app.state::<PlaybackHandle>();
    let mut s = handle.inner.lock().unwrap();
    s.mode = mode;
    s.interval_secs = interval_secs.max(10);
    s.running = true;
    s.paused = false;
    s.last_day = String::new();
    s.last_switch_ts = 0;
    save_settings(&s);
    let dto = dto(&s);
    drop(s);
    let _ = app.emit("playback-state", dto.clone());
    dto
}

pub fn set_paused(app: &AppHandle, paused: bool) -> PlaybackState {
    let handle = app.state::<PlaybackHandle>();
    let mut s = handle.inner.lock().unwrap();
    s.paused = paused;
    if !paused {
        s.running = true;
        s.last_switch_ts = now_secs();
    }
    save_settings(&s);
    let dto = dto(&s);
    drop(s);
    let _ = app.emit("playback-state", dto.clone());
    dto
}

pub fn toggle_paused(app: &AppHandle) -> PlaybackState {
    let paused = {
        let handle = app.state::<PlaybackHandle>();
        let s = handle.inner.lock().unwrap();
        s.paused
    };
    set_paused(app, !paused)
}

pub fn stop(app: &AppHandle) -> PlaybackState {
    let handle = app.state::<PlaybackHandle>();
    let mut s = handle.inner.lock().unwrap();
    s.running = false;
    s.paused = false;
    save_settings(&s);
    let dto = dto(&s);
    drop(s);
    let _ = app.emit("playback-state", dto.clone());
    dto
}

pub fn mark_autostart_done() {
    let mut s = load_settings();
    s.autostart_done = true;
    save_settings(&s);
}

pub fn autostart_done() -> bool {
    load_settings().autostart_done
}
