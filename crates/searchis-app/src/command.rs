//! 应用命令：托盘、单实例 IPC、全局快捷键与窗口内入口共用的一套命令（FR-TRAY-01）。
//! 平台层的 [`searchis_platform::AppCommand`] 在 UI 线程转换为本枚举后执行。

use searchis_platform::AppCommand as PlatformCommand;

/// 设置视图分节（与 Tauri 版 `SettingsView` 的分节 id 一致；内容由 settings-onboarding 实现）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsSection {
    Shortcuts,
    Paste,
    Appearance,
    Files,
    Data,
    Backup,
    About,
}

impl SettingsSection {
    pub fn id(self) -> &'static str {
        match self {
            SettingsSection::Shortcuts => "shortcuts",
            SettingsSection::Paste => "paste",
            SettingsSection::Appearance => "appearance",
            SettingsSection::Files => "files",
            SettingsSection::Data => "data",
            SettingsSection::Backup => "backup",
            SettingsSection::About => "about",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            SettingsSection::Shortcuts => "快捷键与启动",
            SettingsSection::Paste => "粘贴行为",
            SettingsSection::Appearance => "外观主题",
            SettingsSection::Files => "文件与导出",
            SettingsSection::Data => "检索与数据",
            SettingsSection::Backup => "备份与重置",
            SettingsSection::About => "关于",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppCommand {
    /// 切换检索窗口（全局快捷键、`searchis --toggle`）。
    ToggleQuickSearch,
    /// 显示检索窗口（托盘“显示检索窗口”）；已打开时保持打开。
    ShowQuickSearch,
    /// 显示管理窗口；已有窗口时激活而不是新建。
    ShowManager,
    /// 打开管理窗口并进入新建文本片段表单。
    NewSnippet,
    OpenSettings(SettingsSection),
    OpenAbout,
    Quit,
}

impl From<PlatformCommand> for AppCommand {
    fn from(command: PlatformCommand) -> Self {
        match command {
            PlatformCommand::ToggleSearch => AppCommand::ToggleQuickSearch,
            PlatformCommand::ShowSearch => AppCommand::ShowQuickSearch,
            PlatformCommand::ShowManager => AppCommand::ShowManager,
            PlatformCommand::NewSnippet => AppCommand::NewSnippet,
            PlatformCommand::Settings => AppCommand::OpenSettings(SettingsSection::Shortcuts),
            PlatformCommand::About => AppCommand::OpenAbout,
            PlatformCommand::Quit => AppCommand::Quit,
        }
    }
}

impl AppCommand {
    /// 诊断与验收日志用的稳定名称（不含任何用户数据）。
    pub fn name(self) -> &'static str {
        match self {
            AppCommand::ToggleQuickSearch => "toggle-quick-search",
            AppCommand::ShowQuickSearch => "show-quick-search",
            AppCommand::ShowManager => "show-manager",
            AppCommand::NewSnippet => "new-snippet",
            AppCommand::OpenSettings(_) => "open-settings",
            AppCommand::OpenAbout => "open-about",
            AppCommand::Quit => "quit",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_platform_command_maps_to_one_app_command() {
        let mapped: Vec<AppCommand> = PlatformCommand::ALL.iter().map(|c| (*c).into()).collect();
        assert_eq!(
            mapped,
            vec![
                AppCommand::ToggleQuickSearch,
                AppCommand::ShowQuickSearch,
                AppCommand::ShowManager,
                AppCommand::NewSnippet,
                AppCommand::OpenSettings(SettingsSection::Shortcuts),
                AppCommand::OpenAbout,
                AppCommand::Quit,
            ]
        );
    }

    #[test]
    fn names_are_unique() {
        let mut names: Vec<&str> = PlatformCommand::ALL
            .iter()
            .map(|c| AppCommand::from(*c).name())
            .collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), PlatformCommand::ALL.len());
    }
}
