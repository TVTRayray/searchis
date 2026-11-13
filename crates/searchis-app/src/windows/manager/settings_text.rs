//! 设置视图、备份流程与首次向导的纯逻辑与文案（无界面，便于单元测试）。
//!
//! 文案只含计数、大小、Key 与错误码，从不含片段正文或文件内容。

use searchis_core::error::AppError;
use searchis_core::model::{ExportOutcome, ExportPreview, ImportOutcome, ImportValidation};
use searchis_platform::capability::Capabilities;

use crate::theme::ThemePreference;

/// 字节数的人读形式（与 Tauri 版 `formatBytes` 一致）。
pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let value = bytes as f64;
    if bytes < 1024 {
        format!("{bytes} B")
    } else if value < KB * KB {
        format!("{:.1} KB", value / KB)
    } else if value < KB * KB * KB {
        format!("{:.1} MB", value / KB / KB)
    } else {
        format!("{:.2} GB", value / KB / KB / KB)
    }
}

/// 错误提示：`CODE：message`（Tauri 版 `errorText`）。
pub fn error_text(error: &AppError) -> String {
    if error.code.is_empty() {
        error.message.clone()
    } else {
        format!("{}：{}", error.code, error.message)
    }
}

/// 外观主题的展示名与说明（visual-foundation“主题展示名”）。
pub fn theme_label(theme: ThemePreference) -> (&'static str, &'static str) {
    match theme {
        ThemePreference::Light => ("浅色 植物", "米纸底 · 森林绿"),
        ThemePreference::Dark => ("深色 暖炭", "暖炭底 · 陶土色"),
        ThemePreference::System => ("跟随系统", "按系统明暗自动切换"),
    }
}

/// 设置页“当前渲染”一行。
pub fn rendered_label(dark: bool) -> &'static str {
    if dark { "深色 暖炭" } else { "浅色 植物" }
}

pub const MAX_RESULT_CHOICES: [i64; 5] = [5, 10, 20, 50, 100];

/// 回收站自动清理选项：设置值（`None` 为关闭）与展示名。
pub const TRASH_CHOICES: [(Option<i64>, &str); 4] =
    [(None, "关闭"), (Some(7), "7 天"), (Some(30), "30 天"), (Some(90), "90 天")];

pub fn trash_choice_value(days: Option<i64>) -> String {
    days.map(|d| d.to_string()).unwrap_or_default()
}

pub fn parse_trash_choice(value: &str) -> Option<i64> {
    value.parse().ok()
}

/// 全局快捷键更换失败时的说明：保留原值，并给出下一步。
pub fn shortcut_failure_text(error: &AppError, current: &str) -> String {
    format!("{}保留当前快捷键 {current}。", terminated(&error_text(error)))
}

fn terminated(text: &str) -> String {
    if text.ends_with(['。', '.', '！', '!']) { format!("{text} ") } else { format!("{text}。") }
}

/// 导出备份的默认文件名：`searchis-backup-YYYYMMDD-HHmmss.zip`（本地时间，PRD FR-DAT-01）。
pub fn backup_file_name(local: chrono::NaiveDateTime) -> String {
    format!("searchis-backup-{}.zip", local.format("%Y%m%d-%H%M%S"))
}

pub fn export_limit_text(preview: &ExportPreview) -> String {
    format!(
        "估算大小 {}（其中模板文件 {}），超过上限（backup.json ≤ 100 MB，压缩包 ≤ 1 GB）。请先清理部分模板文件后重试。",
        format_bytes(preview.estimated_size_bytes),
        format_bytes(preview.template_bytes)
    )
}

pub fn export_done_text(outcome: &ExportOutcome) -> String {
    format!(
        "已导出备份：{} 个条目，{} 个模板文件（{}）",
        outcome.snippet_count,
        outcome.template_count,
        format_bytes(outcome.size_bytes)
    )
}

/// 导入预览对话框正文（不含冲突部分，冲突由 Key 冲突对话框展示）。
pub fn import_preview_text(validation: &ImportValidation) -> String {
    let kind = if validation.backup_version == 2 { "zip 备份包" } else { "旧版 JSON 备份" };
    let mut text = format!(
        "{kind}：新增 {} 条，更新 {} 条；{} 个分组，{} 个文件模板。",
        validation.new_count, validation.update_count, validation.group_count, validation.template_count
    );
    if validation.conflict_count == 0 {
        text.push_str("没有 Key 冲突。");
    }
    text
}

pub fn import_done_text(outcome: &ImportOutcome) -> String {
    let mut parts = vec![format!("新增 {}", outcome.inserted), format!("更新 {}", outcome.updated)];
    if outcome.replaced > 0 {
        parts.push(format!("覆盖冲突 {}", outcome.replaced));
    }
    if outcome.skipped > 0 {
        parts.push(format!("跳过 {}", outcome.skipped));
    }
    if outcome.groups_added > 0 {
        parts.push(format!("新增分组 {}", outcome.groups_added));
    }
    format!("导入完成：{}", parts.join(" · "))
}

/// 导入失败：core 的导入是单事务，失败即回滚（文件操作也撤销），界面要明确说明。
pub fn import_failed_text(error: &AppError) -> String {
    format!("{}\n导入在一个事务中执行，失败已整体回滚：现有数据没有被修改。", error_text(error))
}

pub fn reset_done_text(count: i64) -> String {
    format!("已重置：写入 {count} 条示例片段，文件模板已清空")
}

pub const RESET_CONFIRM_TEXT: &str =
    "将清除当前所有片段、分组和文件模板（模板文件也会被删除），并写入内置示例数据。此操作不可撤销，建议先导出备份。";

pub const ABOUT_TEXT: &str =
    "面向 Arch Linux、KDE Plasma 6、Wayland 的本机加密文本片段检索、复制与快捷管理工具。";

pub const PORTAL_DIR_UNAVAILABLE: &str = "系统目录对话框不可用，请直接输入目录路径后点击“应用”。";
pub const PORTAL_FILE_UNAVAILABLE: &str =
    "无法打开系统文件对话框：xdg-desktop-portal 不可用或拒绝了请求。请安装并启动 xdg-desktop-portal-kde 后重试。";

// ---------------------------------------------------------------------------- 环境检查

/// 向导第 3 步的一行检测结果：名称、平台层实测值、是否满足、补充说明。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvRow {
    pub name: &'static str,
    pub value: String,
    pub ok: bool,
    pub note: Option<&'static str>,
}

fn available(ok: bool) -> String {
    if ok { "可用" } else { "不可用" }.to_string()
}

/// 平台层检测值 → 展示行。值全部来自 [`Capabilities`]，不含固定“可用”文案。
pub fn env_rows(caps: &Capabilities) -> Vec<EnvRow> {
    let arch = caps.distribution_id.as_deref() == Some("arch");
    let kde = caps.desktop.as_deref().is_some_and(|d| d.split(':').any(|p| p.eq_ignore_ascii_case("KDE")));
    let plasma = caps.plasma_version.as_deref().filter(|v| *v == "6" || v.starts_with("6."));
    let wayland = caps.session_type.as_deref() == Some("wayland");
    vec![
        EnvRow {
            name: "发行版",
            value: caps.distribution.clone().unwrap_or_else(|| "未检测到".into()),
            ok: arch,
            note: (!arch).then_some("V1 只支持 Arch Linux。"),
        },
        EnvRow {
            name: "KDE Plasma",
            value: match (&caps.desktop, &caps.plasma_version) {
                (Some(desktop), Some(version)) => format!("{desktop} {version}"),
                (Some(desktop), None) => desktop.clone(),
                (None, Some(version)) => format!("未知桌面 {version}"),
                (None, None) => "未检测到".into(),
            },
            ok: kde && plasma.is_some(),
            note: (!(kde && plasma.is_some())).then_some("V1 需要 KDE Plasma 6。"),
        },
        EnvRow {
            name: "显示协议",
            value: caps.session_type.clone().unwrap_or_else(|| "未检测到".into()),
            ok: wayland,
            note: (!wayland).then_some("V1 只支持 Wayland 会话。"),
        },
        EnvRow {
            name: "KGlobalAccel 全局快捷键",
            value: available(caps.kglobalaccel),
            ok: caps.kglobalaccel,
            note: (!caps.kglobalaccel).then_some("全局快捷键不可用；仍可从托盘或命令行呼出检索窗口。"),
        },
        EnvRow {
            name: "剪贴板 ext_data_control_v1",
            value: available(caps.data_control),
            ok: caps.data_control,
            note: (!caps.data_control).then_some("复制到剪贴板可能失败。"),
        },
        EnvRow {
            name: "检索窗口 wlr-layer-shell",
            value: available(caps.layer_shell),
            ok: caps.layer_shell,
            note: (!caps.layer_shell).then_some("检索窗口无法显示为覆盖层。"),
        },
        EnvRow {
            name: "按键注入 KWin fake_input",
            value: if caps.fake_input {
                format!("可用（{}）", if caps.fake_input_method == "paster-probe" { "实测注入设备" } else { "协议可见" })
            } else {
                "不可用或未授权".into()
            },
            ok: caps.fake_input,
            note: (!caps.fake_input).then_some("自动粘贴将退化为仅复制。"),
        },
        EnvRow {
            name: "系统托盘 StatusNotifier",
            value: available(caps.tray_watcher),
            ok: caps.tray_watcher,
            note: (!caps.tray_watcher).then_some("托盘不可用不影响使用；服务恢复后会自动重新注册。"),
        },
    ]
}

/// 环境检查底部的总体说明。
pub fn env_summary(caps: &Capabilities) -> String {
    if !caps.meets_baseline() {
        "当前环境不符合 V1 支持基线（Arch Linux + KDE Plasma 6 + Wayland），不承诺自动粘贴可用。".into()
    } else if !caps.fake_input {
        "环境符合 V1 支持基线，但按键注入不可用：自动粘贴将退化为仅复制并关闭。".into()
    } else {
        "环境符合 V1 支持基线，自动粘贴可用。".into()
    }
}

// ---------------------------------------------------------------------------- 向导进度

pub const ONBOARDING_STEPS: i32 = 6;

/// 向导完成状态（`onboardingCompletedAt`）：空为未开始；`step:N` 是未完成进度（core 约定）；
/// 其他值（时间戳）才是完成。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnboardingState {
    Pending { step: i32 },
    Done,
}

pub fn onboarding_state(completed_at: Option<&str>) -> OnboardingState {
    match completed_at {
        None => OnboardingState::Pending { step: 1 },
        Some(value) => match value.strip_prefix("step:") {
            Some(step) => OnboardingState::Pending {
                step: step.parse::<i32>().map_or(1, |n| n.clamp(1, ONBOARDING_STEPS)),
            },
            None if value.is_empty() => OnboardingState::Pending { step: 1 },
            None => OnboardingState::Done,
        },
    }
}

/// 向导默认示例（Tauri 版向导）。
pub const DEMO_KEY: &str = "hello-searchis";
pub const DEMO_TITLE: &str = "问候名片";
pub const DEMO_CONTENT: &str = "你好！很高兴认识你。这是我通过 Searchis 快速粘贴的第一条文本片段！";

#[cfg(test)]
mod tests {
    use super::*;

    fn caps() -> Capabilities {
        Capabilities {
            distribution: Some("Arch Linux".into()),
            distribution_id: Some("arch".into()),
            desktop: Some("KDE".into()),
            plasma_version: Some("6.8.1".into()),
            session_type: Some("wayland".into()),
            kglobalaccel: true,
            data_control: true,
            layer_shell: true,
            fake_input: true,
            fake_input_method: "paster-probe",
            tray_watcher: true,
        }
    }

    #[test]
    fn bytes_match_the_tauri_formatting() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(1023), "1023 B");
        assert_eq!(format_bytes(1536), "1.5 KB");
        assert_eq!(format_bytes(5 * 1024 * 1024), "5.0 MB");
        assert_eq!(format_bytes(3 * 1024 * 1024 * 1024), "3.00 GB");
    }

    #[test]
    fn theme_names_follow_visual_foundation() {
        assert_eq!(theme_label(ThemePreference::Light).0, "浅色 植物");
        assert_eq!(theme_label(ThemePreference::Dark).0, "深色 暖炭");
        assert_eq!(theme_label(ThemePreference::System).0, "跟随系统");
    }

    #[test]
    fn backup_name_uses_local_time_with_seconds() {
        let at = |y, mo, d, h, mi, sec| {
            chrono::NaiveDate::from_ymd_opt(y, mo, d).unwrap().and_hms_opt(h, mi, sec).unwrap()
        };
        assert_eq!(backup_file_name(at(2026, 11, 13, 9, 5, 7)), "searchis-backup-20261113-090507.zip");
        assert_eq!(backup_file_name(at(2024, 2, 29, 23, 59, 59)), "searchis-backup-20240229-235959.zip");
    }

    #[test]
    fn environment_rows_show_measured_values_and_degradation() {
        let rows = env_rows(&caps());
        assert!(rows.iter().all(|r| r.ok && r.note.is_none()));
        let fake = rows.iter().find(|r| r.name.contains("fake_input")).unwrap();
        assert_eq!(fake.value, "可用（实测注入设备）");
        assert_eq!(env_summary(&caps()), "环境符合 V1 支持基线，自动粘贴可用。");

        let mut missing = caps();
        missing.fake_input = false;
        let rows = env_rows(&missing);
        let fake = rows.iter().find(|r| r.name.contains("fake_input")).unwrap();
        assert!(!fake.ok);
        assert_eq!(fake.value, "不可用或未授权");
        assert_eq!(fake.note, Some("自动粘贴将退化为仅复制。"));
        assert!(env_summary(&missing).contains("退化为仅复制"));
        assert!(!env_summary(&missing).contains("自动粘贴可用"));
    }

    #[test]
    fn unsupported_environment_shows_detected_values_and_baseline() {
        let mut other = caps();
        other.distribution = Some("Ubuntu 24.04".into());
        other.distribution_id = Some("ubuntu".into());
        other.session_type = Some("x11".into());
        let rows = env_rows(&other);
        assert_eq!(rows[0].value, "Ubuntu 24.04");
        assert!(!rows[0].ok && !rows[2].ok);
        assert_eq!(rows[2].value, "x11");
        assert!(env_summary(&other).contains("Arch Linux + KDE Plasma 6 + Wayland"));
    }

    #[test]
    fn onboarding_state_resumes_from_saved_step() {
        assert_eq!(onboarding_state(None), OnboardingState::Pending { step: 1 });
        assert_eq!(onboarding_state(Some("step:4")), OnboardingState::Pending { step: 4 });
        assert_eq!(onboarding_state(Some("step:99")), OnboardingState::Pending { step: 6 });
        assert_eq!(onboarding_state(Some("step:x")), OnboardingState::Pending { step: 1 });
        assert_eq!(onboarding_state(Some("2026-11-12T00:00:00Z")), OnboardingState::Done);
    }

    #[test]
    fn import_texts_carry_counts_only() {
        let validation = ImportValidation {
            valid: true,
            snippet_count: 3,
            settings_present: true,
            schema_version: 1,
            errors: vec![],
            import_token: "t".into(),
            backup_version: 2,
            group_count: 2,
            template_count: 1,
            new_count: 2,
            update_count: 1,
            conflict_count: 0,
            conflict_keys: vec![],
        };
        assert_eq!(
            import_preview_text(&validation),
            "zip 备份包：新增 2 条，更新 1 条；2 个分组，1 个文件模板。没有 Key 冲突。"
        );
        let outcome = ImportOutcome { inserted: 2, updated: 1, replaced: 1, skipped: 0, groups_added: 2 };
        assert_eq!(import_done_text(&outcome), "导入完成：新增 2 · 更新 1 · 覆盖冲突 1 · 新增分组 2");
    }

    #[test]
    fn import_failure_states_the_rollback() {
        let text = import_failed_text(&AppError::new("IMPORT_FAILED", "写入失败。"));
        assert!(text.starts_with("IMPORT_FAILED：写入失败。"));
        assert!(text.contains("整体回滚") && text.contains("没有被修改"));
    }

    #[test]
    fn shortcut_failure_keeps_the_previous_value() {
        let error = AppError::new("SHORTCUT_CONFLICT", "该快捷键已被其他程序占用");
        assert_eq!(
            shortcut_failure_text(&error, "Alt+O"),
            "SHORTCUT_CONFLICT：该快捷键已被其他程序占用。保留当前快捷键 Alt+O。"
        );
    }

    #[test]
    fn trash_choices_round_trip() {
        for (days, _) in TRASH_CHOICES {
            assert_eq!(parse_trash_choice(&trash_choice_value(days)), days);
        }
    }
}
