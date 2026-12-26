use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use crate::store::Query;
use crate::wallpaper;

fn key_file() -> PathBuf {
    wallpaper::app_data_dir().join("apikey.txt")
}

pub fn load_key() -> Option<String> {
    fs::read_to_string(key_file())
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub fn save_key(key: &str) -> Result<(), String> {
    fs::create_dir_all(wallpaper::app_data_dir()).map_err(|e| e.to_string())?;
    fs::write(key_file(), key.trim()).map_err(|e| e.to_string())
}

pub fn has_key() -> bool {
    load_key().is_some()
}

fn direct_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(40))
        .user_agent("WallpaperRadio/0.1")
        .build()
}

fn chat(messages: serde_json::Value) -> Result<String, String> {
    let key = load_key().ok_or_else(|| "还没配置 AI Key".to_string())?;
    let payload = serde_json::json!({
        "model": "deepseek-chat",
        "messages": messages,
        "temperature": 0.3,
        "response_format": { "type": "json_object" },
    });
    let resp = direct_agent()
        .post("https://api.deepseek.com/chat/completions")
        .set("Authorization", &format!("Bearer {key}"))
        .set("Content-Type", "application/json")
        .send_json(payload)
        .map_err(|e| match e {
            ureq::Error::Status(code, _) => match code {
                401 => "AI Key 无效（401），请重新配置".to_string(),
                402 => "AI Key 余额不足（402）".to_string(),
                429 => "AI 请求太频繁（429），稍后再试".to_string(),
                _ => format!("AI 请求失败：HTTP {code}"),
            },
            other => format!("AI 请求失败：{other}"),
        })?;
    let v: serde_json::Value = resp
        .into_json()
        .map_err(|e| format!("AI 返回不是 JSON：{e}"))?;
    v["choices"][0]["message"]["content"]
        .as_str()
        .map(|s| s.to_string())
        .ok_or_else(|| "AI 返回内容为空".to_string())
}

pub fn validate_key(key: &str) -> Result<(), String> {
    let resp = direct_agent()
        .get("https://api.deepseek.com/models")
        .set("Authorization", &format!("Bearer {key}"))
        .call()
        .map_err(|e| match e {
            ureq::Error::Status(code, _) if code == 401 => "Key 无效（401），检查是否复制完整".to_string(),
            other => format!("验证失败：{other}"),
        })?;
    if resp.status() == 200 {
        Ok(())
    } else {
        Err(format!("验证失败：HTTP {}", resp.status()))
    }
}

/// 把用户的一句话变成 Wallhaven 查询
pub fn build_query(description: &str) -> Result<(String, Query), String> {
    let system = r#"你是壁纸搜索助手。把用户的中文描述转换成 Wallhaven.net 的搜索参数。
Wallhaven 只支持英文关键词。要求：
- name：简短的中文频道名（2-6 个字）
- keywords：2-4 个 Wallhaven 上常见的**视觉名词**英文标签（如 mountain, forest, night, city, abstract, minimal, anime, ocean, sky），用空格分隔，不要引号；不要用 comfort/calm/nice/pretty 这类抽象感受词
- sort：random / topList / date_added 之一
- ratios：从 "16x9","16x10","21x9" 里选 1-2 个
- min_width：2560（用户要更高清可给 3840）
只输出 JSON 对象，不要解释。"#;
    let user = format!(
        "用户描述：{description}\n\n请输出：{{\"name\":\"...\",\"keywords\":\"...\",\"sort\":\"random\",\"ratios\":[\"16x9\"],\"min_width\":2560}}"
    );
    let content = chat(serde_json::json!([
        {"role":"system","content":system},
        {"role":"user","content":user}
    ]))?;
    let v: serde_json::Value = serde_json::from_str(content.trim())
        .map_err(|e| format!("AI 返回的 JSON 看不懂：{e}"))?;
    let name = v["name"].as_str().unwrap_or("我的台").trim().to_string();
    let keywords = v["keywords"].as_str().unwrap_or("").trim().to_string();
    if keywords.is_empty() {
        return Err("AI 没给出可用的英文关键词，换个说法再试试".into());
    }
    let ratios = v["ratios"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                .collect::<Vec<_>>()
        })
        .unwrap_or_else(|| vec!["16x9".into(), "16x10".into(), "21x9".into()]);
    Ok((
        name,
        Query {
            source: "wallhaven".into(),
            keywords,
            ratios,
            min_width: v["min_width"].as_u64().unwrap_or(2560) as u32,
            sort: v["sort"].as_str().unwrap_or("random").to_string(),
        },
    ))
}
