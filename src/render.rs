//! gpui 渲染层：主面板（头部/分类栏/网格与列表）、菜单、对话框、设置面板、拖拽反馈。

use gpui::*;
use std::collections::HashSet;
use std::path::PathBuf;

use crate::actions::{category_dialog_rows, dialog_ui, new_file_kind_label};
use crate::app::*;
use crate::files::FileItem;
use crate::input::TextInput;
use crate::theme::Palette;

const TRANSPARENT: Hsla = Hsla { h: 0.0, s: 0.0, l: 0.0, a: 0.0 };

fn hs(hex: u32) -> Hsla {
    rgb(hex).into()
}

fn hsla(hex: u32, alpha: f32) -> Hsla {
    let mut c = hs(hex);
    c.a = alpha;
    c
}

/// 两个颜色按进度线性混合（hover 过渡用）
fn mix_color(a: Hsla, b: Hsla, t: f32) -> Hsla {
    let t = t.clamp(0.0, 1.0);
    let a: Rgba = a.into();
    let b: Rgba = b.into();
    Rgba {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
    .into()
}

/// 内嵌 FontAwesome 6 Solid 的 family 名（main.rs 启动时注册）
pub const FA_FAMILY: &str = "Font Awesome 6 Free Solid";
pub const FA_FOLDER_OPEN: u32 = 0xf07c;
pub const FA_COPY: u32 = 0xf0c5;
pub const FA_EDIT: u32 = 0xf044;
pub const FA_BRUSH: u32 = 0xf1fc;
pub const FA_OBJECT_GROUP: u32 = 0xf247;
pub const FA_TRASH_ALT: u32 = 0xf2ed;
pub const FA_PASTE: u32 = 0xf0ea;
pub const FA_PLUS: u32 = 0xf067;
pub const FA_CHEVRON_RIGHT: u32 = 0xf054;
pub const FA_LAYER_GROUP: u32 = 0xf5fd;
pub const FA_TIMES_CIRCLE: u32 = 0xf057;
pub const FA_MINUS_CIRCLE: u32 = 0xf056;
pub const FA_CLOCK: u32 = 0xf017;
pub const FA_ARROW_UP: u32 = 0xf062;
pub const FA_ARROW_RIGHT: u32 = 0xf061;
pub const FA_LIST: u32 = 0xf03a;
pub const FA_TH_LARGE: u32 = 0xf009;
pub const FA_COG: u32 = 0xf013;
pub const FA_TIMES: u32 = 0xf00d;

pub fn fa_glyph(code: u32) -> String {
    char::from_u32(code).unwrap_or('\u{25a1}').to_string()
}

/// 星标图标：圆角描边星（未标星）/ 圆角实心星（标星），SVG 矢量按主题着色
fn star_icon(size: f32, starred: bool, pal: &Palette) -> AnyElement {
    let color = if starred {
        hs(0xf0b030)
    } else if pal.dark {
        hsla(0xffffff, 0.60)
    } else {
        hsla(0x000000, 0.45)
    };
    svg()
        .path(if starred {
            "imgs/star-filled.svg"
        } else {
            "imgs/star-outline.svg"
        })
        .w(px(size))
        .h(px(size))
        .text_color(color)
        .into_any_element()
}

/// 生成一个 FontAwesome 图标元素（宽度固定为 size，避免菜单项图标列错位）
pub fn fa_icon(code: u32, size: f32, color: Hsla) -> Div {
    div()
        .w(px(size))
        .flex()
        .items_center()
        .justify_center()
        .font_family(FA_FAMILY)
        .text_size(px(size))
        .line_height(px(size))
        .text_color(color)
        .child(fa_glyph(code))
}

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

fn icon_block(item: &FileItem, size: f32, pal: &Palette) -> Div {
    if item.is_group {
        let pad = size * (6.0 / 64.0);
        let gap = size * (3.0 / 64.0);
        let cell = ((size - pad * 2.0 - gap) / 2.0).max(4.0);
        let mut grid = div()
            .w(px(size))
            .h(px(size))
            .rounded(px(size * 0.1875))
            .p(px(pad))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(gap))
            .bg(if pal.dark { hsla(0x323246, 0.50) } else { hsla(0xffffff, 0.70) });
        for row_i in 0..2 {
            let mut row = div().flex().flex_row().items_center().gap(px(gap));
            for col_i in 0..2 {
                let idx = row_i * 2 + col_i;
                let cell_el = if let Some(icon) = item.group_icons.get(idx) {
                    div()
                        .w(px(cell))
                        .h(px(cell))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon_img(icon, cell))
                } else {
                    div()
                        .w(px(cell))
                        .h(px(cell))
                        .rounded(px(size * 0.0625))
                        .bg(hsla(0xffffff, 0.05))
                };
                row = row.child(cell_el);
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

impl TidyApp {
    fn render_item_card(
        &self,
        item: &FileItem,
        pos_rect: Rect,
        icon_size: f32,
        hovered: bool,
        selected: bool,
        menu_target: bool,
        content_origin: (f32, f32),
        ox: f32,
        oy: f32,
        pal: &Palette,
        z: f32,
        item_alpha: f32,
    ) -> AnyElement {
        let lx = pos_rect.x - content_origin.0 + ox;
        let ly = pos_rect.y - content_origin.1 + oy;
        let pad_x = 15.0 * z;
        let pad_top = 20.0 * z;
        let mut card = div()
            .absolute()
            .left(px(lx))
            .top(px(ly))
            .w(px(pos_rect.w))
            .h(px(pos_rect.h))
            .rounded(px(15.0 * z))
            .flex()
            .flex_col()
            .items_center()
            .pt(px(pad_top))
            .px(px(pad_x))
            .border(px(if selected || menu_target { 2.0 } else { 1.0 }))
            .border_color(if menu_target {
                pal.accent
            } else if selected {
                pal.selected_border
            } else if hovered {
                pal.card_border
            } else {
                TRANSPARENT
            })
            .bg(if menu_target {
                pal.accent_soft
            } else if selected {
                pal.selected_bg
            } else if hovered {
                pal.card_hover
            } else {
                TRANSPARENT
            })
            .opacity((if hovered || selected || menu_target { 1.0 } else { 0.9 }) * item_alpha);
        if hovered || menu_target {
            card = card.shadow_lg();
        }
        let icon_area = div()
            .relative()
            .w(px(icon_size))
            .h(px(icon_size))
            .flex()
            .items_center()
            .justify_center()
            .child(icon_block(item, icon_size, pal));
        card = card.child(div().mb(px(15.0 * z)).child(icon_area));
        // 星标：标星的常显，未标星的悬停显示（对应原版 .file-cl 行为）
        if item.starred || hovered {
            let star_size = star_icon_size(ViewMode::Grid, pos_rect, z);
            card = card.child(
                div()
                    .absolute()
                    .left(px(10.0 * z))
                    .top(px(10.0 * z))
                    .w(px(star_size))
                    .h(px(star_size))
                    .child(star_icon(star_size, item.starred, pal)),
            );
        }
        card = card.child(
            div()
                .w(px((pos_rect.w - pad_x * 2.0).max(20.0)))
                .max_h(px(34.0 * z))
                .overflow_hidden()
                .text_size(px(14.0 * z))
                .line_height(px(17.0 * z))
                .font_weight(FontWeight::MEDIUM)
                .text_color(pal.text)
                .text_align(TextAlign::Center)
                .child(item.file_name.clone()),
        );
        card = card.child(
            div()
                .mt(px(5.0 * z))
                .text_size(px(12.0 * z))
                .line_height(px(15.0 * z))
                .text_color(pal.text_sub)
                .text_align(TextAlign::Center)
                .child(item.type_label.clone()),
        );
        if item.is_group && item.item_count > 0 {
            card = card.child(
                div()
                    .absolute()
                    .right(px(10.0 * z))
                    .bottom(px(10.0 * z))
                    .px(px(6.0 * z))
                    .min_w(px(20.0 * z))
                    .h(px(20.0 * z))
                    .rounded_full()
                    .bg(pal.badge_bg)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(11.0 * z))
                    .font_weight(FontWeight::BOLD)
                    .text_color(pal.badge_text)
                    .child(item.item_count.to_string()),
            );
        }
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
        menu_target: bool,
        pal: &Palette,
        z: f32,
        item_alpha: f32,
    ) -> AnyElement {
        let lx = pos_rect.x - content_origin.0 + ox;
        let ly = pos_rect.y - content_origin.1 + oy;
        let row_hover: Hsla = if pal.dark {
            hsla(0xffffff, 0.05)
        } else {
            hsla(0x000000, 0.03)
        };
        let mut row = div()
            .absolute()
            .left(px(lx))
            .top(px(ly))
            .w(px(pos_rect.w))
            .h(px(pos_rect.h))
            .flex()
            .flex_row()
            .items_center()
            .px(px(22.0 * z))
            .bg(if menu_target {
                pal.accent_soft
            } else if selected {
                pal.selected_bg
            } else if hovered {
                row_hover
            } else {
                TRANSPARENT
            })
            .opacity(item_alpha);
        if menu_target || selected {
            row = row.border(px(2.0)).border_color(if menu_target {
                pal.accent
            } else {
                pal.selected_border
            });
        } else {
            row = row.border_b_1().border_color(pal.divider);
        }
        // 应用组行（原版不渲染星标，图标区域留空）
        if !item.is_group {
            let star_w = star_icon_size(ViewMode::List, pos_rect, z);
            row = row.child(
                div()
                    .w(px(star_w))
                    .h(px(star_w))
                    .mr(px(10.0 * z))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(star_icon(star_w, item.starred, pal)),
            );
        }
        let icon_mr = if item.is_group { 12.0 * z } else { 16.0 * z };
        row = row.child(
            div()
                .w(px(40.0 * z))
                .h(px(40.0 * z))
                .mr(px(icon_mr))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .child(icon_block(item, 40.0 * z, pal)),
        );
        row = row.child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .text_size(px(15.5 * z))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if pal.dark { pal.text } else { hs(0x2c3e50) })
                .whitespace_nowrap()
                .truncate()
                .child(item.file_name.clone()),
        );
        row = row.child(
            div()
                .w(px(160.0 * z))
                .flex_none()
                .text_size(px(13.0 * z))
                .text_color(if pal.dark { pal.text_sub } else { hs(0x7f8c8d) })
                .text_align(TextAlign::Right)
                .child(item.type_label.clone()),
        );
        row.into_any_element()
    }


    fn render_text_input_at(&self, rect: Rect, pal: &Palette, input: Entity<TextInput>, z: f32) -> AnyElement {
        div()
            .absolute()
            .left(px(rect.x))
            .top(px(rect.y))
            .w(px(rect.w))
            .h(px(rect.h))
            .flex()
            .items_center()
            .px(px(10.0 * z))
            .rounded(px(8.0 * z))
            .bg(if pal.dark { pal.panel } else { pal.panel })
            .border_1()
            .border_color(if pal.dark { pal.panel_border } else { TRANSPARENT })
            .text_color(pal.input_text)
            .text_size(px(14.0 * z))
            .child(input)
            .into_any_element()
    }

    fn render_header(&self, layout: &Layout, pal: &Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let z = layout.z;
        let mut out = Vec::new();
        // 时钟：FontAwesome 实心时钟图标 + 完整日期时间（原版 .time-display）
        out.push(
            div()
                .absolute()
                .left(px(layout.clock.x))
                .top(px(layout.clock.y))
                .w(px(layout.clock.w))
                .h(px(layout.clock.h))
                .flex()
                .items_center()
                .gap(px(12.0 * z))
                .child(fa_icon(FA_CLOCK, 24.0 * z, pal.accent))
                .child(
                    div()
                        .text_size(px(16.0 * z))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(pal.accent)
                        .whitespace_nowrap()
                        .child(self.clock.clone()),
                )
                .into_any_element(),
        );
        // 返回（无底色，仅 hover 高亮；颜色过渡走 hover token）
        let back_hov = self.ui_hover_value("hdr:back", crate::motion::DUR_HOVER_MOVE);
        out.push(
            div()
                .absolute()
                .left(px(layout.back.x))
                .top(px(layout.back.y))
                .w(px(layout.back.w))
                .h(px(layout.back.h))
                .rounded(px(8.0 * z))
                .bg(mix_color(TRANSPARENT, pal.accent_soft, back_hov))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .child(fa_icon(
                    FA_ARROW_UP,
                    16.0 * z,
                    mix_color(pal.text_sub, pal.accent, back_hov),
                ))
                .into_any_element(),
        );
        // 面包屑整条胶囊
        out.push(
            div()
                .absolute()
                .left(px(layout.crumb_box.x))
                .top(px(layout.crumb_box.y))
                .w(px(layout.crumb_box.w))
                .h(px(layout.crumb_box.h))
                .rounded(px(8.0 * z))
                .bg(pal.panel)
                .into_any_element(),
        );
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
                    .rounded(px(4.0 * z))
                    .px(px(6.0 * z))
                    .text_size(px(14.0 * z))
                    .text_color(pal.accent)
                    .whitespace_nowrap()
                    .truncate()
                    .child(label)
                    .into_any_element(),
            );
            if i + 1 < layout.crumb_count {
                out.push(
                    div()
                        .absolute()
                        .left(px(r.right() + 5.0 * z))
                        .top(px(r.y + 1.0 * z))
                        .h(px(r.h))
                        .flex()
                        .items_center()
                        .text_size(px(13.0 * z))
                        .text_color(pal.text_sub)
                        .child("›")
                        .into_any_element(),
                );
            }
            let _ = is_last;
        }
        // 搜索框
        out.push(self.render_text_input_at(layout.search, pal, self.search_input.clone(), z));
        // 视图切换（图标表示“点下去会切到哪一面”：窗格页显示列表图标，列表页显示窗格图标）
        let view_hov = self.ui_hover_value("hdr:view", crate::motion::DUR_HOVER_MOVE);
        let view_icon = if self.view == ViewMode::Grid { FA_LIST } else { FA_TH_LARGE };
        out.push(
            div()
                .absolute()
                .left(px(layout.view_btn.x))
                .top(px(layout.view_btn.y))
                .w(px(layout.view_btn.w))
                .h(px(layout.view_btn.h))
                .rounded(px(8.0 * z))
                .bg(mix_color(TRANSPARENT, pal.accent_soft, view_hov))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .child(fa_icon(
                    view_icon,
                    16.0 * z,
                    mix_color(hs(0x7f8c8d), pal.accent, view_hov),
                ))
                .into_any_element(),
        );
        // 设置（图标按钮，无底色）
        let set_hov = self.ui_hover_value("hdr:settings", crate::motion::DUR_HOVER_MOVE);
        out.push(
            div()
                .absolute()
                .left(px(layout.settings_btn.x))
                .top(px(layout.settings_btn.y))
                .w(px(layout.settings_btn.w))
                .h(px(layout.settings_btn.h))
                .rounded(px(8.0 * z))
                .bg(mix_color(TRANSPARENT, pal.accent_soft, set_hov))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .child(fa_icon(
                    FA_COG,
                    16.0 * z,
                    mix_color(hs(0x7f8c8d), pal.accent, set_hov),
                ))
                .into_any_element(),
        );
        // 分隔线
        out.push(
            div()
                .absolute()
                .left(px(layout.pad))
                .top(px(layout.divider_y))
                .w(px((layout.w - layout.pad * 2.0).max(0.0)))
                .h(px(1.0))
                .bg(pal.divider)
                .into_any_element(),
        );
        let _ = cx;
        out
    }

    fn render_sidebar(&self, layout: &Layout, pal: &Palette) -> Vec<AnyElement> {
        let z = layout.z;
        let mut out = Vec::new();
        let class_color: Hsla = rgb(0xa9a9a9).into();
        let active_bg: Hsla = if pal.dark {
            pal.class_active_bg
        } else {
            rgb(0x000000).opacity(0.05).into()
        };
        let hover_bg: Hsla = if pal.dark {
            pal.panel
        } else {
            rgb(0x000000).opacity(0.03).into()
        };
        // 选中高亮框单独成层绘制在文字下方：切换分类时在行间滑动（首尾循环时淡入）
        if let Some((_, ar)) = layout
            .category_rows
            .iter()
            .find(|(n, _)| n == &self.current_class)
        {
            let (hl_y, hl_alpha) = if let Some(a) = &self.cat_anim {
                let e = crate::motion::ease_enter(crate::motion::progress_ms(
                    a.start,
                    crate::motion::DUR_CAT_HL,
                ));
                (
                    a.from_y + (a.to_y - a.from_y) * e,
                    a.from_alpha + (a.to_alpha - a.from_alpha) * e,
                )
            } else {
                (ar.y, 1.0)
            };
            out.push(
                div()
                    .absolute()
                    .left(px(ar.x))
                    .top(px(hl_y))
                    .w(px(ar.w))
                    .h(px(ar.h))
                    .rounded(px(9.0 * z))
                    .bg(active_bg)
                    .opacity(hl_alpha)
                    .child(
                        div()
                            .absolute()
                            .left(px(0.0))
                            .top(px(9.0 * z))
                            .w(px(3.0 * z))
                            .h(px(ar.h - 18.0 * z))
                            .rounded(px(2.0 * z))
                            .bg(pal.class_active),
                    )
                    .into_any_element(),
            );
        }
        for (name, r) in &layout.category_rows {
            let active = &self.current_class == name;
            let hov = self.ui_hover_value(
                &format!("cat:{}", name),
                crate::motion::DUR_HOVER_MOVE,
            );
            let lift = if active { 0.0 } else { 1.0 * z * hov };
            let mut btn = div()
                .absolute()
                .left(px(r.x))
                .top(px(r.y - lift))
                .w(px(r.w))
                .h(px(r.h))
                .flex()
                .flex_row()
                .items_center()
                .px(px(12.0 * z))
                .rounded(px(9.0 * z))
                .cursor_pointer()
                .bg(if active {
                    TRANSPARENT
                } else {
                    mix_color(TRANSPARENT, hover_bg, hov)
                })
                .text_size(px(15.0 * z))
                .font_weight(if active {
                    FontWeight::BOLD
                } else {
                    FontWeight::NORMAL
                })
                .text_color(if active {
                    pal.class_active
                } else {
                    mix_color(class_color, pal.text, hov)
                });
            btn = btn.child(div().whitespace_nowrap().truncate().child(name.clone()));
            out.push(btn.into_any_element());
        }
        let add_hov = self.ui_hover_value("hdr:add_cat", crate::motion::DUR_HOVER_MOVE);
        out.push(
            div()
                .absolute()
                .left(px(layout.add_cat.x))
                .top(px(layout.add_cat.y - 1.0 * z * add_hov))
                .w(px(layout.add_cat.w))
                .h(px(layout.add_cat.h))
                .rounded(px(9.0 * z))
                .bg(mix_color(TRANSPARENT, pal.accent_soft, add_hov))
                .border_1()
                .border_dashed()
                .border_color(mix_color(class_color, pal.accent, add_hov))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .text_size(px(15.0 * z))
                .text_color(mix_color(class_color, pal.accent, add_hov))
                .child("+ 新建分类")
                .into_any_element(),
        );
        // 分类栏右侧分隔线
        out.push(
            div()
                .absolute()
                .left(px(layout.sidebar.right()))
                .top(px(layout.sidebar.y))
                .w(px(1.0))
                .h(px(layout.sidebar.h))
                .bg(if pal.dark { pal.divider } else { rgb(0x000000).opacity(0.06).into() })
                .into_any_element(),
        );
        out
    }

    fn render_content(&self, layout: &Layout, pal: &Palette) -> AnyElement {
        let mut children: Vec<AnyElement> = Vec::new();
        if self.visible.is_empty() {
            let msg = if !self.search_query.trim().is_empty() {
                "没有找到匹配的项目"
            } else if self.display_class != "全部" {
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
                    .text_size(px(14.0 * layout.z))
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
        // 网格/列表切换：布局立即切换，仅做 180ms 短促淡入（连续点击时从当前透明度接续）+ 子项错峰落入
        let reduced = crate::motion::reduced_motion();
        let (view_alpha, view_in_start) = if reduced {
            (1.0, None)
        } else if let Some(a) = &self.view_anim {
            let e = crate::motion::ease_enter(crate::motion::progress_ms(
                a.start,
                crate::motion::DUR_VIEW_FADE,
            ));
            // 连续点击时不再重置子项入场延迟，只做透明度平滑接续
            let stagger = if a.from_alpha <= 0.001 { Some(a.start) } else { None };
            (a.from_alpha + (1.0 - a.from_alpha) * e, stagger)
        } else {
            (1.0, None)
        };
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
            if !reduced {
                if let Some(a) = self.anims.get(&item.file_path) {
                    let e = crate::motion::ease_enter(crate::motion::progress_ms(
                        a.start,
                        a.dur_ms as f32,
                    ));
                    // 原版 FLIP：720ms + 进场曲线 cubic-bezier(0.2, 0, 0, 1)
                    ox = a.dx * (1.0 - e);
                    oy = a.dy * (1.0 - e);
                }
            }
            let hovered = !self.settings_open && matches!(self.hover, Some(HoverState::Item(v)) if v == vis);
            let hover_card = if self.settings_open {
                0.0
            } else {
                self.hover_value(vis, crate::motion::DUR_HOVER_MOVE)
            };
            let hover_icon = if self.settings_open {
                0.0
            } else {
                self.hover_value(vis, crate::motion::DUR_HOVER_ICON)
            };
            let mut item_alpha = 1.0_f32;
            if let Some(t) = view_in_start {
                let delay = ((pos as f32) * crate::motion::ITEM_STAGGER_STEP)
                    .min(crate::motion::ITEM_STAGGER_MAX);
                let el = t.elapsed().as_secs_f32() * 1000.0;
                let ip = crate::motion::clamp01((el - delay) / crate::motion::DUR_ITEM_IN);
                let ie = crate::motion::ease_enter(ip);
                item_alpha = 0.35 + 0.65 * ie;
                oy += 10.0 * layout.z * (1.0 - ie);
            }
            if !reduced {
                if let Some(t) = self.drop_flash.get(&item.file_path) {
                    // 松手落位闪动：透明度 0.3 → 1（原版同时有 1.05 → 1 缩放，GPUI 无 transform 未做）
                    let e = crate::motion::ease_enter(crate::motion::progress_ms(
                        *t,
                        crate::motion::DUR_REORDER,
                    ));
                    item_alpha *= 0.3 + 0.7 * e;
                }
            }
            let selected = self.selected.contains(&item.file_path);
            // 右键菜单打开期间，被右键的卡片保留高亮描边，明确当前操作对象
            let menu_target = matches!(
                self.menu.as_ref().map(|m| &m.target),
                Some(MenuTarget::Item(v)) if self.item_at_visible(*v).map(|it| it.file_path.as_str()) == Some(item.file_path.as_str())
            );
            if self.view == ViewMode::Grid {
                // hover 轻抬 2px + 图标放大 6%（原版 transform/scale，无变换矩阵时用尺寸和偏移近似）
                oy -= 2.0 * layout.z * hover_card;
                let icon_sz = layout.icon_size * (1.0 + 0.06 * hover_icon);
                children.push(self.render_item_card(
                    item,
                    *r,
                    icon_sz,
                    hovered,
                    selected,
                    menu_target,
                    origin,
                    ox,
                    oy,
                    pal,
                    layout.z,
                    item_alpha,
                ));
            } else {
                children.push(self.render_item_row(
                    item, *r, origin, ox, oy, hovered, selected, menu_target, pal, layout.z, item_alpha,
                ));
            }
        }
        // 分类翻页：旧内容退场 132ms（ease_exit）→ 过滤生效 → 新内容进场 230ms（ease_enter）
        // 目录进出仍使用 page_in 进场；两者都只改透明度与水平位移
        let (page_opacity, dx) = if let Some(f) = &self.page_flip {
            let (alpha, dx) = f.evaluate();
            (alpha, dx * layout.z)
        } else if let Some(a) = &self.page_in {
            let p = crate::motion::progress_ms(a.start, a.dur_ms);
            let e = crate::motion::ease_enter(p);
            (
                a.from_alpha + (1.0 - a.from_alpha) * e,
                a.from_dx * layout.z * (1.0 - e),
            )
        } else {
            (1.0, 0.0)
        };
        let opacity = page_opacity * view_alpha;
        let mut container = div()
            .absolute()
            .left(px(layout.content.x + dx))
            .top(px(layout.content.y))
            .w(px(layout.content.w))
            .h(px(layout.content.h))
            .overflow_hidden()
            .opacity(opacity);
        if self.view == ViewMode::List {
            container = container
                .rounded(px(12.0 * layout.z))
                .bg(pal.panel);
        }
        container.children(children).into_any_element()
    }

    fn render_scrollbar(&self, layout: &Layout, pal: &Palette) -> Option<AnyElement> {
        let geom = crate::app::scrollbar_geom(layout)?;
        let dragging = self.scroll_drag.is_some();
        Some(
            div()
                .absolute()
                .left(px(geom.thumb.x))
                .top(px(geom.thumb.y))
                .w(px(geom.thumb.w + if dragging { 1.0 } else { 0.0 }))
                .h(px(geom.thumb.h))
                .rounded(px(3.0 * layout.z))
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
            .child(icon_block(first, size - 12.0, pal));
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

    fn render_menu_panel(
        &self,
        items: &[MenuItemDef],
        rect: Rect,
        pal: &Palette,
        z: f32,
        hover_idx: Option<usize>,
        sub: bool,
    ) -> AnyElement {
        let row_h = menu_row_h(z);
        let mut rows = Vec::new();
        for (i, item) in items.iter().enumerate() {
            let hovered = hover_idx == Some(i);
            let (icon_code, icon_color, text_color) = menu_item_style(item, pal);
            let mut row = div()
                .w_full()
                .h(px(row_h))
                .flex()
                .flex_row()
                .items_center()
                .px(px(20.0 * z))
                .bg(if hovered && !item.disabled { pal.menu_hover } else { TRANSPARENT })
                .text_size(px(16.0 * z))
                .text_color(if item.disabled { pal.text_dim } else { text_color });
            // 悬停背景与菜单圆角对齐：首项只圆上边、末项只圆下边
            // （GPUI 的圆角/overflow 裁剪不作用于子元素背景，否则悬停首尾项会盖住圆角变回方形）
            if i == 0 {
                row = row.rounded_t(px(8.0 * z));
            }
            if i + 1 == items.len() {
                row = row.rounded_b(px(8.0 * z));
            }
            row = row
                .child(
                    div()
                        .w(px(20.0 * z))
                        .flex_none()
                        .flex()
                        .items_center()
                        .child(fa_icon(
                            icon_code,
                            16.0 * z,
                            if item.disabled { pal.text_dim } else { icon_color },
                        )),
                )
                .child(div().ml(px(10.0 * z)).whitespace_nowrap().child(item.label.clone()));
            if !item.submenu.is_empty() {
                row = row
                    .child(div().flex_1())
                    .child(fa_icon(FA_CHEVRON_RIGHT, 10.0 * z, pal.accent));
            }
            rows.push(row.into_any_element());
        }
        let _ = sub;
        div()
            .absolute()
            .left(px(rect.x))
            .top(px(rect.y))
            .w(px(rect.w))
            .h(px(rect.h))
            .rounded(px(8.0 * z))
            .bg(pal.menu_bg)
            .shadow_lg()
            .flex()
            .flex_col()
            .overflow_hidden()
            .children(rows)
            .into_any_element()
    }

    fn render_menu_closing(&self, layout: &Layout, pal: &Palette) -> Option<AnyElement> {
        let (menu, sub, t) = self.menu_closing.as_ref()?;
        let z = (self.cfg.scale as f32 / 100.0).clamp(0.5, 1.3);
        let e = crate::motion::ease_exit(crate::motion::progress_ms(
            *t,
            crate::motion::DUR_MENU,
        ));
        let alpha = (1.0 - e).max(0.0);
        if alpha <= 0.001 {
            return None;
        }
        let mut wrap = div()
            .absolute()
            .left(px(0.0))
            .top(px(0.0))
            .w(px(layout.w))
            .h(px(layout.h))
            .opacity(alpha);
        wrap = wrap.child(self.render_menu_panel(
            &menu.items,
            menu.menu_rect,
            pal,
            z,
            None,
            false,
        ));
        if let Some(pi) = sub {
            if let Some(sr) = submenu_rect(
                menu.menu_rect,
                &menu.items,
                *pi,
                self.view_w,
                self.view_h,
                z,
            ) {
                if let Some(parent) = menu.items.get(*pi) {
                    wrap = wrap.child(self.render_menu_panel(
                        &parent.submenu,
                        sr,
                        pal,
                        z,
                        None,
                        true,
                    ));
                }
            }
        }
        Some(wrap.into_any_element())
    }

    fn render_menu(&self, layout: &Layout, pal: &Palette) -> Option<AnyElement> {
        let menu = self.menu.as_ref()?;
        let z = (self.cfg.scale as f32 / 100.0).clamp(0.5, 1.3);
        let hover_main = match self.hover {
            Some(HoverState::Menu(i)) => Some(i),
            _ => None,
        };
        let hover_sub = match self.hover {
            Some(HoverState::SubMenu(j)) => Some(j),
            _ => None,
        };
        // 右键菜单：130ms ease_enter 淡入，并从光标方向滑入 4z（右下展开时起始偏左上，翻转时方向相反）
        let (m_alpha, m_dx, m_dy) = if let Some(t) = self.menu_open_at {
            let e = crate::motion::ease_enter(crate::motion::progress_ms(t, crate::motion::DUR_MENU));
            let k = 1.0 - e;
            let flipped_x = menu.menu_rect.x < menu.pos.0;
            let flipped_y = menu.menu_rect.y < menu.pos.1;
            let sx = if flipped_x { 4.0 } else { -4.0 };
            let sy = if flipped_y { 4.0 } else { -4.0 };
            (e, sx * z * k, sy * z * k)
        } else {
            (1.0, 0.0, 0.0)
        };
        let mut wrap = div()
            .absolute()
            .left(px(m_dx))
            .top(px(m_dy))
            .w(px(layout.w))
            .h(px(layout.h))
            .opacity(m_alpha);
        wrap = wrap.child(self.render_menu_panel(&menu.items, menu.menu_rect, pal, z, hover_main, false));
        if let Some(pi) = self.submenu_parent {
            if let Some(sr) = submenu_rect(
                menu.menu_rect,
                &menu.items,
                pi,
                self.view_w,
                self.view_h,
                z,
            ) {
                if let Some(parent) = menu.items.get(pi) {
                    wrap = wrap.child(self.render_menu_panel(&parent.submenu, sr, pal, z, hover_sub, true));
                }
            }
        }
        Some(wrap.into_any_element())
    }

    fn dialog_btn_custom(
        &self,
        rect: Rect,
        label: &str,
        bg: Hsla,
        bg_hover: Hsla,
        fg: Hsla,
        hovered: bool,
        z: f32,
    ) -> AnyElement {
        div()
            .absolute()
            .left(px(rect.x))
            .top(px(rect.y))
            .w(px(rect.w))
            .h(px(rect.h))
            .rounded(px(8.0 * z))
            .bg(if hovered { bg_hover } else { bg })
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .text_size(px(14.0 * z))
            .font_weight(FontWeight::MEDIUM)
            .text_color(fg)
            .child(label.to_string())
            .into_any_element()
    }

    fn render_dialog_input_box(
        &self,
        rect: Rect,
        pal: &Palette,
        input: Entity<TextInput>,
        z: f32,
        focused: bool,
    ) -> AnyElement {
        let bg = if pal.dark { hs(0xe1e4e6) } else { hs(0xffffff) };
        let fg = hs(0x333333);
        div()
            .absolute()
            .left(px(rect.x))
            .top(px(rect.y))
            .w(px(rect.w))
            .h(px(rect.h))
            .flex()
            .items_center()
            .px(px(15.0 * z))
            .rounded(px(8.0 * z))
            .bg(bg)
            .border(px(1.2))
            .border_color(if focused { hs(0x3498db) } else { hs(0xdddddd) })
            .text_color(fg)
            .text_size(px(16.0 * z))
            .child(input)
            .into_any_element()
    }

    fn render_dialog(&self, dlg: &DialogState, layout: &Layout, pal: &Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let z = layout.z;
        let mut out: Vec<AnyElement> = Vec::new();
        let ui = dialog_ui(&dlg.kind, layout.w, layout.h, z);
        let b = ui.box_rect;
        let is_group_view = matches!(dlg.kind, DialogKind::GroupView { .. });
        // 组视图进场采用「横向共享轴」：240ms ease_enter，面板 X +26z→0 + 淡入，
        // 遮罩 0→0.35；组内卡片按 120ms/7ms/上限 56ms 错峰（透明度 0.35→1、Y 8z→0）
        let group_enter = if is_group_view {
            self.dialog_open_at.map(|t| {
                let e = crate::motion::ease_enter(crate::motion::progress_ms(t, crate::motion::DUR_ENTER));
                (t, e)
            })
        } else {
            None
        };
        // 遮罩：应用组视图为 rgba(0,0,0,.35)，其余为半透明黑；
        // 普通对话框遮罩随 springIn 的透明度关键帧同步淡入（不再硬切闪一下）
        let overlay_bg = if is_group_view {
            hsla(0x000000, 0.35 * group_enter.map(|(_, e)| e).unwrap_or(1.0))
        } else {
            let mut c = pal.overlay;
            if let Some(t) = self.dialog_open_at {
                let p = crate::motion::progress_ms(t, crate::motion::DUR_SPRING);
                c.a *= crate::motion::spring_in(p).0;
            }
            c
        };
        out.push(
            div()
                .absolute()
                .left(px(0.0))
                .top(px(0.0))
                .w(px(layout.w))
                .h(px(layout.h))
                .bg(overlay_bg)
                .into_any_element(),
        );
        let radius = match &dlg.kind {
            DialogKind::NewCategory { .. } | DialogKind::EditCategory { .. } => 12.0 * z,
            DialogKind::GroupView { .. } => 16.0 * z,
            DialogKind::Rename { .. }
            | DialogKind::GroupRename { .. }
            | DialogKind::NewGroup { .. }
            | DialogKind::NewFile { .. }
            | DialogKind::DeleteFile { .. }
            | DialogKind::ConfirmDeleteGroup { .. } => 15.0 * z,
            DialogKind::About => 12.0 * z,
        };
        let use_zzz_bg = pal.zzz && !matches!(dlg.kind, DialogKind::DeleteFile { .. });
        let mut shell = div()
            .absolute()
            .left(px(b.x))
            .top(px(b.y))
            .w(px(b.w))
            .h(px(b.h))
            .rounded(px(radius))
            .bg(if use_zzz_bg { TRANSPARENT } else { pal.dialog_bg })
            .shadow_lg()
            .overflow_hidden();
        if use_zzz_bg {
            shell = shell.child(
                div()
                    .absolute()
                    .left(px(0.0))
                    .top(px(0.0))
                    .w(px(b.w))
                    .h(px(b.h))
                    .child(
                        img("zzz_bg.png")
                            .w(px(b.w))
                            .h(px(b.h))
                            .object_fit(ObjectFit::Cover),
                    ),
            );
        }
        out.push(shell.into_any_element());

        // 常用按钮配色
        let cancel_bg = if pal.dark { hsla(0xffffff, 0.10) } else { hs(0xf0f0f0) };
        let cancel_hover = if pal.dark { hsla(0xffffff, 0.18) } else { hs(0xe3e3e3) };
        let cancel_fg = if pal.dark { pal.text } else { hs(0x333333) };
        let confirm_bg = pal.accent;
        let confirm_hover = if pal.dark { hs(0x7a90f0) } else { hs(0x2980b9) };
        let gray_bg = hs(0xefefef);
        let gray_hover = hs(0xe2e2e2);
        let gray_fg = hs(0x333333);
        let confirm_label = |hover: Option<HoverState>, label: &str| -> bool {
            matches!(hover, Some(HoverState::DialogButton("confirm"))) && label == "确认"
        };
        let _ = confirm_label;

        match &dlg.kind {
            DialogKind::Rename { .. }
            | DialogKind::GroupRename { .. }
            | DialogKind::NewGroup { .. }
            | DialogKind::NewFile { .. } => {
                let title = match &dlg.kind {
                    DialogKind::Rename { .. } => "重命名文件",
                    DialogKind::GroupRename { .. } => "重命名组",
                    DialogKind::NewGroup { .. } => "新建组",
                    _ => "新建文件",
                };
                out.push(
                    div()
                        .absolute()
                        .left(px(b.x + 30.0 * z))
                        .top(px(b.y + 30.0 * z))
                        .text_size(px(18.7 * z))
                        .line_height(px(22.0 * z))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(if pal.dark { pal.text } else { hs(0x2c3e50) })
                        .child(title)
                        .into_any_element(),
                );
                if let Some(ir) = ui.input {
                    if let DialogKind::NewFile { kind } = &dlg.kind {
                        let bg = if pal.dark { hs(0xe1e4e6) } else { hs(0xffffff) };
                        out.push(
                            div()
                                .absolute()
                                .left(px(ir.x))
                                .top(px(ir.y))
                                .w(px(ir.w))
                                .h(px(ir.h))
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .px(px(15.0 * z))
                                .rounded(px(8.0 * z))
                                .bg(bg)
                                .border(px(1.2))
                                .border_color(hs(0xdddddd))
                                .text_size(px(16.0 * z))
                                .text_color(hs(0x333333))
                                .cursor_pointer()
                                .child(new_file_kind_label(*kind).to_string())
                                .child(
                                    div()
                                        .text_size(px(12.0 * z))
                                        .text_color(hs(0x666666))
                                        .child("▾"),
                                )
                                .into_any_element(),
                        );
                    } else {
                        out.push(self.render_dialog_input_box(ir, pal, self.dialog_input.clone(), z, true));
                    }
                }
                if let Some(err) = &self.dialog_error {
                    out.push(
                        div()
                            .absolute()
                            .left(px(b.x + 30.0 * z))
                            .top(px(b.y + 122.0 * z))
                            .text_size(px(12.0 * z))
                            .text_color(hs(0xe53e3e))
                            .child(err.clone())
                            .into_any_element(),
                    );
                }
                out.push(self.dialog_btn_custom(
                    ui.cancel,
                    "取消",
                    cancel_bg,
                    cancel_hover,
                    cancel_fg,
                    self.hover == Some(HoverState::DialogButton("cancel")),
                    z,
                ));
                out.push(self.dialog_btn_custom(
                    ui.confirm,
                    "确认",
                    confirm_bg,
                    confirm_hover,
                    hs(0xffffff),
                    self.hover == Some(HoverState::DialogButton("confirm")),
                    z,
                ));
            }
            DialogKind::DeleteFile { name, .. } => {
                out.push(
                    div()
                        .absolute()
                        .left(px(b.x + 30.0 * z))
                        .top(px(b.y + 30.0 * z))
                        .w(px(b.w - 60.0 * z))
                        .text_size(px(18.7 * z))
                        .line_height(px(23.0 * z))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(hs(0xe74c3c))
                        .text_align(TextAlign::Center)
                        .child("确认删除")
                        .into_any_element(),
                );
                out.push(
                    div()
                        .absolute()
                        .left(px(b.x + 30.0 * z))
                        .top(px(b.y + 68.0 * z))
                        .w(px(b.w - 60.0 * z))
                        .text_size(px(16.0 * z))
                        .line_height(px(23.0 * z))
                        .text_color(if pal.dark { hs(0xcccccc) } else { hs(0x555555) })
                        .text_align(TextAlign::Center)
                        .child(format!(
                            "您确定要删除文件 \"{}\" 吗？此操作不可恢复。",
                            name
                        ))
                        .into_any_element(),
                );
                if let Some(err) = &self.dialog_error {
                    out.push(
                        div()
                            .absolute()
                            .left(px(b.x + 30.0 * z))
                            .top(px(b.y + 104.0 * z))
                            .w(px(b.w - 60.0 * z))
                            .text_size(px(12.0 * z))
                            .text_color(hs(0xe74c3c))
                            .text_align(TextAlign::Center)
                            .child(err.clone())
                            .into_any_element(),
                    );
                }
                out.push(self.dialog_btn_custom(
                    ui.cancel,
                    "取消",
                    gray_bg,
                    gray_hover,
                    gray_fg,
                    self.hover == Some(HoverState::DialogButton("cancel")),
                    z,
                ));
                out.push(self.dialog_btn_custom(
                    ui.confirm,
                    "彻底删除",
                    gray_bg,
                    gray_hover,
                    gray_fg,
                    self.hover == Some(HoverState::DialogButton("confirm")),
                    z,
                ));
                if let Some(s) = ui.secondary {
                    out.push(self.dialog_btn_custom(
                        s,
                        "移到回收站",
                        gray_bg,
                        gray_hover,
                        gray_fg,
                        self.hover == Some(HoverState::DialogButton("secondary")),
                        z,
                    ));
                }
            }
            DialogKind::ConfirmDeleteGroup { name, .. } => {
                // 左侧图标块
                out.push(
                    div()
                        .absolute()
                        .left(px(b.x + 30.0 * z))
                        .top(px(b.y + 30.0 * z))
                        .w(px(52.0 * z))
                        .h(px(52.0 * z))
                        .rounded(px(16.0 * z))
                        .bg(if pal.dark { hsla(0xe74c3c, 0.18) } else { hs(0xfff1ef) })
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(fa_icon(
                            FA_LAYER_GROUP,
                            22.0 * z,
                            if pal.dark { hs(0xffb0a8) } else { hs(0xe74c3c) },
                        ))
                        .into_any_element(),
                );
                let copy_x = b.x + 30.0 * z + 52.0 * z + 16.0 * z;
                let copy_w = (b.right() - 30.0 * z - copy_x).max(40.0);
                out.push(
                    div()
                        .absolute()
                        .left(px(copy_x))
                        .top(px(b.y + 32.0 * z))
                        .w(px(copy_w))
                        .text_size(px(18.7 * z))
                        .line_height(px(22.0 * z))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(hs(0xe74c3c))
                        .child("解散应用组")
                        .into_any_element(),
                );
                out.push(
                    div()
                        .absolute()
                        .left(px(copy_x))
                        .top(px(b.y + 66.0 * z))
                        .w(px(copy_w))
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .text_size(px(16.0 * z))
                        .line_height(px(22.0 * z))
                        .text_color(if pal.dark { hs(0xcccccc) } else { hs(0x555555) })
                        .child("确定要解散应用组“")
                        .child(
                            div()
                                .font_weight(FontWeight::BOLD)
                                .child(if name.is_empty() { "未命名应用组".to_string() } else { name.clone() }),
                        )
                        .child("”吗？")
                        .into_any_element(),
                );
                out.push(
                    div()
                        .absolute()
                        .left(px(b.x + 30.0 * z))
                        .top(px(b.y + 106.0 * z))
                        .w(px(b.w - 60.0 * z))
                        .h(px(52.0 * z))
                        .rounded(px(12.0 * z))
                        .bg(if pal.dark { hsla(0xffffff, 0.06) } else { hs(0xf7f9fc) })
                        .border_1()
                        .border_color(if pal.dark { hsla(0xffffff, 0.10) } else { hs(0xe6ebf2) })
                        .flex()
                        .items_center()
                        .px(px(16.0 * z))
                        .text_size(px(14.0 * z))
                        .text_color(if pal.dark { hs(0xd6dde5) } else { hs(0x58677a) })
                        .child("组内文件不会被删除，会自动回到主视图。")
                        .into_any_element(),
                );
                out.push(self.dialog_btn_custom(
                    ui.cancel,
                    "取消",
                    gray_bg,
                    gray_hover,
                    gray_fg,
                    self.hover == Some(HoverState::DialogButton("cancel")),
                    z,
                ));
                out.push(self.dialog_btn_custom(
                    ui.confirm,
                    "解散组",
                    gray_bg,
                    gray_hover,
                    gray_fg,
                    self.hover == Some(HoverState::DialogButton("confirm")),
                    z,
                ));
            }
            DialogKind::NewCategory { selected, scroll }
            | DialogKind::EditCategory { selected, scroll, .. } => {
                let is_edit = matches!(dlg.kind, DialogKind::EditCategory { .. });
                let border_col = if pal.dark { pal.panel_border } else { hs(0xe2e8f0) };
                // 标题 + 搜索框
                out.push(
                    div()
                        .absolute()
                        .left(px(b.x + 20.0 * z))
                        .top(px(b.y + 15.0 * z))
                        .h(px(30.0 * z))
                        .flex()
                        .items_center()
                        .text_size(px(18.0 * z))
                        .font_weight(FontWeight::BOLD)
                        .text_color(pal.text)
                        .child("分类设置")
                        .into_any_element(),
                );
                if let Some(sr) = ui.search {
                    out.push(
                        div()
                            .absolute()
                            .left(px(sr.x))
                            .top(px(sr.y))
                            .w(px(sr.w))
                            .h(px(sr.h))
                            .rounded(px(8.0 * z))
                            .bg(if pal.dark { pal.panel } else { hsla(0xffffff, 0.70) })
                            .border_1()
                            .border_color(if pal.dark { pal.panel_border } else { TRANSPARENT })
                            .flex()
                            .items_center()
                            .px(px(10.0 * z))
                            .text_size(px(14.0 * z))
                            .text_color(pal.text)
                            .child(self.dialog_search_input.clone())
                            .into_any_element(),
                    );
                }
                // 分类名输入框
                if let Some(ir) = ui.input {
                    let bg = if pal.dark { hs(0xe1e4e6) } else { hs(0xffffff) };
                    let fg = hs(0x333333);
                    out.push(
                        div()
                            .absolute()
                            .left(px(ir.x))
                            .top(px(ir.y))
                            .w(px(ir.w))
                            .h(px(ir.h))
                            .flex()
                            .items_center()
                            .px(px(15.0 * z))
                            .rounded(px(8.0 * z))
                            .bg(bg)
                            .border(px(1.2))
                            .border_color(if pal.dark { hsla(0x000000, 0.10) } else { hs(0xdddddd) })
                            .text_color(fg)
                            .text_size(px(16.0 * z))
                            .child(self.dialog_input.clone())
                            .into_any_element(),
                    );
                }
                // 头部底部分隔线
                out.push(
                    div()
                        .absolute()
                        .left(px(b.x))
                        .top(px(b.y + 108.0 * z - 1.0))
                        .w(px(b.w))
                        .h(px(1.0))
                        .bg(border_col)
                        .into_any_element(),
                );
                if let Some(err) = &self.dialog_error {
                    out.push(
                        div()
                            .absolute()
                            .left(px(b.x + 22.0 * z))
                            .top(px(b.y + 90.0 * z))
                            .text_size(px(10.0 * z))
                            .text_color(hs(0xe53e3e))
                            .child(err.clone())
                            .into_any_element(),
                    );
                }
                // 列表
                if let Some(list) = ui.list {
                    let rows = category_dialog_rows(self, selected, *scroll, list, z);
                    let mut list_children: Vec<AnyElement> = Vec::new();
                    for (idx, (path, _name, is_sel, r)) in rows.iter().enumerate() {
                        let item = self.items.iter().find(|it| &it.file_path == path);
                        let hovered = self.hover == Some(HoverState::DialogRow(idx));
                        let ly = r.y - list.y;
                        let row_bg = if *is_sel {
                            hsla(0x3498db, 0.10)
                        } else if hovered {
                            if pal.dark { hsla(0xffffff, 0.10) } else { hsla(0x000000, 0.05) }
                        } else {
                            TRANSPARENT
                        };
                        let name = item
                            .map(|it| it.file_name.clone())
                            .unwrap_or_else(|| path.rsplit(['\\', '/']).next().unwrap_or(path).to_string());
                        let ftype = item.map(|it| it.file_type.clone()).unwrap_or_default();
                        let ico_path = item
                            .map(|it| {
                                if it.is_group {
                                    "imgs/group.png".to_string()
                                } else {
                                    it.icon.clone()
                                }
                            })
                            .unwrap_or_default();
                        let mut row = div()
                            .absolute()
                            .left(px(0.0))
                            .top(px(ly))
                            .w(px(list.w))
                            .h(px(r.h))
                            .rounded(px(8.0 * z))
                            .flex()
                            .flex_row()
                            .items_center()
                            .px(px(10.0 * z))
                            .bg(row_bg)
                            .cursor_pointer()
                            .child(
                                div()
                                    .w(px(24.0 * z))
                                    .h(px(24.0 * z))
                                    .mr(px(12.0 * z))
                                    .flex_none()
                                    .child(icon_img(&ico_path, 24.0 * z)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .text_size(px(14.0 * z))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(pal.text)
                                    .text_align(TextAlign::Center)
                                    .whitespace_nowrap()
                                    .truncate()
                                    .child(name),
                            );
                        if !ftype.is_empty() {
                            row = row.child(
                                div()
                                    .ml(px(12.0 * z))
                                    .flex_none()
                                    .text_size(px(12.0 * z))
                                    .text_color(pal.text_sub)
                                    .whitespace_nowrap()
                                    .child(ftype),
                            );
                        }
                        list_children.push(row.into_any_element());
                    }
                    out.push(
                        div()
                            .absolute()
                            .left(px(list.x))
                            .top(px(list.y))
                            .w(px(list.w))
                            .h(px(list.h))
                            .overflow_hidden()
                            .children(list_children)
                            .into_any_element(),
                    );
                }
                // 底部栏
                out.push(
                    div()
                        .absolute()
                        .left(px(b.x))
                        .top(px(b.bottom() - 66.0 * z))
                        .w(px(b.w))
                        .h(px(1.0))
                        .bg(border_col)
                        .into_any_element(),
                );
                out.push(self.dialog_btn_custom(
                    ui.cancel,
                    "取消",
                    gray_bg,
                    gray_hover,
                    gray_fg,
                    self.hover == Some(HoverState::DialogButton("cancel")),
                    z,
                ));
                if let Some(dr) = ui.delete {
                    if is_edit {
                        out.push(self.dialog_btn_custom(
                            dr,
                            "删除",
                            hs(0xe74c3c),
                            hs(0xc0392b),
                            hs(0xffffff),
                            self.hover == Some(HoverState::DialogButton("delete")),
                            z,
                        ));
                    }
                }
                out.push(self.dialog_btn_custom(
                    ui.confirm,
                    "确认",
                    hs(0x3182ce),
                    hs(0x2b6cb0),
                    hs(0xffffff),
                    self.hover == Some(HoverState::DialogButton("confirm")),
                    z,
                ));
            }
            DialogKind::GroupView { name, scroll, items, .. } => {
                let header_h = 54.0 * z;
                out.push(
                    div()
                        .absolute()
                        .left(px(b.x + 20.0 * z))
                        .top(px(b.y + 16.0 * z))
                        .h(px(22.0 * z))
                        .flex()
                        .items_center()
                        .text_size(px(18.0 * z))
                        .font_weight(FontWeight::BOLD)
                        .text_color(pal.text)
                        .child(name.clone())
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
                            .rounded(px(6.0 * z))
                            .bg(if hovered { pal.accent_soft } else { TRANSPARENT })
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .child(fa_icon(
                                FA_TIMES,
                                18.0 * z,
                                if hovered { pal.accent } else { pal.text_sub },
                            ))
                            .into_any_element(),
                    );
                }
                let (content, rects, _) = crate::interaction::group_view_layout(b, *scroll, items.len(), z);
                if items.is_empty() {
                    out.push(
                        div()
                            .absolute()
                            .left(px(content.x + 20.0 * z))
                            .top(px(content.y + 20.0 * z))
                            .text_size(px(14.0 * z))
                            .text_color(if pal.dark { pal.text_sub } else { hs(0x718096) })
                            .child("组内没有文件")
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
                        // 卡片错峰：延迟 min(i×7ms, 56ms)，单项 120ms ease_enter；
                        // 与网格/列表视图切换共用同一套入场节奏
                        let (stagger_alpha, stagger_oy) = if let Some((t, _)) = group_enter {
                            let elapsed = t.elapsed().as_secs_f32() * 1000.0;
                            let delay = ((i as f32) * crate::motion::ITEM_STAGGER_STEP)
                                .min(crate::motion::ITEM_STAGGER_MAX);
                            let ip = crate::motion::clamp01(
                                (elapsed - delay) / crate::motion::DUR_ITEM_IN,
                            );
                            let ie = crate::motion::ease_enter(ip);
                            (0.35 + 0.65 * ie, 8.0 * z * (1.0 - ie))
                        } else {
                            (1.0, 0.0)
                        };
                        let ly = r.y - content.y + stagger_oy;
                        let hovered = self.hover == Some(HoverState::DialogRow(i));
                        // 组视图内右键菜单打开时，被右键的卡片同样保留高亮描边
                        let menu_target = matches!(
                            self.menu.as_ref().map(|m| &m.target),
                            Some(MenuTarget::GroupViewItem(p)) if p == &item.file_path
                        );
                        let mut card = div()
                            .absolute()
                            .left(px(lx))
                            .top(px(ly))
                            .w(px(r.w))
                            .h(px(r.h))
                            .rounded(px(15.0 * z))
                            .flex()
                            .flex_col()
                            .items_center()
                            .pt(px(20.0 * z))
                            .px(px(15.0 * z))
                            .border(px(if menu_target { 2.0 } else { 1.0 }))
                            .border_color(if menu_target {
                                pal.accent
                            } else if hovered {
                                pal.card_border
                            } else {
                                TRANSPARENT
                            })
                            .bg(if menu_target {
                                pal.accent_soft
                            } else if hovered {
                                pal.card_hover
                            } else {
                                TRANSPARENT
                            })
                            .opacity((if hovered || menu_target { 1.0 } else { 0.9 }) * stagger_alpha)
                            .cursor_pointer();
                        if hovered || menu_target {
                            card = card.shadow_md();
                        }
                        card = card
                            .child(div().mb(px(15.0 * z)).child(icon_block(item, 64.0 * z, pal)))
                            .child(
                                div()
                                    .w(px(r.w - 30.0 * z))
                                    .max_h(px(34.0 * z))
                                    .overflow_hidden()
                                    .text_size(px(14.0 * z))
                                    .line_height(px(17.0 * z))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(pal.text)
                                    .text_align(TextAlign::Center)
                                    .child(item.file_name.clone()),
                            )
                            .child(
                                div()
                                    .mt(px(5.0 * z))
                                    .text_size(px(12.0 * z))
                                    .line_height(px(15.0 * z))
                                    .text_color(pal.text_sub)
                                    .text_align(TextAlign::Center)
                                    .child(item.type_label.clone()),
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
                let _ = header_h;
            }
            DialogKind::About => {
                out.push(
                    div()
                        .absolute()
                        .left(px(b.x + 24.0 * z))
                        .top(px(b.y + 20.0 * z))
                        .text_size(px(16.0 * z))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal.text)
                        .child("TidyDesk")
                        .into_any_element(),
                );
                out.push(
                    div()
                        .absolute()
                        .left(px(b.x + 24.0 * z))
                        .top(px(b.y + 56.0 * z))
                        .text_size(px(12.0 * z))
                        .text_color(pal.text_sub)
                        .child(format!("v{} · Rust + GPUI", crate::config::APP_VERSION))
                        .into_any_element(),
                );
                out.push(self.dialog_btn_custom(
                    ui.confirm,
                    "关闭",
                    confirm_bg,
                    confirm_hover,
                    hs(0xffffff),
                    false,
                    z,
                ));
            }
        }
        let _ = cx;
        // 应用组视图：横向共享轴进场（X +26z→0 + 淡入，240ms ease_enter）
        if is_group_view {
            if let Some((_, e)) = group_enter {
                if e < 1.0 && !out.is_empty() {
                    let overlay = out.remove(0);
                    let wrapped = div()
                        .absolute()
                        .left(px(26.0 * layout.z * (1.0 - e)))
                        .top(px(0.0))
                        .w(px(layout.w))
                        .h(px(layout.h))
                        .opacity(e)
                        .children(out)
                        .into_any_element();
                    return vec![overlay, wrapped];
                }
            }
            return out;
        }
        // 其余对话框弹簧进场（原版 springIn，360ms）：遮罩保持不动，容器层做透明度 + translateY 关键帧
        if let Some(t) = self.dialog_open_at {
            let p = crate::motion::progress_ms(t, crate::motion::DUR_SPRING);
            if p < 1.0 && !out.is_empty() {
                let (alpha, dy, _scale) = crate::motion::spring_in(p);
                let overlay = out.remove(0);
                let wrapped = div()
                    .absolute()
                    .left(px(0.0))
                    .top(px(dy * layout.z))
                    .w(px(layout.w))
                    .h(px(layout.h))
                    .opacity(alpha)
                    .children(out)
                    .into_any_element();
                return vec![overlay, wrapped];
            }
        }
        out
    }
}

fn menu_item_style(item: &MenuItemDef, pal: &Palette) -> (u32, Hsla, Hsla) {
    if !item.submenu.is_empty() {
        return (FA_OBJECT_GROUP, pal.accent, pal.text);
    }
    match &item.action {
        MenuAction::Open | MenuAction::OpenLocation | MenuAction::OpenGroup(_) => {
            (FA_FOLDER_OPEN, pal.accent, pal.text)
        }
        MenuAction::Copy => (FA_COPY, pal.accent, pal.text),
        MenuAction::Rename | MenuAction::RenameGroup(_) => (FA_EDIT, pal.accent, pal.text),
        MenuAction::CustomIcon | MenuAction::RestoreIcon => (FA_BRUSH, pal.accent, pal.text),
        MenuAction::AddToGroup(_) | MenuAction::NewGroup => (FA_OBJECT_GROUP, pal.accent, pal.text),
        MenuAction::RemoveFromGroup { .. } => (FA_MINUS_CIRCLE, hs(0xe67e22), hs(0xe67e22)),
        MenuAction::DeleteFile { .. } => (FA_TRASH_ALT, hs(0xff6366), pal.text),
        MenuAction::DeleteGroup(_) => (FA_TIMES_CIRCLE, pal.accent, pal.text),
        MenuAction::NewFile(_) => (FA_PLUS, pal.accent, pal.text),
        MenuAction::Paste => (FA_PASTE, pal.accent, pal.text),
        MenuAction::Close => (FA_OBJECT_GROUP, pal.accent, pal.text),
    }
}

impl Render for TidyApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let size = window.bounds().size;
        self.view_w = size.width.as_f32();
        self.view_h = size.height.as_f32();
        self.sync_exit_snapshots();
        self.advance_scroll_animation();
        let mut layout = self.compute_layout(self.view_w, self.view_h);
        if self.scroll_y > layout.max_scroll {
            self.scroll_y = layout.max_scroll;
            self.sync_scroll_target();
            layout = self.compute_layout(self.view_w, self.view_h);
        }
        if self.scroll_target > layout.max_scroll {
            self.scroll_target = layout.max_scroll;
        }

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
        if self.settings_open {
            self.settings_scroll = self.settings_scroll.clamp(0.0, layout.settings_max_scroll);
        }

        // 背景模式（对齐原版 applyGlassSettings / load_bgType）：
        // 1 正常 = 主题渐变（可叠自定义背景图）；2 透明 = 全透/浅色薄纱；3 半透明增强 = 主题色半透明贴面
        let bg_normal = self.cfg.bg_type == "1";
        let glass_on = self.cfg.blur_bg && !bg_normal;
        let strength = (100 - self.cfg.blur_effect).clamp(10, 100) as f32;
        let light_theme = self.cfg.theme == "light";
        let want_appearance: u8 = if self.cfg.blur_bg {
            2
        } else if bg_normal {
            0
        } else {
            1
        };
        if self.applied_appearance != Some(want_appearance) {
            self.applied_appearance = Some(want_appearance);
            window.set_background_appearance(match want_appearance {
                2 => WindowBackgroundAppearance::Blurred,
                1 => WindowBackgroundAppearance::Transparent,
                _ => WindowBackgroundAppearance::Opaque,
            });
        }
        self.refresh_bg_render();
        let has_custom_bg = bg_normal && self.cfg.use_bg && !self.cfg.bg.is_empty() && self.bg_render_path.is_some();
        let zzz_bg = bg_normal && self.cfg.theme == "zzz" && !has_custom_bg;
        let solid_bg: Hsla = if bg_normal {
            TRANSPARENT
        } else if self.cfg.bg_type == "2" {
            let a = if glass_on {
                (0.26 + (strength - 50.0) * 0.0068).clamp(0.0, 0.6)
            } else {
                0.0
            };
            if light_theme { hsla(0xffffff, a) } else { hsla(0x000000, a) }
        } else {
            let a = if glass_on {
                (0.30 + (strength - 50.0) * 0.008).clamp(0.02, 0.72)
            } else {
                0.30
            };
            if light_theme { hsla(0xffffff, a) } else { hsla(0x000000, a) }
        };
        let pal = self.palette;
        let mut children: Vec<AnyElement> = Vec::new();
        if bg_normal {
            if self.cfg.use_bg && !self.cfg.bg.is_empty() {
                if let Some(bp) = &self.bg_render_path {
                    children.push(
                        div()
                            .absolute()
                            .left(px(0.0))
                            .top(px(0.0))
                            .w(px(layout.w))
                            .h(px(layout.h))
                            .child(
                                img(PathBuf::from(bp))
                                    .w(px(layout.w))
                                    .h(px(layout.h))
                                    .object_fit(ObjectFit::Cover),
                            )
                            .into_any_element(),
                    );
                }
            } else if self.cfg.theme == "zzz" {
                // 3Z 主题：主背景为内嵌 zzz_bg.png（对应 --bg-gradient: url('/theme/zzz_bg.png')）
                children.push(
                    div()
                        .absolute()
                        .left(px(0.0))
                        .top(px(0.0))
                        .w(px(layout.w))
                        .h(px(layout.h))
                        .child(
                            img("zzz_bg.png")
                                .w(px(layout.w))
                                .h(px(layout.h))
                                .object_fit(ObjectFit::Cover),
                        )
                        .into_any_element(),
                );
            }
        }
        // 主内容（头部/侧栏/文件区/拖拽层）包一层面板内容进场动效：
        // 进场 400ms 淡入 + translateY(8px→0)；退场 280ms 淡出 + translateY(0→6px)
        let (panel_alpha, panel_dy) = if let Some((t, is_in)) = self.panel_anim {
            if is_in {
                let e = crate::motion::ease_enter(crate::motion::progress_ms(t, crate::motion::DUR_PANEL_IN));
                (e, 8.0 * layout.z * (1.0 - e))
            } else {
                let e = crate::motion::ease_exit(crate::motion::progress_ms(t, crate::motion::DUR_PANEL_OUT));
                (1.0 - e, 6.0 * layout.z * e)
            }
        } else {
            (1.0, 0.0)
        };
        let mut main_children: Vec<AnyElement> = Vec::new();
        main_children.extend(self.render_header(&layout, &pal, cx));
        main_children.extend(self.render_sidebar(&layout, &pal));
        main_children.push(self.render_content(&layout, &pal));
        if let Some(sb) = self.render_scrollbar(&layout, &pal) {
            main_children.push(sb);
        }
        if let Some(ghost) = self.render_drag_ghost(&layout, &pal) {
            main_children.push(ghost);
        }
        if let Some(m) = self.render_marquee(&pal) {
            main_children.push(m);
        }
        children.push(
            div()
                .absolute()
                .left(px(0.0))
                .top(px(panel_dy))
                .w(px(layout.w))
                .h(px(layout.h))
                .opacity(panel_alpha)
                .children(main_children)
                .into_any_element(),
        );
        if self.settings_open {
            let (s_alpha, s_overlay, s_dx, s_dy) = if let Some(t) = self.settings_closing_at {
                // 关闭：180ms 淡出 + 上移 14px（fade-out-up 近似）
                let e = crate::motion::ease_exit(crate::motion::progress_ms(
                    t,
                    crate::motion::DUR_EXIT,
                ));
                (1.0 - e, 1.0 - e, 0.0, -14.0 * layout.z * e)
            } else if let Some(t) = self.settings_open_at {
                let e = crate::motion::ease_enter(crate::motion::progress_ms(
                    t,
                    crate::motion::DUR_PANEL_MODAL,
                ));
                (e, e, 18.0 * layout.z * (1.0 - e), 0.0)
            } else {
                (1.0, 1.0, 0.0, 0.0)
            };
            let mut sm = self.render_settings_modal(&layout, &pal, s_overlay.max(0.0));
            if !sm.is_empty() {
                // 遮罩只原地淡入淡出，不跟随面板位移（避免边缘露出缝隙）
                children.push(sm.remove(0));
            }
            if s_alpha < 0.999 || s_dx.abs() > 0.01 || s_dy.abs() > 0.01 {
                children.push(
                    div()
                        .absolute()
                        .left(px(s_dx))
                        .top(px(s_dy))
                        .w(px(layout.w))
                        .h(px(layout.h))
                        .opacity(s_alpha.max(0.0))
                        .children(sm)
                        .into_any_element(),
                );
            } else {
                children.extend(sm);
            }
            if self.settings_closing_at.is_none() {
                if let Some(popup) = self.render_select_popup(&layout, &pal) {
                    children.push(popup);
                }
            }
        }
        if self.theme_editor.is_some() {
            if let Some(editor) = self.render_theme_editor(&layout, &pal) {
                children.push(editor);
            }
        }
        // 退场中的对话框快照：淡出 + 上移（原版 fade-out-up；只做透明度与位移近似）
        if let Some((dlg, t)) = &self.dialog_closing {
            let e = crate::motion::ease_exit(crate::motion::progress_ms(
                *t,
                crate::motion::DUR_EXIT,
            ));
            let alpha = (1.0 - e).max(0.0);
            if alpha > 0.001 {
                let mut out = self.render_dialog(dlg, &layout, &pal, cx);
                if !out.is_empty() {
                    let overlay = out.remove(0);
                    let _ = overlay;
                    let is_group_view = matches!(dlg.kind, DialogKind::GroupView { .. });
                    children.push(
                        div()
                            .absolute()
                            .left(px(0.0))
                            .top(px(0.0))
                            .w(px(layout.w))
                            .h(px(layout.h))
                            .bg(if is_group_view {
                                hsla(0x000000, 0.35 * alpha)
                            } else {
                                let mut c = pal.overlay;
                                c.a *= alpha;
                                c
                            })
                            .into_any_element(),
                    );
                    // 组视图退场：横向共享轴向右 +12z 淡出；其余对话框保持淡出上移
                    let (close_dx, close_dy) = if is_group_view {
                        (12.0 * layout.z * e, 0.0)
                    } else {
                        (0.0, -14.0 * layout.z * e)
                    };
                    children.push(
                        div()
                            .absolute()
                            .left(px(close_dx))
                            .top(px(close_dy))
                            .w(px(layout.w))
                            .h(px(layout.h))
                            .opacity(alpha)
                            .children(out)
                            .into_any_element(),
                    );
                }
            }
        }
        if let Some(dlg) = self.dialog.as_ref() {
            children.extend(self.render_dialog(dlg, &layout, &pal, cx));
        }
        if let Some(menu) = self.render_menu_closing(&layout, &pal) {
            children.push(menu);
        }
        if let Some(menu) = self.render_menu(&layout, &pal) {
            children.push(menu);
        }

        // 原版界面字体：默认/浅色/深色/自定义主题为 MiSans Semibold，3Z 主题为 zzz 字体（SDK_SC_Web）
        let ui_font = if pal.zzz { "SDK_SC_Web" } else { "MiSans" };
        let root = div()
            .id("tidydesk-root")
            .relative()
            .size_full()
            .rounded(px(10.0))
            .overflow_hidden()
            .font_family(ui_font)
            .text_color(pal.text);
        let root = if bg_normal {
            if has_custom_bg || zzz_bg {
                root.bg(TRANSPARENT)
            } else {
                root.bg(linear_gradient(
                    135.0,
                    linear_color_stop(pal.bg1, 0.0),
                    linear_color_stop(pal.bg2, 1.0),
                ))
            }
        } else {
            root.bg(solid_bg)
        };
        let root = if self.fit_mode {
            let edges = self.fit_drag.as_ref().map(|d| d.edges).unwrap_or(self.fit_hover_edges);
            if edges != 0 {
                root.cursor(fit_cursor_for_edges(edges))
            } else {
                root
            }
        } else {
            root
        };
        let root = root
            .track_focus(&self.focus_handle)
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_scroll(cx.listener(Self::on_scroll_wheel))
            .on_key_down(cx.listener(Self::on_key_down))
            .children(children);
        // 与垂直同步/帧源对齐地请求下一帧；不要再用 16ms tick 去 notify，避免节拍错位掉帧
        if self.wants_animation_frame() {
            window.request_animation_frame();
        }
        root
    }
}

