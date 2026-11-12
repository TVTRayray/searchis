//! 业务层访问平台能力的端口。生产实现由平台适配层提供，测试注入替身。
//! 所有端口都要求 `Send + Sync`：服务层会从多个线程（命令线程、信号线程）调用。

use std::path::Path;

use crate::{desktop::DesktopEntry, error::AppError};

/// 纯文本剪贴板写入口（原 `ClipboardWriter`）。
///
/// 失败应返回错误码 `CLIPBOARD_WRITE_FAILED`。
pub trait TextClipboard: Send + Sync {
    fn write_text(&self, text: String) -> Result<(), AppError>;
}

/// 带格式复制使用的剪贴板写入口。
///
/// 失败应返回错误码 `FORMAT_COPY_FAILED`。
pub trait FormatClipboard: Send + Sync {
    /// 原子替换剪贴板内容为 `formats`（格式名 → 字节）。确认成为所有者后才返回成功。
    fn set_formats(&self, formats: Vec<(String, Vec<u8>)>) -> Result<(), AppError>;
}

/// 不透明的窗口句柄（迁移期仅 X11 适配使用）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WindowHandle(pub u64);

/// 窗口焦点与键盘注入（迁移期保留，供 Tauri/X11 适配）。
///
/// 失败应返回 `X11_AUTOMATION_UNAVAILABLE` 等 PRD 定义的错误码。
pub trait WindowManager: Send + Sync {
    /// 获取当前输入焦点窗口。
    fn get_active_window(&self) -> Result<Option<WindowHandle>, AppError>;
    /// 激活（raise + focus）指定窗口。
    fn activate_window(&self, handle: WindowHandle) -> Result<(), AppError>;
    /// 向指定窗口发送一次固定的 Ctrl+V 键盘事件序列。
    fn inject_ctrl_v(&self, handle: WindowHandle) -> Result<(), AppError>;
    /// 检测键盘注入能力是否可用。
    fn injection_available(&self) -> bool;
}

/// 用系统默认或指定应用打开文件。所有外部程序必须以参数数组启动，不经 shell。
///
/// 失败应返回错误码 `TEMPLATE_OPEN_FAILED`。
pub trait FileOpener: Send + Sync {
    /// 用系统默认应用打开文件或目录（`xdg-open`）。
    fn open(&self, path: &Path) -> Result<(), AppError>;
    /// 判定文件的 MIME 类型；平台查询失败时按扩展名回退。
    fn mime_of(&self, path: &Path) -> String;
    /// 用指定的 `.desktop` 应用打开文件。
    fn launch_desktop(&self, entry: &DesktopEntry, path: &Path) -> Result<(), AppError>;
}

/// 自动粘贴注入端口（v0.5，PRD FR-PCK-03 / D-21）：只发送固定 `Ctrl + V`，不指定目标窗口——
/// 检索窗口关闭后焦点由合成器交还给呼出前的应用。
///
/// 失败应返回错误码 `X11_AUTOMATION_UNAVAILABLE`；调用方必须退化为仅复制。
pub trait PasteInjector: Send + Sync {
    /// 实测注入能力当前是否可用（协议存在且设备可用）；不可用时返回原因。
    fn check_available(&self) -> Result<(), AppError>;
    /// 向当前焦点发送一次固定的 `Ctrl + V`。
    fn inject_ctrl_v(&self) -> Result<(), AppError>;
}
