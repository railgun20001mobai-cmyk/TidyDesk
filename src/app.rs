//! TidyApp：gpui 主应用状态、窗口/热区/托盘事件循环、布局计算与输入事件分发。

use gpui::*;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::config::{self, Config};
use crate::files::{self, FileItem};
use crate::input::TextInput;
use crate::theme::{self, Palette};
use crate::win32;

static SLIDE_GEN: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x <= self.x + self.w && y >= self.y && y <= self.y + self.h
    }
    pub fn intersect(&self, other: &Rect) -> Option<Rect> {
        let x1 = self.x.max(other.x);
        let y1 = self.y.max(other.y);
        let x2 = self.right().min(other.right());
        let y2 = self.bottom().min(other.bottom());
        if x2 > x1 && y2 > y1 {
            Some(Rect::new(x1, y1, x2 - x1, y2 - y1))
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewMode {
    Grid,
    List,
}

#[derive(Clone, Debug)]
pub struct Layout {
    pub w: f32,
    pub h: f32,
    pub z: f32,
    pub pad: f32,
    pub divider_y: f32,
    pub clock: Rect,
    pub back: Rect,
    pub search: Rect,
    pub view_btn: Rect,
    pub settings_btn: Rect,
    pub crumb_box: Rect,
    pub crumbs: [(Rect, usize); 4],
    pub crumb_count: usize,
    #[allow(dead_code)]
    pub body_y: f32,
    pub sidebar: Rect,
    pub category_rows: Vec<(String, Rect)>,
    pub add_cat: Rect,
    pub content: Rect,
    pub icon_size: f32,
    pub card_w: f32,
    pub card_h: f32,
    pub gap: f32,
    pub cols: usize,
    pub list_row_h: f32,
    /// 每个显示位置（0..visible.len()）的矩形；grid 卡片矩形 / list 整行矩形
    pub item_rects: Vec<Rect>,
    pub max_scroll: f32,
    pub effective_scroll: f32,
    pub total_h: f32,
    pub settings_panel: Rect,
    pub settings_widgets: Vec<SettingsWidget>,
    pub settings_max_scroll: f32,
    #[allow(dead_code)]
    pub dialog_box: Option<Rect>,
    pub menu_rect: Option<Rect>,
}

impl Layout {
    pub fn item_slot(&self, idx: usize) -> Option<Rect> {
        self.item_rects.get(idx).copied()
    }
}

/// 主内容区滚动条几何（渲染与命中/拖拽共用）
#[derive(Clone, Copy, Debug)]
pub struct ScrollbarGeom {
    /// 滑块矩形
    pub thumb: Rect,
    pub track_y: f32,
    pub track_h: f32,
}

pub fn scrollbar_geom(layout: &Layout) -> Option<ScrollbarGeom> {
    if layout.max_scroll <= 0.5 || layout.total_h <= layout.content.h {
        return None;
    }
    let track_h = layout.content.h;
    let thumb_h = ((track_h / layout.total_h) * track_h).clamp(28.0, track_h);
    let ratio = if layout.max_scroll > 0.0 {
        (layout.effective_scroll / layout.max_scroll).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let y = layout.content.y + ratio * (track_h - thumb_h);
    let sb_w = (6.0 * layout.z).max(3.0);
    // 滑块放在内容区右侧留白里（与最右列卡片留出间距，避免压住卡片悬停边框/阴影）
    let sb_x = layout.content.right() + 6.0 * layout.z;
    Some(ScrollbarGeom {
        thumb: Rect::new(sb_x, y, sb_w, thumb_h),
        track_y: layout.content.y,
        track_h,
    })
}

/// 星标图标视觉尺寸：列表固定 20z；网格为卡片宽度的 12% 且不小于 18z
pub fn star_icon_size(view: ViewMode, rect: Rect, z: f32) -> f32 {
    match view {
        ViewMode::Grid => (rect.w * 0.12).max(18.0 * z),
        ViewMode::List => 20.0 * z,
    }
}

/// 条目星标图标的可点击区域（渲染与命中测试共用）
pub fn item_star_rect(view: ViewMode, rect: Rect, z: f32) -> Rect {
    let s = star_icon_size(view, rect, z);
    match view {
        ViewMode::Grid => Rect::new(rect.x + 10.0 * z, rect.y + 10.0 * z, s, s),
        ViewMode::List => Rect::new(rect.x + 22.0 * z, rect.y + (rect.h - s) * 0.5, s, s),
    }
}

#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq)]
pub enum MenuAction {
    Open,
    OpenLocation,
    Copy,
    Rename,
    CustomIcon,
    RestoreIcon,
    AddToGroup(String),
    OpenGroup(String),
    RenameGroup(String),
    DeleteGroup(String),
    RemoveFromGroup { gid: String, path: String },
    NewFile(files::NewFileKind),
    NewGroup,
    Paste,
    DeleteFile { path: String, name: String },
    Close,
}

#[derive(Clone, Debug)]
pub struct MenuItemDef {
    pub label: String,
    pub action: MenuAction,
    pub disabled: bool,
    /// 子菜单项（如“添加到组”）；空表示没有子菜单
    pub submenu: Vec<MenuItemDef>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum MenuTarget {
    Blank,
    Item(usize),
    GroupViewItem(String),
}

#[derive(Clone, Debug)]
pub struct MenuState {
    pub pos: (f32, f32),
    pub items: Vec<MenuItemDef>,
    pub menu_rect: Rect,
    pub target: MenuTarget,
    pub group_gid: Option<String>,
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub enum DialogKind {
    Rename { path: String, is_group: bool },
    DeleteFile { path: String, name: String },
    ConfirmDeleteGroup { gid: String, name: String },
    NewCategory { selected: HashSet<String>, scroll: f32 },
    EditCategory { original: String, selected: HashSet<String>, scroll: f32 },
    GroupRename { gid: String },
    /// 新建组；add_paths 非空时创建后自动把这些条目加入新组（右键“添加到组 → 新建组”）
    NewGroup { add_paths: Vec<String> },
    NewFile { kind: files::NewFileKind },
    GroupView { gid: String, name: String, scroll: f32, selected: Option<String>, items: Vec<FileItem> },
    About,
}

#[derive(Clone, Debug)]
pub struct DialogState {
    pub kind: DialogKind,
}

impl DialogState {
    pub fn uses_text_input(&self) -> bool {
        matches!(
            self.kind,
            DialogKind::Rename { .. }
                | DialogKind::NewCategory { .. }
                | DialogKind::EditCategory { .. }
                | DialogKind::GroupRename { .. }
                | DialogKind::NewGroup { .. }
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SliderKind {
    Scale,
    BlurEffect,
    MsEf,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SettingsAction {
    ToggleAutoStart,
    ToggleAutoStartPriority,
    ToggleFullscreen,
    ToggleFdr,
    ToggleSysApps,
    ToggleHidden,
    ToggleImgPre,
    ToggleOfS,
    OpenSelect(&'static str),
    SetSelect(String, String),
    SetScale(f64),
    SetBlurEffect(i64),
    SetMsEf(i64),
    ToggleBlur,
    ClearCache,
    DefaultDirDesktop,
    PickDefaultDir,
    SetTheme(String),
    PickBackground,
    ResetBackground,
    FitWindow,
    Close,
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub enum SettingsWidgetKind {
    Toggle {
        label: String,
        on: bool,
        action: SettingsAction,
        extra: Option<(String, bool, SettingsAction)>,
    },
    Select { label: String, value: String, action: SettingsAction },
    Slider { label: String, value: f32, min: f32, max: f32, kind: SliderKind },
    Button { label: String, action: SettingsAction, danger: bool, full_width: bool },
    Chips { label: String },
    ThemeCards { current: String },
    Heading { text: String },
    Note { text: String },
    Version { text: String },
    Hint { text: String },
    Section(String),
    InputRow { label: String },
    Text(String),
}

#[derive(Clone, Debug)]
pub struct SettingsWidget {
    pub rect: Rect,
    pub chips: Vec<(Rect, String, SettingsAction, bool)>,
    pub kind: SettingsWidgetKind,
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct PressState {
    pub start: (f32, f32),
    pub last: (f32, f32),
    pub item_visible_idx: Option<usize>,
    pub path: Option<String>,
    pub ctrl: bool,
    pub shift: bool,
    pub dragging: bool,
    pub started: bool,
    pub dragged_paths: Vec<String>,
    pub insert_at: Option<usize>,
    pub over_group: Option<String>,
    pub scroll_at_start: f32,
    pub last_insert_pt: (f32, f32),
}

#[derive(Clone, Debug)]
pub struct MarqueeState {
    pub start: (f32, f32),
    pub current: (f32, f32),
}

#[derive(Clone, Debug)]
pub struct FlipAnim {
    pub dx: f32,
    pub dy: f32,
    pub start: Instant,
    pub dur_ms: u64,
}

/// 网格/列表切换动效：点击后立即切换布局，仅做短促淡入 + 子项依次落入；
/// 连续点击时从当前透明度接续，避免闪烁和等待。
#[derive(Clone, Debug)]
pub struct ViewAnim {
    pub start: Instant,
    pub from_alpha: f32,
}

/// 分类/目录切换进场动效：从 (from_alpha, from_dx) 过渡到 (1, 0)
#[derive(Clone, Debug)]
pub struct PageAnim {
    pub start: Instant,
    pub from_alpha: f32,
    /// 起始水平偏移（单位：z，乘 layout.z 后为像素）
    pub from_dx: f32,
    /// 本段动效时长（毫秒）：目录进出/面包屑返回进场 230ms
    pub dur_ms: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageFlipPhase {
    /// 旧内容向翻页方向退场，尚未应用过滤
    Exit,
    /// 过滤已生效，新内容从另一侧进场
    Enter,
}

/// 分类“手机桌面翻页”动效状态：
/// 旧内容退场（132ms，ease_exit）→ 过滤生效 → 新内容进场（230ms，ease_enter），
/// 只使用透明度与水平位移；快速连滚时当前退场不重置计时，确保每次操作都推进。
#[derive(Clone, Debug)]
pub struct PageFlip {
    pub phase: PageFlipPhase,
    pub start: Instant,
    pub dir: f32,
    pub from_alpha: f32,
    pub from_dx: f32,
    pub to_alpha: f32,
    pub to_dx: f32,
    pub dur_ms: f32,
}

impl PageFlip {
    pub fn evaluate(&self) -> (f32, f32) {
        let p = crate::motion::progress_ms(self.start, self.dur_ms);
        let e = if self.phase == PageFlipPhase::Exit {
            crate::motion::ease_exit(p)
        } else {
            crate::motion::ease_enter(p)
        };
        (
            self.from_alpha + (self.to_alpha - self.from_alpha) * e,
            self.from_dx + (self.to_dx - self.from_dx) * e,
        )
    }
}

/// 主内容区滚动条拖拽状态
#[derive(Clone, Debug)]
pub struct ScrollDrag {
    /// 按下点相对滑块顶部的偏移
    pub grab: f32,
}

/// 分类栏选中高亮框动画：在相邻分类间纵向滑动；首尾循环切换时改为淡入
#[derive(Clone, Debug)]
pub struct CatHighlightAnim {
    pub start: Instant,
    /// 起始/目标纵向位置（与布局同一坐标系）
    pub from_y: f32,
    pub to_y: f32,
    pub from_alpha: f32,
    pub to_alpha: f32,
}

/// 设置面板滑杆拖拽状态（按住后随鼠标水平移动连续调节）
#[derive(Clone, Copy, Debug)]
pub struct SliderDrag {
    pub kind: SliderKind,
}

/// 单条目的 hover 过渡（卡片上移 180ms / 图标放大 240ms）
#[derive(Clone, Debug)]
pub struct HoverAnim {
    pub start: Instant,
    pub from: f32,
    pub to: f32,
}

/// 「调整尺寸」拖拽状态（左/右/上/下边缘或角）
#[derive(Clone, Debug)]
pub struct FitDrag {
    pub start_cursor: (i32, i32),
    /// 起始客户区物理矩形 (x, y, w, h)
    pub start_rect: (i32, i32, i32, i32),
    /// 位标志：1 左 2 右 4 上 8 下
    pub edges: u8,
    pub last_rect: (i32, i32, i32, i32),
    pub moved: bool,
}

/// 设置面板自定义下拉浮层（替代原生 select）
#[derive(Clone, Debug)]
pub struct SelectPopup {
    pub key: String,
    pub list: Rect,
    /// (value, label, 选项矩形)
    pub items: Vec<(String, String, Rect)>,
    pub hover: Option<usize>,
    pub open_at: Instant,
}

pub struct TidyApp {
    pub focus_handle: FocusHandle,
    pub _subs: Vec<Subscription>,
    pub search_input: Entity<TextInput>,
    pub dialog_input: Entity<TextInput>,
    pub dialog_search_input: Entity<TextInput>,
    pub cfg: Config,
    pub palette: Palette,
    pub view: ViewMode,
    pub dir_stack: Vec<String>,
    pub items: Vec<FileItem>,
    /// 过滤 + 搜索后的下标（指向 items）
    pub visible: Vec<usize>,
    pub categories: Vec<(String, usize)>,
    /// 当前选中的分类（侧栏高亮/滚轮步进目标，立即更新）
    pub current_class: String,
    /// 主内容区当前实际显示的分类（翻页退场结束后才切换到 current_class）
    pub display_class: String,
    pub search_query: String,
    /// 分类设置对话框内的搜索词（仅用于对话框列表过滤）
    pub category_search: String,
    pub selected: HashSet<String>,
    pub selection_anchor: Option<String>,
    pub scroll_y: f32,
    /// 鼠标滚轮平滑滚动目标（scroll_y 每帧按指数缓动逼近它）
    pub scroll_target: f32,
    /// 平滑滚动上一帧的时间戳；None 表示当前没有滚动动画
    pub scroll_anim_last: Option<Instant>,
    pub hover: Option<HoverState>,
    pub press: Option<PressState>,
    pub marquee: Option<MarqueeState>,
    pub menu: Option<MenuState>,
    pub dialog: Option<DialogState>,
    pub settings_open: bool,
    pub settings_scroll: f32,
    pub anims: HashMap<String, FlipAnim>,
    /// 分类/目录切换进场动效（目录进出使用）
    pub page_in: Option<PageAnim>,
    /// 分类翻页动效状态（退场→过滤→进场）
    pub page_flip: Option<PageFlip>,
    pub clock: String,
    pub clock_sec: u64,
    pub view_w: f32,
    pub view_h: f32,
    pub hwnd: Option<isize>,
    pub visible_window: bool,
    pub shown_at: Instant,
    pub corner_armed: bool,
    pub corner_enter_at: Option<Instant>,
    pub last_activate_at: Instant,
    pub suppress_logged: bool,
    /// 鼠标离开面板+宽松热区的起始时刻（短暂宽限，避免边缘抖动造成误收/抽搐）
    pub left_panel_at: Option<Instant>,
    /// 展开后是否还没取得前台焦点（鼠标进入面板时限流做温和补抢焦点，避免反复弹收）
    pub needs_activation: bool,
    /// 本次展开后鼠标是否进入过面板/热区（避免热键呼出时鼠标在别处也被当成“离开”立刻收起）
    pub engaged_in_panel: bool,
    pub clipboard_paths: Vec<String>,
    pub needs_focus_dialog: bool,
    pub needs_focus_root: bool,
    pub dialog_error: Option<String>,
    /// 组合热键录制状态（点击输入框进入，按主键提交）
    pub hk_capturing: bool,
    pub hk_keys: Vec<String>,
    pub show_pending: bool,
    /// 上次应用的窗口背景外观（0=Opaque, 1=Transparent, 2=Blurred）
    pub applied_appearance: Option<u8>,
    /// 当前展开子菜单的主菜单项下标
    pub submenu_parent: Option<usize>,
    /// 背景图渲染路径与缓存键（blur 后的缓存图或原图）
    pub bg_render_path: Option<String>,
    pub bg_cache_key: Option<(String, i64)>,
    /// 单击延迟打开（200ms 内再次点击算双击，对齐原版 CLICK_DELAY）
    pub pending_click: Option<(Instant, usize)>,
    /// 设置面板展开的下拉浮层
    pub select_popup: Option<SelectPopup>,
    /// 自定义主题编辑器
    pub theme_editor: Option<crate::theme_editor::ThemeEditorState>,
    /// 「调整尺寸」模式：设置面板仅保留“点击完成调整”按钮，允许拖拽窗口边缘调整大小
    pub fit_mode: bool,
    pub fit_drag: Option<FitDrag>,
    /// 当前鼠标悬停的缩放手柄位标志（仅用于光标样式）
    pub fit_hover_edges: u8,
    /// 面板内容层进出场动效（Instant, 进场=true）
    pub panel_anim: Option<(Instant, bool)>,
    /// 网格/列表切换动效
    pub view_anim: Option<ViewAnim>,
    /// 对话框/菜单/设置面板打开时刻（弹簧进场 / 快速缩放 / 侧滑）
    pub dialog_open_at: Option<Instant>,
    pub menu_open_at: Option<Instant>,
    pub settings_open_at: Option<Instant>,
    /// 条目 hover 过渡
    pub hover_anims: HashMap<usize, HoverAnim>,
    /// 设置开关拨钮过渡（按控件 label 记录：起点、从、到）
    pub toggle_anims: HashMap<String, (Instant, f32, f32)>,
    /// 呼出后延迟刷新内容，避免磁盘扫描与滑入动画抢主线程
    pub pending_reload_at: Option<Instant>,
    /// 主内容区滚动条拖拽
    pub scroll_drag: Option<ScrollDrag>,
    /// 设置面板滑杆拖拽
    pub settings_slider_drag: Option<SliderDrag>,
    /// 分类栏选中高亮框切换动画
    pub cat_anim: Option<CatHighlightAnim>,
    /// 侧栏滚轮累计行数：同一刻度被拆成多个小增量事件时凑满一格才切一次，
    /// 单次事件增量再大也只切一格并清零（不设时间节流，快速操作全部响应）
    pub sidebar_wheel_accum: f32,
    /// 上一次渲染到的菜单（含子菜单下标），用于菜单关闭时生成退场快照
    pub menu_last_seen: Option<(MenuState, Option<usize>)>,
    /// 正在退场淡出的菜单快照（菜单本体已关闭，交互不再命中）
    pub menu_closing: Option<(MenuState, Option<usize>, Instant)>,
    /// 上一次渲染到的对话框，用于关闭时生成退场快照
    pub dialog_last_seen: Option<DialogState>,
    /// 正在退场淡出的对话框快照
    pub dialog_closing: Option<(DialogState, Instant)>,
    /// 设置面板关闭动画开始时刻（期间保持 settings_open 以便继续渲染退场）
    pub settings_closing_at: Option<Instant>,
    /// 原生模态对话框（文件/颜色选择）正在后台线程打开：期间锁定自动收起
    pub native_dialog_open: bool,
    /// 松手落位时的透明度闪动（仅视口内被拖放条目）
    pub drop_flash: HashMap<String, Instant>,
    /// 分类/头部等 UI 元素的 hover 颜色过渡
    pub ui_hover_anims: HashMap<String, HoverAnim>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum HoverState {
    Item(usize),
    Category(String),
    Menu(usize),
    SubMenu(usize),
    Header(&'static str),
    Setting(usize),
    DialogRow(usize),
    DialogButton(&'static str),
    ThemeCard(String),
    ThemeEdit(String),
}

// ===== 面板几何（物理像素，与 easyDesktop-tauri 公式保持一致） =====

const WINDOW_POSITION_RATIO: f64 = 0.1;

pub fn target_rect(cfg: &Config) -> (i32, i32, u32, u32) {
    let (sw, sh) = win32::screen_size();
    let (wid, hei) = if cfg.full_screen {
        (sw, sh)
    } else {
        let key = format!("{}x{} {}%", sw, sh, win32::screen_scale_percent());
        match cfg.screens_win_info.infos.get(&key) {
            Some(info) => (info.w as i32, info.h as i32),
            None => (cfg.width as i32, cfg.height as i32),
        }
    };
    let (x, y) = if cfg.full_screen {
        (0, 0)
    } else {
        let key = format!("{}x{} {}%", sw, sh, win32::screen_scale_percent());
        let saved = cfg
            .screens_win_info
            .infos
            .get(&key)
            .and_then(|info| (info.out_pos == cfg.out_pos).then_some((info.x as i32, info.y as i32)));
        match saved {
            Some((sx, sy)) => (
                sx.clamp(0, (sw - wid).max(0)),
                sy.clamp(0, (sh - hei).max(0)),
            ),
            None => {
                let swf = sw as f64;
                let shf = sh as f64;
                let x_left = (swf * WINDOW_POSITION_RATIO) as i32;
                let x_mid = ((sw - wid) / 2) as i32;
                let y_bottom = (shf - (shf * WINDOW_POSITION_RATIO + hei as f64)) as i32;
                let y_top = (shf * WINDOW_POSITION_RATIO) as i32;
                match cfg.out_pos.as_str() {
                    "2" => (x_left, y_top),
                    "3" => (x_mid, y_bottom),
                    "4" => (x_mid, y_top),
                    _ => (x_left, y_bottom),
                }
            }
        }
    };
    (x, y, wid.max(320) as u32, hei.max(240) as u32)
}

pub fn slide_from(cfg: &Config) -> (i32, i32) {
    let (_, _, tw, th) = target_rect(cfg);
    let (sw, sh) = win32::screen_size();
    let w = tw as i32;
    let h = th as i32;
    match cfg.out_pos.as_str() {
        "2" => (-w, -h / 2),
        "3" => ((sw - w) / 2, sh + h),
        "4" => ((sw - w) / 2, -h),
        _ => (-w, sh - h / 2),
    }
}

/// 计算鼠标所在窗口边缘（仅「调整尺寸」模式使用）：位标志 1 左 2 右 4 上 8 下
pub fn fit_resize_edges(x: f32, y: f32, w: f32, h: f32) -> u8 {
    let b = 6.0_f32;
    let mut e = 0u8;
    if x <= b {
        e |= 1;
    } else if x >= w - b {
        e |= 2;
    }
    if y <= b {
        e |= 4;
    } else if y >= h - b {
        e |= 8;
    }
    e
}

pub fn fit_cursor_for_edges(edges: u8) -> CursorStyle {
    match edges {
        1 => CursorStyle::ResizeLeft,
        2 => CursorStyle::ResizeRight,
        3 => CursorStyle::ResizeLeftRight,
        4 => CursorStyle::ResizeUp,
        8 => CursorStyle::ResizeDown,
        12 => CursorStyle::ResizeUpDown,
        5 | 10 => CursorStyle::ResizeUpLeftDownRight,
        6 | 9 => CursorStyle::ResizeUpRightDownLeft,
        _ => CursorStyle::Arrow,
    }
}

pub fn corner_size_cfg(cfg: &Config) -> (i32, u64) {
    match cfg.corner_size.as_str() {
        "1" => (1, 300),
        "3" => (25, 0),
        _ => (10, 100),
    }
}

pub fn corner_rect(cfg: &Config, cs: i32) -> (i32, i32, i32, i32) {
    let (sw, sh) = win32::screen_size();
    match cfg.out_pos.as_str() {
        "2" => (0, 0, cs, cs),
        "3" => (sw / 3, sh - cs, sw - sw / 3, sh),
        "4" => (sw / 3, 0, sw - sw / 3, cs),
        _ => (0, sh - cs, cs, sh),
    }
}

pub fn generous_hot_zone(cfg: &Config) -> (i32, i32, i32, i32) {
    let (sw, sh) = win32::screen_size();
    let zw = (sw as f32 * 0.06).max(60.0) as i32;
    let zh = (sh as f32 * 0.06).max(60.0) as i32;
    match cfg.out_pos.as_str() {
        "2" => (0, 0, zw, zh),
        "3" => (sw / 3, sh - zh, sw - sw / 3, sh),
        "4" => (sw / 3, 0, sw - sw / 3, zh),
        _ => (0, sh - zh, zw, sh),
    }
}

/// 近似估算文本宽度（用于面包屑点击区域）。
pub fn text_width(s: &str, size: f32) -> f32 {
    let mut w = 0.0;
    for ch in s.chars() {
        let c = ch as u32;
        if c > 0x2E80 {
            w += size;
        } else if ch == ' ' {
            w += size * 0.35;
        } else {
            w += size * 0.58;
        }
    }
    w
}

// ===== 右键菜单度量（渲染与命中共用） =====

pub fn menu_row_h(z: f32) -> f32 {
    44.0 * z
}

pub fn menu_width(items: &[MenuItemDef], z: f32) -> f32 {
    let font = 16.0 * z;
    let mut w: f32 = 180.0 * z;
    for it in items {
        // padding 20z*2 + 图标 20z + 间距 10z + 文本 + （子菜单箭头 10z + 8z）
        let mut iw = 40.0 * z + 20.0 * z + 10.0 * z + text_width(&it.label, font);
        if !it.submenu.is_empty() {
            iw += 18.0 * z;
        }
        w = w.max(iw + 8.0 * z);
    }
    w.ceil()
}

/// 子菜单矩形：默认在主菜单右侧，超出窗口则放左侧；垂直方向随父项并对窗口夹取
pub fn submenu_rect(
    menu_rect: Rect,
    items: &[MenuItemDef],
    parent: usize,
    w: f32,
    h: f32,
    z: f32,
) -> Option<Rect> {
    let sub = items.get(parent)?.submenu.as_slice();
    if sub.is_empty() {
        return None;
    }
    let sw = menu_width(sub, z);
    let row_h = menu_row_h(z);
    let sh = sub.len() as f32 * row_h;
    let mut x = menu_rect.right();
    if x + sw > w {
        x = (menu_rect.x - sw).max(0.0);
    }
    let y = (menu_rect.y + parent as f32 * row_h).min((h - sh).max(0.0)).max(0.0);
    let _ = items;
    Some(Rect::new(x, y, sw, sh))
}

fn slide_thread(hwnd: isize, from: (i32, i32), to: (i32, i32), dur_ms: u64, exit: bool, gen: u64) {
    if dur_ms == 0 || crate::motion::reduced_motion() {
        if SLIDE_GEN.load(Ordering::SeqCst) == gen {
            win32::move_window(hwnd, to.0, to.1);
        }
        return;
    }
    let t0 = Instant::now();
    loop {
        if SLIDE_GEN.load(Ordering::SeqCst) != gen {
            break;
        }
        let el = t0.elapsed().as_secs_f32() * 1000.0;
        let p = (el / dur_ms as f32).min(1.0);
        // 与 frame.css 的面板进出场曲线一致：进场减速、退场加速
        let e = if exit {
            crate::motion::ease_exit(p)
        } else {
            crate::motion::ease_enter(p)
        };
        let x = from.0 as f32 + (to.0 - from.0) as f32 * e;
        let y = from.1 as f32 + (to.1 - from.1) as f32 * e;
        win32::move_window(hwnd, x.round() as i32, y.round() as i32);
        if p >= 1.0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(6));
    }
}

impl TidyApp {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let cfg = config::get();
        let palette = Palette::for_config(&cfg);
        let view = if cfg.view == "list" { ViewMode::List } else { ViewMode::Grid };
        let search_input = cx.new(|cx| TextInput::new("搜索...", cx));
        let dialog_input = cx.new(|cx| TextInput::new("请输入名称", cx));
        let dialog_search_input = cx.new(|cx| TextInput::new("搜索...", cx));

        let sub = cx.observe(&search_input, |this: &mut Self, input, cx| {
            let q = input.read(cx).text();
            if this.search_query != q {
                this.search_query = q;
                this.recompute_visible();
                this.scroll_y = 0.0;
                this.sync_scroll_target();
                cx.notify();
            }
        });
        let sub2 = cx.observe(&dialog_search_input, |this: &mut Self, input, cx| {
            let q = input.read(cx).text();
            if this.category_search != q {
                this.category_search = q;
                if let Some(d) = this.dialog.as_mut() {
                    match &mut d.kind {
                        DialogKind::NewCategory { scroll, .. }
                        | DialogKind::EditCategory { scroll, .. } => *scroll = 0.0,
                        _ => {}
                    }
                }
                cx.notify();
            }
        });

        let mut app = TidyApp {
            focus_handle: cx.focus_handle(),
            _subs: vec![sub, sub2],
            search_input,
            dialog_input,
            dialog_search_input,
            cfg,
            palette,
            view,
            dir_stack: Vec::new(),
            items: Vec::new(),
            visible: Vec::new(),
            categories: Vec::new(),
            current_class: "全部".to_string(),
            display_class: "全部".to_string(),
            search_query: String::new(),
            category_search: String::new(),
            selected: HashSet::new(),
            selection_anchor: None,
            scroll_y: 0.0,
            scroll_target: 0.0,
            scroll_anim_last: None,
            hover: None,
            press: None,
            marquee: None,
            menu: None,
            dialog: None,
            settings_open: false,
            settings_scroll: 0.0,
            anims: HashMap::new(),
            page_in: None,
            page_flip: None,
            clock: win32::clock_full_str(),
            clock_sec: 0,
            view_w: 1000.0,
            view_h: 560.0,
            hwnd: None,
            visible_window: false,
            shown_at: Instant::now(),
            corner_armed: true,
            corner_enter_at: None,
            last_activate_at: Instant::now(),
            suppress_logged: false,
            left_panel_at: None,
            needs_activation: false,
            engaged_in_panel: false,
            clipboard_paths: Vec::new(),
            needs_focus_dialog: false,
            needs_focus_root: false,
            dialog_error: None,
            hk_capturing: false,
            hk_keys: Vec::new(),
            show_pending: false,
            applied_appearance: None,
            submenu_parent: None,
            bg_render_path: None,
            bg_cache_key: None,
            pending_click: None,
            select_popup: None,
            theme_editor: None,
            fit_mode: false,
            fit_drag: None,
            fit_hover_edges: 0,
            panel_anim: None,
            view_anim: None,
            dialog_open_at: None,
            menu_open_at: None,
            settings_open_at: None,
            hover_anims: HashMap::new(),
            toggle_anims: HashMap::new(),
            pending_reload_at: None,
            scroll_drag: None,
            settings_slider_drag: None,
            cat_anim: None,
            sidebar_wheel_accum: 0.0,
            menu_last_seen: None,
            menu_closing: None,
            dialog_last_seen: None,
            dialog_closing: None,
            settings_closing_at: None,
            native_dialog_open: false,
            drop_flash: HashMap::new(),
            ui_hover_anims: HashMap::new(),
        };

        app.reload_all();
        // 启动扫描一次桌面，把新增快照并入顺序（与 easyDesktop-tauri 行为一致）
        let cfg_now = app.cfg.clone();
        let key = files::root_key(&cfg_now);
        let root = files::list_root(&cfg_now);
        let paths: Vec<String> = root.iter().map(|x| x.file_path.clone()).collect();
        let n = config::merge_desktop_order_paths(&key, paths);
        if n > 0 {
            crate::logging::info("order", format!("startup scan: dir_order 已更新，共 {} 项", n));
        } else {
            crate::logging::info("order", "startup scan: 顺序无变化");
        }

        // 启动托盘与全局热键
        crate::tray::start(&crate::tray::tooltip_for(&app.cfg));
        crate::hotkey::apply(&app.cfg.cf_type, &app.cfg.cf_hotkey);

        // 每 16ms 轮询一次：事件队列 / 热区 / 自动收起 / 动画推进
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| loop {
            cx.background_executor().timer(Duration::from_millis(16)).await;
            if this.update(cx, |app, cx| app.tick(cx)).is_err() {
                break;
            }
        })
        .detach();

        app
    }

    pub fn hwnd(&self) -> Option<isize> {
        if let Some(h) = self.hwnd {
            if h > 0 {
                return Some(h);
            }
        }
        win32::find_window_by_title(win32::PANEL_TITLE)
    }

    /// 主循环 tick（16ms 一次）
    pub fn tick(&mut self, cx: &mut Context<Self>) {
        let mut dirty = false;

        // 窗口创建后尽早设置任务栏图标（隐藏启动时也确保任务栏/Alt+Tab 有图标）
        if self.hwnd.is_none() {
            self.hwnd = win32::find_window_by_title(win32::PANEL_TITLE);
        }
        if let Some(h) = self.hwnd {
            win32::apply_window_icon(h);
        }

        // 1. 处理跨线程事件
        for ev in crate::events::drain() {
            match ev {
                crate::events::AppEvent::Toggle => {
                    if self.visible_window {
                        self.hide_panel(cx);
                    } else {
                        self.show_panel(cx);
                    }
                }
                crate::events::AppEvent::Show => self.show_panel(cx),
                crate::events::AppEvent::Hide => self.hide_panel(cx),
                crate::events::AppEvent::OpenSettings => {
                    self.show_panel(cx);
                    self.open_settings(cx);
                }
                crate::events::AppEvent::Quit => {
                    crate::logging::info("app", "收到退出事件，程序退出");
                    cx.quit();
                }
                crate::events::AppEvent::Refresh => self.reload_all(),
                crate::events::AppEvent::PickCustomIconDone { path, src } => {
                    self.native_dialog_open = false;
                    self.apply_custom_icon_result(&path, src);
                }
                crate::events::AppEvent::PickDefaultDirDone { dir } => {
                    self.native_dialog_open = false;
                    if let Some(dir) = dir {
                        self.apply_default_dir_result(std::path::PathBuf::from(dir));
                    }
                }
                crate::events::AppEvent::PickBackgroundDone { file } => {
                    self.native_dialog_open = false;
                    if let Some(file) = file {
                        self.apply_background_result(std::path::PathBuf::from(file));
                    }
                }
                crate::events::AppEvent::ThemeColorDone { key, rgb } => {
                    self.native_dialog_open = false;
                    if let Some(rgb) = rgb {
                        self.apply_theme_color_result(&key, rgb, cx);
                    }
                }
            }
            dirty = true;
        }

        // 1.5 输入框字号随缩放同步
        self.sync_input_fonts(cx);

        // 2. 时钟（每秒）
        let now_sec = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        if now_sec != self.clock_sec {
            self.clock_sec = now_sec;
            crate::motion::refresh_reduced_motion();
            let c = win32::clock_full_str();
            if c != self.clock {
                self.clock = c;
                dirty = true;
            }
        }

        // 2.5 启动时窗口尚未创建好，延后显示
        if self.show_pending && self.hwnd().is_some() {
            self.show_pending = false;
            self.show_panel(cx);
            dirty = true;
        }

        // 3. 热区与自动收起
        self.tick_hotzone(cx, &mut dirty);

        // 4. 分类翻页状态机（退场结束 → 应用过滤 → 进场结束）
        if self.advance_page_flip() {
            dirty = true;
        }
        // 4.1 目录进出进场动效计时
        if let Some(a) = &self.page_in {
            if a.start.elapsed().as_secs_f32() * 1000.0 >= crate::motion::dur(a.dur_ms) {
                self.page_in = None;
                dirty = true;
            }
        }
        if let Some(a) = &self.cat_anim {
            if a.start.elapsed().as_secs_f32() * 1000.0
                >= crate::motion::dur(crate::motion::DUR_CAT_HL)
            {
                self.cat_anim = None;
                dirty = true;
            }
        }

        // 4.5 单击延迟打开（超过 200ms 未形成双击则打开项目）
        if let Some((t, v)) = self.pending_click {
            if t.elapsed().as_millis() >= 200 {
                self.pending_click = None;
                if self.dialog.is_none() && !self.settings_open && self.menu.is_none() {
                    self.open_item(v, cx);
                    dirty = true;
                }
            }
        }

        // 4.6 网格/列表切换淡入计时（布局已即时切换，动画只负责透明度恢复）
        if let Some(anim) = &self.view_anim {
            if anim.start.elapsed().as_secs_f32() * 1000.0
                >= crate::motion::dur(crate::motion::DUR_VIEW_FADE)
            {
                self.view_anim = None;
                dirty = true;
            }
        }

        // 4.7 呼出后延迟刷新（原版推迟 420ms，避免全量扫描与滑入动画抢主线程）
        if let Some(t) = self.pending_reload_at {
            if Instant::now() >= t {
                self.pending_reload_at = None;
                self.reload_all();
                dirty = true;
            }
        }

        // 5. 动画清理与拖动自动滚动（帧推进交给 render 的 request_animation_frame）
        let reduced = crate::motion::reduced_motion();
        let before = self.anims.len();
        if reduced {
            self.anims.clear();
        } else {
            self.anims
                .retain(|_, a| a.start.elapsed().as_millis() < a.dur_ms as u128);
        }
        if self.anims.len() != before {
            dirty = true;
        }
        if reduced {
            self.hover_anims.clear();
            self.toggle_anims.clear();
            self.ui_hover_anims.clear();
            self.drop_flash.clear();
        } else {
            self.hover_anims.retain(|_, a| {
                a.start.elapsed().as_secs_f32() * 1000.0 < crate::motion::DUR_HOVER_ICON + 40.0
            });
            self.toggle_anims.retain(|_, (t, ..)| {
                t.elapsed().as_secs_f32() * 1000.0 < crate::motion::DUR_ENTER + 40.0
            });
            self.ui_hover_anims.retain(|_, a| {
                a.start.elapsed().as_secs_f32() * 1000.0 < crate::motion::DUR_HOVER_MOVE + 40.0
            });
            self.drop_flash.retain(|_, t| {
                t.elapsed().as_secs_f32() * 1000.0 < crate::motion::DUR_REORDER
            });
        }
        if let Some((t, is_in)) = self.panel_anim {
            let dur = if is_in {
                crate::motion::dur(crate::motion::DUR_PANEL_IN)
            } else {
                crate::motion::dur(crate::motion::DUR_PANEL_OUT)
            };
            if t.elapsed().as_secs_f32() * 1000.0 >= dur {
                self.panel_anim = None;
                dirty = true;
            }
        }
        if let Some(t) = self.dialog_open_at {
            if self.dialog.is_none()
                || t.elapsed().as_secs_f32() * 1000.0
                    >= crate::motion::dur(crate::motion::DUR_SPRING)
            {
                self.dialog_open_at = None;
                dirty = true;
            }
        }
        if let Some(t) = self.menu_open_at {
            if self.menu.is_none()
                || t.elapsed().as_secs_f32() * 1000.0
                    >= crate::motion::dur(crate::motion::DUR_MENU)
            {
                self.menu_open_at = None;
                dirty = true;
            }
        }
        if let Some(t) = self.settings_open_at {
            if !self.settings_open
                || t.elapsed().as_secs_f32() * 1000.0
                    >= crate::motion::dur(crate::motion::DUR_PANEL_MODAL)
            {
                self.settings_open_at = None;
                dirty = true;
            }
        }
        // 4.8 退场快照计时：菜单 / 对话框淡出、设置面板淡出收尾
        if let Some((_, _, t)) = &self.menu_closing {
            if t.elapsed().as_secs_f32() * 1000.0 >= crate::motion::dur(crate::motion::DUR_MENU) {
                self.menu_closing = None;
                dirty = true;
            }
        }
        if let Some((_, t)) = &self.dialog_closing {
            if t.elapsed().as_secs_f32() * 1000.0 >= crate::motion::dur(crate::motion::DUR_EXIT) {
                self.dialog_closing = None;
                dirty = true;
            }
        }
        if let Some(t) = self.settings_closing_at {
            if t.elapsed().as_secs_f32() * 1000.0 >= crate::motion::dur(crate::motion::DUR_EXIT) {
                self.finish_close_settings();
                dirty = true;
            }
        }
        self.tick_drag_autoscroll(cx, &mut dirty);
        self.tick_fit_drag(cx, &mut dirty);

        // 6. 延迟聚焦
        if self.needs_focus_root {
            self.needs_focus_root = false;
        }

        if dirty {
            cx.notify();
        }
    }

    fn tick_hotzone(&mut self, cx: &mut Context<Self>, dirty: &mut bool) {
        let cfg = self.cfg.clone();
        let (px, py) = win32::cursor_pos();
        if !self.visible_window {
            if cfg.cf_type == "1" && !self.settings_open && self.dialog.is_none() && self.menu.is_none() {
                let (cs, dwell) = corner_size_cfg(&cfg);
                let (zx1, zy1, zx2, zy2) = corner_rect(&cfg, cs);
                let in_zone = px >= zx1 && px <= zx2 && py >= zy1 && py <= zy2;
                if !in_zone {
                    self.corner_armed = true;
                    self.corner_enter_at = None;
                } else if self.corner_armed {
                    let enter = *self.corner_enter_at.get_or_insert_with(Instant::now);
                    if enter.elapsed().as_millis() as u64 >= dwell {
                        self.corner_enter_at = None;
                        if cfg.fdr && win32::foreground_is_fullscreen() {
                            self.corner_armed = false;
                        } else {
                            self.show_panel(cx);
                            *dirty = true;
                        }
                    }
                }
            }
        } else {
            // 前台全屏程序 -> 立刻收起
            if cfg.fdr && win32::foreground_is_fullscreen() && !self.is_locked() {
                crate::logging::info("window", "hide: 前台出现全屏应用，自动收起面板");
                self.hide_panel(cx);
                *dirty = true;
                return;
            }
            if self.is_locked() {
                // 设置/对话框/菜单/拖拽等锁定期内不自动收起；解除锁定后重新计时
                self.left_panel_at = None;
                return;
            }
            let (tx, ty, tw, th) = target_rect(&cfg);
            let m = 8;
            let in_panel = px >= tx - m && px <= tx + tw as i32 + m && py >= ty - m && py <= ty + th as i32 + m;
            let (hx1, hy1, hx2, hy2) = generous_hot_zone(&cfg);
            let in_hot = px >= hx1 && px <= hx2 && py >= hy1 && py <= hy2;
            let outside = !(in_panel || in_hot);
            if !outside {
                // 刚展开的 500ms 防误收期内鼠标已在面板/热区也算“进入过”，避免角落呼出后马上移开不收起
                self.engaged_in_panel = true;
            }

            // 原版焦点补偿：呼出时未抢到前台焦点时，鼠标进入面板后限流做温和补抢
            // （250ms 间隔、最多补 2.5s），避免抢不到焦点导致“弹出→失焦收起→热区再触发”的反复抽搐。
            if self.needs_activation {
                let since = self.shown_at.elapsed().as_millis();
                if win32::is_self_foreground(win32::PANEL_TITLE) {
                    self.needs_activation = false;
                } else if since > 2500 {
                    self.needs_activation = false;
                } else if in_panel && self.last_activate_at.elapsed().as_millis() >= 250 {
                    self.last_activate_at = Instant::now();
                    if let Some(hwnd) = self.hwnd() {
                        crate::logging::debug("window", "show: 鼠标进入面板，温和补抢焦点");
                        win32::force_foreground(hwnd, true);
                    }
                }
            }

            if self.shown_at.elapsed().as_millis() < 500 {
                return;
            }
            if outside && (cfg.out_cf_type == "1" || self.engaged_in_panel) {
                // 离开面板/宽松热区后给一点宽限，避免光标擦边抖动时立刻误收（反复抽搐）；
                // 模式 2 下若本次是热键/托盘从远处呼出、鼠标从未进入过面板，则不因“本来就在外面”收起
                self.left_panel_at.get_or_insert_with(Instant::now);
            } else {
                self.left_panel_at = None;
            }
            const HIDE_LEAVE_GRACE_MS: u128 = 100;
            let left_long_enough = self
                .left_panel_at
                .map(|t| t.elapsed().as_millis() >= HIDE_LEAVE_GRACE_MS)
                .unwrap_or(false);
            let lost_focus = !win32::is_self_foreground(win32::PANEL_TITLE);
            let should_hide = if cfg.out_cf_type == "1" {
                // 模式 1：鼠标离开「面板 + 唤起热区」即收起
                left_long_enough
            } else if lost_focus && !outside {
                // 模式 2：面板失焦但鼠标仍在面板/热区时先不收起（防焦点抢不到时反复弹收）；
                // 鼠标真正离开面板+热区后，即使面板仍占着前台焦点也按离开收起，无需再点一下
                if !self.suppress_logged {
                    self.suppress_logged = true;
                    crate::logging::debug("window", "hide: 失焦但鼠标仍在面板/热区，暂不收起");
                }
                false
            } else {
                // 模式 2：失去前台焦点，或鼠标离开面板+宽松热区超过宽限，都自动收起
                lost_focus || left_long_enough
            };
            if should_hide && self.press.is_none() && self.marquee.is_none() {
                crate::logging::info(
                    "window",
                    format!(
                        "hide: out_cf_type={} cursor=({}, {}) panel=({}, {}, {}, {})",
                        cfg.out_cf_type, px, py, tx, ty, tw, th
                    ),
                );
                self.hide_panel(cx);
                *dirty = true;
            } else if !lost_focus {
                self.suppress_logged = false;
            }
        }
    }

    /// 立即同步滚动目标到当前 scroll_y 并取消平滑滚动（用于重置/滚动条拖拽等直接定位）
    pub fn sync_scroll_target(&mut self) {
        self.scroll_target = self.scroll_y;
        self.scroll_anim_last = None;
    }

    /// 内容区滚轮滚动：累积目标位置，由渲染帧平滑逼近，形成图标随滚轮滑过去的效果
    pub fn wheel_scroll_content(&mut self, down: f32, max_scroll: f32, cx: &mut Context<Self>) {
        if max_scroll <= 0.0 || down == 0.0 {
            return;
        }
        if self.scroll_anim_last.is_none() {
            self.scroll_target = self.scroll_y;
        }
        let new_target = (self.scroll_target + down).clamp(0.0, max_scroll);
        let changed = (new_target - self.scroll_target).abs() > 0.01
            || (new_target - self.scroll_y).abs() > 0.01;
        self.scroll_target = new_target;
        if crate::motion::reduced_motion() {
            self.scroll_y = new_target;
            self.scroll_anim_last = None;
        } else if (new_target - self.scroll_y).abs() <= 0.01 {
            self.scroll_y = new_target;
            self.scroll_anim_last = None;
        } else if self.scroll_anim_last.is_none() {
            self.scroll_anim_last = Some(Instant::now());
        }
        if changed {
            cx.notify();
        }
    }

    /// 每帧推进滚轮平滑滚动：时间无关的指数缓动（约 40ms 时间常数）
    pub fn advance_scroll_animation(&mut self) {
        let Some(last) = self.scroll_anim_last else {
            return;
        };
        let now = Instant::now();
        let dt = now.duration_since(last).as_secs_f32().clamp(0.0001, 0.05);
        if crate::motion::reduced_motion() {
            self.scroll_y = self.scroll_target;
            self.scroll_anim_last = None;
            return;
        }
        let diff = self.scroll_target - self.scroll_y;
        const TAU_SECS: f32 = 0.04;
        let k = 1.0 - (-dt / TAU_SECS).exp();
        self.scroll_y += diff * k;
        if (self.scroll_target - self.scroll_y).abs() <= 0.4 {
            self.scroll_y = self.scroll_target;
            self.scroll_anim_last = None;
        } else {
            self.scroll_anim_last = Some(now);
        }
    }

    /// 计算某个条目的 hover 过渡进度（0..1，按指定时长缓动）
    pub fn hover_value(&self, idx: usize, dur: f32) -> f32 {
        if let Some(a) = self.hover_anims.get(&idx) {
            let e = crate::motion::ease_enter(crate::motion::progress_ms(a.start, dur));
            a.from + (a.to - a.from) * e
        } else if matches!(self.hover, Some(HoverState::Item(v)) if v == idx) {
            1.0
        } else {
            0.0
        }
    }

    /// 更新 hover 状态；条目 hover 切换时记录过渡动画（卡片上移 / 图标放大 / 离场恢复）
    pub fn update_hover(&mut self, new_hover: Option<HoverState>, cx: &mut Context<Self>) {
        if self.hover == new_hover {
            return;
        }
        let old_item = match &self.hover {
            Some(HoverState::Item(v)) => Some(*v),
            _ => None,
        };
        let new_item = match &new_hover {
            Some(HoverState::Item(v)) => Some(*v),
            _ => None,
        };
        let old_ui = self.hover.as_ref().and_then(Self::ui_hover_key);
        let new_ui = new_hover.as_ref().and_then(Self::ui_hover_key);
        if old_ui != new_ui {
            if crate::motion::reduced_motion() {
                if let Some(k) = old_ui {
                    self.ui_hover_anims.remove(&k);
                }
                if let Some(k) = new_ui {
                    self.ui_hover_anims.remove(&k);
                }
            } else {
                let now = Instant::now();
                if let Some(k) = old_ui {
                    let cur = self.ui_hover_value(&k, crate::motion::DUR_HOVER_MOVE);
                    self.ui_hover_anims.insert(
                        k,
                        HoverAnim {
                            start: now,
                            from: cur,
                            to: 0.0,
                        },
                    );
                }
                if let Some(k) = new_ui {
                    let cur = self.ui_hover_value(&k, crate::motion::DUR_HOVER_MOVE);
                    self.ui_hover_anims.insert(
                        k,
                        HoverAnim {
                            start: now,
                            from: cur,
                            to: 1.0,
                        },
                    );
                }
            }
        }
        if old_item != new_item {
            if crate::motion::reduced_motion() {
                if let Some(old) = old_item {
                    self.hover_anims.remove(&old);
                }
                if let Some(new) = new_item {
                    self.hover_anims.remove(&new);
                }
            } else {
                let now = Instant::now();
                if let Some(old) = old_item {
                    let cur = self.hover_value(old, crate::motion::DUR_HOVER_MOVE);
                    self.hover_anims.insert(
                        old,
                        HoverAnim {
                            start: now,
                            from: cur,
                            to: 0.0,
                        },
                    );
                }
                if let Some(new) = new_item {
                    let cur = self.hover_value(new, crate::motion::DUR_HOVER_MOVE);
                    self.hover_anims.insert(
                        new,
                        HoverAnim {
                            start: now,
                            from: cur,
                            to: 1.0,
                        },
                    );
                }
            }
        }
        self.hover = new_hover;
        cx.notify();
    }

    /// 是否有正在播放的动效，需要 render 在结尾请求下一帧（与帧源/垂直同步对齐）
    pub fn wants_animation_frame(&self) -> bool {
        if crate::motion::reduced_motion() {
            return false;
        }
        let active_ms = |start: Instant, dur: f32| start.elapsed().as_secs_f32() * 1000.0 < dur;
        if let Some((t, is_in)) = self.panel_anim {
            let dur = if is_in {
                crate::motion::DUR_PANEL_IN
            } else {
                crate::motion::DUR_PANEL_OUT
            };
            if active_ms(t, dur) {
                return true;
            }
        }
        if self.scroll_anim_last.is_some() {
            return true;
        }
        if self.page_flip.is_some() || self.page_in.is_some() || self.cat_anim.is_some() {
            return true;
        }
        if self.menu_closing.is_some() || self.dialog_closing.is_some() {
            return true;
        }
        if !self.drop_flash.is_empty() || !self.ui_hover_anims.is_empty() {
            return true;
        }
        if let Some(t) = self.settings_closing_at {
            if active_ms(t, crate::motion::dur(crate::motion::DUR_EXIT)) {
                return true;
            }
        }
        if let Some(p) = &self.select_popup {
            if active_ms(p.open_at, crate::motion::dur(crate::motion::DUR_MENU)) {
                return true;
            }
        }
        if !self.anims.is_empty() {
            return true;
        }
        if self.view_anim.is_some() {
            return true;
        }
        if let Some(t) = self.dialog_open_at {
            if active_ms(t, crate::motion::DUR_SPRING) {
                return true;
            }
        }
        if let Some(t) = self.menu_open_at {
            if active_ms(t, crate::motion::DUR_MENU) {
                return true;
            }
        }
        if let Some(t) = self.settings_open_at {
            if active_ms(t, crate::motion::DUR_PANEL_MODAL) {
                return true;
            }
        }
        if !self.hover_anims.is_empty() || !self.toggle_anims.is_empty() {
            return true;
        }
        false
    }

    fn ui_hover_key(h: &HoverState) -> Option<String> {
        match h {
            HoverState::Category(n) => Some(format!("cat:{}", n)),
            HoverState::Header(k) => Some(format!("hdr:{}", k)),
            _ => None,
        }
    }

    /// 分类/头部等非条目元素的 hover 过渡进度（0..1）
    pub fn ui_hover_value(&self, key: &str, dur: f32) -> f32 {
        // 设置页打开时屏蔽底层分类/头部候选悬停框
        if self.settings_open {
            return 0.0;
        }
        if let Some(a) = self.ui_hover_anims.get(key) {
            let e = crate::motion::ease_enter(crate::motion::progress_ms(a.start, dur));
            a.from + (a.to - a.from) * e
        } else if self
            .hover
            .as_ref()
            .and_then(Self::ui_hover_key)
            .as_deref()
            == Some(key)
        {
            1.0
        } else {
            0.0
        }
    }

    pub fn is_locked(&self) -> bool {
        // 右键菜单不锁定自动收起：菜单打开时移出面板仍会正常收起，并在 hide_panel 中清空菜单
        self.settings_open
            || self.dialog.is_some()
            || self.marquee.is_some()
            || self.theme_editor.is_some()
            || self.fit_mode
            || self.native_dialog_open
    }

    pub fn show_panel(&mut self, cx: &mut Context<Self>) {
        if self.visible_window {
            return;
        }
        let Some(hwnd) = self.hwnd() else {
            // 窗口可能还没创建完成，下一拍再试
            self.show_pending = true;
            return;
        };
        win32::apply_window_icon(hwnd);
        self.show_pending = false;
        self.visible_window = true;
        self.shown_at = Instant::now();
        self.panel_anim = if crate::motion::reduced_motion() {
            None
        } else {
            Some((Instant::now(), true))
        };
        self.pending_reload_at = Some(Instant::now() + Duration::from_millis(420));
        self.hover_anims.clear();
        self.corner_armed = false;
        self.suppress_logged = false;
        self.left_panel_at = None;
        self.needs_activation = true;
        let cfg = self.cfg.clone();
        let (tx, ty, tw, th) = target_rect(&cfg);
        // 呼出瞬间光标已在面板/宽松热区（角落触发）就视为已进入过；热键/托盘从远处呼出则不算
        let (cpx, cpy) = win32::cursor_pos();
        let m = 8;
        let in_panel = cpx >= tx - m
            && cpx <= tx + tw as i32 + m
            && cpy >= ty - m
            && cpy <= ty + th as i32 + m;
        let (hx1, hy1, hx2, hy2) = generous_hot_zone(&cfg);
        let in_hot = cpx >= hx1 && cpx <= hx2 && cpy >= hy1 && cpy <= hy2;
        self.engaged_in_panel = in_panel || in_hot;
        self.last_activate_at = Instant::now()
            .checked_sub(Duration::from_secs(1))
            .unwrap_or_else(Instant::now);
        let (sx, sy) = slide_from(&cfg);
        win32::set_window_rect(hwnd, sx, sy, tw as i32, th as i32);
        win32::show_window_no_activate(hwnd);
        win32::set_topmost(hwnd);
        win32::apply_round_corners(hwnd, tw as i32, th as i32);
        win32::force_foreground(hwnd, false);
        let gen = SLIDE_GEN.fetch_add(1, Ordering::SeqCst) + 1;
        let reduced = crate::motion::reduced_motion();
        std::thread::spawn(move || {
            let dur = if reduced { 0 } else { theme::PANEL_IN_MS };
            slide_thread(hwnd, (sx, sy), (tx, ty), dur, false, gen);
        });
        crate::logging::info("window", "show: 面板滑入");
        self.needs_focus_root = true;
        cx.notify();
    }

    pub fn hide_panel(&mut self, cx: &mut Context<Self>) {
        if !self.visible_window {
            return;
        }
        self.visible_window = false;
        self.show_pending = false;
        self.corner_armed = false;
        self.left_panel_at = None;
        self.needs_activation = false;
        self.engaged_in_panel = false;
        self.pending_click = None;
        self.panel_anim = if crate::motion::reduced_motion() {
            None
        } else {
            Some((Instant::now(), false))
        };
        self.pending_reload_at = None;
        self.view_anim = None;
        self.page_in = None;
        self.page_flip = None;
        self.display_class = self.current_class.clone();
        self.scroll_drag = None;
        self.settings_slider_drag = None;
        self.cat_anim = None;
        self.sidebar_wheel_accum = 0.0;
        self.hover_anims.clear();
        self.toggle_anims.clear();
        self.menu_last_seen = None;
        self.menu_closing = None;
        self.dialog_last_seen = None;
        self.dialog_closing = None;
        self.settings_closing_at = None;
        self.drop_flash.clear();
        self.ui_hover_anims.clear();
        self.dialog_open_at = None;
        self.menu_open_at = None;
        self.settings_open_at = None;
        self.view = if self.cfg.view == "list" {
            ViewMode::List
        } else {
            ViewMode::Grid
        };
        self.category_search.clear();
        self.hk_capturing = false;
        self.hk_keys.clear();
        self.fit_mode = false;
        self.fit_drag = None;
        self.fit_hover_edges = 0;
        self.press = None;
        self.marquee = None;
        self.menu = None;
        self.submenu_parent = None;
        self.menu_open_at = None;
        self.hover = None;
        self.dialog = None;
        self.settings_open = false;
        self.select_popup = None;
        self.theme_editor = None;
        self.selected.clear();
        self.scroll_y = 0.0;
        self.sync_scroll_target();
        let Some(hwnd) = self.hwnd() else {
            return;
        };
        let cfg = self.cfg.clone();
        let (tx, ty, _tw, _th) = target_rect(&cfg);
        let (sx, sy) = slide_from(&cfg);
        let gen = SLIDE_GEN.fetch_add(1, Ordering::SeqCst) + 1;
        let reduced = crate::motion::reduced_motion();
        std::thread::spawn(move || {
            let dur = if reduced { 0 } else { theme::PANEL_OUT_MS };
            slide_thread(hwnd, (tx, ty), (sx, sy), dur, true, gen);
            if SLIDE_GEN.load(Ordering::SeqCst) == gen {
                win32::hide_window(hwnd);
            }
        });
        crate::logging::info("window", "hide: 面板滑出");
        cx.notify();
    }

    /// 刷新自定义背景图的渲染路径（毛玻璃/磨砂强度变化时重建缓存）
    pub fn refresh_bg_render(&mut self) {
        let active = self.cfg.bg_type == "1" && self.cfg.use_bg && !self.cfg.bg.is_empty();
        if !active {
            self.bg_render_path = None;
            self.bg_cache_key = None;
            return;
        }
        let key = (self.cfg.bg.clone(), self.cfg.ms_ef);
        if self.bg_cache_key.as_ref() == Some(&key) {
            return;
        }
        self.bg_cache_key = Some(key);
        let path = crate::preview::bg_image_for(&self.cfg.bg, self.cfg.ms_ef);
        self.bg_render_path = Some(path.to_string_lossy().to_string());
    }

    /// 把当前窗口尺寸与配置计算成布局；同时计算菜单/设置/对话框几何。
    pub fn compute_layout(&self, w: f32, h: f32) -> Layout {
        // 与 easyDesktop 的 `body.style.zoom = scale/100` 对齐：所有尺寸按 z 缩放
        // 水平留白 = body padding 20px + .container padding 20px（共 40px）；
        // 垂直方向 #main 顶部与底部分别是 20px，因此上下用 20px。
        let z = (self.cfg.scale as f32 / 100.0).clamp(0.5, 1.3);
        let pad = 40.0 * z;
        let pad_y = 20.0 * z;
        let hdr_y = 20.0 * z;
        let control_h = 33.0 * z;

        // 时钟：24z 图标 + 12z 间距 + 16z 文本
        let clock_text_w = text_width(&self.clock, 16.0 * z);
        let clock_w = 24.0 * z + 12.0 * z + clock_text_w;
        let clock = Rect::new(pad, hdr_y, clock_w, control_h);

        let btn_w = 38.0 * z;
        let settings_btn = Rect::new(w - pad - btn_w, hdr_y, btn_w, control_h);
        let view_btn = Rect::new(settings_btn.x - 8.0 * z - btn_w, hdr_y, btn_w, control_h);

        let path_x = clock.right() + 20.0 * z;
        let path_right = view_btn.x - 20.0 * z;
        let path_w = (path_right - path_x).max(120.0 * z);
        let search_w = (path_w * 0.30).max(110.0 * z);
        let search = Rect::new(path_right - search_w, hdr_y, search_w, control_h);
        let back = Rect::new(path_x, hdr_y, 32.0 * z, control_h);
        let crumb_box_x = back.right() + 10.0 * z;
        let crumb_box_w = (search.x - 10.0 * z - crumb_box_x).max(30.0 * z);
        let crumb_box = Rect::new(crumb_box_x, hdr_y, crumb_box_w, control_h);

        // 面包屑
        let mut crumbs = [(Rect::default(), 0usize); 4];
        let parts: Vec<String> = {
            let mut p = vec!["桌面".to_string()];
            for d in &self.dir_stack {
                p.push(
                    std::path::Path::new(d)
                        .file_name()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_else(|| d.clone()),
                );
            }
            p
        };
        let mut cx_pos = crumb_box.x + 12.0 * z;
        let mut crumb_count = 0usize;
        let fs = 14.0 * z;
        let crumb_h = 20.0 * z;
        let crumb_y = hdr_y + (control_h - crumb_h) * 0.5;
        for (i, part) in parts.iter().enumerate().take(4) {
            let tw = (text_width(part, fs) + 12.0 * z).min(crumb_box.right() - 6.0 * z - cx_pos);
            if tw < 12.0 * z {
                break;
            }
            crumbs[crumb_count] = (Rect::new(cx_pos, crumb_y, tw, crumb_h), i);
            crumb_count += 1;
            let step = tw + 16.0 * z;
            if cx_pos + step + 20.0 * z > crumb_box.right() - 4.0 * z {
                break;
            }
            cx_pos += step;
        }

        let divider_y = hdr_y + control_h + 10.0 * z;
        let body_y = divider_y + 1.0 + 15.0 * z;
        let sidebar = Rect::new(pad, body_y, 152.0 * z, (h - body_y - pad_y).max(60.0));
        let inner_x = sidebar.x;
        let inner_w = (sidebar.w - 12.0 * z).max(20.0);
        let row_h = 40.0 * z;
        let row_gap = 2.0 * z;
        let mut category_rows = Vec::new();
        let mut cy = sidebar.y + 2.0 * z;
        let rows: Vec<(String, usize)> = {
            let mut r = vec![("全部".to_string(), 0usize)];
            r.extend(self.categories.iter().cloned());
            r
        };
        for (name, _cnt) in rows {
            if cy + row_h > sidebar.bottom() - 4.0 * z {
                break;
            }
            category_rows.push((name, Rect::new(inner_x, cy, inner_w, row_h)));
            cy += row_h + row_gap;
        }
        let add_y = (cy + 4.0 * z).min((sidebar.bottom() - 38.0 * z).max(sidebar.y));
        let add_cat = Rect::new(inner_x, add_y, inner_w, 38.0 * z);

        let content_x = sidebar.right() + 22.0 * z;
        let content = Rect::new(
            content_x,
            body_y,
            (w - content_x - pad).max(80.0),
            (h - body_y - pad_y).max(60.0),
        );

        let gap = 25.0 * z;
        let min_w = 140.0 * z;
        let cols = (((content.w + gap) / (min_w + gap)).floor() as usize).max(1);
        let card_w = ((content.w - gap * (cols.saturating_sub(1)) as f32) / cols as f32).max(min_w * 0.75);
        let icon_size = 64.0 * z;
        let card_h = 174.0 * z;
        let list_row_h = 68.0 * z;

        // 按“显示顺序”的条目数计算矩形（拖动排序时可能使用预览顺序；布局按位置算）
        let display_len = self.visible.len();
        let mut item_rects = Vec::with_capacity(display_len);
        let (total_h, max_scroll) = if self.view == ViewMode::Grid {
            let rows = (display_len + cols - 1) / cols;
            let total = if rows == 0 { 0.0 } else { rows as f32 * (card_h + gap) - gap };
            let max_s = (total - content.h).max(0.0);
            let sy = self.scroll_y.clamp(0.0, max_s);
            for i in 0..display_len {
                let row = i / cols;
                let col = i % cols;
                let x = content.x + col as f32 * (card_w + gap);
                let y = content.y + row as f32 * (card_h + gap) - sy;
                item_rects.push(Rect::new(x, y, card_w, card_h));
            }
            (total, max_s)
        } else {
            let total = display_len as f32 * list_row_h;
            let max_s = (total - content.h).max(0.0);
            let sy = self.scroll_y.clamp(0.0, max_s);
            for i in 0..display_len {
                let y = content.y + i as f32 * list_row_h - sy;
                item_rects.push(Rect::new(content.x, y, content.w, list_row_h));
            }
            (total, max_s)
        };
        let effective_scroll = self.scroll_y.clamp(0.0, max_scroll);

        // 菜单几何（对齐原版 .context-menu：min-width 180px，单项 padding 12px 20px）
        // 弹出位置：光标右下留 6z 间距；靠右/下边缘时翻到光标左侧/上方，并保持 8z 窗口安全边距
        let menu_rect = self.menu.as_ref().map(|m| {
            let w_m = menu_width(&m.items, z);
            let row_h = menu_row_h(z);
            let h_m = m.items.len() as f32 * row_h;
            let gap = 6.0 * z;
            let margin = 8.0 * z;
            let mut x = m.pos.0 + gap;
            if x + w_m > w - margin {
                x = m.pos.0 - gap - w_m;
            }
            let mut y = m.pos.1 + gap;
            if y + h_m > h - margin {
                y = m.pos.1 - gap - h_m;
            }
            let x = x.clamp(margin, (w - margin - w_m).max(margin));
            let y = y.clamp(margin, (h - margin - h_m).max(margin));
            Rect::new(x, y, w_m, h_m)
        });

        // 设置面板（中置模态框：宽度 400px×z，高度 80% 视口，对齐原版 .theme-settings-panel）
        let settings_w = (400.0 * z).min(w * 0.92);
        let settings_h = (h * 0.80).max(200.0);
        let settings_panel = Rect::new(
            ((w - settings_w) * 0.5).round(),
            ((h - settings_h) * 0.5).round(),
            settings_w,
            settings_h,
        );
        let mut settings_widgets = Vec::new();
        let mut settings_max_scroll = 0.0_f32;
        if self.settings_open {
            settings_widgets = self.build_settings_modal(settings_panel);
            settings_max_scroll =
                Self::settings_modal_max_scroll(&settings_widgets, settings_panel, z);
        }

        // 对话框
        let dialog_box = self
            .dialog
            .as_ref()
            .map(|d| crate::actions::dialog_box_rect(&d.kind, w, h, z));

        Layout {
            w,
            h,
            z,
            pad,
            divider_y,
            clock,
            back,
            search,
            view_btn,
            settings_btn,
            crumb_box,
            crumbs,
            crumb_count,
            body_y,
            sidebar,
            category_rows,
            add_cat,
            content,
            icon_size,
            card_w,
            card_h,
            gap,
            cols,
            list_row_h,
            item_rects,
            max_scroll,
            effective_scroll,
            total_h,
            settings_panel,
            settings_widgets,
            settings_max_scroll,
            dialog_box,
            menu_rect,
        }
    }

    /// 根据配置重新加载配置/分类/当前目录内容。
    pub fn reload_all(&mut self) {
        self.cfg = config::get();
        self.palette = Palette::for_config(&self.cfg);
        self.view = if self.cfg.view == "list" { ViewMode::List } else { ViewMode::Grid };
        self.load_categories();
        self.reload_items();
    }
}
