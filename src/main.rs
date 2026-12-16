#![windows_subsystem = "windows"]

mod actions;
mod app;
mod assets;
mod theme_editor;
mod bare_hotkey;
mod config;
mod events;
mod files;
mod hotkey;
mod icons;
mod input;
mod interaction;
mod logging;
mod motion;
mod order;
mod preview;
mod render;
mod settings_ui;
mod theme;
mod tray;
mod win32;

use gpui::*;
use gpui_platform::application;

use app::{target_rect, TidyApp};
use assets::Assets;

fn main() {
    std::panic::set_hook(Box::new(|info| {
        let bt = std::backtrace::Backtrace::force_capture().to_string();
        let head: Vec<&str> = bt.lines().take(12).collect();
        logging::error(
            "panic",
            format!("!!! panic: {} || 调用栈: {}", info, head.join(" <- ")),
        );
    }));

    if win32::already_running() {
        logging::info("app", "已有 TidyDesk 实例在运行，本次启动退出");
        return;
    }
    logging::info(
        "app",
        format!(
            "=== TidyDesk 启动 v{} pid={} ===",
            config::APP_VERSION,
            std::process::id()
        ),
    );
    config::init();
    motion::refresh_reduced_motion();

    let cfg = config::get();
    // 配置已开启开机自启时，启动时同步/修复 Run 项：
    // 覆盖“迁移原版配置后尚未写过 TidyDesk 自启项”或“绿色目录移动后自启路径失效”的情况
    if cfg.auto_start {
        let ok = win32::set_autostart(true);
        logging::info("autostart", format!("startup sync true ok={}", ok));
    }
    let (tx, ty, tw, th) = target_rect(&cfg);
    let sf = win32::screen_scale_factor().max(0.5);
    let bounds = Bounds::new(
        point(px(tx as f32 / sf), px(ty as f32 / sf)),
        size(px(tw as f32 / sf), px(th as f32 / sf)),
    );
    let show_on_start = cfg!(debug_assertions)
        || std::env::args().any(|a| a == "--show")
        || std::env::var("TIDYDESK_SHOW").ok().as_deref() == Some("1");

    application().with_assets(Assets {}).run(move |cx: &mut App| {
        // 注册内嵌字体：FontAwesome Solid（图标）、MiSans Semibold（原版默认界面字体）、
        // SDK_SC_Web（原版 3Z 主题字体）
        if let Err(e) = cx.text_system().add_fonts(vec![
            std::borrow::Cow::Borrowed(&include_bytes!("../assets/fonts/fa-solid-900.ttf")[..]),
            std::borrow::Cow::Borrowed(&include_bytes!("../assets/fonts/MiSans-Semibold.ttf")[..]),
            std::borrow::Cow::Borrowed(&include_bytes!("../assets/fonts/zzz_font.ttf")[..]),
        ]) {
            logging::error("font", format!("注册内嵌字体失败: {e:?}"));
        }
        cx.bind_keys([
            KeyBinding::new("backspace", crate::input::Backspace, None),
            KeyBinding::new("delete", crate::input::Delete, None),
            KeyBinding::new("left", crate::input::Left, None),
            KeyBinding::new("right", crate::input::Right, None),
            KeyBinding::new("shift-left", crate::input::SelectLeft, None),
            KeyBinding::new("shift-right", crate::input::SelectRight, None),
            KeyBinding::new("cmd-a", crate::input::SelectAll, None),
            KeyBinding::new("ctrl-a", crate::input::SelectAll, None),
            KeyBinding::new("cmd-v", crate::input::Paste, None),
            KeyBinding::new("ctrl-v", crate::input::Paste, None),
            KeyBinding::new("cmd-c", crate::input::Copy, None),
            KeyBinding::new("ctrl-c", crate::input::Copy, None),
            KeyBinding::new("cmd-x", crate::input::Cut, None),
            KeyBinding::new("ctrl-x", crate::input::Cut, None),
            KeyBinding::new("home", crate::input::Home, None),
            KeyBinding::new("end", crate::input::End, None),
        ]);

        let view = cx.new(|cx| TidyApp::new(cx));
        let window_options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some(win32::PANEL_TITLE.into()),
                appears_transparent: true,
                traffic_light_position: None,
            }),
            focus: false,
            show: false,
            kind: WindowKind::PopUp,
            is_movable: false,
            is_resizable: false,
            is_minimizable: false,
            window_background: WindowBackgroundAppearance::Blurred,
            window_decorations: None,
            ..Default::default()
        };
        let view_for_window = view.clone();
        cx.open_window(window_options, move |_window, _cx| view_for_window.clone())
            .detach_and_log_err(cx);
        if show_on_start {
            view.update(cx, |app, cx| app.show_panel(cx));
        }
    });
}
