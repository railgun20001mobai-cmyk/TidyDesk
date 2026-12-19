//! 主题色板与动效常量：对齐 easyDesktop 的浅色 / 深色 / 3Z / 自定义主题（theme.css）。

use gpui::{rgb, Hsla};
use serde_json::{json, Value};

use crate::config::Config;

/// 解析 #rrggbb / #rgb 颜色字符串为 (r, g, b)
pub fn parse_hex_rgb(s: &str) -> (u8, u8, u8) {
    let t = s.trim().trim_start_matches('#');
    if t.len() >= 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&t[0..2], 16),
            u8::from_str_radix(&t[2..4], 16),
            u8::from_str_radix(&t[4..6], 16),
        ) {
            return (r, g, b);
        }
    } else if t.len() == 3 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&t[0..1], 16),
            u8::from_str_radix(&t[1..2], 16),
            u8::from_str_radix(&t[2..3], 16),
        ) {
            return (r * 17, g * 17, b * 17);
        }
    }
    (0x66, 0x7e, 0xea)
}

pub fn parse_color(s: &str) -> Hsla {
    let (r, g, b) = parse_hex_rgb(s);
    rgb(((r as u32) << 16) | ((g as u32) << 8) | (b as u32)).into()
}

/// 自定义主题配置（对应原版 config.userTheme）
#[derive(Clone, Debug)]
pub struct CustomTheme {
    pub primary: String,
    pub secondary: String,
    pub secondary_alpha: i64,
    pub bg_type: String,
    pub bg_color: String,
    pub bg_gradient1: String,
    pub bg_gradient2: String,
    pub main_text: String,
    pub sub_text: String,
}

impl Default for CustomTheme {
    fn default() -> Self {
        Self {
            primary: "#667eea".into(),
            secondary: "#28283c".into(),
            secondary_alpha: 70,
            bg_type: "gradient".into(),
            bg_color: "#1a1a2e".into(),
            bg_gradient1: "#1a1a2e".into(),
            bg_gradient2: "#16213e".into(),
            main_text: "#e0e0e0".into(),
            sub_text: "#8a9ba8".into(),
        }
    }
}

impl CustomTheme {
    pub fn from_config(cfg: &Config) -> Self {
        let mut t = Self::default();
        if let Some(v) = cfg.extra.get("userTheme").and_then(|v| v.as_object()) {
            let get_s = |key: &str, dst: &mut String| {
                if let Some(s) = v.get(key).and_then(|x| x.as_str()) {
                    if !s.trim().is_empty() {
                        *dst = s.to_string();
                    }
                }
            };
            get_s("primary", &mut t.primary);
            get_s("secondary", &mut t.secondary);
            get_s("bgType", &mut t.bg_type);
            get_s("bgColor", &mut t.bg_color);
            get_s("bgGradient1", &mut t.bg_gradient1);
            get_s("bgGradient2", &mut t.bg_gradient2);
            get_s("mainText", &mut t.main_text);
            get_s("subText", &mut t.sub_text);
            if let Some(a) = v.get("secondaryAlpha").and_then(|x| x.as_i64()) {
                t.secondary_alpha = a.clamp(0, 100);
            }
        }
        t
    }

    pub fn to_json(&self) -> Value {
        json!({
            "primary": self.primary,
            "secondary": self.secondary,
            "secondaryAlpha": self.secondary_alpha,
            "bgType": self.bg_type,
            "bgColor": self.bg_color,
            "bgGradient1": self.bg_gradient1,
            "bgGradient2": self.bg_gradient2,
            "mainText": self.main_text,
            "subText": self.sub_text,
        })
    }

    /// 原版 12 个配色预设（06-events.js）
    pub fn presets() -> Vec<(&'static str, &'static str, CustomTheme)> {
        let p = |name: &'static str,
                 title: &'static str,
                 primary: &str,
                 secondary: &str,
                 alpha: i64,
                 g1: &str,
                 g2: &str,
                 main_text: &str,
                 sub_text: &str| {
            (
                name,
                title,
                CustomTheme {
                    primary: primary.into(),
                    secondary: secondary.into(),
                    secondary_alpha: alpha,
                    bg_type: "gradient".into(),
                    bg_color: g1.into(),
                    bg_gradient1: g1.into(),
                    bg_gradient2: g2.into(),
                    main_text: main_text.into(),
                    sub_text: sub_text.into(),
                },
            )
        };
        vec![
            p("classic-dark", "经典深色", "#667eea", "#28283c", 70, "#1a1a2e", "#16213e", "#e0e0e0", "#8a9ba8"),
            p("ocean-blue", "海洋蓝", "#00c6ff", "#002147", 70, "#004e92", "#000428", "#ffffff", "#b0d4ff"),
            p("forest-green", "森林绿", "#a8e063", "#1b3a2b", 75, "#134e5e", "#71b280", "#ffffff", "#d4edda"),
            p("sunset-orange", "落日橙", "#ff9068", "#4a1d1d", 70, "#f46b45", "#eea849", "#ffffff", "#ffeadb"),
            p("sakura-pink", "樱花粉", "#ff758c", "#4a2c3a", 70, "#ff9a9e", "#fecfef", "#ffffff", "#ffe0e6"),
            p("midnight-purple", "深夜紫", "#9d50bb", "#240b36", 80, "#232526", "#414345", "#e0e0e0", "#a0a0a0"),
            p("cyberpunk", "赛博朋克", "#ff00ff", "#000000", 80, "#000000", "#120458", "#00ffff", "#ff00ff"),
            p("matcha", "清新抹茶", "#8fb9a8", "#ffffff", 40, "#fefad4", "#d4e4bc", "#2d342d", "#4e594b"),
            p("mocha", "摩卡咖啡", "#a0785a", "#1a0f0a", 80, "#3d2b1f", "#1a0f0a", "#f5f5f5", "#d7ccc8"),
            p("nordic", "北欧极简", "#5e81ac", "#ffffff", 50, "#eceff4", "#d8dee9", "#2e3440", "#4c566a"),
            p("golden", "金秋时光", "#f6d365", "#4a3c1d", 70, "#f6d365", "#fda085", "#ffffff", "#ffedbc"),
            p("deep-sea", "深海幽蓝", "#48c6ef", "#0b2d39", 85, "#0b2d39", "#000000", "#ffffff", "#6f9d98"),
        ]
    }

    pub fn palette(&self) -> Palette {
        let primary = parse_color(&self.primary);
        let mut secondary = parse_color(&self.secondary);
        secondary.a = (self.secondary_alpha as f32 / 100.0).clamp(0.0, 1.0);
        let main = parse_color(&self.main_text);
        let sub = parse_color(&self.sub_text);
        let (mr, mg, mb) = parse_hex_rgb(&self.main_text);
        let lum = 0.2126 * mr as f32 / 255.0 + 0.7152 * mg as f32 / 255.0 + 0.0722 * mb as f32 / 255.0;
        let dark = lum > 0.5;
        let (bg1, bg2) = if self.bg_type == "solid" {
            (parse_color(&self.bg_color), parse_color(&self.bg_color))
        } else {
            (parse_color(&self.bg_gradient1), parse_color(&self.bg_gradient2))
        };
        let border = a(0xffffff, 0.10);
        let mut card_hover = secondary;
        card_hover.a = (secondary.a + 0.08).min(1.0);
        let mut sub_dim = sub;
        sub_dim.a = (sub.a * 0.8).max(0.5);
        let mut accent_soft = primary;
        accent_soft.a = 0.14;
        let mut selected_bg = primary;
        selected_bg.a = 0.16;
        let mut class_active_bg = primary;
        class_active_bg.a = 0.12;
        let mut menu_hover = c(0xffffff);
        menu_hover.a = 0.10;
        let mut divider = c(0xffffff);
        divider.a = 0.05;
        let mut scrollbar = c(0xffffff);
        scrollbar.a = 0.20;
        Palette {
            dark,
            zzz: false,
            bg1,
            bg2,
            text: main,
            text_sub: sub,
            text_dim: sub_dim,
            accent: primary,
            accent_soft,
            panel: secondary,
            panel_border: border,
            card_hover,
            card_border: border,
            selected_bg,
            selected_border: primary,
            class_active: primary,
            class_active_bg,
            menu_bg: secondary,
            menu_hover,
            input_text: main,
            overlay: a(0x000000, 0.50),
            dialog_bg: secondary,
            dialog_border: border,
            badge_bg: primary,
            badge_text: c(0xffffff),
            divider,
            scrollbar,
        }
    }
}

/// 「透明」模式（bgType=2）的薄纱透明度：保持原有极低可读性定位
pub fn transparent_bg_alpha(strength: f32, glass_on: bool) -> f32 {
    if glass_on {
        (0.26 + (strength - 50.0) * 0.0068).clamp(0.0, 0.6)
    } else {
        0.0
    }
}

/// 「半透明增强」模式（bgType=3）的贴面透明度：
/// 可读性明确介于「正常」(1.0) 与「透明」(≤0.6) 之间，且始终比透明明显更厚；
/// 浅色主题白纱略高于深色，随毛玻璃效果强度在合理区间内变化。
pub fn translucent_enhanced_bg_alpha(strength: f32, glass_on: bool, light_theme: bool) -> f32 {
    let (base, lo, hi) = if light_theme {
        (0.62_f32, 0.48_f32, 0.84_f32)
    } else {
        (0.50_f32, 0.36_f32, 0.78_f32)
    };
    if glass_on {
        (base + (strength - 50.0) * 0.0065).clamp(lo, hi)
    } else {
        base
    }
}

pub const PANEL_IN_MS: u64 = 400;

fn c(hex: u32) -> Hsla {
    rgb(hex).into()
}
pub const PANEL_OUT_MS: u64 = 280;

fn a(hex: u32, alpha: f32) -> Hsla {
    let mut h = c(hex);
    h.a = alpha;
    h
}

#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    /// 3Z 主题（使用 zzz_bg.png 作为主背景）
    pub zzz: bool,
    pub bg1: Hsla,
    pub bg2: Hsla,
    pub text: Hsla,
    pub text_sub: Hsla,
    pub text_dim: Hsla,
    pub accent: Hsla,
    pub accent_soft: Hsla,
    pub panel: Hsla,
    pub panel_border: Hsla,
    pub card_hover: Hsla,
    pub card_border: Hsla,
    pub selected_bg: Hsla,
    pub selected_border: Hsla,
    pub class_active: Hsla,
    pub class_active_bg: Hsla,
    pub menu_bg: Hsla,
    pub menu_hover: Hsla,
    pub input_text: Hsla,
    pub overlay: Hsla,
    pub dialog_bg: Hsla,
    pub dialog_border: Hsla,
    pub badge_bg: Hsla,
    pub badge_text: Hsla,
    pub divider: Hsla,
    pub scrollbar: Hsla,
}

impl Palette {
    pub fn light() -> Self {
        Self {
            dark: false,
            zzz: false,
            bg1: c(0xf5f7fa),
            bg2: c(0xe4edf5),
            text: c(0x2c3e50),
            text_sub: c(0x7f8c8d),
            text_dim: c(0x94a3b8),
            accent: c(0x3498db),
            accent_soft: a(0x3498db, 0.12),
            panel: a(0xffffff, 0.70),
            panel_border: a(0x000000, 0.06),
            card_hover: a(0xffffff, 0.85),
            card_border: a(0x000000, 0.05),
            selected_bg: a(0x5dade2, 0.16),
            selected_border: c(0x5dade2),
            class_active: c(0x3498db),
            class_active_bg: a(0x3498db, 0.12),
            menu_bg: c(0xffffff),
            menu_hover: c(0xf0f7ff),
            input_text: c(0x333333),
            overlay: a(0x000000, 0.50),
            dialog_bg: c(0xffffff),
            dialog_border: a(0x000000, 0.08),
            badge_bg: c(0x3498db),
            badge_text: c(0xffffff),
            divider: a(0x000000, 0.05),
            scrollbar: a(0x000000, 0.13),
        }
    }

    pub fn dark() -> Self {
        Self {
            dark: true,
            zzz: false,
            bg1: c(0x1a1a2e),
            bg2: c(0x16213e),
            text: c(0xe0e0e0),
            text_sub: c(0x8a9ba8),
            text_dim: c(0x7a8898),
            accent: c(0x667eea),
            accent_soft: a(0x667eea, 0.18),
            panel: a(0x28283c, 0.70),
            panel_border: a(0xffffff, 0.08),
            card_hover: a(0x28283c, 0.80),
            card_border: a(0xffffff, 0.10),
            selected_bg: a(0x5dade2, 0.16),
            selected_border: c(0x5dade2),
            class_active: c(0x667eea),
            class_active_bg: a(0x667eea, 0.18),
            menu_bg: c(0x1e2022),
            menu_hover: c(0x34373b),
            input_text: c(0xe0e0e0),
            overlay: a(0x000000, 0.50),
            dialog_bg: c(0x222235),
            dialog_border: a(0xffffff, 0.10),
            badge_bg: c(0x667eea),
            badge_text: c(0xffffff),
            divider: a(0xffffff, 0.08),
            scrollbar: a(0xffffff, 0.22),
        }
    }

    /// 3Z 主题（theme.css [data-theme="zzz"]）
    pub fn zzz() -> Self {
        let mut accent_soft = c(0xffffff);
        accent_soft.a = 0.10;
        let mut selected_bg = c(0xffffff);
        selected_bg.a = 0.10;
        let mut class_active_bg = c(0xffffff);
        class_active_bg.a = 0.10;
        Self {
            dark: true,
            zzz: true,
            bg1: c(0x1a1a2e),
            bg2: c(0x101018),
            text: c(0xffffff),
            text_sub: c(0xb0b0b0),
            text_dim: c(0x9b9b9b),
            accent: c(0xffffff),
            accent_soft,
            panel: a(0x34373b, 0.70),
            panel_border: a(0xffffff, 0.10),
            card_hover: a(0x34373b, 0.80),
            card_border: a(0xffffff, 0.10),
            selected_bg,
            selected_border: c(0xffffff),
            class_active: c(0xffffff),
            class_active_bg,
            menu_bg: c(0x000000),
            menu_hover: c(0x34373b),
            input_text: c(0xe0e0e0),
            overlay: a(0x000000, 0.70),
            dialog_bg: a(0x1e1e32, 0.95),
            dialog_border: a(0xffffff, 0.10),
            badge_bg: a(0xffffff, 0.80),
            badge_text: c(0x1a1a2e),
            divider: a(0xffffff, 0.08),
            scrollbar: a(0xffffff, 0.22),
        }
    }

    pub fn for_config(cfg: &Config) -> Self {
        match cfg.theme.as_str() {
            "dark" => Self::dark(),
            "zzz" => Self::zzz(),
            "custom" => CustomTheme::from_config(cfg).palette(),
            _ => Self::light(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translucent_enhanced_readability_between_transparent_and_normal() {
        for &light in &[false, true] {
            for &glass in &[false, true] {
                let mut prev = -1.0_f32;
                for strength in (10..=100).step_by(5) {
                    let strength = strength as f32;
                    let enhanced = translucent_enhanced_bg_alpha(strength, glass, light);
                    let transparent = transparent_bg_alpha(strength, glass);
                    // 始终明显比透明更实，且仍保持半透明（低于正常的 1.0）
                    assert!(
                        enhanced >= transparent + 0.15,
                        "light={light} glass={glass} s={strength} enhanced={enhanced} transparent={transparent}"
                    );
                    assert!(enhanced <= 0.84, "light={light} glass={glass} s={strength} enhanced={enhanced}");
                    if glass {
                        assert!(enhanced >= prev, "应随毛玻璃强度单调不降");
                        prev = enhanced;
                    }
                }
            }
        }
        // 默认毛玻璃强度 50% 时：浅色/深色半透明增强都比透明明显更可读
        assert!((translucent_enhanced_bg_alpha(50.0, true, true) - 0.62).abs() < 1e-6);
        assert!((translucent_enhanced_bg_alpha(50.0, true, false) - 0.50).abs() < 1e-6);
        assert!(translucent_enhanced_bg_alpha(50.0, true, false) > transparent_bg_alpha(50.0, true) + 0.2);
    }
}
