//! 各窗口共用的确认对话框（契约 35“对话框”：Key 冲突选择、敏感导出确认）。
//!
//! 全部基于 gpui-kit 对话框：焦点在对话框内循环（focus trap），Esc 取消，确认按钮是唯一主按钮
//! （破坏性动作用危险样式）。文案只含计数与 Key，不含正文。备份导入 / 导出流程由
//! `settings-onboarding`（G6）的设置视图接入（`manager::settings::backup`）。

use std::rc::Rc;

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::ButtonVariant;
use gpui_kit::{App, Window};

use crate::probe;

/// Key 冲突时用户的选择（Tauri 版 `SettingsView` 导入预览）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictChoice {
    /// 用导入记录覆盖现有条目并导入。
    Overwrite,
    /// 取消：不导入任何内容。
    Cancel,
}

/// 冲突对话框正文：（可选的）导入预览摘要、数量、前若干个 Key（超出时以“…”结尾）与覆盖后果。
pub fn key_conflict_text(count: usize, keys: &[String], summary: Option<&str>) -> String {
    let mut listed = keys.join("、");
    if count > keys.len() {
        listed.push_str(" …");
    }
    let conflict = format!(
        "{count} 个 Key 与现有条目冲突：{listed}。选择“用导入记录覆盖并导入”会删除这些现有条目（含其文件）；选择“取消”则不导入任何内容。"
    );
    match summary {
        Some(summary) => format!("{summary}\n{conflict}"),
        None => conflict,
    }
}

/// 敏感导出确认正文（PRD 硬约束：包含敏感片段时必须二次确认）。
pub fn sensitive_export_text(sensitive: i64, templates: i64) -> String {
    format!(
        "库中有 {sensitive} 条敏感片段，备份文件中的正文可被任何人直接读取；备份还包含 {templates} 个文件模板的原文件。请确认存放位置安全。"
    )
}

/// Key 冲突选择对话框：取消 / 用导入记录覆盖（危险主按钮）。Esc 等同取消。
pub fn open_key_conflict_dialog(
    window: &mut Window,
    cx: &mut App,
    count: usize,
    keys: Vec<String>,
    summary: Option<&str>,
    on_choice: impl Fn(ConflictChoice, &mut Window, &mut App) + 'static,
) {
    probe::emit("dialog", &[("kind", &"key-conflict"), ("count", &count)]);
    let description = key_conflict_text(count, &keys, summary);
    let on_choice = Rc::new(on_choice);
    window.open_alert_dialog(cx, move |alert, _, _| {
        let ok = on_choice.clone();
        let cancel = on_choice.clone();
        alert
            .title("Key 冲突")
            .description(description.clone())
            .ok_text("用导入记录覆盖并导入")
            .ok_variant(ButtonVariant::Danger)
            .cancel_text("取消")
            .show_cancel(true)
            .on_ok(move |_, window, cx| {
                ok(ConflictChoice::Overwrite, window, cx);
                true
            })
            .on_cancel(move |_, window, cx| {
                cancel(ConflictChoice::Cancel, window, cx);
                true
            })
    });
}

/// 敏感导出确认对话框：取消 / 我已了解，继续导出（主按钮）。
pub fn open_sensitive_export_dialog(
    window: &mut Window,
    cx: &mut App,
    sensitive: i64,
    templates: i64,
    on_confirm: impl Fn(&mut Window, &mut App) + 'static,
) {
    probe::emit("dialog", &[("kind", &"sensitive-export"), ("count", &sensitive)]);
    let description = sensitive_export_text(sensitive, templates);
    let on_confirm = Rc::new(on_confirm);
    window.open_alert_dialog(cx, move |alert, _, _| {
        let confirm = on_confirm.clone();
        alert
            .title("备份将包含明文敏感内容")
            .description(description.clone())
            .ok_text("我已了解，继续导出")
            .cancel_text("取消")
            .show_cancel(true)
            .on_ok(move |_, window, cx| {
                confirm(window, cx);
                true
            })
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conflict_text_lists_keys_and_marks_truncation() {
        let keys = vec!["ngx".to_string(), "pw".to_string()];
        let text = key_conflict_text(2, &keys, None);
        assert!(text.starts_with("2 个 Key 与现有条目冲突：ngx、pw。"));
        assert!(text.contains("覆盖") && text.contains("不导入任何内容"));
        assert!(key_conflict_text(5, &keys, None).contains("ngx、pw …"));
        let with_summary = key_conflict_text(2, &keys, Some("zip 备份包：新增 1 条，更新 0 条。"));
        assert!(with_summary.starts_with("zip 备份包：新增 1 条，更新 0 条。\n2 个 Key"));
    }

    #[test]
    fn sensitive_export_text_has_counts_only() {
        assert_eq!(
            sensitive_export_text(2, 1),
            "库中有 2 条敏感片段，备份文件中的正文可被任何人直接读取；备份还包含 1 个文件模板的原文件。请确认存放位置安全。"
        );
    }
}
