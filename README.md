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



## v0.1.6 更新（2026-12-22）

- **修复心动模式报错**：v0.1.5 把歌单 ID 当作 playlistId 传入旧接口导致报错或返回空列表。现按 kaoyan-helper 的实现改为官方明文接口 `/api/playmode/intelligence/list`，自动从账号歌单中定位「我喜欢的音乐」（specialType=5 或名称含「喜欢」），参数为 songId / type=fromPlayOne / playlistId / startMusicId / count=10，歌曲数据从返回条目的 songInfo 解析；接口不可用时按 kaoyan-helper 的降级逻辑随机播放喜欢的歌单（最多 100 首）。实测用当前登录账号（UID 3348369974）返回 149 首推荐歌曲并直接替换队列开始播放。
- **修复云盘标签页没有消息**：旧代码把 `/api/v1/cloud/get` 的返回条目直接当歌曲对象解析（云盘返回的是 simpleSong），全部条目被过滤掉且无任何提示。现按 kaoyan-helper 的字段映射读取 simpleSong 的名称、歌手、专辑、封面、时长，并保留文件名、文件大小、音质、添加时间；未登录、登录过期、接口错误分别给出明确提示与「重试」按钮，支持「播放全部」「加入队列」。实测读取到 2338 首云盘歌曲。
- **喜欢歌曲 / 喜欢列表改用官方明文接口**：ncm-api-rs 的 /like（/api/radio/like）在桌面会话下经常无效或报错，现按 kaoyan-helper v3.2.8 的 /song/like 逻辑改写：优先 `GET /api/song/like?trackId=&like=`，失败再依次尝试 eapi、weapi，保留各通道真实错误码；喜欢列表 `/api/song/like/get` 返回全部已喜欢 ID 并批量取歌曲详情。实测对已喜欢歌曲取消喜欢后又重新喜欢，服务端喜欢列表数量 1300 → 1299 → 1300 完全恢复。
- **评论点赞**：改用 `/api/v1/comment/like`（取消为 `/unlike`）官方明文接口，eapi → weapi 作为后备；实测对热门评论点赞后服务端状态变为已赞，再取消后恢复原状。评论区新增乐观更新、请求中防重复、失败严格回滚与成功提示。
- **下载**：按 kaoyan-helper 流程先取 `/song/enhance/download/url/v1`，失败再取 `player/url/v1` 与既有解析链，下载完成后自动把同目录 .lrc 歌词一并保存；网易云页面顶部新增「下载当前歌曲」按钮。实测下载免费歌曲 8,363,565 字节成功。
- **B 站功能（参照 PiliPlus）**：视频播放页新增「投币」（可选 1 枚或 2 枚硬币）与「稍后再看」按钮，并修复收藏/投币弹出面板被原生视频窗口遮挡的问题（面板打开时同样隐藏原生视频层）；「我的收藏」标签页现在真正读取收藏夹内容，并支持新建收藏夹（可设私密）、删除收藏夹、查看该 UP 主投稿。实测当前登录账号（一个荷包蛋aaa）的关注/收藏夹列表与收藏夹内容（默认收藏夹 9 个视频）读取正常。
- **仍未整合的参考功能**：PiliPlus 的番剧、直播、动态发布/转发、私信、关注分组、离线缓存、SponsorBlock、高能进度条、手势控制、多账号、弹幕点赞/举报、评论点踩；kaoyan-helper 的云盘上传、批量下载、听歌排行、评论发图、智能歌单编辑等。本版尚未实现，不在此做「全部完成」的声明。

## v0.1.5 更新（2026-12-21）

- **视频播放时评论/弹窗被原生视频窗口遮挡**：libmpv 使用原生子窗口渲染，始终位于 WebView 之上，因此评论抽屉、登录弹窗、均衡器、播放队列与命令面板会被视频盖住。现为所有浮层统一了 z-index 层级（队列 110 / 均衡器 130 / 评论 145 / 登录 160 / Toast 200），并在任意浮层打开时自动隐藏原生视频子窗口（`nav.overlayTick` 驱动 `VideoStage` 的 `overlayOpen`），关闭浮层后立即恢复显示，播放进度不中断。实测在本地视频以 `d3d11va` 硬解播放时打开网易云评论抽屉，抽屉完整显示在最上层并加载 35 条评论。
- **网易云评论点赞报错**：原实现只用 SDK 的 weapi 调用 `/v1/comment/like`，接口返回非 200 时一律报「需要登录」。现按 kaoyan-helper 的 `neteaseSmartRequest` 顺序改为 eapi 优先 → weapi → 官方明文接口三级尝试，并在全部失败时返回各通道的真实错误码与信息；未登录时明确提示「登录网易云音乐后才能给评论点赞」。
- **网易云功能扩充（对照 kaoyan-helper）**：新增心动模式（`/playmode/intelligence/list`，歌单详情页按钮）、我喜欢的音乐（`/api/song/like/get` + 歌曲详情，登录后在「我的音乐」显示并可播放全部）、音乐云盘标签页（`/api/v1/cloud/get`）、用户资料查询（`ne_user_detail`）、单曲下载到 `下载/netease` 目录（`ne_download`）。
- **B 站功能扩充（对照 PiliPlus）**：搜索新增排序（综合/最多播放/最新发布/最多弹幕/最多收藏）与时长筛选（`bili_search_filtered`）；「我的关注」卡片支持查看该 UP 主投稿视频与一键取关/回关（`bili_user_videos`、`bili_follow`）；新增视频投币接口（`bili_coin`，支持 1/2 币与同时点赞）。
- **仍未整合的参考功能**：PiliPlus 的番剧、直播、动态发布/转发、私信、三连动画、关注分组、离线缓存、收藏夹管理、SponsorBlock、高能进度条、手势控制、多账号；kaoyan-helper 的云盘上传、批量下载、听歌排行、评论发图与楼中楼等。这些需要逐接口验证，本版尚未实现。

## v0.1.4 更新（2026-12-21）

本次更新解决用户截图反馈的「请切换其他登录方式或升级新版本再试」扫码失败，并把本地与 B 站视频切换到原生 libmpv 引擎实现硬件解码：

- **网易云扫码登录改用桌面客户端身份**：截图中的提示对应网易云接口返回的 `8821`（或 `-462`）风控码。我查阅了 [ncmm#40](https://github.com/3899/ncmm/issues/40) 与 [YesPlayMusic#2493](https://github.com/qier222/YesPlayMusic/issues/2493)：前者指出浏览器 User-Agent 会被要求升级，换成桌面客户端 UA `NeteaseMusicDesktop/2.3.17.1034` 后可正常扫码；后者给出新版桌面接口 `interface.music.163.com/api/login/qrcode/unikey` 与 `client/login`（表单 `type=3`）。v0.1.4 的 `qr_key`/`qr_check` 全部改为桌面 UA + `interface.music.163.com` 优先，并携带 kaoyan-helper 同款匿名设备 Cookie（`_ntes_nuid`、`WNMCID`、`WNMCID/WEVNSM/__remember_me/os/appver/osver/deviceId` 等）。风控码会原样提示并建议改用手机号或 Cookie 导入。
- **新增 Cookie 导入登录**：登录弹窗新增第三个标签「Cookie 导入」，粘贴已登录 `music.163.com` 浏览器请求头里的完整 Cookie（需含 `MUSIC_U`），后端 `ne_import_cookie` 会验证账号资料，失败时自动回滚不破坏已有会话。
- **原生 libmpv 视频引擎**：新增 [src-tauri/src/mpv.rs](src-tauri/src/mpv.rs)，运行时加载 `libmpv-2.dll`（已随安装包内置到 `resources/mpv/libmpv-2.dll`，安装后位于程序目录，约 118 MB，安装包从 4.7 MB 增至约 38 MB）。引擎使用 mpv 自己的 D3D11 GPU 渲染器（`vo=gpu-next`, `gpu-api=d3d11`）并开启 `hwdec=auto-safe`（本机实测自动选择 `d3d11va` 硬解）。视频由原生子窗口绘制在主窗口内的占位区域上，子窗口对鼠标透明，控制条、弹幕、评论面板等 WebView 叠层照常接收输入；界面每 200ms 读取 mpv 状态同步进度、分辨率、硬解方式、丢帧数与字幕轨。
- **本地与 B 站视频接入硬解**：本地视频通过 `mpv_open` 直接播放（自动加载同目录外挂字幕与内封字幕轨）；B 站视频改为用 DASH 的独立视频流 + 最高码率音频流经本地代理送入 mpv（`audio-add`），不再依赖渐进 MP4。播放器新增「字幕轨」「字幕开关」「音轨」按钮，可在内封/外挂字幕与多条音轨间切换；右下角状态栏显示 `硬解 d3d11va · 分辨率 · 帧率 · 丢帧`。若 `libmpv-2.dll` 缺失则自动回退到 WebView `<video>` 并提示。
- **弹幕继续以 ASS 字幕交由 libass 绘制**：由于原生子窗口无法被 WebView Canvas 覆盖，B 站弹幕会被转换为 ASS 脚本经 `mpv_load_danmaku` 注入 mpv，由 libass 在 GPU 渲染层直接叠加在视频上，仍遵循弹幕设置中的字号、不透明度、速度、显示区域、同屏上限与屏蔽类型。
- **实测结果（发布版 v0.1.4）**：本机演示 MP4 以 `d3d11va` 硬解、1280×720、25 FPS、丢帧 0 播放，截图可见彩色测试画面由原生窗口真实渲染；自行用 ffmpeg 生成的 3840×2160 HEVC 测试片段以 `d3d11va` 硬解、`gpu-next` 输出、25 FPS，连续 10 秒采样进度每秒稳定前进约 1000ms、丢帧 0；B 站热门视频从界面点击后以 DASH 1280×720/30 FPS 硬解播放，丢帧 0，弹幕 1636 条已加载。桌面歌词独立窗口与网易云在线音频播放在 v0.1.3 已验证，本版未改动其逻辑。
- **未完成 / 未验证**：真实手机扫码确认这一步仍需用户本人操作，自动化只验证到桌面 UA 流程返回 801 等待扫码及 Cookie 合并单元测试；本机数据库里三条 4K 视频的原始文件已不在磁盘上，因此 4K 实测使用的是自行生成的 HEVC 测试片段而非用户原片；视频画中画按钮仍作用于回退的 `<video>` 元素，在 mpv 模式下不可用；B 站 4K/1080P 高码率仍取决于登录态与接口返回。

## v0.1.3 更新（2026-12-21）

本次更新针对用户反馈的「网易云扫码后仍显示未登录」「音乐播放卡顿」逐项定位并修复：

- **网易云扫码登录不生效的真正根因**：旧实现只从 803 响应的 JSON body 里读取 `cookie` 字段并手动拼接，但网易云官方接口 `/api/login/qrcode/client/login` 实际通过 `Set-Cookie` 响应头下发 `MUSIC_U`、`__csrf`、`NMTID` 等会话 Cookie，body 中并没有 cookie 字段，因此旧代码从未真正保存会话。现改为：① 使用官方明文接口获取 unikey；② 每次轮询都读取 `Set-Cookie` 响应头并规范化合并（替换同名项、删除空值项、过滤 Path/Domain 等属性），再用新 Cookie 重建 SDK 客户端并写入持久化存储；③ 登录成功后重试调用账号接口确认；④ 只有拿到真实账号资料且 `MUSIC_U` 存在才返回 `loggedIn: true`，否则返回 802 让界面继续轮询而不是误报成功。手机号登录同样改为读取 `Set-Cookie`。
- **B 站扫码登录加固**：生成二维码前先获取 buvid3/buvid4 指纹并吸收 Set-Cookie；轮询成功后同时吸收响应头与刷新 URL 中的 Cookie，清除 WBI 缓存并调用 nav 确认会话，未生效时返回 `loggedIn: false`。
- **音乐播放卡顿的根因与修复（Rust 引擎）**：旧频谱采集在实时音频线程里对每个采样点都执行一次 `Mutex::lock()` 并逐样本向 Vec 尾部插入再截断，且每帧都重新创建 FFT 计划与 Vec。现改为：每声道累积后以 `try_lock` 非阻塞方式发布一个 1024 样本块；FFT 计划、窗函数、输入/输出/临时缓冲全部复用；仅在分析线程每 33ms 生成新帧时按版本号推送 IPC，暂停/空闲不再空转发送。
- **音乐播放卡顿的根因与修复（前端渲染）**：正在播放页移除了歌词面板的大面积 `backdrop-filter: blur(26px)`、背景层的 `filter: blur(20px)`、当前歌词的 `text-shadow` 大半径模糊与逐字 `background-clip: text` 渐变（这些属性叠加在 30fps 极光 Canvas 上会让 WebView 合成线程每帧重算模糊），黑胶与光晕动画加上 `will-change` 走合成层；频谱事件在视频舞台显示时不再更新响应式数组。
- **网易云在线播放稳定性**：歌曲详情、榜单、推荐歌单、歌词与播放地址新增官方明文接口兜底（`plain.rs`），当 eapi/weapi 被风控时不至于整条链路失败；在线歌曲改为先下载到本地缓存（自动附带 Referer/User-Agent）再由 Rust 引擎播放，缓存命中时完全离线，消除边下边解码带来的卡顿；设置页可清理音频缓存。
- **B 站视频点赞**：改用真实的 `/x/web-interface/archive/like` 接口，点赞失败时显示具体原因。
- **桌面歌词窗口真正可用**：此前独立窗口一直空白的原因有二：其一，同步命令在 WebView2 主线程事件循环里创建新窗口导致死锁，现改为 `async` 命令并在阻塞线程池创建/关闭窗口；其二，发布版子窗口使用 `WebviewUrl::App("index.html")` 时没有携带 `?lyrics=1` 查询串，前端误把主应用挂载进了歌词窗口。现改为 `WebviewUrl::App("index.html?lyrics=1")` 并在前端同时按窗口标签与查询串判断，发布版实测独立窗口渲染出当前歌词、翻译与 A-/A+ 字号按钮，且主窗口播放进度持续推进。
- **验证与仍未完成**：发布版实测生成二维码、轮询返回 801「等待扫码」、选择热歌榜（200 首）播放《伞》正常出声且进度稳定推进、桌面歌词窗口渲染出歌词与翻译、均衡器重低音预设生效、检查更新返回最新已发布版本；真实手机扫码确认这一步需要用户本人操作，自动化未覆盖确认后的账号昵称与个人歌单展示。内封字幕轨（MKV/ASS/PGS）与 DASH MSE 合成器尚未实现；本地 4K 视频的硬件解码仍受 WebView2 解码器能力限制，本次未引入 libmpv。另外曾尝试在窗口配置中加入自定义 `additionalBrowserArgs` 开启 GPU 光栅，但该参数会让发布版创建歌词子窗口时报 `HRESULT 0x8007139F` 并失败，因此已撤回，主窗口保持默认 WebView2 参数。

## v0.1.2 更新（2026-12-21）

本次更新围绕「功能完整、运行高效、互不冲突」继续扩展：

- **登录弹窗修复**：网易云音乐页与哔哩哔哩页的「扫码 / 手机登录」「扫码登录」按钮原先只向父组件 emit 事件，但路由页面并非 App.vue 的直接子组件，事件被丢弃导致点击无反应。现改为调用全局 nav store 的 `openLogin()`，两个页面点击登录按钮都会弹出二维码弹窗。
- **评论中心**：新增通用评论抽屉（`CommentsDrawer.vue`）。网易云支持热门评论 + 全部评论分页（每页 20 条，加载更多）、点赞（需登录）、展示 IP 属地；B 站支持最热 / 最新切换、分页、点赞、楼中楼回复查看与发送。播放栏、正在播放页、视频舞台、歌曲行与卡片均提供评论入口。Rust 侧新增 `ne_comments_page` / `ne_comment_like` / `bili_comments` / `bili_replies` / `bili_comment_action`。
- **B 站功能扩展**：新增关注动态、我的关注、观看历史、稍后再看、我的收藏夹；视频舞台新增点赞、收藏夹选择、标签、相关推荐列表、分享链接复制；卡片/列表支持直接打开评论。
- **桌面歌词**：独立透明置顶窗口（`#/desktop-lyrics`），与主窗口通过 BroadcastChannel 实时同步歌词、播放状态与主题色；支持拖动、锁定鼠标穿透、不透明度、字号、翻译开关、一键关闭；主窗口标题栏与正在播放页均可开关。
- **任务栏歌词**：标题栏状态区实时显示当前歌词行（滚动走词），并在窗口标题/托盘提示中同步当前曲目。
- **全局媒体键**：基于 `tauri-plugin-global-shortcut` 注册 Alt+Space 播放/暂停、Alt+Shift+←/→ 上一首/下一首、Alt+Shift+L 桌面歌词、Alt+Shift+Space 停止；与系统或其他应用冲突时记录警告并跳过，不影响启动。
- **10 段均衡器**：Rust 音频引擎内实现 10 段 RBJ 峰值滤波（31Hz–16kHz，±12dB）+ 前级增益，实时作用于解码后的音频流；界面提供曲线图、9 套预设（原声/流行/摇滚/爵士/古典/人声/重低音/电子/夜间）与手动调节，设置持久化。
- **自动更新**：设置页新增「检查更新」，调用 GitHub Releases API 比较版本并给出新版本说明与安装包下载入口（下载后手动安装，不静默替换运行中的文件）。
- **系统托盘**：新增托盘图标与菜单（显示/隐藏窗口、播放/暂停、上一首、下一首、桌面歌词开关、退出）；关闭主窗口时最小化到托盘继续播放，从托盘菜单退出应用。
- **已知未完成项与验证状态**：内封字幕轨（MKV/ASS 等）与 DASH MSE 合成器尚未实现；4K 本地视频掉帧需硬件解码/libmpv 才能消除；桌面歌词的独立透明窗口可以创建并显示在系统窗口列表中，但在本次发布版自动验证中其 WebView 内容未能确认已渲染歌词（CDP 目标显示 about:blank），建议安装后人工目视确认；标题栏歌词走词已实测有效。真实账号扫码后的个人数据与托盘/全局快捷键交互未由本人实测。

## v0.1.1 更新（2026-12-21）

本次更新集中修复用户反馈的六类问题：

- **播放页与视频页可自由返回其他页面**：播放舞台（正在播放 / 视频舞台）改为覆盖层，路由页面常驻并保留滚动与筛选状态；点击侧栏、标题栏搜索或任意导航项都会立即回到对应页面，音乐与视频在后台继续播放，点击底栏封面即可回到舞台。移除了「视频播放时无法离开」的限制，也修复了播放页上侧栏点击无效、界面看似卡死的问题。
- **界面性能**：视频元素改为 `markRaw` 不再被 Vue 深度代理；视频舞台显示期间暂停背景极光 Canvas 重绘、关闭底栏毛玻璃模糊与噪点叠层；全屏播放器打开时不再重复挂载底层页面；极光背景限帧至约 30fps。
- **本地与 B 站视频卡顿/掉帧**：消除每帧对视频元素与大型弹幕数组的响应式代理开销；弹幕改用独立 Canvas 单层渲染，并接入实时 FPS / 丢帧统计（视频右下角），实测 720P 播放约 140fps、丢帧 0。
- **弹幕混乱与卡顿**：全新车道（lane）调度引擎，按弹幕到达时间与速度精确计算间距避免重叠；顶部/底部固定弹幕独立占道；过暗颜色自动提亮；按帧率自适应降低同屏密度；提供弹幕设置面板（开关滚动/顶部/底部、不透明度、字号、显示区域、速度、同屏上限），默认同屏上限 26 条。
- **B 站扫码登录**：二维码生成与轮询改用真实接口并加入 weapi/明文兜底；轮询失败自动重试并在连续失败时给出错误提示；重新生成二维码使用代次编号避免旧轮询回写；登录成功后立即持久化 Cookie（同时写入系统凭据库与应用数据目录兜底文件），并使用原始编码的 Cookie 请求头，修复已登录但账号信息为空的问题。
- **网易云退出与切换账号**：退出登录先清空本地会话并删除持久化凭据，远程注销调用限时 4 秒且失败不影响退出；登录弹窗在已登录时显示「退出并切换账号」，退出后可立即扫码登录个人账号。
- **v0.1.1 真机验证补充**：发布版实测 720P 弹幕视频 139fps / 丢帧 0；本机用户曲库中的 4K 2160p 本地视频（约 2–3GB MP4）约 131–144fps，但仍有约 6–8 帧/秒被 WebView 解码器丢弃（`getVideoPlaybackQuality` 计数），这是软件/混合解码 4K 的硬件限制，若需 4K 零丢帧需要引入 mpv 或硬件解码管线；720P/1080P 本地与在线视频流畅。
- **B 站清晰度选项**：播放页新增清晰度菜单（实测游客可选 720P / 360P，登录后以接口返回为准），支持切换并保持播放进度；同时新增倍速菜单（0.75x–2x）。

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

> 以上截图为 v0.1.0 时截取；v0.1.1 新增的弹幕 Canvas 渲染、清晰度菜单与弹幕设置截图见 `docs/shots/v011-*.png`。所有截图均来自真实运行的 WPlayer 桌面窗口，曲库为 ffmpeg 合成的演示素材。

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