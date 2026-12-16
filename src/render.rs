//! gpui 渲染层：主面板（头部/分类栏/网格与列表）、菜单、对话框、设置面板、拖拽反馈。

use gpui::*;
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Instant;

use crate::actions::{category_dialog_rows, dialog_ui};
use crate::app::*;
use crate::files::{FileItem, ItemKind};
use crate::input::TextInput;
use crate::theme::Palette;

const TRANSPARENT: Hsla = Hsla { h: 0.0, s: 0.0, l: 0.0, a: 0.0 };

fn icon_img(path: &str, size: f32) -> AnyElement {
    if path.is_empty() {
        return div().w(px(size)).h(px(size)).into_any_element();
    }
    if path.starts_with("file_icos/") || path.starts_with("imgs/") {
        img(SharedString::from(path.to_string()))
            .size(px(size))
            .object_fit(ObjectFit::Contain)
            .into_any_element()
    } else {
        img(PathBuf::from(path))
            .size(px(size))
            .object_fit(ObjectFit::Contain)
            .into_any_element()
    }
}

fn icon_block(item: &FileItem, size: f32) -> Div {
    if item.is_group && item.group_icons.len() >= 2 {
        let mini = ((size - 4.0) / 2.0).max(8.0);
        let mut grid = div()
            .w(px(size))
            .h(px(size))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(3.0));
        for row_i in 0..2 {
            let mut row = div().flex().flex_row().items_center().gap(px(3.0));
            for col_i in 0..2 {
                let idx = row_i * 2 + col_i;
                let icon = item
                    .group_icons
                    .get(idx)
                    .cloned()
                    .unwrap_or_else(|| item.group_icons[0].clone());
                row = row.child(div().w(px(mini)).h(px(mini)).flex().items_center().justify_center().child(icon_img(&icon, mini - 4.0)));
            }
            grid = grid.child(row);
        }
        grid
    } else if let Some(preview) = &item.preview {
        div()
            .w(px(size))
            .h(px(size))
            .flex()
            .items_center()
            .justify_center()
            .child(icon_img(preview, size * 0.92))
    } else {
        div()
            .w(px(size))
            .h(px(size))
            .flex()
            .items_center()
            .justify_center()
            .child(icon_img(&item.icon, size * 0.9))
    }
}

fn dialog_overlay_style(pal: &Palette) -> Div {
    div().absolute().left(px(0.0)).top(px(0.0)).size_full().bg(pal.overlay)
}

impl TidyApp {
    fn render_item_card(
        &self,
        item: &FileItem,
        pos_rect: Rect,
        icon_size: f32,
        hovered: bool,
        selected: bool,
        content_origin: (f32, f32),
        ox: f32,
        oy: f32,
        pal: &Palette,
    ) -> AnyElement {
        let lx = pos_rect.x - content_origin.0 + ox;
        let ly = pos_rect.y - content_origin.1 + oy;
        let mut card = div()
            .absolute()
            .left(px(lx))
            .top(px(ly))
            .w(px(pos_rect.w))
            .h(px(pos_rect.h))
            .rounded(px(10.0))
            .flex()
            .flex_col()
            .items_center()
            .pt(px(8.0))
            .border_1()
            .border_color(if selected {
                pal.selected_border
            } else if hovered {
                pal.card_border
            } else {
                TRANSPARENT
            })
            .bg(if selected {
                pal.selected_bg
            } else if hovered {
                pal.card_hover
            } else {
                TRANSPARENT
            });
        if hovered {
            card = card.shadow_md();
        }
        let mut icon_area = div()
            .relative()
            .w(px(icon_size))
            .h(px(icon_size))
            .flex()
            .items_center()
            .justify_center()
            .child(icon_block(item, icon_size));
        if item.starred {
            icon_area = icon_area.child(
                div()
                    .absolute()
                    .left(px(-2.0))
                    .top(px(-4.0))
                    .text_size(px(13.0))
                    .text_color(pal.star)
                    .child("★"),
            );
        }
        if selected {
            icon_area = icon_area.child(
                div()
                    .absolute()
                    .right(px(-2.0))
                    .top(px(-2.0))
                    .w(px(17.0))
                    .h(px(17.0))
                    .rounded_full()
                    .bg(pal.accent)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(10.0))
                    .text_color(pal.badge_text)
                    .child("✓"),
            );
        } else if self.current_class != "全部" {
            icon_area = icon_area.child(
                div()
                    .absolute()
                    .right(px(-1.0))
                    .top(px(-1.0))
                    .w(px(15.0))
                    .h(px(15.0))
                    .rounded_full()
                    .bg(pal.accent)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(9.0))
                    .text_color(pal.badge_text)
                    .child("●"),
            );
        }
        if item.is_group && item.item_count > 0 {
            icon_area = icon_area.child(
                div()
                    .absolute()
                    .right(px(-4.0))
                    .bottom(px(-4.0))
                    .px(px(5.0))
                    .h(px(16.0))
                    .rounded_full()
                    .bg(pal.badge_bg)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(10.0))
                    .text_color(pal.badge_text)
                    .child(item.item_count.to_string()),
            );
        }
        card = card
            .child(icon_area)
            .child(
                div()
                    .mt(px(5.0))
                    .px(px(4.0))
                    .max_w(px(pos_rect.w - 8.0))
                    .text_size(px(12.0))
                    .line_height(px(16.0))
                    .text_color(pal.text)
                    .whitespace_nowrap()
                    .truncate()
                    .child(item.file_name.clone()),
            )
            .child(
                div()
                    .text_size(px(10.0))
                    .line_height(px(14.0))
                    .text_color(pal.text_sub)
                    .whitespace_nowrap()
                    .child(item.file_type.clone()),
            );
        card.into_any_element()
    }

    fn render_item_row(
        &self,
        item: &FileItem,
        pos_rect: Rect,
        content_origin: (f32, f32),
        ox: f32,
        oy: f32,
        hovered: bool,
        selected: bool,
        pal: &Palette,
    ) -> AnyElement {
        let lx = pos_rect.x - content_origin.0 + ox;
        let ly = pos_rect.y - content_origin.1 + oy;
        let mut row = div()
            .absolute()
            .left(px(lx))
            .top(px(ly))
            .w(px(pos_rect.w))
            .h(px(pos_rect.h))
            .flex()
            .flex_row()
            .items_center()
            .px(px(14.0))
            .gap(px(12.0))
            .rounded(px(8.0))
            .bg(if selected {
                pal.selected_bg
            } else if hovered {
                pal.card_hover
            } else {
                TRANSPARENT
            })
            .border_b_1()
            .border_color(pal.divider)
            .child(
                div()
                    .w(px(40.0))
                    .h(px(40.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon_block(item, 40.0)),
            )
            .child(
                div()
                    .flex_1()
                    .text_size(px(13.0))
                    .text_color(pal.text)
                    .whitespace_nowrap()
                    .truncate()
                    .child(item.file_name.clone()),
            );
        if item.starred {
            row = row.child(div().text_size(px(13.0)).text_color(pal.star).child("★"));
        }
        if self.current_class != "全部" {
            row = row.child(
                div()
                    .w(px(16.0))
                    .h(px(16.0))
                    .rounded_full()
                    .bg(pal.accent)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(9.0))
                    .text_color(pal.badge_text)
                    .child("●"),
            );
        }
        row = row.child(
            div()
                .w(px(74.0))
                .text_size(px(11.0))
                .text_color(pal.text_sub)
                .text_align(TextAlign::Right)
                .child(item.file_type.clone()),
        );
        row.into_any_element()
    }

    fn render_button(
        &self,
        rect: Rect,
        label: &str,
        pal: &Palette,
        primary: bool,
        danger: bool,
        hovered: bool,
    ) -> AnyElement {
        let bg = if private_primary(primary) {
            pal.accent
        } else if danger {
            pal.danger
        } else if hovered {
            pal.menu_hover
        } else {
            if pal.dark { pal.panel } else { pal.input_bg }
        };
        let fg = if primary || danger { pal.badge_text } else { pal.text };
        div()
            .absolute()
            .left(px(rect.x))
            .top(px(rect.y))
            .w(px(rect.w))
            .h(px(rect.h))
            .rounded(px(8.0))
            .bg(bg)
            .border_1()
            .border_color(if primary || danger {
                TRANSPARENT
            } else if hovered {
                pal.accent
            } else {
                pal.panel_border
            })
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(13.0))
            .text_color(fg)
            .cursor_pointer()
            .child(label.to_string())
            .into_any_element()
    }

    fn render_text_input_at(&self, rect: Rect, pal: &Palette, input: Entity<TextInput>) -> AnyElement {
        div()
            .absolute()
            .left(px(rect.x))
            .top(px(rect.y))
            .w(px(rect.w))
            .h(px(rect.h))
            .flex()
            .items_center()
            .px(px(10.0))
            .rounded(px(8.0))
            .bg(if pal.dark { pal.panel } else { pal.input_bg })
            .border_1()
            .border_color(pal.panel_border)
            .text_color(pal.input_text)
            .text_size(px(14.0))
            .child(input)
            .into_any_element()
    }

    fn render_header(&self, layout: &Layout, pal: &Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = Vec::new();
        // 时钟
        out.push(
            div()
                .absolute()
                .left(px(layout.clock.x))
                .top(px(layout.clock.y))
                .h(px(layout.clock.h))
                .flex()
                .items_center()
                .gap(px(7.0))
                .child(
                    div()
                        .w(px(9.0))
                        .h(px(9.0))
                        .rounded_full()
                        .bg(pal.accent),
                )
                .child(
                    div()
                        .text_size(px(15.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal.text)
                        .child(self.clock.clone()),
                )
                .into_any_element(),
        );
        // 返回
        let back_hover = self.hover == Some(HoverState::Header("back"));
        out.push(
            div()
                .absolute()
                .left(px(layout.back.x))
                .top(px(layout.back.y))
                .w(px(layout.back.w))
                .h(px(layout.back.h))
                .rounded(px(8.0))
                .bg(if back_hover { pal.accent_soft } else { pal.panel })
                .border_1()
                .border_color(if back_hover { pal.accent } else { pal.panel_border })
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .text_size(px(15.0))
                .text_color(if back_hover { pal.accent } else { pal.text_sub })
                .child("←")
                .into_any_element(),
        );
        // 面包屑
        for i in 0..layout.crumb_count {
            let (r, depth) = layout.crumbs[i];
            let is_last = depth + 1 == layout.crumb_count.max(1) && self.dir_stack.len() == depth;
            let label = if depth == 0 {
                "桌面".to_string()
            } else {
                self.dir_stack
                    .get(depth - 1)
                    .and_then(|p| std::path::Path::new(p).file_name())
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default()
            };
            out.push(
                div()
                    .absolute()
                    .left(px(r.x))
                    .top(px(r.y))
                    .w(px(r.w))
                    .h(px(r.h))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(6.0))
                    .text_size(px(13.0))
                    .text_color(if is_last { pal.text } else { pal.accent })
                    .whitespace_nowrap()
                    .truncate()
                    .child(label)
                    .into_any_element(),
            );
            if i + 1 < layout.crumb_count {
                out.push(
                    div()
                        .absolute()
                        .left(px(r.right() + 1.0))
                        .top(px(r.y + 6.0))
                        .h(px(20.0))
                        .text_size(px(12.0))
                        .text_color(pal.text_dim)
                        .child("/")
                        .into_any_element(),
                );
            }
        }
        // 搜索框
        out.push(self.render_text_input_at(layout.search, pal, self.search_input.clone()));
        // 视图切换
        let view_hover = self.hover == Some(HoverState::Header("view"));
        let view_icon = if self.view == ViewMode::Grid { "☰" } else { "▦" };
        out.push(
            div()
                .absolute()
                .left(px(layout.view_btn.x))
                .top(px(layout.view_btn.y))
                .w(px(layout.view_btn.w))
                .h(px(layout.view_btn.h))
                .rounded(px(8.0))
                .bg(if view_hover { pal.accent_soft } else { pal.panel })
                .border_1()
                .border_color(if view_hover { pal.accent } else { pal.panel_border })
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .text_size(px(17.0))
                .text_color(if view_hover { pal.accent } else { pal.text_sub })
                .child(view_icon)
                .into_any_element(),
        );
        // 设置
        let set_hover = self.hover == Some(HoverState::Header("settings"));
        out.push(
            div()
                .absolute()
                .left(px(layout.settings_btn.x))
                .top(px(layout.settings_btn.y))
                .w(px(layout.settings_btn.w))
                .h(px(layout.settings_btn.h))
                .rounded(px(8.0))
                .bg(if set_hover { pal.accent_soft } else { pal.panel })
                .border_1()
                .border_color(if set_hover { pal.accent } else { pal.panel_border })
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .text_size(px(17.0))
                .text_color(if set_hover { pal.accent } else { pal.text_sub })
                .child("⚙")
                .into_any_element(),
        );
        // 分隔线
        out.push(
            div()
                .absolute()
                .left(px(PAD))
                .top(px(layout.header.bottom() + 4.0))
                .w(px((layout.w - PAD * 2.0).max(0.0)))
                .h(px(1.0))
                .bg(pal.divider)
                .into_any_element(),
        );
        let _ = cx;
        out
    }

    fn render_sidebar(&self, layout: &Layout, pal: &Palette) -> Vec<AnyElement> {
        let mut out = Vec::new();
        for (name, r) in &layout.category_rows {
            let active = &self.current_class == name;
            let hovered = matches!(&self.hover, Some(HoverState::Category(n)) if n == name);
            let count = if name == "全部" {
                self.items.len()
            } else {
                self.categories
                    .iter()
                    .find(|(n, _)| n == name)
                    .map(|(_, c)| *c)
                    .unwrap_or(0)
            };
            let mut btn = div()
                .absolute()
                .left(px(r.x))
                .top(px(r.y))
                .w(px(r.w))
                .h(px(r.h))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .px(px(10.0))
                .rounded(px(8.0))
                .cursor_pointer()
                .bg(if active {
                    pal.class_active_bg
                } else if hovered {
                    pal.panel
                } else {
                    TRANSPARENT
                })
                .text_size(px(13.0))
                .text_color(if active {
                    pal.class_active
                } else if hovered {
                    pal.text
                } else {
                    pal.text_sub
                });
            btn = btn
                .child(div().truncate().child(name.clone()))
                .child(div().text_size(px(10.0)).text_color(pal.text_dim).child(count.to_string()));
            out.push(btn.into_any_element());
        }
        let add_hover = self.hover == Some(HoverState::Header("add_cat"));
        out.push(
            div()
                .absolute()
                .left(px(layout.add_cat.x))
                .top(px(layout.add_cat.y))
                .w(px(layout.add_cat.w))
                .h(px(layout.add_cat.h))
                .rounded(px(8.0))
                .bg(if add_hover { pal.accent_soft } else { TRANSPARENT })
                .border_1()
                .border_color(if add_hover { pal.accent } else { pal.panel_border })
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .text_size(px(12.0))
                .text_color(if add_hover { pal.accent } else { pal.text_sub })
                .child("+ 新建分类")
                .into_any_element(),
        );
        out
    }

    fn render_content(&self, layout: &Layout, pal: &Palette) -> AnyElement {
        let mut children: Vec<AnyElement> = Vec::new();
        if self.visible.is_empty() {
            let msg = if !self.search_query.trim().is_empty() {
                "没有找到匹配的项目"
            } else if self.current_class != "全部" {
                "这个分类还没有文件"
            } else {
                "这个文件夹是空的"
            };
            children.push(
                div()
                    .absolute()
                    .left(px(0.0))
                    .top(px((layout.content.h / 2.0 - 24.0).max(0.0)))
                    .w(px(layout.content.w))
                    .flex()
                    .justify_center()
                    .text_size(px(14.0))
                    .text_color(pal.text_dim)
                    .child(msg)
                    .into_any_element(),
            );
        }
        let order = self.display_order();
        let dragging_paths: HashSet<String> = self
            .press
            .as_ref()
            .filter(|p| p.dragging)
            .map(|p| p.dragged_paths.iter().cloned().collect())
            .unwrap_or_default();
        let origin = (layout.content.x, layout.content.y);
        for (pos, r) in layout.item_rects.iter().enumerate() {
            let Some(&vis) = order.get(pos) else { continue };
            let Some(&item_idx) = self.visible.get(vis) else { continue };
            let item = &self.items[item_idx];
            if dragging_paths.contains(&item.file_path) {
                continue;
            }
            if r.bottom() < layout.content.y || r.y > layout.content.bottom() {
                continue;
            }
            let mut ox = 0.0;
            let mut oy = 0.0;
            if let Some(a) = self.anims.get(&item.file_path) {
                let p = (a.start.elapsed().as_secs_f32() * 1000.0 / a.dur_ms as f32).clamp(0.0, 1.0);
                let e = ease_out_cubic(p);
                ox = a.dx * (1.0 - e);
                oy = a.dy * (1.0 - e);
            }
            let hovered = matches!(self.hover, Some(HoverState::Item(v)) if v == vis);
            let selected = self.selected.contains(&item.file_path);
            if self.view == ViewMode::Grid {
                children.push(self.render_item_card(
                    item,
                    *r,
                    layout.icon_size,
                    hovered,
                    selected,
                    origin,
                    ox,
                    oy,
                    pal,
                ));
            } else {
                children.push(self.render_item_row(item, *r, origin, ox, oy, hovered, selected, pal));
            }
        }
        let (opacity, dx) = if let Some((t, _)) = &self.page_out {
            let p = (t.elapsed().as_secs_f32() * 1000.0 / 110.0).clamp(0.0, 1.0);
            (1.0 - 0.8 * p, -self.page_dir * 30.0 * ease_out_cubic(p))
        } else if let Some((t, d)) = &self.page_in {
            let p = (t.elapsed().as_secs_f32() * 1000.0 / 240.0).clamp(0.0, 1.0);
            let e = ease_out_cubic(p);
            (e, *d * 26.0 * (1.0 - e))
        } else {
            (1.0, 0.0)
        };
        div()
            .absolute()
            .left(px(layout.content.x + dx))
            .top(px(layout.content.y))
            .w(px(layout.content.w))
            .h(px(layout.content.h))
            .overflow_hidden()
            .opacity(opacity)
            .children(children)
            .into_any_element()
    }

    fn render_scrollbar(&self, layout: &Layout, pal: &Palette) -> Option<AnyElement> {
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
        Some(
            div()
                .absolute()
                .left(px(layout.content.right() - 3.0))
                .top(px(y))
                .w(px(4.0))
                .h(px(thumb_h))
                .rounded_full()
                .bg(pal.scrollbar)
                .into_any_element(),
        )
    }

    fn render_drag_ghost(&self, layout: &Layout, pal: &Palette) -> Option<AnyElement> {
        let press = self.press.as_ref().filter(|p| p.dragging)?;
        let dragged: Vec<&FileItem> = press
            .dragged_paths
            .iter()
            .filter_map(|p| self.items.iter().find(|i| &i.file_path == p))
            .collect();
        let first = dragged.first()?;
        let (x, y) = press.last;
        let size = 62.0_f32;
        let count = dragged.len();
        let mut ghost = div()
            .absolute()
            .left(px(x - size / 2.0))
            .top(px(y - size / 2.0))
            .w(px(size))
            .h(px(size))
            .rounded(px(12.0))
            .bg(pal.card_hover)
            .border_1()
            .border_color(pal.accent)
            .shadow_lg()
            .opacity(0.96)
            .flex()
            .items_center()
            .justify_center()
            .child(icon_block(first, size - 12.0));
        if count > 1 {
            ghost = ghost.child(
                div()
                    .absolute()
                    .right(px(-6.0))
                    .top(px(-6.0))
                    .px(px(6.0))
                    .h(px(18.0))
                    .rounded_full()
                    .bg(pal.badge_bg)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(10.0))
                    .text_color(pal.badge_text)
                    .child(format!("{}", count.min(99))),
            );
        }
        let _ = layout;
        Some(ghost.into_any_element())
    }

    fn render_marquee(&self, pal: &Palette) -> Option<AnyElement> {
        let m = self.marquee.as_ref()?;
        let x = m.start.0.min(m.current.0);
        let y = m.start.1.min(m.current.1);
        let w = (m.current.0 - m.start.0).abs();
        let h = (m.current.1 - m.start.1).abs();
        Some(
            div()
                .absolute()
                .left(px(x))
                .top(px(y))
                .w(px(w))
                .h(px(h))
                .rounded(px(4.0))
                .bg(pal.accent_soft)
                .border_1()
                .border_color(pal.accent)
                .into_any_element(),
        )
    }

    fn render_menu(&self, _layout: &Layout, pal: &Palette) -> Option<AnyElement> {
        let menu = self.menu.as_ref()?;
        let mr = menu.menu_rect;
        let mut items = Vec::new();
        for (i, item) in menu.items.iter().enumerate() {
            let hovered = self.hover == Some(HoverState::Menu(i));
            let fg = if item.disabled {
                pal.text_dim
            } else if item.danger {
                pal.danger
            } else {
                pal.text
            };
            let mut row = div()
                .relative()
                .w_full()
                .h(px(32.0))
                .flex()
                .items_center()
                .px(px(12.0))
                .rounded(px(6.0))
                .bg(if hovered && !item.disabled { pal.menu_hover } else { TRANSPARENT })
                .text_size(px(13.0))
                .text_color(fg)
                .child(item.label.clone());
            if item.separator_before {
                row = row.child(
                    div()
                        .absolute()
                        .left(px(8.0))
                        .right(px(8.0))
                        .top(px(-1.0))
                        .h(px(1.0))
                        .bg(pal.divider),
                );
            }
            items.push(row.into_any_element());
        }
        Some(
            div()
                .absolute()
                .left(px(mr.x))
                .top(px(mr.y))
                .w(px(mr.w))
                .h(px(mr.h))
                .py(px(5.0))
                .px(px(4.0))
                .rounded(px(10.0))
                .bg(pal.menu_bg)
                .border_1()
                .border_color(pal.menu_border)
                .shadow_lg()
                .flex()
                .flex_col()
                .children(items)
                .into_any_element(),
        )
    }

    fn render_settings(&self, layout: &Layout, pal: &Palette) -> Vec<AnyElement> {
        let mut out = Vec::new();
        let panel = layout.settings_panel;
        out.push(dialog_overlay_style(pal).opacity(0.25).into_any_element());
        // 面板壳
        out.push(
            div()
                .absolute()
                .left(px(panel.x))
                .top(px(panel.y))
                .w(px(panel.w))
                .h(px(panel.h))
                .rounded(px(12.0))
                .bg(pal.dialog_bg)
                .border_1()
                .border_color(pal.dialog_border)
                .shadow_lg()
                .overflow_hidden()
                .into_any_element(),
        );
        // 标题与关闭
        out.push(
            div()
                .absolute()
                .left(px(panel.x + 18.0))
                .top(px(panel.y + 14.0))
                .text_size(px(17.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pal.text)
                .child("设置")
                .into_any_element(),
        );
        let close_rect = Rect::new(panel.right() - 38.0, panel.y + 12.0, 26.0, 26.0);
        let close_hover = self.hover == Some(HoverState::Header("settings_close"));
        out.push(
            div()
                .absolute()
                .left(px(close_rect.x))
                .top(px(close_rect.y))
                .w(px(close_rect.w))
                .h(px(close_rect.h))
                .rounded(px(6.0))
                .bg(if close_hover { pal.menu_hover } else { TRANSPARENT })
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .text_size(px(15.0))
                .text_color(pal.text_sub)
                .child("✕")
                .into_any_element(),
        );
        // 分隔
        out.push(
            div()
                .absolute()
                .left(px(panel.x + 14.0))
                .top(px(panel.y + 44.0))
                .w(px(panel.w - 28.0))
                .h(px(1.0))
                .bg(pal.divider)
                .into_any_element(),
        );

        let scroll = self.settings_scroll;
        let clip_y = panel.y + 46.0;
        let clip_h = (panel.h - 46.0).max(10.0);
        let mut inner: Vec<AnyElement> = Vec::new();
        for (wi, w) in layout.settings_widgets.iter().enumerate() {
            let rect = Rect::new(w.rect.x - panel.x, w.rect.y - scroll - clip_y, w.rect.w, w.rect.h);
            match &w.kind {
                SettingsWidgetKind::Section(label) => {
                    inner.push(
                        div()
                            .absolute()
                            .left(px(rect.x))
                            .top(px(rect.y + 4.0))
                            .text_size(px(12.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal.accent)
                            .child(label.clone())
                            .into_any_element(),
                    );
                }
                SettingsWidgetKind::Chips { label, .. } => {
                    inner.push(
                        div()
                            .absolute()
                            .left(px(rect.x))
                            .top(px(rect.y + 9.0))
                            .text_size(px(12.0))
                            .text_color(pal.text_sub)
                            .child(label.clone())
                            .into_any_element(),
                    );
                    for (chip_rect, chip_label, _action, active) in &w.chips {
                        let cr = Rect::new(
                            chip_rect.x - panel.x,
                            chip_rect.y - scroll - clip_y,
                            chip_rect.w,
                            chip_rect.h,
                        );
                        let hovered = self.hover == Some(HoverState::Setting(wi));
                        inner.push(
                            div()
                                .absolute()
                                .left(px(cr.x))
                                .top(px(cr.y))
                                .w(px(cr.w))
                                .h(px(cr.h))
                                .rounded(px(6.0))
                                .bg(if *active {
                                    pal.accent
                                } else if hovered {
                                    pal.menu_hover
                                } else {
                                    pal.panel
                                })
                                .border_1()
                                .border_color(if *active { pal.accent } else { pal.panel_border })
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .text_size(px(11.0))
                                .text_color(if *active { pal.badge_text } else { pal.text_sub })
                                .child(chip_label.clone())
                                .into_any_element(),
                        );
                    }
                }
                SettingsWidgetKind::Toggle { label, on, .. } => {
                    let hovered = self.hover == Some(HoverState::Setting(wi));
                    let mut row = div()
                        .absolute()
                        .left(px(rect.x))
                        .top(px(rect.y))
                        .w(px(rect.w))
                        .h(px(rect.h))
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .px(px(8.0))
                        .rounded(px(6.0))
                        .bg(if hovered { pal.menu_hover } else { TRANSPARENT })
                        .cursor_pointer()
                        .text_size(px(12.0))
                        .text_color(pal.text)
                        .child(label.clone());
                    let mut sw = div()
                        .w(px(36.0))
                        .h(px(20.0))
                        .rounded_full()
                        .bg(if *on { pal.accent } else { pal.divider })
                        .relative();
                    let knob_x = if *on { 18.0 } else { 2.0 };
                    sw = sw.child(
                        div()
                            .absolute()
                            .left(px(knob_x))
                            .top(px(2.0))
                            .w(px(16.0))
                            .h(px(16.0))
                            .rounded_full()
                            .bg(rgb(0xffffff)),
                    );
                    row = row.child(sw);
                    inner.push(row.into_any_element());
                }
                SettingsWidgetKind::InputRow { label } => {
                    inner.push(
                        div()
                            .absolute()
                            .left(px(rect.x))
                            .top(px(rect.y + 8.0))
                            .text_size(px(12.0))
                            .text_color(pal.text_sub)
                            .child(label.clone())
                            .into_any_element(),
                    );
                    for (chip_rect, chip_label, _action, _active) in &w.chips {
                        let cr = Rect::new(
                            chip_rect.x - panel.x,
                            chip_rect.y - scroll - clip_y,
                            chip_rect.w,
                            chip_rect.h,
                        );
                        inner.push(
                            div()
                                .absolute()
                                .left(px(cr.x))
                                .top(px(cr.y))
                                .w(px(cr.w))
                                .h(px(cr.h))
                                .rounded(px(6.0))
                                .bg(pal.accent)
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .text_size(px(11.0))
                                .text_color(pal.badge_text)
                                .child(chip_label.clone())
                                .into_any_element(),
                        );
                    }
                    if label == "组合热键" {
                        if let Some(ir) = self.hotkey_input_rect(layout) {
                            let cr = Rect::new(ir.x - panel.x, ir.y - scroll - clip_y, ir.w, ir.h);
                            inner.push(
                                div()
                                    .absolute()
                                    .left(px(cr.x))
                                    .top(px(cr.y))
                                    .w(px(cr.w))
                                    .h(px(cr.h))
                                    .flex()
                                    .items_center()
                                    .px(px(8.0))
                                    .rounded(px(6.0))
                                    .bg(if pal.dark { pal.panel } else { pal.input_bg })
                                    .border_1()
                                    .border_color(pal.panel_border)
                                    .text_color(pal.input_text)
                                    .text_size(px(12.0))
                                    .child(self.hotkey_input.clone())
                                    .into_any_element(),
                            );
                        }
                    }
                }
                SettingsWidgetKind::Button { label, danger, .. } => {
                    let hovered = self.hover == Some(HoverState::Setting(wi));
                    inner.push(
                        div()
                            .absolute()
                            .left(px(rect.x))
                            .top(px(rect.y))
                            .w(px(rect.w))
                            .h(px(rect.h))
                            .rounded(px(6.0))
                            .bg(if hovered { pal.menu_hover } else { pal.panel })
                            .border_1()
                            .border_color(if hovered { pal.accent } else { pal.panel_border })
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .text_size(px(12.0))
                            .text_color(if *danger { pal.danger } else { pal.text })
                            .child(label.clone())
                            .into_any_element(),
                    );
                }
                SettingsWidgetKind::Text(t) => {
                    inner.push(
                        div()
                            .absolute()
                            .left(px(rect.x))
                            .top(px(rect.y))
                            .text_size(px(11.0))
                            .text_color(pal.text_dim)
                            .child(t.clone())
                            .into_any_element(),
                    );
                }
            }
        }
        out.push(
            div()
                .absolute()
                .left(px(panel.x))
                .top(px(clip_y))
                .w(px(panel.w))
                .h(px(clip_h))
                .overflow_hidden()
                .children(inner)
                .into_any_element(),
        );
        out
    }

    fn render_dialog(&self, layout: &Layout, pal: &Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(dlg) = self.dialog.as_ref() else { return Vec::new() };
        let mut out = Vec::new();
        let ui = dialog_ui(&dlg.kind, layout.w, layout.h);
        let b = ui.box_rect;
        out.push(dialog_overlay_style(pal).into_any_element());
        // 对话框外壳
        out.push(
            div()
                .absolute()
                .left(px(b.x))
                .top(px(b.y))
                .w(px(b.w))
                .h(px(b.h))
                .rounded(px(14.0))
                .bg(pal.dialog_bg)
                .border_1()
                .border_color(pal.dialog_border)
                .shadow_lg()
                .overflow_hidden()
                .into_any_element(),
        );
        let title_size = 16.0;
        match &dlg.kind {
            DialogKind::Rename { path, .. } => {
                out.push(
                    div()
                        .absolute()
                        .left(px(b.x + 24.0))
                        .top(px(b.y + 20.0))
                        .text_size(px(title_size))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal.text)
                        .child("重命名")
                        .into_any_element(),
                );
                let cur = std::path::Path::new(path)
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default();
                out.push(
                    div()
                        .absolute()
                        .left(px(b.x + 24.0))
                        .top(px(b.y + 50.0))
                        .w(px(b.w - 48.0))
                        .text_size(px(11.0))
                        .text_color(pal.text_dim)
                        .whitespace_nowrap()
                        .truncate()
                        .child(format!("当前：{cur}"))
                        .into_any_element(),
                );
                if let Some(ir) = ui.input {
                    out.push(self.render_text_input_at(ir, pal, self.dialog_input.clone()));
                }
                if let Some(err) = &self.dialog_error {
                    out.push(
                        div()
                            .absolute()
                            .left(px(b.x + 24.0))
                            .top(px(b.y + 122.0))
                            .text_size(px(11.0))
                            .text_color(pal.danger)
                            .child(err.clone())
                            .into_any_element(),
                    );
                }
                out.push(self.render_button(ui.cancel, "取消", pal, false, false, self.hover == Some(HoverState::DialogButton("cancel"))));
                out.push(self.render_button(ui.confirm, "确认", pal, true, false, self.hover == Some(HoverState::DialogButton("confirm"))));
            }
            DialogKind::GroupRename { .. } => {
                out.push(
                    div()
                        .absolute()
                        .left(px(b.x + 24.0))
                        .top(px(b.y + 20.0))
                        .text_size(px(title_size))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal.text)
                        .child("重命名应用组")
                        .into_any_element(),
                );
                out.push(
                    div()
                        .absolute()
                        .left(px(b.x + 24.0))
                        .top(px(b.y + 50.0))
                        .text_size(px(11.0))
                        .text_color(pal.text_dim)
                        .child("组名会同步更新到分类里的显示名")
                        .into_any_element(),
                );
                if let Some(ir) = ui.input {
                    out.push(self.render_text_input_at(ir, pal, self.dialog_input.clone()));
                }
                if let Some(err) = &self.dialog_error {
                    out.push(
                        div()
                            .absolute()
                            .left(px(b.x + 24.0))
                            .top(px(b.y + 122.0))
                            .text_size(px(11.0))
                            .text_color(pal.danger)
                            .child(err.clone())
                            .into_any_element(),
                    );
                }
                out.push(self.render_button(ui.cancel, "取消", pal, false, false, self.hover == Some(HoverState::DialogButton("cancel"))));
                out.push(self.render_button(ui.confirm, "确认", pal, true, false, self.hover == Some(HoverState::DialogButton("confirm"))));
            }
            DialogKind::DeleteFile { name, .. } => {
                out.push(
                    div()
                        .absolute()
                        .left(px(b.x + 24.0))
                        .top(px(b.y + 20.0))
                        .text_size(px(title_size))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal.danger)
                        .child("确认删除")
                        .into_any_element(),
                );
                out.push(
                    div()
                        .absolute()
                        .left(px(b.x + 24.0))
                        .top(px(b.y + 56.0))
                        .w(px(b.w - 48.0))
                        .text_size(px(13.0))
                        .text_color(pal.text)
                        .child(format!("确定要删除 “{name}” 吗？"))
                        .into_any_element(),
                );
                out.push(
                    div()
                        .absolute()
                        .left(px(b.x + 24.0))
                        .top(px(b.y + 86.0))
                        .w(px(b.w - 48.0))
                        .text_size(px(11.0))
                        .text_color(pal.text_sub)
                        .child("彻底删除不可恢复；移到回收站后可在系统回收站找回。")
                        .into_any_element(),
                );
                if let Some(err) = &self.dialog_error {
                    out.push(
                        div()
                            .absolute()
                            .left(px(b.x + 24.0))
                            .top(px(b.y + 122.0))
                            .text_size(px(11.0))
                            .text_color(pal.danger)
                            .child(err.clone())
                            .into_any_element(),
                    );
                }
                out.push(self.render_button(ui.cancel, "取消", pal, false, false, self.hover == Some(HoverState::DialogButton("cancel"))));
                if let Some(s) = ui.secondary {
                    out.push(self.render_button(s, "移到回收站", pal, false, false, self.hover == Some(HoverState::DialogButton("secondary"))));
                }
                out.push(self.render_button(ui.confirm, "彻底删除", pal, false, true, self.hover == Some(HoverState::DialogButton("confirm"))));
            }
            DialogKind::ConfirmDeleteGroup { name, .. } => {
                out.push(
                    div()
                        .absolute()
                        .left(px(b.x + 24.0))
                        .top(px(b.y + 20.0))
                        .text_size(px(title_size))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal.text)
                        .child("解散应用组")
                        .into_any_element(),
                );
                out.push(
                    div()
                        .absolute()
                        .left(px(b.x + 24.0))
                        .top(px(b.y + 56.0))
                        .w(px(b.w - 48.0))
                        .text_size(px(13.0))
                        .text_color(pal.text)
                        .child(format!("确定要解散 “{name}” 吗？"))
                        .into_any_element(),
                );
                out.push(
                    div()
                        .absolute()
                        .left(px(b.x + 24.0))
                        .top(px(b.y + 86.0))
                        .w(px(b.w - 48.0))
                        .text_size(px(11.0))
                        .text_color(pal.text_sub)
                        .child("组内文件不会被删除，会自动回到主视图。")
                        .into_any_element(),
                );
                out.push(self.render_button(ui.cancel, "取消", pal, false, false, self.hover == Some(HoverState::DialogButton("cancel"))));
                out.push(self.render_button(ui.confirm, "解散组", pal, false, true, self.hover == Some(HoverState::DialogButton("confirm"))));
            }
            DialogKind::ConfirmDeleteCategory { name } => {
                out.push(
                    div()
                        .absolute()
                        .left(px(b.x + 24.0))
                        .top(px(b.y + 20.0))
                        .text_size(px(title_size))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal.text)
                        .child("删除分类")
                        .into_any_element(),
                );
                out.push(
                    div()
                        .absolute()
                        .left(px(b.x + 24.0))
                        .top(px(b.y + 56.0))
                        .w(px(b.w - 48.0))
                        .text_size(px(13.0))
                        .text_color(pal.text)
                        .child(format!("确定要删除分类 “{name}” 吗？"))
                        .into_any_element(),
                );
                out.push(
                    div()
                        .absolute()
                        .left(px(b.x + 24.0))
                        .top(px(b.y + 86.0))
                        .w(px(b.w - 48.0))
                        .text_size(px(11.0))
                        .text_color(pal.text_sub)
                        .child("只会删除这个分类集合，不会删除任何文件。")
                        .into_any_element(),
                );
                out.push(self.render_button(ui.cancel, "取消", pal, false, false, self.hover == Some(HoverState::DialogButton("cancel"))));
                out.push(self.render_button(ui.confirm, "删除", pal, false, true, self.hover == Some(HoverState::DialogButton("confirm"))));
            }
            DialogKind::NewCategory { selected, scroll } | DialogKind::EditCategory { selected, scroll, .. } => {
                let is_edit = matches!(dlg.kind, DialogKind::EditCategory { .. });
                out.push(
                    div()
                        .absolute()
                        .left(px(b.x + 24.0))
                        .top(px(b.y + 18.0))
                        .text_size(px(title_size))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal.text)
                        .child(if is_edit { "编辑分类" } else { "新建分类" })
                        .into_any_element(),
                );
                out.push(
                    div()
                        .absolute()
                        .left(px(b.x + 24.0))
                        .top(px(b.y + 54.0))
                        .text_size(px(11.0))
                        .text_color(pal.text_sub)
                        .child("分类名称")
                        .into_any_element(),
                );
                if let Some(ir) = ui.input {
                    out.push(self.render_text_input_at(ir, pal, self.dialog_input.clone()));
                }
                out.push(
                    div()
                        .absolute()
                        .left(px(b.x + 24.0))
                        .top(px(b.y + 120.0))
                        .text_size(px(11.0))
                        .text_color(pal.text_sub)
                        .child("勾选要归入这个分类的项目（已选中的排在最前）")
                        .into_any_element(),
                );
                if let Some(list) = ui.list {
                    let rows = category_dialog_rows(self, selected, *scroll, list);
                    let mut list_children: Vec<AnyElement> = Vec::new();
                    for (idx, (_path, name, is_sel, r)) in rows.iter().enumerate() {
                        let ly = r.y - list.y;
                        let hovered = self.hover == Some(HoverState::DialogRow(idx));
                        let row = div()
                            .absolute()
                            .left(px(0.0))
                            .top(px(ly))
                            .w(px(list.w))
                            .h(px(30.0))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(10.0))
                            .px(px(10.0))
                            .rounded(px(6.0))
                            .bg(if *is_sel {
                                pal.accent_soft
                            } else if hovered {
                                pal.menu_hover
                            } else {
                                TRANSPARENT
                            })
                            .cursor_pointer()
                            .child(
                                div()
                                    .w(px(16.0))
                                    .h(px(16.0))
                                    .rounded(px(4.0))
                                    .bg(if *is_sel { pal.accent } else { TRANSPARENT })
                                    .border_1()
                                    .border_color(if *is_sel { pal.accent } else { pal.text_dim })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(10.0))
                                    .text_color(pal.badge_text)
                                    .child(if *is_sel { "✓" } else { "" }),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .text_size(px(12.0))
                                    .text_color(pal.text)
                                    .whitespace_nowrap()
                                    .truncate()
                                    .child(name.clone()),
                            );
                        list_children.push(row.into_any_element());
                    }
                    out.push(
                        div()
                            .absolute()
                            .left(px(list.x))
                            .top(px(list.y))
                            .w(px(list.w))
                            .h(px(list.h))
                            .rounded(px(8.0))
                            .bg(if pal.dark { pal.panel } else { pal.input_bg })
                            .border_1()
                            .border_color(pal.panel_border)
                            .overflow_hidden()
                            .children(list_children)
                            .into_any_element(),
                    );
                }
                if let Some(err) = &self.dialog_error {
                    out.push(
                        div()
                            .absolute()
                            .left(px(b.x + 24.0))
                            .top(px(b.bottom() - 54.0))
                            .text_size(px(11.0))
                            .text_color(pal.danger)
                            .child(err.clone())
                            .into_any_element(),
                    );
                }
                out.push(self.render_button(ui.cancel, "取消", pal, false, false, self.hover == Some(HoverState::DialogButton("cancel"))));
                out.push(self.render_button(ui.confirm, "确定", pal, true, false, self.hover == Some(HoverState::DialogButton("confirm"))));
            }
            DialogKind::GroupView { name, scroll, items, .. } => {
                out.push(
                    div()
                        .absolute()
                        .left(px(b.x + 22.0))
                        .top(px(b.y + 18.0))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .text_size(px(title_size))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal.text)
                        .child(name.clone())
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(pal.text_sub)
                                .child(format!("· {} 项", items.len())),
                        )
                        .into_any_element(),
                );
                if let Some(cr) = ui.close {
                    let hovered = self.hover == Some(HoverState::DialogButton("close"));
                    out.push(
                        div()
                            .absolute()
                            .left(px(cr.x))
                            .top(px(cr.y))
                            .w(px(cr.w))
                            .h(px(cr.h))
                            .rounded(px(6.0))
                            .bg(if hovered { pal.menu_hover } else { TRANSPARENT })
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .text_size(px(15.0))
                            .text_color(pal.text_sub)
                            .child("✕")
                            .into_any_element(),
                    );
                }
                let (content, rects, _) = crate::interaction::group_view_layout(b, *scroll, items.len());
                if items.is_empty() {
                    out.push(
                        div()
                            .absolute()
                            .left(px(b.x + 22.0))
                            .top(px(b.y + b.h / 2.0 - 20.0))
                            .w(px(b.w - 44.0))
                            .flex()
                            .justify_center()
                            .text_size(px(13.0))
                            .text_color(pal.text_dim)
                            .child("这个组还没有成员：从主视图把文件拖到组图标上即可加入")
                            .into_any_element(),
                    );
                } else {
                    let mut cards = Vec::new();
                    for (i, r) in rects.iter().enumerate() {
                        if r.bottom() < content.y || r.y > content.bottom() {
                            continue;
                        }
                        let item = &items[i];
                        let lx = r.x - content.x;
                        let ly = r.y - content.y;
                        let hovered = self.hover == Some(HoverState::DialogRow(i));
                        let mut card = div()
                            .absolute()
                            .left(px(lx))
                            .top(px(ly))
                            .w(px(r.w))
                            .h(px(r.h))
                            .rounded(px(10.0))
                            .flex()
                            .flex_col()
                            .items_center()
                            .pt(px(8.0))
                            .border_1()
                            .border_color(if hovered { pal.card_border } else { TRANSPARENT })
                            .bg(if hovered { pal.card_hover } else { TRANSPARENT })
                            .cursor_pointer();
                        if hovered {
                            card = card.shadow_md();
                        }
                        card = card
                            .child(icon_block(item, 64.0))
                            .child(
                                div()
                                    .mt(px(6.0))
                                    .max_w(px(r.w - 8.0))
                                    .text_size(px(12.0))
                                    .text_color(pal.text)
                                    .whitespace_nowrap()
                                    .truncate()
                                    .child(item.file_name.clone()),
                            );
                        cards.push(card.into_any_element());
                    }
                    out.push(
                        div()
                            .absolute()
                            .left(px(content.x))
                            .top(px(content.y))
                            .w(px(content.w))
                            .h(px(content.h))
                            .overflow_hidden()
                            .children(cards)
                            .into_any_element(),
                    );
                }
            }
            DialogKind::About => {
                out.push(
                    div()
                        .absolute()
                        .left(px(b.x + 24.0))
                        .top(px(b.y + 20.0))
                        .text_size(px(title_size))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal.text)
                        .child("TidyDesk")
                        .into_any_element(),
                );
                out.push(
                    div()
                        .absolute()
                        .left(px(b.x + 24.0))
                        .top(px(b.y + 56.0))
                        .text_size(px(12.0))
                        .text_color(pal.text_sub)
                        .child(format!("v{} · Rust + GPUI", crate::config::APP_VERSION))
                        .into_any_element(),
                );
                out.push(self.render_button(ui.confirm, "关闭", pal, true, false, false));
            }
        }
        let _ = cx;
        out
    }
}

fn private_primary(primary: bool) -> bool {
    primary
}

impl Render for TidyApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let size = window.bounds().size;
        self.view_w = size.width.as_f32();
        self.view_h = size.height.as_f32();
        let l0 = self.compute_layout(self.view_w, self.view_h);
        if self.scroll_y > l0.max_scroll {
            self.scroll_y = l0.max_scroll;
        }
        let layout = self.compute_layout(self.view_w, self.view_h);

        // 焦点与输入框预填
        if self.needs_focus_dialog {
            if self.dialog.as_ref().map(|d| d.uses_text_input()).unwrap_or(false) {
                let fh = self.dialog_input.read(cx).focus_handle.clone();
                window.focus(&fh, cx);
            }
            self.needs_focus_dialog = false;
        }
        if self.needs_focus_root {
            window.focus(&self.focus_handle, cx);
            self.needs_focus_root = false;
        }
        if self.needs_hotkey_prefill {
            let t = self.cfg.cf_hotkey.clone();
            self.hotkey_input.update(cx, |i, cx| i.set_text_silent(&t, cx));
            self.needs_hotkey_prefill = false;
        }
        if self.settings_open {
            self.settings_scroll = self.settings_scroll.clamp(0.0, layout.settings_max_scroll);
        }

        if self.applied_blur != Some(self.cfg.blur_bg) {
            self.applied_blur = Some(self.cfg.blur_bg);
            window.set_background_appearance(if self.cfg.blur_bg {
                WindowBackgroundAppearance::Blurred
            } else {
                WindowBackgroundAppearance::Opaque
            });
        }
        let bg_alpha = if self.cfg.blur_bg { 0.88 } else { 1.0 };
        let pal = self.palette;
        let mut children: Vec<AnyElement> = Vec::new();
        children.extend(self.render_header(&layout, &pal, cx));
        children.extend(self.render_sidebar(&layout, &pal));
        children.push(self.render_content(&layout, &pal));
        if let Some(sb) = self.render_scrollbar(&layout, &pal) {
            children.push(sb);
        }
        if let Some(ghost) = self.render_drag_ghost(&layout, &pal) {
            children.push(ghost);
        }
        if let Some(m) = self.render_marquee(&pal) {
            children.push(m);
        }
        if self.settings_open {
            children.extend(self.render_settings(&layout, &pal));
        }
        if self.dialog.is_some() {
            children.extend(self.render_dialog(&layout, &pal, cx));
        }
        if let Some(menu) = self.render_menu(&layout, &pal) {
            children.push(menu);
        }

        div()
            .id("tidydesk-root")
            .relative()
            .size_full()
            .rounded(px(10.0))
            .overflow_hidden()
            .font_family("Microsoft YaHei")
            .bg(linear_gradient(
                135.0,
                linear_color_stop(pal.bg1.opacity(bg_alpha), 0.0),
                linear_color_stop(pal.bg2.opacity(bg_alpha), 1.0),
            ))
            .text_color(pal.text)
            .track_focus(&self.focus_handle)
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_scroll(cx.listener(Self::on_scroll_wheel))
            .on_key_down(cx.listener(Self::on_key_down))
            .children(children)
    }
}

fn _unused(_: &Instant, _: &ItemKind) {}
