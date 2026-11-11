//! StatusNotifierItem 托盘（PRD FR-TRAY-01、E-20），基于 `ksni`。
//!
//! - 左键激活 → [`AppCommand::ShowManager`]。
//! - 菜单：显示检索窗口、显示管理窗口、新建片段、设置、关于、退出；
//!   每项只投递应用命令，由 UI 线程复用应用内同一入口执行。
//! - StatusNotifierWatcher 不存在时不阻止启动（`assume_sni_available`）；
//!   Watcher 出现或重启后 ksni 以同一 D-Bus 名重新注册，Plasma 按名称去重，不产生重复图标。
//! - 会话总线不可用时返回错误，调用方继续运行（托盘只是入口之一）。

use ksni::{
    blocking::{Handle, TrayMethods},
    menu::{MenuItem, StandardItem},
    Category, ToolTip,
};

use crate::events::{emit, AppCommand, CommandSource, EventSender, PlatformEvent};

/// 托盘菜单（标签、命令），顺序即显示顺序；`None` 表示分隔线。
pub const MENU: [Option<(&str, AppCommand)>; 8] = [
    Some(("显示检索窗口", AppCommand::ShowSearch)),
    Some(("显示管理窗口", AppCommand::ShowManager)),
    None,
    Some(("新建片段", AppCommand::NewSnippet)),
    Some(("设置", AppCommand::Settings)),
    Some(("关于 Searchis", AppCommand::About)),
    None,
    Some(("退出", AppCommand::Quit)),
];

struct SearchisTray {
    events: EventSender,
    icon_name: String,
}

impl SearchisTray {
    fn send(&self, command: AppCommand) {
        let event = PlatformEvent::Command {
            command,
            source: CommandSource::Tray,
            // Plasma 在激活/菜单事件时提供 XDG activation token，交给 UI 激活窗口。
            activation_token: ksni::current_xdg_activation_token(),
        };
        emit(&self.events, event);
    }
}

impl ksni::Tray for SearchisTray {
    fn id(&self) -> String {
        "searchis".into()
    }

    fn title(&self) -> String {
        "Searchis".into()
    }

    fn category(&self) -> Category {
        Category::ApplicationStatus
    }

    fn icon_name(&self) -> String {
        self.icon_name.clone()
    }

    fn tool_tip(&self) -> ToolTip {
        ToolTip {
            title: "Searchis".into(),
            ..Default::default()
        }
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        self.send(AppCommand::ShowManager);
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        MENU.iter()
            .map(|entry| match entry {
                None => MenuItem::Separator,
                Some((label, command)) => {
                    let command = *command;
                    StandardItem {
                        label: (*label).into(),
                        activate: Box::new(move |tray: &mut Self| tray.send(command)),
                        ..Default::default()
                    }
                    .into()
                }
            })
            .collect()
    }

    fn watcher_offline(&self, _reason: ksni::OfflineReason) -> bool {
        // 保持服务运行，等待 Watcher 出现后重新注册（E-20）。
        true
    }
}

/// 运行中的托盘服务。drop 或 [`Tray::shutdown`] 时注销图标。
pub struct Tray {
    handle: Handle<SearchisTray>,
}

/// 托盘无法启动（通常是会话总线不可用）。不影响应用其他入口。
#[derive(Debug)]
pub struct TrayUnavailable;

impl Tray {
    /// 注册托盘图标。`icon_name` 为图标主题名（如 `searchis`）。
    pub fn spawn(events: EventSender, icon_name: &str) -> Result<Self, TrayUnavailable> {
        let tray = SearchisTray {
            events,
            icon_name: icon_name.to_owned(),
        };
        let handle = tray
            .assume_sni_available(true)
            .spawn()
            .map_err(|_| TrayUnavailable)?;
        Ok(Self { handle })
    }

    pub fn is_running(&self) -> bool {
        !self.handle.is_closed()
    }

    pub fn shutdown(self) {
        self.handle.shutdown().wait();
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        if !self.handle.is_closed() {
            self.handle.shutdown().wait();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_contains_fr_tray_01_items_in_order() {
        let commands: Vec<AppCommand> = MENU.iter().flatten().map(|(_, c)| *c).collect();
        assert_eq!(
            commands,
            vec![
                AppCommand::ShowSearch,
                AppCommand::ShowManager,
                AppCommand::NewSnippet,
                AppCommand::Settings,
                AppCommand::About,
                AppCommand::Quit,
            ]
        );
    }

    #[test]
    fn menu_items_and_left_click_send_commands() {
        let (tx, rx) = crate::events::event_channel();
        let mut tray = SearchisTray {
            events: tx,
            icon_name: "searchis".into(),
        };
        ksni::Tray::activate(&mut tray, 0, 0);
        assert!(matches!(
            rx.try_recv().unwrap(),
            PlatformEvent::Command {
                command: AppCommand::ShowManager,
                source: CommandSource::Tray,
                ..
            }
        ));
        let items = ksni::Tray::menu(&tray);
        assert_eq!(items.len(), MENU.len());
        for item in &items {
            if let MenuItem::Standard(standard) = item {
                (standard.activate)(&mut tray);
            }
        }
        let sent: Vec<AppCommand> = std::iter::from_fn(|| rx.try_recv().ok())
            .map(|e| match e {
                PlatformEvent::Command { command, .. } => command,
            })
            .collect();
        let expected: Vec<AppCommand> = MENU.iter().flatten().map(|(_, c)| *c).collect();
        assert_eq!(sent, expected);
    }
}
