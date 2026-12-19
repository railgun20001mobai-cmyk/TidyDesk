# TidyDesk

<div align="center">

把桌面图标收进一块贴边面板，桌面本身保持干净。
鼠标移到屏幕角落（或按自定义热键、点托盘图标）唤出面板，打开文件、进入目录、分类筛选、应用组、新建与重命名都在这一处完成。窗口/任务栏、托盘与可执行文件统一使用重新绘制的蓝底白字「TD」多尺寸图标。

![license](https://img.shields.io/badge/license-GPL--3.0-green) ![platform](https://img.shields.io/badge/platform-Windows-blue) ![framework](https://img.shields.io/badge/GPUI-0.3-0ea5e9) ![rust](https://img.shields.io/badge/Rust-1.100%2B-orange) ![version](https://img.shields.io/badge/version-1.2.3-blueviolet)

</div>

TidyDesk 是 [easyDesktop](https://github.com/vicent-yx/easyDesktop) 的**界面改写版**，通过 Rust + GPUI 实现极低内存占用：在保持原版界面布局、数据格式与交互逻辑的基础上，界面层改用 [Zed 的 GPUI 0.3](https://gpui.rs) 纯 Rust 重写，**不依赖 WebView2 / HTML / JS / Python 运行时**，以原生 GPU 渲染换取更低的常驻内存，同时保持一致的界面与动效。

三个项目的关系：
- [vicent-yx/easyDesktop](https://github.com/vicent-yx/easyDesktop)（原版）：Python + pywebview，界面为 HTML + CSS + JS，产品设计、界面与数据格式的源头，GPL-3.0。
- [railgun20001mobai-cmyk/easyDesktop-tauri](https://github.com/railgun20001mobai-cmyk/easyDesktop-tauri)（Tauri 版）：由本项目作者基于原版完成的 Rust + Tauri v2 重写版，保留 WebView2 前端，GPL-3.0；TidyDesk 沿用了它验证过的功能行为、数据格式与界面资源约定。
- TidyDesk（本仓库）：由同一作者在原版与 Tauri 版基础上，把界面层进一步改写为 GPUI 原生渲染的极低内存实现，不包含 Tauri / WebView2 / Python 运行时，GPL-3.0。

## 🖼️ 界面预览（浅色主题）

| 主面板（网格视图 + 分类栏） | 右键菜单与目标卡片高亮 |
| --- | --- |
| ![主面板](docs/screenshots/main-panel.png) | ![右键菜单](docs/screenshots/context-menu.png) |
| **设置面板** | **应用组视图** |
| ![设置面板](docs/screenshots/settings.png) | ![应用组视图](docs/screenshots/group-view.png) |

## ✨ 已实现

| | |
| --- | --- |
| 📌 **角落唤出** | 鼠标移到屏幕角落（严格/中等/宽松三档灵敏度）滑入；鼠标移出面板/宽松热区经过 100ms 宽限或窗口失焦即自动收起（面板占着前台焦点时也会收起，无需再点一下）；保留原版防抽搐机制：展开后 500ms 不判定收起、热区武装（收起后需先离开热区再进入才再次呼出）、失焦但鼠标仍在面板/热区暂不收起、打开设置/对话框/拖拽期间锁定不收起；右键菜单不锁定自动收起，菜单打开时鼠标移出面板仍正常收起，收起时清空已打开的菜单（再次唤起不会残留菜单）、未抢到前台焦点时鼠标进入面板后按 250ms 间隔限流做温和补抢（最长 2.5s）；支持全屏防打扰 |
| 🖥️ **原生面板窗口** | 无边框、透明、置顶、跳过任务栏；滑入 400ms / 滑出 280ms；圆角 + 毛玻璃（可关闭） |
| 🪟 **多触发方式** | 角落热区 / 托盘左键 / 托盘右键菜单（呼出、设置、退出）/ Win+Shift 裸组合键（Raw Input）/ Win+Esc / 自定义组合键 |
| 🗂️ **分类** | 左侧分类栏（全部 + 自建分类）；新建分类与分类设置对话框（多选文件、已选排最前、右上角搜索框按原版规则过滤、改名、删除、保留原版布局）；右键分类直接打开分类设置；分类切换采用原版“手机桌面翻页”：旧内容向翻页方向退场（132ms，ease-exit，水平位移 ±44px + 淡出）→ 过滤生效 → 新内容从另一侧进场（230ms，ease-enter，±52px → 0 + 淡入），方向跟随分类栏顺序；点击与滚轮共用。滚轮不丢操作：按系统滚轮刻度累计（高精度滚轮一次刻度拆成多个小增量时凑满一格才切），单次动作幅度再大也只切一格，不设时间节流，快速连续/上下交替滚动每一次操作全部响应；退场期间连续滚动不重置退场计时、只更新最终目标（退场结束点按最新目标过滤），进场被打断则从当前透明度/位移平滑切入退场；首尾循环：最底继续向下回到最上、最上继续向上跳到最底；分类栏选中高亮框 190ms 纵向滑动（首尾循环改为淡入） |
| 📦 **应用组** | 新建组先命名再创建；右键菜单（打开组 / 重命名 / 解散组）；条目右键「添加到组」子菜单或拖到组图标加入；尚无应用组时「添加到组」子菜单直接提供「新建组」，命名确认后自动把当前条目（或多选条目）加入新组；系统软件图标与应用组本身不可加入应用组（拖到组上无效，不改变成员与排序）；2×2 组图标预览；组视图查看成员；组视图打开采用「横向共享轴」进入：面板从右侧 +26px 滑入并淡入（240ms ease-enter）、遮罩 0→0.35 淡入、组内卡片按 120ms/每项延迟 7ms（上限 56ms）错峰由透明度 0.35→1、Y 8z→0 浮现，关闭时向右 +12px 淡出（180ms ease-exit）；组内条目支持右键「从组中移除」/删除等；从组视图打开条目会先收起组视图 |
| 🖼️ **网格 / 列表视图** | 自适应多列网格与整行列表一键切换（立即切换布局 + 180ms 短淡入，连续点击跟手且透明度平滑接续）；右侧滚动条位于内容区右侧留白中（与最右列卡片留出间距，不压住卡片悬停边框/阴影），支持按住滑块拖动及点击轨道定位；内容区鼠标滚轮采用平滑滚动（时间无关指数缓动，约 40ms 时间常数，单格滚轮约 150ms 平滑滑到位），连续滚轮目标累积不丢操作，图标画面随滚轮连续滑过去；真实 Shell 图标提取与磁盘缓存；图片缩略图缓存；类型图标内嵌；列表每行星标、网格悬停星标（圆角描边/金色实心矢量星标），点击星标切换标星并置顶 |
| 🔍 **搜索** | 实时过滤当前视图，中文支持全拼与首字母（pinyin），类似 `7zip` 也能命中 `7-Zip`；分类设置对话框内搜索使用同一匹配规则 |
| ✅ **多选与拖拽** | Ctrl 点选、Shift 拖框选（自绘橡皮筋）、Esc 取消；拖拽重排带跟手预览、邻居让位 FLIP 动画（仅对视口 ±60px 内条目建补间，720ms enter 曲线）、松手落位透明度闪动（0.3→1）、落点判定；拖拽/框选贴边自动滚动；排序按目录持久化 |
| 🖱️ **打开与右键操作** | 单击 200ms 延迟打开（期间再次点击算双击）；双击按 `dbc_action` 决定「打开项目所在文件夹」或「打开项目」；普通点击清空选中与搜索框、Ctrl 切换选中；`of_s` 控制打开后是否收起面板；「打开文件所在位置」优先使用快捷方式真实路径；右键菜单含打开、打开所在位置、复制、粘贴（系统剪贴板 CF_HDROP，支持资源管理器互拷）、重命名（自动保留扩展名）、自定义/恢复图标、添加到组、删除（彻底删除 / 移到回收站），悬停首项/末项时高亮底色同步贴合菜单圆角（不会盖成方形）；右键菜单在光标右下留 6px 间距弹出，靠近面板右/下边缘自动翻到光标左侧/上方（保持 8px 安全边距）并从光标方向 4px 滑入淡入；菜单打开期间被右键的卡片/列表行保留高亮描边（含组视图卡片），明确当前操作对象；系统软件图标（此电脑 / 控制面板 / 回收站）不弹出右键菜单（其唯一可实现的操作为「打开」，与双击等价）；原生文件/颜色选择对话框（自定义图标、默认文件夹、背景图片、主题取色）统一在后台线程弹出并按 owner 显示在置顶面板之上，结果经事件队列回主线程应用（避免模态消息循环重入 GPUI tick 导致卡死闪退，弹窗期间锁定自动收起）；Shell 打开/定位/系统文件夹也改为后台线程执行；空白区右键：粘贴、新建（文件类型选择对话框）、新建组；应用组/分类设置/重命名/删除确认/解散应用组/组视图/新建文件等对话框均按原版样式与尺寸对齐 |
| 🎨 **主题与背景** | 浅色 / 深色 / 3Z（内嵌 `zzz_bg.png` 主背景与面板底图）/ 自定义主题；自定义主题编辑器（主色、副色 + 透明度滑杆、纯色/渐变背景、主副标题色、12 套配色预设、取消/确认并应用、编辑时实时预览；取色使用系统颜色对话框）；主题卡片悬停显示编辑按钮，双击/右键卡片打开编辑器；背景模式「正常 / 透明 / 半透明增强」、毛玻璃与强度、自定义背景图片与磨砂强度，按原版规则灰显并显示不可用原因提示 |
| 🎛️ **设置面板** | 原版同布局中置模态框（400px×80%，标题栏 10% + 内容区 90% 滚动）：开机自启动（写入/删除 HKCU Run 项，启动时按配置自动同步修复自启路径与禁用标记）与快速自启、全屏模式、防打扰、显示系统应用/隐藏文件、图片预览、打开后收起、呼出触发方式（含自定义组合键，点击输入框直接录制、Esc 取消、选「自定义」自动开始录制、按主键即保存生效）、触发区域判定、收起触发方式、窗口呼出位置、双击项目操作、默认文件夹、清理缓存、缩放比例滑杆、滑杆支持按住拖动连续调节、调整尺寸（点击后仅保留“点击完成调整”按钮，可拖拽窗口四边/四角缩放并自动记忆尺寸与位置到当前屏幕）、主题自动切换、背景模式、毛玻璃与效果强度、主题预览卡片、自定义背景（恢复默认/选择图片）与磨砂强度、版本号；全屏模式铺满整屏且点击内容区/侧栏空白处收起面板；设置面板与对话框带退场淡出（180ms 淡出上移），对话框遮罩随 springIn 透明度关键帧同步淡入、设置面板遮罩原地淡入淡出（不跟随面板位移，避免边缘露缝），设置项打开时 190ms 阶梯落入（30ms/项、上限 120ms）；下拉框为自绘浮层选项列表（130ms 轻量弹入、hover 高亮、点击外部/Esc 收起、空间不足向上展开）；不可用项按原版灰显禁用；设置页打开时屏蔽底层图标/分类/头部的悬停候选框与过渡动画，点击与右键也不会穿透到底层图标/分类 |
| 💾 **数据兼容** | `config.json` / `user_class.json` / `user_groups.json` / `cl_data.json` 与原版 easyDesktop 及 easyDesktop-tauri 同构，数据目录（可执行文件同目录）直接复制原版 `config.json`、`user_class.json`、`user_groups.json`、`cl_data.json`、`background/`、`desktopICO/` 即可无损迁移分类、组、图标缓存与窗口尺寸/位置记忆；原子写入与损坏备份；日志 `tidydesk.log` 512KB 轮转 |

## 🏗️ 技术实现

```
src/
├── main.rs        创建 GPUI 窗口、注册按键动作、应用单实例与启动流程
├── app.rs         TidyApp 状态、窗口几何/滑入滑出、16ms tick（事件/热区/自动收起/动画状态）
├── motion.rs      动效规范：时长/缓动曲线（对齐原版 frame.css 与 01-core.js）与关键帧插值
├── render.rs      GPUI 渲染：头部、分类栏、网格/列表、菜单、对话框、拖拽反馈与逐帧动画
├── settings_ui.rs 设置模态框构建、渲染与控件交互（开关/自绘下拉浮层/滑杆/主题卡片/组合热键录制/按钮）
├── theme_editor.rs 自定义主题编辑器状态、布局、渲染与点击命中（取色、透明度、预设、实时预览）
├── interaction.rs 根节点统一命中测试：鼠标/滚轮/键盘、选择、拖拽重排、对话框与设置交互
├── actions.rs     业务动作：分类/应用组/文件操作/设置项/排序提交/对话框几何/热键录制
├── input.rs       单行文本输入（基于 GPUI 官方 input 示例，支持 IME/选区/剪贴板）
├── theme.rs       浅色/深色/3Z/自定义主题色板、CustomTheme 解析与配色预设
├── tray.rs        原生 Shell_NotifyIconW 托盘与弹出菜单
├── hotkey.rs      全局热键线程（RegisterHotKey + 裸组合键切换）
├── bare_hotkey.rs Win+Shift 裸组合键 Raw Input 监听
├── files.rs       目录扫描、Shell 图标/缩略图、排序合并、新建/重命名/复制/删除、类型文案映射
├── icons.rs       IShellItemImageFactory 图标提取、裁边、PNG 缓存
├── preview.rs     图片缩略图（最长边 192px JPEG 缓存）与自定义背景磨砂缓存（最长边 1280px）
├── config.rs      配置/分类/应用组/星标持久化
├── win32.rs       Win32 封装：窗口定位/显隐/客户区外框补偿、前台判断、全屏检测、回收站、CF_HDROP、自启注册表
├── events.rs      跨线程事件队列（托盘/热键 → UI 线程）
└── assets.rs      内嵌文件类型图标、主题预览图、3Z 背景图、FontAwesome 图标字体与空表格模板（AssetSource）
```

打包相关：`installer/TidyDesk.nsi`（安装/更新安装器脚本）、`installer/TidyDeskUninstaller.nsi`（独立卸载器脚本）、`scripts/package.ps1`（按 Cargo.toml 版本一键构建安装/更新包、卸载器与 SHA256 校验文件）。

- **窗口**：GPUI `WindowKind::PopUp` + `WindowBackgroundAppearance::Blurred` + 透明标题栏，获得无边框/置顶/不占任务栏/圆角/毛玻璃；滑入滑出由 `SetWindowPos` 逐帧位移实现，与 easyDesktop-tauri 使用同一套目标矩形与滑出方向公式。GPUI 创建的窗口带有不可见的系统边框（客户区相对外框内缩约 12px），`win32::set_window_rect` / `move_window` 会按实际内缩量换算外框坐标，使**客户区**与 easyDesktop 面板矩形逐像素重合。
- **系统图标**：`build.rs` 通过 `embed-resource` 将 `assets/icon.ico`（16/20/24/32/40/48/64/128/256 多尺寸）嵌入可执行文件资源，任务管理器/资源管理器可直接读取；窗口创建后通过 `WM_SETICON` 与窗口类图标设置大/小图标，托盘使用同一内嵌资源加载小图标。
- **界面还原**：嵌入原版界面字体 MiSans Semibold（由原版 `MiSans-Semibold.woff` 转为 TTF）与 3Z 主题字体 `zzz_font.ttf`（SDK_SC_Web），以及 FontAwesome 6 Solid（由原版网页字体转换，用于菜单/头部/对话框图标）、主题预览图与 3Z 背景图；所有尺寸按原版 CSS（px）× 缩放比 `scale/100` 计算，菜单、对话框、设置模态框、列表行高、网格间距、缩放与字体对齐 easyDesktop-tauri；背景模式、灰显原因提示、单击延迟/双击动作、热键录制流程与自定义主题变量映射均对照原版 JS/CSS 实现。
- **动效与帧率**：缓动沿用原版 `frame.css` / `01-core.js` 的三次贝塞尔曲线（enter `0.2,0,0,1`、exit `0.3,0,0.8,0.15`、spring `0.34,1.56,0.64,1`），时长在原版标准基础上整体放慢约 20% —— 面板滑入 400ms / 滑出 280ms（`ease-enter` / `ease-exit`，窗口位移与内容淡入同步启动，内容为透明度 + 位移近似，缩放受 GPUI 限制未做）；分类翻页 132ms 退场（ease-exit、±44px、淡出）→ 同步过滤 → 230ms 进场（ease-enter、±52px→0、淡入），点击与滚轮共用，滚轮无时间节流且退场不重置计时；目录进出 230ms 淡入进场；分类栏高亮框 190ms 纵向滑动；设置面板 360ms 淡入右移 + 设置项 190ms 阶梯落入（30ms/项、上限 120ms），对话框 360ms `springIn` 关键帧（透明度 + 垂直回弹，缩放省略），普通对话框遮罩随 `springIn` 透明度关键帧同步淡入；设置面板遮罩单独原地淡入淡出、不随面板位移（消除打开时整屏遮罩右移/关闭上移导致边缘露缝的问题）；应用组视图例外改用「横向共享轴」：进场 240ms ease-enter（面板 X +26z→0 + 淡入、遮罩 0→0.35、组内卡片错峰 120ms/7ms/上限 56ms：透明度 0.35→1、Y 8z→0），退场 180ms ease-exit（向右 +12z 淡出）；右键菜单 130ms ease-enter 淡入并从光标方向 4px 滑入（光标右下留 6z 间距、靠面板右/下边缘自动翻到光标左侧/上方并保持 8z 安全边距），关闭 130ms 淡出；对话框/设置面板关闭分别有 180ms / 180ms 淡出退场（带上移），下拉浮层 130ms `ease-spring` 近似弹入；网格/列表视图点击后立即切换布局并做 180ms 短淡入 + 子项 120ms 错峰落入（步进 7ms、上限 56ms；连续点击从当前透明度接续，不再等待退场）；网格悬停卡片上移 180ms + 图标放大 6% 240ms，分类/头部按钮 180ms 颜色与轻抬过渡，设置开关 knob 240ms，拖拽重排 FLIP 720ms 且只对视口 ±60px 内条目建补间，松手落位透明度 0.3→1 闪动。遵循系统“在 Windows 中显示动画”设置（`SPI_GETCLIENTAREAANIMATION`，每秒刷新）：关闭时所有动效时长归零、跳过补间与窗口滑动动画。帧调度使用 `window.request_animation_frame()` 与垂直同步对齐逐帧渲染；窗口滑入滑出使用 `SWP_NOREDRAW` 仅位移不触发重复重绘；release 使用 `opt-level = 3` 提升每帧构建速度。
- **内存**：没有 WebView2、Chromium 渲染进程、JS 堆与 base64 预览字符串；图标、缩略图落盘缓存，GPUI 只在需要时重绘（16ms tick 仅处理事件/热区/自动收起与动画状态，逐帧重绘由 `request_animation_frame` 驱动）。
- **数据目录**：默认 exe 同目录（开发时在 `target/debug`，release 在 `target/release`），只读目录退回 `%APPDATA%\TidyDesk`；可用环境变量 `TIDYDESK_DATA_DIR` 覆盖。
- **标识隔离**：单实例互斥体 `TidyDesk_SingleInstance_Mutex`、窗口标题 `TidyDesk_Main`、自启项 `TidyDesk`、日志 `tidydesk.log`，与 easyDesktop-tauri 完全隔离，可同时运行。

## 🛠️ 构建与运行

环境：Windows 10/11 x64、Rust **1.100.1+**（GPUI 0.3 使用较新的标准库特性）、MSVC Build Tools、Windows SDK。

```bash
cargo test            # 23 个单元测试：排序、配置、拼音、文件操作等
cargo build           # debug：启动即显示面板（方便调试）
cargo build --release # 发布：默认隐藏启动，常驻托盘
```

- 首次启动默认采用浅色主题、窗口形态、左下角热区触发；鼠标移到屏幕左下角即可呼出。
- 托盘图标左键 = 呼出/收起，右键 = 呼出、设置、退出。
- 配置/分类/应用组/图标缓存都在数据目录，随程序迁移即可。

## 📦 下载、安装、更新与卸载

正式发布包在 [GitHub Releases](https://github.com/railgun20001mobai-cmyk/TidyDesk/releases)：

| 发布文件 | 用途 |
| --- | --- |
| `TidyDesk_<version>_x64-setup.exe` | 安装 / 更新程序（安装到当前用户目录，支持直接覆盖更新） |
| `TidyDesk_<version>_x64-uninstaller.exe` | 独立卸载程序（丢失安装目录卸载器时也可彻底卸载） |
| `SHA256SUMS.txt` | 发布包校验值 |

- **安装**：双击 `setup.exe`，默认安装到 `%LOCALAPPDATA%\Programs\TidyDesk`（可自选目录），创建桌面与开始菜单快捷方式；程序、配置、分类、缓存、日志全部保存在安装目录内。
- **更新**：以后发布新版本时，直接下载新版 `setup.exe` 运行即可。安装器会检测已安装路径，自动结束正在运行的 TidyDesk，原地覆盖程序文件与卸载器，并完整保留 `config.json`、`user_class.json`、`user_groups.json`、`cl_data.json`、`background/`、`desktopICO/`、`custom_ico/`、`preview/` 等用户数据，无需先卸载旧版本；也支持静默参数 `/S`。
- **卸载**：运行安装目录里的 `uninstall.exe`、Windows“设置 → 应用”里的 TidyDesk，或单独下载的 `uninstaller.exe`。卸载会彻底删除程序、全部用户数据、缓存、日志、快捷方式、开机自启项与卸载注册表信息，不留残留。
- **发版流程**：每次改动发布正式版时，先更新 `Cargo.toml` 的 `version` 与版本改动说明，运行 `scripts/package.ps1`（需要 NSIS 3 的 `makensis`，可用环境变量 `TIDYDESK_MAKENSIS` 指定路径）生成 `dist/` 下的安装/更新包、独立卸载器与 `SHA256SUMS.txt`，再打标签并上传到 GitHub Releases。

## ⚠️ 当前差异与后续可完善

TidyDesk 是 easyDesktop 的 GPUI 界面改写版，主要界面与功能已对齐 easyDesktop-tauri 与原版 easyDesktop，仍有以下已知差异：

- GPUI Styled 暂不支持 transform/scale，原版依赖缩放的动画改用透明度 + 位移近似：面板内容缩放、对话框 `springIn` 的 scale 回弹（保留垂直回弹）、分类翻页/菜单/浮层的缩放、松手落位与选中项/拖拽虚槽的缩放弹跳、按钮按下 `scale(.97)` 均未实现或仅保留透明度/位移近似
- 网格/列表视图切换沿用“立即切换布局 + 180ms 短淡入”的跟手方案，与原版“旧视图 110ms 退场 + 新视图 220ms 进场”的双段节奏不同（按使用反馈保留）
- 「窗口失焦」收起模式在保留失焦收起的同时，鼠标离开面板/宽松热区超过 100ms 宽限也会自动收起（无需再点一下）；设置面板/对话框/拖拽等锁定期内仍不自动收起
- 组视图内拖拽出组与组内拖拽排序未实现（可用右键「从组中移除」）
- 设置/对话框弹层使用半透明遮罩，未做背景高斯模糊（原版带 backdrop-filter）；多屏记忆位置的具体编辑未做
- 「主题自动切换」（跟随系统主题/跟随当前屏幕）目前仅保存配置项，未按系统主题自动切换；其余主题可在卡片处手动切换

## 💾 数据与备份

| 文件 / 目录 | 内容 |
| --- | --- |
| `config.json` | 设置、`dir_order`、`ico` 自定义图标、`screens_winInfo` |
| `user_class.json` | 分类与成员 |
| `user_groups.json` | 应用组与成员 |
| `cl_data.json` | 标星 |
| `desktopICO/` | 图标缓存（可安全删除，会自动重建） |
| `preview/` | 图片缩略图缓存 |
| `custom_ico/` | 自定义图标 |
| `tidydesk.log` | 运行日志（`TIDYDESK_LOG_LEVEL=debug|info|warn|error`） |

## 📄 许可

- **代码许可**：本项目以 **GPL-3.0** 发布，全文见 [LICENSE](LICENSE)。TidyDesk 是 [vicent-yx/easyDesktop](https://github.com/vicent-yx/easyDesktop)（原版 Python + pywebview 实现，GPL-3.0）的界面改写版，同时在功能行为、数据格式与界面资源上沿用了 [railgun20001mobai-cmyk/easyDesktop-tauri](https://github.com/railgun20001mobai-cmyk/easyDesktop-tauri)（由本项目作者基于原版的 Rust + Tauri v2 重写版，GPL-3.0）。三者构成「原版 Python → Tauri 版 → GPUI 界面改写版」的衍生链：原版与 Tauri 版均为 GPL-3.0，本项目作为衍生作品沿用 GPL-3.0 分发，须保留许可证与版权声明并提供完整对应源码。
- **第三方素材**：`assets/` 下的文件类型图标、主题预览图、3Z 主题背景/字体等素材沿用原项目，各自保留原权利人条款，不在本项目代码许可范围内；其中 FontAwesome 6 Solid 采用 SIL OFL 1.1，MiSans 字体版权归原权利人所有。内置 3Z 主题素材来自第三方游戏，再分发前建议自行替换或移除对应资源（`assets/zzz_bg.png`、`assets/fonts/zzz_font.ttf`、`assets/theme_previews/3z.png`）。
