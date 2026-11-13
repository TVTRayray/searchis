//! Searchis gpui-kit 应用：常驻进程外壳、主题、窗口生命周期与应用命令接线（G3 / `app-shell`）。
//!
//! - [`app`]：启动顺序、全局状态、命令通道（托盘 / IPC / 全局快捷键 / 窗口内入口共用）。
//! - [`theme`]：设计 token 映射、跟随系统、减少动态效果。
//! - [`style`]：纸张颗粒层、焦点光环、按钮层级等通用样式构件。
//! - [`windows`]：管理窗口（G5 / G6：片段库、编辑、设置、向导）与检索窗口（G4 / `quick-search`）。
//! - [`paste`]：平台注入设备与剪贴板到 core 端口的接线。

pub mod app;
pub mod assets;
pub mod cli;
pub mod command;
pub mod paste;
pub mod probe;
pub mod style;
pub mod theme;
pub mod windows;
