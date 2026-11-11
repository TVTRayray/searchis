//! 平台事件与应用命令（托盘、IPC、全局快捷键共用一套命令）。

/// 应用级命令。托盘菜单、单实例 IPC 与全局快捷键都转换为它，
/// 由 UI 线程按同一业务入口执行（FR-TRAY-01：不得维护第二套逻辑）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AppCommand {
    /// 切换检索窗口（全局快捷键、`searchis --toggle`）。
    ToggleSearch,
    /// 显示检索窗口（托盘菜单“显示检索窗口”）。
    ShowSearch,
    /// 显示或激活管理窗口（托盘左键、托盘菜单、无参数二次启动）。
    ShowManager,
    /// 打开管理窗口并新建文本片段。
    NewSnippet,
    /// 打开设置视图。
    Settings,
    /// 打开设置中的“关于”分节。
    About,
    /// 退出常驻进程。
    Quit,
}

impl AppCommand {
    pub const ALL: [AppCommand; 7] = [
        AppCommand::ToggleSearch,
        AppCommand::ShowSearch,
        AppCommand::ShowManager,
        AppCommand::NewSnippet,
        AppCommand::Settings,
        AppCommand::About,
        AppCommand::Quit,
    ];

    /// IPC 线协议中的命令名。
    pub fn wire_name(self) -> &'static str {
        match self {
            AppCommand::ToggleSearch => "toggle",
            AppCommand::ShowSearch => "show-search",
            AppCommand::ShowManager => "show-manager",
            AppCommand::NewSnippet => "new-snippet",
            AppCommand::Settings => "settings",
            AppCommand::About => "about",
            AppCommand::Quit => "quit",
        }
    }

    /// 解析 IPC 命令名；兼容 Tauri 版 socket 使用过的别名。
    pub fn from_wire(name: &str) -> Option<Self> {
        Some(match name {
            "toggle" | "search" | "open-search" => AppCommand::ToggleSearch,
            "show-search" => AppCommand::ShowSearch,
            "show-manager" | "manager" => AppCommand::ShowManager,
            "new-snippet" => AppCommand::NewSnippet,
            "settings" => AppCommand::Settings,
            "about" => AppCommand::About,
            "quit" => AppCommand::Quit,
            _ => return None,
        })
    }

    /// 解析命令行参数（`searchis --toggle` 等）；兼容 Tauri 版 `main.rs` 的写法。
    pub fn from_cli_flag(flag: &str) -> Option<Self> {
        Some(match flag {
            "--toggle" | "-s" | "--search" | "--toggle-search" | "search" | "open-search"
            | "toggle" => AppCommand::ToggleSearch,
            "--show-search" => AppCommand::ShowSearch,
            "--show-manager" | "--manager" | "manager" | "show" => AppCommand::ShowManager,
            "--new-snippet" => AppCommand::NewSnippet,
            "--settings" | "settings" => AppCommand::Settings,
            "--about" => AppCommand::About,
            "--quit" | "quit" => AppCommand::Quit,
            _ => return None,
        })
    }
}

/// 命令来源，供 UI 决定激活方式与诊断记录。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandSource {
    GlobalShortcut,
    Tray,
    Ipc,
}

/// 平台线程送往 UI 线程的事件。
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum PlatformEvent {
    Command {
        command: AppCommand,
        source: CommandSource,
        /// 托盘点击携带的 XDG activation token（若宿主提供），用于激活窗口。
        activation_token: Option<String>,
    },
}

impl PlatformEvent {
    pub fn command(command: AppCommand, source: CommandSource) -> Self {
        PlatformEvent::Command {
            command,
            source,
            activation_token: None,
        }
    }
}

/// 平台线程持有的发送端（无界，平台线程从不阻塞在 UI 上）。
pub type EventSender = async_channel::Sender<PlatformEvent>;

/// 创建平台事件通道：发送端交给各平台线程，接收端交给 gpui `cx.spawn` 循环。
pub fn event_channel() -> (EventSender, async_channel::Receiver<PlatformEvent>) {
    async_channel::unbounded()
}

/// 平台线程投递事件；UI 已退出（接收端关闭）时静默丢弃。
pub(crate) fn emit(sender: &EventSender, event: PlatformEvent) {
    let _ = sender.try_send(event);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_names_round_trip() {
        for command in AppCommand::ALL {
            assert_eq!(AppCommand::from_wire(command.wire_name()), Some(command));
        }
        assert_eq!(AppCommand::from_wire("open-search"), Some(AppCommand::ToggleSearch));
        assert_eq!(AppCommand::from_wire("rm -rf"), None);
        assert_eq!(AppCommand::from_wire(""), None);
    }

    #[test]
    fn cli_flags_map_to_commands() {
        let cases = [
            ("--toggle", AppCommand::ToggleSearch),
            ("-s", AppCommand::ToggleSearch),
            ("--show-manager", AppCommand::ShowManager),
            ("--manager", AppCommand::ShowManager),
            ("--new-snippet", AppCommand::NewSnippet),
            ("--settings", AppCommand::Settings),
            ("--about", AppCommand::About),
            ("--quit", AppCommand::Quit),
        ];
        for (flag, command) in cases {
            assert_eq!(AppCommand::from_cli_flag(flag), Some(command), "{flag}");
        }
        assert_eq!(AppCommand::from_cli_flag("--unknown"), None);
    }

    #[test]
    fn channel_delivers_events_in_order() {
        let (tx, rx) = event_channel();
        emit(&tx, PlatformEvent::command(AppCommand::ToggleSearch, CommandSource::Ipc));
        emit(&tx, PlatformEvent::command(AppCommand::Quit, CommandSource::Tray));
        assert_eq!(
            rx.try_recv().unwrap(),
            PlatformEvent::command(AppCommand::ToggleSearch, CommandSource::Ipc)
        );
        assert_eq!(
            rx.try_recv().unwrap(),
            PlatformEvent::command(AppCommand::Quit, CommandSource::Tray)
        );
        drop(rx);
        // 接收端关闭后投递不 panic。
        emit(&tx, PlatformEvent::command(AppCommand::Quit, CommandSource::Tray));
    }
}
