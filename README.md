# TidyDesk

<div align="center">

把桌面图标收进一块贴边面板，桌面本身保持干净。
鼠标移到屏幕角落（或按自定义热键、点托盘图标）唤出面板，打开文件、进入目录、分类筛选、应用组、新建与重命名都在这一处完成。

![license](https://img.shields.io/badge/license-GPL--3.0-green) ![platform](https://img.shields.io/badge/platform-Windows-blue) ![framework](https://img.shields.io/badge/GPUI-0.3-0ea5e9) ![rust](https://img.shields.io/badge/Rust-1.100%2B-orange)

</div>

TidyDesk 是 [railgun20001mobai-cmyk/easyDesktop-tauri](https://github.com/railgun20001mobai-cmyk/easyDesktop-tauri) 的**下游实验项目**：功能、数据格式与交互逻辑沿用 easyDesktop-tauri（其上游为 [vicent-yx/easyDesktop](https://github.com/vicent-yx/easyDesktop)），但界面层改用 [Zed 的 GPUI 0.3](https://gpui.rs) 纯 Rust 重写，**不再使用 WebView2 / HTML / JS**，用来验证原生 GPU 渲染是否能显著降低常驻内存，同时保持一致的界面与动效。

## ✨ 已实现

| | |
| --- | --- |
| 📌 **角落唤出** | 鼠标移到屏幕角落（严格/中等/宽松三档灵敏度）滑入，移开或失焦自动收起；支持全屏防打扰 |
| 🖥️ **原生面板窗口** | 无边框、透明、置顶、跳过任务栏；滑入 340ms / 滑出 240ms；圆角 + 毛玻璃（可关闭） |
| 🪟 **多触发方式** | 角落热区 / 托盘左键 / 托盘右键菜单（呼出、设置、退出）/ Win+Shift 裸组合键（Raw Input）/ Win+Esc / 自定义组合键 |
| 🗂️ **分类** | 左侧分类栏（全部 + 自建分类 + 数量）；新建分类（多选文件、已选排最前）；右键编辑/重命名/删除/上移下移；滚轮切分类；翻页进出动效 |
| 📦 **应用组** | 新建应用组并命名；右键「添加到组」或把文件拖到组图标加入；2×2 组图标预览 + 数量角标；组视图查看成员；重命名/解散组 |
| 🖼️ **网格 / 列表视图** | 5 列网格与整行列表一键切换；真实 Shell 图标提取与磁盘缓存；图片缩略图缓存；类型图标内嵌；星标置顶 |
| 🔍 **搜索** | 实时过滤当前视图，中文支持全拼与首字母（pinyin），类似 `7zip` 也能命中 `7-Zip` |
| ✅ **多选与拖拽** | Ctrl 点选、Shift 拖框选（自绘橡皮筋）、Esc 取消；拖拽重排带跟手预览、邻居让位 FLIP 动画、落点判定；拖拽/框选贴边自动滚动；排序按目录持久化 |
| 🖱️ **右键与文件操作** | 打开、打开所在位置、复制、粘贴（系统剪贴板 CF_HDROP，支持资源管理器互拷）、重命名、自定义/恢复图标、标星、删除（彻底删除 / 移到回收站）、新建文件夹 / txt / docx / xlsx / pptx |
| 🎛️ **设置面板** | 浅色/深色主题、网格/列表、界面缩放 50–120%、呼出位置（四角/上下居中）、触发方式与自定义热键、收起方式、热区灵敏度、显示隐藏文件、系统项（此电脑/控制面板/回收站）、全屏防打扰、开机自启、全屏面板、毛玻璃、清空缓存 |
| 💾 **数据兼容** | `config.json` / `user_class.json` / `user_groups.json` / `cl_data.json` 与 easyDesktop 同构；原子写入与损坏备份；日志 `tidydesk.log` 512KB 轮转 |

## 🏗️ 技术实现

```
src/
├── main.rs        创建 GPUI 窗口、注册按键动作、应用单实例与启动流程
├── app.rs         TidyApp 状态、窗口几何/滑入滑出、16ms tick（事件/热区/自动收起/动画）
├── render.rs      GPUI 渲染：头部、分类栏、网格/列表、菜单、对话框、设置面板、拖拽反馈
├── interaction.rs 根节点统一命中测试：鼠标/滚轮/键盘、选择、拖拽重排、对话框交互
├── actions.rs     业务动作：分类/应用组/文件操作/设置项/排序提交/对话框几何
├── input.rs       单行文本输入（基于 GPUI 官方 input 示例，支持 IME/选区/剪贴板）
├── theme.rs       浅色/深色色板与动效常量
├── tray.rs        原生 Shell_NotifyIconW 托盘与弹出菜单
├── hotkey.rs      全局热键线程（RegisterHotKey + 裸组合键切换）
├── bare_hotkey.rs Win+Shift 裸组合键 Raw Input 监听
├── files.rs       目录扫描、Shell 图标/缩略图、排序合并、新建/重命名/复制/删除
├── icons.rs       IShellItemImageFactory 图标提取、裁边、PNG 缓存
├── preview.rs     图片缩略图（最长边 192px JPEG 缓存）
├── config.rs      配置/分类/应用组/星标持久化
├── win32.rs       Win32 封装：窗口定位/显隐、前台判断、全屏检测、回收站、CF_HDROP、自启注册表
├── events.rs      跨线程事件队列（托盘/热键 → UI 线程）
└── assets.rs      内嵌文件类型图标与空表格模板（AssetSource）
```

- **窗口**：GPUI `WindowKind::PopUp` + `WindowBackgroundAppearance::Blurred` + 透明标题栏，获得无边框/置顶/不占任务栏/圆角/毛玻璃；滑入滑出由 `SetWindowPos` 逐帧位移实现，与 easyDesktop-tauri 使用同一套目标矩形与滑出方向公式。
- **内存**：没有 WebView2、Chromium 渲染进程、JS 堆与 base64 预览字符串；图标、缩略图落盘缓存，GPUI 只在需要时重绘（16ms tick 仅在有动画/拖动/显示事件时 `notify`）。
- **数据目录**：默认 exe 同目录（开发时在 `target/debug`，release 在 `target/release`），只读目录退回 `%APPDATA%\TidyDesk`；可用环境变量 `TIDYDESK_DATA_DIR` 覆盖。
- **标识隔离**：单实例互斥体 `TidyDesk_SingleInstance_Mutex`、窗口标题 `TidyDesk_Main`、自启项 `TidyDesk`、日志 `tidydesk.log`，与 easyDesktop-tauri 完全隔离，可同时运行。

## 🛠️ 构建与运行

环境：Windows 10/11 x64、Rust **1.100.1+**（GPUI 0.3 使用较新的标准库特性）、MSVC Build Tools、Windows SDK。

```bash
cargo test            # 22 个单元测试：排序、配置、拼音、文件操作等
cargo build           # debug：启动即显示面板（方便调试）
cargo build --release # 发布：默认隐藏启动，常驻托盘
```

- 首次启动默认采用浅色主题、窗口形态、左下角热区触发；鼠标移到屏幕左下角即可呼出。
- 托盘图标左键 = 呼出/收起，右键 = 呼出、设置、退出。
- 配置/分类/应用组/图标缓存都在数据目录，随程序迁移即可。

## ⚠️ 当前差异与后续可完善

这是实验性下游版本，核心链路已经可用，但与 easyDesktop-tauri 相比仍有几项未对齐：

- 自定义主题配色编辑、背景图设置与毛玻璃强度滑杆（当前仅提供浅色/深色与毛玻璃开关）
- 分类角标点击直接移出/移入当前分类（目前可在分类编辑框里调整成员）
- 组视图内拖拽出组（目前用右键「移出应用组」）、组内拖拽排序
- 双击动作配置（`dbc_action` 字段保留但暂未生效）
- 设置面板区分更多高级选项（如多屏记忆位置的具体编辑）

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

GPL-3.0，全文见 [LICENSE](LICENSE)。本项目衍生自 railgun20001mobai-cmyk/easyDesktop-tauri 与 vicent-yx/easyDesktop，沿用同一许可证；`assets/` 下的文件类型图标与模板素材沿用原项目，其权利人条款另行适用。
