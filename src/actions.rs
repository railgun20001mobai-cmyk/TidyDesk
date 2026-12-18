//! 业务动作：分类/应用组/文件操作/菜单执行/对话框确认/设置项应用/拖拽重排。

use gpui::*;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::app::*;
use crate::config;
use crate::files::{self, FileItem, ItemKind, NewFileKind};
use crate::win32;

// ===== 对话框几何（渲染与点击命中共用） =====

#[derive(Clone, Debug, Default)]
pub struct DialogUI {
    pub box_rect: Rect,
    pub input: Option<Rect>,
    pub search: Option<Rect>,
    pub list: Option<Rect>,
    pub cancel: Rect,
    pub confirm: Rect,
    pub secondary: Option<Rect>,
    pub delete: Option<Rect>,
    pub close: Option<Rect>,
}

pub fn new_file_kind_label(kind: NewFileKind) -> &'static str {
    match kind {
        NewFileKind::Docx => "Word 文档 (.docx)",
        NewFileKind::Xlsx => "Excel 表格 (.xlsx)",
        NewFileKind::Pptx => "PPT 演示 (.pptx)",
        NewFileKind::Txt => "文本文件 (.txt)",
        NewFileKind::Folder => "文件夹",
    }
}

pub fn next_new_file_kind(kind: NewFileKind) -> NewFileKind {
    match kind {
        NewFileKind::Docx => NewFileKind::Xlsx,
        NewFileKind::Xlsx => NewFileKind::Pptx,
        NewFileKind::Pptx => NewFileKind::Txt,
        NewFileKind::Txt => NewFileKind::Folder,
        NewFileKind::Folder => NewFileKind::Docx,
    }
}

/// 对话框尺寸全部按原版 CSS（px）× 缩放比 z 计算
pub fn dialog_box_rect(kind: &DialogKind, w: f32, h: f32, z: f32) -> Rect {
    let (bw, bh): (f32, f32) = match kind {
        DialogKind::NewCategory { .. } | DialogKind::EditCategory { .. } => {
            ((600.0 * z).min(w * 0.90), (h * 0.90).min(h - 16.0 * z))
        }
        DialogKind::GroupView { items, .. } => {
            let bw = (700.0 * z).min(w * 0.70);
            let header_h = 54.0 * z;
            let body_pad = 20.0 * z;
            let gap = 15.0 * z;
            let min_w = 120.0 * z;
            let cols = (((bw - body_pad * 2.0 + gap) / (min_w + gap)).floor() as usize).max(1);
            let rows = (items.len() + cols - 1) / cols;
            let inner = if items.is_empty() {
                // 空组：loading-indicator 上下 padding 20px + 文本行高（实测比 14px 行高多约 10px）
                50.0 * z + 20.0 * z
            } else {
                rows as f32 * (156.0 * z + gap) - gap
            };
            let bh = (header_h + body_pad * 2.0 + inner).min(h * 0.80);
            (bw, bh.max(100.0 * z))
        }
        DialogKind::DeleteFile { .. } => ((500.0 * z).min(w * 0.90), 184.0 * z),
        DialogKind::ConfirmDeleteGroup { .. } => ((460.0 * z).min(w * 0.90), 250.0 * z),
        DialogKind::Rename { .. }
        | DialogKind::GroupRename { .. }
        | DialogKind::NewFile { .. }
        | DialogKind::NewGroup { .. } => ((500.0 * z).min(w * 0.90), 207.0 * z),
        DialogKind::About => (380.0 * z, 200.0 * z),
    };
    let bw = bw.min((w - 20.0).max(160.0));
    let bh = bh.min((h - 20.0).max(100.0));
    Rect::new(((w - bw) * 0.5).round(), ((h - bh) * 0.5).round(), bw, bh)
}

pub fn dialog_ui(kind: &DialogKind, w: f32, h: f32, z: f32) -> DialogUI {
    let b = dialog_box_rect(kind, w, h, z);
    let mut ui = DialogUI {
        box_rect: b,
        ..Default::default()
    };
    let btn_font = 14.0 * z;
    let btn_h = 36.0 * z;
    let btn_w = |label: &str, px: f32| text_width(label, btn_font) + px * 2.0 * z;
    match kind {
        DialogKind::NewCategory { .. } | DialogKind::EditCategory { .. } => {
            let pad_x = 20.0 * z;
            let header_h = 108.0 * z;
            let footer_h = 66.0 * z;
            let body_pad = 20.0 * z;
            ui.input = Some(Rect::new(
                b.x + pad_x,
                b.y + 56.0 * z,
                b.w - pad_x * 2.0,
                33.0 * z,
            ));
            ui.search = Some(Rect::new(
                b.right() - 20.0 * z - 168.0 * z,
                b.y + 15.0 * z,
                168.0 * z,
                30.0 * z,
            ));
            let list_y = b.y + header_h + body_pad;
            ui.list = Some(Rect::new(
                b.x + pad_x,
                list_y,
                b.w - pad_x * 2.0,
                (b.bottom() - footer_h - body_pad - list_y).max(40.0 * z),
            ));
            let by = b.bottom() - 15.0 * z - btn_h;
            let cw = btn_w("确认", 20.0);
            let dw = btn_w("删除", 20.0);
            let xw = btn_w("取消", 20.0);
            ui.confirm = Rect::new(b.right() - pad_x - cw, by, cw, btn_h);
            if matches!(kind, DialogKind::EditCategory { .. }) {
                let d = Rect::new(ui.confirm.x - 10.0 * z - dw, by, dw, btn_h);
                ui.delete = Some(d);
                ui.cancel = Rect::new(d.x - 10.0 * z - xw, by, xw, btn_h);
            } else {
                ui.cancel = Rect::new(ui.confirm.x - 10.0 * z - xw, by, xw, btn_h);
            }
        }
        DialogKind::GroupView { .. } => {
            ui.close = Some(Rect::new(
                b.right() - 20.0 * z - 28.0 * z,
                b.y + 13.0 * z,
                28.0 * z,
                28.0 * z,
            ));
        }
        DialogKind::DeleteFile { .. } => {
            let labels = ["取消", "彻底删除", "移到回收站"];
            let ws: Vec<f32> = labels.iter().map(|l| btn_w(l, 25.0)).collect();
            let gap = 15.0 * z;
            let total = ws.iter().sum::<f32>() + gap * 2.0;
            let y = b.bottom() - 30.0 * z - btn_h;
            let x0 = b.x + (b.w - total) * 0.5;
            ui.cancel = Rect::new(x0, y, ws[0], btn_h);
            ui.confirm = Rect::new(x0 + ws[0] + gap, y, ws[1], btn_h);
            ui.secondary = Some(Rect::new(x0 + ws[0] + ws[1] + gap * 2.0, y, ws[2], btn_h));
        }
        DialogKind::ConfirmDeleteGroup { .. } => {
            let cw = btn_w("解散组", 25.0);
            let xw = btn_w("取消", 25.0);
            let gap = 15.0 * z;
            let y = b.bottom() - 30.0 * z - btn_h;
            ui.confirm = Rect::new(b.right() - 30.0 * z - cw, y, cw, btn_h);
            ui.cancel = Rect::new(ui.confirm.x - gap - xw, y, xw, btn_h);
        }
        DialogKind::Rename { .. }
        | DialogKind::GroupRename { .. }
        | DialogKind::NewFile { .. }
        | DialogKind::NewGroup { .. } => {
            let pad = 30.0 * z;
            ui.input = Some(Rect::new(b.x + pad, b.y + 72.0 * z, b.w - pad * 2.0, 44.0 * z));
            let cw = btn_w("确认", 20.0);
            let xw = btn_w("取消", 20.0);
            let gap = 10.0 * z;
            let y = b.bottom() - pad - btn_h;
            ui.confirm = Rect::new(b.right() - pad - cw, y, cw, btn_h);
            ui.cancel = Rect::new(ui.confirm.x - gap - xw, y, xw, btn_h);
        }
        DialogKind::About => {
            ui.confirm = Rect::new(b.right() - 24.0 * z - 84.0 * z, b.bottom() - 24.0 * z - 32.0 * z, 84.0 * z, 32.0 * z);
            ui.cancel = ui.confirm;
        }
    }
    ui
}

/// 分类编辑对话框中的可见行：(路径, 显示名, 是否选中, 行矩形)
pub fn category_dialog_rows(
    app: &TidyApp,
    selected: &HashSet<String>,
    scroll: f32,
    list_rect: Rect,
    z: f32,
) -> Vec<(String, String, bool, Rect)> {
    let q = app.category_search.trim().to_lowercase();
    let mut all: Vec<&FileItem> = app
        .items
        .iter()
        .filter(|it| q.is_empty() || it.matches(&q))
        .collect();
    // 已选中的排最前
    all.sort_by_key(|it| if selected.contains(&it.file_path) { 0 } else { 1 });
    let pitch = 54.0 * z;
    let row_h = 44.0 * z;
    let mut out = Vec::new();
    for (i, it) in all.iter().enumerate() {
        let y = list_rect.y + i as f32 * pitch - scroll;
        let r = Rect::new(list_rect.x, y, list_rect.w, row_h);
        out.push((
            it.file_path.clone(),
            if it.file_name.is_empty() { it.full_name.clone() } else { it.file_name.clone() },
            selected.contains(&it.file_path),
            r,
        ));
    }
    out
}

/// 分类对话框过滤后的条目数（用于滚动范围计算）
pub fn category_dialog_row_count(app: &TidyApp) -> usize {
    let q = app.category_search.trim().to_lowercase();
    if q.is_empty() {
        app.items.len()
    } else {
        app.items.iter().filter(|it| it.matches(&q)).count()
    }
}

// ===== 配置与分类 =====

impl TidyApp {
    pub fn refresh_cfg_only(&mut self) {
        self.cfg = config::get();
        self.palette = crate::theme::Palette::for_config(&self.cfg);
        self.view = if self.cfg.view == "list" { ViewMode::List } else { ViewMode::Grid };
    }

    /// 文本输入组件的字号随界面缩放同步（GPUI 的 TextInput 内部按 px 绘制）
    pub fn sync_input_fonts(&mut self, cx: &mut Context<Self>) {
        let z = (self.cfg.scale as f32 / 100.0).clamp(0.5, 1.3);
        let targets = [14.0 * z, 16.0 * z, 14.0 * z];
        let entities = [
            self.search_input.clone(),
            self.dialog_input.clone(),
            self.dialog_search_input.clone(),
        ];
        let mut changed = false;
        for (ent, target) in entities.iter().zip(targets.iter()) {
            let cur = ent.read(cx).font_size;
            if (cur - *target).abs() > 0.05 {
                let t = *target;
                ent.update(cx, |i, _| i.set_font_size(t));
                changed = true;
            }
        }
        if changed {
            cx.notify();
        }
    }

    pub fn load_categories(&mut self) {
        let dir = config::default_dir_key();
        let classes = config::read_classes();
        let map = classes
            .get(&dir)
            .and_then(|v| v.as_object())
            .cloned()
            .unwrap_or_default();
        let mut order = self.cfg.class_order.clone();
        if order.is_empty() {
            order = map.keys().cloned().collect();
        } else {
            order.retain(|k| map.contains_key(k));
            for k in map.keys() {
                if !order.contains(k) {
                    order.push(k.clone());
                }
            }
        }
        let cats: Vec<(String, usize)> = order
            .into_iter()
            .filter_map(|k| {
                map.get(&k)
                    .map(|v| (k.clone(), v.as_array().map(|a| a.len()).unwrap_or(0)))
            })
            .collect();
        self.categories = cats;
        if self.current_class != "全部" && !self.categories.iter().any(|(n, _)| n == &self.current_class) {
            self.current_class = "全部".to_string();
        }
        if self.display_class != "全部" && !self.categories.iter().any(|(n, _)| n == &self.display_class) {
            self.display_class = "全部".to_string();
        }
    }

    pub fn reload_items(&mut self) {
        // 配置可能刚被其他操作改过（排序、隐藏项、系统项等），重新取一份快照
        self.cfg = config::get();
        self.items = if let Some(cur) = self.dir_stack.last() {
            files::list_dir(&self.cfg, cur)
        } else {
            files::list_root(&self.cfg)
        };
        self.recompute_visible();
        // 清理已不存在的选中项
        let exist: HashSet<String> = self.items.iter().map(|i| i.file_path.clone()).collect();
        self.selected.retain(|p| exist.contains(p));
        if let Some(anchor) = &self.selection_anchor {
            if !exist.contains(anchor) {
                self.selection_anchor = None;
            }
        }
    }

    pub fn recompute_visible(&mut self) {
        let class_set: Option<HashSet<String>> = if self.display_class == "全部" {
            None
        } else {
            Some(self.class_member_paths(&self.display_class))
        };
        let q = self.search_query.trim().to_lowercase();
        let mut out = Vec::new();
        for (i, item) in self.items.iter().enumerate() {
            if let Some(set) = &class_set {
                if !set.contains(&item.file_path) {
                    continue;
                }
            }
            if !q.is_empty() && !item.matches(&q) {
                continue;
            }
            out.push(i);
        }
        self.visible = out;
    }

    pub fn class_member_paths(&self, class: &str) -> HashSet<String> {
        let dir = config::default_dir_key();
        let classes = config::read_classes();
        let mut out = HashSet::new();
        if let Some(arr) = classes
            .get(&dir)
            .and_then(|d| d.get(class))
            .and_then(|v| v.as_array())
        {
            for item in arr {
                if let Some(p) = item.get("filePath").and_then(|v| v.as_str()) {
                    out.insert(p.to_string());
                }
            }
        }
        out
    }

    pub fn current_dir_for_ops(&self) -> PathBuf {
        if let Some(cur) = self.dir_stack.last() {
            return PathBuf::from(cur);
        }
        if self.cfg.df_dir.is_empty() || self.cfg.df_dir == "desktop" {
            files::desktop_paths()
                .into_iter()
                .next()
                .unwrap_or_else(|| PathBuf::from("."))
        } else {
            PathBuf::from(&self.cfg.df_dir)
        }
    }

    pub fn current_order_key(&self) -> String {
        if let Some(cur) = self.dir_stack.last() {
            cur.clone()
        } else {
            files::root_key(&self.cfg)
        }
    }

    pub fn set_class(&mut self, name: String, cx: &mut Context<Self>) {
        self.set_class_dir(name, cx);
    }

    fn class_names(&self) -> Vec<String> {
        let mut names: Vec<String> = vec!["全部".into()];
        names.extend(self.categories.iter().map(|(n, _)| n.clone()));
        names
    }

    fn class_order_dir(&self, from: &str, to: &str, fallback: f32) -> f32 {
        let names = self.class_names();
        let a = names.iter().position(|n| n == from).unwrap_or(0);
        let b = names.iter().position(|n| n == to).unwrap_or(0);
        if b > a {
            1.0
        } else if b < a {
            -1.0
        } else {
            fallback
        }
    }

    /// 推进分类翻页：退场结束 → 应用过滤并开始进场；进场结束 → 清空状态。
    /// 返回 true 表示状态有推进（需要重绘）。
    pub fn advance_page_flip(&mut self) -> bool {
        let Some(flip) = self.page_flip.clone() else {
            return false;
        };
        let elapsed = flip.start.elapsed().as_secs_f32() * 1000.0;
        let dur = crate::motion::dur(flip.dur_ms);
        if elapsed < dur {
            return false;
        }
        match flip.phase {
            PageFlipPhase::Exit => {
                if self.display_class == self.current_class {
                    // 退场途中目标又切回原分类：从当前视觉状态直接淡入复位
                    let (a, dx) = flip.evaluate();
                    self.page_flip = Some(PageFlip {
                        phase: PageFlipPhase::Enter,
                        start: Instant::now(),
                        dir: flip.dir,
                        from_alpha: a,
                        from_dx: dx,
                        to_alpha: 1.0,
                        to_dx: 0.0,
                        dur_ms: crate::motion::DUR_PAGE_IN,
                    });
                } else {
                    let dir = self.class_order_dir(&self.display_class, &self.current_class, flip.dir);
                    // 真正的过滤在这里同步生效：退场已到 0 透明度，不会闪一帧旧内容
                    self.display_class = self.current_class.clone();
                    self.selected.clear();
                    self.scroll_y = 0.0;
                    self.sync_scroll_target();
                    self.recompute_visible();
                    self.page_flip = Some(PageFlip {
                        phase: PageFlipPhase::Enter,
                        start: Instant::now(),
                        dir,
                        from_alpha: 0.0,
                        from_dx: dir * 52.0,
                        to_alpha: 1.0,
                        to_dx: 0.0,
                        dur_ms: crate::motion::DUR_PAGE_IN,
                    });
                }
                true
            }
            PageFlipPhase::Enter => {
                self.page_flip = None;
                true
            }
        }
    }

    /// 切换分类（点击与滚轮共用）：原版“手机桌面翻页”两段式动效。
    /// 侧栏高亮与 current_class 立即步进（滚轮每个刻度都计数，不丢操作）；
    /// 主内容先让旧内容退场 132ms，再在退场结束点应用过滤，最后新内容进场 230ms。
    /// 退场期间收到新的切换请求时保持当前退场计时不重置，只更新最终目标；
    /// 进场期间被打断则从当前透明度/位移平滑切入退场，避免闪烁。
    pub fn set_class_dir(&mut self, name: String, cx: &mut Context<Self>) {
        self.menu = None;
        if self.current_class == name {
            return;
        }
        let names = self.class_names();
        let cur_i = names.iter().position(|n| n == &self.current_class).unwrap_or(0);
        let tgt_i = names.iter().position(|n| n == &name).unwrap_or(0);
        let dir = if tgt_i > cur_i {
            1.0
        } else if tgt_i < cur_i {
            -1.0
        } else {
            1.0
        };
        // 分类栏选中高亮框：在相邻分类间滑动；首尾循环切换时改为淡入，避免跨过整列
        let layout = self.compute_layout(self.view_w, self.view_h);
        let old_row_y = layout
            .category_rows
            .iter()
            .find(|(n, _)| n == &self.current_class)
            .map(|(_, r)| r.y);
        let new_row_y = layout
            .category_rows
            .iter()
            .find(|(n, _)| n == &name)
            .map(|(_, r)| r.y);
        let wrap = names.len() > 2
            && ((cur_i == 0 && tgt_i == names.len() - 1)
                || (cur_i == names.len() - 1 && tgt_i == 0));
        let (cur_y, cur_alpha) = if let Some(a) = &self.cat_anim {
            let e = crate::motion::ease_enter(crate::motion::progress_ms(
                a.start,
                crate::motion::DUR_CAT_HL,
            ));
            (
                a.from_y + (a.to_y - a.from_y) * e,
                a.from_alpha + (a.to_alpha - a.from_alpha) * e,
            )
        } else {
            (old_row_y.unwrap_or(0.0), 1.0)
        };
        self.cat_anim = if crate::motion::reduced_motion() {
            None
        } else {
            new_row_y.map(|ny| {
                let (from_y, from_alpha) = if wrap {
                    (ny, 0.0)
                } else if old_row_y.is_some() || self.cat_anim.is_some() {
                    (cur_y, cur_alpha)
                } else {
                    (ny, 0.0)
                };
                CatHighlightAnim {
                    start: Instant::now(),
                    from_y,
                    to_y: ny,
                    from_alpha,
                    to_alpha: 1.0,
                }
            })
        };
        self.current_class = name;
        self.selected.clear();
        if crate::motion::reduced_motion() {
            // 系统关闭动画：立即过滤生效
            self.page_flip = None;
            self.page_in = None;
            self.display_class = self.current_class.clone();
            self.scroll_y = 0.0;
            self.sync_scroll_target();
            self.recompute_visible();
        } else if let Some(flip) = self.page_flip.clone() {
            match flip.phase {
                PageFlipPhase::Exit => {
                    // 退场进行中：不重置退场计时，只在退场完成时应用最新目标
                }
                PageFlipPhase::Enter => {
                    // 进场被打断：从当前视觉状态平滑转入退场
                    let (cur_alpha, cur_dx) = flip.evaluate();
                    self.page_flip = Some(PageFlip {
                        phase: PageFlipPhase::Exit,
                        start: Instant::now(),
                        dir,
                        from_alpha: cur_alpha,
                        from_dx: cur_dx,
                        to_alpha: 0.0,
                        to_dx: -dir * 44.0,
                        dur_ms: crate::motion::DUR_PAGE_OUT,
                    });
                }
            }
        } else {
            self.page_in = None;
            self.page_flip = Some(PageFlip {
                phase: PageFlipPhase::Exit,
                start: Instant::now(),
                dir,
                from_alpha: 1.0,
                from_dx: 0.0,
                to_alpha: 0.0,
                to_dx: -dir * 44.0,
                dur_ms: crate::motion::DUR_PAGE_OUT,
            });
        }
        cx.notify();
    }

    pub fn navigate_into(&mut self, path: String, cx: &mut Context<Self>) {
        self.dir_stack.push(path);
        self.current_class = "全部".into();
        self.display_class = "全部".into();
        self.selected.clear();
        self.scroll_y = 0.0;
        self.sync_scroll_target();
        self.menu = None;
        self.page_flip = None;
        self.search_query.clear();
        self.search_input.update(cx, |i, cx| i.set_text_silent("", cx));
        self.reload_items();
        self.page_in = if crate::motion::reduced_motion() {
            None
        } else {
            Some(PageAnim {
                start: Instant::now(),
                from_alpha: 0.0,
                from_dx: 52.0,
                dur_ms: crate::motion::DUR_PAGE_IN,
            })
        };
        cx.notify();
    }

    pub fn go_up(&mut self, depth: usize, cx: &mut Context<Self>) {
        if depth >= self.dir_stack.len() {
            return;
        }
        let depth = depth.max(0);
        self.dir_stack.truncate(depth);
        self.current_class = "全部".into();
        self.display_class = "全部".into();
        self.selected.clear();
        self.scroll_y = 0.0;
        self.sync_scroll_target();
        self.menu = None;
        self.page_flip = None;
        self.reload_items();
        self.page_in = if crate::motion::reduced_motion() {
            None
        } else {
            Some(PageAnim {
                start: Instant::now(),
                from_alpha: 0.0,
                from_dx: -52.0,
                dur_ms: crate::motion::DUR_PAGE_IN,
            })
        };
        cx.notify();
    }

    pub fn item_at_visible(&self, v: usize) -> Option<&FileItem> {
        self.visible.get(v).and_then(|i| self.items.get(*i))
    }

    pub fn item_json(item: &FileItem) -> Value {
        let mut v = json!({
            "filePath": item.file_path,
            "fileName": item.file_name,
            "fileType": item.file_type,
            "ico": item.icon,
            "isGroup": item.is_group,
        });
        if let Some(o) = v.as_object_mut() {
            if !item.full_name.is_empty() {
                o.insert("file".into(), json!(item.full_name));
            }
            if item.starred {
                o.insert("cl".into(), json!(true));
            }
        }
        v
    }

    pub fn set_starred(&mut self, path: &str, star: bool, cx: &mut Context<Self>) {
        let mut cl = config::read_cl();
        if let Some(o) = cl.as_object_mut() {
            o.insert(path.to_string(), json!(star));
        }
        config::write_cl(&cl);
        self.reload_items();
        cx.notify();
    }

    // ===== 打开 / 导航 =====

    pub fn open_item(&mut self, visible_idx: usize, cx: &mut Context<Self>) {
        let Some(item) = self.item_at_visible(visible_idx).cloned() else {
            return;
        };
        if item.is_group {
            self.open_group_view(item.group_id.clone().unwrap_or_default(), item.file_name.clone(), cx);
            return;
        }
        if item.sys_app {
            // 原版 open_sysApp 不触发面板收起
            if let Some(clsid) = &item.clsid {
                win32::open_sys_folder(clsid);
            }
            return;
        }
        if item.kind == ItemKind::Dir {
            self.navigate_into(item.file_path.clone(), cx);
            return;
        }
        win32::shell_open(&item.file_path);
        // 仅“打开文件后收起窗口”开启时收起（对齐原版 open_file 接口）
        if self.cfg.of_s {
            self.hide_panel(cx);
        }
    }

    /// 双击条目：按原版 dbc_action 决定动作
    pub fn open_item_double(&mut self, visible_idx: usize, cx: &mut Context<Self>) {
        let Some(item) = self.item_at_visible(visible_idx).cloned() else {
            return;
        };
        if item.is_group {
            self.open_group_view(item.group_id.clone().unwrap_or_default(), item.file_name.clone(), cx);
            return;
        }
        if item.sys_app {
            if let Some(clsid) = &item.clsid {
                win32::open_sys_folder(clsid);
            }
            return;
        }
        if item.kind == ItemKind::Dir {
            if self.cfg.dbc_action == "1" {
                // 打开项目所在文件夹：用资源管理器打开文件夹本身
                win32::shell_open(&item.file_path);
                if self.cfg.of_s {
                    self.hide_panel(cx);
                }
            } else {
                self.navigate_into(item.file_path.clone(), cx);
            }
            return;
        }
        if self.cfg.dbc_action == "1" {
            win32::shell_show_in_explorer(&item.file_path);
        } else {
            win32::shell_open(&item.file_path);
        }
        if self.cfg.of_s {
            self.hide_panel(cx);
        }
    }

    pub fn open_path_direct(&mut self, path: &str, is_dir: bool, cx: &mut Context<Self>) {
        // 从组视图内打开时先关闭组视图（对齐原版 handleFileAction 的 closeGroup）
        if self.is_in_group_view() {
            self.dialog = None;
            self.dialog_error = None;
        }
        if is_dir {
            self.navigate_into(path.to_string(), cx);
        } else {
            win32::shell_open(path);
            if self.cfg.of_s {
                self.hide_panel(cx);
            }
        }
    }

    pub fn set_dialog(&mut self, kind: DialogKind) {
        self.dialog = Some(DialogState { kind });
        self.dialog_error = None;
        self.dialog_open_at = if crate::motion::reduced_motion() {
            None
        } else {
            Some(Instant::now())
        };
    }

    pub fn open_group_view(&mut self, gid: String, name: String, cx: &mut Context<Self>) {
        let items = files::group_contents(&gid);
        self.set_dialog(DialogKind::GroupView {
            gid,
            name,
            scroll: 0.0,
            selected: None,
            items,
        });
        self.menu = None;
        self.submenu_parent = None;
        self.settings_open = false;
        self.settings_closing_at = None;
        self.selected.clear();
        cx.notify();
    }

    pub fn refresh_group_view(&mut self) {
        if let Some(d) = self.dialog.as_mut() {
            if let DialogKind::GroupView { gid, items, .. } = &mut d.kind {
                *items = files::group_contents(gid);
            }
        }
    }

    // ===== 菜单构建 =====

    fn menu_def(label: &str, action: MenuAction) -> MenuItemDef {
        MenuItemDef {
            label: label.to_string(),
            action,
            disabled: false,
            submenu: Vec::new(),
        }
    }

    fn menu_def_sub(label: &str, action: MenuAction, submenu: Vec<MenuItemDef>) -> MenuItemDef {
        MenuItemDef {
            label: label.to_string(),
            action,
            disabled: false,
            submenu,
        }
    }

    /// 原版只在默认文件夹根目录显示“添加到组 / 新建组”
    fn at_default_root(&self) -> bool {
        self.dir_stack.is_empty()
    }

    pub fn show_menu_at(
        &mut self,
        pos: (f32, f32),
        items: Vec<MenuItemDef>,
        target: MenuTarget,
        group_gid: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.submenu_parent = None;
        self.menu_open_at = if crate::motion::reduced_motion() {
            None
        } else {
            Some(Instant::now())
        };
        self.menu_closing = None;
        self.menu = Some(MenuState {
            pos,
            items,
            menu_rect: Rect::default(),
            target,
            group_gid,
        });
        let layout = self.compute_layout(self.view_w, self.view_h);
        if let Some(m) = self.menu.as_mut() {
            m.menu_rect = layout.menu_rect.unwrap_or_default();
        }
        cx.notify();
    }

    pub fn open_item_menu(&mut self, visible_idx: usize, pos: (f32, f32), cx: &mut Context<Self>) {
        let Some(item) = self.item_at_visible(visible_idx).cloned() else {
            return;
        };
        let mut items = Vec::new();
        if item.is_group {
            let gid = item.group_id.clone().unwrap_or_default();
            items.push(Self::menu_def("打开组", MenuAction::OpenGroup(gid.clone())));
            items.push(Self::menu_def("重命名", MenuAction::RenameGroup(gid.clone())));
            items.push(Self::menu_def("解散组", MenuAction::DeleteGroup(gid.clone())));
            self.show_menu_at(pos, items, MenuTarget::Item(visible_idx), Some(gid), cx);
            return;
        }
        // 系统软件图标（此电脑/控制面板/回收站）：唯一可实现的“打开”与双击等价，无需右键菜单
        if item.sys_app {
            self.menu = None;
            self.submenu_parent = None;
            cx.notify();
            return;
        }
        items.push(Self::menu_def("打开", MenuAction::Open));
        items.push(Self::menu_def("打开文件所在位置", MenuAction::OpenLocation));
        items.push(Self::menu_def("复制", MenuAction::Copy));
        items.push(Self::menu_def("重命名", MenuAction::Rename));
        if item.edit_ico {
            items.push(Self::menu_def("恢复默认图标", MenuAction::RestoreIcon));
        } else {
            items.push(Self::menu_def("自定义图标", MenuAction::CustomIcon));
        }
        // 添加到组（带子菜单，仅默认文件夹根目录显示）
        if self.at_default_root() {
            let mut sub = Vec::new();
            if let Some(obj) = config::read_groups().as_object() {
                for (gid, g) in obj {
                    let gname = g.get("name").and_then(|v| v.as_str()).unwrap_or("应用组");
                    sub.push(Self::menu_def(gname, MenuAction::AddToGroup(gid.clone())));
                }
            }
            if sub.is_empty() {
                // 没有可加入的组时，直接在子菜单里新建组并自动把当前图标加入
                sub.push(Self::menu_def("新建组", MenuAction::NewGroup));
            }
            items.push(Self::menu_def_sub("添加到组", MenuAction::Close, sub));
        }
        items.push(Self::menu_def(
            "删除",
            MenuAction::DeleteFile { path: item.file_path.clone(), name: item.file_name.clone() },
        ));
        self.show_menu_at(pos, items, MenuTarget::Item(visible_idx), None, cx);
    }

    pub fn open_group_view_item_menu(&mut self, path: String, pos: (f32, f32), cx: &mut Context<Self>) {
        let Some(gid) = self.group_view_gid() else { return };
        let item = files::group_contents(&gid).into_iter().find(|i| i.file_path == path);
        let mut items = Vec::new();
        items.push(Self::menu_def("打开", MenuAction::Open));
        items.push(Self::menu_def("打开文件所在位置", MenuAction::OpenLocation));
        items.push(Self::menu_def("复制", MenuAction::Copy));
        items.push(Self::menu_def("重命名", MenuAction::Rename));
        let edit = item.as_ref().map(|i| i.edit_ico).unwrap_or(false);
        if edit {
            items.push(Self::menu_def("恢复默认图标", MenuAction::RestoreIcon));
        } else {
            items.push(Self::menu_def("自定义图标", MenuAction::CustomIcon));
        }
        items.push(Self::menu_def(
            "删除",
            MenuAction::DeleteFile {
                path: path.clone(),
                name: Path::new(&path)
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| path.clone()),
            },
        ));
        items.push(Self::menu_def(
            "从组中移除",
            MenuAction::RemoveFromGroup { gid: gid.clone(), path: path.clone() },
        ));
        self.show_menu_at(pos, items, MenuTarget::GroupViewItem(path), Some(gid), cx);
    }

    pub fn open_blank_menu(&mut self, pos: (f32, f32), cx: &mut Context<Self>) {
        let mut items = Vec::new();
        items.push(Self::menu_def("粘贴", MenuAction::Paste));
        items.push(Self::menu_def("新建", MenuAction::NewFile(NewFileKind::Docx)));
        if self.at_default_root() {
            items.push(Self::menu_def("新建组", MenuAction::NewGroup));
        }
        self.show_menu_at(pos, items, MenuTarget::Blank, None, cx);
    }

    pub fn is_in_group_view(&self) -> bool {
        matches!(self.dialog.as_ref().map(|d| &d.kind), Some(DialogKind::GroupView { .. }))
    }

    pub fn group_view_gid(&self) -> Option<String> {
        match self.dialog.as_ref().map(|d| &d.kind) {
            Some(DialogKind::GroupView { gid, .. }) => Some(gid.clone()),
            _ => None,
        }
    }

    pub fn execute_menu_action(&mut self, action: MenuAction, cx: &mut Context<Self>) {
        let target = self.menu.as_ref().map(|m| m.target.clone()).unwrap_or(MenuTarget::Blank);
        let group_gid_ctx = self.menu.as_ref().and_then(|m| m.group_gid.clone());
        self.menu = None;
        match action {
            MenuAction::Close => {}
            MenuAction::Open => match &target {
                MenuTarget::Item(v) => self.open_item(*v, cx),
                MenuTarget::GroupViewItem(path) => {
                    let is_dir = Path::new(path).is_dir();
                    self.open_path_direct(path, is_dir, cx);
                }
                _ => {}
            },
            MenuAction::OpenLocation => {
                if let Some(p) = self.target_real_path(&target) {
                    win32::shell_show_in_explorer(&p);
                }
            }
            MenuAction::Copy => {
                let paths: Vec<String> = if let Some(p) = self.target_path(&target) {
                    if self.selected.contains(&p) {
                        let mut v: Vec<String> = Vec::new();
                        for &vi in &self.visible {
                            let ip = &self.items[vi].file_path;
                            if self.selected.contains(ip) {
                                v.push(ip.clone());
                            }
                        }
                        if v.is_empty() { vec![p] } else { v }
                    } else {
                        vec![p]
                    }
                } else {
                    Vec::new()
                };
                if !paths.is_empty() {
                    win32::set_clipboard_files(&paths);
                    self.clipboard_paths = paths;
                    crate::logging::info("file", format!("copy: {} 项", self.clipboard_paths.len()));
                }
            }
            MenuAction::Rename => {
                if let Some(p) = self.target_path(&target) {
                    let prefill = match &target {
                        MenuTarget::Item(v) => self
                            .item_at_visible(*v)
                            .map(|i| i.file_name.clone())
                            .unwrap_or_default(),
                        _ => Path::new(&p)
                            .file_stem()
                            .map(|s| s.to_string_lossy().to_string())
                            .unwrap_or_default(),
                    };
                    self.open_rename_dialog(p, false, &prefill, cx);
                }
            }
            MenuAction::CustomIcon => {
                if let Some(p) = self.target_path(&target) {
                    self.start_pick_custom_icon(p);
                }
            }
            MenuAction::RestoreIcon => {
                if let Some(p) = self.target_path(&target) {
                    config::set_icon(&p, None);
                    self.reload_items();
                }
            }
            MenuAction::AddToGroup(gid) => {
                if let Some(p) = self.target_path(&target) {
                    let paths: Vec<String> = if self.selected.contains(&p) && self.selected.len() > 1 {
                        self.selected.iter().cloned().collect()
                    } else {
                        vec![p]
                    };
                    self.add_paths_to_group(&gid, &paths);
                    self.reload_items();
                }
            }
            MenuAction::RemoveFromGroup { gid, path } => {
                self.remove_path_from_group(&gid, &path);
                if self.is_in_group_view() {
                    self.refresh_group_view();
                } else {
                    self.reload_items();
                }
            }
            MenuAction::OpenGroup(gid) => {
                let name = config::read_groups()
                    .get(&gid)
                    .and_then(|g| g.get("name"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("应用组")
                    .to_string();
                self.open_group_view(gid, name, cx);
            }
            MenuAction::RenameGroup(gid) => {
                let name = config::read_groups()
                    .get(&gid)
                    .and_then(|g| g.get("name"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                self.open_group_rename_dialog(gid, &name, cx);
            }
            MenuAction::DeleteGroup(gid) => {
                let name = config::read_groups()
                    .get(&gid)
                    .and_then(|g| g.get("name"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("应用组")
                    .to_string();
                self.set_dialog(DialogKind::ConfirmDeleteGroup { gid: gid.clone(), name });
            }
            MenuAction::NewFile(kind) => {
                // 原版点“新建”先打开新建文件对话框
                self.set_dialog(DialogKind::NewFile { kind });
                self.needs_focus_root = true;
            }
            MenuAction::NewGroup => {
                // 从条目右键“添加到组 → 新建组”进入时，创建后自动把该条目加入新组
                let add_paths: Vec<String> = if let Some(p) = self.target_path(&target) {
                    let paths: Vec<String> = if self.selected.contains(&p) && self.selected.len() > 1 {
                        self.selected_paths_ordered()
                    } else {
                        vec![p]
                    };
                    paths
                        .into_iter()
                        .filter(|p| files::can_join_group(p))
                        .collect()
                } else {
                    Vec::new()
                };
                self.open_new_group_dialog(add_paths, cx);
            }
            MenuAction::Paste => {
                self.do_paste();
            }
            MenuAction::DeleteFile { path, name } => {
                self.set_dialog(DialogKind::DeleteFile { path, name });
            }
        }
        let _ = group_gid_ctx;
        cx.notify();
    }

    /// 原生文件/颜色选择对话框统一在后台线程弹出，结果通过事件队列回主线程。
    /// 不能在 GPUI 输入回调里同步调用：模态对话框会泵消息并与 16ms tick 的可变借用重入冲突导致卡死闪退。
    pub fn start_pick_custom_icon(&mut self, path: String) {
        if self.native_dialog_open {
            return;
        }
        self.native_dialog_open = true;
        let parent = self.hwnd().unwrap_or(0);
        std::thread::spawn(move || {
            let dlg = rfd::FileDialog::new()
                .set_title("选择自定义图标")
                .add_filter("图片", &["png", "jpg", "jpeg", "bmp", "gif", "webp", "ico"]);
            let dlg = if parent > 0 {
                dlg.set_parent(&crate::win32::DialogParent(parent))
            } else {
                dlg
            };
            let src = dlg.pick_file().map(|p| p.to_string_lossy().to_string());
            crate::events::push(crate::events::AppEvent::PickCustomIconDone { path, src });
        });
    }

    pub fn apply_custom_icon_result(&mut self, path: &str, src: Option<String>) {
        if let Some(src) = src {
            if let Some(out) = crate::icons::import_custom_icon(&src) {
                config::set_icon(path, Some(&out.to_string_lossy()));
                self.reload_items();
            }
        }
    }

    pub fn start_pick_default_dir(&mut self) {
        if self.native_dialog_open {
            return;
        }
        self.native_dialog_open = true;
        let parent = self.hwnd().unwrap_or(0);
        std::thread::spawn(move || {
            let dlg = rfd::FileDialog::new().set_title("选择默认文件夹");
            let dlg = if parent > 0 {
                dlg.set_parent(&crate::win32::DialogParent(parent))
            } else {
                dlg
            };
            let dir = dlg.pick_folder().map(|p| p.to_string_lossy().to_string());
            crate::events::push(crate::events::AppEvent::PickDefaultDirDone { dir });
        });
    }

    pub fn apply_default_dir_result(&mut self, dir: PathBuf) {
        let path = dir.to_string_lossy().to_string();
        let name = dir
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| path.clone());
        config::update("df_dir", json!(path));
        config::update("df_dir_name", json!(name));
        self.refresh_cfg_only();
        self.dir_stack.clear();
        self.current_class = "全部".into();
        self.display_class = "全部".into();
        self.page_flip = None;
        self.selected.clear();
        self.scroll_y = 0.0;
        self.sync_scroll_target();
        self.load_categories();
        self.reload_items();
    }

    pub fn start_pick_background(&mut self) {
        if self.native_dialog_open {
            return;
        }
        self.native_dialog_open = true;
        let parent = self.hwnd().unwrap_or(0);
        std::thread::spawn(move || {
            let dlg = rfd::FileDialog::new()
                .set_title("选择背景图片")
                .add_filter("图片", &["png", "jpg", "jpeg", "bmp", "webp"]);
            let dlg = if parent > 0 {
                dlg.set_parent(&crate::win32::DialogParent(parent))
            } else {
                dlg
            };
            let file = dlg.pick_file().map(|p| p.to_string_lossy().to_string());
            crate::events::push(crate::events::AppEvent::PickBackgroundDone { file });
        });
    }

    pub fn apply_background_result(&mut self, file: PathBuf) {
        let dir = config::data_dir().join("background");
        let _ = std::fs::create_dir_all(&dir);
        let ext = file
            .extension()
            .map(|e| e.to_string_lossy().to_string())
            .unwrap_or_else(|| "png".into());
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let dst = dir.join(format!("bg_{}.{}", now_ms, ext));
        if std::fs::copy(&file, &dst).is_ok() {
            let old = self.cfg.bg.clone();
            let path = dst.to_string_lossy().to_string();
            // 原版：选完图后 ms_ef 归零并自动切回「正常」背景模式
            config::update("use_bg", json!(true));
            config::update("bg", json!(path));
            config::update("ms_ef", json!(0));
            config::update("bgType", json!("1"));
            if !old.is_empty() && old != path {
                let old_p = std::path::Path::new(&old);
                if old_p.starts_with(&dir) {
                    let _ = std::fs::remove_file(old_p);
                }
            }
            self.refresh_cfg_only();
            self.bg_cache_key = None;
        }
    }

    fn target_path(&self, target: &MenuTarget) -> Option<String> {
        match target {
            MenuTarget::Item(v) => self.item_at_visible(*v).map(|i| i.file_path.clone()),
            MenuTarget::GroupViewItem(p) => Some(p.clone()),
            _ => None,
        }
    }

    /// “打开文件所在位置”优先使用快捷方式解析后的真实路径（对齐原版 realPath）
    fn target_real_path(&self, target: &MenuTarget) -> Option<String> {
        match target {
            MenuTarget::Item(v) => self
                .item_at_visible(*v)
                .map(|i| i.real_path.clone().unwrap_or_else(|| i.file_path.clone())),
            _ => self.target_path(target),
        }
    }

    pub fn add_paths_to_group(&mut self, gid: &str, paths: &[String]) {
        let mut groups = config::read_groups();
        let mut changed = false;
        if let Some(arr) = groups
            .get_mut(gid)
            .and_then(|g| g.get_mut("files"))
            .and_then(|v| v.as_array_mut())
        {
            for p in paths {
                // 系统软件伪条目与应用组伪路径不可加入应用组（右键菜单与拖拽统一在此拦截）
                if !files::can_join_group(p) {
                    continue;
                }
                if arr
                    .iter()
                    .any(|f| f.get("filePath").and_then(|v| v.as_str()) == Some(p.as_str()))
                {
                    continue;
                }
                let item = files::item_for_path(p);
                arr.push(Self::item_json(&item));
                changed = true;
            }
        }
        if changed {
            config::write_groups(&groups);
        }
    }

    pub fn remove_path_from_group(&mut self, gid: &str, path: &str) {
        let mut groups = config::read_groups();
        let mut changed = false;
        if let Some(arr) = groups
            .get_mut(gid)
            .and_then(|g| g.get_mut("files"))
            .and_then(|v| v.as_array_mut())
        {
            let before = arr.len();
            arr.retain(|f| f.get("filePath").and_then(|v| v.as_str()) != Some(path));
            changed = arr.len() != before;
        }
        if changed {
            config::write_groups(&groups);
        }
    }

    pub fn open_new_group_dialog(&mut self, add_paths: Vec<String>, cx: &mut Context<Self>) {
        self.set_dialog(DialogKind::NewGroup { add_paths });
        self.dialog_input.update(cx, |i, cx| {
            i.set_text_silent("", cx);
            i.set_placeholder_silent("输入新文件名", cx);
        });
        self.needs_focus_dialog = true;
        self.menu = None;
        self.submenu_parent = None;
        cx.notify();
    }

    pub fn create_group_with_name(&mut self, name: &str, add_paths: &[String], cx: &mut Context<Self>) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        let mut groups = config::read_groups();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let mut gid = format!("g{}", now);
        let mut i = 0;
        while groups.get(&gid).is_some() {
            i += 1;
            gid = format!("g{}_{}", now, i);
        }
        if let Some(o) = groups.as_object_mut() {
            o.insert(gid.clone(), json!({"name": name, "files": []}));
        }
        config::write_groups(&groups);
        if !add_paths.is_empty() {
            self.add_paths_to_group(&gid, add_paths);
        }
        config::add_file_to_class(&self.current_class, &format!("__group__:{}", gid), name);
        self.dialog = None;
        self.dialog_error = None;
        self.load_categories();
        self.reload_items();
        cx.notify();
    }

    pub fn do_paste(&mut self) {
        let target = self.current_dir_for_ops();
        let sources = if !self.clipboard_paths.is_empty() {
            self.clipboard_paths.clone()
        } else {
            win32::get_clipboard_files()
        };
        let mut n = 0;
        for src in sources {
            if files::copy_into(&src, &target).is_some() {
                n += 1;
            }
        }
        if n > 0 {
            crate::logging::info("file", format!("paste: {} 项 -> {}", n, target.display()));
            self.reload_items();
        }
    }

    // ===== 对话框开启 =====

    fn open_rename_dialog(&mut self, path: String, is_group: bool, prefill: &str, cx: &mut Context<Self>) {
        self.set_dialog(DialogKind::Rename { path, is_group });
        self.dialog_input.update(cx, |i, cx| {
            i.set_text_silent(prefill, cx);
            i.set_placeholder_silent("输入新文件名", cx);
        });
        self.needs_focus_dialog = true;
        self.menu = None;
        self.submenu_parent = None;
        cx.notify();
    }

    pub fn open_group_rename_dialog(&mut self, gid: String, prefill: &str, cx: &mut Context<Self>) {
        self.set_dialog(DialogKind::GroupRename { gid });
        self.dialog_input.update(cx, |i, cx| {
            i.set_text_silent(prefill, cx);
            i.set_placeholder_silent("输入新文件名", cx);
        });
        self.needs_focus_dialog = true;
        self.menu = None;
        self.submenu_parent = None;
        cx.notify();
    }

    pub fn open_new_category_dialog(&mut self, cx: &mut Context<Self>) {
        let selected = self.selected.clone();
        self.set_dialog(DialogKind::NewCategory { selected, scroll: 0.0 });
        self.dialog_input.update(cx, |i, cx| {
            i.set_text_silent("", cx);
            i.set_placeholder_silent("分类名", cx);
        });
        self.reset_category_search(cx);
        self.needs_focus_dialog = true;
        self.menu = None;
        self.submenu_parent = None;
        cx.notify();
    }

    pub fn open_edit_category_dialog(&mut self, name: &str, cx: &mut Context<Self>) {
        let selected = self.class_member_paths(name);
        self.set_dialog(DialogKind::EditCategory {
            original: name.to_string(),
            selected,
            scroll: 0.0,
        });
        self.dialog_input.update(cx, |i, cx| {
            i.set_text_silent(name, cx);
            i.set_placeholder_silent("分类名", cx);
        });
        self.reset_category_search(cx);
        self.needs_focus_dialog = true;
        self.menu = None;
        self.submenu_parent = None;
        cx.notify();
    }

    /// 清空分类对话框搜索框（每次打开/关闭都清，对齐原版）
    pub fn reset_category_search(&mut self, cx: &mut Context<Self>) {
        self.category_search.clear();
        self.dialog_search_input.update(cx, |i, cx| i.set_text_silent("", cx));
    }

    pub fn open_settings(&mut self, cx: &mut Context<Self>) {
        self.settings_open = true;
        self.settings_closing_at = None;
        self.settings_open_at = if crate::motion::reduced_motion() {
            None
        } else {
            Some(Instant::now())
        };
        self.settings_scroll = 0.0;
        self.menu = None;
        self.submenu_parent = None;
        self.dialog = None;
        self.select_popup = None;
        // 打开设置时清除底层图标/分类的候选悬停框及过渡动画
        self.hover = None;
        self.hover_anims.clear();
        self.ui_hover_anims.clear();
        cx.notify();
    }

    /// 开始关闭设置面板：保留 settings_open 以便渲染 180ms 退场淡出，结束后由 tick 清理
    pub fn begin_close_settings(&mut self, cx: &mut Context<Self>) {
        if !self.settings_open || self.settings_closing_at.is_some() {
            return;
        }
        if crate::motion::reduced_motion() {
            self.finish_close_settings();
        } else {
            self.settings_closing_at = Some(Instant::now());
            self.select_popup = None;
        }
        cx.notify();
    }

    pub fn finish_close_settings(&mut self) {
        self.settings_open = false;
        self.settings_closing_at = None;
        self.toggle_anims.clear();
        self.settings_scroll = 0.0;
        self.select_popup = None;
        self.needs_focus_root = true;
    }

    /// 在每次渲染前捕获关闭的菜单/对话框快照，用于淡出退场（所有关闭路径统一生效）
    pub fn sync_exit_snapshots(&mut self) {
        if let Some(menu) = &self.menu {
            self.menu_last_seen = Some((menu.clone(), self.submenu_parent));
            self.menu_closing = None;
        } else if let Some((menu, sub)) = self.menu_last_seen.take() {
            if self.visible_window && !crate::motion::reduced_motion() {
                self.menu_closing = Some((menu, sub, Instant::now()));
            }
        }
        if let Some(dlg) = &self.dialog {
            self.dialog_last_seen = Some(dlg.clone());
            self.dialog_closing = None;
        } else if let Some(dlg) = self.dialog_last_seen.take() {
            if self.visible_window && !crate::motion::reduced_motion() {
                self.dialog_closing = Some((dlg, Instant::now()));
            }
        }
    }

    pub fn close_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.reset_category_search(cx);
        self.dialog = None;
        self.dialog_error = None;
        self.needs_focus_dialog = false;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    // ===== 对话框确认 =====

    pub fn confirm_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dlg) = self.dialog.clone() else { return };
        match dlg.kind {
            DialogKind::Rename { path, is_group } => {
                let new_name = self.dialog_input.read(cx).text();
                if is_group {
                    // 兼容处理：按组重命名
                    return;
                }
                let old = PathBuf::from(&path);
                match files::rename_path(&old, &new_name) {
                    Ok(new_path) => {
                        self.replace_path_in_data(&path, &new_path, &new_name);
                        self.dialog = None;
                        self.dialog_error = None;
                        self.reload_items();
                        window.focus(&self.focus_handle, cx);
                        cx.notify();
                    }
                    Err(e) => {
                        self.dialog_error = Some(e);
                        cx.notify();
                    }
                }
            }
            DialogKind::GroupRename { gid } => {
                let new_name = self.dialog_input.read(cx).text().trim().to_string();
                if new_name.is_empty() {
                    self.dialog_error = Some("组名不能为空".into());
                    cx.notify();
                    return;
                }
                let mut groups = config::read_groups();
                if let Some(g) = groups.get_mut(&gid).and_then(|g| g.as_object_mut()) {
                    g.insert("name".into(), json!(new_name));
                }
                config::write_groups(&groups);
                config::rename_in_classes(&format!("__group__:{}", gid), &new_name);
                self.dialog = None;
                self.dialog_error = None;
                self.reload_items();
                window.focus(&self.focus_handle, cx);
                cx.notify();
            }
            DialogKind::NewGroup { add_paths } => {
                let name = self.dialog_input.read(cx).text();
                self.create_group_with_name(&name, &add_paths, cx);
                window.focus(&self.focus_handle, cx);
                cx.notify();
            }
            DialogKind::NewFile { kind } => {
                let dir = self.current_dir_for_ops();
                match files::create_new(&dir, kind) {
                    Ok(p) => {
                        crate::logging::info("file", format!("new: {}", p.display()));
                        self.dialog = None;
                        self.dialog_error = None;
                        self.reload_items();
                        window.focus(&self.focus_handle, cx);
                        cx.notify();
                    }
                    Err(e) => {
                        crate::logging::error("file", format!("新建失败: {e}"));
                        self.dialog_error = Some(format!("新建失败: {e}"));
                        cx.notify();
                    }
                }
            }
            DialogKind::NewCategory { selected, .. } => {
                let name = self.dialog_input.read(cx).text().trim().to_string();
                if name.is_empty() || name == "全部" || name == "all" {
                    self.dialog_error = Some("分类名不能为空".into());
                    cx.notify();
                    return;
                }
                if selected.is_empty() {
                    self.dialog_error = Some("请选择至少一个文件或文件夹".into());
                    cx.notify();
                    return;
                }
                let dir = config::default_dir_key();
                let mut classes = config::read_classes();
                let exists = classes
                    .get(&dir)
                    .and_then(|d| d.get(&name))
                    .is_some();
                if exists {
                    self.dialog_error = Some("同名分类已存在".into());
                    cx.notify();
                    return;
                }
                let files_json = self.build_selected_json(&selected);
                if let Some(obj) = classes.as_object_mut() {
                    let d = obj.entry(dir).or_insert_with(|| json!({}));
                    if let Some(dm) = d.as_object_mut() {
                        dm.insert(name.clone(), files_json);
                    }
                }
                config::write_classes(&classes);
                let mut order = self.cfg.class_order.clone();
                if !order.contains(&name) {
                    order.push(name.clone());
                }
                config::update("class_order", json!(order));
                self.refresh_cfg_only();
                self.load_categories();
                self.dialog = None;
                self.dialog_error = None;
                self.reload_items();
                window.focus(&self.focus_handle, cx);
                cx.notify();
            }
            DialogKind::EditCategory { original, selected, .. } => {
                let new_name = self.dialog_input.read(cx).text().trim().to_string();
                if new_name.is_empty() || new_name == "全部" || new_name == "all" {
                    self.dialog_error = Some("分类名不能为空".into());
                    cx.notify();
                    return;
                }
                if selected.is_empty() {
                    self.dialog_error = Some("请选择至少一个文件或文件夹".into());
                    cx.notify();
                    return;
                }
                let dir = config::default_dir_key();
                let mut classes = config::read_classes();
                let conflict = new_name != original
                    && classes
                        .get(&dir)
                        .and_then(|d| d.get(&new_name))
                        .is_some();
                if conflict {
                    self.dialog_error = Some("同名分类已存在".into());
                    cx.notify();
                    return;
                }
                let files_json = self.build_selected_json(&selected);
                if let Some(obj) = classes.as_object_mut() {
                    let d = obj.entry(dir).or_insert_with(|| json!({}));
                    if let Some(dm) = d.as_object_mut() {
                        if new_name != original {
                            dm.remove(&original);
                        }
                        dm.insert(new_name.clone(), files_json);
                    }
                }
                config::write_classes(&classes);
                let mut order = self.cfg.class_order.clone();
                if original != new_name {
                    if let Some(pos) = order.iter().position(|x| x == &original) {
                        order[pos] = new_name.clone();
                    } else if !order.contains(&new_name) {
                        order.push(new_name.clone());
                    }
                }
                config::update("class_order", json!(order));
                if self.current_class == original {
                    self.current_class = new_name.clone();
                }
                if self.display_class == original {
                    self.display_class = new_name.clone();
                }
                self.refresh_cfg_only();
                self.load_categories();
                self.dialog = None;
                self.dialog_error = None;
                self.reload_items();
                window.focus(&self.focus_handle, cx);
                cx.notify();
            }
            DialogKind::ConfirmDeleteGroup { gid, .. } => {
                let mut groups = config::read_groups();
                if let Some(o) = groups.as_object_mut() {
                    o.remove(&gid);
                }
                config::write_groups(&groups);
                let gp = format!("__group__:{}", gid);
                config::remove_file_from_classes(&gp);
                config::remove_path_from_orders(&gp);
                self.dialog = None;
                self.reload_items();
                window.focus(&self.focus_handle, cx);
                cx.notify();
            }
            DialogKind::DeleteFile { .. } | DialogKind::GroupView { .. } | DialogKind::About => {}
        }
    }

    /// 删除分类集合（不删文件），对应原版分类设置对话框的“删除”按钮
    pub fn delete_category_by_name(&mut self, name: &str) {
        let dir = config::default_dir_key();
        let mut classes = config::read_classes();
        if let Some(dm) = classes.get_mut(&dir).and_then(|v| v.as_object_mut()) {
            dm.remove(name);
        }
        config::write_classes(&classes);
        let mut order = self.cfg.class_order.clone();
        order.retain(|x| x != name);
        config::update("class_order", json!(order));
        if self.current_class == name {
            self.current_class = "全部".into();
        }
        if self.display_class == name {
            self.display_class = "全部".into();
        }
        self.page_flip = None;
        self.refresh_cfg_only();
        self.load_categories();
    }

    pub fn confirm_delete_file(&mut self, recycle: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dlg) = self.dialog.clone() else { return };
        let DialogKind::DeleteFile { path, .. } = dlg.kind else { return };
        let ok = if recycle {
            win32::move_to_recycle_bin(&path)
        } else {
            files::remove_permanently(Path::new(&path)).is_ok()
        };
        if ok {
            let dir = config::default_dir_key();
            let mut classes = config::read_classes();
            let mut dirty = false;
            if let Some(obj) = classes.as_object_mut() {
                for (_, map) in obj.iter_mut() {
                    if let Some(dm) = map.as_object_mut() {
                        for (_, list) in dm.iter_mut() {
                            if let Some(arr) = list.as_array_mut() {
                                let before = arr.len();
                                arr.retain(|x| x.get("filePath").and_then(|v| v.as_str()) != Some(path.as_str()));
                                if arr.len() != before {
                                    dirty = true;
                                }
                            }
                        }
                    }
                }
            }
            let _ = dir;
            if dirty {
                config::write_classes(&classes);
            }
            config::remove_path_from_orders(&path);
            self.dialog = None;
            self.reload_items();
            window.focus(&self.focus_handle, cx);
            crate::logging::info("file", format!("delete: {} (recycle={recycle})", path));
            cx.notify();
        } else {
            self.dialog_error = Some(if recycle {
                "移到回收站失败".into()
            } else {
                "删除失败".into()
            });
            cx.notify();
        }
    }

    fn build_selected_json(&self, selected: &HashSet<String>) -> Value {
        let mut arr = Vec::new();
        // 保持当前列表顺序
        for item in &self.items {
            if selected.contains(&item.file_path) {
                arr.push(Self::item_json(item));
            }
        }
        // 当前目录里没找到但本来就在分类里的（保留原条目）
        let present: HashSet<String> = self.items.iter().map(|i| i.file_path.clone()).collect();
        for p in selected {
            if !present.contains(p) {
                if let Ok(item) = std::fs::metadata(p) {
                    let _ = item;
                }
                arr.push(json!({"filePath": p, "fileName": Path::new(p).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(), "fileType": ""}));
            }
        }
        Value::Array(arr)
    }

    fn replace_path_in_data(&mut self, old: &str, new: &str, new_name: &str) {
        // 1. 分类里的引用
        let dir = config::default_dir_key();
        let mut classes = config::read_classes();
        let mut dirty = false;
        if let Some(obj) = classes.as_object_mut() {
            for (_, map) in obj.iter_mut() {
                if let Some(dm) = map.as_object_mut() {
                    for (_, list) in dm.iter_mut() {
                        if let Some(arr) = list.as_array_mut() {
                            for item in arr.iter_mut() {
                                if item.get("filePath").and_then(|v| v.as_str()) == Some(old) {
                                    if let Some(o) = item.as_object_mut() {
                                        o.insert("filePath".into(), json!(new));
                                        if !new_name.is_empty() {
                                            o.insert("fileName".into(), json!(new_name));
                                        }
                                        dirty = true;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        let _ = dir;
        if dirty {
            config::write_classes(&classes);
        }
        // 2. 排序表里的引用
        config::mutate(|cfg| {
            let mut changed = false;
            for arr in cfg.dir_order.values_mut() {
                for v in arr.iter_mut() {
                    if crate::order::item_path(v) == Some(old) {
                        *v = Value::String(new.to_string());
                        changed = true;
                    }
                }
            }
            changed
        });
    }

    // ===== 拖拽 / 排序 =====

    /// 当前显示顺序（返回 self.visible 下标列表）；拖动时把被拖条目移到 insert_at。
    pub fn display_order(&self) -> Vec<usize> {
        let n = self.visible.len();
        let base: Vec<usize> = (0..n).collect();
        let Some(press) = &self.press else { return base };
        if !press.dragging || press.insert_at.is_none() {
            return base;
        }
        if press.dragged_paths.is_empty() {
            return base;
        }
        let dragged_set: HashSet<&str> = press.dragged_paths.iter().map(|s| s.as_str()).collect();
        let mut dragged: Vec<usize> = Vec::new();
        let mut rest: Vec<usize> = Vec::new();
        for &v in &base {
            let p = self.visible.get(v).and_then(|i| self.items.get(*i)).map(|i| i.file_path.as_str());
            if p.map(|p| dragged_set.contains(p)).unwrap_or(false) {
                dragged.push(v);
            } else {
                rest.push(v);
            }
        }
        let at = press.insert_at.unwrap_or(rest.len()).min(rest.len());
        rest.splice(at..at, dragged);
        rest
    }

    /// 提交拖拽结果：按 preview 顺序重排 items 并保存 dir_order。
    /// 原版 FLIP 的视口裁剪：只对与内容视口相交（上下各扩 60px）的条目做补间
    pub fn flip_in_band(&self, layout: &Layout, y: f32, h: f32) -> bool {
        let z = (self.cfg.scale as f32 / 100.0).clamp(0.5, 1.3);
        let pad = 60.0 * z;
        y + h >= layout.content.y - pad && y <= layout.content.bottom() + pad
    }

    pub fn commit_drop(&mut self, cx: &mut Context<Self>) {
        let order = self.display_order();
        let n = self.visible.len();
        if order.len() != n || order.iter().enumerate().all(|(i, &v)| i == v) {
            return;
        }
        let dragged_paths: HashSet<String> = self
            .press
            .as_ref()
            .filter(|p| p.dragging)
            .map(|p| p.dragged_paths.iter().cloned().collect())
            .unwrap_or_default();
        let old_items = self.items.clone();
        let old_rects: Vec<(String, (f32, f32))> = {
            let layout = self.compute_layout(self.view_w, self.view_h);
            let mut v = Vec::new();
            for (pos, &vis_idx) in order.iter().enumerate() {
                if let Some(item) = old_items.get(self.visible[vis_idx]) {
                    if let Some(r) = layout.item_slot(pos) {
                        v.push((item.file_path.clone(), (r.x, r.y)));
                    }
                }
            }
            v
        };
        // 新可见顺序：按 order 排列的旧 item 下标
        let new_visible_items: Vec<usize> = order.iter().map(|&v| self.visible[v]).collect();
        let mut new_items = old_items.clone();
        let mut slots: Vec<usize> = self.visible.clone();
        slots.sort_unstable();
        for (slot, old_idx) in slots.iter().copied().zip(new_visible_items.iter().copied()) {
            new_items[slot] = old_items[old_idx].clone();
        }
        self.items = new_items;
        self.visible = slots;
        let all_paths: Vec<String> = self.items.iter().map(|i| i.file_path.clone()).collect();
        files::save_order(&self.current_order_key(), all_paths);
        // FLIP 动画：按路径记录旧矩形 -> 新位置偏移；只对视口内的条目建补间
        let new_layout = self.compute_layout(self.view_w, self.view_h);
        let reduced = crate::motion::reduced_motion();
        for (pos, &vis_idx) in order.iter().enumerate() {
            if let Some(item) = self.items.get(self.visible[pos]).cloned() {
                let _ = vis_idx;
                let Some(new_r) = new_layout.item_slot(pos) else { continue };
                if !self.flip_in_band(&new_layout, new_r.y, new_r.h) {
                    continue;
                }
                let is_dragged = dragged_paths.contains(&item.file_path);
                if is_dragged {
                    // 原版落位那一闪：视口内被拖放条目透明度 .3→1（缩放受 GPUI 限制未做）
                    if !reduced {
                        self.drop_flash.insert(item.file_path.clone(), Instant::now());
                    }
                } else if !reduced {
                    if let Some(old) = old_rects.iter().find(|(p, _)| p == &item.file_path) {
                        let dx = old.1 .0 - new_r.x;
                        let dy = old.1 .1 - new_r.y;
                        if dx.abs() > 0.5 || dy.abs() > 0.5 {
                            self.anims.insert(
                                item.file_path.clone(),
                                FlipAnim {
                                    dx,
                                    dy,
                                    start: Instant::now(),
                                    dur_ms: crate::motion::DUR_REORDER as u64,
                                },
                            );
                        }
                    }
                }
            }
        }
        cx.notify();
    }

    pub fn tick_drag_autoscroll(&mut self, cx: &mut Context<Self>, dirty: &mut bool) {
        let point = if let Some(p) = &self.press {
            if p.dragging {
                Some(p.last)
            } else {
                None
            }
        } else if let Some(m) = &self.marquee {
            Some(m.current)
        } else {
            None
        };
        let Some((px, py)) = point else { return };
        let layout = self.compute_layout(self.view_w, self.view_h);
        if layout.max_scroll <= 0.0 {
            return;
        }
        if px < layout.content.x || px > layout.content.right() {
            return;
        }
        let mut delta = 0.0;
        let top = layout.content.y;
        let bottom = layout.content.bottom();
        if py < top + 36.0 {
            delta = -((top + 36.0 - py) / 36.0).clamp(0.2, 1.0) * 18.0;
        } else if py > bottom - 36.0 {
            delta = ((py - (bottom - 36.0)) / 36.0).clamp(0.2, 1.0) * 18.0;
        }
        if delta != 0.0 {
            let new_scroll = (self.scroll_y + delta).clamp(0.0, layout.max_scroll);
            if (new_scroll - self.scroll_y).abs() > 0.1 {
                self.scroll_y = new_scroll;
                self.sync_scroll_target();
                *dirty = true;
                cx.notify();
            }
        }
    }

    pub fn update_scroll_clamp(&mut self) {
        let layout = self.compute_layout(self.view_w, self.view_h);
        self.scroll_y = self.scroll_y.clamp(0.0, layout.max_scroll);
        self.scroll_target = self.scroll_target.clamp(0.0, layout.max_scroll);
    }

    // ===== 设置项 =====

    pub fn apply_settings_action(&mut self, action: SettingsAction, cx: &mut Context<Self>) {
        match action {
            SettingsAction::Close => {
                self.finish_hotkey_capture(true, cx);
                self.begin_close_settings(cx);
            }
            SettingsAction::SetTheme(t) => {
                config::update("theme", json!(t));
                self.refresh_cfg_only();
            }
            SettingsAction::OpenSelect(_) => {}
            SettingsAction::SetSelect(key, next) => {
                self.apply_select_value(&key, &next, cx);
            }
            SettingsAction::SetScale(val) => {
                let new = val.clamp(40.0, 120.0).round();
                config::update("scale", json!(new));
                self.cfg.scale = new;
                self.update_scroll_clamp();
            }
            SettingsAction::SetBlurEffect(v) => {
                let strength = v.clamp(10, 100);
                let blur_effect = (100 - strength).clamp(0, 90);
                config::update("blur_effect", json!(blur_effect));
                self.cfg.blur_effect = blur_effect;
            }
            SettingsAction::SetMsEf(v) => {
                let v = v.clamp(0, 100);
                config::update("ms_ef", json!(v));
                self.cfg.ms_ef = v;
            }
            SettingsAction::ToggleHidden => {
                let v = !self.cfg.show_hidden_file;
                config::update("show_hidden_file", json!(v));
                self.refresh_cfg_only();
                self.reload_items();
            }
            SettingsAction::ToggleSysApps => {
                let v = !self.cfg.show_sys_app;
                config::update("show_sysApp", json!(v));
                self.refresh_cfg_only();
                self.reload_items();
            }
            SettingsAction::ToggleImgPre => {
                let v = !self.cfg.imgpre;
                config::update("imgpre", json!(v));
                self.refresh_cfg_only();
                self.reload_items();
            }
            SettingsAction::ToggleOfS => {
                let v = !self.cfg.of_s;
                config::update("of_s", json!(v));
                self.cfg.of_s = v;
            }
            SettingsAction::ToggleFdr => {
                let v = !self.cfg.fdr;
                config::update("fdr", json!(v));
                self.cfg.fdr = v;
            }
            SettingsAction::ToggleAutoStart => {
                let v = !self.cfg.auto_start;
                let ok = win32::set_autostart(v);
                crate::logging::info("autostart", format!("set {} ok={}", v, ok));
                if ok {
                    config::update("auto_start", json!(v));
                    self.cfg.auto_start = v;
                }
            }
            SettingsAction::ToggleAutoStartPriority => {
                let cur = self
                    .cfg
                    .extra
                    .get("auto_start_priority")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let v = !cur;
                config::update("auto_start_priority", json!(v));
                self.cfg.extra.insert("auto_start_priority".into(), json!(v));
            }
            SettingsAction::ToggleFullscreen => {
                let v = !self.cfg.full_screen;
                config::update("full_screen", json!(v));
                self.cfg.full_screen = v;
                self.reapply_window_rect();
            }
            SettingsAction::ToggleBlur => {
                let v = !self.cfg.blur_bg;
                config::update("blur_bg", json!(v));
                self.cfg.blur_bg = v;
            }
            SettingsAction::ClearCache => {
                crate::icons::clear_cache();
                crate::preview::clear_cache();
                self.bg_cache_key = None;
                self.reload_items();
            }
            SettingsAction::DefaultDirDesktop => {
                config::update("df_dir", json!("desktop"));
                config::update("df_dir_name", json!("桌面"));
                self.refresh_cfg_only();
                self.dir_stack.clear();
                self.current_class = "全部".into();
                self.display_class = "全部".into();
                self.page_flip = None;
                self.selected.clear();
                self.scroll_y = 0.0;
                self.sync_scroll_target();
                self.load_categories();
                self.reload_items();
            }
            SettingsAction::PickDefaultDir => {
                self.start_pick_default_dir();
            }
            SettingsAction::PickBackground => {
                self.start_pick_background();
            }
            SettingsAction::ResetBackground => {
                config::update("use_bg", json!(false));
                config::update("bg", json!(""));
                config::update("ms_ef", json!(50));
                self.refresh_cfg_only();
                self.bg_cache_key = None;
            }
            SettingsAction::FitWindow => {
                if self.fit_mode {
                    self.end_fit_window(cx);
                } else {
                    self.start_fit_window(cx);
                }
            }
        }
        cx.notify();
    }

    /// 设置下拉选中新值后落盘并执行对应后置逻辑
    pub fn apply_select_value(&mut self, key: &str, next: &str, cx: &mut Context<Self>) {
        config::update(key, json!(next));
        self.refresh_cfg_only();
        match key {
            "cf_type" => {
                crate::hotkey::apply(&self.cfg.cf_type, &self.cfg.cf_hotkey);
                if next == "4" {
                    // 选「自定义」：亮出组合热键行并直接开始录制（对齐原版）
                    self.hk_capturing = true;
                    self.hk_keys.clear();
                    self.needs_focus_root = true;
                } else {
                    self.hk_capturing = false;
                    self.hk_keys.clear();
                }
            }
            "outPos" => self.reapply_window_rect(),
            "bgType" => {
                self.bg_cache_key = None;
            }
            _ => {}
        }
        cx.notify();
    }

    // ===== 组合热键录制 =====

    pub fn start_hotkey_capture(&mut self, cx: &mut Context<Self>) {
        if self.hk_capturing {
            return;
        }
        self.hk_capturing = true;
        self.hk_keys.clear();
        self.needs_focus_root = true;
        cx.notify();
    }

    /// 结束录制：commit=true 且录到主键时保存并生效，否则恢复原值
    pub fn finish_hotkey_capture(&mut self, commit: bool, cx: &mut Context<Self>) {
        if !self.hk_capturing {
            return;
        }
        self.hk_capturing = false;
        let keys = std::mem::take(&mut self.hk_keys);
        let is_mod = |k: &str| matches!(k, "ctrl" | "alt" | "shift" | "win");
        let has_main = keys.iter().any(|k| !is_mod(k));
        if commit && !keys.is_empty() && has_main {
            let combo = keys.join("+");
            config::update("cf_hotkey", json!(combo));
            config::update("cf_type", json!("4"));
            self.refresh_cfg_only();
            crate::hotkey::apply(&self.cfg.cf_type, &self.cfg.cf_hotkey);
            crate::logging::info("hotkey", format!("hotkey: 录制保存 {}", combo));
        }
        cx.notify();
    }

    /// 录制中按键处理（对齐原版 hkEl keydown）
    pub fn handle_hotkey_key(&mut self, key: &str, mods: &Modifiers, cx: &mut Context<Self>) {
        if !self.hk_capturing {
            return;
        }
        let k = key.to_lowercase();
        if k == "escape" || k == "esc" {
            self.finish_hotkey_capture(false, cx);
            return;
        }
        let is_mod_key = matches!(
            k.as_str(),
            "control" | "ctrl" | "alt" | "shift" | "platform" | "meta" | "super" | "win" | "cmd" | "command" | "windows"
        );
        if is_mod_key {
            let name = match k.as_str() {
                "control" | "ctrl" => "ctrl",
                "alt" => "alt",
                "shift" => "shift",
                _ => "win",
            };
            if !self.hk_keys.iter().any(|x| x == name) {
                self.hk_keys.push(name.to_string());
            }
            for (n, on) in [
                ("ctrl", mods.control),
                ("alt", mods.alt),
                ("shift", mods.shift),
                ("win", mods.platform),
            ] {
                if on && !self.hk_keys.iter().any(|x| x == n) {
                    self.hk_keys.push(n.to_string());
                }
            }
            cx.notify();
            return;
        }
        let main = match k.as_str() {
            " " | "space" => "space".to_string(),
            "enter" | "return" => "enter".to_string(),
            "tab" => "tab".to_string(),
            "arrowup" | "up" => "up".to_string(),
            "arrowdown" | "down" => "down".to_string(),
            "arrowleft" | "left" => "left".to_string(),
            "arrowright" | "right" => "right".to_string(),
            other => other.to_string(),
        };
        if main.is_empty() {
            return;
        }
        let mut keys: Vec<String> = Vec::new();
        for (n, on) in [
            ("ctrl", mods.control),
            ("alt", mods.alt),
            ("shift", mods.shift),
            ("win", mods.platform),
        ] {
            if (on || self.hk_keys.iter().any(|x| x == n)) && !keys.iter().any(|x| x == n) {
                keys.push(n.to_string());
            }
        }
        if !keys.iter().any(|x| x == &main) {
            keys.push(main);
        }
        self.hk_keys = keys;
        self.finish_hotkey_capture(true, cx);
    }

    pub fn reapply_window_rect(&mut self) {
        if let Some(hwnd) = self.hwnd() {
            let (x, y, w, h) = target_rect(&self.cfg);
            win32::post_window_rect(hwnd, x, y, w as i32, h as i32);
        }
    }

    // ===== 调整尺寸（原版 fit_window_start / fit_window_end） =====

    pub fn start_fit_window(&mut self, cx: &mut Context<Self>) {
        if self.fit_mode {
            return;
        }
        self.fit_mode = true;
        self.fit_drag = None;
        self.fit_hover_edges = 0;
        self.settings_open = true;
        self.settings_closing_at = None;
        self.settings_open_at = None;
        self.settings_scroll = 0.0;
        self.select_popup = None;
        self.hover = None;
        self.needs_focus_root = true;
        cx.notify();
    }

    pub fn end_fit_window(&mut self, cx: &mut Context<Self>) {
        if !self.fit_mode {
            return;
        }
        self.fit_mode = false;
        self.fit_drag = None;
        self.fit_hover_edges = 0;
        self.hover = None;
        if let Some(hwnd) = self.hwnd() {
            if let Some((x, y, w, h)) = win32::client_rect(hwnd) {
                if w > 100 && h > 100 {
                    self.save_panel_rect(x, y, w as u32, h as u32);
                }
            }
        }
        cx.notify();
    }

    pub fn save_panel_rect(&mut self, x: i32, y: i32, w: u32, h: u32) {
        let (sw, sh) = win32::screen_size();
        if sw <= 0 || sh <= 0 {
            return;
        }
        let key = format!("{}x{} {}%", sw, sh, win32::screen_scale_percent());
        let out_pos = self.cfg.out_pos.clone();
        config::mutate(|cfg| {
            cfg.width = w as i64;
            cfg.height = h as i64;
            cfg.screens_win_info.w_pc = w as f64 / sw as f64;
            cfg.screens_win_info.h_pc = h as f64 / sh as f64;
            cfg.screens_win_info.infos.insert(
                key.clone(),
                config::ScreenInfo {
                    w: w as i64,
                    h: h as i64,
                    x: x as i64,
                    y: y as i64,
                    out_pos: out_pos.clone(),
                },
            );
            true
        });
        self.refresh_cfg_only();
        crate::logging::info(
            "window",
            format!("fit: 保存面板尺寸 {}x{} @({}, {})", w, h, x, y),
        );
    }

    pub fn start_fit_drag(&mut self, edges: u8, cx: &mut Context<Self>) {
        let Some(hwnd) = self.hwnd() else { return };
        let Some((x, y, w, h)) = win32::client_rect(hwnd) else { return };
        let cursor = win32::cursor_pos();
        self.fit_drag = Some(FitDrag {
            start_cursor: cursor,
            start_rect: (x, y, w, h),
            edges,
            last_rect: (x, y, w, h),
            moved: false,
        });
        cx.notify();
    }

    /// 在 tick 中轮询鼠标位置与左键状态，驱动「调整尺寸」拖拽（鼠标移出窗口也能继续缩放）
    pub fn tick_fit_drag(&mut self, cx: &mut Context<Self>, dirty: &mut bool) {
        let Some(drag) = self.fit_drag.clone() else { return };
        *dirty = true;
        if !win32::left_button_down() {
            self.fit_drag = None;
            if drag.moved {
                let (x, y, w, h) = drag.last_rect;
                self.save_panel_rect(x, y, w as u32, h as u32);
            }
            cx.notify();
            return;
        }
        let (cur_x, cur_y) = win32::cursor_pos();
        let dx = cur_x - drag.start_cursor.0;
        let dy = cur_y - drag.start_cursor.1;
        let (sx, sy, sw, sh) = drag.start_rect;
        let sf = win32::screen_scale_factor().max(0.5);
        let min_w = (320.0 * sf) as i32;
        let min_h = (240.0 * sf) as i32;
        let (scr_w, scr_h) = win32::screen_size();
        let left = drag.edges & 1 != 0;
        let right = drag.edges & 2 != 0;
        let top = drag.edges & 4 != 0;
        let bottom = drag.edges & 8 != 0;
        let mut x = sx;
        let mut w = sw;
        if left {
            let right_edge = sx + sw;
            x = (sx + dx).clamp(0, (right_edge - min_w).max(0));
            w = right_edge - x;
        }
        if right {
            w = (sw + dx).max(min_w).min((scr_w - x).max(min_w));
        }
        let mut y = sy;
        let mut h = sh;
        if top {
            let bottom_edge = sy + sh;
            y = (sy + dy).clamp(0, (bottom_edge - min_h).max(0));
            h = bottom_edge - y;
        }
        if bottom {
            h = (sh + dy).max(min_h).min((scr_h - y).max(min_h));
        }
        let new_rect = (x, y, w, h);
        if new_rect != drag.last_rect {
            if let Some(hwnd) = self.hwnd() {
                win32::post_window_rect(hwnd, x, y, w, h);
            }
            if let Some(d) = self.fit_drag.as_mut() {
                d.last_rect = new_rect;
                d.moved = true;
            }
            cx.notify();
        }
    }

    pub fn selected_paths_ordered(&self) -> Vec<String> {
        let mut out = Vec::new();
        for &vi in &self.visible {
            let i = self.items[vi].file_path.clone();
            if self.selected.contains(&i) {
                out.push(i);
            }
        }
        out
    }
}
