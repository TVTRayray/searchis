//! 主题：已保存偏好（light / dark / system）→ 浅色“植物”或深色“暖炭”，
//! 并据 [`ThemeTokens`] 配置 gpui-kit `Theme`。
//!
//! 首帧正确：启动时在创建任何窗口前调用 [`apply_theme`]；`system` 偏好由各窗口的
//! 外观观察者调用 [`sync_system_appearance`] 实时切换（所有窗口一起刷新）。

pub mod motion;
pub mod syntax;
pub mod system;
pub mod tokens;

use std::time::Duration;

use gpui_kit::component::theme::{MotionTokens, Theme, ThemeMode};
use gpui_kit::{App, Global, Window, WindowAppearance, px};

pub use tokens::{ThemeTokens, TokenColor, font, radius};

/// 用户保存的主题偏好（设置项 `theme`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemePreference {
    Light,
    Dark,
    System,
}

impl ThemePreference {
    /// 解析设置值；未知值按默认 `system` 处理（与 core `Settings::default` 一致）。
    pub fn parse(value: &str) -> Self {
        match value {
            "light" => ThemePreference::Light,
            "dark" => ThemePreference::Dark,
            _ => ThemePreference::System,
        }
    }

    pub fn as_setting(self) -> &'static str {
        match self {
            ThemePreference::Light => "light",
            ThemePreference::Dark => "dark",
            ThemePreference::System => "system",
        }
    }
}

/// 解析后的配色。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Palette {
    /// 浅色“植物”。
    Botanical,
    /// 深色“暖炭”。
    Ember,
}

impl Palette {
    pub fn tokens(self) -> &'static ThemeTokens {
        match self {
            Palette::Botanical => ThemeTokens::botanical_light(),
            Palette::Ember => ThemeTokens::ember_dark(),
        }
    }

    pub fn is_dark(self) -> bool {
        matches!(self, Palette::Ember)
    }

    /// 诊断与验收用的稳定名称。
    pub fn name(self) -> &'static str {
        match self {
            Palette::Botanical => "botanical-light",
            Palette::Ember => "ember-dark",
        }
    }
}

/// 偏好 + 系统外观 → 配色。
pub fn resolve(preference: ThemePreference, appearance: WindowAppearance) -> Palette {
    match preference {
        ThemePreference::Light => Palette::Botanical,
        ThemePreference::Dark => Palette::Ember,
        ThemePreference::System => match appearance {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Palette::Ember,
            WindowAppearance::Light | WindowAppearance::VibrantLight => Palette::Botanical,
        },
    }
}

/// 管理窗口左栏底部“切换主题”：按当前实际配色在浅/深之间切换（与 Tauri 版 `toggleTheme` 一致）。
pub fn toggled(current: Palette) -> ThemePreference {
    if current.is_dark() {
        ThemePreference::Light
    } else {
        ThemePreference::Dark
    }
}

/// 当前主题状态（全局）。组件经 [`active_tokens`] 取语义色。
#[derive(Debug, Clone, Copy)]
pub struct AppTheme {
    pub preference: ThemePreference,
    pub palette: Palette,
    /// KDE 动画速度为 0 时为 true：关闭非必要过渡。
    pub reduced_motion: bool,
}

impl Global for AppTheme {}

/// 当前配色的 token；主题尚未应用时返回浅色（仅测试会走到）。
pub fn active_tokens(cx: &App) -> &'static ThemeTokens {
    cx.try_global::<AppTheme>()
        .map(|t| t.palette.tokens())
        .unwrap_or_else(ThemeTokens::botanical_light)
}

/// 当前配色；主题尚未应用时为浅色（仅测试会走到）。
pub fn current_palette(cx: &App) -> Palette {
    cx.try_global::<AppTheme>()
        .map(|t| t.palette)
        .unwrap_or(Palette::Botanical)
}

/// 过渡时长：减少动态效果时为 0。
pub fn transition(cx: &App, duration: Duration) -> Duration {
    match cx.try_global::<AppTheme>() {
        Some(theme) if theme.reduced_motion => Duration::ZERO,
        _ => duration,
    }
}

/// 应用主题偏好：解析配色并配置 gpui-kit `Theme`，刷新所有窗口。
pub fn apply_theme(cx: &mut App, preference: ThemePreference) {
    let appearance = cx.window_appearance();
    let reduced_motion = cx
        .try_global::<AppTheme>()
        .map(|t| t.reduced_motion)
        .unwrap_or_else(motion::reduced_motion);
    let palette = resolve(preference, appearance);
    cx.set_global(AppTheme {
        preference,
        palette,
        reduced_motion,
    });
    configure_kit_theme(cx, palette, reduced_motion);
}

/// 系统外观变化（窗口观察者调用）：偏好为 `system` 时切换配色。
///
/// 新建窗口时也要在构建视图前调用一次：gpui 从桌面门户异步取得外观，没有窗口时的外观变化
/// 不会触发任何观察者，新窗口必须先对齐当前外观，首帧才不会用旧配色。
pub fn sync_system_appearance(window: &mut Window, cx: &mut App) {
    let Some(current) = cx.try_global::<AppTheme>().copied() else {
        return;
    };
    if current.preference != ThemePreference::System {
        return;
    }
    let palette = resolve(ThemePreference::System, window.appearance());
    if palette != current.palette {
        cx.set_global(AppTheme { palette, ..current });
        configure_kit_theme(cx, palette, current.reduced_motion);
        crate::probe::emit("theme", &[("palette", &palette.name()), ("by", &"system")]);
    }
}

fn configure_kit_theme(cx: &mut App, palette: Palette, reduced_motion: bool) {
    let mode = if palette.is_dark() {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    };
    // 先切到 gpui-kit 的同明暗内置主题，再整体覆盖为 token 取值（同一次 update 里改 mode
    // 会让内置主题覆盖掉随后的颜色，见 `Theme::update` 文档）。
    Theme::change(mode, None, cx);
    let t = palette.tokens();
    Theme::update(cx, |theme| {
        let c = &mut theme.colors;
        c.background = t.canvas.hsla();
        c.foreground = t.fg.hsla();
        c.muted = t.input.hsla();
        c.muted_foreground = t.fg_muted.hsla();
        c.border = t.border.hsla();
        c.input = t.border_strong.hsla();
        c.ring = t.focus_ring.hsla();
        c.caret = t.accent.hsla();
        c.selection = t.highlight.hsla();
        c.link = t.accent.hsla();
        c.link_hover = t.accent.hsla();
        c.link_active = t.accent.hsla();

        c.primary = t.button_primary_bg.hsla();
        c.primary_hover = t.button_primary_hover.hsla();
        c.primary_active = t.button_primary_hover.hsla();
        c.primary_foreground = t.button_primary_fg.hsla();
        c.button_primary = t.button_primary_bg.hsla();
        c.button_primary_hover = t.button_primary_hover.hsla();
        c.button_primary_active = t.button_primary_hover.hsla();
        c.button_primary_foreground = t.button_primary_fg.hsla();
        c.secondary = t.input.hsla();
        c.secondary_hover = t.selected_bg.hsla();
        c.secondary_active = t.selected_bg.hsla();
        c.secondary_foreground = t.fg.hsla();
        c.button = t.input.hsla();
        c.button_hover = t.selected_bg.hsla();
        c.button_active = t.selected_bg.hsla();
        c.button_foreground = t.fg.hsla();
        c.accent = t.selected_bg.hsla();
        c.accent_foreground = t.fg.hsla();

        c.popover = t.surface.hsla();
        c.popover_foreground = t.fg.hsla();
        c.sidebar = t.sidebar.hsla();
        c.sidebar_foreground = t.fg.hsla();
        c.sidebar_border = t.border.hsla();
        c.sidebar_accent = t.selected_bg.hsla();
        c.sidebar_accent_foreground = t.fg.hsla();
        c.sidebar_primary = t.button_primary_bg.hsla();
        c.sidebar_primary_foreground = t.button_primary_fg.hsla();
        c.list = t.list_pane.hsla();
        c.list_even = t.list_pane.hsla();
        c.list_head = t.list_pane.hsla();
        c.list_hover = t.selected_bg.hsla();
        c.list_active = t.selected_bg.hsla();
        c.list_active_border = t.selected_border.hsla();
        c.title_bar = t.canvas.hsla();
        c.title_bar_border = t.border.hsla();
        c.window_border = t.border.hsla();

        c.success = t.success.hsla();
        c.success_hover = t.success.hsla();
        c.success_active = t.success.hsla();
        c.warning = t.warning.hsla();
        c.warning_hover = t.warning.hsla();
        c.warning_active = t.warning.hsla();
        c.danger = t.danger.hsla();
        c.danger_hover = t.danger.hsla();
        c.danger_active = t.danger.hsla();

        // 代码编辑器语法高亮只取语法高亮 token（G5b）。
        theme.highlight_theme = syntax::highlight_theme(t);
        theme.font_family = font::BODY.into();
        theme.mono_font_family = font::MONO.into();
        theme.radius = px(radius::ROW);
        theme.radius_lg = px(radius::CARD);
        theme.window_radius = px(radius::WINDOW);
        theme.focus_ring = true;
        let mut motion = MotionTokens::default();
        if reduced_motion {
            motion.duration_fast = Duration::ZERO;
            motion.duration_normal = Duration::ZERO;
            motion.duration_slow = Duration::ZERO;
        }
        theme.motion = motion;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preference_parses_settings_values() {
        assert_eq!(ThemePreference::parse("light"), ThemePreference::Light);
        assert_eq!(ThemePreference::parse("dark"), ThemePreference::Dark);
        assert_eq!(ThemePreference::parse("system"), ThemePreference::System);
        assert_eq!(ThemePreference::parse(""), ThemePreference::System);
        assert_eq!(ThemePreference::parse("Dark"), ThemePreference::System);
        for pref in [ThemePreference::Light, ThemePreference::Dark, ThemePreference::System] {
            assert_eq!(ThemePreference::parse(pref.as_setting()), pref);
        }
    }

    #[test]
    fn resolve_follows_system_only_for_system_preference() {
        use WindowAppearance::*;
        assert_eq!(resolve(ThemePreference::Light, Dark), Palette::Botanical);
        assert_eq!(resolve(ThemePreference::Dark, Light), Palette::Ember);
        assert_eq!(resolve(ThemePreference::System, Light), Palette::Botanical);
        assert_eq!(resolve(ThemePreference::System, VibrantLight), Palette::Botanical);
        assert_eq!(resolve(ThemePreference::System, Dark), Palette::Ember);
        assert_eq!(resolve(ThemePreference::System, VibrantDark), Palette::Ember);
    }

    #[test]
    fn toggle_switches_effective_palette() {
        assert_eq!(toggled(Palette::Botanical), ThemePreference::Dark);
        assert_eq!(toggled(Palette::Ember), ThemePreference::Light);
    }

    #[test]
    fn palettes_map_to_token_sets() {
        assert!(!Palette::Botanical.tokens().dark);
        assert!(Palette::Ember.tokens().dark);
    }
}
