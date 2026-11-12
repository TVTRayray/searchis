//! `searchis` 可执行文件：解析命令行；已有实例时经 IPC 转发后退出，否则启动常驻进程。

use std::process::ExitCode;
use std::time::Duration;

use searchis_app::cli::{self, CliAction};
use searchis_app::{app, probe};
use searchis_platform::AppCommand as PlatformCommand;
use searchis_platform::ipc::{self, BindError, IpcServer, SendError};

/// 对方刚拿到单实例锁、尚未开始监听时的转发重试时长。
const FORWARD_WAIT: Duration = Duration::from_secs(3);

fn main() -> ExitCode {
    probe::init();
    let command = match cli::parse(std::env::args().skip(1)) {
        CliAction::Help => {
            print!("{}", cli::USAGE);
            return ExitCode::SUCCESS;
        }
        CliAction::Version => {
            println!("searchis {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        CliAction::Invalid(arg) => {
            eprintln!("searchis: 无法识别的参数 {arg}\n\n{}", cli::USAGE);
            return ExitCode::from(2);
        }
        CliAction::Run { command } => command,
    };

    let server = match IpcServer::bind() {
        Ok(server) => Some(server),
        Err(BindError::AlreadyRunning) => return forward(command),
        Err(BindError::Io(_)) => {
            // 运行时目录不可用：没有单实例保护，但仍可启动（错误码记录在应用日志）。
            eprintln!("searchis: 无法建立单实例通信，继续启动。");
            None
        }
    };
    if command == Some(PlatformCommand::Quit) {
        // 没有正在运行的实例：无需启动再退出。
        drop(server);
        eprintln!("searchis: 没有正在运行的 Searchis。");
        return ExitCode::SUCCESS;
    }
    app::run(command.map(Into::into), server);
    ExitCode::SUCCESS
}

/// 已有实例：转发命令后退出。`--background` 再次启动时什么也不做。
fn forward(command: Option<PlatformCommand>) -> ExitCode {
    let Some(command) = command else {
        return ExitCode::SUCCESS;
    };
    match ipc::send_with_retry(command, FORWARD_WAIT) {
        Ok(()) => ExitCode::SUCCESS,
        Err(SendError::NoInstance) => {
            eprintln!("searchis: 正在运行的实例没有响应。");
            ExitCode::from(1)
        }
        Err(SendError::NotDelivered(reason)) => {
            eprintln!("searchis: 命令未送达（{reason}）。");
            ExitCode::from(1)
        }
    }
}
