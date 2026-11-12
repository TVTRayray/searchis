//! 检索窗口按键语义（PRD FR-PCK-02 v0.4；System Spec `formatted-copy-export`“快搜窗口按条目类型的
//! 按键语义”）。纯函数：按键 → 键盘命令 → 按选中条目类型解析出的动作，便于无界面单元测试。

/// 结果条目类型（core `SearchResultItem.kind`：`text` / `file`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    Text,
    File,
}

impl ItemKind {
    pub fn of(kind: &str) -> Self {
        if kind == "file" { ItemKind::File } else { ItemKind::Text }
    }
}

/// 按下的键（gpui `Keystroke` 的子集，便于测试构造）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct KeyPress<'a> {
    pub key: &'a str,
    pub control: bool,
    pub shift: bool,
    pub alt: bool,
    pub platform: bool,
}

/// 检索窗口拦截的键盘命令（与条目类型无关）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyCommand {
    Close,
    /// 上下移动一项（-1 / +1），不越过列表边界。
    Move(i32),
    /// Enter：文本复制 / 文件带格式复制。
    Primary,
    /// Ctrl+Enter（`None`，当前选中）或 Ctrl+1～9（第 N 条，0 起）：复制并自动粘贴。
    AutoPaste(Option<usize>),
    /// Shift+Enter：导出（仅文件模板）。
    Export,
    /// Ctrl+O：用默认软件打开（仅文件模板）。
    Open,
    /// Ctrl+E：在管理窗口打开当前条目。
    Edit,
    /// Ctrl+N：以当前查询词预填 Key 新建文本片段。
    NewFromQuery,
}

/// 把按键映射为检索窗口命令；返回 `None` 时按键交给输入框（正常编辑文字）。
///
/// `composing` 为输入法组合态（输入框有 marked text）：此时一律不拦截，Enter、上下、
/// 数字等都交给输入法（PRD E-16、AC-12）。
pub fn command_for(press: KeyPress<'_>, composing: bool) -> Option<KeyCommand> {
    if composing || press.alt || press.platform {
        return None;
    }
    let KeyPress { key, control, shift, .. } = press;
    match (key, control, shift) {
        ("escape", false, false) => Some(KeyCommand::Close),
        ("up", false, false) | ("k", true, false) => Some(KeyCommand::Move(-1)),
        ("down", false, false) | ("j", true, false) => Some(KeyCommand::Move(1)),
        ("enter", false, false) => Some(KeyCommand::Primary),
        ("enter", false, true) => Some(KeyCommand::Export),
        ("enter", true, false) => Some(KeyCommand::AutoPaste(None)),
        ("o", true, false) => Some(KeyCommand::Open),
        ("e", true, false) => Some(KeyCommand::Edit),
        ("n", true, false) => Some(KeyCommand::NewFromQuery),
        (digit, true, false) => match digit.as_bytes() {
            [d @ b'1'..=b'9'] => Some(KeyCommand::AutoPaste(Some((d - b'1') as usize))),
            _ => None,
        },
        _ => None,
    }
}

/// 对一个条目执行的动作。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemAction {
    /// 文本片段仅复制，成功后关闭。
    CopyText,
    /// 文本片段复制并自动粘贴（受 `autoPaste` 设置约束）。
    PasteText,
    /// 文件模板带格式复制；`auto_paste` 时并自动粘贴。
    FormatCopy { auto_paste: bool },
    /// 文件模板导出副本，窗口保持打开。
    Export,
    /// 文件模板用默认软件打开（不计数，成功后关闭）。
    Open,
    /// 在管理窗口打开该条目。
    Edit,
}

/// 按条目类型解析动作；`None` 表示该类型下此键无操作（如文本片段的 Shift+Enter）。
pub fn item_action(command: KeyCommand, kind: ItemKind) -> Option<ItemAction> {
    use ItemKind::{File, Text};
    match (command, kind) {
        (KeyCommand::Primary, Text) => Some(ItemAction::CopyText),
        (KeyCommand::Primary, File) => Some(ItemAction::FormatCopy { auto_paste: false }),
        (KeyCommand::AutoPaste(_), Text) => Some(ItemAction::PasteText),
        (KeyCommand::AutoPaste(_), File) => Some(ItemAction::FormatCopy { auto_paste: true }),
        (KeyCommand::Export, File) => Some(ItemAction::Export),
        (KeyCommand::Open, File) => Some(ItemAction::Open),
        (KeyCommand::Edit, _) => Some(ItemAction::Edit),
        _ => None,
    }
}

/// 底栏提示（随选中条目类型切换，与 Tauri 版 `TEXT_HINTS` / `FILE_HINTS` 一致）。
pub fn footer_hints(kind: ItemKind) -> &'static [(&'static str, &'static str)] {
    const TEXT: &[(&str, &str)] = &[
        ("复制", "↵"),
        ("粘贴", "Ctrl+↵"),
        ("编辑", "Ctrl+E"),
        ("关闭", "Esc"),
    ];
    const FILE: &[(&str, &str)] = &[
        ("带格式复制", "↵"),
        ("粘贴", "Ctrl+↵"),
        ("导出", "Shift+↵"),
        ("打开", "Ctrl+O"),
        ("编辑", "Ctrl+E"),
        ("关闭", "Esc"),
    ];
    match kind {
        ItemKind::Text => TEXT,
        ItemKind::File => FILE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(key: &str) -> KeyPress<'_> {
        KeyPress { key, ..Default::default() }
    }
    fn ctrl(key: &str) -> KeyPress<'_> {
        KeyPress { key, control: true, ..Default::default() }
    }
    fn shift(key: &str) -> KeyPress<'_> {
        KeyPress { key, shift: true, ..Default::default() }
    }

    #[test]
    fn navigation_keys() {
        assert_eq!(command_for(key("up"), false), Some(KeyCommand::Move(-1)));
        assert_eq!(command_for(key("down"), false), Some(KeyCommand::Move(1)));
        assert_eq!(command_for(ctrl("k"), false), Some(KeyCommand::Move(-1)));
        assert_eq!(command_for(ctrl("j"), false), Some(KeyCommand::Move(1)));
        assert_eq!(command_for(key("escape"), false), Some(KeyCommand::Close));
    }

    #[test]
    fn plain_letters_digits_and_editing_keys_go_to_the_input() {
        for k in ["j", "k", "a", "1", "9", "left", "right", "backspace", "space", "home"] {
            assert_eq!(command_for(key(k), false), None, "{k}");
        }
        assert_eq!(command_for(ctrl("0"), false), None);
        assert_eq!(command_for(ctrl("a"), false), None, "Ctrl+A stays select-all");
        assert_eq!(command_for(ctrl("v"), false), None, "Ctrl+V stays paste-into-input");
        assert_eq!(command_for(KeyPress { key: "enter", alt: true, ..Default::default() }, false), None);
    }

    #[test]
    fn ctrl_digits_select_rows_one_to_nine() {
        assert_eq!(command_for(ctrl("1"), false), Some(KeyCommand::AutoPaste(Some(0))));
        assert_eq!(command_for(ctrl("9"), false), Some(KeyCommand::AutoPaste(Some(8))));
    }

    #[test]
    fn composition_hands_every_key_to_the_input_method() {
        for press in [key("enter"), ctrl("enter"), shift("enter"), key("up"), key("down"), ctrl("1"), ctrl("o"), ctrl("j"), key("escape")] {
            assert_eq!(command_for(press, true), None, "{press:?}");
        }
    }

    #[test]
    fn text_snippet_semantics() {
        let text = ItemKind::Text;
        assert_eq!(item_action(KeyCommand::Primary, text), Some(ItemAction::CopyText));
        assert_eq!(item_action(KeyCommand::AutoPaste(None), text), Some(ItemAction::PasteText));
        assert_eq!(item_action(KeyCommand::AutoPaste(Some(2)), text), Some(ItemAction::PasteText));
        assert_eq!(item_action(KeyCommand::Export, text), None);
        assert_eq!(item_action(KeyCommand::Open, text), None);
        assert_eq!(item_action(KeyCommand::Edit, text), Some(ItemAction::Edit));
    }

    #[test]
    fn file_template_semantics() {
        let file = ItemKind::File;
        assert_eq!(item_action(KeyCommand::Primary, file), Some(ItemAction::FormatCopy { auto_paste: false }));
        assert_eq!(item_action(KeyCommand::AutoPaste(None), file), Some(ItemAction::FormatCopy { auto_paste: true }));
        assert_eq!(item_action(KeyCommand::AutoPaste(Some(0)), file), Some(ItemAction::FormatCopy { auto_paste: true }));
        assert_eq!(item_action(KeyCommand::Export, file), Some(ItemAction::Export));
        assert_eq!(item_action(KeyCommand::Open, file), Some(ItemAction::Open));
        assert_eq!(item_action(KeyCommand::Edit, file), Some(ItemAction::Edit));
    }

    #[test]
    fn footer_hints_switch_with_kind() {
        let labels = |kind| footer_hints(kind).iter().map(|(l, k)| format!("{l} {k}")).collect::<Vec<_>>().join(" / ");
        assert_eq!(labels(ItemKind::Text), "复制 ↵ / 粘贴 Ctrl+↵ / 编辑 Ctrl+E / 关闭 Esc");
        assert_eq!(
            labels(ItemKind::File),
            "带格式复制 ↵ / 粘贴 Ctrl+↵ / 导出 Shift+↵ / 打开 Ctrl+O / 编辑 Ctrl+E / 关闭 Esc"
        );
        assert_eq!(ItemKind::of("file"), ItemKind::File);
        assert_eq!(ItemKind::of("text"), ItemKind::Text);
    }
}
