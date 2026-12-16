//! 设置面板（中置模态框）：按 easyDesktop 的设置结构与文案重新实现，
//! 包含开关、下拉、滑杆、主题卡片、背景设置等分区，渲染与点击命中共用同一套布局。

use gpui::*;
use std::path::PathBuf;

use crate::app::*;
use crate::config;
use crate::render::fa_icon;
use crate::theme::Palette;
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


pub fn select_options(key: &str) -> &'static [(&'static str, &'static str)] {
    match key {
        "cf_type" => &[
            ("1", "鼠标移到指定位置"),
            ("2", "win+shift"),
            ("3", "win+esc"),
            ("4", "自定义"),
        ],
        "corner_size" => &[("1", "严格"), ("2", "中等"), ("3", "宽松")],
        "out_cf_type" => &[("1", "鼠标移出窗口"), ("2", "窗口失焦")],
        "outPos" => &[("1", "左下角"), ("2", "左上角"), ("3", "正下方"), ("4", "正上方")],
        "dbc_action" => &[("1", "打开项目所在文件夹"), ("2", "打开项目")],
        "themeChangeType" => &[("0", "关闭"), ("1", "跟随系统主题"), ("2", "跟随当前屏幕")],
        "bgType" => &[("1", "正常"), ("2", "透明"), ("3", "半透明增强")],
        _ => &[],
    }
}

pub fn select_label(key: &str, value: &str) -> String {
    select_options(key)
        .iter()
        .find(|(v, _)| *v == value)
        .map(|(_, l)| l.to_string())
        .unwrap_or_else(|| value.to_string())
}

pub fn cycle_value(key: &str, current: &str) -> String {
    let opts = select_options(key);
    if opts.is_empty() {
        return current.to_string();
    }
    let idx = opts.iter().position(|(v, _)| *v == current).unwrap_or(0);
    opts[(idx + 1) % opts.len()].0.to_string()
}

pub fn hotkey_input_rect_for_widget(rect: Rect, z: f32) -> Rect {
    let bw = rect.w * 0.5;
    let bh = 30.0 * z;
    Rect::new(rect.x + rect.w - bw, rect.y + (rect.h - bh) * 0.5, bw, bh)
}

pub fn slider_track_hit_rect(rect: Rect, z: f32) -> Rect {
    Rect::new(rect.x, rect.y + 20.0 * z, rect.w, 18.0 * z)
}

pub fn theme_card_rects(widget_rect: Rect, z: f32) -> Vec<(Rect, &'static str, String, &'static str)> {
    // 对齐原版 .theme-cards：3 列、gap 10px；卡片总高约为卡片宽度的 0.8（padding-bottom 比例）
    let gap = 10.0 * z;
    let card_w = (widget_rect.w - gap * 2.0) / 3.0;
    let card_h = widget_rect.w * 0.25;
    let defs = [
        ("light", "浅色主题", "light"),
        ("dark", "深色主题", "dark"),
        ("zzz", "3Z主题", "3z"),
        ("custom", "自定义主题", "custom"),
    ];
    let mut out = Vec::new();
    for (i, (id, label, file)) in defs.iter().enumerate() {
        let row = i / 3;
        let col = i % 3;
        out.push((
            Rect::new(
                widget_rect.x + col as f32 * (card_w + gap),
                widget_rect.y + row as f32 * (card_h + gap),
                card_w,
                card_h,
            ),
            *id,
            label.to_string(),
            *file,
        ));
    }
    out
}

/// 设置面板内容区度量：(内容区顶部 y, 内容区高度)。
/// 对齐原版：面板 padding 20px，header 占内容高度 10%，settings_content_box 占 90%。
pub fn settings_metrics(panel: Rect, z: f32) -> (f32, f32) {
    let pad = 20.0 * z;
    let inner_h = (panel.h - pad * 2.0).max(40.0);
    let header_h = inner_h * 0.10;
    (panel.y + pad + header_h, inner_h * 0.90)
}

impl TidyApp {
    pub fn settings_close_rect(panel: Rect, z: f32) -> Rect {
        let pad = 20.0 * z;
        let inner_h = (panel.h - pad * 2.0).max(40.0);
        let header_h = inner_h * 0.10;
        let btn = 28.0 * z;
        Rect::new(
            panel.right() - pad - btn,
            panel.y + pad + (header_h - btn) * 0.5,
            btn,
            btn,
        )
    }

    pub fn build_settings_modal(&self, panel: Rect) -> Vec<SettingsWidget> {
        let z = (self.cfg.scale as f32 / 100.0).clamp(0.5, 1.3);
        let cfg = &self.cfg;
        let x = panel.x + 20.0 * z;
        let w = (panel.w - 40.0 * z).max(60.0);
        let mut out: Vec<SettingsWidget> = Vec::new();
        let (clip_top, _) = settings_metrics(panel, z);
        let mut y = clip_top;
        let row_h = 44.0 * z;
        let note_h = 24.0 * z;
        let gap = 2.0 * z;

        let push_toggle = |out: &mut Vec<SettingsWidget>,
                           y: &mut f32,
                           label: &str,
                           on: bool,
                           action: SettingsAction,
                           extra: Option<(String, bool, SettingsAction)>| {
            out.push(SettingsWidget {
                rect: Rect::new(x, *y, w, row_h),
                chips: Vec::new(),
                kind: SettingsWidgetKind::Toggle {
                    label: label.to_string(),
                    on,
                    action,
                    extra,
                },
            });
            *y += row_h + gap;
        };
        let push_note = |out: &mut Vec<SettingsWidget>, y: &mut f32, text: &str| {
            out.push(SettingsWidget {
                rect: Rect::new(x, *y, w, note_h),
                chips: Vec::new(),
                kind: SettingsWidgetKind::Note { text: text.to_string() },
            });
            *y += note_h;
        };
        let push_select = |out: &mut Vec<SettingsWidget>, y: &mut f32, label: &str, key: &'static str, val: String| {
            out.push(SettingsWidget {
                rect: Rect::new(x, *y, w, row_h),
                chips: Vec::new(),
                kind: SettingsWidgetKind::Select {
                    label: label.to_string(),
                    value: select_label(key, &val),
                    action: SettingsAction::CycleSelect(key),
                },
            });
            *y += row_h + gap;
        };

        // 1 开机自启动（+ 快速自启按钮；原版按钮初始始终为未激活的“启用快速自启”）
        let extra = if cfg.auto_start {
            Some((
                "启用快速自启".to_string(),
                false,
                SettingsAction::ToggleAutoStartPriority,
            ))
        } else {
            None
        };
        push_toggle(
            &mut out,
            &mut y,
            "开机自启动",
            cfg.auto_start,
            SettingsAction::ToggleAutoStart,
            extra,
        );
        // 2 全屏模式
        push_toggle(
            &mut out,
            &mut y,
            "全屏模式",
            cfg.full_screen,
            SettingsAction::ToggleFullscreen,
            None,
        );
        // 3 防打扰
        push_toggle(&mut out, &mut y, "防打扰", cfg.fdr, SettingsAction::ToggleFdr, None);
        push_note(&mut out, &mut y, "当有软件全屏时不触发easyDesktop");
        // 4 显示系统应用
        push_toggle(
            &mut out,
            &mut y,
            "显示系统应用",
            cfg.show_sys_app,
            SettingsAction::ToggleSysApps,
            None,
        );
        push_note(&mut out, &mut y, "在桌面显示此电脑、回收站、控制面板");
        // 5 显示隐藏文件
        push_toggle(
            &mut out,
            &mut y,
            "显示隐藏文件",
            cfg.show_hidden_file,
            SettingsAction::ToggleHidden,
            None,
        );
        push_note(&mut out, &mut y, "显示隐藏的项目");
        // 6 使用图片预览
        push_toggle(
            &mut out,
            &mut y,
            "使用图片预览",
            cfg.imgpre,
            SettingsAction::ToggleImgPre,
            None,
        );
        push_note(&mut out, &mut y, "关闭后将不会加载图片预览，节约性能");
        // 7 打开文件后收起窗口
        push_toggle(
            &mut out,
            &mut y,
            "打开文件后收起窗口",
            cfg.of_s,
            SettingsAction::ToggleOfS,
            None,
        );
        // 8 呼出触发方式
        push_select(&mut out, &mut y, "呼出触发方式", "cf_type", cfg.cf_type.clone());
        if cfg.cf_type == "4" {
            out.push(SettingsWidget {
                rect: Rect::new(x, y, w, 38.0 * z),
                chips: Vec::new(),
                kind: SettingsWidgetKind::Chips { label: "组合热键".to_string() },
            });
            y += 38.0 * z + gap;
        }
        // 9 触发区域判定
        push_select(
            &mut out,
            &mut y,
            "触发区域判定",
            "corner_size",
            cfg.corner_size.clone(),
        );
        // 10 收起触发方式
        push_select(
            &mut out,
            &mut y,
            "收起触发方式",
            "out_cf_type",
            cfg.out_cf_type.clone(),
        );
        // 11 窗口呼出位置
        push_select(&mut out, &mut y, "窗口呼出位置", "outPos", cfg.out_pos.clone());
        // 12 双击项目的操作
        push_select(
            &mut out,
            &mut y,
            "双击项目的操作",
            "dbc_action",
            cfg.dbc_action.clone(),
        );
        // 13 默认文件夹
        {
            let mut wdg = SettingsWidget {
                rect: Rect::new(x, y, w, row_h),
                chips: vec![
                    (
                        Rect::new(x + w * 0.50, y + 8.0 * z, 66.0 * z, 28.0 * z),
                        "桌面".to_string(),
                        SettingsAction::DefaultDirDesktop,
                        cfg.df_dir.is_empty() || cfg.df_dir == "desktop",
                    ),
                    (
                        Rect::new(x + w * 0.50 + 72.0 * z, y + 8.0 * z, 66.0 * z, 28.0 * z),
                        "自定义".to_string(),
                        SettingsAction::PickDefaultDir,
                        !(cfg.df_dir.is_empty() || cfg.df_dir == "desktop"),
                    ),
                ],
                kind: SettingsWidgetKind::Chips { label: "默认文件夹".to_string() },
            };
            let _ = &mut wdg;
            out.push(wdg);
            y += row_h + gap;
        }
        push_note(
            &mut out,
            &mut y,
            &format!(
                "当前选择：{}",
                if cfg.df_dir.is_empty() || cfg.df_dir == "desktop" {
                    "桌面".to_string()
                } else {
                    cfg.df_dir.clone()
                }
            ),
        );
        // 14 清理缓存
        {
            let wdg = SettingsWidget {
                rect: Rect::new(x, y, w, row_h),
                chips: vec![(
                    Rect::new(x + w - 86.0 * z, y + 8.0 * z, 86.0 * z, 28.0 * z),
                    "清理".to_string(),
                    SettingsAction::ClearCache,
                    false,
                )],
                kind: SettingsWidgetKind::Chips { label: "清理缓存".to_string() },
            };
            out.push(wdg);
            y += row_h + gap;
        }
        let (sw, sh) = win32::screen_size();
        let scale_pct = win32::screen_scale_percent();
        push_note(
            &mut out,
            &mut y,
            &format!("当前屏幕：{}x{} {}%", sw, sh, scale_pct),
        );
        // 15 缩放比例滑杆
        out.push(SettingsWidget {
            rect: Rect::new(x, y, w, 46.0 * z),
            chips: Vec::new(),
            kind: SettingsWidgetKind::Slider {
                label: format!("缩放比例：{}%", cfg.scale.round() as i32),
                value: cfg.scale as f32,
                min: 40.0,
                max: 120.0,
                kind: SliderKind::Scale,
            },
        });
        y += 50.0 * z;
        // 16 调整尺寸按钮
        out.push(SettingsWidget {
            rect: Rect::new(x, y, w, 34.0 * z),
            chips: Vec::new(),
            kind: SettingsWidgetKind::Button {
                label: "调整尺寸".to_string(),
                action: SettingsAction::FitWindow,
                danger: false,
                full_width: true,
            },
        });
        y += 42.0 * z;
        // 17 主题自动切换
        push_select(
            &mut out,
            &mut y,
            "主题自动切换",
            "themeChangeType",
            cfg.theme_change_type.clone(),
        );
        // 18 背景模式
        push_select(&mut out, &mut y, "背景模式", "bgType", cfg.bg_type.clone());
        // 19 毛玻璃
        push_toggle(&mut out, &mut y, "毛玻璃", cfg.blur_bg, SettingsAction::ToggleBlur, None);
        // 20 毛玻璃效果强度
        out.push(SettingsWidget {
            rect: Rect::new(x, y, w, 46.0 * z),
            chips: Vec::new(),
            kind: SettingsWidgetKind::Slider {
                label: format!("毛玻璃效果强度：{}%", 100 - cfg.blur_effect),
                value: (100 - cfg.blur_effect) as f32,
                min: 10.0,
                max: 100.0,
                kind: SliderKind::BlurEffect,
            },
        });
        y += 54.0 * z;
        // 21 选择主题
        out.push(SettingsWidget {
            rect: Rect::new(x, y, w, 28.0 * z),
            chips: Vec::new(),
            kind: SettingsWidgetKind::Heading { text: "选择主题".to_string() },
        });
        y += 36.0 * z;
        let cards_h = {
            let gap = 10.0 * z;
            let card_w = (w - gap * 2.0) / 3.0;
            let card_h = w * 0.25;
            let _ = card_w;
            card_h * 2.0 + gap
        };
        out.push(SettingsWidget {
            rect: Rect::new(x, y, w, cards_h),
            chips: Vec::new(),
            kind: SettingsWidgetKind::ThemeCards { current: cfg.theme.clone() },
        });
        y += cards_h + 20.0 * z;
        // 22 自定义背景设置
        let heading_y = y;
        out.push(SettingsWidget {
            rect: Rect::new(x, heading_y, w, 28.0 * z),
            chips: Vec::new(),
            kind: SettingsWidgetKind::Heading { text: "自定义背景设置".to_string() },
        });
        // 原版：h4 行高 ~19 + margin 20(合并后) + bg-settings padding 15
        let btn_y = heading_y + 54.0 * z;
        let btn_h = 31.0 * z;
        let btn_w = (w - 30.0 * z - 10.0 * z) / 2.0;
        {
            let wdg = SettingsWidget {
                rect: Rect::new(x, btn_y, w, btn_h),
                chips: vec![
                    (
                        Rect::new(x + 15.0 * z, btn_y, btn_w, btn_h),
                        "恢复默认".to_string(),
                        SettingsAction::ResetBackground,
                        false,
                    ),
                    (
                        Rect::new(x + 15.0 * z + btn_w + 10.0 * z, btn_y, btn_w, btn_h),
                        "选择图片".to_string(),
                        SettingsAction::PickBackground,
                        false,
                    ),
                ],
                kind: SettingsWidgetKind::Chips { label: String::new() },
            };
            out.push(wdg);
        }
        let slider_y = btn_y + btn_h + 24.0 * z;
        out.push(SettingsWidget {
            rect: Rect::new(x, slider_y, w, 46.0 * z),
            chips: Vec::new(),
            kind: SettingsWidgetKind::Slider {
                label: format!("磨砂效果强度: {}%", cfg.ms_ef.clamp(0, 100)),
                value: cfg.ms_ef.clamp(0, 100) as f32,
                min: 0.0,
                max: 100.0,
                kind: SliderKind::MsEf,
            },
        });
        y = slider_y + 46.0 * z + 18.0 * z;
        // 23 版本
        out.push(SettingsWidget {
            rect: Rect::new(x, y, w, 26.0 * z),
            chips: Vec::new(),
            kind: SettingsWidgetKind::Version {
                text: format!("v{}", config::APP_VERSION),
            },
        });
        out
    }

    pub fn settings_modal_max_scroll(widgets: &[SettingsWidget], panel: Rect, _z: f32) -> f32 {
        let last_bottom = widgets
            .iter()
            .map(|w| w.rect.bottom())
            .fold(0.0_f32, f32::max);
        let (_, _) = settings_metrics(panel, _z);
        let content_bottom = panel.bottom() - 20.0 * _z;
        (last_bottom + 8.0 * _z - content_bottom).max(0.0)
    }

    pub fn render_settings_modal(&self, layout: &Layout, pal: &Palette) -> Vec<AnyElement> {
        let panel = layout.settings_panel;
        let z = layout.z;
        let scroll = self.settings_scroll;
        let mut out: Vec<AnyElement> = Vec::new();
        // 半透明遮罩
        out.push(
            div()
                .absolute()
                .left(px(0.0))
                .top(px(0.0))
                .w(px(layout.w))
                .h(px(layout.h))
                .bg(hsa(0x000000, 0.5))
                .into_any_element(),
        );
        // 模态框外壳
        out.push(
            div()
                .absolute()
                .left(px(panel.x))
                .top(px(panel.y))
                .w(px(panel.w))
                .h(px(panel.h))
                .rounded(px(12.0 * z))
                .bg(pal.dialog_bg)
                .border_1()
                .border_color(pal.dialog_border)
                .shadow_lg()
                .overflow_hidden()
                .into_any_element(),
        );
        // 标题（位于 header 区域垂直居中）
        let pad = 20.0 * z;
        let inner_h = (panel.h - pad * 2.0).max(40.0);
        let header_h = inner_h * 0.10;
        let title_h = 24.0 * z;
        out.push(
            div()
                .absolute()
                .left(px(panel.x + pad))
                .top(px(panel.y + pad + (header_h - title_h) * 0.5))
                .text_size(px(18.7 * z))
                .line_height(px(title_h))
                .font_weight(FontWeight::BOLD)
                .text_color(pal.text)
                .child("设置")
                .into_any_element(),
        );
        // 关闭按钮
        let close = Self::settings_close_rect(panel, z);
        out.push(
            div()
                .absolute()
                .left(px(close.x))
                .top(px(close.y))
                .w(px(close.w))
                .h(px(close.h))
                .rounded(px(6.0 * z))
                .bg(TRANSPARENT)
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .child(fa_icon(
                    crate::render::FA_TIMES,
                    18.0 * z,
                    pal.text_sub,
                ))
                .into_any_element(),
        );
        let (clip_top, clip_h) = settings_metrics(panel, z);
        let mut inner: Vec<AnyElement> = Vec::new();
        for w in &layout.settings_widgets {
            let rect = Rect::new(
                w.rect.x - panel.x,
                w.rect.y - scroll - clip_top,
                w.rect.w,
                w.rect.h,
            );
            // 原版依赖灰显规则：正常背景时毛玻璃不可用；未开毛玻璃时强度不可用；自定义背景磨砂仅在正常背景+已选图时可用
            let disabled = match &w.kind {
                SettingsWidgetKind::Toggle { label, .. } if label == "毛玻璃" => {
                    self.cfg.bg_type == "1"
                }
                SettingsWidgetKind::Slider { kind: SliderKind::BlurEffect, .. } => {
                    self.cfg.bg_type == "1" || !self.cfg.blur_bg
                }
                SettingsWidgetKind::Slider { kind: SliderKind::MsEf, .. } => {
                    self.cfg.bg_type != "1" || !self.cfg.use_bg || self.cfg.bg.is_empty()
                }
                _ => false,
            };
            let disabled_opacity = if disabled { 0.45 } else { 1.0 };
            match &w.kind {
                SettingsWidgetKind::Toggle {
                    label,
                    on,
                    extra,
                    ..
                } => {
                    inner.push(
                        div()
                            .absolute()
                            .left(px(rect.x))
                            .top(px(rect.y))
                            .w(px(rect.w))
                            .h(px(rect.h))
                            .flex()
                            .items_center()
                            .opacity(disabled_opacity)
                            .child(
                                div()
                                    .text_size(px(16.0 * z))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(pal.text)
                                    .child(label.clone()),
                            )
                            .into_any_element(),
                    );
                    let sw_w = 50.0 * z;
                    let sw_h = 24.0 * z;
                    let sw_x = rect.right() - sw_w;
                    let sw_y = rect.y + (rect.h - sw_h) * 0.5;
                    if let Some((label, active, _)) = extra {
                        let bw = text_width(label, 12.0 * z) + 20.0 * z;
                        let bh = 24.0 * z;
                        let bx = sw_x - 6.0 * z - bw;
                        let by = rect.y + (rect.h - bh) * 0.5;
                        inner.push(
                            div()
                                .absolute()
                                .left(px(bx))
                                .top(px(by))
                                .w(px(bw))
                                .h(px(bh))
                                .rounded(px(4.0 * z))
                                .bg(if *active {
                                    hs(0x4caf50)
                                } else if pal.dark {
                                    pal.panel
                                } else {
                                    hs(0xffffff)
                                })
                                .border(px(1.2))
                                .border_color(if *active {
                                    hs(0x4caf50)
                                } else if pal.dark {
                                    pal.panel_border
                                } else {
                                    hs(0xcccccc)
                                })
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .text_size(px(12.0 * z))
                                .text_color(if *active {
                                    hs(0xffffff)
                                } else if pal.dark {
                                    pal.text
                                } else {
                                    hs(0x333333)
                                })
                                .child(label.clone())
                                .into_any_element(),
                        );
                    }
                    let mut sw = div()
                        .absolute()
                        .left(px(sw_x))
                        .top(px(sw_y))
                        .w(px(sw_w))
                        .h(px(sw_h))
                        .rounded(px(sw_h * 0.5))
                        .bg(if *on {
                            pal.accent
                        } else if pal.dark {
                            hs(0x4a4a4a)
                        } else {
                            hs(0xcccccc)
                        })
                        .opacity(disabled_opacity)
                        .cursor_pointer();
                    let knob = 16.0 * z;
                    let knob_x = if *on { sw_w - knob - 4.0 * z } else { 4.0 * z };
                    sw = sw.child(
                        div()
                            .absolute()
                            .left(px(knob_x))
                            .top(px((sw_h - knob) * 0.5))
                            .w(px(knob))
                            .h(px(knob))
                            .rounded_full()
                            .bg(hs(0xffffff)),
                    );
                    inner.push(sw.into_any_element());
                }
                SettingsWidgetKind::Select { label, value, .. } => {
                    inner.push(
                        div()
                            .absolute()
                            .left(px(rect.x))
                            .top(px(rect.y + (rect.h - 20.0 * z) * 0.5))
                            .text_size(px(16.0 * z))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(pal.text)
                            .child(label.clone())
                            .into_any_element(),
                    );
                    let bw = rect.w * 0.5;
                    let bh = 30.0 * z;
                    let bx = rect.right() - bw;
                    let by = rect.y + (rect.h - bh) * 0.5;
                    inner.push(
                        div()
                            .absolute()
                            .left(px(bx))
                            .top(px(by))
                            .w(px(bw))
                            .h(px(bh))
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .px(px(10.0 * z))
                            .rounded(px(6.0 * z))
                            .bg(if pal.dark { pal.panel } else { hs(0xffffff) })
                            .border_1()
                            .border_color(if pal.dark { pal.panel_border } else { hs(0xcccccc) })
                            .cursor_pointer()
                            .text_size(px(14.0 * z))
                            .text_color(pal.text)
                            .child(div().truncate().child(value.clone()))
                            .child(
                                div()
                                    .text_size(px(11.0 * z))
                                    .text_color(pal.text_sub)
                                    .child("▾"),
                            )
                            .into_any_element(),
                    );
                }
                SettingsWidgetKind::InputRow { label } => {
                    inner.push(
                        div()
                            .absolute()
                            .left(px(rect.x))
                            .top(px(rect.y + (rect.h - 20.0 * z) * 0.5))
                            .text_size(px(16.0 * z))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(pal.text)
                            .child(label.clone())
                            .into_any_element(),
                    );
                }
                SettingsWidgetKind::Note { text } => {
                    let big = text.starts_with("当前屏幕");
                    inner.push(
                        div()
                            .absolute()
                            .left(px(rect.x))
                            .top(px(rect.y + 1.0 * z))
                            .text_size(px(if big { 14.0 } else { 10.0 } * z))
                            .line_height(px(if big { 19.0 } else { 14.0 } * z))
                            .text_color(pal.text_sub)
                            .child(text.clone())
                            .into_any_element(),
                    );
                }
                SettingsWidgetKind::Slider {
                    label,
                    value,
                    min,
                    max,
                    kind,
                } => {
                    let is_ms = matches!(kind, SliderKind::MsEf);
                    inner.push(
                        div()
                            .absolute()
                            .left(px(rect.x))
                            .top(px(rect.y + 2.0 * z))
                            .text_size(px(if is_ms { 14.0 } else { 16.0 } * z))
                            .font_weight(if is_ms { FontWeight::MEDIUM } else { FontWeight::MEDIUM })
                            .text_color(pal.text)
                            .opacity(disabled_opacity)
                            .child(label.clone())
                            .into_any_element(),
                    );
                    let track_y = rect.y + 28.0 * z;
                    let track_h = 6.0 * z;
                    let ratio = ((*value - *min) / (*max - *min).max(0.001)).clamp(0.0, 1.0);
                    let knob = 16.0 * z;
                    inner.push(
                        div()
                            .absolute()
                            .left(px(rect.x))
                            .top(px(track_y))
                            .w(px(rect.w))
                            .h(px(track_h))
                            .rounded(px(track_h * 0.5))
                            .bg(hsa(0x808080, 0.35))
                            .opacity(disabled_opacity)
                            .into_any_element(),
                    );
                    inner.push(
                        div()
                            .absolute()
                            .left(px(rect.x))
                            .top(px(track_y))
                            .w(px((rect.w * ratio).max(0.0)))
                            .h(px(track_h))
                            .rounded(px(track_h * 0.5))
                            .bg(hs(0x4a90d9))
                            .opacity(disabled_opacity)
                            .into_any_element(),
                    );
                    inner.push(
                        div()
                            .absolute()
                            .left(px(rect.x + rect.w * ratio - knob * 0.5))
                            .top(px(track_y + track_h * 0.5 - knob * 0.5))
                            .w(px(knob))
                            .h(px(knob))
                            .rounded_full()
                            .bg(hs(0x4a90d9))
                            .border(px(2.0 * z))
                            .border_color(hs(0xffffff))
                            .opacity(disabled_opacity)
                            .into_any_element(),
                    );
                }
                SettingsWidgetKind::Button { label, .. } => {
                    inner.push(
                        div()
                            .absolute()
                            .left(px(rect.x))
                            .top(px(rect.y))
                            .w(px(rect.w))
                            .h(px(rect.h))
                            .rounded(px(8.0 * z))
                            .bg(hs(0x4a90d9))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .text_size(px(15.0 * z))
                            .font_weight(FontWeight::BOLD)
                            .text_color(hs(0xffffff))
                            .child(label.clone())
                            .into_any_element(),
                    );
                }
                SettingsWidgetKind::Chips { label } => {
                    if !label.is_empty() {
                        inner.push(
                            div()
                                .absolute()
                                .left(px(rect.x))
                                .top(px(rect.y + (rect.h - 20.0 * z) * 0.5))
                                .text_size(px(16.0 * z))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(pal.text)
                                .child(label.clone())
                                .into_any_element(),
                        );
                    }
                    for (chip_rect, chip_label, chip_action, active) in &w.chips {
                        let cr = Rect::new(
                            chip_rect.x - panel.x,
                            chip_rect.y - scroll - clip_top,
                            chip_rect.w,
                            chip_rect.h,
                        );
                        let (bg, fg, radius, font) = match chip_action {
                            SettingsAction::ResetBackground => {
                                (hs(0xff6b6b), hs(0xffffff), 4.0 * z, 14.0 * z)
                            }
                            SettingsAction::PickBackground => {
                                (hs(0x5dade2), hs(0xffffff), 4.0 * z, 14.0 * z)
                            }
                            _ => (
                                if *active { pal.accent } else if pal.dark { pal.panel } else { hs(0xffffff) },
                                if *active { hs(0xffffff) } else { pal.text },
                                6.0 * z,
                                13.0 * z,
                            ),
                        };
                        let is_bg_btn = matches!(
                            chip_action,
                            SettingsAction::ResetBackground | SettingsAction::PickBackground
                        );
                        let mut btn = div()
                            .absolute()
                            .left(px(cr.x))
                            .top(px(cr.y))
                            .w(px(cr.w))
                            .h(px(cr.h))
                            .rounded(px(radius))
                            .bg(bg)
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .text_size(px(font))
                            .text_color(fg)
                            .child(chip_label.clone());
                        if !is_bg_btn {
                            btn = btn
                                .border_1()
                                .border_color(if *active { pal.accent } else { pal.dialog_border });
                        }
                        inner.push(btn.into_any_element());
                    }
                    if label == "组合热键" {
                        let ir = hotkey_input_rect_for_widget(rect, z);
                        inner.push(
                            div()
                                .absolute()
                                .left(px(ir.x))
                                .top(px(ir.y))
                                .w(px(ir.w))
                                .h(px(ir.h))
                                .flex()
                                .items_center()
                                .px(px(10.0 * z))
                                .rounded(px(6.0 * z))
                                .bg(if pal.dark { pal.panel } else { hs(0xffffff) })
                                .border_1()
                                .border_color(if pal.dark { pal.panel_border } else { hs(0xcccccc) })
                                .text_color(pal.input_text)
                                .text_size(px(14.0 * z))
                                .child(self.hotkey_input.clone())
                                .into_any_element(),
                        );
                    }
                }
                SettingsWidgetKind::ThemeCards { current } => {
                    for (card_rect, id, label, file) in theme_card_rects(rect, z) {
                        let active = current == id;
                        let pad = 10.0 * z;
                        let label_h = 22.0 * z;
                        let preview = Rect::new(
                            card_rect.x + pad,
                            card_rect.y + pad,
                            (card_rect.w - pad * 2.0).max(10.0),
                            (card_rect.h - pad * 2.0 - label_h).max(10.0),
                        );
                        let preview_rel = Rect::new(
                            preview.x - card_rect.x,
                            preview.y - card_rect.y,
                            preview.w,
                            preview.h,
                        );
                        let card = div()
                            .absolute()
                            .left(px(card_rect.x))
                            .top(px(card_rect.y))
                            .w(px(card_rect.w))
                            .h(px(card_rect.h))
                            .rounded(px(8.0 * z))
                            .bg(if pal.dark { hsa(0x323246, 0.50) } else { hsa(0xffffff, 0.70) })
                            .border(px(if active { 2.0 } else { 1.0 }))
                            .border_color(if active {
                                pal.selected_border
                            } else if pal.dark {
                                hsa(0xffffff, 0.10)
                            } else {
                                hsa(0x000000, 0.10)
                            })
                            .cursor_pointer()
                            .child(
                                div()
                                    .absolute()
                                    .left(px(preview_rel.x))
                                    .top(px(preview_rel.y))
                                    .w(px(preview_rel.w))
                                    .h(px(preview_rel.h))
                                    .rounded(px(6.0 * z))
                                    .overflow_hidden()
                                    .child(
                                        img(SharedString::from(format!("theme_previews/{}.png", file)))
                                            .w(px(preview_rel.w))
                                            .h(px(preview_rel.h))
                                            .object_fit(ObjectFit::Cover),
                                    ),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .left(px(pad))
                                    .top(px(preview_rel.bottom() + 2.0 * z))
                                    .w(px(card_rect.w - pad * 2.0))
                                    .text_size(px(13.0 * z))
                                    .text_color(pal.text)
                                    .text_align(TextAlign::Center)
                                    .whitespace_nowrap()
                                    .truncate()
                                    .child(label),
                            );
                        inner.push(card.into_any_element());
                    }
                }
                SettingsWidgetKind::Heading { text } => {
                    inner.push(
                        div()
                            .absolute()
                            .left(px(rect.x))
                            .top(px(rect.y + 2.0 * z))
                            .text_size(px(16.0 * z))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(pal.text)
                            .child(text.clone())
                            .into_any_element(),
                    );
                }
                SettingsWidgetKind::Version { text } => {
                    inner.push(
                        div()
                            .absolute()
                            .left(px(rect.x))
                            .top(px(rect.y + 4.0 * z))
                            .w(px(rect.w))
                            .flex()
                            .justify_center()
                            .text_size(px(15.0 * z))
                            .text_color(hs(0xa3a3a3))
                            .child(text.clone())
                            .into_any_element(),
                    );
                }
                SettingsWidgetKind::Section(_) | SettingsWidgetKind::Text(_) => {}
            }
        }
        out.push(
            div()
                .absolute()
                .left(px(panel.x))
                .top(px(clip_top))
                .w(px(panel.w))
                .h(px(clip_h))
                .overflow_hidden()
                .children(inner)
                .into_any_element(),
        );
        out
    }

    pub fn handle_settings_modal_click(
        &mut self,
        x: f32,
        y: f32,
        layout: &Layout,
        cx: &mut Context<Self>,
    ) -> bool {
        let panel = layout.settings_panel;
        if !panel.contains(x, y) {
            return false;
        }
        let z = layout.z;
        let close = Self::settings_close_rect(panel, z);
        if close.contains(x, y) {
            self.apply_settings_action(SettingsAction::Close, cx);
            return true;
        }
        let (clip_top, _) = settings_metrics(panel, z);
        if y < clip_top {
            return true;
        }
        if let Some(ir) = self.hotkey_input_rect(layout) {
            if ir.contains(x, y) {
                return true;
            }
        }
        let scroll = self.settings_scroll;
        for w in layout.settings_widgets.clone() {
            let rect = Rect::new(w.rect.x, w.rect.y - scroll, w.rect.w, w.rect.h);
            // 灰显不可用的控件点击无效（与原版 .setting-disabled { pointer-events:none } 一致）
            let disabled = match &w.kind {
                SettingsWidgetKind::Toggle { label, .. } if label == "毛玻璃" => {
                    self.cfg.bg_type == "1"
                }
                SettingsWidgetKind::Slider { kind: SliderKind::BlurEffect, .. } => {
                    self.cfg.bg_type == "1" || !self.cfg.blur_bg
                }
                SettingsWidgetKind::Slider { kind: SliderKind::MsEf, .. } => {
                    self.cfg.bg_type != "1" || !self.cfg.use_bg || self.cfg.bg.is_empty()
                }
                _ => false,
            };
            if disabled {
                if rect.contains(x, y) && matches!(w.kind, SettingsWidgetKind::Toggle { .. }) {
                    return true;
                }
                if let SettingsWidgetKind::Slider { min, max, kind, .. } = &w.kind {
                    let track = slider_track_hit_rect(rect, z);
                    if track.contains(x, y) {
                        let _ = (min, max, kind);
                        return true;
                    }
                }
                continue;
            }
            match &w.kind {
                SettingsWidgetKind::Toggle { action, extra, .. } => {
                    if let Some((_, _, ex_action)) = extra {
                        let sw_x = rect.right() - 50.0 * z;
                        let bw = 104.0 * z;
                        let bh = 26.0 * z;
                        let bx = sw_x - 6.0 * z - bw;
                        let by = rect.y + (rect.h - bh) * 0.5;
                        if Rect::new(bx, by, bw, bh).contains(x, y) {
                            let act = ex_action.clone();
                            self.apply_settings_action(act, cx);
                            return true;
                        }
                    }
                    if rect.contains(x, y) {
                        let act = action.clone();
                        self.apply_settings_action(act, cx);
                        return true;
                    }
                }
                SettingsWidgetKind::Select { action, .. } => {
                    if rect.contains(x, y) {
                        let act = action.clone();
                        self.apply_settings_action(act, cx);
                        return true;
                    }
                }
                SettingsWidgetKind::Button { action, .. } => {
                    if rect.contains(x, y) {
                        let act = action.clone();
                        self.apply_settings_action(act, cx);
                        return true;
                    }
                }
                SettingsWidgetKind::Slider { min, max, kind, .. } => {
                    let track = slider_track_hit_rect(rect, z);
                    if track.contains(x, y) {
                        let ratio = ((x - rect.x) / rect.w.max(1.0)).clamp(0.0, 1.0);
                        let val = *min + (*max - *min) * ratio;
                        let act = match kind {
                            SliderKind::Scale => SettingsAction::SetScale(val as f64),
                            SliderKind::BlurEffect => SettingsAction::SetBlurEffect(val.round() as i64),
                            SliderKind::MsEf => SettingsAction::SetMsEf(val.round() as i64),
                        };
                        self.apply_settings_action(act, cx);
                        return true;
                    }
                }
                SettingsWidgetKind::Chips { .. } => {
                    for (r, _, action, _) in &w.chips {
                        let cr = Rect::new(r.x, r.y - scroll, r.w, r.h);
                        if cr.contains(x, y) {
                            let act = action.clone();
                            self.apply_settings_action(act, cx);
                            return true;
                        }
                    }
                }
                SettingsWidgetKind::ThemeCards { .. } => {
                    for (card_rect, id, _, _) in theme_card_rects(rect, z) {
                        if card_rect.contains(x, y) {
                            if id == "light" || id == "dark" || id == "zzz" {
                                self.apply_settings_action(SettingsAction::SetTheme(id.to_string()), cx);
                            }
                            return true;
                        }
                    }
                }
                _ => {}
            }
        }
        true
    }

    pub fn hotkey_input_rect_modal(&self, layout: &Layout) -> Option<Rect> {
        if self.cfg.cf_type != "4" {
            return None;
        }
        let z = layout.z;
        for w in &layout.settings_widgets {
            if let SettingsWidgetKind::Chips { label } = &w.kind {
                if label == "组合热键" {
                    let rect = Rect::new(w.rect.x, w.rect.y - self.settings_scroll, w.rect.w, w.rect.h);
                    return Some(hotkey_input_rect_for_widget(rect, z));
                }
            }
        }
        None
    }
}

pub fn _unused(_: &PathBuf) {}
