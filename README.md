# 壁纸电台 · WallpaperRadio

一个会自己找图的桌面壁纸「电台」：你挑口味，它每天自动换一张高清壁纸；不满意按一下换掉。

Windows 桌面应用，基于 **Tauri 2 + Vue 3 + Rust**，MIT 协议开源。

![screenshot](docs/screenshot.png)

## 功能

- **口味（频道）**：预置 每日一图 / 山川 / 极简 / 夜色 / 星空 / 城市 / 抽象；也可以「说一句话」用 AI 创建一个自己的口味（如「极简灰调的山」）。
- **自动更换**：每天一张 / 定时轮播（30 分钟～8 小时）/ 关闭，主界面顶栏随时可见、一键开关。
- **反馈**：`换一幅`（空格）、`♡ 喜欢`（L）、`✕ 不喜欢`（以后不再出现）、锁定。
- **自动找图**：按口味从 Wallhaven 拉高清原图（≥2560 宽、校验真实分辨率与比例、内容哈希去重）；「每日一图」走 Bing 每日一图（直连，无需任何配置）。
- **毛玻璃界面**：背景取当前壁纸做高斯模糊，面板磨砂玻璃；透明度和模糊强度可调。
- **托盘常驻**：关窗即收进托盘、继续自动更换；支持开机自启、单实例。

## 使用

1. 到 [Releases](https://github.com/TimRChen/wallpaper-radio/releases) 下载 `WallpaperRadio_x.y.z_x64-setup.exe` 安装。
2. 首次打开就能用：默认口味「每日一图」直连 Bing，无需 Key、无需代理。
3. 换口味：点左上角「口味 ▾」选一个；空口味被选中后会自动找图。
4. 新建口味：`口味 ▾ → ＋ 说一句话建一个`。这一步需要 DeepSeek API Key（在「设置 → AI」中配置，只保存在本机）。
5. 快捷键：`空格` 换一幅，`L` 喜欢。

## 图源与合规

- 「每日一图」来自 Bing 每日一图；其它口味来自 Wallhaven。
- 图片在运行时下载到 `图片\Wallpapers\<口味id>\`，不随安装包分发；版权归原作者所有，仅供个人桌面使用。
- Wallhaven 在部分网络环境需要代理：程序会自动读取系统代理；没有代理时 Wallhaven 口味无法拉新图，但已下载的图和 Bing 每日一图仍可用。

## 隐私

- 你填写的 AI Key 只保存在本机 `%APPDATA%\WallpaperRadio\apikey.txt`，仅用于把中文描述翻译成搜索关键词。
- 不收集任何遥测数据。

## 从源码构建

依赖：Windows 10/11 x64、Node.js ≥ 20、Rust stable（MSVC 工具链）、WebView2 Runtime。

```bash
cd app
npm install
npm run tauri build
```

产物：`app/src-tauri/target/release/bundle/nsis/WallpaperRadio_<version>_x64-setup.exe`

## 数据位置

- 设置与图库索引：`%APPDATA%\WallpaperRadio\`（`settings.json`、`library.json`、`original-wallpaper.json`）
- 下载的壁纸：`图片\Wallpapers\`

## 许可证

[MIT](LICENSE)
