//! 动效 token 与缓动函数
//!
//! 对照原版 `frontend/theme/frame.css` 的 `--md-motion-*`、`01-core.js` 的 `DUR`、
//! `09-interactions.js` 的 `REORDER_MS` 与 `src/main.rs` 的面板滑动时长，保持全局节奏一致；
//! 在原版标准基础上整体放慢约 20%，让动效更从容：
//! - 非对称时长：进场比退场长（240ms / 180ms）
//! - 强调型缓动：进场 cubic-bezier(0.2,0,0,1)，退场 cubic-bezier(0.3,0,0.8,0.15)
//! - 分类翻页：旧内容退场 132ms（ease_exit）→ 过滤 → 新内容进场 230ms（ease_enter）
//! - 松手让位 FLIP 动画 720ms 走进场曲线
//! - 遵循系统“减少动效”：关闭时所有时长归零并跳过补间

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

static REDUCED_MOTION: AtomicBool = AtomicBool::new(false);

/// 读取系统“在 Windows 中显示动画”设置并缓存（false → 用户要求减少动效）
pub fn refresh_reduced_motion() {
    REDUCED_MOTION.store(!crate::win32::animations_enabled(), Ordering::Relaxed);
}

pub fn reduced_motion() -> bool {
    REDUCED_MOTION.load(Ordering::Relaxed)
}

/// 应用 reduced motion 后的动效时长（关闭动画时返回 0，进度立即到终点）
pub fn dur(ms: f32) -> f32 {
    if reduced_motion() {
        0.0
    } else {
        ms
    }
}

pub const DUR_ENTER: f32 = 240.0;
pub const DUR_EXIT: f32 = 180.0;
pub const DUR_PANEL_MODAL: f32 = 360.0;
pub const DUR_SPRING: f32 = 360.0;
pub const DUR_PANEL_IN: f32 = 400.0;
pub const DUR_PANEL_OUT: f32 = 280.0;
pub const DUR_REORDER: f32 = 720.0;
/// 分类翻页：原版 110ms + 190ms 整体放慢约 20%
pub const DUR_PAGE_OUT: f32 = 132.0;
pub const DUR_PAGE_IN: f32 = 230.0;
/// 网格/列表视图切换：立即切换布局，仅对内容做短促淡入（避免长缓冲导致连点不跟手）
pub const DUR_VIEW_FADE: f32 = 180.0;
pub const DUR_ITEM_IN: f32 = 120.0;
pub const ITEM_STAGGER_STEP: f32 = 7.0;
pub const ITEM_STAGGER_MAX: f32 = 56.0;
/// 设置面板打开时各设置项依次落入（原版 160ms，+20%）
pub const DUR_SETTING_ITEM: f32 = 190.0;
pub const SETTING_STAGGER_STEP: f32 = 30.0;
pub const SETTING_STAGGER_MAX: f32 = 120.0;
pub const DUR_MENU: f32 = 130.0;
/// 分类栏选中高亮框切换动效
pub const DUR_CAT_HL: f32 = 190.0;
pub const DUR_HOVER_MOVE: f32 = 180.0;
pub const DUR_HOVER_ICON: f32 = 240.0;

/// 三次贝塞尔缓动求解，与 CSS `cubic-bezier(x1,y1,x2,y2)` 数学等价。
/// 牛顿迭代反解 x 对应的参数 t，再代入求 y。
pub fn cubic_bezier(x1: f32, y1: f32, x2: f32, y2: f32, x: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let (x1, y1, x2, y2, x) = (x1 as f64, y1 as f64, x2 as f64, y2 as f64, x as f64);
    let cx = 3.0 * x1;
    let bx = 3.0 * (x2 - x1) - cx;
    let ax = 1.0 - cx - bx;
    let cy = 3.0 * y1;
    let by = 3.0 * (y2 - y1) - cy;
    let ay = 1.0 - cy - by;
    let mut t = x;
    for _ in 0..8 {
        let f = ((ax * t + bx) * t + cx) * t - x;
        let df = (3.0 * ax * t + 2.0 * bx) * t + cx;
        if df.abs() < 1e-6 {
            break;
        }
        let nt = (t - f / df).clamp(0.0, 1.0);
        if (nt - t).abs() < 1e-7 {
            t = nt;
            break;
        }
        t = nt;
    }
    (((ay * t + by) * t + cy) * t) as f32
}

/// 强调型减速（进场）：cubic-bezier(0.2, 0, 0, 1)
pub fn ease_enter(p: f32) -> f32 {
    cubic_bezier(0.2, 0.0, 0.0, 1.0, p.clamp(0.0, 1.0))
}

/// 强调型加速（退场）：cubic-bezier(0.3, 0, 0.8, 0.15)
pub fn ease_exit(p: f32) -> f32 {
    cubic_bezier(0.3, 0.0, 0.8, 0.15, p.clamp(0.0, 1.0))
}

/// 轻微回弹（原版 `--md-motion-ease-spring`）：用于浮层/选中类微交互
pub fn ease_spring(p: f32) -> f32 {
    cubic_bezier(0.34, 1.56, 0.64, 1.0, p.clamp(0.0, 1.0))
}

pub fn clamp01(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}

/// 从开始时间起的归一化进度（毫秒）
pub fn progress_ms(start: Instant, dur_ms: f32) -> f32 {
    if dur_ms <= 0.0 || reduced_motion() {
        return 1.0;
    }
    clamp01(start.elapsed().as_secs_f32() * 1000.0 / dur_ms)
}

/// 原版 `@keyframes springIn` 逐段关键帧（linear 计时）：
/// 返回 (opacity, translateY, scale)
pub fn spring_in(p: f32) -> (f32, f32, f32) {
    let t = clamp01(p);
    let opacity = clamp01(t / 0.6);
    let lerp = |a: f32, b: f32, u: f32| a + (b - a) * u;
    let (y, s) = if t < 0.6 {
        let u = t / 0.6;
        (lerp(10.0, -2.0, u), lerp(0.90, 1.012, u))
    } else if t < 0.8 {
        let u = (t - 0.6) / 0.2;
        (lerp(-2.0, 0.5, u), lerp(1.012, 0.997, u))
    } else {
        let u = (t - 0.8) / 0.2;
        (lerp(0.5, 0.0, u), lerp(0.997, 1.0, u))
    };
    (opacity, y, s)
}
