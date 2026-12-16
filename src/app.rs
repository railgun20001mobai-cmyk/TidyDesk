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

pub const PAD: f32 = 18.0;
pub const HEADER_H: f32 = 56.0;
pub const SIDEBAR_W: f32 = 118.0;
pub const GAP: f32 = 14.0;
pub const CAT_ROW_H: f32 = 34.0;
pub const CAT_GAP: f32 = 4.0;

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
    pub header: Rect,
    pub clock: Rect,
    pub back: Rect,
    pub search: Rect,
    pub view_btn: Rect,
    pub settings_btn: Rect,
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

#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq)]
pub enum MenuAction {
    Open,
    OpenLocation,
    Copy,
    Rename,
    CustomIcon,
    RestoreIcon,
    Star(bool),
    AddToGroup(String),
    OpenGroup(String),
    RenameGroup(String),
    DeleteGroup(String),
    RemoveFromGroup { gid: String, path: String },
    NewFile(files::NewFileKind),
    NewGroup,
    Paste,
    DeleteFile { path: String, name: String },
    DeleteCategory(String),
    EditCategory(String),
    MoveCategory { name: String, dir: i32 },
    Close,
}

#[derive(Clone, Debug)]
pub struct MenuItemDef {
    pub label: String,
    pub action: MenuAction,
    pub danger: bool,
    pub separator_before: bool,
    pub disabled: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum MenuTarget {
    Blank,
    Item(usize),
    GroupViewItem(String),
    Category(String),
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
    ConfirmDeleteCategory { name: String },
    NewCategory { selected: HashSet<String>, scroll: f32 },
    EditCategory { original: String, selected: HashSet<String>, scroll: f32 },
    GroupRename { gid: String },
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
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum SettingsAction {
    SetTheme(String),
    SetView(String),
    Scale(f64),
    SetPos(String),
    SetTrigger(String),
    SetOutType(String),
    SetCornerSize(String),
    ToggleHidden,
    ToggleSysApps,
    ToggleFdr,
    ToggleAutoStart,
    ToggleFullscreen,
    ToggleBlur,
    ClearCache,
    ApplyHotkey,
    Close,
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub enum SettingsWidgetKind {
    Section(String),
    Chips { label: String, chips: Vec<(String, SettingsAction, bool)> },
    Toggle { label: String, on: bool, action: SettingsAction },
    InputRow { label: String },
    Button { label: String, action: SettingsAction, danger: bool },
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

pub struct TidyApp {
    pub focus_handle: FocusHandle,
    pub _subs: Vec<Subscription>,
    pub search_input: Entity<TextInput>,
    pub dialog_input: Entity<TextInput>,
    pub hotkey_input: Entity<TextInput>,
    pub cfg: Config,
    pub palette: Palette,
    pub view: ViewMode,
    pub dir_stack: Vec<String>,
    pub items: Vec<FileItem>,
    /// 过滤 + 搜索后的下标（指向 items）
    pub visible: Vec<usize>,
    pub categories: Vec<(String, usize)>,
    pub current_class: String,
    pub search_query: String,
    pub selected: HashSet<String>,
    pub selection_anchor: Option<String>,
    pub scroll_y: f32,
    pub hover: Option<HoverState>,
    pub press: Option<PressState>,
    pub marquee: Option<MarqueeState>,
    pub menu: Option<MenuState>,
    pub dialog: Option<DialogState>,
    pub settings_open: bool,
    pub settings_scroll: f32,
    pub anims: HashMap<String, FlipAnim>,
    pub page_out: Option<(Instant, String)>,
    pub page_in: Option<(Instant, f32)>,
    pub page_dir: f32,
    pub pending_page_class: Option<String>,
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
    pub clipboard_paths: Vec<String>,
    pub needs_focus_dialog: bool,
    pub needs_focus_root: bool,
    pub dialog_error: Option<String>,
    pub needs_hotkey_prefill: bool,
    pub show_pending: bool,
    pub applied_blur: Option<bool>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum HoverState {
    Item(usize),
    Category(String),
    Menu(usize),
    Header(&'static str),
    Setting(usize),
    DialogRow(usize),
    DialogButton(&'static str),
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

pub fn ease_out_cubic(p: f32) -> f32 {
    let p = p.clamp(0.0, 1.0);
    1.0 - (1.0 - p).powi(3)
}

pub fn ease_in_cubic(p: f32) -> f32 {
    let p = p.clamp(0.0, 1.0);
    p * p * p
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

fn slide_thread(hwnd: isize, from: (i32, i32), to: (i32, i32), dur_ms: u64, exit: bool, gen: u64) {
    let t0 = Instant::now();
    loop {
        if SLIDE_GEN.load(Ordering::SeqCst) != gen {
            break;
        }
        let el = t0.elapsed().as_millis() as f32;
        let p = (el / dur_ms as f32).min(1.0);
        let e = if exit { ease_in_cubic(p) } else { ease_out_cubic(p) };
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
        let palette = Palette::for_theme(&cfg.theme);
        let view = if cfg.view == "list" { ViewMode::List } else { ViewMode::Grid };
        let search_input = cx.new(|cx| TextInput::new("搜索...", cx));
        let dialog_input = cx.new(|cx| TextInput::new("请输入名称", cx));
        let hotkey_input = cx.new(|cx| TextInput::new("win+alt+z", cx));

        let sub = cx.observe(&search_input, |this: &mut Self, input, cx| {
            let q = input.read(cx).text();
            if this.search_query != q {
                this.search_query = q;
                this.recompute_visible();
                this.scroll_y = 0.0;
                cx.notify();
            }
        });

        let mut app = TidyApp {
            focus_handle: cx.focus_handle(),
            _subs: vec![sub],
            search_input,
            dialog_input,
            hotkey_input,
            cfg,
            palette,
            view,
            dir_stack: Vec::new(),
            items: Vec::new(),
            visible: Vec::new(),
            categories: Vec::new(),
            current_class: "全部".to_string(),
            search_query: String::new(),
            selected: HashSet::new(),
            selection_anchor: None,
            scroll_y: 0.0,
            hover: None,
            press: None,
            marquee: None,
            menu: None,
            dialog: None,
            settings_open: false,
            settings_scroll: 0.0,
            anims: HashMap::new(),
            page_out: None,
            page_in: None,
            page_dir: 1.0,
            pending_page_class: None,
            clock: win32::clock_str(),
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
            clipboard_paths: Vec::new(),
            needs_focus_dialog: false,
            needs_focus_root: false,
            dialog_error: None,
            needs_hotkey_prefill: false,
            show_pending: false,
            applied_blur: None,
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
            }
            dirty = true;
        }

        // 2. 时钟（每秒）
        let now_sec = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        if now_sec != self.clock_sec {
            self.clock_sec = now_sec;
            let c = win32::clock_str();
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

        // 4. 分类翻页两段式动画
        if let Some((t, _)) = &self.page_out {
            if t.elapsed().as_millis() >= 110 {
                let pending = self.pending_page_class.take();
                if let Some(name) = pending {
                    self.current_class = name;
                    self.selected.clear();
                    self.scroll_y = 0.0;
                    self.recompute_visible();
                }
                let dir = self.page_dir;
                self.page_in = Some((Instant::now(), dir));
                self.page_out = None;
                dirty = true;
            }
        }
        if let Some((t, _)) = self.page_in {
            if t.elapsed().as_millis() >= 240 {
                self.page_in = None;
                dirty = true;
            } else {
                dirty = true;
            }
        }

        // 5. 动画清理与拖动自动滚动
        let before = self.anims.len();
        self.anims
            .retain(|_, a| a.start.elapsed().as_millis() < a.dur_ms as u128);
        if self.anims.len() != before {
            dirty = true;
        }
        if !self.anims.is_empty() {
            dirty = true;
        }
        self.tick_drag_autoscroll(cx, &mut dirty);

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
                return;
            }
            let (tx, ty, tw, th) = target_rect(&cfg);
            let m = 8;
            let in_panel = px >= tx - m && px <= tx + tw as i32 + m && py >= ty - m && py <= ty + th as i32 + m;
            let (hx1, hy1, hx2, hy2) = generous_hot_zone(&cfg);
            let in_hot = px >= hx1 && px <= hx2 && py >= hy1 && py <= hy2;
            if self.shown_at.elapsed().as_millis() < 500 {
                return;
            }
            let lost_focus = !win32::is_self_foreground(win32::PANEL_TITLE);
            let should_hide = if cfg.out_cf_type == "1" {
                !(in_panel || in_hot)
            } else if lost_focus && (in_panel || in_hot) {
                if !self.suppress_logged {
                    self.suppress_logged = true;
                    crate::logging::debug("window", "hide: 失焦但鼠标仍在面板/热区，暂不收起");
                }
                false
            } else {
                lost_focus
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

    pub fn is_locked(&self) -> bool {
        self.settings_open || self.dialog.is_some() || self.menu.is_some() || self.marquee.is_some()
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
        self.show_pending = false;
        self.visible_window = true;
        self.shown_at = Instant::now();
        self.corner_armed = false;
        self.suppress_logged = false;
        self.last_activate_at = Instant::now();
        let cfg = self.cfg.clone();
        let (tx, ty, tw, th) = target_rect(&cfg);
        let (sx, sy) = slide_from(&cfg);
        win32::set_window_rect(hwnd, sx, sy, tw as i32, th as i32);
        win32::show_window_no_activate(hwnd);
        win32::set_topmost(hwnd);
        win32::apply_round_corners(hwnd, tw as i32, th as i32);
        win32::force_foreground(hwnd, false);
        let gen = SLIDE_GEN.fetch_add(1, Ordering::SeqCst) + 1;
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(12));
            if SLIDE_GEN.load(Ordering::SeqCst) != gen {
                return;
            }
            slide_thread(hwnd, (sx, sy), (tx, ty), theme::PANEL_IN_MS, false, gen);
        });
        crate::logging::info("window", "show: 面板滑入");
        self.needs_focus_root = true;
        self.reload_all();
        cx.notify();
    }

    pub fn hide_panel(&mut self, _cx: &mut Context<Self>) {
        if !self.visible_window {
            return;
        }
        self.visible_window = false;
        self.show_pending = false;
        self.corner_armed = false;
        self.press = None;
        self.marquee = None;
        self.menu = None;
        self.dialog = None;
        self.settings_open = false;
        self.selected.clear();
        self.scroll_y = 0.0;
        let Some(hwnd) = self.hwnd() else {
            return;
        };
        let cfg = self.cfg.clone();
        let (tx, ty, _tw, _th) = target_rect(&cfg);
        let (sx, sy) = slide_from(&cfg);
        let gen = SLIDE_GEN.fetch_add(1, Ordering::SeqCst) + 1;
        std::thread::spawn(move || {
            slide_thread(hwnd, (tx, ty), (sx, sy), theme::PANEL_OUT_MS, true, gen);
            if SLIDE_GEN.load(Ordering::SeqCst) == gen {
                win32::hide_window(hwnd);
            }
        });
        crate::logging::info("window", "hide: 面板滑出");
    }

    /// 把当前窗口尺寸与配置计算成布局；同时计算菜单/设置/对话框几何。
    pub fn compute_layout(&self, w: f32, h: f32) -> Layout {
        let header = Rect::new(PAD, PAD, (w - PAD * 2.0).max(10.0), HEADER_H);
        let clock = Rect::new(header.x + 4.0, header.y, 84.0, header.h);
        let settings_btn = Rect::new(header.right() - 34.0, header.y + 11.0, 34.0, 34.0);
        let view_btn = Rect::new(settings_btn.x - 8.0 - 34.0, header.y + 11.0, 34.0, 34.0);
        let search_w = 200.0_f32.min((header.w * 0.32).max(120.0));
        let search = Rect::new(view_btn.x - 10.0 - search_w, header.y + 12.0, search_w, 32.0);
        let back = Rect::new(clock.right() + 6.0, header.y + 12.0, 32.0, 32.0);

        // 面包屑
        let mut crumbs = [(Rect::default(), 0usize); 4];
        let crumb_area_x = back.right() + 6.0;
        let crumb_area_w = (search.x - 8.0 - crumb_area_x).max(0.0);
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
        let mut cx_pos = crumb_area_x;
        let mut crumb_count = 0usize;
        let fs = 13.0;
        for (i, part) in parts.iter().enumerate().take(4) {
            let tw = text_width(part, fs).min(140.0) + 10.0;
            if cx_pos + tw > crumb_area_x + crumb_area_w {
                break;
            }
            crumbs[crumb_count] = (Rect::new(cx_pos, header.y + 12.0, tw, 32.0), i);
            crumb_count += 1;
            cx_pos += tw + 10.0;
            if cx_pos > crumb_area_x + crumb_area_w {
                break;
            }
        }

        let body_y = header.bottom() + 12.0;
        let sidebar = Rect::new(PAD, body_y, SIDEBAR_W, (h - body_y - PAD).max(60.0));
        let mut category_rows = Vec::new();
        let mut cy = sidebar.y + 4.0;
        let rows: Vec<(String, usize)> = {
            let mut r = vec![("全部".to_string(), 0usize)];
            r.extend(self.categories.iter().cloned());
            r
        };
        for (name, _cnt) in rows {
            if cy + CAT_ROW_H > sidebar.bottom() - 40.0 {
                break;
            }
            category_rows.push((name, Rect::new(sidebar.x + 2.0, cy, sidebar.w - 4.0, CAT_ROW_H)));
            cy += CAT_ROW_H + CAT_GAP;
        }
        let add_cat = Rect::new(sidebar.x + 2.0, sidebar.bottom() - 34.0, sidebar.w - 4.0, 32.0);

        let content = Rect::new(
            sidebar.right() + GAP,
            body_y,
            (w - (sidebar.right() + GAP) - PAD).max(80.0),
            (h - body_y - PAD).max(60.0),
        );

        let icon_size = (64.0 * (self.cfg.scale as f32 / 80.0)).clamp(40.0, 88.0);
        let card_w = icon_size + 64.0;
        let card_h = icon_size + 56.0;
        let gap = 18.0;
        let cols = (((content.w + gap) / (card_w + gap)).floor() as usize).max(1);
        let list_row_h = 58.0;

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
                let x = content.x + 6.0 + col as f32 * (card_w + gap);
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

        // 菜单几何
        let menu_rect = self.menu.as_ref().map(|m| {
            let w_m = 196.0;
            let row_h = 32.0;
            let h_m = 10.0 + m.items.len() as f32 * row_h;
            let x = m.pos.0.min((w - w_m - 6.0).max(0.0)).max(6.0);
            let y = m.pos.1.min((h - h_m - 6.0).max(0.0)).max(6.0);
            Rect::new(x, y, w_m, h_m)
        });

        // 设置面板
        let mut settings_widgets = Vec::new();
        let settings_panel = Rect::new(
            (w - PAD - 372.0).max(PAD),
            PAD,
            372.0,
            (h - PAD * 2.0).max(100.0),
        );
        let mut settings_max_scroll = 0.0_f32;
        if self.settings_open {
            settings_widgets = self.build_settings_widgets(settings_panel);
            let last_bottom = settings_widgets
                .iter()
                .map(|w| w.rect.bottom())
                .fold(0.0_f32, f32::max);
            settings_max_scroll = (last_bottom - (settings_panel.bottom() - 14.0)).max(0.0);
        }

        // 对话框
        let dialog_box = self
            .dialog
            .as_ref()
            .map(|d| crate::actions::dialog_box_rect(&d.kind, w, h));

        Layout {
            w,
            h,
            header,
            clock,
            back,
            search,
            view_btn,
            settings_btn,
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

    fn build_settings_widgets(&self, panel: Rect) -> Vec<SettingsWidget> {
        let mut out = Vec::new();
        let mut y = panel.y + 54.0;
        let x = panel.x + 16.0;
        let w = panel.w - 32.0;
        let row_h = 34.0;
        let gap = 8.0;
        let push_section = |out: &mut Vec<SettingsWidget>, y: &mut f32, title: &str| {
            out.push(SettingsWidget {
                rect: Rect::new(x, *y, w, 26.0),
                chips: Vec::new(),
                kind: SettingsWidgetKind::Section(title.to_string()),
            });
            *y += 26.0 + 4.0;
        };
        let cfg = &self.cfg;
        push_section(&mut out, &mut y, "外观");
        out.push(SettingsWidget {
            rect: Rect::new(x, y, w, row_h),
            chips: vec![
                (
                    Rect::new(x + 92.0, y + 3.0, 78.0, 28.0),
                    "浅色".into(),
                    SettingsAction::SetTheme("light".into()),
                    cfg.theme != "dark",
                ),
                (
                    Rect::new(x + 176.0, y + 3.0, 78.0, 28.0),
                    "深色".into(),
                    SettingsAction::SetTheme("dark".into()),
                    cfg.theme == "dark",
                ),
            ],
            kind: SettingsWidgetKind::Chips { label: "主题".into(), chips: Vec::new() },
        });
        y += row_h + gap;
        out.push(SettingsWidget {
            rect: Rect::new(x, y, w, row_h),
            chips: vec![
                (
                    Rect::new(x + 92.0, y + 3.0, 78.0, 28.0),
                    "网格".into(),
                    SettingsAction::SetView("block".into()),
                    self.view == ViewMode::Grid,
                ),
                (
                    Rect::new(x + 176.0, y + 3.0, 78.0, 28.0),
                    "列表".into(),
                    SettingsAction::SetView("list".into()),
                    self.view == ViewMode::List,
                ),
            ],
            kind: SettingsWidgetKind::Chips { label: "视图".into(), chips: Vec::new() },
        });
        y += row_h + gap;
        out.push(SettingsWidget {
            rect: Rect::new(x, y, w, row_h),
            chips: vec![
                (
                    Rect::new(x + 92.0, y + 3.0, 26.0, 28.0),
                    "−".into(),
                    SettingsAction::Scale(-10.0),
                    false,
                ),
                (
                    Rect::new(x + 150.0, y + 3.0, 26.0, 28.0),
                    "+".into(),
                    SettingsAction::Scale(10.0),
                    false,
                ),
            ],
            kind: SettingsWidgetKind::InputRow { label: format!("界面缩放  {}%", cfg.scale.round() as i32) },
        });
        y += row_h + gap;

        push_section(&mut out, &mut y, "窗口");
        out.push(SettingsWidget {
            rect: Rect::new(x, y, w, row_h),
            chips: vec![
                (Rect::new(x + 78.0, y + 3.0, 56.0, 28.0), "左下".into(), SettingsAction::SetPos("1".into()), cfg.out_pos == "1"),
                (Rect::new(x + 138.0, y + 3.0, 56.0, 28.0), "左上".into(), SettingsAction::SetPos("2".into()), cfg.out_pos == "2"),
                (Rect::new(x + 198.0, y + 3.0, 60.0, 28.0), "正下".into(), SettingsAction::SetPos("3".into()), cfg.out_pos == "3"),
                (Rect::new(x + 262.0, y + 3.0, 60.0, 28.0), "正上".into(), SettingsAction::SetPos("4".into()), cfg.out_pos == "4"),
            ],
            kind: SettingsWidgetKind::Chips { label: "呼出位置".into(), chips: Vec::new() },
        });
        y += row_h + gap;
        out.push(SettingsWidget {
            rect: Rect::new(x, y, w, row_h),
            chips: vec![
                (Rect::new(x + 78.0, y + 3.0, 58.0, 28.0), "角落".into(), SettingsAction::SetTrigger("1".into()), cfg.cf_type == "1"),
                (Rect::new(x + 140.0, y + 3.0, 84.0, 28.0), "Win+Shift".into(), SettingsAction::SetTrigger("2".into()), cfg.cf_type == "2"),
                (Rect::new(x + 228.0, y + 3.0, 78.0, 28.0), "Win+Esc".into(), SettingsAction::SetTrigger("3".into()), cfg.cf_type == "3"),
                (Rect::new(x + 310.0, y + 3.0, 48.0, 28.0), "自定义".into(), SettingsAction::SetTrigger("4".into()), cfg.cf_type == "4"),
            ],
            kind: SettingsWidgetKind::Chips { label: "触发方式".into(), chips: Vec::new() },
        });
        y += row_h + gap;
        if cfg.cf_type == "4" {
            out.push(SettingsWidget {
                rect: Rect::new(x, y, w, 32.0),
                chips: vec![(
                    Rect::new(x + 262.0, y + 2.0, 84.0, 28.0),
                    "应用".into(),
                    SettingsAction::ApplyHotkey,
                    false,
                )],
                kind: SettingsWidgetKind::InputRow { label: "组合热键".into() },
            });
            y += 32.0 + gap;
        }
        out.push(SettingsWidget {
            rect: Rect::new(x, y, w, row_h),
            chips: vec![
                (Rect::new(x + 92.0, y + 3.0, 96.0, 28.0), "移出窗口".into(), SettingsAction::SetOutType("1".into()), cfg.out_cf_type == "1"),
                (Rect::new(x + 192.0, y + 3.0, 96.0, 28.0), "窗口失焦".into(), SettingsAction::SetOutType("2".into()), cfg.out_cf_type == "2"),
            ],
            kind: SettingsWidgetKind::Chips { label: "收起方式".into(), chips: Vec::new() },
        });
        y += row_h + gap;
        out.push(SettingsWidget {
            rect: Rect::new(x, y, w, row_h),
            chips: vec![
                (Rect::new(x + 92.0, y + 3.0, 64.0, 28.0), "严格".into(), SettingsAction::SetCornerSize("1".into()), cfg.corner_size == "1"),
                (Rect::new(x + 160.0, y + 3.0, 64.0, 28.0), "中等".into(), SettingsAction::SetCornerSize("2".into()), cfg.corner_size == "2"),
                (Rect::new(x + 228.0, y + 3.0, 64.0, 28.0), "宽松".into(), SettingsAction::SetCornerSize("3".into()), cfg.corner_size == "3"),
            ],
            kind: SettingsWidgetKind::Chips { label: "热区灵敏度".into(), chips: Vec::new() },
        });
        y += row_h + gap;

        // 开关（2 列）
        let toggle_w = (w - 10.0) / 2.0;
        out.push(SettingsWidget {
            rect: Rect::new(x, y, toggle_w, 30.0),
            chips: Vec::new(),
            kind: SettingsWidgetKind::Toggle { label: "显示隐藏文件".into(), on: cfg.show_hidden_file, action: SettingsAction::ToggleHidden },
        });
        out.push(SettingsWidget {
            rect: Rect::new(x + toggle_w + 10.0, y, toggle_w, 30.0),
            chips: Vec::new(),
            kind: SettingsWidgetKind::Toggle { label: "显示系统项".into(), on: cfg.show_sys_app, action: SettingsAction::ToggleSysApps },
        });
        y += 36.0;
        out.push(SettingsWidget {
            rect: Rect::new(x, y, toggle_w, 30.0),
            chips: Vec::new(),
            kind: SettingsWidgetKind::Toggle { label: "全屏防打扰".into(), on: cfg.fdr, action: SettingsAction::ToggleFdr },
        });
        out.push(SettingsWidget {
            rect: Rect::new(x + toggle_w + 10.0, y, toggle_w, 30.0),
            chips: Vec::new(),
            kind: SettingsWidgetKind::Toggle { label: "开机自启".into(), on: cfg.auto_start, action: SettingsAction::ToggleAutoStart },
        });
        y += 36.0;
        out.push(SettingsWidget {
            rect: Rect::new(x, y, toggle_w, 30.0),
            chips: Vec::new(),
            kind: SettingsWidgetKind::Toggle { label: "全屏面板".into(), on: cfg.full_screen, action: SettingsAction::ToggleFullscreen },
        });
        out.push(SettingsWidget {
            rect: Rect::new(x + toggle_w + 10.0, y, toggle_w, 30.0),
            chips: Vec::new(),
            kind: SettingsWidgetKind::Toggle { label: "毛玻璃".into(), on: cfg.blur_bg, action: SettingsAction::ToggleBlur },
        });
        y += 40.0;

        out.push(SettingsWidget {
            rect: Rect::new(x, y, 128.0, 30.0),
            chips: Vec::new(),
            kind: SettingsWidgetKind::Button { label: "清空图标缓存".into(), action: SettingsAction::ClearCache, danger: false },
        });
        out.push(SettingsWidget {
            rect: Rect::new(x, y + 40.0, w, 22.0),
            chips: Vec::new(),
            kind: SettingsWidgetKind::Text(format!("TidyDesk v{} · Rust + GPUI", config::APP_VERSION)),
        });
        out
    }

    /// 根据配置重新加载配置/分类/当前目录内容。
    pub fn reload_all(&mut self) {
        self.cfg = config::get();
        self.palette = Palette::for_theme(&self.cfg.theme);
        self.view = if self.cfg.view == "list" { ViewMode::List } else { ViewMode::Grid };
        self.load_categories();
        self.reload_items();
    }
}
