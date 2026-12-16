//! 跨线程事件队列：托盘线程 / 热键线程 / 角落轮询把事件推到这里，
//! gpui 主线程里的定时任务统一消费，避免跨线程碰 UI。

use std::sync::{Mutex, OnceLock};

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppEvent {
    /// 呼出 / 收起切换
    Toggle,
    /// 只呼出（不动正在显示的面板）
    Show,
    /// 只收起
    Hide,
    /// 呼出并打开设置面板
    OpenSettings,
    /// 退出程序
    Quit,
    /// 重新扫描当前目录
    Refresh,
}

static QUEUE: OnceLock<Mutex<Vec<AppEvent>>> = OnceLock::new();

fn queue() -> &'static Mutex<Vec<AppEvent>> {
    QUEUE.get_or_init(|| Mutex::new(Vec::new()))
}

pub fn push(event: AppEvent) {
    if let Ok(mut q) = queue().lock() {
        q.push(event);
    }
}

pub fn drain() -> Vec<AppEvent> {
    match queue().lock() {
        Ok(mut q) => std::mem::take(&mut *q),
        Err(_) => Vec::new(),
    }
}
