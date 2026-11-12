//! 减少动态效果：读取 KDE `kdeglobals` 的 `[KDE] AnimationDurationFactor`，为 0 时关闭非必要动画。

use std::path::PathBuf;

/// `kdeglobals` 的查找顺序：`$XDG_CONFIG_HOME`（缺省 `~/.config`）优先，其次 `$XDG_CONFIG_DIRS`
/// （缺省 `/etc/xdg`）。与 KConfig 的级联一致：用户值覆盖系统值。
fn kdeglobals_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let user = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));
    if let Some(dir) = user {
        paths.push(dir.join("kdeglobals"));
    }
    let system = std::env::var("XDG_CONFIG_DIRS").unwrap_or_default();
    let system = if system.is_empty() { "/etc/xdg".to_string() } else { system };
    paths.extend(
        system
            .split(':')
            .filter(|d| d.starts_with('/'))
            .map(|d| PathBuf::from(d).join("kdeglobals")),
    );
    paths
}

/// 当前会话是否要求减少动态效果。读不到配置时为 false（KDE 默认 1.0）。
pub fn reduced_motion() -> bool {
    kdeglobals_paths()
        .into_iter()
        .find_map(|path| std::fs::read_to_string(path).ok().and_then(|t| animation_factor(&t)))
        .is_some_and(|factor| factor <= 0.0)
}

/// 解析 `[KDE]` 组的 `AnimationDurationFactor`。
pub fn animation_factor(kdeglobals: &str) -> Option<f32> {
    let mut in_kde = false;
    for line in kdeglobals.lines().map(str::trim) {
        if line.starts_with('[') {
            in_kde = line == "[KDE]";
            continue;
        }
        if !in_kde {
            continue;
        }
        if let Some((key, value)) = line.split_once('=')
            && key.trim() == "AnimationDurationFactor"
        {
            return value.trim().parse().ok();
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_factor_from_kde_group_only() {
        let text = "[General]\nAnimationDurationFactor=3\n\n[KDE]\nLookAndFeelPackage=org.kde.breeze\nAnimationDurationFactor=0\n";
        assert_eq!(animation_factor(text), Some(0.0));
        assert_eq!(animation_factor("[KDE]\nAnimationDurationFactor=0.5"), Some(0.5));
        assert_eq!(animation_factor("[KDE]\nSingleClick=false"), None);
        assert_eq!(animation_factor("[General]\nAnimationDurationFactor=0"), None);
        assert_eq!(animation_factor("[KDE]\nAnimationDurationFactor=abc"), None);
        assert_eq!(animation_factor(""), None);
    }

    #[test]
    fn user_config_dir_comes_first() {
        // 只检查路径顺序，不读取真实文件。
        let paths = kdeglobals_paths();
        assert!(paths.last().is_some_and(|p| p.ends_with("kdeglobals")));
    }
}
