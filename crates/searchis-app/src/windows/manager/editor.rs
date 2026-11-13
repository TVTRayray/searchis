//! 文本片段正文编辑器的配置（契约 35 / `groups-language` Delta）：gpui-kit 代码编辑器，按片段语言
//! 用 tree-sitter 高亮（`ini`、`plain` 按纯文本）；无行号、无折叠、不自动补全括号，软换行；
//! Tab 缩进两个空格（与 Tauri 版 CodeMirror `indentWithTab` 一致）；撤销 / 重做、粘贴与输入法由
//! gpui-kit 编辑器提供。编辑器按字节保存正文：`set_value` 后 `value` 与原文逐字节一致（含 `\r\n`、`\r`）。

use gpui_kit::component::input::EditorState;
use gpui_kit::{Context, Window};

/// 新建片段正文编辑器状态（管理窗口与 UI 测试共用同一配置）。
pub fn snippet_editor(language: &str, window: &mut Window, cx: &mut Context<EditorState>) -> EditorState {
    EditorState::new(window, cx)
        .language(language.to_owned())
        .line_number(false)
        .folding(false)
        .searchable(false)
        .auto_close(false)
        .soft_wrap(true)
        .placeholder("在此输入需要快速粘贴的任意文本片段...")
}
