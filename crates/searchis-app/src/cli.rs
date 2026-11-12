//! 命令行解析。命令名沿用 Tauri 版与 G2 IPC 约定（[`PlatformCommand::from_cli_flag`]）。

use searchis_platform::AppCommand as PlatformCommand;

pub const USAGE: &str = "\
用法：searchis [选项]

  （无参数）         启动常驻进程并打开管理窗口；已在运行时激活管理窗口
  --background       启动常驻进程但不打开窗口（开机启动使用）；已在运行时不做任何事
  --toggle, -s       切换检索窗口
  --show-search      显示检索窗口
  --show-manager     显示管理窗口
  --new-snippet      打开管理窗口并新建文本片段
  --settings         打开设置
  --about            打开“关于”
  --quit             退出正在运行的 Searchis
  -h, --help         显示本帮助
  -V, --version      显示版本
";

/// 解析结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliAction {
    /// 启动或转发。`command` 为 None 时只启动常驻进程（`--background`）。
    Run { command: Option<PlatformCommand> },
    Help,
    Version,
    /// 无法识别的参数（只回显参数本身，不含其他数据）。
    Invalid(String),
}

pub fn parse<I, S>(args: I) -> CliAction
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut command = Some(PlatformCommand::ShowManager);
    let mut seen_command = false;
    for arg in args {
        let arg = arg.as_ref();
        match arg {
            "-h" | "--help" => return CliAction::Help,
            "-V" | "--version" => return CliAction::Version,
            "--background" | "--hidden" | "--minimized" => {
                if !seen_command {
                    command = None;
                }
            }
            _ => match PlatformCommand::from_cli_flag(arg) {
                Some(parsed) => {
                    // 多个命令时以第一个为准，避免一次调用触发多种动作。
                    if !seen_command {
                        command = Some(parsed);
                        seen_command = true;
                    }
                }
                None => return CliAction::Invalid(arg.to_string()),
            },
        }
    }
    CliAction::Run { command }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(command: Option<PlatformCommand>) -> CliAction {
        CliAction::Run { command }
    }

    #[test]
    fn no_args_shows_manager() {
        assert_eq!(parse(Vec::<String>::new()), run(Some(PlatformCommand::ShowManager)));
    }

    #[test]
    fn command_flags() {
        assert_eq!(parse(["--toggle"]), run(Some(PlatformCommand::ToggleSearch)));
        assert_eq!(parse(["-s"]), run(Some(PlatformCommand::ToggleSearch)));
        assert_eq!(parse(["--show-search"]), run(Some(PlatformCommand::ShowSearch)));
        assert_eq!(parse(["--show-manager"]), run(Some(PlatformCommand::ShowManager)));
        assert_eq!(parse(["--new-snippet"]), run(Some(PlatformCommand::NewSnippet)));
        assert_eq!(parse(["--settings"]), run(Some(PlatformCommand::Settings)));
        assert_eq!(parse(["--about"]), run(Some(PlatformCommand::About)));
        assert_eq!(parse(["--quit"]), run(Some(PlatformCommand::Quit)));
    }

    #[test]
    fn background_starts_without_window() {
        assert_eq!(parse(["--background"]), run(None));
        // 显式命令优先于 --background。
        assert_eq!(parse(["--background", "--toggle"]), run(Some(PlatformCommand::ToggleSearch)));
        assert_eq!(parse(["--toggle", "--background"]), run(Some(PlatformCommand::ToggleSearch)));
    }

    #[test]
    fn first_command_wins() {
        assert_eq!(parse(["--quit", "--toggle"]), run(Some(PlatformCommand::Quit)));
    }

    #[test]
    fn help_version_and_invalid() {
        assert_eq!(parse(["--help"]), CliAction::Help);
        assert_eq!(parse(["--toggle", "-h"]), CliAction::Help);
        assert_eq!(parse(["-V"]), CliAction::Version);
        assert_eq!(parse(["--bogus"]), CliAction::Invalid("--bogus".into()));
        assert_eq!(parse(["--toggle", "x"]), CliAction::Invalid("x".into()));
    }
}
