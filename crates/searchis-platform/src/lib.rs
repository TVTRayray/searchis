//! Searchis 的 KDE Plasma 6 Wayland 平台适配层（G2 / `wayland-platform`）。
//!
//! 每项能力都在自己的常驻线程或独立连接上运行，不接触 gpui 的事件循环：
//!
//! - [`paster`]：常驻 KWin `org_kde_kwin_fake_input` 设备，只发送固定 `Ctrl + V`。
//! - [`clipboard`]：`ext_data_control_v1` 剪贴板持有者，实现 core 的 `TextClipboard`/`FormatClipboard`。
//! - [`kglobalaccel`]：zbus 进程内调用 KGlobalAccel，注册、查询、更换全局快捷键并监听信号。
//! - [`tray`]：StatusNotifierItem 托盘（FR-TRAY-01）。
//! - [`ipc`]：Unix socket 单实例与命令转发。
//! - [`files`]、[`autostart`]：xdg-open / `.desktop` 启动与 XDG Autostart。
//! - [`capability`]：运行环境能力检测（FR-ONB-02）。
//!
//! 平台到应用的事件统一为 [`events::PlatformEvent`]，经 `async_channel` 交给 UI 线程。
//!
//! 已在原型中证实并必须保留的约束见 `docs/gpui-migration/01-spike-report.md`
//! “实现约束”：常驻注入设备、非按键预热、`.desktop` 授权 fake_input、
//! 剪贴板独立连接，以及验收时隔离 `XDG_CONFIG_HOME`。
//!
//! 隐私：本 crate 不记录、不打印剪贴板内容、片段正文、查询词或文件名；
//! 错误信息只包含能力名称、MIME 类型与错误类别。

pub mod autostart;
pub mod capability;
pub mod clipboard;
pub mod events;
pub mod files;
pub mod ipc;
pub mod kglobalaccel;
pub mod paster;
pub mod tray;
mod wayland;

pub use events::{event_channel, AppCommand, CommandSource, EventSender, PlatformEvent};
