//! 鼠标 / 滚轮 / 键盘事件：统一在根节点命中测试，驱动选择、拖拽、右键菜单与对话框。

use gpui::*;
use std::collections::{HashMap, HashSet};
use std::time::Instant;

use crate::actions::{category_dialog_row_count, category_dialog_rows, dialog_ui};
use crate::app::*;
use crate::config;
use crate::files::ItemKind;

pub fn group_view_layout(box_rect: Rect, scroll: f32, count: usize, z: f32) -> (Rect, Vec<Rect>, f32) {
    let header_h = 54.0 * z;
    let body_pad = 20.0 * z;
    let gap = 15.0 * z;
    let content = Rect::new(
        box_rect.x + body_pad,
        box_rect.y + header_h + body_pad,
        (box_rect.w - body_pad * 2.0).max(10.0),
        (box_rect.h - header_h - body_pad * 2.0).max(10.0),
    );
    let min_w = 120.0 * z;
    let cols = (((content.w + gap) / (min_w + gap)).floor() as usize).max(1);
    let card_w = ((content.w - gap * (cols.saturating_sub(1)) as f32) / cols as f32).max(40.0);
    let card_h = 156.0 * z;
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

/// 分类设置对话框：行高 44z、行间距 10z（对齐原版 .file-selection-item）
pub fn category_pitch(z: f32) -> f32 {
    54.0 * z
}

pub fn category_row_h(z: f32) -> f32 {
    44.0 * z
}

impl TidyApp {
    pub fn on_mouse_down(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let x = ev.position.x.as_f32();
        let y = ev.position.y.as_f32();
        let layout = self.compute_layout(self.view_w, self.view_h);
        // 任意新按下都取消尚未触发的单击延迟，避免双击第二次按下前旧延迟误触发
        self.pending_click = None;
        self.scroll_drag = None;
        self.settings_slider_drag = None;
        // 自定义主题编辑器打开时拦截全部点击
        if self.theme_editor.is_some() {
            if ev.button == MouseButton::Left {
                self.handle_theme_editor_click(x, y, cx);
            }
            return;
        }
        // 「调整尺寸」模式：只响应“点击完成调整”按钮与窗口边缘拖拽
        if self.fit_mode {
            if ev.button == MouseButton::Left {
                let btn = crate::settings_ui::fit_button_rect(layout.settings_panel, layout.z);
                if btn.contains(x, y) {
                    self.end_fit_window(cx);
                    return;
                }
                let edges = fit_resize_edges(x, y, self.view_w, self.view_h);
                if edges != 0 {
                    self.start_fit_drag(edges, cx);
                }
            }
            return;
        }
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
            // 设置面板退场动画期间不再响应内部交互
            if self.settings_closing_at.is_some() {
                return;
            }
            // 正在录制组合热键：点热键框保持录制，点别处先结束录制（对齐原版 blur 行为）
            if self.hk_capturing {
                let on_box = self
                    .hotkey_input_rect(&layout)
                    .map(|r| r.contains(x, y))
                    .unwrap_or(false);
                if on_box {
                    return;
                }
                self.finish_hotkey_capture(true, cx);
            }
            // 双击自定义主题卡片打开主题编辑器
            if ev.click_count >= 2 {
                if let Some((id, _)) = self.settings_theme_card_hit(x, y, &layout) {
                    if id == "custom" {
                        self.open_theme_editor(cx);
                        return;
                    }
                }
            }
            if self.handle_settings_click(x, y, &layout, cx) {
                return;
            }
            // 点设置面板外：关闭设置（带 180ms 退场淡出）
            if !layout.settings_panel.contains(x, y) {
                self.finish_hotkey_capture(true, cx);
                self.begin_close_settings(cx);
                window.focus(&self.focus_handle, cx);
                return;
            }
            // 设置打开时点击面板内空白处也不穿透到底层图标/分类
            return;
        }
        // 搜索框交给 TextInput
        if layout.search.contains(x, y) {
            return;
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
            // 网格/列表切换：立即切换布局保证跟手；连续点击时从当前透明度接续淡入，不再等退场
            let next = if self.view == ViewMode::Grid { ViewMode::List } else { ViewMode::Grid };
            let next_cfg = if next == ViewMode::List { "list" } else { "block" };
            config::update("view", serde_json::json!(next_cfg));
            self.cfg.view = next_cfg.to_string();
            let from_alpha = if let Some(a) = &self.view_anim {
                let e = crate::motion::ease_enter(crate::motion::progress_ms(
                    a.start,
                    crate::motion::DUR_VIEW_FADE,
                ));
                a.from_alpha + (1.0 - a.from_alpha) * e
            } else {
                0.0
            };
            self.view = next;
            self.view_anim = if crate::motion::reduced_motion() {
                None
            } else {
                Some(ViewAnim {
                    start: Instant::now(),
                    from_alpha,
                })
            };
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
        // 左侧栏空白处
        if layout.sidebar.contains(x, y) {
            if self.cfg.full_screen {
                self.hide_panel(cx);
            }
            return;
        }

        // 滚动条优先于内容命中：滑块已移到内容区右侧留白，命中区不再要求落在 content 矩形内
        if let Some(geom) = scrollbar_geom(&layout) {
            let strip_left = layout.content.right() - 2.0 * layout.z;
            let strip_right = layout.content.right() + 24.0 * layout.z;
            if x >= strip_left
                && x <= strip_right
                && y >= geom.track_y
                && y <= geom.track_y + geom.track_h
            {
                let thumb_bottom = geom.thumb.y + geom.thumb.h;
                let grab = if y >= geom.thumb.y && y <= thumb_bottom {
                    y - geom.thumb.y
                } else {
                    // 点击轨道空白处：滑块中心跳到指针位置并立即滚动
                    let max_top = (geom.track_y + geom.track_h - geom.thumb.h).max(geom.track_y);
                    let target_top = (y - geom.thumb.h * 0.5).clamp(geom.track_y, max_top);
                    let ratio = if geom.track_h > geom.thumb.h {
                        (target_top - geom.track_y) / (geom.track_h - geom.thumb.h)
                    } else {
                        0.0
                    };
                    let new_scroll = (ratio * layout.max_scroll).clamp(0.0, layout.max_scroll);
                    if (new_scroll - self.scroll_y).abs() > 0.01 {
                        self.scroll_y = new_scroll;
                        self.sync_scroll_target();
                    }
                    geom.thumb.h * 0.5
                };
                self.scroll_drag = Some(ScrollDrag { grab });
                self.press = None;
                self.marquee = None;
                window.focus(&self.focus_handle, cx);
                cx.notify();
                return;
            }
        }
        // 内容区
        if layout.content.contains(x, y) {
            if let Some(v) = self.hit_item(x, y, &layout) {
                // 点星标只切换标星状态，不触发选中/打开（原版 cl_e.onclick stopPropagation）
                if let Some(item) = self.item_at_visible(v).cloned() {
                    if !item.is_group {
                        if let Some(pos) = self.display_order().iter().position(|&x| x == v) {
                            if let Some(rect) = layout.item_rects.get(pos).copied() {
                                let hit = item_star_rect(self.view, rect, layout.z);
                                let padded = Rect::new(
                                    hit.x - 5.0 * layout.z,
                                    hit.y - 5.0 * layout.z,
                                    hit.w + 10.0 * layout.z,
                                    hit.h + 10.0 * layout.z,
                                );
                                if padded.contains(x, y) {
                                    self.set_starred(&item.file_path, !item.starred, cx);
                                    return;
                                }
                            }
                        }
                    }
                }
                self.start_item_press(v, x, y, &ev.modifiers, window, cx);
            } else if ev.modifiers.shift {
                self.marquee = Some(MarqueeState { start: (x, y), current: (x, y) });
                self.selected.clear();
                self.selection_anchor = None;
                self.press = None;
                window.focus(&self.focus_handle, cx);
                cx.notify();
            } else {
                // 全屏模式下点击内容区空白处收起面板（对齐原版 close_fullscreen_window）
                if self.cfg.full_screen {
                    self.hide_panel(cx);
                    return;
                }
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
        if self.fit_mode {
            return;
        }
        if self.scroll_drag.take().is_some() {
            cx.notify();
            return;
        }
        if self.settings_slider_drag.take().is_some() {
            cx.notify();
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
                // 投入组：add_paths_to_group 会过滤系统软件伪条目/应用组伪路径；
                // 若拖动对象全部不可加入，则本次落在组上视为无效投放（不加入组也不改变排序）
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
            if ev.click_count >= 2 {
                // 双击：取消单击延迟，执行双击动作（对齐原版 dbc_action）
                self.pending_click = None;
                let _ = window;
                self.open_item_double(v, cx);
            } else {
                let _ = window;
                self.pending_click = Some((Instant::now(), v));
            }
        }
        cx.notify();
    }

    pub fn on_mouse_move(&mut self, ev: &MouseMoveEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let x = ev.position.x.as_f32();
        let y = ev.position.y.as_f32();
        if self.theme_editor.is_some() {
            let hover = {
                let state = self.theme_editor.as_ref().unwrap();
                let lay = self.editor_layout_now(state);
                TidyApp::editor_hover_at(&lay, x, y, &state.config.bg_type)
            };
            if let Some(state) = self.theme_editor.as_mut() {
                if state.hover != hover {
                    state.hover = hover;
                    cx.notify();
                }
            }
            return;
        }
        if let Some(drag) = self.settings_slider_drag {
            if self.settings_open {
                let layout = self.compute_layout(self.view_w, self.view_h);
                let scroll = self.settings_scroll;
                let mut hit = None;
                for w in &layout.settings_widgets {
                    if let SettingsWidgetKind::Slider { min, max, kind, .. } = &w.kind {
                        if *kind == drag.kind {
                            let rect = Rect::new(w.rect.x, w.rect.y - scroll, w.rect.w, w.rect.h);
                            hit = Some((*min, *max, rect));
                            break;
                        }
                    }
                }
                if let Some((min, max, rect)) = hit {
                    self.apply_slider_kind(drag.kind, min, max, rect, x, cx);
                } else {
                    self.settings_slider_drag = None;
                }
            } else {
                self.settings_slider_drag = None;
            }
            return;
        }
        if self.fit_mode {
            let edges = self
                .fit_drag
                .as_ref()
                .map(|d| d.edges)
                .unwrap_or_else(|| fit_resize_edges(x, y, self.view_w, self.view_h));
            if self.fit_hover_edges != edges {
                self.fit_hover_edges = edges;
                cx.notify();
            }
            return;
        }
        if let Some(drag) = self.scroll_drag.clone() {
            let layout = self.compute_layout(self.view_w, self.view_h);
            if let Some(geom) = scrollbar_geom(&layout) {
                let max_top = (geom.track_y + geom.track_h - geom.thumb.h).max(geom.track_y);
                let thumb_top = (y - drag.grab).clamp(geom.track_y, max_top);
                let ratio = if geom.track_h > geom.thumb.h {
                    (thumb_top - geom.track_y) / (geom.track_h - geom.thumb.h)
                } else {
                    0.0
                };
                let new_scroll = (ratio * layout.max_scroll).clamp(0.0, layout.max_scroll);
                if (new_scroll - self.scroll_y).abs() > 0.01 {
                    self.scroll_y = new_scroll;
                    self.sync_scroll_target();
                    cx.notify();
                }
            }
            return;
        }
        if let Some(popup) = self.select_popup.as_mut() {
            let idx = popup.items.iter().position(|(_, _, r)| r.contains(x, y));
            if popup.hover != idx {
                popup.hover = idx;
                cx.notify();
            }
            return;
        }
        let layout = self.compute_layout(self.view_w, self.view_h);

        // 设置页打开时：只计算设置面板自身的 hover，底层图标/分类/头部候选框一律不生效
        if self.settings_open {
            let hover = self.settings_hover_at(x, y, &layout);
            self.update_hover(hover, cx);
            return;
        }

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
                                let reduced = crate::motion::reduced_motion();
                                let item_h = if self.view == ViewMode::List {
                                    new_layout.list_row_h
                                } else {
                                    new_layout.card_h
                                };
                                for (path, old) in old_positions {
                                    if dragged.contains(&path) || reduced {
                                        continue;
                                    }
                                    if let Some(newp) = new_positions.get(&path) {
                                        if !self.flip_in_band(&new_layout, newp.1, item_h) {
                                            continue;
                                        }
                                        let ddx = old.0 - newp.0;
                                        let ddy = old.1 - newp.1;
                                        if ddx.abs() > 0.5 || ddy.abs() > 0.5 {
                                            self.anims.insert(
                                                path,
                                                FlipAnim { dx: ddx, dy: ddy, start: Instant::now(), dur_ms: crate::motion::DUR_REORDER as u64 },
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
        let z = layout.z;
        let mut hover: Option<HoverState> = None;
        let mut new_sub_parent: Option<usize> = self.submenu_parent;
        if let Some(menu) = self.menu.clone() {
            let row_h = menu_row_h(z);
            let mr = menu.menu_rect;
            let mut sub_hit: Option<usize> = None;
            if let Some(pi) = self.submenu_parent {
                if let Some(sr) = submenu_rect(mr, &menu.items, pi, self.view_w, self.view_h, z) {
                    if sr.contains(x, y) {
                        let j = ((y - sr.y) / row_h).floor() as i32;
                        if j >= 0 && (j as usize) < menu.items[pi].submenu.len() {
                            sub_hit = Some(j as usize);
                        }
                    } else if !mr.contains(x, y) {
                        new_sub_parent = None;
                    }
                } else {
                    new_sub_parent = None;
                }
            }
            if let Some(j) = sub_hit {
                hover = Some(HoverState::SubMenu(j));
            } else if mr.contains(x, y) {
                let idx = ((y - mr.y) / row_h).floor() as i32;
                if idx >= 0 && (idx as usize) < menu.items.len() {
                    let i = idx as usize;
                    if !menu.items[i].submenu.is_empty() {
                        new_sub_parent = Some(i);
                    } else {
                        new_sub_parent = None;
                    }
                    hover = Some(HoverState::Menu(i));
                } else {
                    new_sub_parent = None;
                }
            } else {
                new_sub_parent = None;
            }
        }
        if self.submenu_parent != new_sub_parent {
            self.submenu_parent = new_sub_parent;
            cx.notify();
        }
        if hover.is_none() && self.dialog.is_some() {
            let dlg = self.dialog.as_ref().unwrap();
            let ui = dialog_ui(&dlg.kind, self.view_w, self.view_h, z);
            match &dlg.kind {
                DialogKind::GroupView { scroll, items, .. } => {
                    let (_, rects, _) = group_view_layout(ui.box_rect, *scroll, items.len(), z);
                    for (i, r) in rects.iter().enumerate() {
                        if r.contains(x, y) {
                            hover = Some(HoverState::DialogRow(i));
                            break;
                        }
                    }
                }
                DialogKind::NewCategory { scroll, .. } | DialogKind::EditCategory { scroll, .. } => {
                    if let Some(list) = ui.list {
                        if list.contains(x, y) {
                            let pitch = category_pitch(z);
                            let row_h = category_row_h(z);
                            let rel = y - list.y + *scroll;
                            let row = (rel / pitch).floor().max(0.0) as usize;
                            if rel - row as f32 * pitch <= row_h {
                                hover = Some(HoverState::DialogRow(row));
                            }
                        }
                    }
                    if hover.is_none() {
                        if ui.cancel.contains(x, y) {
                            hover = Some(HoverState::DialogButton("cancel"));
                        } else if ui.confirm.contains(x, y) {
                            hover = Some(HoverState::DialogButton("confirm"));
                        } else if ui.delete.map(|r| r.contains(x, y)).unwrap_or(false) {
                            hover = Some(HoverState::DialogButton("delete"));
                        }
                    }
                }
                _ => {
                    if ui.cancel.contains(x, y) {
                        hover = Some(HoverState::DialogButton("cancel"));
                    } else if ui.confirm.contains(x, y) {
                        hover = Some(HoverState::DialogButton("confirm"));
                    } else if ui.secondary.map(|r| r.contains(x, y)).unwrap_or(false) {
                        hover = Some(HoverState::DialogButton("secondary"));
                    } else if ui.close.map(|r| r.contains(x, y)).unwrap_or(false) {
                        hover = Some(HoverState::DialogButton("close"));
                    }
                }
            }
        }
        if hover.is_none() && self.settings_open {
            hover = self.settings_hover_at(x, y, &layout);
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
        self.update_hover(hover, cx);
    }

    pub fn on_scroll_wheel(&mut self, ev: &ScrollEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let dy = match ev.delta {
            ScrollDelta::Lines(p) => p.y * 48.0,
            ScrollDelta::Pixels(p) => p.y.as_f32(),
        };
        let wheel_lines = match ev.delta {
            ScrollDelta::Lines(p) => p.y,
            ScrollDelta::Pixels(p) => p.y.as_f32() / 48.0,
        };
        let x = ev.position.x.as_f32();
        let y = ev.position.y.as_f32();
        if self.fit_mode {
            return;
        }
        let layout = self.compute_layout(self.view_w, self.view_h);

        // 自定义主题编辑器滚动
        if self.theme_editor.is_some() {
            let z = (self.cfg.scale as f32 / 100.0).clamp(0.5, 1.3);
            let box_rect = crate::theme_editor::editor_box_rect(self.view_w, self.view_h, z);
            if let Some(state) = self.theme_editor.as_mut() {
                let lay = crate::theme_editor::editor_layout(
                    box_rect,
                    z,
                    &state.config.bg_type,
                    state.scroll,
                );
                let new = (state.scroll - dy).clamp(0.0, lay.max_scroll);
                if (new - state.scroll).abs() > 0.01 {
                    state.scroll = new;
                    cx.notify();
                }
            }
            return;
        }

        // 设置下拉展开时滚轮先收起浮层
        if self.select_popup.take().is_some() {
            cx.notify();
            return;
        }

        // 对话框滚动
        let z = layout.z;
        let down = -dy;
        let cat_row_count = category_dialog_row_count(self) as f32;
        if let Some(d) = self.dialog.as_mut() {
            let ui = dialog_ui(&d.kind, self.view_w, self.view_h, z);
            match &mut d.kind {
                DialogKind::GroupView { scroll, items, .. } => {
                    let (_, _, max) = group_view_layout(ui.box_rect, *scroll, items.len(), z);
                    *scroll = (*scroll + down).clamp(0.0, max);
                }
                DialogKind::NewCategory { scroll, .. } | DialogKind::EditCategory { scroll, .. } => {
                    if let Some(list) = ui.list {
                        let total = (cat_row_count * category_pitch(z) - 10.0 * z).max(0.0);
                        let max = (total - list.h).max(0.0);
                        *scroll = (*scroll + down).clamp(0.0, max);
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
        // gpui 的滚轮增量：向下滚为负值；统一成「向下滚为正」（down 已在上方计算）
        if layout.sidebar.contains(x, y) {
            let mut names: Vec<String> = vec!["全部".into()];
            names.extend(self.categories.iter().map(|(n, _)| n.clone()));
            if names.is_empty() || wheel_lines == 0.0 {
                return;
            }
            // 不做时间节流：快速滚动/上下交替的每一次滚轮动作都必须响应，不能略过。
            // 只按系统滚轮刻度累计判断是否满一格：
            // - 高精度滚轮把一格拆成多个小增量事件时，凑满一格才切，不会轻滚跳好几格；
            // - 单次事件增量再大也只切一格并清零多余增量（一次滚动只切一栏）；
            // - 反向滚动时丢弃未满一格的残余累计，避免方向错乱。
            let notch = crate::win32::wheel_scroll_lines().max(1.0);
            if self.sidebar_wheel_accum != 0.0
                && self.sidebar_wheel_accum.signum() != -wheel_lines.signum()
            {
                self.sidebar_wheel_accum = 0.0;
            }
            self.sidebar_wheel_accum += -wheel_lines;
            if self.sidebar_wheel_accum.abs() + 1e-3 < notch {
                return;
            }
            let step = if self.sidebar_wheel_accum > 0.0 { 1 } else { -1 };
            self.sidebar_wheel_accum = 0.0;
            let cur = names.iter().position(|n| n == &self.current_class).unwrap_or(0) as i32;
            // 循环切换：最底部继续往下回到最上面（全部），最上面继续往上跳到最底部
            let n = names.len() as i32;
            let next = (cur + step).rem_euclid(n) as usize;
            if next != cur as usize {
                self.set_class_dir(names[next].clone(), cx);
            }
            return;
        }
        if layout.content.contains(x, y) {
            // 内容区滚轮：累积目标位置并在渲染帧里平滑滚动，避免图标整屏硬跳
            self.wheel_scroll_content(down, layout.max_scroll, cx);
        }
    }

    pub fn on_key_down(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.to_lowercase();
        let mods = ev.keystroke.modifiers;
        if self.hk_capturing {
            self.handle_hotkey_key(&key, &mods, cx);
            return;
        }
        if key == "escape" {
            if self.fit_mode {
                self.end_fit_window(cx);
                return;
            }
            if self.theme_editor.is_some() {
                self.cancel_theme_editor(cx);
                return;
            }
            if self.select_popup.take().is_some() {
                cx.notify();
                return;
            }
            if self.menu.take().is_some() {
                self.submenu_parent = None;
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
                self.set_dialog(DialogKind::DeleteFile { path, name });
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
            // 原版：普通单击不选中条目（只清空已有选中与搜索），延迟 200ms 后打开
            self.selected.clear();
            if !self.search_query.is_empty() {
                self.search_query.clear();
                self.search_input.update(cx, |i, cx| i.set_text_silent("", cx));
                self.recompute_visible();
                self.scroll_y = 0.0;
                self.sync_scroll_target();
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
                let ui = dialog_ui(&d.kind, self.view_w, self.view_h, layout.z);
                let mut hit_path: Option<String> = None;
                if let DialogKind::GroupView { items, scroll, .. } = &d.kind {
                    let (content, rects, _) = group_view_layout(ui.box_rect, *scroll, items.len(), layout.z);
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
                if self.settings_closing_at.is_none() {
                    if let Some((id, _)) = self.settings_theme_card_hit(x, y, layout) {
                        if id == "custom" {
                            self.open_theme_editor(cx);
                        }
                    }
                }
                return;
            }
            // 设置页打开时右键面板外只负责收起设置，不触发底层图标/分类菜单
            if self.settings_closing_at.is_none() {
                self.begin_close_settings(cx);
            }
            return;
        }
        if self.menu.is_some() {
            self.menu = None;
            self.submenu_parent = None;
        }
        for (name, r) in layout.category_rows.clone() {
            if r.contains(x, y) {
                // 原版分类按钮右键 = 直接打开“分类设置”对话框（「全部」不可编辑）
                if name != "全部" {
                    self.open_edit_category_dialog(&name, cx);
                }
                return;
            }
        }
        if layout.add_cat.contains(x, y) {
            return;
        }
        if layout.sidebar.contains(x, y) {
            // 原版左侧栏空白处（box1）也属于空白区右键菜单
            self.open_blank_menu((x, y), cx);
            return;
        }
        if layout.content.contains(x, y) {
            if let Some(v) = self.hit_item(x, y, layout) {
                // 原版右键不会给条目打多选高亮（仅记录 selectedFile 用于菜单操作）
                self.open_item_menu(v, (x, y), cx);
            } else {
                self.open_blank_menu((x, y), cx);
            }
        }
    }

    fn handle_menu_click(&mut self, x: f32, y: f32, cx: &mut Context<Self>) {
        let Some(menu) = self.menu.clone() else { return };
        let z = (self.cfg.scale as f32 / 100.0).clamp(0.5, 1.3);
        let row_h = menu_row_h(z);
        // 先判子菜单
        if let Some(pi) = self.submenu_parent {
            if let Some(sr) = submenu_rect(menu.menu_rect, &menu.items, pi, self.view_w, self.view_h, z) {
                if sr.contains(x, y) {
                    let j = ((y - sr.y) / row_h).floor() as i32;
                    if j >= 0 && (j as usize) < menu.items[pi].submenu.len() {
                        let sub_item = menu.items[pi].submenu[j as usize].clone();
                        if !sub_item.disabled {
                            self.submenu_parent = None;
                            self.execute_menu_action(sub_item.action, cx);
                        }
                    } else {
                        self.menu = None;
                        self.submenu_parent = None;
                        cx.notify();
                    }
                    return;
                }
            }
        }
        if menu.menu_rect.contains(x, y) {
            let idx = ((y - menu.menu_rect.y) / row_h).floor() as i32;
            if idx >= 0 && (idx as usize) < menu.items.len() {
                let item = menu.items[idx as usize].clone();
                if !item.submenu.is_empty() {
                    self.submenu_parent = Some(idx as usize);
                    cx.notify();
                } else if !item.disabled {
                    self.submenu_parent = None;
                    self.execute_menu_action(item.action, cx);
                }
            }
        } else {
            self.menu = None;
            self.submenu_parent = None;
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
        let z = layout.z;
        let ui = dialog_ui(&dlg.kind, self.view_w, self.view_h, z);
        match &dlg.kind {
            DialogKind::GroupView { scroll, items, .. } => {
                if ui.close.map(|r| r.contains(x, y)).unwrap_or(false) || !ui.box_rect.contains(x, y) {
                    self.close_dialog(window, cx);
                    return;
                }
                let (content, rects, _) = group_view_layout(ui.box_rect, *scroll, items.len(), z);
                if content.contains(x, y) {
                    for (i, r) in rects.iter().enumerate() {
                        if r.contains(x, y) && i < items.len() {
                            let path = items[i].file_path.clone();
                            let is_dir = items[i].kind == ItemKind::Dir;
                            self.open_path_direct(&path, is_dir, cx);
                            return;
                        }
                    }
                }
            }
            DialogKind::Rename { .. } | DialogKind::GroupRename { .. } | DialogKind::NewGroup { .. } => {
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
            }
            DialogKind::NewFile { .. } => {
                if let Some(input) = ui.input {
                    if input.contains(x, y) {
                        if let Some(d) = self.dialog.as_mut() {
                            if let DialogKind::NewFile { kind } = &mut d.kind {
                                *kind = crate::actions::next_new_file_kind(*kind);
                            }
                        }
                        cx.notify();
                        return;
                    }
                }
                if ui.cancel.contains(x, y) {
                    self.close_dialog(window, cx);
                } else if ui.confirm.contains(x, y) {
                    self.confirm_dialog(window, cx);
                }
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
            DialogKind::ConfirmDeleteGroup { .. } => {
                if ui.cancel.contains(x, y) {
                    self.close_dialog(window, cx);
                } else if ui.confirm.contains(x, y) {
                    self.confirm_dialog(window, cx);
                }
            }
            DialogKind::NewCategory { selected, scroll }
            | DialogKind::EditCategory { selected, scroll, .. } => {
                if !ui.box_rect.contains(x, y) {
                    self.close_dialog(window, cx);
                    return;
                }
                if let Some(input) = ui.input {
                    if input.contains(x, y) {
                        return;
                    }
                }
                if let Some(sr) = ui.search {
                    if sr.contains(x, y) {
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
                if let Some(del) = ui.delete {
                    if del.contains(x, y) {
                        if let DialogKind::EditCategory { original, .. } = &dlg.kind {
                            let name = original.clone();
                            self.delete_category_by_name(&name);
                            self.dialog = None;
                            self.dialog_error = None;
                            self.reload_items();
                            window.focus(&self.focus_handle, cx);
                            cx.notify();
                        }
                        return;
                    }
                }
                if let Some(list) = ui.list {
                    if list.contains(x, y) {
                        let pitch = category_pitch(z);
                        let row_h = category_row_h(z);
                        let rel = y - list.y + *scroll;
                        let row = (rel / pitch).floor().max(0.0) as usize;
                        if rel - row as f32 * pitch <= row_h {
                            let rows = category_dialog_rows(self, selected, *scroll, list, z);
                            if let Some((path, _, _, _)) = rows.get(row) {
                                let path = path.clone();
                                if let Some(d) = self.dialog.as_mut() {
                                    match &mut d.kind {
                                        DialogKind::NewCategory { selected, .. }
                                        | DialogKind::EditCategory { selected, .. } => {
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
            }
            DialogKind::About => {}
        }
    }

    fn handle_settings_click(&mut self, x: f32, y: f32, layout: &Layout, cx: &mut Context<Self>) -> bool {
        self.handle_settings_modal_click(x, y, layout, cx)
    }

    pub fn hotkey_input_rect(&self, layout: &Layout) -> Option<Rect> {
        self.hotkey_input_rect_modal(layout)
    }
}
