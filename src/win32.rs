//! Windows 原生 API 封装：COM 快捷方式、Shell 打开/定位、窗口控制、光标/屏幕、
//! 单实例互斥体、回收站、系统剪贴板文件列表与开机自启。

use std::iter::once;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows::core::{Interface, PCWSTR};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
    IPersistFile, STGM_READ,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellExecuteW, ShellLink};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN, SW_SHOWNORMAL,
};

pub const PANEL_TITLE: &str = "TidyDesk_Main";
pub const MUTEX_NAME: &str = "TidyDesk_SingleInstance_Mutex";

fn to_wide(s: &str) -> Vec<u16> {
    std::ffi::OsStr::new(s).encode_wide().chain(once(0)).collect()
}

fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

fn ensure_com() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
}

/// 解析 .lnk 指向的真实路径；失败返回 None
pub fn resolve_lnk(path: &str) -> Option<String> {
    if !path.to_lowercase().ends_with(".lnk") {
        return None;
    }
    ensure_com();
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let persist: IPersistFile = link.cast::<IPersistFile>().ok()?;
        let wide = to_wide(path);
        persist.Load(PCWSTR(wide.as_ptr()), STGM_READ).ok()?;
        let mut buf = [0u16; 1024];
        link.GetPath(&mut buf, std::ptr::null_mut(), 0).ok()?;
        let s = from_wide(&buf);
        if s.is_empty() {
            None
        } else {
            Some(s)
        }
    }
}

/// 后台线程弹原生对话框时把主窗口 HWND 交给 rfd 作为 owner（保证置顶面板之上显示）
pub struct DialogParent(pub isize);

impl raw_window_handle::HasWindowHandle for DialogParent {
    fn window_handle(
        &self,
    ) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        use raw_window_handle::{HandleError, RawWindowHandle, Win32WindowHandle, WindowHandle};
        let hwnd = std::num::NonZeroIsize::new(self.0).ok_or(HandleError::Unavailable)?;
        Ok(unsafe {
            WindowHandle::borrow_raw(RawWindowHandle::Win32(Win32WindowHandle::new(hwnd)))
        })
    }
}

impl raw_window_handle::HasDisplayHandle for DialogParent {
    fn display_handle(
        &self,
    ) -> Result<raw_window_handle::DisplayHandle<'_>, raw_window_handle::HandleError> {
        use raw_window_handle::{DisplayHandle, RawDisplayHandle, WindowsDisplayHandle};
        Ok(unsafe {
            DisplayHandle::borrow_raw(RawDisplayHandle::Windows(WindowsDisplayHandle::new()))
        })
    }
}

/// 在后台线程执行 shell 打开，避免 ShellExecuteW 卡住/泵消息导致 GPUI 输入处理期间重入
fn spawn_shell_execute(exe: String, args: String) {
    std::thread::spawn(move || {
        use windows::Win32::System::Com::{
            CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
        };
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        }
        let wide_exe = to_wide(&exe);
        let wide_args = if args.is_empty() { None } else { Some(to_wide(&args)) };
        unsafe {
            ShellExecuteW(
                None,
                PCWSTR::null(),
                PCWSTR(wide_exe.as_ptr()),
                wide_args
                    .as_ref()
                    .map(|a| PCWSTR(a.as_ptr()))
                    .unwrap_or(PCWSTR::null()),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );
            CoUninitialize();
        }
    });
}

/// 用系统默认方式打开文件（后台线程执行，不阻塞主界面/不触发消息循环重入）
pub fn shell_open(path: &str) {
    spawn_shell_execute(path.to_string(), String::new());
}

/// 在资源管理器中定位文件
pub fn shell_show_in_explorer(path: &str) {
    spawn_shell_execute("explorer".to_string(), format!("/select,\"{}\"", path));
}

/// 弹出系统颜色选择对话框（替代原版 `<input type="color">`）
pub fn choose_color(initial: (u8, u8, u8), owner: Option<isize>) -> Option<(u8, u8, u8)> {
    use windows::Win32::Foundation::COLORREF;
    use windows::Win32::UI::Controls::Dialogs::{
        ChooseColorW, CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW,
    };
    let mut custom: [COLORREF; 16] = [COLORREF(0); 16];
    let init = COLORREF(
        ((initial.2 as u32) << 16) | ((initial.1 as u32) << 8) | (initial.0 as u32),
    );
    let mut cc = CHOOSECOLORW {
        lStructSize: std::mem::size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: HWND(owner.unwrap_or(0) as *mut std::ffi::c_void),
        rgbResult: init,
        lpCustColors: custom.as_mut_ptr(),
        Flags: CC_FULLOPEN | CC_RGBINIT,
        ..Default::default()
    };
    let ok = unsafe { ChooseColorW(&mut cc).as_bool() };
    if !ok {
        return None;
    }
    let v = cc.rgbResult.0;
    Some(((v & 0xFF) as u8, ((v >> 8) & 0xFF) as u8, ((v >> 16) & 0xFF) as u8))
}

/// 用资源管理器打开系统文件夹（此电脑 / 控制面板 / 回收站）
pub fn open_sys_folder(clsid: &str) {
    spawn_shell_execute("explorer.exe".to_string(), clsid.to_string());
}

/// 主显示器缩放百分比（如 175）
pub fn screen_scale_percent() -> i32 {
    use windows::Win32::UI::HiDpi::GetDpiForSystem;
    unsafe {
        let dpi = GetDpiForSystem();
        ((dpi as f64) * 100.0 / 96.0).round() as i32
    }
}

/// 主显示器逻辑缩放系数（96 DPI = 1.0）
pub fn screen_scale_factor() -> f32 {
    screen_scale_percent() as f32 / 100.0
}

/// 单实例检测：命名互斥体
pub fn already_running() -> bool {
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::CreateMutexW;

    let name = to_wide(MUTEX_NAME);
    unsafe {
        let _handle = CreateMutexW(None, true, PCWSTR(name.as_ptr()));
        if _handle.is_err() {
            return false;
        }
        std::mem::forget(_handle);
        GetLastError() == ERROR_ALREADY_EXISTS
    }
}

/// 删除到回收站
pub fn move_to_recycle_bin(path: &str) -> bool {
    use windows::Win32::UI::Shell::{
        SHFileOperationW, SHFILEOPSTRUCTW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI,
        FOF_SILENT, FO_DELETE,
    };

    let mut from: Vec<u16> = std::ffi::OsStr::new(path).encode_wide().collect();
    from.push(0);
    from.push(0);

    unsafe {
        let mut op = SHFILEOPSTRUCTW {
            wFunc: FO_DELETE,
            pFrom: PCWSTR(from.as_ptr()),
            fFlags: (FOF_ALLOWUNDO.0 | FOF_NOCONFIRMATION.0 | FOF_SILENT.0 | FOF_NOERRORUI.0) as u16,
            ..Default::default()
        };
        SHFileOperationW(&mut op) == 0
    }
}

pub fn local_time_str() -> String {
    use windows::Win32::System::SystemInformation::GetLocalTime;
    let st = unsafe { GetLocalTime() };
    format!(
        "{:02}-{:02} {:02}:{:02}:{:02}.{:03}",
        st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond, st.wMilliseconds
    )
}

/// 面板头部完整时间：`2026年12月16日星期三 09:21:33`（对齐 easyDesktop）
pub fn clock_full_str() -> String {
    use windows::Win32::System::SystemInformation::GetLocalTime;
    let st = unsafe { GetLocalTime() };
    let wd = ["日", "一", "二", "三", "四", "五", "六"]
        .get(st.wDayOfWeek as usize)
        .copied()
        .unwrap_or("日");
    format!(
        "{}年{}月{}日星期{} {:02}:{:02}:{:02}",
        st.wYear, st.wMonth, st.wDay, wd, st.wHour, st.wMinute, st.wSecond
    )
}

pub fn file_timestamp_str() -> String {
    use windows::Win32::System::SystemInformation::GetLocalTime;
    let st = unsafe { GetLocalTime() };
    format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}",
        st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond
    )
}

/// 抢前台焦点
pub fn force_foreground(hwnd_raw: isize, gentle: bool) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        keybd_event, SetActiveWindow, SetFocus, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, SetForegroundWindow,
    };

    if hwnd_raw == 0 {
        return;
    }
    let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
    unsafe {
        if GetForegroundWindow() == hwnd {
            return;
        }
        if gentle {
            let _ = BringWindowToTop(hwnd);
            let _ = SetForegroundWindow(hwnd);
            return;
        }
        let cur = GetCurrentThreadId();
        let fg = GetForegroundWindow();
        let fg_tid = GetWindowThreadProcessId(fg, None);
        let target_tid = GetWindowThreadProcessId(hwnd, None);

        let a1 = fg_tid != 0 && fg_tid != cur && AttachThreadInput(cur, fg_tid, true).as_bool();
        let a2 =
            target_tid != 0 && target_tid != cur && AttachThreadInput(cur, target_tid, true).as_bool();

        let _ = BringWindowToTop(hwnd);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(hwnd));
        let _ = SetActiveWindow(hwnd);

        if a2 {
            let _ = AttachThreadInput(cur, target_tid, false);
        }
        if a1 {
            let _ = AttachThreadInput(cur, fg_tid, false);
        }

        if GetForegroundWindow() != hwnd {
            const VK_MENU: u8 = 0x12;
            keybd_event(VK_MENU, 0, KEYBD_EVENT_FLAGS(0), 0);
            let _ = SetForegroundWindow(hwnd);
            keybd_event(VK_MENU, 0, KEYEVENTF_KEYUP, 0);
        }
    }
}

/// 面板圆角（Win11 DWM 属性）
pub fn apply_round_corners(hwnd_raw: isize, _w: i32, _h: i32) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWINDOWATTRIBUTE};
    const ATTR_CORNER: i32 = 33;
    const CORNER_ROUND: i32 = 2;
    if hwnd_raw == 0 {
        return;
    }
    let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
    unsafe {
        let pref = CORNER_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWINDOWATTRIBUTE(ATTR_CORNER),
            &pref as *const i32 as *const std::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        );
    }
}

/// 前台窗口是否是「全屏程序」
pub fn foreground_is_fullscreen() -> bool {
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetClassNameW, GetForegroundWindow, GetWindowRect, GetWindowTextW, IsIconic, IsWindowVisible,
    };
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_invalid() {
            return false;
        }
        let mut buf = [0u16; 256];
        let n = GetWindowTextW(fg, &mut buf);
        if n > 0 && String::from_utf16_lossy(&buf[..n as usize]) == PANEL_TITLE {
            return false;
        }
        if !IsWindowVisible(fg).as_bool() || IsIconic(fg).as_bool() {
            return false;
        }
        let mut cbuf = [0u16; 128];
        let cn = GetClassNameW(fg, &mut cbuf);
        if cn > 0 {
            let cls = String::from_utf16_lossy(&cbuf[..cn as usize]);
            if matches!(
                cls.as_str(),
                "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Windows.UI.Core.CoreWindow"
            ) {
                return false;
            }
        }

        let mut wr = RECT::default();
        if GetWindowRect(fg, &mut wr).is_err() {
            return false;
        }
        let mon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(mon, &mut mi).as_bool() {
            return false;
        }
        let m = mi.rcMonitor;
        const TOL: i32 = 2;
        wr.left <= m.left + TOL
            && wr.top <= m.top + TOL
            && wr.right >= m.right - TOL
            && wr.bottom >= m.bottom - TOL
    }
}

pub fn foreground_title() -> String {
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowTextW};
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_invalid() {
            return String::new();
        }
        let mut buf = [0u16; 512];
        let n = GetWindowTextW(hwnd, &mut buf);
        if n <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..n as usize])
    }
}

pub fn is_self_foreground(title: &str) -> bool {
    foreground_title() == title
}

pub fn cursor_pos() -> (i32, i32) {
    let mut p = POINT::default();
    unsafe {
        if GetCursorPos(&mut p).is_ok() {
            (p.x, p.y)
        } else {
            (-1, -1)
        }
    }
}

pub fn screen_size() -> (i32, i32) {
    unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
}

/// 系统是否启用窗口/界面动画（“在 Windows 中显示动画”）；关闭时表示用户要求减少动效
pub fn animations_enabled() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    };
    let mut value: i32 = 1;
    unsafe {
        if SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(&mut value as *mut i32 as *mut std::ffi::c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS::default(),
        )
        .is_err()
        {
            return true;
        }
    }
    value != 0
}

/// 系统设置中每个滚轮刻度对应的滚动行数（GPUI 的滚轮事件增量已按该值换算为行）。
/// 默认 3；整屏滚动或读取失败时回退 3。
pub fn wheel_scroll_lines() -> f32 {
    use windows::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETWHEELSCROLLLINES, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    };
    let mut value: u32 = 3;
    unsafe {
        if SystemParametersInfoW(
            SPI_GETWHEELSCROLLLINES,
            0,
            Some(&mut value as *mut u32 as *mut std::ffi::c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS::default(),
        )
        .is_err()
        {
            return 3.0;
        }
    }
    if value == 0 || value == u32::MAX {
        3.0
    } else {
        value.min(20) as f32
    }
}

pub fn is_hidden(path: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
    path.metadata()
        .map(|m| m.file_attributes() & FILE_ATTRIBUTE_HIDDEN != 0)
        .unwrap_or(false)
}

// ===== 窗口控制（gpui 之外用 Win32 直接操作面板 HWND） =====

pub fn find_window_by_title(title: &str) -> Option<isize> {
    use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
    let wide = to_wide(title);
    unsafe {
        match FindWindowW(PCWSTR::null(), PCWSTR(wide.as_ptr())) {
            Ok(h) if !h.is_invalid() => Some(h.0 as isize),
            _ => None,
        }
    }
}

/// 显示窗口但不抢焦点（SW_SHOWNOACTIVATE）；从完全隐藏状态恢复必须调用。
pub fn show_window_no_activate(hwnd_raw: isize) {
    use windows::Win32::UI::WindowsAndMessaging::{ShowWindowAsync, SW_SHOWNOACTIVATE};
    if hwnd_raw > 0 {
        unsafe {
            let _ = ShowWindowAsync(HWND(hwnd_raw as *mut std::ffi::c_void), SW_SHOWNOACTIVATE);
        }
    }
}

pub fn hide_window(hwnd_raw: isize) {
    use windows::Win32::UI::WindowsAndMessaging::{ShowWindowAsync, SW_HIDE};
    if hwnd_raw > 0 {
        unsafe {
            let _ = ShowWindowAsync(HWND(hwnd_raw as *mut std::ffi::c_void), SW_HIDE);
        }
    }
}

/// GPUI 创建的窗口带有不可见的系统边框：外框尺寸 ≠ 客户区尺寸。
/// 计算客户区相对窗口外框的四边内缩量 (left, top, right, bottom)。
fn client_insets(hwnd: HWND) -> (i32, i32, i32, i32) {
    use windows::Win32::Graphics::Gdi::ClientToScreen;
    use windows::Win32::UI::WindowsAndMessaging::{GetClientRect, GetWindowRect};
    unsafe {
        let mut wr = RECT::default();
        let mut cr = RECT::default();
        if GetWindowRect(hwnd, &mut wr).is_ok() && GetClientRect(hwnd, &mut cr).is_ok() {
            let mut pt = POINT { x: 0, y: 0 };
            let _ = ClientToScreen(hwnd, &mut pt as *mut POINT);
            return (
                pt.x - wr.left,
                pt.y - wr.top,
                wr.right - (pt.x + cr.right),
                wr.bottom - (pt.y + cr.bottom),
            );
        }
    }
    (0, 0, 0, 0)
}

/// 仅移动窗口（不改尺寸、不激活、不改 Z 序），滑入/滑出动画每帧调用。
/// x/y 为目标客户区左上角的屏幕物理坐标，内部换算成窗口外框坐标。
pub fn move_window(hwnd_raw: isize, x: i32, y: i32) {
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, SWP_NOACTIVATE, SWP_NOREDRAW, SWP_NOSIZE, SWP_NOZORDER,
    };
    if hwnd_raw > 0 {
        let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
        let (il, it, _, _) = client_insets(hwnd);
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                None,
                x - il,
                y - it,
                0,
                0,
                // 只移动不重绘：避免滑入/滑出时每 6ms 触发一次全量 WM_PAINT
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOREDRAW,
            );
        }
    }
}

/// 同时设置位置与尺寸（期望的客户区矩形，物理像素），不激活、不改 Z 序。
pub fn set_window_rect(hwnd_raw: isize, x: i32, y: i32, w: i32, h: i32) {
    set_window_rect_impl(hwnd_raw, x, y, w, h, false);
}

fn set_window_rect_impl(hwnd_raw: isize, x: i32, y: i32, w: i32, h: i32, async_pos: bool) {
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOZORDER,
    };
    if hwnd_raw > 0 {
        let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
        let (il, it, ir, ib) = client_insets(hwnd);
        let mut flags = SWP_NOZORDER | SWP_NOACTIVATE;
        if async_pos {
            flags |= SWP_ASYNCWINDOWPOS;
        }
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                None,
                x - il,
                y - it,
                w + il + ir,
                h + it + ib,
                flags,
            );
        }
    }
}

struct RectCmd {
    hwnd: isize,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

/// 异步投递窗口矩形变更（独立工作线程 + SWP_ASYNCWINDOWPOS）。
/// 避免在 GPUI update 内同步 SetWindowPos 触发重入 WM_SIZE，导致 resize 回调嵌套失败、视口尺寸不更新。
pub fn post_window_rect(hwnd_raw: isize, x: i32, y: i32, w: i32, h: i32) {
    use std::sync::mpsc;
    use std::sync::OnceLock;
    static TX: OnceLock<mpsc::Sender<RectCmd>> = OnceLock::new();
    if hwnd_raw <= 0 {
        return;
    }
    let tx = TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<RectCmd>();
        std::thread::spawn(move || {
            while let Ok(cmd) = rx.recv() {
                set_window_rect_impl(cmd.hwnd, cmd.x, cmd.y, cmd.w, cmd.h, true);
            }
        });
        tx
    });
    let _ = tx.send(RectCmd { hwnd: hwnd_raw, x, y, w, h });
}

/// 当前窗口客户区的屏幕物理矩形 (x, y, w, h)
pub fn client_rect(hwnd_raw: isize) -> Option<(i32, i32, i32, i32)> {
    use windows::Win32::Graphics::Gdi::ClientToScreen;
    use windows::Win32::UI::WindowsAndMessaging::GetClientRect;
    if hwnd_raw <= 0 {
        return None;
    }
    let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
    unsafe {
        let mut cr = RECT::default();
        GetClientRect(hwnd, &mut cr).ok()?;
        let mut pt = POINT { x: 0, y: 0 };
        let _ = ClientToScreen(hwnd, &mut pt as *mut POINT);
        Some((pt.x, pt.y, cr.right - cr.left, cr.bottom - cr.top))
    }
}

/// 左键当前是否按下（用于拖拽调整窗口尺寸时在 tick 里轮询）
pub fn left_button_down() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
    unsafe { (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0 }
}

/// 为面板窗口设置内嵌图标（任务栏/Alt+Tab 大图标与小图标），只执行一次。
pub fn apply_window_icon(hwnd_raw: isize) {
    use std::sync::atomic::{AtomicBool, Ordering};
    use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, LoadImageW, SendMessageW, SetClassLongPtrW, GCLP_HICON, GCLP_HICONSM,
        ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_DEFAULTCOLOR, SM_CXICON, SM_CXSMICON, SM_CYICON,
        SM_CYSMICON, WM_SETICON,
    };
    static APPLIED: AtomicBool = AtomicBool::new(false);
    if hwnd_raw <= 0 || APPLIED.load(Ordering::Relaxed) {
        return;
    }
    unsafe {
        let Ok(hinst) = GetModuleHandleW(None) else { return };
        let hinst = HINSTANCE(hinst.0);
        let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
        let res = PCWSTR(1 as *const u16);
        let mut applied = false;
        if let Ok(h) = LoadImageW(
            Some(hinst),
            res,
            IMAGE_ICON,
            GetSystemMetrics(SM_CXICON),
            GetSystemMetrics(SM_CYICON),
            LR_DEFAULTCOLOR,
        ) {
            if !h.0.is_null() {
                let _ = SendMessageW(
                    hwnd,
                    WM_SETICON,
                    Some(WPARAM(ICON_BIG as usize)),
                    Some(LPARAM(h.0 as isize)),
                );
                let _ = SetClassLongPtrW(hwnd, GCLP_HICON, h.0 as isize);
                applied = true;
            }
        }
        if let Ok(h) = LoadImageW(
            Some(hinst),
            res,
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            LR_DEFAULTCOLOR,
        ) {
            if !h.0.is_null() {
                let _ = SendMessageW(
                    hwnd,
                    WM_SETICON,
                    Some(WPARAM(ICON_SMALL as usize)),
                    Some(LPARAM(h.0 as isize)),
                );
                let _ = SetClassLongPtrW(hwnd, GCLP_HICONSM, h.0 as isize);
                applied = true;
            }
        }
        if applied {
            APPLIED.store(true, Ordering::Relaxed);
        }
    }
}

/// 强制置顶（WS_EX_TOPMOST 已在创建时带上，这里兜底）。
pub fn set_topmost(hwnd_raw: isize) {
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    };
    if hwnd_raw > 0 {
        unsafe {
            let _ = SetWindowPos(
                HWND(hwnd_raw as *mut std::ffi::c_void),
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
}

/// 开机自启：写/删 HKCU Run 项 `TidyDesk`
pub fn set_autostart(enabled: bool) -> bool {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const RUN_KEY: &str = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const APPROVED_KEY: &str =
        "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run";
    let run_reg = |args: &[&str]| -> bool {
        std::process::Command::new("reg")
            .args(args)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    };
    if enabled {
        let exe = match std::env::current_exe() {
            Ok(p) => p,
            Err(_) => return false,
        };
        let exe_str = exe.to_string_lossy().to_string();
        let ok = run_reg(&[
            "add",
            RUN_KEY,
            "/v",
            "TidyDesk",
            "/t",
            "REG_SZ",
            "/d",
            &format!("\"{}\"", exe_str),
            "/f",
        ]);
        if !ok {
            return false;
        }
        // 清除任务管理器“启动”页可能残留的禁用标记，确保系统开机时真正启动
        let _ = run_reg(&["delete", APPROVED_KEY, "/v", "TidyDesk", "/f"]);
        true
    } else {
        let run = run_reg(&["delete", RUN_KEY, "/v", "TidyDesk", "/f"]);
        let _ = run_reg(&["delete", APPROVED_KEY, "/v", "TidyDesk", "/f"]);
        run
    }
}

// ===== 系统剪贴板（CF_HDROP 文件列表） =====
// 使用 windows 0.61 的 Win32_System_DataExchange / Win32_System_Memory / Win32_UI_Shell。

/// 把文件路径列表写入系统剪贴板（资源管理器可粘贴）。
pub fn set_clipboard_files(paths: &[String]) -> bool {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows::Win32::System::Memory::{
        GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE,
    };
    use windows::Win32::System::Ole::CF_HDROP;

    if paths.is_empty() {
        return false;
    }
    let mut wide: Vec<u16> = Vec::new();
    for p in paths {
        wide.extend(p.encode_utf16());
        wide.push(0);
    }
    wide.push(0);
    let bytes = wide.len() * 2;
    // DROPFILES: pFiles(4) + pt(8) + fNC(4) + fWide(4) = 20 字节
    let total = 20 + bytes;
    unsafe {
        if OpenClipboard(None).is_err() {
            return false;
        }
        let _ = EmptyClipboard();
        let Ok(mem) = GlobalAlloc(GMEM_MOVEABLE, total) else {
            let _ = CloseClipboard();
            return false;
        };
        let ptr = GlobalLock(mem) as *mut u8;
        if ptr.is_null() {
            let _ = CloseClipboard();
            return false;
        }
        std::ptr::write_bytes(ptr, 0, total);
        // pFiles
        (ptr as *mut u32).write(20);
        // fWide = 1（偏移 16）
        (ptr.add(16) as *mut i32).write(1);
        std::ptr::copy_nonoverlapping(wide.as_ptr() as *const u8, ptr.add(20), bytes);
        let _ = GlobalUnlock(mem);
        let _ = SetClipboardData(CF_HDROP.0 as u32, Some(HANDLE(mem.0)));
        let _ = CloseClipboard();
        true
    }
}

/// 读取系统剪贴板里的文件列表（CF_HDROP）。
pub fn get_clipboard_files() -> Vec<String> {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::DataExchange::{
        CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    };
    use windows::Win32::System::Ole::CF_HDROP;
    use windows::Win32::UI::Shell::DragQueryFileW;

    let mut out = Vec::new();
    unsafe {
        if IsClipboardFormatAvailable(CF_HDROP.0 as u32).is_err() {
            return out;
        }
        if OpenClipboard(None).is_err() {
            return out;
        }
        if let Ok(h) = GetClipboardData(CF_HDROP.0 as u32) {
            let hdrop = windows::Win32::UI::Shell::HDROP(h.0);
            let count = DragQueryFileW(hdrop, u32::MAX, None);
            for i in 0..count {
                let len = DragQueryFileW(hdrop, i, None) as usize;
                if len == 0 {
                    continue;
                }
                let mut buf = vec![0u16; len + 1];
                let n = DragQueryFileW(hdrop, i, Some(&mut buf));
                if n > 0 {
                    out.push(from_wide(&buf[..n as usize]));
                }
            }
        }
        let _ = CloseClipboard();
    }
    let _ = HANDLE::default();
    out
}
