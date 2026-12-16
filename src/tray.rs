//! 系统托盘：原始 Win32 Shell_NotifyIconW 实现（不依赖 tauri / tray-icon）。
//!
//! 后台线程拥有隐藏窗口与消息循环；左键单击推送 Toggle 事件，
//! 右键弹出菜单：呼出/收起面板、设置、退出 TidyDesk。

use std::sync::OnceLock;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DispatchMessageW,
    GetCursorPos, GetMessageW, GetSystemMetrics, LoadIconW, LoadImageW, PostMessageW,
    PostQuitMessage, RegisterClassW, SetForegroundWindow, TrackPopupMenu, TranslateMessage,
    HICON, IDI_APPLICATION, IMAGE_ICON, LR_DEFAULTCOLOR, MF_STRING, MSG, SM_CXSMICON,
    SM_CYSMICON, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RIGHTBUTTON, WM_APP, WM_COMMAND, WM_DESTROY,
    WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WNDCLASSW, WS_OVERLAPPED,
};

const TRAY_ID: u32 = 1;
const TRAY_CALLBACK_MSG: u32 = WM_APP + 1;
const CMD_TOGGLE: usize = 1;
const CMD_SETTINGS: usize = 2;
const CMD_QUIT: usize = 3;

static STARTED: OnceLock<()> = OnceLock::new();

fn wide_buf(s: &str, dst: &mut [u16]) {
    dst.fill(0);
    for (i, ch) in s.encode_utf16().take(dst.len().saturating_sub(1)).enumerate() {
        dst[i] = ch;
    }
}

unsafe extern "system" fn tray_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        TRAY_CALLBACK_MSG => {
            let ev = (lparam.0 & 0xFFFF) as u32;
            if ev == WM_LBUTTONUP {
                crate::events::push(crate::events::AppEvent::Toggle);
            } else if ev == WM_RBUTTONUP {
                show_menu(hwnd);
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as usize;
            match id {
                CMD_TOGGLE => crate::events::push(crate::events::AppEvent::Toggle),
                CMD_SETTINGS => crate::events::push(crate::events::AppEvent::OpenSettings),
                CMD_QUIT => crate::events::push(crate::events::AppEvent::Quit),
                _ => {}
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            remove_icon(hwnd);
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn show_menu(hwnd: HWND) {
    let Ok(menu) = CreatePopupMenu() else { return };
    let _ = AppendMenuW(menu, MF_STRING, CMD_TOGGLE, w!("呼出/收起面板"));
    let _ = AppendMenuW(menu, MF_STRING, CMD_SETTINGS, w!("设置"));
    let _ = AppendMenuW(menu, MF_STRING, CMD_QUIT, w!("退出 TidyDesk"));
    let mut pt = windows::Win32::Foundation::POINT::default();
    let _ = GetCursorPos(&mut pt);
    let _ = SetForegroundWindow(hwnd);
    let _ = TrackPopupMenu(
        menu,
        TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON,
        pt.x,
        pt.y,
        None,
        hwnd,
        None,
    );
    let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
    let _ = DestroyMenu(menu);
}

/// 加载内嵌图标资源（icon.rc 中资源 ID 1）；失败时退回系统默认应用图标
unsafe fn app_icon() -> HICON {
    if let Ok(hinst) = GetModuleHandleW(None) {
        let cx = GetSystemMetrics(SM_CXSMICON);
        let cy = GetSystemMetrics(SM_CYSMICON);
        if let Ok(h) = LoadImageW(
            Some(HINSTANCE(hinst.0)),
            PCWSTR(1 as *const u16),
            IMAGE_ICON,
            cx,
            cy,
            LR_DEFAULTCOLOR,
        ) {
            if !h.0.is_null() {
                return HICON(h.0);
            }
        }
    }
    LoadIconW(None, IDI_APPLICATION).unwrap_or(HICON::default())
}

unsafe fn notify_data(hwnd: HWND, tip: &str) -> NOTIFYICONDATAW {
    let mut nid = NOTIFYICONDATAW::default();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = TRAY_ID;
    nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    nid.uCallbackMessage = TRAY_CALLBACK_MSG;
    nid.hIcon = app_icon();
    wide_buf(tip, &mut nid.szTip);
    nid
}

unsafe fn remove_icon(hwnd: HWND) {
    let nid = notify_data(hwnd, "");
    let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
}

fn spawn_tray_thread(tooltip: String) {
    let spawned = std::thread::Builder::new()
        .name("tidydesk-tray".into())
        .spawn(move || unsafe {
            let Ok(hinst) = GetModuleHandleW(None) else {
                crate::logging::error("tray", "取模块句柄失败，托盘不可用");
                return;
            };
            let hinst = HINSTANCE(hinst.0);
            let class = w!("TidyDeskTrayClass");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(tray_wndproc),
                hInstance: hinst,
                lpszClassName: class,
                ..Default::default()
            };
            RegisterClassW(&wc);
            let hwnd = match CreateWindowExW(
                windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE(0),
                class,
                w!("TidyDeskTray"),
                WS_OVERLAPPED,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(hinst),
                None,
            ) {
                Ok(h) => h,
                Err(e) => {
                    crate::logging::error("tray", format!("托盘窗口创建失败: {e}"));
                    return;
                }
            };
            let nid = notify_data(hwnd, &tooltip);
            if Shell_NotifyIconW(NIM_ADD, &nid).as_bool() {
                crate::logging::info("tray", format!("tray: 托盘图标已创建，tooltip={tooltip}"));
            } else {
                crate::logging::warn("tray", "Shell_NotifyIconW NIM_ADD 失败");
            }
            let mut msg = MSG::default();
            loop {
                let ret = GetMessageW(&mut msg, None, 0, 0);
                if ret.0 <= 0 {
                    break;
                }
                let _ = TranslateMessage(&msg);
                let _ = DispatchMessageW(&msg);
            }
        });
    if spawned.is_err() {
        crate::logging::error("tray", "托盘线程启动失败");
    }
}

pub fn start(tooltip: &str) {
    if STARTED.set(()).is_ok() {
        spawn_tray_thread(tooltip.to_string());
    }
}

/// 托盘提示文本：当前呼出方式
pub fn tooltip_for(cfg: &crate::config::Config) -> String {
    let hint = match cfg.cf_type.as_str() {
        "2" => "Win+Shift 呼出面板".to_string(),
        "3" => "Win+Esc 呼出面板".to_string(),
        "4" => {
            if cfg.cf_hotkey.trim().is_empty() {
                "热键呼出面板".to_string()
            } else {
                format!("{} 呼出面板", cfg.cf_hotkey)
            }
        }
        _ => {
            let pos = match cfg.out_pos.as_str() {
                "2" => "左上角",
                "3" => "正下方",
                "4" => "正上方",
                _ => "左下角",
            };
            format!("鼠标移到{pos}呼出面板")
        }
    };
    format!("TidyDesk —— {hint}")
}

#[allow(dead_code)]
pub fn dummy(_: &PCWSTR) {}
