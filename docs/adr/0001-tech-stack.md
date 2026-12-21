# ADR-0001：技术栈与播放引擎选型

- 状态：已接受（2026-12-21）
- 决策者：WPlayer 初始团队

## 背景

WPlayer 需要用 Rust 构建一个同时承载本地音乐、本地视频、在线网易云与在线哔哩哔哩的桌面播放器，并以「极光声场」为视觉方向。立项前评估过以下路线：

| 路线 | 优势 | 代价 |
|---|---|---|
| libmpv（`libmpv2`）嵌入 Tauri | 解码能力最全、可同时处理 DASH 分离流 | 需要分发原生动态库，Windows 打包与 WebView 嵌入复杂；本机未安装 mpv，验证成本高 |
| 纯 Rust GUI（egui / iced / Slint） | 单一语言栈 | 歌词动画、玻璃拟态、响应式排版打磨成本高 |
| **Tauri 2 + Rust Workspace + Vue 3 / TypeScript（选定）** | Rust 承担全部核心能力；WebView 负责精细动效；跨平台打包成熟 | 视频播放依赖 WebView 原生 `<video>` 编解码能力 |

## 决策

1. **应用外壳**：Tauri 2 + Vue 3.5 + TypeScript + Pinia + Vite。前端只通过带类型的 `invoke` 命令调用 Rust，不直接访问在线平台。
2. **Rust Workspace**：拆分为 `wplayer-core`（统一媒体模型与歌词结构）、`wplayer-audio`（纯 Rust 音频引擎）、`wplayer-library`（SQLite 曲库）、`wplayer-netease`、`wplayer-bilibili` 与 `src-tauri` 宿主六个 crate。
3. **音频引擎**：采用 `rodio` + `Symphonia` 纯 Rust 管线，配合 `realfft` 在解码侧分接实时采样做 48 段频谱。远程音频流由宿主下载到应用缓存后交给引擎，保证可寻址拖动。
4. **视频播放**：本地视频通过 Tauri asset 协议交给 WebView `<video>`；B 站视频由 Rust 本地媒体代理附加 Referer / UA / Cookie 并透传 Range，前端使用渐进 MP4 流播放；DASH 独立流由 `wplayer-bilibili` 解析保留，供后续接入 MSE 合成器或 libmpv 备选引擎。
5. **数据与凭据**：曲库与歌单存 SQLite（`rusqlite` bundled）；在线 Cookie 优先写系统凭据库（`keyring`），不可用时回退到应用数据目录。
6. **许可**：原创代码 MIT OR Apache-2.0；只借鉴 GPL/AGPL 参考项目的公开功能思路，不复制源码。

## 后果

- 正面：本机即可完成真实解码播放、真实接口调用与界面截图验证；构建依赖均为 crates.io / npm 公开包。
- 负面 / 待办：WebView `<video>` 对 MKV、HEVC、AV1 的支持取决于平台编解码器；B 站 DASH 的 1080P+ 与 4K 需要登录后通过 MSE 或 libmpv 才能完整利用；后续可在 `wplayer-audio` 旁增加 `wplayer-engine-mpv` 作为可选后端。
