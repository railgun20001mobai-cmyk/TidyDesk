//! 主题色板与动效常量：对齐 easyDesktop 的浅色 / 深色主题（theme.css）。

use gpui::{rgb, Hsla};

pub const PANEL_IN_MS: u64 = 340;

fn c(hex: u32) -> Hsla {
    rgb(hex).into()
}
pub const PANEL_OUT_MS: u64 = 240;

fn a(hex: u32, alpha: f32) -> Hsla {
    let mut h = c(hex);
    h.a = alpha;
    h
}

#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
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
    pub menu_border: Hsla,
    pub input_bg: Hsla,
    pub input_text: Hsla,
    pub danger: Hsla,
    pub overlay: Hsla,
    pub dialog_bg: Hsla,
    pub dialog_border: Hsla,
    pub badge_bg: Hsla,
    pub badge_text: Hsla,
    pub star: Hsla,
    pub divider: Hsla,
    pub scrollbar: Hsla,
}

impl Palette {
    pub fn light() -> Self {
        Self {
            dark: false,
            bg1: c(0xf5f7fa),
            bg2: c(0xe4edf5),
            text: c(0x2c3e50),
            text_sub: c(0x7f8c8d),
            text_dim: c(0x94a3b8),
            accent: c(0x3498db),
            accent_soft: a(0x3498db, 0.12),
            panel: a(0xffffff, 0.72),
            panel_border: a(0x000000, 0.06),
            card_hover: a(0xffffff, 0.88),
            card_border: a(0x000000, 0.06),
            selected_bg: a(0x3498db, 0.16),
            selected_border: c(0x3498db),
            class_active: c(0x3498db),
            class_active_bg: a(0x3498db, 0.12),
            menu_bg: c(0xffffff),
            menu_hover: a(0x3498db, 0.10),
            menu_border: a(0x000000, 0.10),
            input_bg: a(0xffffff, 0.72),
            input_text: c(0x333333),
            danger: c(0xe74c3c),
            overlay: a(0x000000, 0.28),
            dialog_bg: c(0xffffff),
            dialog_border: a(0x000000, 0.08),
            badge_bg: c(0x3498db),
            badge_text: c(0xffffff),
            star: c(0xf5a623),
            divider: a(0x000000, 0.06),
            scrollbar: a(0x000000, 0.18),
        }
    }

    pub fn dark() -> Self {
        Self {
            dark: true,
            bg1: c(0x1a1a2e),
            bg2: c(0x16213e),
            text: c(0xe0e0e0),
            text_sub: c(0x8a9ba8),
            text_dim: c(0x7a8898),
            accent: c(0x667eea),
            accent_soft: a(0x667eea, 0.18),
            panel: a(0x28283c, 0.72),
            panel_border: a(0xffffff, 0.08),
            card_hover: a(0x28283c, 0.85),
            card_border: a(0xffffff, 0.10),
            selected_bg: a(0x667eea, 0.22),
            selected_border: c(0x667eea),
            class_active: c(0x667eea),
            class_active_bg: a(0x667eea, 0.18),
            menu_bg: c(0x1e2022),
            menu_hover: c(0x34373b),
            menu_border: a(0xffffff, 0.10),
            input_bg: a(0x28283c, 0.72),
            input_text: c(0xe0e0e0),
            danger: c(0xe74c3c),
            overlay: a(0x000000, 0.45),
            dialog_bg: c(0x222235),
            dialog_border: a(0xffffff, 0.10),
            badge_bg: c(0x667eea),
            badge_text: c(0xffffff),
            star: c(0xffc857),
            divider: a(0xffffff, 0.08),
            scrollbar: a(0xffffff, 0.22),
        }
    }

    pub fn for_theme(theme: &str) -> Self {
        if theme == "dark" || theme == "zzz" {
            Self::dark()
        } else {
            Self::light()
        }
    }
}
