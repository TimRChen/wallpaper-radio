use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::wallpaper;

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Query {
    pub source: String, // "wallhaven" | "bing"
    pub keywords: String,
    pub ratios: Vec<String>,
    pub min_width: u32,
    pub sort: String,
}

impl Default for Query {
    fn default() -> Self {
        Self {
            source: "wallhaven".into(),
            keywords: String::new(),
            ratios: vec!["16x9".into(), "16x10".into(), "21x9".into()],
            min_width: 2560,
            sort: "random".into(),
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Channel {
    pub id: String,
    pub name: String,
    pub preset: bool,
    /// 用户建台时说的那句话（预置台为空）
    pub description: String,
    pub query: Query,
    pub created_at: i64,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct ImageRec {
    pub id: String,
    pub channel_id: String,
    pub path: String,
    pub width: u32,
    pub height: u32,
    pub source_url: String,
    pub author: String,
    pub added_at: i64,
    /// 0 = 没播过
    pub played_at: i64,
    /// 0 未表态 / 1 喜欢 / -1 不喜欢
    pub liked: i32,
    pub locked: bool,
}

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct Db {
    pub channels: Vec<Channel>,
    pub images: Vec<ImageRec>,
    pub active_channel: String,
    pub taste: HashMap<String, f64>,
}

#[derive(Serialize)]
pub struct ChannelView {
    pub id: String,
    pub name: String,
    pub preset: bool,
    pub count: usize,
    pub unplayed: usize,
}

#[derive(Serialize)]
pub struct FetchReport {
    pub added: usize,
    pub skipped: usize,
    pub message: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct EpisodeView {
    pub image_id: String,
    pub path: String,
    pub width: u32,
    pub height: u32,
    pub author: String,
    pub source_url: String,
    pub liked: i32,
    pub locked: bool,
    pub channel_id: String,
    pub channel_name: String,
}

pub struct Store {
    inner: Mutex<Db>,
}

fn db_file() -> PathBuf {
    wallpaper::app_data_dir().join("library.json")
}

pub fn channel_dir(channel_id: &str) -> PathBuf {
    wallpaper::home()
        .join("Pictures")
        .join("Wallpapers")
        .join(channel_id)
}

fn now() -> i64 {
    crate::playback::now_secs()
}

fn new_id(prefix: &str) -> String {
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{prefix}{t}")
}

pub fn presets() -> Vec<Channel> {
    let defs: [(&str, &str, &str); 7] = [
        ("每日一图", "", "bing"),
        ("山川", "mountain landscape sunrise", "wallhaven"),
        ("极简", "minimal abstract simple", "wallhaven"),
        ("夜色", "night city lights", "wallhaven"),
        ("星空", "starry sky galaxy milky way", "wallhaven"),
        ("城市", "cityscape architecture", "wallhaven"),
        ("抽象", "abstract art colorful", "wallhaven"),
    ];
    defs.iter()
        .enumerate()
        .map(|(i, (name, kw, source))| {
            let mut q = Query::default();
            q.keywords = kw.to_string();
            q.source = source.to_string();
            Channel {
                id: format!("preset-{i}"),
                name: name.to_string(),
                preset: true,
                description: String::new(),
                query: q,
                created_at: now(),
            }
        })
        .collect()
}

impl Store {
    pub fn new() -> Self {
        let mut db = fs::read_to_string(db_file())
            .ok()
            .and_then(|raw| serde_json::from_str::<Db>(raw.trim_start_matches('\u{feff}')).ok())
            .unwrap_or_default();
        if db.channels.is_empty() {
            db.channels = presets();
            db.active_channel = db.channels.first().map(|c| c.id.clone()).unwrap_or_default();
        }
        if db.active_channel.is_empty() {
            db.active_channel = db.channels.first().map(|c| c.id.clone()).unwrap_or_default();
        }
        let store = Store {
            inner: Mutex::new(db),
        };
        store.save();
        store
    }

    fn save(&self) {
        if let Ok(db) = self.inner.lock() {
            let _ = fs::create_dir_all(wallpaper::app_data_dir());
            if let Ok(txt) = serde_json::to_string_pretty(&*db) {
                let _ = fs::write(db_file(), txt);
            }
        }
    }

    pub fn channels(&self) -> Vec<Channel> {
        self.inner.lock().unwrap().channels.clone()
    }

    pub fn channel_views(&self) -> Vec<ChannelView> {
        let db = self.inner.lock().unwrap();
        db.channels
            .iter()
            .map(|c| {
                let imgs: Vec<&ImageRec> = db.images.iter().filter(|i| i.channel_id == c.id).collect();
                ChannelView {
                    id: c.id.clone(),
                    name: c.name.clone(),
                    preset: c.preset,
                    count: imgs.len(),
                    unplayed: imgs.iter().filter(|i| i.played_at == 0).count(),
                }
            })
            .collect()
    }

    pub fn channel(&self, id: &str) -> Option<Channel> {
        self.inner
            .lock()
            .unwrap()
            .channels
            .iter()
            .find(|c| c.id == id)
            .cloned()
    }

    pub fn active_channel(&self) -> String {
        self.inner.lock().unwrap().active_channel.clone()
    }

    pub fn set_active_channel(&self, id: &str) {
        {
            let mut db = self.inner.lock().unwrap();
            db.active_channel = id.to_string();
        }
        self.save();
    }

    pub fn create_channel(&self, name: &str, description: &str, query: Query) -> Channel {
        let ch = Channel {
            id: new_id("ch"),
            name: name.to_string(),
            preset: false,
            description: description.to_string(),
            query,
            created_at: now(),
        };
        {
            let mut db = self.inner.lock().unwrap();
            db.channels.push(ch.clone());
            db.active_channel = ch.id.clone();
        }
        let _ = fs::create_dir_all(channel_dir(&ch.id));
        self.save();
        ch
    }

    pub fn delete_channel(&self, id: &str) -> Result<(), String> {
        let mut db = self.inner.lock().unwrap();
        let before = db.channels.len();
        db.channels.retain(|c| c.id != id);
        if db.channels.len() == before {
            return Err("频道不存在".into());
        }
        db.images.retain(|i| i.channel_id != id);
        if db.active_channel == id {
            db.active_channel = db.channels.first().map(|c| c.id.clone()).unwrap_or_default();
        }
        drop(db);
        self.save();
        Ok(())
    }

    pub fn images(&self, channel_id: &str) -> Vec<ImageRec> {
        self.inner
            .lock()
            .unwrap()
            .images
            .iter()
            .filter(|i| i.channel_id == channel_id)
            .cloned()
            .collect()
    }

    pub fn image(&self, id: &str) -> Option<ImageRec> {
        self.inner
            .lock()
            .unwrap()
            .images
            .iter()
            .find(|i| i.id == id)
            .cloned()
    }

    /// 返回 true 表示是新的；按 source_url 去重
    pub fn add_image(&self, img: ImageRec) -> bool {
        let mut db = self.inner.lock().unwrap();
        if db
            .images
            .iter()
            .any(|i| i.source_url == img.source_url && i.channel_id == img.channel_id)
        {
            return false;
        }
        db.images.push(img);
        drop(db);
        self.save();
        true
    }

    pub fn has_source_url(&self, channel_id: &str, url: &str) -> bool {
        self.inner
            .lock()
            .unwrap()
            .images
            .iter()
            .any(|i| i.channel_id == channel_id && i.source_url == url)
    }

    pub fn feedback(&self, image_id: &str, liked: i32) {
        {
            let mut db = self.inner.lock().unwrap();
            for img in db.images.iter_mut() {
                if img.id == image_id {
                    img.liked = liked;
                    if liked == -1 {
                        img.played_at = now();
                    }
                    break;
                }
            }
        }
        self.save();
    }

    pub fn set_locked(&self, image_id: &str, locked: bool) {
        {
            let mut db = self.inner.lock().unwrap();
            for img in db.images.iter_mut() {
                if img.id == image_id {
                    img.locked = locked;
                    break;
                }
            }
        }
        self.save();
    }

    pub fn mark_played(&self, image_id: &str) {
        {
            let mut db = self.inner.lock().unwrap();
            for img in db.images.iter_mut() {
                if img.id == image_id {
                    img.played_at = now();
                    break;
                }
            }
        }
        self.save();
    }

    /// 今天这期：没播过的优先、喜欢的略微优先、不喜欢的永不出现；
    /// 全都播过就取最久没播的（循环）。
    pub fn pick_episode(&self, channel_id: &str) -> Option<ImageRec> {
        let db = self.inner.lock().unwrap();
        let mut pool: Vec<&ImageRec> = db
            .images
            .iter()
            .filter(|i| i.channel_id == channel_id && i.liked >= 0 && Path::new(&i.path).is_file())
            .collect();
        if pool.is_empty() {
            return None;
        }
        pool.sort_by(|a, b| {
            let key = |i: &ImageRec| {
                let fresh = if i.played_at == 0 { 1 } else { 0 };
                let liked = if i.liked == 1 { 1 } else { 0 };
                let locked = if i.locked { 1 } else { 0 };
                (fresh, liked, locked, -i.played_at, -i.added_at)
            };
            key(b).cmp(&key(a))
        });
        pool.first().map(|i| (*i).clone())
    }

    /// 手动"换一幅"：从当前这期往后取下一张（不重复刚看过的）
    pub fn pick_next(&self, channel_id: &str, current_id: &str) -> Option<ImageRec> {
        let db = self.inner.lock().unwrap();
        let mut pool: Vec<&ImageRec> = db
            .images
            .iter()
            .filter(|i| i.channel_id == channel_id && i.liked >= 0 && Path::new(&i.path).is_file())
            .collect();
        if pool.is_empty() {
            return None;
        }
        pool.sort_by(|a, b| {
            let key = |i: &ImageRec| {
                let fresh = if i.played_at == 0 { 1 } else { 0 };
                (fresh, -i.played_at, -i.added_at)
            };
            key(b).cmp(&key(a))
        });
        pool.retain(|i| i.id != current_id);
        if pool.is_empty() {
            return db.images.iter().find(|i| i.id == current_id).cloned();
        }
        Some(pool[0].clone())
    }

    pub fn episode_for_channel(&self, channel_id: &str) -> Option<ImageRec> {
        self.pick_episode(channel_id)
    }

    pub fn active_episode(&self) -> Option<ImageRec> {
        let ch = self.active_channel();
        self.pick_episode(&ch)
    }

    pub fn image_by_path(&self, channel_id: &str, path: &str) -> Option<ImageRec> {
        if path.is_empty() {
            return None;
        }
        self.inner
            .lock()
            .unwrap()
            .images
            .iter()
            .find(|i| i.channel_id == channel_id && i.path.eq_ignore_ascii_case(path))
            .cloned()
    }

    pub fn view(&self, img: &ImageRec) -> EpisodeView {
        let name = self
            .channel(&img.channel_id)
            .map(|c| c.name)
            .unwrap_or_default();
        EpisodeView {
            image_id: img.id.clone(),
            path: img.path.clone(),
            width: img.width,
            height: img.height,
            author: img.author.clone(),
            source_url: img.source_url.clone(),
            liked: img.liked,
            locked: img.locked,
            channel_id: img.channel_id.clone(),
            channel_name: name,
        }
    }
}
