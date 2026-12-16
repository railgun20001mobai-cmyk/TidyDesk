//! 全局热键：支持「角落触发 / Win+Shift / Win+Esc / 自定义组合键」。
//!
//! Win+Shift 交给 bare_hotkey（Raw Input）；其余组合键在独立线程用 RegisterHotKey
//! 注册并泵消息。主线程改配置时调用 `apply`，线程轮询共享状态自动换绑。

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
    MOD_SHIFT, MOD_WIN, VK_ESCAPE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    PeekMessageW, MSG, PM_REMOVE, WM_HOTKEY,
};

#[derive(Clone, Debug, PartialEq, Eq)]
struct Spec {
    /// None 表示不注册系统热键
    key: Option<(HOT_KEY_MODIFIERS, u32)>,
    bare_win_shift: bool,
}

static SPEC: OnceLock<Mutex<Spec>> = OnceLock::new();
static STARTED: OnceLock<()> = OnceLock::new();
static GEN: AtomicU64 = AtomicU64::new(0);
static BARE_ON: AtomicBool = AtomicBool::new(false);

fn spec_cell() -> &'static Mutex<Spec> {
    SPEC.get_or_init(|| {
        Mutex::new(Spec {
            key: None,
            bare_win_shift: false,
        })
    })
}

pub fn parse_combo(raw: &str) -> Option<(HOT_KEY_MODIFIERS, u32)> {
    let mut mods = HOT_KEY_MODIFIERS(0);
    let mut vk: Option<u32> = None;
    for part in raw.split('+') {
        let p = part.trim().to_lowercase();
        if p.is_empty() {
            continue;
        }
        match p.as_str() {
            "ctrl" | "control" => mods |= MOD_CONTROL,
            "alt" => mods |= MOD_ALT,
            "shift" => mods |= MOD_SHIFT,
            "win" | "windows" | "super" | "meta" => mods |= MOD_WIN,
            other => {
                let code = match other {
                    "escape" | "esc" => VK_ESCAPE.0 as u32,
                    "space" => 0x20,
                    "tab" => 0x09,
                    "enter" | "return" => 0x0D,
                    "delete" | "del" => 0x2E,
                    "home" => 0x24,
                    "end" => 0x23,
                    "pageup" => 0x21,
                    "pagedown" => 0x22,
                    "f1" => 0x70,
                    "f2" => 0x71,
                    "f3" => 0x72,
                    "f4" => 0x73,
                    "f5" => 0x74,
                    "f6" => 0x75,
                    "f7" => 0x76,
                    "f8" => 0x77,
                    "f9" => 0x78,
                    "f10" => 0x79,
                    "f11" => 0x7A,
                    "f12" => 0x7B,
                    s if s.chars().count() == 1 => {
                        let ch = s.chars().next().unwrap();
                        if ch.is_ascii_alphanumeric() {
                            ch.to_ascii_uppercase() as u32
                        } else {
                            return None;
                        }
                    }
                    _ => return None,
                };
                vk = Some(code);
            }
        }
    }
    Some((mods | MOD_NOREPEAT, vk?))
}

/// 根据配置计算应生效的热键规格。
fn build_spec(cf_type: &str, custom: &str) -> Spec {
    match cf_type {
        "2" => Spec {
            key: None,
            bare_win_shift: true,
        },
        "3" => Spec {
            key: parse_combo("win+escape"),
            bare_win_shift: false,
        },
        "4" => Spec {
            key: parse_combo(custom),
            bare_win_shift: false,
        },
        _ => Spec {
            key: None,
            bare_win_shift: false,
        },
    }
}

/// 主线程在启动和配置变化时调用。
pub fn apply(cf_type: &str, custom: &str) {
    let spec = build_spec(cf_type, custom);
    let bare = spec.bare_win_shift;
    if let Ok(mut g) = spec_cell().lock() {
        if *g == spec {
            return;
        }
        *g = spec;
    }
    GEN.fetch_add(1, Ordering::SeqCst);
    let was = BARE_ON.swap(bare, Ordering::SeqCst);
    if was != bare {
        crate::bare_hotkey::set_enabled(bare);
    }
    if STARTED.get().is_none() {
        start_thread();
    }
    crate::logging::info("hotkey", format!("hotkey: 触发方式已更新 cf_type={cf_type}"));
}

fn start_thread() {
    if STARTED.set(()).is_err() {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("tidydesk-hotkey".into())
        .spawn(move || unsafe {
            let mut registered: Option<(HOT_KEY_MODIFIERS, u32)> = None;
            let mut last_gen = u64::MAX;
            let mut msg = MSG::default();
            loop {
                let cur_gen = GEN.load(Ordering::SeqCst);
                if cur_gen != last_gen {
                    last_gen = cur_gen;
                    if let Some((mods, vk)) = registered.take() {
                        let _ = UnregisterHotKey(None, 1);
                        let _ = (mods, vk);
                    }
                    let spec = spec_cell().lock().ok().map(|g| g.clone());
                    if let Some(Spec { key: Some((mods, vk)), .. }) = spec {
                        match RegisterHotKey(None, 1, mods, vk) {
                            Ok(()) => {
                                registered = Some((mods, vk));
                                crate::logging::info(
                                    "hotkey",
                                    format!("hotkey registered: mods={:#x} vk={vk:#x}", mods.0),
                                );
                            }
                            Err(e) => {
                                crate::logging::error(
                                    "hotkey",
                                    format!("RegisterHotKey 失败 mods={:#x} vk={vk:#x}: {e}", mods.0),
                                );
                            }
                        }
                    }
                }
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    if msg.message == WM_HOTKEY {
                        crate::events::push(crate::events::AppEvent::Toggle);
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
        });
}
