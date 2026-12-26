mod ai;
mod playback;
mod sources;
mod store;
mod wallpaper;

use playback::Mode;
use serde::Serialize;
use store::{Channel, ChannelView, EpisodeView, FetchReport, Query, Store};
use tauri::menu::{MenuBuilder, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

#[derive(Serialize)]
struct CreateResult {
    channel: Channel,
    report: FetchReport,
}

// ---------- 频道 ----------

#[tauri::command]
fn list_channels(store: State<Store>) -> Vec<ChannelView> {
    store.channel_views()
}

#[tauri::command]
fn get_active_channel(store: State<Store>) -> Option<Channel> {
    store.channel(&store.active_channel())
}

#[tauri::command]
fn active_episode(app: AppHandle) -> Option<EpisodeView> {
    playback::current_episode(&app)
}

#[tauri::command]
fn set_active_channel(app: AppHandle, id: String) -> Result<Option<EpisodeView>, String> {
    let has_images = {
        let store = app.state::<Store>();
        if store.channel(&id).is_none() {
            return Err("频道不存在".into());
        }
        store.set_active_channel(&id);
        !store.images(&id).is_empty()
    };
    // 空台不在切台时同步等待网络，交给前端显示"正在找图…"后异步补
    if !has_images {
        return Ok(None);
    }
    playback::switch_next(&app).map(Some)
}

#[tauri::command]
fn create_channel(app: AppHandle, description: String) -> Result<CreateResult, String> {
    if !ai::has_key() {
        return Err("先配置 AI Key".into());
    }
    let (name, query) = ai::build_query(&description)?;
    let channel = {
        let store = app.state::<Store>();
        store.create_channel(&name, &description, query)
    };
    let report = {
        let store = app.state::<Store>();
        match sources::fetch_for_channel(&store, &channel, 8) {
            Ok((added, skipped, note)) => FetchReport {
                added,
                skipped,
                message: if note.is_empty() {
                    format!("台建好了，先找了 {added} 张图")
                } else {
                    format!("台建好了，但找图时出了点问题：{note}")
                },
            },
            Err(e) => FetchReport {
                added: 0,
                skipped: 0,
                message: format!("台建好了，但找图失败：{e}"),
            },
        }
    };
    // 一张都没找到就别留下一个空频道（用户会以为坏了）：删掉并明确报错
    if report.added == 0 {
        let store = app.state::<Store>();
        let _ = store.delete_channel(&channel.id);
        return Err(format!("没找到合适的图，换个说法再试试（{}）", report.message));
    }
    Ok(CreateResult { channel, report })
}

#[tauri::command]
fn fetch_channel(app: AppHandle, id: String, want: usize) -> Result<FetchReport, String> {
    let (channel, store) = {
        let store = app.state::<Store>();
        let ch = store.channel(&id).ok_or_else(|| "频道不存在".to_string())?;
        (ch, store)
    };
    let want = want.clamp(1, 24);
    let (added, skipped, note) = sources::fetch_for_channel(&store, &channel, want)?;
    Ok(FetchReport {
        added,
        skipped,
        message: if note.is_empty() {
            format!("找到 {added} 张新图")
        } else {
            format!("找到 {added} 张新图（{note}）")
        },
    })
}

#[tauri::command]
fn delete_channel(app: AppHandle, id: String) -> Result<(), String> {
    let store = app.state::<Store>();
    store.delete_channel(&id)
}

#[tauri::command]
fn quit_app(app: AppHandle) {
    app.exit(0);
}

#[tauri::command]
fn import_local(app: AppHandle, id: String) -> Result<FetchReport, String> {
    let store = app.state::<Store>();
    let ch = store.channel(&id).ok_or_else(|| "频道不存在".to_string())?;
    let dir = store::channel_dir(&id);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut added = 0;
    for item in wallpaper::list_local_wallpapers() {
        if item.width < ch.query.min_width {
            continue;
        }
        let rec = store::ImageRec {
            id: format!("local-{:x}", hash_str(&item.path)),
            channel_id: id.clone(),
            path: item.path.clone(),
            width: item.width,
            height: item.height,
            source_url: format!("local:{}", item.path),
            author: "本地图库".into(),
            added_at: playback::now_secs(),
            played_at: 0,
            liked: 0,
            locked: false,
        };
        if store.add_image(rec) {
            added += 1;
        }
    }
    Ok(FetchReport {
        added,
        skipped: 0,
        message: format!("从本地导入了 {added} 张"),
    })
}

fn hash_str(s: &str) -> u64 {
    let mut h: u64 = 1469598103934665603;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    h
}

// ---------- 节目 / 反馈 ----------

#[tauri::command]
fn next_image(app: AppHandle) -> Result<EpisodeView, String> {
    playback::switch_next(&app)
}

#[tauri::command]
fn apply_episode(app: AppHandle) -> Result<EpisodeView, String> {
    playback::apply_current(&app)
}

#[tauri::command]
fn feedback(app: AppHandle, image_id: String, liked: i32) -> Result<(), String> {
    let store = app.state::<Store>();
    store.feedback(&image_id, liked.clamp(-1, 1));
    let _ = app.emit("catalog-changed", ());
    Ok(())
}

#[tauri::command]
fn lock_image(app: AppHandle, image_id: String, locked: bool) -> Result<(), String> {
    let store = app.state::<Store>();
    store.set_locked(&image_id, locked);
    let _ = app.emit("catalog-changed", ());
    Ok(())
}

// ---------- AI / 环境 ----------

#[tauri::command]
fn api_key_status() -> bool {
    ai::has_key()
}

#[tauri::command]
fn set_api_key(key: String) -> Result<(), String> {
    let k = key.trim().to_string();
    if k.is_empty() {
        return Err("Key 不能为空".into());
    }
    ai::validate_key(&k)?;
    ai::save_key(&k)?;
    Ok(())
}

#[tauri::command]
fn proxy_status() -> Option<String> {
    sources::system_proxy()
}

// ---------- 播放 ----------

#[tauri::command]
fn get_playback(app: AppHandle) -> playback::PlaybackState {
    playback::current(&app)
}

#[tauri::command]
fn set_playback(app: AppHandle, mode: Mode, interval_secs: u64) -> playback::PlaybackState {
    playback::apply_config(&app, mode, interval_secs)
}

#[tauri::command]
fn set_playback_paused(app: AppHandle, paused: bool) -> playback::PlaybackState {
    playback::set_paused(&app, paused)
}

#[tauri::command]
fn stop_playback(app: AppHandle) -> playback::PlaybackState {
    playback::stop(&app)
}

#[tauri::command]
fn restore_wallpaper(app: AppHandle) -> Result<(), String> {
    playback::stop(&app);
    wallpaper::restore_wallpaper()?;
    let _ = app.emit("wallpaper-changed", serde_json::json!({ "restored": true }));
    Ok(())
}

#[tauri::command]
fn get_desktop_state() -> wallpaper::DesktopState {
    wallpaper::current_state()
}

#[tauri::command]
fn list_local_wallpapers() -> Vec<wallpaper::WallpaperItem> {
    wallpaper::list_local_wallpapers()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let mut builder = tauri::Builder::default();

    #[cfg(desktop)]
    {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main(app);
        }));
    }

    builder
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .manage(store::Store::new())
        .manage(playback::init_state())
        .invoke_handler(tauri::generate_handler![
            list_channels,
            get_active_channel,
            active_episode,
            set_active_channel,
            create_channel,
            fetch_channel,
            delete_channel,
            quit_app,
            import_local,
            next_image,
            apply_episode,
            feedback,
            lock_image,
            api_key_status,
            set_api_key,
            proxy_status,
            get_playback,
            set_playback,
            set_playback_paused,
            stop_playback,
            restore_wallpaper,
            get_desktop_state,
            list_local_wallpapers
        ])
        .setup(|app| {
            let handle = app.handle().clone();

            if !playback::autostart_done() {
                #[cfg(desktop)]
                {
                    use tauri_plugin_autostart::ManagerExt;
                    let autolaunch = app.autolaunch();
                    if !autolaunch.is_enabled().unwrap_or(false) {
                        let _ = autolaunch.enable();
                    }
                }
                playback::mark_autostart_done();
            }

            let next_item = MenuItem::with_id(app, "next", "换一幅", true, None::<&str>)?;
            let toggle_item =
                MenuItem::with_id(app, "toggle", "暂停 / 继续播放", true, None::<&str>)?;
            let open_item = MenuItem::with_id(app, "open", "打开窗口", true, None::<&str>)?;
            let restore_item =
                MenuItem::with_id(app, "restore", "还原原来的壁纸", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
            let menu = MenuBuilder::new(app)
                .items(&[&open_item, &next_item, &toggle_item, &restore_item])
                .separator()
                .item(&quit_item)
                .build()?;

            let mut tray = TrayIconBuilder::new()
                .tooltip("壁纸电台")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "next" => {
                        if let Err(e) = playback::switch_next(app) {
                            eprintln!("[tray] next failed: {e}");
                        }
                    }
                    "toggle" => {
                        playback::toggle_paused(app);
                    }
                    "open" => show_main(app),
                    "restore" => {
                        playback::stop(app);
                        if let Err(e) = wallpaper::restore_wallpaper() {
                            eprintln!("[tray] restore failed: {e}");
                        } else {
                            show_main(app);
                        }
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main(tray.app_handle());
                    }
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;

            if std::env::args().any(|a| a == "--minimized") {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.hide();
                }
            }

            playback::start_worker(handle);
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" {
                    let _ = window.hide();
                    api.prevent_close();
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
