//! 快捷键速查对话框（System Spec `settings-backup`“快捷键速查”）：按窗口与条目类型分组，
//! 管理窗口的键位直接取自 [`keys::SHORTCUTS`]（人工确认的清单），检索窗口的键位与其
//! `quick_search::keys` 一致。Esc 关闭。

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::{App, FontWeight, InteractiveElement as _, ParentElement, StatefulInteractiveElement as _, Styled, Window, div, px};

use super::keys::SHORTCUTS;
use crate::probe;
use crate::style::{self, ButtonTier};
use crate::theme::active_tokens;

/// 速查中的一组键位。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortcutGroup {
    pub title: &'static str,
    pub items: Vec<(&'static str, &'static str)>,
}

/// 检索窗口的键位（`quick_search::keys::command_for` 的全部绑定）。
const QUICK_GENERAL: &[(&str, &str)] = &[
    ("Alt + O", "全局呼出 / 隐藏检索窗口"),
    ("↑ / ↓ 或 Ctrl + J / K", "在匹配结果中上下移动选中项"),
    ("Ctrl + E", "在管理窗口中编辑当前选中的条目"),
    ("Ctrl + N", "以当前输入的搜索词作为 Key 新建文本片段"),
    ("Esc", "关闭检索窗口"),
];
const QUICK_TEXT: &[(&str, &str)] = &[
    ("Enter (↵)", "复制到剪贴板并关闭窗口"),
    ("Ctrl + Enter", "复制并自动粘贴到原窗口（可在设置中关闭自动粘贴）"),
    ("Ctrl + 1～9", "复制并自动粘贴对应序号的条目"),
];
const QUICK_FILE: &[(&str, &str)] = &[
    ("Enter (↵)", "带格式复制（可直接粘贴到 WPS、文件管理器等）并关闭窗口"),
    ("Ctrl + Enter", "带格式复制并自动粘贴到原窗口"),
    ("Shift + Enter", "导出一份副本到导出目录，窗口保持打开"),
    ("Ctrl + O", "用默认软件打开文件并关闭窗口"),
    ("Ctrl + 1～9", "带格式复制并自动粘贴对应序号的文件模板"),
];

/// 管理窗口键位的分组：`SHORTCUTS` 中每一项恰好属于其中一组（单元测试保证）。
const MANAGER_NAVIGATION: &[&str] = &[
    "Alt + O",
    "Ctrl + F",
    "↑ / ↓ 或 Ctrl + J / K",
    "Enter (↵)",
    "Ctrl + 1～4",
    "Ctrl + T",
    "Ctrl + [ / ]",
    "Ctrl + / 或 F1",
    "Esc",
];
const MANAGER_TEXT: &[&str] = &[
    "Ctrl + N",
    "Ctrl + E",
    "Ctrl + S",
    "Esc，Tab",
    "Ctrl + Shift + C",
    "Ctrl + Shift + H",
    "Delete",
    "Ctrl + R",
    "Ctrl + Shift + Delete",
];
const MANAGER_FILE: &[&str] = &[
    "Ctrl + O",
    "Ctrl + Shift + O",
    "Ctrl + Shift + E",
    "Ctrl + I",
    "Ctrl + Shift + M / X",
];
const MANAGER_GROUP: &[&str] = &["Ctrl + Shift + N", "F2", "Shift + Delete"];

fn manager_items(keys: &[&str]) -> Vec<(&'static str, &'static str)> {
    keys.iter()
        .filter_map(|key| SHORTCUTS.iter().copied().find(|(k, _)| k == key))
        .collect()
}

/// 全部分组：检索窗口（通用 / 文本片段 / 文件模板）与管理窗口（导航 / 文本片段 / 文件模板 / 分组）。
pub fn groups() -> Vec<ShortcutGroup> {
    vec![
        ShortcutGroup { title: "检索窗口 · 通用", items: QUICK_GENERAL.to_vec() },
        ShortcutGroup { title: "检索窗口 · 文本片段", items: QUICK_TEXT.to_vec() },
        ShortcutGroup { title: "检索窗口 · 文件模板", items: QUICK_FILE.to_vec() },
        ShortcutGroup { title: "管理窗口 · 通用与导航", items: manager_items(MANAGER_NAVIGATION) },
        ShortcutGroup { title: "管理窗口 · 文本片段", items: manager_items(MANAGER_TEXT) },
        ShortcutGroup { title: "管理窗口 · 文件模板", items: manager_items(MANAGER_FILE) },
        ShortcutGroup { title: "管理窗口 · 分组", items: manager_items(MANAGER_GROUP) },
    ]
}

/// 打开速查对话框（对话框已打开时不重复打开）。
pub fn open(window: &mut Window, cx: &mut App) {
    if window.has_active_dialog(cx) {
        return;
    }
    let groups = groups();
    probe::emit(
        "dialog",
        &[("kind", &"shortcuts"), ("groups", &groups.len()), ("items", &groups.iter().map(|g| g.items.len()).sum::<usize>())],
    );
    window.open_dialog(cx, move |dialog, _, cx| {
        let t = active_tokens(cx);
        let mut list = div()
            .id("shortcuts-scroll")
            .flex()
            .flex_col()
            .gap(px(16.))
            .max_h(px(480.))
            .overflow_y_scroll()
            .pr(px(6.));
        for group in &groups {
            let mut block = div().flex().flex_col().child(
                div()
                    .pb(px(6.))
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.fg.hsla())
                    .child(group.title),
            );
            for (keys, description) in &group.items {
                block = block.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(12.))
                        .py(px(6.))
                        .border_b_1()
                        .border_color(t.border.hsla())
                        .text_size(px(12.5))
                        .child(div().min_w_0().text_color(t.fg_secondary.hsla()).child(*description))
                        .child(style::kbd(*keys, cx)),
                );
            }
            list = list.child(block);
        }
        dialog
            .title("键盘快捷键速查")
            .w(px(640.))
            .child(list)
            .footer(
                DialogFooter::new().child(
                    style::button("shortcuts-close", ButtonTier::Secondary, cx)
                        .label("关闭（Esc）")
                        .on_click(|_, window, cx| window.close_dialog(cx)),
                ),
            )
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_manager_binding_is_listed_exactly_once() {
        let listed: Vec<(&str, &str)> = groups().into_iter().skip(3).flat_map(|g| g.items).collect();
        assert_eq!(listed.len(), SHORTCUTS.len(), "分组遗漏或重复了 SHORTCUTS 中的键位");
        for entry in SHORTCUTS {
            assert_eq!(listed.iter().filter(|item| *item == entry).count(), 1, "{entry:?}");
        }
    }

    #[test]
    fn quick_search_groups_split_by_item_kind() {
        let groups = groups();
        assert_eq!(groups[1].title, "检索窗口 · 文本片段");
        assert_eq!(groups[2].title, "检索窗口 · 文件模板");
        assert!(groups[2].items.iter().any(|(k, _)| *k == "Shift + Enter"));
        assert!(!groups[1].items.iter().any(|(k, _)| *k == "Shift + Enter"));
    }

    #[test]
    fn quick_search_bindings_listed_are_implemented() {
        use crate::windows::quick_search::keys::{KeyCommand, KeyPress, command_for};
        let press = |key, control, shift| command_for(KeyPress { key, control, shift, ..Default::default() }, false);
        assert_eq!(press("escape", false, false), Some(KeyCommand::Close));
        assert_eq!(press("down", false, false), Some(KeyCommand::Move(1)));
        assert_eq!(press("k", true, false), Some(KeyCommand::Move(-1)));
        assert_eq!(press("enter", false, false), Some(KeyCommand::Primary));
        assert_eq!(press("enter", true, false), Some(KeyCommand::AutoPaste(None)));
        assert_eq!(press("enter", false, true), Some(KeyCommand::Export));
        assert_eq!(press("1", true, false), Some(KeyCommand::AutoPaste(Some(0))));
        assert_eq!(press("9", true, false), Some(KeyCommand::AutoPaste(Some(8))));
        assert_eq!(press("o", true, false), Some(KeyCommand::Open));
        assert_eq!(press("e", true, false), Some(KeyCommand::Edit));
        assert_eq!(press("n", true, false), Some(KeyCommand::NewFromQuery));
        // 速查里列出的检索窗口键位恰好是这些（Alt + O 是全局快捷键，不在窗口内按键表里）。
        let listed: usize = groups().iter().take(3).map(|g| g.items.len()).sum();
        assert_eq!(listed, 13);
    }

    #[test]
    fn reveal_shortcut_says_hide_not_conceal() {
        let reveal = SHORTCUTS.iter().find(|(k, _)| *k == "Ctrl + Shift + H").unwrap();
        assert_eq!(reveal.1, "显示 / 隐藏敏感正文");
        assert!(!SHORTCUTS.iter().any(|(_, d)| d.contains("隐蔽")));
        // 详情/编辑里的按钮、遮挡面板与无障碍标签同样统一为“隐藏”。
        for source in [include_str!("detail.rs"), include_str!("detail_text.rs"), include_str!("editing.rs")] {
            assert!(!source.contains("隐蔽"));
        }
        assert!(include_str!("detail_text.rs").contains("已安全隐藏"));
        assert!(include_str!("detail.rs").contains("敏感文本正文已隐藏"));
    }
}
