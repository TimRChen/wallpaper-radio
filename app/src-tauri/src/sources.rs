use serde::Deserialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

use crate::store::{Channel, ImageRec, Query, Store};
use crate::wallpaper;

#[derive(Clone, Debug)]
pub struct Candidate {
    pub url: String,
    pub author: String,
    pub width: u32,
    pub height: u32,
}

pub fn system_proxy() -> Option<String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let k = hkcu
        .open_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings")
        .ok()?;
    let enabled: u32 = k.get_value("ProxyEnable").unwrap_or(0);
    if enabled == 0 {
        return None;
    }
    let server: String = k.get_value("ProxyServer").unwrap_or_default();
    if server.is_empty() {
        return None;
    }
    // 可能是 "host:port" 或 "http=host:port;https=host:port"
    let addr = if server.contains('=') {
        server
            .split(';')
            .find(|p| p.trim_start().starts_with("https="))
            .or_else(|| server.split(';').next())
            .map(|p| p.split('=').nth(1).unwrap_or(p))
            .unwrap_or(&server)
            .trim()
            .to_string()
    } else {
        server.trim().to_string()
    };
    Some(format!("http://{addr}"))
}

fn agent(proxy: Option<&str>) -> ureq::Agent {
    let mut b = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(30))
        .user_agent("WallpaperRadio/0.1 (personal)");
    if let Some(p) = proxy {
        if let Ok(px) = ureq::Proxy::new(p) {
            b = b.proxy(px);
        }
    }
    b.build()
}

fn get_json(agent: &ureq::Agent, url: &str) -> Result<serde_json::Value, String> {
    let resp = agent
        .get(url)
        .call()
        .map_err(|e| format!("请求失败 {url}：{e}"))?;
    resp.into_json::<serde_json::Value>()
        .map_err(|e| format!("返回不是 JSON：{e}"))
}

#[derive(Deserialize)]
struct WhResp {
    data: Vec<WhItem>,
}
#[derive(Deserialize)]
struct WhItem {
    path: String,
    resolution: String,
    url: String,
    uploader: Option<WhUploader>,
}
#[derive(Deserialize)]
struct WhUploader {
    username: Option<String>,
}

fn wh_url(keywords: &str, ratios: Option<&str>, atleast: Option<&str>, sort: &str, page: u32) -> String {
    let mut url = format!(
        "https://wallhaven.cc/api/v1/search?q={}&categories=100&purity=100&sorting={}&page={}",
        urlencode(keywords),
        if sort.is_empty() { "relevance" } else { sort },
        page
    );
    if let Some(r) = ratios {
        if !r.is_empty() {
            url.push_str(&format!("&ratios={r}"));
        }
    }
    if let Some(a) = atleast {
        if !a.is_empty() {
            url.push_str(&format!("&atleast={a}"));
        }
    }
    url
}

fn wh_search(proxy: &str, url: &str) -> Result<Vec<Candidate>, String> {
    let a = agent(Some(proxy));
    let v = get_json(&a, url)?;
    let parsed: WhResp =
        serde_json::from_value(v).map_err(|e| format!("解析 Wallhaven 结果失败：{e}"))?;
    Ok(parsed
        .data
        .into_iter()
        .map(|item| {
            let (w, h) = item
                .resolution
                .split_once('x')
                .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
                .unwrap_or((0, 0));
            Candidate {
                url: item.path,
                author: item
                    .uploader
                    .and_then(|u| u.username)
                    .unwrap_or_else(|| "Wallhaven".into()),
                width: w,
                height: h,
            }
        })
        .collect())
}

/// 宽松搜索：AI 给的关键词太窄（例如 "eye comfort green nature calm"）时，
/// 逐级放宽（去比例 → 只取前两个词 → 只取一个词且不限分辨率），
/// 最后仍由本地质量门槛把关，避免用户建出一个永远空着的频道。
pub fn wallhaven_search_lenient(q: &Query, page: u32) -> Result<Vec<Candidate>, String> {
    let proxy = system_proxy()
        .ok_or_else(|| "Wallhaven 需要代理，但没检测到系统代理（请先打开 Clash）".to_string())?;
    let ratios = if q.ratios.is_empty() {
        None
    } else {
        Some(q.ratios.join(","))
    };
    let atleast = format!("{}x1080", q.min_width.max(2560));
    let words: Vec<&str> = q.keywords.split_whitespace().collect();
    let two = words.iter().take(2).cloned().collect::<Vec<_>>().join(" ");
    let three = words.iter().take(3).cloned().collect::<Vec<_>>().join(" ");
    // 单词兜底：跳过抽象感受词，长词优先（更像 Wallhaven 标签）
    const STOP: [&str; 10] = [
        "eye", "comfort", "calm", "nice", "good", "pretty", "cool", "simple", "beautiful", "style",
    ];
    let mut singles: Vec<&str> = words
        .iter()
        .copied()
        .filter(|w| w.len() >= 4 && !STOP.contains(w))
        .collect();
    singles.sort_by(|a, b| b.len().cmp(&a.len()));
    let sort = if q.sort.is_empty() {
        "random".to_string()
    } else {
        q.sort.clone()
    };

    let mut attempts: Vec<(String, Option<String>, Option<String>, String)> = vec![
        (q.keywords.clone(), ratios.clone(), Some(atleast.clone()), sort.clone()),
        (q.keywords.clone(), None, Some(atleast.clone()), sort.clone()),
        (three, None, Some(atleast.clone()), sort.clone()),
        (two, None, Some(atleast.clone()), sort.clone()),
    ];
    for w in singles {
        attempts.push((w.to_string(), None, Some(atleast.clone()), "relevance".to_string()));
    }

    let mut any_ok = false;
    let mut last_err: Option<String> = None;
    for (kw, r, a, s) in attempts {
        if kw.trim().is_empty() {
            continue;
        }
        let url = wh_url(&kw, r.as_deref(), a.as_deref(), &s, page);
        match wh_search(&proxy, &url) {
            Ok(v) => {
                any_ok = true;
                if !v.is_empty() {
                    return Ok(v);
                }
            }
            Err(e) => last_err = Some(e),
        }
    }
    if any_ok {
        Ok(vec![])
    } else {
        Err(last_err.unwrap_or_else(|| "Wallhaven 请求失败".into()))
    }
}

pub fn wallhaven_search(q: &Query, page: u32) -> Result<Vec<Candidate>, String> {
    let proxy = system_proxy()
        .ok_or_else(|| "Wallhaven 需要代理，但没检测到系统代理（请先打开 Clash）".to_string())?;
    let ratios = if q.ratios.is_empty() {
        None
    } else {
        Some(q.ratios.join(","))
    };
    let atleast = format!("{}x1080", q.min_width.max(2560));
    let url = wh_url(
        &q.keywords,
        ratios.as_deref(),
        Some(&atleast),
        &q.sort,
        page,
    );
    wh_search(&proxy, &url)
}

#[derive(Deserialize)]
struct BingResp {
    images: Vec<BingItem>,
}
#[derive(Deserialize)]
struct BingItem {
    urlbase: String,
    #[serde(default)]
    title: String,
}

pub fn bing_daily(count: usize) -> Result<Vec<Candidate>, String> {
    // Bing 直连可用，不需要代理
    let a = agent(None);
    let url = format!(
        "https://www.bing.com/HPImageArchive.aspx?format=js&idx=0&n={}&mkt=zh-CN",
        count.clamp(1, 8)
    );
    let v = get_json(&a, &url)?;
    let parsed: BingResp = serde_json::from_value(v).map_err(|e| format!("解析 Bing 结果失败：{e}"))?;
    Ok(parsed
        .images
        .into_iter()
        .map(|item| Candidate {
            url: format!("https://www.bing.com{}_UHD.jpg", item.urlbase),
            author: if item.title.is_empty() {
                "Bing 每日一图".into()
            } else {
                item.title
            },
            width: 3840,
            height: 2160,
        })
        .collect())
}

fn urlencode(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

fn content_hash(bytes: &[u8]) -> u64 {
    let mut h: u64 = 1469598103934665603;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    h
}

fn ratio_ok(w: u32, h: u32, ratios: &[String]) -> bool {
    if w == 0 || h == 0 {
        return false;
    }
    let actual = w as f64 / h as f64;
    let targets: Vec<f64> = ratios
        .iter()
        .filter_map(|r| {
            let (a, b) = r.split_once('x')?;
            Some(a.parse::<f64>().ok()? / b.parse::<f64>().ok()?)
        })
        .collect();
    if targets.is_empty() {
        return true;
    }
    targets.iter().any(|t| (actual - t).abs() / t < 0.04)
}

pub fn fetch_for_channel(store: &Store, ch: &Channel, want: usize) -> Result<(usize, usize, String), String> {
    let dir = store::channel_dir(&ch.id);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let proxy = system_proxy();

    let mut candidates: Vec<Candidate> = Vec::new();
    let mut note = String::new();
    match ch.query.source.as_str() {
        "bing" => {
            candidates = bing_daily(8)?;
        }
        _ => {
            let page_count = if want > 24 { 2 } else { 1 };
            for page in 1..=page_count {
                match wallhaven_search_lenient(&ch.query, page) {
                    Ok(mut v) => candidates.append(&mut v),
                    Err(e) => {
                        if candidates.is_empty() {
                            return Err(e);
                        }
                        note = e;
                        break;
                    }
                }
            }
        }
    }

    let mut added = 0usize;
    let mut skipped = 0usize;
    // 第一轮严格按频道比例过滤；一张都留不下时，放宽到 1.25~2.45 再来一轮
    for strict in [true, false] {
        if added > 0 {
            break;
        }
        for c in candidates.clone() {
            if added >= want {
                break;
            }
            if store.has_source_url(&ch.id, &c.url) {
                skipped += 1;
                continue;
            }
            let bytes = match get_bytes(&c.url, proxy.as_deref(), ch.query.source == "bing") {
                Ok(b) => b,
                Err(_) => {
                    skipped += 1;
                    continue;
                }
            };
            let tmp = dir.join(format!(".tmp-{}", content_hash(&bytes)));
            if fs::write(&tmp, &bytes).is_err() {
                skipped += 1;
                continue;
            }
            let size = wallpaper::image_size(&tmp);
            let (w, h) = match size {
                Some((w, h)) => (w, h),
                None => {
                    let _ = fs::remove_file(&tmp);
                    skipped += 1;
                    continue;
                }
            };
            let too_big = w > 8000 || (w as u64) * (h as u64) > 40_000_000;
            let small = w < ch.query.min_width;
            let aspect = w as f64 / h.max(1) as f64;
            let ratio_ok_flag = if strict {
                ratio_ok(w, h, &ch.query.ratios)
            } else {
                aspect >= 1.25 && aspect <= 2.45
            };
            if too_big || small || !ratio_ok_flag {
                let _ = fs::remove_file(&tmp);
                skipped += 1;
                continue;
            }
            let hash = content_hash(&bytes);
            let ext = if c.url.to_ascii_lowercase().ends_with(".png") {
                "png"
            } else {
                "jpg"
            };
            let file = dir.join(format!("{}-{w}x{h}-{hash:016x}.{ext}", ch.id));
            if fs::rename(&tmp, &file).is_err() {
                let _ = fs::remove_file(&tmp);
                skipped += 1;
                continue;
            }
            let rec = ImageRec {
                id: format!("img{hash:016x}"),
                channel_id: ch.id.clone(),
                path: file.to_string_lossy().into_owned(),
                width: w,
                height: h,
                source_url: c.url.clone(),
                author: c.author.clone(),
                added_at: crate::playback::now_secs(),
                played_at: 0,
                liked: 0,
                locked: false,
            };
            if store.add_image(rec) {
                added += 1;
            } else {
                let _ = fs::remove_file(&file);
                skipped += 1;
            }
            std::thread::sleep(Duration::from_millis(120));
        }
    }
    Ok((added, skipped, note))
}

fn get_bytes(url: &str, proxy: Option<&str>, direct: bool) -> Result<Vec<u8>, String> {
    let a = agent(if direct { None } else { proxy });
    let resp = a.get(url).call().map_err(|e| format!("下载失败：{e}"))?;
    let mut buf = Vec::new();
    use std::io::Read;
    resp.into_reader()
        .take(40 * 1024 * 1024)
        .read_to_end(&mut buf)
        .map_err(|e| e.to_string())?;
    Ok(buf)
}

pub fn ensure_pool(store: &Store, ch: &Channel, target: usize, low: usize) -> Result<usize, String> {
    let have = store.images(&ch.id).len();
    if have >= low {
        return Ok(0);
    }
    let want = target.saturating_sub(have);
    let (added, _, _) = fetch_for_channel(store, ch, want)?;
    Ok(added)
}

use crate::store;
