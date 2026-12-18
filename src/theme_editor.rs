//! 自定义主题编辑器：调色板预览、布局/渲染与点击命中（对齐原版 #themeEditorOverlay）。

use gpui::*;
use std::time::Instant;

use crate::app::*;
use crate::render::fa_icon;
use crate::theme::{parse_hex_rgb, CustomTheme, Palette};
use crate::win32;

const TRANSPARENT: Hsla = Hsla { h: 0.0, s: 0.0, l: 0.0, a: 0.0 };

fn hs(hex: u32) -> Hsla {
    rgb(hex).into()
}

fn hsa(hex: u32, alpha: f32) -> Hsla {
    let mut c = hs(hex);
    c.a = alpha;
    c
}

#[derive(Clone, Debug, PartialEq)]
pub enum ThemeEditorHover {
    Color(&'static str),
    BgType(&'static str),
    Alpha,
    Preset(usize),
    Close,
    Cancel,
    Confirm,
}

#[derive(Clone, Debug)]
pub struct ThemeEditorState {
    pub config: CustomTheme,
    pub scroll: f32,
    pub hover: Option<ThemeEditorHover>,
}

#[derive(Clone, Debug)]
pub struct EditorLayout {
    pub box_rect: Rect,
    pub body_top: f32,
    pub body_h: f32,
    pub close: Rect,
    pub h_color_y: f32,
    pub primary_label_y: f32,
    pub primary_box: Rect,
    pub secondary_label_y: f32,
    pub secondary_box: Rect,
    pub secondary_track: Rect,
    pub secondary_pct_pos: (f32, f32),
    pub bg_label_y: f32,
    pub bg_solid_btn: Rect,
    pub bg_grad_btn: Rect,
    pub bg_pick1: Rect,
    pub bg_pick2: Rect,
    pub bg_arrow_x: f32,
    pub main_label_y: f32,
    pub main_box: Rect,
    pub sub_label_y: f32,
    pub sub_box: Rect,
    pub h_preset_y: f32,
    pub presets: Vec<Rect>,
    pub footer_line_y: f32,
    pub cancel: Rect,
    pub confirm: Rect,
    pub max_scroll: f32,
}

pub fn editor_box_rect(w: f32, h: f32, z: f32) -> Rect {
    let bw = (450.0 * z).min(w - 20.0);
    let bh = (h * 0.90).max(200.0);
    Rect::new(((w - bw) * 0.5).round(), ((h - bh) * 0.5).round(), bw, bh)
}

pub fn editor_layout(box_rect: Rect, z: f32, bg_type: &str, scroll: f32) -> EditorLayout {
    let pad = 20.0 * z;
    let inner_x = box_rect.x + pad;
    let inner_w = (box_rect.w - pad * 2.0).max(140.0);
    let body_w = (inner_w - 10.0 * z).max(120.0);
    let header_h = 28.0 * z;
    let body_top = box_rect.y + pad + header_h + 20.0 * z;
    let body_bottom = box_rect.bottom() - pad;
    let body_h = (body_bottom - body_top).max(60.0);
    let close = Rect::new(box_rect.right() - pad - 28.0 * z, box_rect.y + pad, 28.0 * z, 28.0 * z);

    let mut cy = 0.0_f32;
    let heading_line = 22.0 * z;
    let heading_gap = 15.0 * z;
    let label_line = 19.0 * z;
    let label_gap = 8.0 * z;
    let ctrl_h = 40.0 * z;
    let item_gap = 15.0 * z;
    let gap = 10.0 * z;
    let y_at = |cy: f32| body_top + cy - scroll;

    let h_color_y = y_at(cy);
    cy += heading_line + heading_gap;
    let primary_label_y = y_at(cy);
    cy += label_line + label_gap;
    let primary_box = Rect::new(inner_x, y_at(cy), body_w, ctrl_h);
    cy += ctrl_h + item_gap;

    let secondary_label_y = y_at(cy);
    cy += label_line + label_gap;
    let row_y = y_at(cy);
    let color_w = (body_w * 0.42).max(60.0 * z);
    let secondary_box = Rect::new(inner_x, row_y, color_w, ctrl_h);
    let pct_w = 40.0 * z;
    let track_x = inner_x + color_w + gap;
    let track_w = (body_w - color_w - gap * 2.0 - pct_w).max(30.0);
    let secondary_track = Rect::new(track_x, row_y, track_w, ctrl_h);
    let secondary_pct_pos = (inner_x + body_w - pct_w, row_y + (ctrl_h - 16.0 * z) * 0.5);
    cy += ctrl_h + item_gap;

    let bg_label_y = y_at(cy);
    cy += label_line + label_gap;
    let btn_h = 34.0 * z;
    let btn_w = (body_w - gap) / 2.0;
    let row_y2 = y_at(cy);
    let bg_solid_btn = Rect::new(inner_x, row_y2, btn_w, btn_h);
    let bg_grad_btn = Rect::new(inner_x + btn_w + gap, row_y2, btn_w, btn_h);
    cy += btn_h + gap;
    let pick_y = y_at(cy);
    let arrow_w = 16.0 * z;
    let gbox_w = ((body_w - arrow_w - gap * 2.0) / 2.0).max(30.0);
    let (bg_pick1, bg_pick2, bg_arrow_x) = if bg_type == "solid" {
        (
            Rect::new(inner_x, pick_y, body_w, ctrl_h),
            Rect::new(0.0, 0.0, 0.0, 0.0),
            0.0,
        )
    } else {
        let b2x = inner_x + gbox_w + gap + arrow_w + gap;
        (
            Rect::new(inner_x, pick_y, gbox_w, ctrl_h),
            Rect::new(b2x, pick_y, gbox_w, ctrl_h),
            inner_x + gbox_w + gap,
        )
    };
    cy += ctrl_h + item_gap;

    let main_label_y = y_at(cy);
    cy += label_line + label_gap;
    let main_box = Rect::new(inner_x, y_at(cy), body_w, ctrl_h);
    cy += ctrl_h + item_gap;

    let sub_label_y = y_at(cy);
    cy += label_line + label_gap;
    let sub_box = Rect::new(inner_x, y_at(cy), body_w, ctrl_h);
    cy += ctrl_h + item_gap;
    // 颜色设置分区底部 margin 25（与最后一项 15 折叠后补 10）
    cy += 10.0 * z;

    let h_preset_y = y_at(cy);
    cy += heading_line + heading_gap;
    let pgap = 10.0 * z;
    let cell = ((body_w - pgap * 5.0) / 6.0).max(10.0);
    let grid_y = y_at(cy);
    let mut presets = Vec::new();
    for i in 0..12usize {
        let r = i / 6;
        let c = i % 6;
        presets.push(Rect::new(
            inner_x + c as f32 * (cell + pgap),
            grid_y + r as f32 * (cell + pgap),
            cell,
            cell,
        ));
    }
    cy += cell * 2.0 + pgap;
    cy += 25.0 * z;

    let footer_line_y = y_at(cy);
    cy += 1.0 + 20.0 * z;
    let btn_h2 = 38.0 * z;
    let font = 14.0 * z;
    let confirm_w = text_width("确认并应用", font) + 40.0 * z;
    let cancel_w = text_width("取消", font) + 40.0 * z;
    let btn_gap = 12.0 * z;
    let confirm = Rect::new(inner_x + body_w - confirm_w, y_at(cy), confirm_w, btn_h2);
    let cancel = Rect::new(confirm.x - btn_gap - cancel_w, y_at(cy), cancel_w, btn_h2);
    cy += btn_h2;
    let max_scroll = (cy - body_h).max(0.0);

    EditorLayout {
        box_rect,
        body_top,
        body_h,
        close,
        h_color_y,
        primary_label_y,
        primary_box,
        secondary_label_y,
        secondary_box,
        secondary_track,
        secondary_pct_pos,
        bg_label_y,
        bg_solid_btn,
        bg_grad_btn,
        bg_pick1,
        bg_pick2,
        bg_arrow_x,
        main_label_y,
        main_box,
        sub_label_y,
        sub_box,
        h_preset_y,
        presets,
        footer_line_y,
        cancel,
        confirm,
        max_scroll,
    }
}

fn field_value<'a>(cfg: &'a CustomTheme, key: &str) -> &'a str {
    match key {
        "primary" => &cfg.primary,
        "secondary" => &cfg.secondary,
        "bgColor" => &cfg.bg_color,
        "bgGradient1" => &cfg.bg_gradient1,
        "bgGradient2" => &cfg.bg_gradient2,
        "mainText" => &cfg.main_text,
        "subText" => &cfg.sub_text,
        _ => &cfg.primary,
    }
}

fn set_field_value(cfg: &mut CustomTheme, key: &str, value: String) {
    match key {
        "primary" => cfg.primary = value,
        "secondary" => cfg.secondary = value,
        "bgColor" => cfg.bg_color = value,
        "bgGradient1" => cfg.bg_gradient1 = value,
        "bgGradient2" => cfg.bg_gradient2 = value,
        "mainText" => cfg.main_text = value,
        "subText" => cfg.sub_text = value,
        _ => {}
    }
}

impl TidyApp {
    pub fn editor_layout_now(&self, state: &ThemeEditorState) -> EditorLayout {
        let z = (self.cfg.scale as f32 / 100.0).clamp(0.5, 1.3);
        let box_rect = editor_box_rect(self.view_w, self.view_h, z);
        editor_layout(box_rect, z, &state.config.bg_type, state.scroll)
    }

    pub fn open_theme_editor(&mut self, cx: &mut Context<Self>) {
        let config = CustomTheme::from_config(&self.cfg);
        self.theme_editor = Some(ThemeEditorState {
            config,
            scroll: 0.0,
            hover: None,
        });
        self.settings_open = false;
        self.settings_closing_at = None;
        self.select_popup = None;
        self.hover = None;
        cx.notify();
    }

    pub fn cancel_theme_editor(&mut self, cx: &mut Context<Self>) {
        self.theme_editor = None;
        self.palette = Palette::for_config(&self.cfg);
        self.settings_open = true;
        self.settings_closing_at = None;
        self.settings_open_at = if crate::motion::reduced_motion() {
            None
        } else {
            Some(Instant::now())
        };
        self.select_popup = None;
        self.hover = None;
        cx.notify();
    }

    pub fn save_theme_editor(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.theme_editor.take() else {
            return;
        };
        crate::config::update("userTheme", state.config.to_json());
        self.refresh_cfg_only();
        self.settings_open = true;
        self.settings_closing_at = None;
        self.settings_open_at = if crate::motion::reduced_motion() {
            None
        } else {
            Some(Instant::now())
        };
        self.select_popup = None;
        self.hover = None;
        cx.notify();
    }

    fn preview_editor_palette(&mut self) {
        if self.cfg.theme == "custom" {
            if let Some(state) = &self.theme_editor {
                self.palette = state.config.palette();
            }
        }
    }

    pub fn apply_theme_color_result(
        &mut self,
        key: &str,
        rgb: (u8, u8, u8),
        cx: &mut Context<Self>,
    ) {
        let hex = format!("#{:02x}{:02x}{:02x}", rgb.0, rgb.1, rgb.2);
        let mut changed = false;
        if let Some(ed) = self.theme_editor.as_mut() {
            set_field_value(&mut ed.config, key, hex);
            changed = true;
        }
        if changed {
            self.preview_editor_palette();
            cx.notify();
        }
    }

    pub fn handle_theme_editor_click(&mut self, x: f32, y: f32, cx: &mut Context<Self>) -> bool {
        let Some(state) = self.theme_editor.clone() else {
            return false;
        };
        let lay = self.editor_layout_now(&state);
        if lay.close.contains(x, y) || lay.cancel.contains(x, y) {
            self.cancel_theme_editor(cx);
            return true;
        }
        if lay.confirm.contains(x, y) {
            self.save_theme_editor(cx);
            return true;
        }
        // 颜色选择框
        let mut color_hits: Vec<(&'static str, Rect)> = vec![
            ("primary", lay.primary_box),
            ("secondary", lay.secondary_box),
            ("mainText", lay.main_box),
            ("subText", lay.sub_box),
        ];
        if state.config.bg_type == "solid" {
            color_hits.push(("bgColor", lay.bg_pick1));
        } else {
            color_hits.push(("bgGradient1", lay.bg_pick1));
            color_hits.push(("bgGradient2", lay.bg_pick2));
        }
        for (key, r) in color_hits {
            if r.contains(x, y) {
                if self.native_dialog_open {
                    return true;
                }
                self.native_dialog_open = true;
                let initial = parse_hex_rgb(field_value(&state.config, key));
                let parent = self.hwnd().unwrap_or(0);
                let key_s = key.to_string();
                // 原生颜色对话框放到后台线程弹，避免模态消息循环重入 GPUI tick
                std::thread::spawn(move || {
                    let rgb = win32::choose_color(initial, if parent > 0 { Some(parent) } else { None });
                    crate::events::push(crate::events::AppEvent::ThemeColorDone { key: key_s, rgb });
                });
                return true;
            }
        }
        // 副颜色透明度滑杆
        if lay.secondary_track.contains(x, y) {
            let ratio = ((x - lay.secondary_track.x) / lay.secondary_track.w.max(1.0)).clamp(0.0, 1.0);
            let alpha = (ratio * 100.0).round() as i64;
            if let Some(ed) = self.theme_editor.as_mut() {
                ed.config.secondary_alpha = alpha.clamp(0, 100);
            }
            self.preview_editor_palette();
            cx.notify();
            return true;
        }
        // 背景类型切换
        if lay.bg_solid_btn.contains(x, y) || lay.bg_grad_btn.contains(x, y) {
            let next = if lay.bg_solid_btn.contains(x, y) { "solid" } else { "gradient" };
            if let Some(ed) = self.theme_editor.as_mut() {
                ed.config.bg_type = next.to_string();
                ed.scroll = ed.scroll.clamp(0.0, editor_layout(
                    lay.box_rect,
                    (self.cfg.scale as f32 / 100.0).clamp(0.5, 1.3),
                    next,
                    ed.scroll,
                ).max_scroll);
            }
            self.preview_editor_palette();
            cx.notify();
            return true;
        }
        // 配色预设
        for (i, r) in lay.presets.iter().enumerate() {
            if r.contains(x, y) {
                let presets = CustomTheme::presets();
                if let Some((_, _, preset)) = presets.get(i) {
                    if let Some(ed) = self.theme_editor.as_mut() {
                        let old_bg_color = ed.config.bg_color.clone();
                        ed.config = preset.clone();
                        ed.config.bg_color = old_bg_color;
                    }
                    self.preview_editor_palette();
                    cx.notify();
                }
                return true;
            }
        }
        true
    }

    pub fn editor_hover_at(lay: &EditorLayout, x: f32, y: f32, bg_type: &str) -> Option<ThemeEditorHover> {
        if lay.close.contains(x, y) {
            return Some(ThemeEditorHover::Close);
        }
        if lay.cancel.contains(x, y) {
            return Some(ThemeEditorHover::Cancel);
        }
        if lay.confirm.contains(x, y) {
            return Some(ThemeEditorHover::Confirm);
        }
        if lay.primary_box.contains(x, y) {
            return Some(ThemeEditorHover::Color("primary"));
        }
        if lay.secondary_box.contains(x, y) {
            return Some(ThemeEditorHover::Color("secondary"));
        }
        if lay.main_box.contains(x, y) {
            return Some(ThemeEditorHover::Color("mainText"));
        }
        if lay.sub_box.contains(x, y) {
            return Some(ThemeEditorHover::Color("subText"));
        }
        if lay.bg_pick1.contains(x, y) {
            return Some(ThemeEditorHover::Color(if bg_type == "solid" { "bgColor" } else { "bgGradient1" }));
        }
        if bg_type != "solid" && lay.bg_pick2.contains(x, y) {
            return Some(ThemeEditorHover::Color("bgGradient2"));
        }
        if lay.secondary_track.contains(x, y) {
            return Some(ThemeEditorHover::Alpha);
        }
        if lay.bg_solid_btn.contains(x, y) {
            return Some(ThemeEditorHover::BgType("solid"));
        }
        if lay.bg_grad_btn.contains(x, y) {
            return Some(ThemeEditorHover::BgType("gradient"));
        }
        for (i, r) in lay.presets.iter().enumerate() {
            if r.contains(x, y) {
                return Some(ThemeEditorHover::Preset(i));
            }
        }
        None
    }

    pub fn render_theme_editor(&self, layout: &Layout, pal: &Palette) -> Option<AnyElement> {
        let state = self.theme_editor.as_ref()?;
        let z = layout.z;
        let lay = self.editor_layout_now(state);
        let cfg = &state.config;
        let box_rect = lay.box_rect;
        let body_top = lay.body_top;
        let body_w = {
            let pad = 20.0 * z;
            (box_rect.w - pad * 2.0 - 10.0 * z).max(120.0)
        };
        let inner_x_rel = 20.0 * z; // body 容器相对模态框左边
        let bx = |r: &Rect| r.x - box_rect.x;
        let by = |y: f32| y - body_top;

        // 小标题
        let heading = |text: &str, abs_y: f32| -> AnyElement {
            div()
                .absolute()
                .left(px(inner_x_rel))
                .top(px(by(abs_y)))
                .text_size(px(16.0 * z))
                .font_weight(FontWeight::MEDIUM)
                .text_color(pal.text)
                .opacity(0.8)
                .child(text.to_string())
                .into_any_element()
        };
        let label = |text: &str, abs_y: f32| -> AnyElement {
            div()
                .absolute()
                .left(px(inner_x_rel))
                .top(px(by(abs_y)))
                .text_size(px(14.0 * z))
                .text_color(pal.text)
                .child(text.to_string())
                .into_any_element()
        };
        let swatch = |key: &'static str, r: &Rect, color: &str| -> AnyElement {
            let hovered = state.hover == Some(ThemeEditorHover::Color(key));
            let c = crate::theme::parse_color(color);
            let idle_border = if pal.dark {
                hsa(0xffffff, 0.20)
            } else {
                hsa(0x000000, 0.20)
            };
            div()
                .absolute()
                .left(px(bx(r)))
                .top(px(by(r.y)))
                .w(px(r.w))
                .h(px(r.h))
                .rounded(px(8.0 * z))
                .bg(c)
                .border(px(if hovered { 2.0 } else { 1.0 }))
                .border_color(if hovered { pal.accent } else { idle_border })
                .cursor_pointer()
                .into_any_element()
        };

        let mut body: Vec<AnyElement> = Vec::new();
        body.push(heading("颜色设置", lay.h_color_y));
        body.push(label("主颜色 (图标/按钮)", lay.primary_label_y));
        body.push(swatch("primary", &lay.primary_box, &cfg.primary));

        body.push(label("副颜色 (面板/悬浮)", lay.secondary_label_y));
        body.push(swatch("secondary", &lay.secondary_box, &cfg.secondary));
        // 透明度滑杆
        {
            let tr = lay.secondary_track;
            let ratio = (cfg.secondary_alpha as f32 / 100.0).clamp(0.0, 1.0);
            let hovered = state.hover == Some(ThemeEditorHover::Alpha);
            let track_y = tr.y + (tr.h - 6.0 * z) * 0.5;
            body.push(
                div()
                    .absolute()
                    .left(px(bx(&tr)))
                    .top(px(by(track_y)))
                    .w(px(tr.w))
                    .h(px(6.0 * z))
                    .rounded(px(3.0 * z))
                    .bg(hsa(0x808080, 0.35))
                    .into_any_element(),
            );
            body.push(
                div()
                    .absolute()
                    .left(px(bx(&tr)))
                    .top(px(by(track_y)))
                    .w(px((tr.w * ratio).max(0.0)))
                    .h(px(6.0 * z))
                    .rounded(px(3.0 * z))
                    .bg(crate::theme::parse_color(&cfg.primary))
                    .into_any_element(),
            );
            let knob = 16.0 * z;
            body.push(
                div()
                    .absolute()
                    .left(px(bx(&tr) + tr.w * ratio - knob * 0.5))
                    .top(px(by(track_y + 3.0 * z - knob * 0.5)))
                    .w(px(knob))
                    .h(px(knob))
                    .rounded_full()
                    .bg(hs(0xffffff))
                    .border(px(if hovered { 2.0 } else { 1.0 }))
                    .border_color(if hovered {
                        pal.accent
                    } else {
                        hsa(0x000000, 0.25)
                    })
                    .into_any_element(),
            );
            body.push(
                div()
                    .absolute()
                    .left(px(lay.secondary_pct_pos.0 - box_rect.x))
                    .top(px(by(lay.secondary_pct_pos.1)))
                    .w(px(40.0 * z))
                    .text_size(px(13.0 * z))
                    .text_color(pal.text)
                    .child(format!("{}%", cfg.secondary_alpha))
                    .into_any_element(),
            );
        }

        body.push(label("背景颜色", lay.bg_label_y));
        for (key, r, text) in [
            ("solid", lay.bg_solid_btn, "纯色"),
            ("gradient", lay.bg_grad_btn, "渐变"),
        ] {
            let active = cfg.bg_type == key;
            let hovered = state.hover == Some(ThemeEditorHover::BgType(key));
            let bg = if active {
                crate::theme::parse_color(&cfg.primary)
            } else if hovered {
                hsa(0xffffff, 0.12)
            } else {
                hsa(0xffffff, 0.05)
            };
            let fg = if active { hs(0xffffff) } else { pal.text };
            body.push(
                div()
                    .absolute()
                    .left(px(bx(&r)))
                    .top(px(by(r.y)))
                    .w(px(r.w))
                    .h(px(r.h))
                    .rounded(px(6.0 * z))
                    .bg(bg)
                    .border_1()
                    .border_color(if active { TRANSPARENT } else { hsa(0xffffff, 0.10) })
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .text_size(px(13.0 * z))
                    .text_color(fg)
                    .child(text)
                    .into_any_element(),
            );
        }
        if cfg.bg_type == "solid" {
            body.push(swatch("bgColor", &lay.bg_pick1, &cfg.bg_color));
        } else {
            body.push(swatch("bgGradient1", &lay.bg_pick1, &cfg.bg_gradient1));
            body.push(swatch("bgGradient2", &lay.bg_pick2, &cfg.bg_gradient2));
            let arrow_y = lay.bg_pick1.y + (lay.bg_pick1.h - 14.0 * z) * 0.5;
            body.push(
                div()
                    .absolute()
                    .left(px(lay.bg_arrow_x - box_rect.x))
                    .top(px(by(arrow_y)))
                    .w(px(16.0 * z))
                    .h(px(14.0 * z))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(fa_icon(crate::render::FA_ARROW_RIGHT, 13.0 * z, pal.text))
                    .into_any_element(),
            );
        }
        body.push(label("主标题颜色", lay.main_label_y));
        body.push(swatch("mainText", &lay.main_box, &cfg.main_text));
        body.push(label("副标题颜色", lay.sub_label_y));
        body.push(swatch("subText", &lay.sub_box, &cfg.sub_text));

        body.push(heading("配色预设", lay.h_preset_y));
        let presets = CustomTheme::presets();
        for (i, r) in lay.presets.iter().enumerate() {
            let (name, title, p) = &presets[i];
            let hovered = state.hover == Some(ThemeEditorHover::Preset(i));
            let border = if *name == "cyberpunk" {
                hs(0xff00ff)
            } else if hovered {
                hsa(0xffffff, 0.30)
            } else {
                TRANSPARENT
            };
            body.push(
                div()
                    .absolute()
                    .left(px(bx(r)))
                    .top(px(by(r.y)))
                    .w(px(r.w))
                    .h(px(r.h))
                    .rounded(px(8.0 * z))
                    .bg(crate::theme::parse_color(&p.bg_gradient1))
                    .border(px(2.0 * z))
                    .border_color(border)
                    .cursor_pointer()
                    .into_any_element(),
            );
            let _ = title;
        }

        // 底部分隔线
        body.push(
            div()
                .absolute()
                .left(px(inner_x_rel))
                .top(px(by(lay.footer_line_y)))
                .w(px(body_w))
                .h(px(1.0))
                .bg(hsa(0xffffff, 0.10))
                .into_any_element(),
        );
        // 取消 / 确认并应用
        {
            let hovered = state.hover == Some(ThemeEditorHover::Cancel);
            body.push(
                div()
                    .absolute()
                    .left(px(bx(&lay.cancel)))
                    .top(px(by(lay.cancel.y)))
                    .w(px(lay.cancel.w))
                    .h(px(lay.cancel.h))
                    .rounded(px(8.0 * z))
                    .bg(if hovered { hsa(0xffffff, 0.16) } else { hsa(0xffffff, 0.10) })
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .text_size(px(14.0 * z))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(pal.text)
                    .child("取消")
                    .into_any_element(),
            );
            let hovered = state.hover == Some(ThemeEditorHover::Confirm);
            let mut bg_confirm = crate::theme::parse_color(&cfg.primary);
            if hovered {
                bg_confirm.a = 0.88;
            }
            body.push(
                div()
                    .absolute()
                    .left(px(bx(&lay.confirm)))
                    .top(px(by(lay.confirm.y)))
                    .w(px(lay.confirm.w))
                    .h(px(lay.confirm.h))
                    .rounded(px(8.0 * z))
                    .bg(bg_confirm)
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .text_size(px(14.0 * z))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(hs(0xffffff))
                    .child("确认并应用")
                    .into_any_element(),
            );
        }

        // 头部关闭按钮
        let close_hovered = state.hover == Some(ThemeEditorHover::Close);
        let mut inner_box = div()
            .absolute()
            .left(px(0.0))
            .top(px(0.0))
            .w(px(box_rect.w))
            .h(px(box_rect.h))
            .rounded(px(16.0 * z))
            .bg(if pal.zzz { TRANSPARENT } else { pal.dialog_bg })
            .border_1()
            .border_color(hsa(0xffffff, 0.10))
            .shadow_lg()
            .overflow_hidden();
        if pal.zzz {
            inner_box = inner_box.child(
                div()
                    .absolute()
                    .left(px(0.0))
                    .top(px(0.0))
                    .w(px(box_rect.w))
                    .h(px(box_rect.h))
                    .child(
                        img("zzz_bg.png")
                            .w(px(box_rect.w))
                            .h(px(box_rect.h))
                            .object_fit(ObjectFit::Cover),
                    ),
            );
        }
        let inner_box = inner_box
            .child(
                div()
                    .absolute()
                    .left(px(20.0 * z))
                    .top(px(20.0 * z))
                    .h(px(28.0 * z))
                    .flex()
                    .items_center()
                    .text_size(px(20.0 * z))
                    .font_weight(FontWeight::BOLD)
                    .text_color(pal.text)
                    .child("编辑自定义主题"),
            )
            .child(
                div()
                    .absolute()
                    .left(px(lay.close.x - box_rect.x))
                    .top(px(lay.close.y - box_rect.y))
                    .w(px(lay.close.w))
                    .h(px(lay.close.h))
                    .rounded(px(6.0 * z))
                    .bg(if close_hovered { hsa(0xffffff, 0.10) } else { TRANSPARENT })
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .child(fa_icon(crate::render::FA_TIMES, 16.0 * z, pal.text_sub)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(0.0))
                    .top(px(body_top - box_rect.y))
                    .w(px(box_rect.w))
                    .h(px(lay.body_h))
                    .overflow_hidden()
                    .children(body),
            );

        Some(
            div()
                .absolute()
                .left(px(box_rect.x))
                .top(px(box_rect.y))
                .w(px(box_rect.w))
                .h(px(box_rect.h))
                .child(inner_box)
                .into_any_element(),
        )
    }
}
