//! 鼠标 / 滚轮 / 键盘事件：统一在根节点命中测试，驱动选择、拖拽、右键菜单与对话框。

use gpui::*;
use std::collections::{HashMap, HashSet};
use std::time::Instant;

use crate::actions::{category_dialog_rows, dialog_ui};
use crate::app::*;
use crate::config;
use crate::files::ItemKind;

pub fn group_view_layout(box_rect: Rect, scroll: f32, count: usize) -> (Rect, Vec<Rect>, f32) {
    let content = Rect::new(box_rect.x + 22.0, box_rect.y + 58.0, box_rect.w - 44.0, box_rect.h - 58.0 - 20.0);
    let card_w = 132.0;
    let card_h = 136.0;
    let gap = 14.0;
    let cols = (((content.w + gap) / (card_w + gap)).floor() as usize).max(1);
    let rows = (count + cols - 1) / cols;
    let total = if rows == 0 { 0.0 } else { rows as f32 * (card_h + gap) - gap };
    let max_scroll = (total - content.h).max(0.0);
    let sy = scroll.clamp(0.0, max_scroll);
    let mut rects = Vec::new();
    for i in 0..count {
        let r = i / cols;
        let c = i % cols;
        rects.push(Rect::new(
            content.x + c as f32 * (card_w + gap),
            content.y + r as f32 * (card_h + gap) - sy,
            card_w,
            card_h,
        ));
    }
    (content, rects, max_scroll)
}

impl TidyApp {
    pub fn on_mouse_down(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let x = ev.position.x.as_f32();
        let y = ev.position.y.as_f32();
        let layout = self.compute_layout(self.view_w, self.view_h);
        if ev.button == MouseButton::Right {
            self.handle_right_click(x, y, &layout, cx);
            return;
        }
        if ev.button != MouseButton::Left {
            return;
        }
        // 菜单优先
        if self.menu.is_some() {
            self.handle_menu_click(x, y, cx);
            return;
        }
        // 对话框
        if self.dialog.is_some() {
            self.handle_dialog_click(x, y, window, &layout, cx);
            return;
        }
        // 设置面板
        if self.settings_open {
            if self.handle_settings_click(x, y, &layout, cx) {
                return;
            }
            // 点设置面板外：关闭设置
            if !layout.settings_panel.contains(x, y) {
                self.apply_settings_hotkey(cx);
                self.settings_open = false;
                self.needs_focus_root = true;
                window.focus(&self.focus_handle, cx);
                cx.notify();
                return;
            }
        }
        // 搜索框交给 TextInput
        if layout.search.contains(x, y) {
            return;
        }
        // 设置里的热键输入框
        if self.settings_open && self.cfg.cf_type == "4" {
            if let Some(r) = self.hotkey_input_rect(&layout) {
                let r = Rect::new(r.x, r.y - self.settings_scroll, r.w, r.h);
                if r.contains(x, y) {
                    return;
                }
            }
        }

        // 头部
        if layout.back.contains(x, y) {
            if !self.dir_stack.is_empty() {
                let d = self.dir_stack.len() - 1;
                self.go_up(d, cx);
            }
            return;
        }
        if layout.view_btn.contains(x, y) {
            let next = if self.view == ViewMode::Grid { "list" } else { "block" };
            config::update("view", serde_json::json!(next));
            self.refresh_cfg_only();
            cx.notify();
            return;
        }
        if layout.settings_btn.contains(x, y) {
            self.open_settings(cx);
            return;
        }
        for i in 0..layout.crumb_count {
            let (r, depth) = layout.crumbs[i];
            if r.contains(x, y) {
                self.go_up(depth, cx);
                return;
            }
        }

        // 侧栏分类
        for (name, r) in layout.category_rows.clone() {
            if r.contains(x, y) {
                self.set_class(name, cx);
                return;
            }
        }
        if layout.add_cat.contains(x, y) {
            self.open_new_category_dialog(cx);
            return;
        }

        // 内容区
        if layout.content.contains(x, y) {
            if let Some(v) = self.hit_item(x, y, &layout) {
                self.start_item_press(v, x, y, &ev.modifiers, window, cx);
            } else if ev.modifiers.shift {
                self.marquee = Some(MarqueeState { start: (x, y), current: (x, y) });
                self.selected.clear();
                self.selection_anchor = None;
                self.press = None;
                window.focus(&self.focus_handle, cx);
                cx.notify();
            } else {
                self.selected.clear();
                self.selection_anchor = None;
                self.press = Some(PressState {
                    start: (x, y),
                    last: (x, y),
                    item_visible_idx: None,
                    path: None,
                    ctrl: false,
                    shift: false,
                    dragging: false,
                    started: true,
                    dragged_paths: Vec::new(),
                    insert_at: None,
                    over_group: None,
                    scroll_at_start: self.scroll_y,
                    last_insert_pt: (x, y),
                });
                window.focus(&self.focus_handle, cx);
                cx.notify();
            }
            return;
        }
        window.focus(&self.focus_handle, cx);
    }

    pub fn on_mouse_up(&mut self, ev: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        if ev.button != MouseButton::Left {
            return;
        }
        if let Some(m) = self.marquee.take() {
            let rect = Rect::new(
                m.start.0.min(m.current.0),
                m.start.1.min(m.current.1),
                (m.current.0 - m.start.0).abs(),
                (m.current.1 - m.start.1).abs(),
            );
            let layout = self.compute_layout(self.view_w, self.view_h);
            // layout.item_rects 按显示位置排列；没有拖动时 display_order 就是 0..n
            let order = self.display_order();
            let mut selected = HashSet::new();
            let mut last_path: Option<String> = None;
            for (pos, r) in layout.item_rects.iter().enumerate() {
                if r.intersect(&rect).is_some() {
                    if let Some(&vis) = order.get(pos) {
                        if let Some(item) = self.item_at_visible(vis) {
                            selected.insert(item.file_path.clone());
                            last_path = Some(item.file_path.clone());
                        }
                    }
                }
            }
            if !(rect.w < 2.0 && rect.h < 2.0) {
                self.selected = selected;
                self.selection_anchor = last_path;
            } else {
                self.selected.clear();
            }
            cx.notify();
            return;
        }
        let Some(press) = self.press.clone() else { return };
        if press.dragging {
            if let Some(gid) = press.over_group.clone() {
                self.add_paths_to_group(&gid, &press.dragged_paths);
                self.press = None;
                self.reload_items();
                cx.notify();
                return;
            }
            self.commit_drop(cx);
            self.press = None;
            cx.notify();
            return;
        }
        self.press = None;
        if let Some(v) = press.item_visible_idx {
            if press.ctrl || press.shift {
                cx.notify();
                return;
            }
            if let Some(item) = self.item_at_visible(v).cloned() {
                if self.selected.len() > 1 {
                    self.selected.clear();
                    self.selected.insert(item.file_path.clone());
                }
                let _ = window;
                self.open_item(v, cx);
            }
        }
        cx.notify();
    }

    pub fn on_mouse_move(&mut self, ev: &MouseMoveEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let x = ev.position.x.as_f32();
        let y = ev.position.y.as_f32();
        let layout = self.compute_layout(self.view_w, self.view_h);

        if self.press.is_some() {
            let mut press = self.press.clone().unwrap();
            if press.started {
                press.last = (x, y);
                if !press.dragging {
                    let dx = x - press.start.0;
                    let dy = y - press.start.1;
                    if dx * dx + dy * dy > 36.0 {
                        press.dragging = true;
                        let path = press.path.clone().unwrap_or_default();
                        press.dragged_paths = if self.selected.contains(&path) && self.selected.len() > 1 {
                            self.selected_paths_ordered()
                        } else {
                            vec![path]
                        };
                        let idx = self
                            .display_order()
                            .iter()
                            .position(|&v| Some(v) == press.item_visible_idx)
                            .unwrap_or(0);
                        press.insert_at = Some(idx);
                        press.last_insert_pt = (x, y);
                        self.hover = None;
                    }
                }
                if press.dragging {
                    let old_positions = self.capture_item_positions(&layout);
                    let mut over_group: Option<String> = None;
                    for (pos, r) in layout.item_rects.iter().enumerate() {
                        if r.contains(x, y) {
                            if let Some(&vis) = self.visible.get(pos) {
                                if let Some(it) = self.items.get(vis) {
                                    if it.is_group && !press.dragged_paths.contains(&it.file_path) {
                                        over_group = it.group_id.clone();
                                    }
                                }
                            }
                        }
                    }
                    press.over_group = over_group.clone();
                    if over_group.is_none() {
                        if let Some(new_insert) = self.insert_index_for_point(x, y, &layout) {
                            let changed = press.insert_at.map(|i| i != new_insert).unwrap_or(true);
                            if changed {
                                press.insert_at = Some(new_insert);
                                press.last_insert_pt = (x, y);
                                self.press = Some(press.clone());
                                let new_layout = self.compute_layout(self.view_w, self.view_h);
                                let new_positions = self.capture_item_positions(&new_layout);
                                let dragged: HashSet<String> = press.dragged_paths.iter().cloned().collect();
                                for (path, old) in old_positions {
                                    if dragged.contains(&path) {
                                        continue;
                                    }
                                    if let Some(newp) = new_positions.get(&path) {
                                        let ddx = old.0 - newp.0;
                                        let ddy = old.1 - newp.1;
                                        if ddx.abs() > 0.5 || ddy.abs() > 0.5 {
                                            self.anims.insert(
                                                path,
                                                FlipAnim { dx: ddx, dy: ddy, start: Instant::now(), dur_ms: 220 },
                                            );
                                        }
                                    }
                                }
                            }
                        }
                    }
                    self.press = Some(press);
                    cx.notify();
                } else {
                    self.press = Some(press);
                }
            }
            return;
        }

        if let Some(m) = self.marquee.as_mut() {
            m.current = (x, y);
            cx.notify();
            return;
        }

        // 悬浮状态
        let mut hover: Option<HoverState> = None;
        if let Some(menu) = &self.menu {
            if menu.menu_rect.contains(x, y) {
                let row_h = 32.0;
                let idx = ((y - (menu.menu_rect.y + 5.0)) / row_h).floor() as i32;
                if idx >= 0 && (idx as usize) < menu.items.len() {
                    hover = Some(HoverState::Menu(idx as usize));
                }
            }
        }
        if hover.is_none() && self.dialog.is_some() {
            let dlg = self.dialog.as_ref().unwrap();
            let ui = dialog_ui(&dlg.kind, self.view_w, self.view_h);
            if matches!(dlg.kind, DialogKind::GroupView { .. }) {
                if let DialogKind::GroupView { scroll, items, .. } = &dlg.kind {
                    let (_, rects, _) = group_view_layout(ui.box_rect, *scroll, items.len());
                    for (i, r) in rects.iter().enumerate() {
                        if r.contains(x, y) {
                            hover = Some(HoverState::DialogRow(i));
                            break;
                        }
                    }
                }
            } else if let DialogKind::NewCategory { selected, scroll } | DialogKind::EditCategory { selected, scroll, .. } = &dlg.kind {
                if let Some(list) = ui.list {
                    for (i, (path, _, _, _)) in category_dialog_rows(self, selected, *scroll, list).iter().enumerate() {
                        if list.contains(x, y) {
                            let y_rel = y - list.y + *scroll;
                            let row = (y_rel / 30.0).floor() as usize;
                            if row < i || row == i {
                                let _ = path;
                            }
                        }
                    }
                    let y_rel = y - list.y + *scroll;
                    let row = (y_rel / 30.0).floor() as usize;
                    if y >= list.y && y <= list.bottom() {
                        hover = Some(HoverState::DialogRow(row));
                    }
                }
            } else if ui.cancel.contains(x, y) {
                hover = Some(HoverState::DialogButton("cancel"));
            } else if ui.confirm.contains(x, y) {
                hover = Some(HoverState::DialogButton("confirm"));
            } else if ui.secondary.map(|r| r.contains(x, y)).unwrap_or(false) {
                hover = Some(HoverState::DialogButton("secondary"));
            } else if ui.close.map(|r| r.contains(x, y)).unwrap_or(false) {
                hover = Some(HoverState::DialogButton("close"));
            }
        }
        if hover.is_none() && self.settings_open {
            if layout.settings_panel.contains(x, y) {
                let scroll = self.settings_scroll;
                for (i, w) in layout.settings_widgets.iter().enumerate() {
                    let wr = Rect::new(w.rect.x, w.rect.y - scroll, w.rect.w, w.rect.h);
                    if w.chips
                        .iter()
                        .any(|(r, ..)| Rect::new(r.x, r.y - scroll, r.w, r.h).contains(x, y))
                        || wr.contains(x, y)
                    {
                        hover = Some(HoverState::Setting(i));
                        break;
                    }
                }
            }
        }
        if hover.is_none() {
            for (name, r) in &layout.category_rows {
                if r.contains(x, y) {
                    hover = Some(HoverState::Category(name.clone()));
                    break;
                }
            }
        }
        if hover.is_none() && layout.search.contains(x, y) {
            hover = Some(HoverState::Header("search"));
        }
        if hover.is_none() && layout.back.contains(x, y) {
            hover = Some(HoverState::Header("back"));
        }
        if hover.is_none() && layout.view_btn.contains(x, y) {
            hover = Some(HoverState::Header("view"));
        }
        if hover.is_none() && layout.settings_btn.contains(x, y) {
            hover = Some(HoverState::Header("settings"));
        }
        if hover.is_none() && layout.add_cat.contains(x, y) {
            hover = Some(HoverState::Header("add_cat"));
        }
        if hover.is_none() && layout.content.contains(x, y) {
            if let Some(v) = self.hit_item(x, y, &layout) {
                hover = Some(HoverState::Item(v));
            }
        }
        if self.hover != hover {
            self.hover = hover;
            cx.notify();
        }
    }

    pub fn on_scroll_wheel(&mut self, ev: &ScrollEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let dy = match ev.delta {
            ScrollDelta::Lines(p) => p.y * 48.0,
            ScrollDelta::Pixels(p) => p.y.as_f32(),
        };
        let x = ev.position.x.as_f32();
        let y = ev.position.y.as_f32();
        let layout = self.compute_layout(self.view_w, self.view_h);

        // 对话框滚动
        if let Some(d) = self.dialog.as_mut() {
            let ui = dialog_ui(&d.kind, self.view_w, self.view_h);
            match &mut d.kind {
                DialogKind::GroupView { scroll, items, .. } => {
                    let (_, _, max) = group_view_layout(ui.box_rect, *scroll, items.len());
                    *scroll = (*scroll + dy).clamp(0.0, max);
                }
                DialogKind::NewCategory { scroll, .. } | DialogKind::EditCategory { scroll, .. } => {
                    if let Some(list) = ui.list {
                        let max = (self.items.len() as f32 * 30.0 - list.h).max(0.0);
                        *scroll = (*scroll + dy).clamp(0.0, max);
                    }
                }
                _ => return,
            }
            cx.notify();
            return;
        }
        if self.settings_open && layout.settings_panel.contains(x, y) {
            let new = (self.settings_scroll - dy).clamp(0.0, layout.settings_max_scroll);
            if (new - self.settings_scroll).abs() > 0.01 {
                self.settings_scroll = new;
                cx.notify();
            }
            return;
        }
        if self.menu.is_some() || self.settings_open {
            return;
        }
        // gpui 的滚轮增量：向下滚为负值；统一成「向下滚为正」
        let down = -dy;
        if layout.sidebar.contains(x, y) {
            let mut names: Vec<String> = vec!["全部".into()];
            names.extend(self.categories.iter().map(|(n, _)| n.clone()));
            let cur = names.iter().position(|n| n == &self.current_class).unwrap_or(0) as i32;
            let step = if down > 0.0 { 1 } else if down < 0.0 { -1 } else { 0 };
            let next = (cur + step).clamp(0, names.len() as i32 - 1) as usize;
            if next != cur as usize {
                self.set_class(names[next].clone(), cx);
            }
            return;
        }
        if layout.content.contains(x, y) {
            let new = (self.scroll_y + down).clamp(0.0, layout.max_scroll);
            if (new - self.scroll_y).abs() > 0.01 {
                self.scroll_y = new;
                cx.notify();
            }
        }
    }

    pub fn on_key_down(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.to_lowercase();
        let mods = ev.keystroke.modifiers;
        if key == "escape" {
            if self.menu.take().is_some() {
                cx.notify();
                return;
            }
            if self.marquee.is_some() || self.press.is_some() {
                self.marquee = None;
                self.press = None;
                cx.notify();
                return;
            }
            if self.dialog.is_some() {
                self.close_dialog(window, cx);
                return;
            }
            if self.settings_open {
                self.apply_settings_action(SettingsAction::Close, cx);
                return;
            }
            if !self.selected.is_empty() {
                self.selected.clear();
                cx.notify();
                return;
            }
            self.hide_panel(cx);
            return;
        }
        if key == "enter" {
            if self.dialog.as_ref().map(|d| d.uses_text_input()).unwrap_or(false) {
                let kind = self.dialog.as_ref().map(|d| d.kind.clone());
                if matches!(kind, Some(DialogKind::GroupView { .. })) {
                    return;
                }
                self.confirm_dialog(window, cx);
                return;
            }
            if self.settings_open {
                self.apply_settings_action(SettingsAction::Close, cx);
                return;
            }
        }
        if mods.control && key == "f" {
            let fh = self.search_input.read(cx).focus_handle.clone();
            window.focus(&fh, cx);
            return;
        }
        if key == "delete" && !self.selected.is_empty() && self.dialog.is_none() && !self.settings_open {
            if let Some(path) = self.selected.iter().next().cloned() {
                let name = std::path::Path::new(&path)
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default();
                self.dialog = Some(DialogState { kind: DialogKind::DeleteFile { path, name } });
                self.dialog_error = None;
                cx.notify();
            }
        }
    }

    // ===== 内部辅助 =====

    pub fn hit_item(&self, x: f32, y: f32, layout: &Layout) -> Option<usize> {
        if !layout.content.contains(x, y) {
            return None;
        }
        let order = self.display_order();
        for (pos, r) in layout.item_rects.iter().enumerate() {
            if r.contains(x, y) {
                if let Some(&vis) = order.get(pos) {
                    return Some(vis);
                }
            }
        }
        None
    }

    fn start_item_press(
        &mut self,
        vis_idx: usize,
        x: f32,
        y: f32,
        modifiers: &Modifiers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(item) = self.item_at_visible(vis_idx).cloned() else { return };
        let path = item.file_path.clone();
        if modifiers.control {
            if self.selected.contains(&path) {
                self.selected.remove(&path);
            } else {
                self.selected.insert(path.clone());
            }
            self.selection_anchor = Some(path.clone());
        } else if modifiers.shift {
            if let Some(anchor) = self.selection_anchor.clone() {
                let pos_of = |p: &str| -> Option<usize> {
                    self.visible.iter().position(|&i| self.items[i].file_path == p)
                };
                if let (Some(a), Some(b)) = (pos_of(&anchor), pos_of(&path)) {
                    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
                    self.selected.clear();
                    for pos in lo..=hi {
                        if let Some(&i) = self.visible.get(pos) {
                            self.selected.insert(self.items[i].file_path.clone());
                        }
                    }
                } else {
                    self.selected.clear();
                    self.selected.insert(path.clone());
                    self.selection_anchor = Some(path.clone());
                }
            } else {
                self.selected.clear();
                self.selected.insert(path.clone());
                self.selection_anchor = Some(path.clone());
            }
        } else {
            if !self.selected.contains(&path) {
                self.selected.clear();
                self.selected.insert(path.clone());
            }
            self.selection_anchor = Some(path.clone());
        }
        self.press = Some(PressState {
            start: (x, y),
            last: (x, y),
            item_visible_idx: Some(vis_idx),
            path: Some(path),
            ctrl: modifiers.control,
            shift: modifiers.shift,
            dragging: false,
            started: true,
            dragged_paths: Vec::new(),
            insert_at: None,
            over_group: None,
            scroll_at_start: self.scroll_y,
            last_insert_pt: (x, y),
        });
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub fn capture_item_positions(&self, layout: &Layout) -> HashMap<String, (f32, f32)> {
        let mut out = HashMap::new();
        let order = self.display_order();
        for (pos, r) in layout.item_rects.iter().enumerate() {
            if let Some(&vis) = order.get(pos) {
                if let Some(item) = self.item_at_visible(vis) {
                    out.insert(item.file_path.clone(), (r.x, r.y));
                }
            }
        }
        out
    }

    fn insert_index_for_point(&self, x: f32, y: f32, layout: &Layout) -> Option<usize> {
        let n = self.visible.len();
        if n == 0 {
            return Some(0);
        }
        let dragged_count = self
            .press
            .as_ref()
            .map(|p| p.dragged_paths.len())
            .unwrap_or(0);
        let raw = if self.view == ViewMode::List {
            let rel = (y - layout.content.y + self.scroll_y) / layout.list_row_h;
            let row = rel.floor().max(0.0) as usize;
            let frac = rel - rel.floor();
            let base = row.min(n);
            if frac > 0.5 { base + 1 } else { base }
        } else {
            let rel_x = x - (layout.content.x + 6.0);
            let rel_y = y - layout.content.y + self.scroll_y;
            let col = (rel_x / (layout.card_w + layout.gap)).floor();
            let row = (rel_y / (layout.card_h + layout.gap)).floor();
            let col = col.max(0.0) as usize;
            let row = row.max(0.0) as usize;
            let cell = row * layout.cols + col;
            let fx = rel_x - col as f32 * (layout.card_w + layout.gap);
            if fx > layout.card_w * 0.5 { cell + 1 } else { cell }
        };
        let raw = raw.min(n);
        // 去掉被拖条目占用的原始位置，换算成“剩余条目列表”里的插入下标
        let dragged_positions: Vec<usize> = self
            .press
            .as_ref()
            .map(|p| {
                p.dragged_paths
                    .iter()
                    .filter_map(|path| {
                        self.visible
                            .iter()
                            .position(|&i| self.items[i].file_path == *path)
                    })
                    .collect()
            })
            .unwrap_or_default();
        let before = dragged_positions.iter().filter(|&&p| p < raw).count();
        Some(raw.saturating_sub(before).min(n.saturating_sub(dragged_count)))
    }

    fn handle_right_click(&mut self, x: f32, y: f32, layout: &Layout, cx: &mut Context<Self>) {
        if self.dialog.is_some() {
            // 组视图里的条目右键菜单
            if let Some(d) = self.dialog.clone() {
                let ui = dialog_ui(&d.kind, self.view_w, self.view_h);
                let mut hit_path: Option<String> = None;
                if let DialogKind::GroupView { items, scroll, .. } = &d.kind {
                    let (content, rects, _) = group_view_layout(ui.box_rect, *scroll, items.len());
                    if content.contains(x, y) {
                        for (i, r) in rects.iter().enumerate() {
                            if r.contains(x, y) && i < items.len() {
                                hit_path = Some(items[i].file_path.clone());
                                break;
                            }
                        }
                    }
                }
                if let Some(p) = hit_path {
                    self.open_group_view_item_menu(p, (x, y), cx);
                    return;
                }
            }
            return;
        }
        if self.settings_open {
            if layout.settings_panel.contains(x, y) {
                return;
            }
            self.settings_open = false;
        }
        if self.menu.is_some() {
            self.menu = None;
        }
        for (name, r) in layout.category_rows.clone() {
            if r.contains(x, y) {
                self.open_category_menu(name, (x, y), cx);
                return;
            }
        }
        if layout.content.contains(x, y) {
            if let Some(v) = self.hit_item(x, y, layout) {
                let path = self.item_at_visible(v).map(|i| i.file_path.clone());
                if let Some(path) = path {
                    if !self.selected.contains(&path) {
                        self.selected.clear();
                        self.selected.insert(path);
                    }
                }
                self.open_item_menu(v, (x, y), cx);
            } else {
                self.open_blank_menu((x, y), cx);
            }
        }
    }

    fn handle_menu_click(&mut self, x: f32, y: f32, cx: &mut Context<Self>) {
        let Some(menu) = self.menu.clone() else { return };
        if menu.menu_rect.contains(x, y) {
            let idx = ((y - (menu.menu_rect.y + 5.0)) / 32.0).floor() as i32;
            if idx >= 0 && (idx as usize) < menu.items.len() {
                let item = menu.items[idx as usize].clone();
                if !item.disabled {
                    self.execute_menu_action(item.action, cx);
                }
            }
        } else {
            self.menu = None;
            cx.notify();
        }
    }

    fn handle_dialog_click(
        &mut self,
        x: f32,
        y: f32,
        window: &mut Window,
        layout: &Layout,
        cx: &mut Context<Self>,
    ) {
        let Some(dlg) = self.dialog.clone() else { return };
        let ui = dialog_ui(&dlg.kind, self.view_w, self.view_h);
        match &dlg.kind {
            DialogKind::GroupView { scroll, items, .. } => {
                if ui.close.map(|r| r.contains(x, y)).unwrap_or(false) {
                    self.close_dialog(window, cx);
                    return;
                }
                if !ui.box_rect.contains(x, y) {
                    self.close_dialog(window, cx);
                    return;
                }
                let (content, rects, _) = group_view_layout(ui.box_rect, *scroll, items.len());
                if content.contains(x, y) {
                    for (i, r) in rects.iter().enumerate() {
                        if r.contains(x, y) && i < items.len() {
                            if let Some(d) = self.dialog.as_mut() {
                                if let DialogKind::GroupView { selected, .. } = &mut d.kind {
                                    *selected = Some(items[i].file_path.clone());
                                }
                            }
                            if let Some(d) = self.dialog.as_mut() {
                                if let DialogKind::GroupView { selected, .. } = &mut d.kind {
                                    let path = items[i].file_path.clone();
                                    let is_dir = items[i].kind == ItemKind::Dir;
                                    let _ = selected;
                                    self.open_path_direct(&path, is_dir, cx);
                                }
                            }
                            return;
                        }
                    }
                }
            }
            DialogKind::Rename { .. } | DialogKind::GroupRename { .. } => {
                if let Some(input) = ui.input {
                    if input.contains(x, y) {
                        return;
                    }
                }
                if ui.cancel.contains(x, y) {
                    self.close_dialog(window, cx);
                } else if ui.confirm.contains(x, y) {
                    self.confirm_dialog(window, cx);
                }
                let _ = layout;
            }
            DialogKind::DeleteFile { .. } => {
                if ui.cancel.contains(x, y) {
                    self.close_dialog(window, cx);
                } else if ui.secondary.map(|r| r.contains(x, y)).unwrap_or(false) {
                    self.confirm_delete_file(true, window, cx);
                } else if ui.confirm.contains(x, y) {
                    self.confirm_delete_file(false, window, cx);
                }
            }
            DialogKind::ConfirmDeleteGroup { .. } | DialogKind::ConfirmDeleteCategory { .. } => {
                if ui.cancel.contains(x, y) {
                    self.close_dialog(window, cx);
                } else if ui.confirm.contains(x, y) {
                    self.confirm_dialog(window, cx);
                }
            }
            DialogKind::NewCategory { .. } | DialogKind::EditCategory { .. } => {
                if let Some(input) = ui.input {
                    if input.contains(x, y) {
                        return;
                    }
                }
                if ui.cancel.contains(x, y) {
                    self.close_dialog(window, cx);
                    return;
                }
                if ui.confirm.contains(x, y) {
                    self.confirm_dialog(window, cx);
                    return;
                }
                if let Some(list) = ui.list {
                    if list.contains(x, y) {
                        let row = ((y - list.y + match &dlg.kind {
                            DialogKind::NewCategory { scroll, .. } | DialogKind::EditCategory { scroll, .. } => *scroll,
                            _ => 0.0,
                        }) / 30.0)
                            .floor() as usize;
                        let items = match &dlg.kind {
                            DialogKind::NewCategory { selected, scroll } | DialogKind::EditCategory { selected, scroll, .. } => {
                                category_dialog_rows(self, selected, *scroll, list)
                            }
                            _ => Vec::new(),
                        };
                        if let Some((path, _, _, _)) = items.get(row) {
                            let path = path.clone();
                            if let Some(d) = self.dialog.as_mut() {
                                match &mut d.kind {
                                    DialogKind::NewCategory { selected, .. } | DialogKind::EditCategory { selected, .. } => {
                                        if selected.contains(&path) {
                                            selected.remove(&path);
                                        } else {
                                            selected.insert(path);
                                        }
                                    }
                                    _ => {}
                                }
                            }
                            cx.notify();
                        }
                    }
                }
            }
            DialogKind::About => {}
        }
    }

    fn handle_settings_click(&mut self, x: f32, y: f32, layout: &Layout, cx: &mut Context<Self>) -> bool {
        let panel = layout.settings_panel;
        if !panel.contains(x, y) {
            return false;
        }
        let close_rect = Rect::new(panel.right() - 38.0, panel.y + 12.0, 26.0, 26.0);
        if close_rect.contains(x, y) {
            self.apply_settings_action(SettingsAction::Close, cx);
            return true;
        }
        if let Some(r) = self.hotkey_input_rect(layout) {
            let r = Rect::new(r.x, r.y - self.settings_scroll, r.w, r.h);
            if r.contains(x, y) {
                return true;
            }
        }
        let scroll = self.settings_scroll;
        for w in &layout.settings_widgets {
            for (r, _label, action, _active) in &w.chips {
                let rr = Rect::new(r.x, r.y - scroll, r.w, r.h);
                if rr.contains(x, y) {
                    let action = action.clone();
                    self.apply_settings_action(action, cx);
                    return true;
                }
            }
            let wr = Rect::new(w.rect.x, w.rect.y - scroll, w.rect.w, w.rect.h);
            match &w.kind {
                SettingsWidgetKind::Toggle { action, .. } => {
                    if wr.contains(x, y) {
                        let action = action.clone();
                        self.apply_settings_action(action, cx);
                        return true;
                    }
                }
                SettingsWidgetKind::Button { action, .. } => {
                    if wr.contains(x, y) {
                        let action = action.clone();
                        self.apply_settings_action(action, cx);
                        return true;
                    }
                }
                _ => {}
            }
        }
        true
    }

    pub fn hotkey_input_rect(&self, layout: &Layout) -> Option<Rect> {
        if self.cfg.cf_type != "4" {
            return None;
        }
        for w in &layout.settings_widgets {
            if let SettingsWidgetKind::InputRow { label } = &w.kind {
                if label == "组合热键" {
                    return Some(Rect::new(w.rect.x + 78.0, w.rect.y + 2.0, 170.0, 28.0));
                }
            }
        }
        None
    }
}
