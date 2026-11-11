//! XDG Autostart 条目读写（`$XDG_CONFIG_HOME/autostart/io.searchis.desktop`）。
//!
//! 文件名与 Tauri 版一致，已有用户的开机启动设置继续生效。读取时以文件的真实
//! 内容判定状态（UI 以此回填，PRD FR-ONB-02 / 宪法 §5）：文件存在、未 `Hidden=true`
//! 且未 `X-GNOME-Autostart-enabled=false` 即为启用（与 systemd-xdg-autostart-generator
//! 及 Plasma 的判定一致）。写入使用临时文件 + rename 原子替换，写后回读校验，
//! 不一致时恢复原状态。

use std::{
    fs,
    path::{Path, PathBuf},
};

use searchis_core::error::AppError;

pub const AUTOSTART_UPDATE_FAILED: &str = "AUTOSTART_UPDATE_FAILED";
pub const AUTOSTART_FILE_NAME: &str = "io.searchis.desktop";

fn failed(message: &str) -> AppError {
    AppError::new(AUTOSTART_UPDATE_FAILED, message)
}

/// 开机启动条目。`exec` 为启动命令的参数数组（第一个元素是可执行文件路径）。
#[derive(Debug, Clone)]
pub struct Autostart {
    path: PathBuf,
    exec: Vec<String>,
}

impl Autostart {
    /// 使用 `$XDG_CONFIG_HOME`（缺失时 `$HOME/.config`）下的 autostart 目录。
    pub fn new(exec: Vec<String>) -> Result<Self, AppError> {
        let config_home = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME")
                    .filter(|v| !v.is_empty())
                    .map(|home| PathBuf::from(home).join(".config"))
            })
            .ok_or_else(|| failed("无法确定配置目录（HOME 未设置）。请检查登录环境。"))?;
        Ok(Self::with_config_home(&config_home, exec))
    }

    pub fn with_config_home(config_home: &Path, exec: Vec<String>) -> Self {
        Self {
            path: config_home.join("autostart").join(AUTOSTART_FILE_NAME),
            exec,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// 系统真实状态：条目是否会在登录时启动 Searchis。
    pub fn is_enabled(&self) -> Result<bool, AppError> {
        match fs::read_to_string(&self.path) {
            Ok(content) => Ok(entry_enabled(&content)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(_) => Err(failed("无法读取开机启动配置文件。请检查 ~/.config/autostart 的权限。")),
        }
    }

    /// 启用或停用开机启动，返回写入后回读的真实状态。
    pub fn set_enabled(&self, enabled: bool) -> Result<bool, AppError> {
        let old = match fs::read(&self.path) {
            Ok(bytes) => Some(bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(_) => return Err(failed("无法读取开机启动配置文件。请检查 ~/.config/autostart 的权限。")),
        };
        let content = if enabled {
            if self.exec.is_empty() {
                return Err(failed("无法确定 Searchis 可执行文件路径。请从安装位置重新启动。"));
            }
            render_entry(&self.exec)
        } else {
            match &old {
                // 保留用户可能添加的其他键，只改启用标记。
                Some(bytes) => set_disabled(&String::from_utf8_lossy(bytes)),
                None => return Ok(false),
            }
        };
        atomic_write(&self.path, &content)?;
        match self.is_enabled() {
            Ok(actual) if actual == enabled => Ok(actual),
            _ => {
                match old {
                    Some(bytes) => {
                        let _ = fs::write(&self.path, bytes);
                    }
                    None => {
                        let _ = fs::remove_file(&self.path);
                    }
                }
                Err(failed("开机启动的实际状态与请求不一致，已恢复原状态。请重试。"))
            }
        }
    }
}

/// 解析 `[Desktop Entry]` 组中的布尔键。
fn desktop_bool(content: &str, key: &str) -> Option<bool> {
    let mut in_entry = false;
    let mut value = None;
    for line in content.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            if k.trim() == key {
                value = Some(v.trim().eq_ignore_ascii_case("true"));
            }
        }
    }
    value
}

fn entry_enabled(content: &str) -> bool {
    content.lines().any(|l| l.trim() == "[Desktop Entry]")
        && desktop_bool(content, "Hidden") != Some(true)
        && desktop_bool(content, "X-GNOME-Autostart-enabled") != Some(false)
}

/// 按 Desktop Entry 规范为 Exec 参数加引号。
fn quote_exec_arg(arg: &str) -> String {
    let needs_quote = arg.is_empty()
        || arg
            .chars()
            .any(|c| c.is_whitespace() || "\"'\\><~|&;$*?#()`=".contains(c));
    let escaped = arg.replace('%', "%%");
    if !needs_quote {
        return escaped;
    }
    let mut out = String::from("\"");
    for c in escaped.chars() {
        if matches!(c, '"' | '`' | '$' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    // 键值层再转义一次反斜杠（Desktop Entry 规范：字符串值中的 `\\` 表示 `\`）。
    out.replace('\\', "\\\\")
}

fn render_entry(exec: &[String]) -> String {
    let exec_line = exec
        .iter()
        .map(|a| quote_exec_arg(a))
        .collect::<Vec<_>>()
        .join(" ");
    format!(
        "[Desktop Entry]\nType=Application\nName=Searchis\nExec={exec_line}\nIcon=searchis\n\
         Terminal=false\nX-KDE-Wayland-Interfaces=org_kde_kwin_fake_input\n\
         Hidden=false\nX-GNOME-Autostart-enabled=true\n"
    )
}

fn set_disabled(content: &str) -> String {
    let mut out = String::new();
    let mut in_entry = false;
    let mut wrote = false;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            if in_entry && !wrote {
                out.push_str("Hidden=true\nX-GNOME-Autostart-enabled=false\n");
                wrote = true;
            }
            in_entry = trimmed == "[Desktop Entry]";
        } else if in_entry {
            let key = trimmed.split_once('=').map(|(k, _)| k.trim());
            if matches!(key, Some("Hidden" | "X-GNOME-Autostart-enabled")) {
                continue;
            }
        }
        out.push_str(line);
        out.push('\n');
    }
    if !wrote {
        if !in_entry {
            out.push_str("[Desktop Entry]\n");
        }
        out.push_str("Hidden=true\nX-GNOME-Autostart-enabled=false\n");
    }
    out
}

fn atomic_write(path: &Path, content: &str) -> Result<(), AppError> {
    let parent = path
        .parent()
        .ok_or_else(|| failed("开机启动目录无效。"))?;
    fs::create_dir_all(parent)
        .map_err(|_| failed("无法创建 ~/.config/autostart 目录。请检查权限。"))?;
    let temp = parent.join(format!(".{AUTOSTART_FILE_NAME}.{}.tmp", std::process::id()));
    fs::write(&temp, content)
        .map_err(|_| failed("无法写入开机启动配置文件。请检查磁盘空间与权限。"))?;
    fs::rename(&temp, path).map_err(|_| {
        let _ = fs::remove_file(&temp);
        failed("无法替换开机启动配置文件。请检查权限。")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn autostart(dir: &Path) -> Autostart {
        Autostart::with_config_home(dir, vec!["/opt/searchis/searchis".into(), "--background".into()])
    }

    #[test]
    fn missing_entry_is_disabled_and_disable_is_noop() {
        let dir = tempfile::tempdir().unwrap();
        let a = autostart(dir.path());
        assert!(!a.is_enabled().unwrap());
        assert!(!a.set_enabled(false).unwrap());
        assert!(!a.path().exists());
    }

    #[test]
    fn enable_then_disable_reflects_file_state() {
        let dir = tempfile::tempdir().unwrap();
        let a = autostart(dir.path());
        assert!(a.set_enabled(true).unwrap());
        let content = fs::read_to_string(a.path()).unwrap();
        assert!(content.contains("Exec=/opt/searchis/searchis --background\n"));
        assert!(a.is_enabled().unwrap());
        assert!(!a.set_enabled(false).unwrap());
        assert!(!a.is_enabled().unwrap());
        let content = fs::read_to_string(a.path()).unwrap();
        assert!(content.contains("Hidden=true"));
        assert!(content.contains("Exec=/opt/searchis/searchis --background"));
        assert!(a.set_enabled(true).unwrap());
    }

    #[test]
    fn tauri_era_entries_are_read_correctly() {
        let dir = tempfile::tempdir().unwrap();
        let a = autostart(dir.path());
        fs::create_dir_all(a.path().parent().unwrap()).unwrap();
        fs::write(
            a.path(),
            "[Desktop Entry]\nType=Application\nName=Searchis\nExec=/usr/bin/searchis\nX-GNOME-Autostart-enabled=true\n",
        )
        .unwrap();
        assert!(a.is_enabled().unwrap());
        fs::write(
            a.path(),
            "[Desktop Entry]\nType=Application\nExec=/usr/bin/searchis\nX-GNOME-Autostart-enabled=false\n",
        )
        .unwrap();
        assert!(!a.is_enabled().unwrap());
        fs::write(a.path(), "[Desktop Entry]\nExec=/usr/bin/searchis\nHidden=true\n").unwrap();
        assert!(!a.is_enabled().unwrap());
        // 其他组中的同名键不影响判定。
        fs::write(
            a.path(),
            "[Desktop Entry]\nExec=/usr/bin/searchis\n[Desktop Action x]\nHidden=true\n",
        )
        .unwrap();
        assert!(a.is_enabled().unwrap());
    }

    #[test]
    fn exec_paths_with_spaces_are_quoted() {
        assert_eq!(quote_exec_arg("/usr/bin/searchis"), "/usr/bin/searchis");
        assert_eq!(quote_exec_arg("/home/u/My Apps/searchis"), "\"/home/u/My Apps/searchis\"");
        assert_eq!(quote_exec_arg("/a/$x"), "\"/a/\\\\$x\"");
        assert_eq!(quote_exec_arg("100%"), "100%%");
    }

    #[test]
    fn disable_keeps_other_groups_and_keys() {
        let out = set_disabled(
            "[Desktop Entry]\nExec=/x\nX-GNOME-Autostart-enabled=true\n[Desktop Action a]\nName=A\n",
        );
        assert_eq!(
            out,
            "[Desktop Entry]\nExec=/x\nHidden=true\nX-GNOME-Autostart-enabled=false\n[Desktop Action a]\nName=A\n"
        );
        assert!(!entry_enabled(&out));
    }

    #[test]
    fn unwritable_directory_reports_error_and_keeps_state() {
        let dir = tempfile::tempdir().unwrap();
        // autostart 是一个普通文件：无法创建目录。
        fs::write(dir.path().join("autostart"), "").unwrap();
        let a = autostart(dir.path());
        let err = a.set_enabled(true).unwrap_err();
        assert_eq!(err.code, AUTOSTART_UPDATE_FAILED);
    }
}
