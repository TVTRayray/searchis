//! 数据、配置、日志目录解析。与迁移前 Tauri 版（`dirs` + bundle identifier）逐字节一致，
//! 保证数据库、密钥文件、`templates/`、设置与日志无需迁移。

use std::path::PathBuf;

/// 应用标识；与 `src-tauri/tauri.conf.json` 的 `identifier` 相同。
pub const APP_IDENTIFIER: &str = "io.searchis.desktop";

fn xdg_dir(var: &str, home_relative: &str) -> Option<PathBuf> {
    std::env::var_os(var)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .map(|home| home.join(home_relative))
        })
}

/// `$XDG_DATA_HOME/io.searchis.desktop`（缺省 `~/.local/share/...`）：`searchis.db`、`templates/`。
pub fn app_data_dir() -> Option<PathBuf> {
    xdg_dir("XDG_DATA_HOME", ".local/share").map(|dir| dir.join(APP_IDENTIFIER))
}

/// `$XDG_CONFIG_HOME/io.searchis.desktop`（缺省 `~/.config/...`）：`database.key`。
pub fn app_config_dir() -> Option<PathBuf> {
    xdg_dir("XDG_CONFIG_HOME", ".config").map(|dir| dir.join(APP_IDENTIFIER))
}

/// `$XDG_DATA_HOME/io.searchis.desktop/logs`：`searchis.log`。
pub fn app_log_dir() -> Option<PathBuf> {
    app_data_dir().map(|dir| dir.join("logs"))
}
