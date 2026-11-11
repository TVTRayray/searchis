//! `FileOpener` 生产实现：xdg-open、xdg-mime 与 `.desktop` 应用启动（SPEC-22）。
//!
//! 由 Tauri 版 `src-tauri/src/platform/files.rs` 迁移；`.desktop` 解析与 Exec 展开在
//! core 的 `desktop` 模块。所有外部程序都以参数数组启动，不经 shell（宪法 §4）。
//! 错误信息不包含文件名或路径。

use std::{
    io::Read,
    os::unix::process::CommandExt,
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use searchis_core::{
    desktop::{expand_exec, mime_by_extension, DesktopEntry},
    error::AppError,
    ports::FileOpener,
};

pub const TEMPLATE_OPEN_FAILED: &str = "TEMPLATE_OPEN_FAILED";

/// xdg-open 在该时间内以非零状态退出视为打开失败；超过后视为已交给目标应用。
const OPEN_FAILURE_WINDOW: Duration = Duration::from_millis(1500);
const MIME_QUERY_TIMEOUT: Duration = Duration::from_secs(2);

/// 生产 `FileOpener`。
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemFileOpener;

impl FileOpener for SystemFileOpener {
    fn open(&self, path: &Path) -> Result<(), AppError> {
        xdg_open(path)
    }

    fn mime_of(&self, path: &Path) -> String {
        mime_of(path)
    }

    fn launch_desktop(&self, entry: &DesktopEntry, path: &Path) -> Result<(), AppError> {
        launch_desktop(entry, path)
    }
}

fn open_failed(message: &str) -> AppError {
    AppError::new(TEMPLATE_OPEN_FAILED, message)
}

/// `xdg-mime query filetype`（最多等 2 秒），失败或超时时按扩展名回退。
pub fn mime_of(path: &Path) -> String {
    if let Some(mime) = query_mime(path) {
        return mime;
    }
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    mime_by_extension(ext).to_owned()
}

fn query_mime(path: &Path) -> Option<String> {
    let mut child = Command::new("xdg-mime")
        .arg("query")
        .arg("filetype")
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let deadline = Instant::now() + MIME_QUERY_TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) | Err(_) => return None,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(15)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let mut output = String::new();
    child.stdout.take()?.read_to_string(&mut output).ok()?;
    let mime = output.trim().to_owned();
    mime.contains('/').then_some(mime)
}

/// `xdg-open <path>`。启动失败或在 1.5 秒内以非零状态退出时报告 `TEMPLATE_OPEN_FAILED`。
pub fn xdg_open(path: &Path) -> Result<(), AppError> {
    let mut child = Command::new("xdg-open")
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .map_err(|_| open_failed("无法启动 xdg-open，请安装 xdg-utils。"))?;
    let deadline = Instant::now() + OPEN_FAILURE_WINDOW;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                return if status.success() {
                    Ok(())
                } else {
                    Err(open_failed(
                        "xdg-open 无法打开该文件。请检查默认应用设置。",
                    ))
                };
            }
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(25)),
            _ => break,
        }
    }
    reap(child);
    Ok(())
}

/// 用指定的 `.desktop` 应用打开文件（Exec 展开为参数数组后直接启动）。
pub fn launch_desktop(entry: &DesktopEntry, path: &Path) -> Result<(), AppError> {
    let args = expand_exec(&entry.exec, &path.to_string_lossy());
    let Some((program, rest)) = args.split_first() else {
        return Err(open_failed("所选应用的启动命令无效。请改用其他应用打开。"));
    };
    let mut command = Command::new(program);
    command
        .args(rest)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0);
    let child = command
        .spawn()
        .map_err(|_| open_failed("无法启动所选应用。请确认该应用已安装。"))?;
    reap(child);
    Ok(())
}

/// 在后台回收子进程，避免僵尸进程。
fn reap(mut child: std::process::Child) {
    let _ = std::thread::Builder::new()
        .name("searchis-reap".into())
        .spawn(move || {
            let _ = child.wait();
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(exec: &str) -> DesktopEntry {
        DesktopEntry {
            id: "test.desktop".into(),
            name: "Test".into(),
            icon: None,
            exec: exec.into(),
            mime_types: Vec::new(),
        }
    }

    #[test]
    fn launch_passes_path_as_single_argument_without_shell() {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("argv.txt");
        // 文件名含空格与 shell 元字符：必须作为单个参数原样传递。
        let target = dir.path().join("a b;$(touch pwned).md");
        let script = dir.path().join("record.sh");
        std::fs::write(
            &script,
            format!("#!/bin/sh\nprintf '%s\\n' \"$#\" \"$1\" > '{}'\n", marker.display()),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .unwrap();
        launch_desktop(&entry(&format!("{} %f", script.display())), &target).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while !marker.exists() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        std::thread::sleep(Duration::from_millis(50));
        let recorded = std::fs::read_to_string(&marker).unwrap();
        assert_eq!(recorded, format!("1\n{}\n", target.display()));
        assert!(!dir.path().join("pwned").exists());
    }

    #[test]
    fn empty_exec_and_missing_program_report_open_failed() {
        let path = Path::new("/nonexistent/file.md");
        assert_eq!(
            launch_desktop(&entry(""), path).unwrap_err().code,
            TEMPLATE_OPEN_FAILED
        );
        assert_eq!(
            launch_desktop(&entry("/nonexistent/searchis-no-such-app %f"), path)
                .unwrap_err()
                .code,
            TEMPLATE_OPEN_FAILED
        );
    }

    #[test]
    fn mime_falls_back_to_extension() {
        // 不存在的文件：xdg-mime 失败或不可用时按扩展名回退。
        let mime = mime_of(Path::new("/nonexistent/searchis/report.xlsx"));
        assert_eq!(
            mime,
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
        );
    }
}
