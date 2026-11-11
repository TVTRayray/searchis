//! SPEC-22 平台适配：xdg-open、xdg-mime 与应用启动（`.desktop` 解析在 core）。
//!
//! 所有外部程序都以参数数组启动，不经 shell。

use std::{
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

/// 生产 `FileOpener`：xdg-open / xdg-mime / 直接启动 `.desktop` 应用。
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
    AppError::new("TEMPLATE_OPEN_FAILED", message)
}

fn missing_xdg_utils() -> AppError {
    open_failed("无法启动 xdg-open，请安装 xdg-utils。")
}

// ---------------------------------------------------------------- MIME

/// `xdg-mime query filetype`（最多等 2 秒），失败或超时时按扩展名回退。
pub fn mime_of(path: &Path) -> String {
    if let Some(mime) = query_mime(path) {
        return mime;
    }
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    mime_by_extension(ext).to_owned()
}

fn query_mime(path: &Path) -> Option<String> {
    use std::io::Read;
    let mut child = Command::new("xdg-mime")
        .arg("query")
        .arg("filetype")
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let deadline = Instant::now() + Duration::from_secs(2);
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

// ---------------------------------------------------------------- .desktop

fn detach(mut command: Command) -> std::io::Result<()> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0);
    let mut child = command.spawn()?;
    // 回收子进程，避免僵尸。
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

// ---------------------------------------------------------------- 启动（E2E 替身）

/// E2E 构建里不启动外部程序，只把调用参数追加到 `SEARCHIS_E2E_OPEN_LOG`。
#[cfg(feature = "e2e-webdriver")]
fn record_open_call(kind: &str, path: &Path, desktop_id: Option<&str>) -> bool {
    use std::io::Write;
    let Some(log) = std::env::var_os("SEARCHIS_E2E_OPEN_LOG") else {
        return false;
    };
    let line = serde_json::json!({
        "kind": kind,
        "path": path.to_string_lossy(),
        "desktopId": desktop_id,
    });
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(log) {
        let _ = writeln!(file, "{line}");
    }
    true
}

#[cfg(not(feature = "e2e-webdriver"))]
fn record_open_call(_kind: &str, _path: &Path, _desktop_id: Option<&str>) -> bool {
    false
}

/// `xdg-open <path>`。启动失败或在 1.5 秒内以非零状态退出时报告 `TEMPLATE_OPEN_FAILED`。
pub fn xdg_open(path: &Path) -> Result<(), AppError> {
    if record_open_call("xdg-open", path, None) {
        return Ok(());
    }
    let mut child = Command::new("xdg-open")
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .map_err(|_| missing_xdg_utils())?;
    let deadline = Instant::now() + Duration::from_millis(1500);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                return if status.success() {
                    Ok(())
                } else {
                    Err(open_failed("xdg-open 无法打开该文件。请检查默认应用设置。"))
                };
            }
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(25)),
            _ => break,
        }
    }
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// 用指定的 `.desktop` 应用打开文件。
pub fn launch_desktop(entry: &DesktopEntry, path: &Path) -> Result<(), AppError> {
    if record_open_call("desktop", path, Some(&entry.id)) {
        return Ok(());
    }
    let args = expand_exec(&entry.exec, &path.to_string_lossy());
    let Some((program, rest)) = args.split_first() else {
        return Err(open_failed("所选应用的启动命令无效。"));
    };
    let mut command = Command::new(program);
    command.args(rest);
    detach(command).map_err(|_| open_failed("无法启动所选应用。"))
}

/// 原生文件选择对话框（kdialog，缺失时回退 zenity）。取消返回空列表。
/// E2E 构建读取 `SEARCHIS_E2E_PICK_LIST` 指向的文本文件（每行一个路径），不弹出对话框。
pub fn pick_files() -> Result<Vec<String>, AppError> {
    #[cfg(feature = "e2e-webdriver")]
    if let Some(list) = std::env::var_os("SEARCHIS_E2E_PICK_LIST") {
        let content = std::fs::read_to_string(list).unwrap_or_default();
        return Ok(content
            .lines()
            .filter(|line| !line.is_empty())
            .map(str::to_owned)
            .collect());
    }
    let attempts: [(&str, Vec<&str>); 2] = [
        (
            "kdialog",
            vec!["--getopenfilename", "--multiple", "--separate-output"],
        ),
        (
            "zenity",
            vec!["--file-selection", "--multiple", "--separator=\n"],
        ),
    ];
    for (program, args) in attempts {
        let output = Command::new(program)
            .args(&args)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output();
        match output {
            Ok(output) if output.status.success() => {
                return Ok(String::from_utf8_lossy(&output.stdout)
                    .lines()
                    .filter(|line| !line.is_empty())
                    .map(str::to_owned)
                    .collect());
            }
            Ok(_) => return Ok(Vec::new()),
            Err(_) => continue,
        }
    }
    Err(AppError::new(
        "TEMPLATE_FS_FAILED",
        "找不到文件选择对话框（kdialog/zenity）。请改用拖入文件导入。",
    ))
}
