# WPlayer · 极光声场

<p align="center">
  <img src="src-tauri/app-icon.png" width="132" alt="WPlayer logo" />
</p>

**用 Rust 打造的统一播放器**：把本地音乐、本地视频、在线网易云音乐与在线哔哩哔哩收进同一个声场，共享同一套资料库、搜索入口、播放队列与「正在播放」舞台。

[![Rust](https://img.shields.io/badge/Rust-1.80%2B-orange?logo=rust)](https://www.rust-lang.org/)
[![Tauri](https://img.shields.io/badge/Tauri-2-24C8DB?logo=tauri)](https://tauri.app/)
[![Vue](https://img.shields.io/badge/Vue-3.5-42b883?logo=vue.js)](https://vuejs.org/)
[![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)](./LICENSE-MIT)

![首页 · 极光声场](docs/shots/real-03-home-local.png)

## 亮点

| 模块 | 能力 |
|---|---|
| **本地曲库** | 递归扫描音频（MP3 / FLAC / WAV / OGG / M4A / AAC / WMA / AIFF…）与视频（MP4 / MKV / WebM / MOV / AVI / FLV…），Rust `lofty` 读取标题、歌手、专辑、流派、年份、采样率、位深与内嵌封面，SQLite 持久化，增量幂等重扫。 |
| **纯 Rust 音频引擎** | `rodio` + `Symphonia` 解码与硬件输出，`realfft` 对解码后的实时采样做 48 段对数频谱分析，驱动界面极光与频谱条。支持播放 / 暂停 / 拖动进度 / 音量 / 自动切歌 / 循环 / 随机。 |
| **本地视频** | 原生 `<video>` 舞台播放，支持外挂字幕（SRT/LRC 文本型同名字幕读取）、画中画、全屏、倍速进度、记忆进度。 |
| **网易云音乐** | 基于 [ncm-api-rs](https://github.com/SPlayer-Dev/ncm-api-rs) 适配并融合 kaoyan-helper-next 的加密兜底：搜索、热搜、推荐歌单、官方榜单、歌单详情、歌曲 URL（多级降级）、歌词（LRC / 翻译 / 罗马音 / YRC 逐字）、评论、喜欢、云盘、扫码 / 手机号登录。 |
| **哔哩哔哩** | 自研纯 HTTP 客户端：WBI 签名、热门、排行榜、视频搜索、视频详情与分 P、DASH 取流与渐进 MP4 播放、手写 Protobuf 弹幕解码、字幕、本地 Range 媒体代理（自动附加 Referer / UA / Cookie）、扫码登录。 |
| **极光声场视觉** | 深空墨色 + 从当前封面实时提取的动态色板；Canvas 流动极光、磨砂玻璃、黑胶舞台、逐字卡拉 OK 歌词、实时频谱、弹幕飘屏、跨声源统一队列、`Ctrl K` 指令面板、极夜 / 晨光双主题。 |

## 截图

| 正在播放 · 本地 FLAC + 逐字歌词 | 正在播放 · 网易云音乐 |
|---|---|
| ![本地正在播放](docs/shots/real-06-nowplaying.png) | ![网易云正在播放](docs/shots/real-11-netease-nowplaying.png) |

| 网易云 · 热歌榜 | 哔哩哔哩 · 视频与弹幕 |
|---|---|
| ![网易云热歌榜](docs/shots/real-09-netease-playlist.png) | ![哔哩哔哩视频](docs/shots/real-14-bilibili-video.png) |

> 以上截图均截取自真实运行的 WPlayer 桌面窗口（Rust 后端 + WebView2），曲库为 ffmpeg 合成的演示素材。

## 技术架构

```
┌──────────────────────────── Vue 3 + TypeScript + Pinia ────────────────────────────┐
│  TitleBar  SideNav  NowPlaying  VideoStage  PlayerBar  QueuePanel  CommandPalette   │
│  views: Home / Local / Netease / Bilibili / Search / Playlists / Settings           │
└───────────────────────────────┬──── Tauri IPC (invoke / emit) ──────────────────────┘
                                │
┌───────────────────────────────▼────────────── src-tauri (wplayer) ─────────────────┐
│  commands · AppState · 系统凭据库(keyring) · audio://status / spectrum 事件流       │
└──────┬────────────────┬──────────────────┬───────────────────┬─────────────────────┘
       │                │                  │                   │
┌──────▼─────┐   ┌──────▼──────┐   ┌───────▼────────┐   ┌──────▼──────────────────┐
│wplayer-core│   │wplayer-audio│   │wplayer-library │   │wplayer-netease          │
│统一媒体模型 │   │rodio/FFT    │   │lofty+SQLite    │   │ncm-api-rs + 自有传输兜底 │
│歌词结构    │   │播放/频谱    │   │扫描/歌单/历史   │   │LRC/YRC 解析              │
└────────────┘   └─────────────┘   └────────────────┘   └─────────────────────────┘
                                                          ┌────────────────────────┐
                                                          │wplayer-bilibili        │
                                                          │WBI · DASH · 弹幕 · 代理 │
                                                          └────────────────────────┘
```

- **前端**：Vue 3.5 `<script setup>` + TypeScript + Pinia + vue-router + Vite 8；图标 `lucide-vue-next`；字体 Outfit Variable / Space Grotesk Variable（本地打包，离线可用）。
- **宿主**：Tauri 2，自定义无边框标题栏、窗口控制、事件推送（约 20fps 的状态与频谱）。
- **凭据**：Cookie 优先写入系统凭据库（`keyring`），不可用时退回应用数据目录；不写入日志、不提交仓库。

## 快速开始

### 环境

- Rust ≥ 1.80（已在 1.100.1 验证）、Node.js ≥ 20、pnpm ≥ 10（已在 24.18 / 12.29 验证）
- Windows 需要 WebView2 Runtime 与 MSVC Build Tools；Linux 需 GTK/WebKitGTK 及 ALSA 开发库

### 开发

```bash
pnpm install
pnpm tauri dev          # 启动 Vite + Tauri 桌面窗口
```

### 构建

```bash
pnpm tauri build        # 生成安装包与独立可执行文件（target/release）
```

### 测试

```bash
cargo test --workspace --lib        # 全部 Rust 单元测试
cargo test -p wplayer-netease --test live -- --nocapture   # 网易云真实接口集成测试（需联网）
cargo test -p wplayer-bilibili --test live -- --nocapture  # B 站真实接口 + 本地代理 Range 测试（需联网）
pnpm exec vue-tsc --noEmit          # 前端类型检查
```

## 真实接口验证记录（2026-12-21）

| 声源 | 验证项 | 结果 |
|---|---|---|
| 网易云 | `cloudsearch` 搜索「晴天」 | 返回歌曲并归一化为 `ne:<id>` |
| 网易云 | `song/detail`、`lyric` | 详情与 LRC 行级歌词解析成功 |
| 网易云 | `toplist` / `playlist/detail` | 66 个榜单；热歌榜 200 首 |
| 网易云 | 评论 | 成功返回评论列表 |
| 网易云 | 歌曲 URL | SDK 默认 eapi 通道被风控（code 404 / eapi -460）时，kaoyan-helper-next 派生的 weapi 通道成功取到 320kbps 播放地址；已在真实桌面端播放《两难》并产生实时频谱 |
| 网易云 | 推荐歌单 / 热词 | 匿名会话推荐歌单返回鉴权错误，界面自动回退到榜单；热词返回 10 条 |
| 网易云 | 扫码 / 手机登录、喜欢、云盘、评论点赞 | 代码路径已实现，未使用真实账号验证 |
| 哔哩哔哩 | 热门 / WBI 搜索 / 排行 | 热门 24 条；WBI 搜索「晴天」成功；排行接口被风控时回退到热门 |
| 哔哩哔哩 | `view` + DASH `playurl` | 游客可取到 1080P（含 AVC/HEVC/AV1）视频流与 AAC 音频流 |
| 哔哩哔哩 | 弹幕 | `seg.so` 真实 Protobuf 解码 1403 条；桌面端播放《晴天 MV》时弹幕飘屏正常 |
| 哔哩哔哩 | 本地媒体代理 | `Range: bytes=0-1023` 返回 206 与正确字节；真实桌面端通过代理播放 MP4 进度前进 |
| 哔哩哔哩 | 字幕 | 游客访问该测试视频字幕列表为空（需登录），字幕解析单测通过 |
| 本地 | 扫描 / 标签 / 封面 / 歌词 | 真实桌面端扫描到 4 首音乐（FLAC/MP3/WAV/M4A）与 1 个视频；播放 FLAC 时封面取色、LRC 逐行高亮与频谱同步 |

## 已知限制与路线

- **在线播放的登录态接口**（网易云个人歌单、每日推荐、喜欢；B 站收藏、字幕、高清画质）需要用户自行登录账号验证，游客模式仅覆盖公开接口与游客可取流内容。
- **B 站高清播放**：桌面端当前使用渐进 MP4 流播放视频（浏览器 `<video>` 直接播放，兼容性最好）；DASH 独立音视频流已解析但尚未接入 MSE 合成器。
- **本地视频字幕**：已支持外挂同名 `.lrc` / `.srt` 文本字幕读取逻辑，内封字幕轨（MKV PGS/ASS）尚未支持。
- **本地歌词**：读取同名 `.lrc` / `.yrc` 文件；内嵌歌词标签尚未读取。
- **纯 Rust 音频引擎**：当前面向本地文件与已缓存到本地的远程流；不直接解码视频容器内的音轨。
- **桌面歌词 / 任务栏歌词 / 全局媒体键 / 均衡器 / 自动更新**：规划中。
- **许可合规**：WPlayer 仅播放账号与接口正常返回的内容，不绕过付费墙或 DRM；在线接口可能随平台调整而失效。

## 致谢

- [ncm-api-rs](https://github.com/SPlayer-Dev/ncm-api-rs)（WTFPL）— 网易云音乐 Rust SDK。
- [PiliPlus](https://github.com/bggRGjQaUbCoE/PiliPlus)（GPL-3.0）、[SPlayer](https://github.com/SPlayer-Dev/SPlayer)（AGPL-3.0）、[YesPlayMusic](https://github.com/qier222/YesPlayMusic)（GPL-3.0）— 仅借鉴公开可观察的功能、交互与产品思路，**未复制任何源码、素材或截图**。
- 网易云 weapi/eapi 兜底传输逻辑整理自本项目作者自有的 kaoyan-helper-next 项目。
- 感谢 rodio、Symphonia、realfft、lofty、rusqlite、axum、reqwest 等优秀开源库。

## 许可

WPlayer 原创代码以 **MIT OR Apache-2.0** 双许可发布，详见 [LICENSE-MIT](./LICENSE-MIT) 与 [LICENSE-APACHE](./LICENSE-APACHE)。第三方依赖遵循各自许可（例如 Symphonia 为 MPL-2.0）。
