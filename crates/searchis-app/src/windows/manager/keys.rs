//! 管理窗口键盘语义（PRD FR-MGT、System Spec `manager-window`“管理窗口键盘操作”）。
//! 纯函数：按键 + 焦点区域 → 命令，便于无界面单元测试。
//!
//! 与 Tauri 版快捷键速查保持一致的部分：`↑`/`↓`、`Ctrl+J`/`Ctrl+K` 移动选中项，`Ctrl+N` 新建，
//! `Ctrl+E` 编辑当前条目，`Esc` 取消，`Alt+O` 呼出检索窗口（Tauri 版 `App.tsx` 的窗口内处理）。
//! 管理窗口特有：`Ctrl+F` 聚焦搜索框、`Enter` 打开详情、`Delete` 放入回收站、`Ctrl+1`～`4` 切换视图、
//! `Ctrl+/` 或 `F1` 打开快捷键速查。输入法组合态一律不拦截（E-16）。
//! G5b 编辑与文件模板：`Ctrl+S` 保存、`Ctrl+Shift+N` 新建分组、`F2` 重命名或移动当前分组、
//! `Shift+Delete` 删除当前分组、`Ctrl+I` 导入文件、`Ctrl+Shift+M` / `Ctrl+Shift+X` 新建空白 md / xlsx、
//! `Ctrl+O` 打开文件模板、`Ctrl+Shift+O` 打开方式、`Ctrl+Shift+E` 导出、`Ctrl+Shift+C` 复制
//! （文件模板为带格式复制）、`Ctrl+Shift+H` 显示 / 隐藏敏感正文。

use crate::windows::quick_search::keys::KeyPress;

/// 键盘焦点所在区域。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusArea {
    /// 中栏搜索框（单行输入）。
    Search,
    /// 右栏表单输入：除组合键外一切交给输入控件。
    Detail,
    /// 列表、左栏或窗口本身：没有文字输入。
    Other,
}

/// 左栏固定视图（`Ctrl+1`～`4`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuickView {
    All,
    Pinned,
    Recent,
    Trash,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManagerKey {
    FocusSearch,
    /// 上下移动一项（-1 / +1），不越过列表边界。
    Move(i32),
    /// Enter：打开所选条目的详情。
    Open,
    /// Ctrl+N：新建文本片段。
    New,
    /// Ctrl+E：编辑所选条目（右栏进入编辑）。
    Edit,
    /// Delete：所选条目放入回收站；回收站视图中为彻底删除（需确认）。
    Delete,
    /// Ctrl+Shift+Delete：清空回收站（回收站视图，需确认）。
    EmptyTrash,
    /// Ctrl+R：恢复回收站中所选条目（其他视图无效）。
    Restore,
    View(QuickView),
    /// Ctrl+T：类型筛选 全部 → 文本 → 文件 循环。
    CycleType,
    /// Ctrl+[ / Ctrl+]：按左栏自上而下的顺序切换到上 / 下一个视图（含分组与标签）。
    StepView(i32),
    Shortcuts,
    /// Alt+O：呼出检索窗口。
    QuickSearch,
    /// Esc：清除搜索词 / 失焦 / 关闭提示。
    Escape,
    /// Ctrl+S：保存右栏表单。
    Save,
    /// Ctrl+Shift+N：新建分组（分组视图中为其子分组）。
    NewGroup,
    /// F2：重命名或移动当前分组视图的分组。
    EditGroup,
    /// Shift+Delete：删除当前分组视图的分组（预览后确认）。
    DeleteGroup,
    /// Ctrl+I：从系统文件选择对话框导入文件模板。
    Import,
    /// Ctrl+Shift+M / Ctrl+Shift+X：新建空白 md / xlsx。
    NewMarkdown,
    NewXlsx,
    /// Ctrl+O：用默认应用打开所选文件模板。
    OpenFile,
    /// Ctrl+Shift+O：打开方式。
    OpenWith,
    /// Ctrl+Shift+E：导出所选文件模板。
    Export,
    /// Ctrl+Shift+C：复制所选文本片段 / 带格式复制所选文件模板。
    Copy,
    /// Ctrl+Shift+H：显示或隐藏敏感正文。
    Reveal,
}

/// 探针里的命令名（不含用户数据）。
pub fn name(key: ManagerKey) -> &'static str {
    match key {
        ManagerKey::FocusSearch => "focus-search",
        ManagerKey::Move(_) => "move",
        ManagerKey::Open => "open",
        ManagerKey::New => "new",
        ManagerKey::Edit => "edit",
        ManagerKey::Delete => "delete",
        ManagerKey::Restore => "restore",
        ManagerKey::EmptyTrash => "empty-trash",
        ManagerKey::View(_) => "view",
        ManagerKey::StepView(_) => "step-view",
        ManagerKey::CycleType => "cycle-type",
        ManagerKey::Shortcuts => "shortcuts",
        ManagerKey::QuickSearch => "quick-search",
        ManagerKey::Escape => "escape",
        ManagerKey::Save => "save",
        ManagerKey::NewGroup => "new-group",
        ManagerKey::EditGroup => "edit-group",
        ManagerKey::DeleteGroup => "delete-group",
        ManagerKey::Import => "import",
        ManagerKey::NewMarkdown => "new-md",
        ManagerKey::NewXlsx => "new-xlsx",
        ManagerKey::OpenFile => "open-file",
        ManagerKey::OpenWith => "open-with",
        ManagerKey::Export => "export",
        ManagerKey::Copy => "copy",
        ManagerKey::Reveal => "reveal",
    }
}

pub fn command_for(press: KeyPress<'_>, area: FocusArea, composing: bool) -> Option<ManagerKey> {
    if composing || press.platform {
        return None;
    }
    let KeyPress { key, control, shift, alt, .. } = press;
    if alt {
        return (key == "o" && !control && !shift).then_some(ManagerKey::QuickSearch);
    }
    if key == "f1" && !control && !shift {
        return Some(ManagerKey::Shortcuts);
    }
    if key == "f2" && !control && !shift {
        return Some(ManagerKey::EditGroup);
    }
    if control && shift {
        return match key {
            "delete" => Some(ManagerKey::EmptyTrash),
            "n" => Some(ManagerKey::NewGroup),
            "m" => Some(ManagerKey::NewMarkdown),
            "x" => Some(ManagerKey::NewXlsx),
            "o" => Some(ManagerKey::OpenWith),
            "e" => Some(ManagerKey::Export),
            "c" => Some(ManagerKey::Copy),
            "h" => Some(ManagerKey::Reveal),
            _ => None,
        };
    }
    if shift && key == "delete" && area == FocusArea::Other {
        return Some(ManagerKey::DeleteGroup);
    }
    if control && !shift {
        return match key {
            "s" => Some(ManagerKey::Save),
            "i" => Some(ManagerKey::Import),
            "o" => Some(ManagerKey::OpenFile),
            "n" => Some(ManagerKey::New),
            "e" => Some(ManagerKey::Edit),
            "f" => Some(ManagerKey::FocusSearch),
            "r" => Some(ManagerKey::Restore),
            "/" => Some(ManagerKey::Shortcuts),
            "t" => Some(ManagerKey::CycleType),
            "[" => Some(ManagerKey::StepView(-1)),
            "]" => Some(ManagerKey::StepView(1)),
            "1" => Some(ManagerKey::View(QuickView::All)),
            "2" => Some(ManagerKey::View(QuickView::Pinned)),
            "3" => Some(ManagerKey::View(QuickView::Recent)),
            "4" => Some(ManagerKey::View(QuickView::Trash)),
            "k" if area != FocusArea::Detail => Some(ManagerKey::Move(-1)),
            "j" if area != FocusArea::Detail => Some(ManagerKey::Move(1)),
            _ => None,
        };
    }
    if control || shift {
        return None;
    }
    match (key, area) {
        ("escape", _) => Some(ManagerKey::Escape),
        ("up", FocusArea::Search | FocusArea::Other) => Some(ManagerKey::Move(-1)),
        ("down", FocusArea::Search | FocusArea::Other) => Some(ManagerKey::Move(1)),
        ("enter", FocusArea::Search | FocusArea::Other) => Some(ManagerKey::Open),
        ("delete", FocusArea::Other) => Some(ManagerKey::Delete),
        _ => None,
    }
}

/// 管理窗口快捷键清单（按键, 说明），供快捷键速查（settings-onboarding）展示。
pub const SHORTCUTS: &[(&str, &str)] = &[
    ("Alt + O", "呼出检索窗口"),
    ("Ctrl + F", "聚焦搜索框"),
    ("↑ / ↓ 或 Ctrl + J / K", "在列表中上下移动选中项"),
    ("Enter (↵)", "打开所选条目的详情"),
    ("Ctrl + N", "新建文本片段"),
    ("Ctrl + E", "编辑所选条目"),
    ("Delete", "放入回收站（回收站中为彻底删除）"),
    ("Ctrl + R", "恢复回收站中所选条目"),
    ("Ctrl + Shift + Delete", "清空回收站（需确认）"),
    ("Ctrl + 1～4", "切换到 全部 / 固定 / 最近使用 / 回收站"),
    ("Ctrl + T", "切换类型筛选：全部 / 文本 / 文件"),
    ("Ctrl + [ / ]", "切换到左栏中上一个 / 下一个视图（含分组与标签）"),
    ("Ctrl + / 或 F1", "打开快捷键速查"),
    ("Esc", "清除搜索词或关闭提示；表单中回到列表"),
    ("Ctrl + S", "保存右栏表单"),
    ("Esc，Tab", "正文编辑器中 Tab 用于缩进：先按 Esc 再按 Tab 移出编辑器"),
    ("Ctrl + Shift + C", "复制所选条目（文件模板为带格式复制）"),
    ("Ctrl + Shift + H", "显示 / 隐藏敏感正文"),
    ("Ctrl + O", "用默认应用打开所选文件模板"),
    ("Ctrl + Shift + O", "选择打开方式"),
    ("Ctrl + Shift + E", "导出所选文件模板"),
    ("Ctrl + I", "导入文件到当前分组"),
    ("Ctrl + Shift + M / X", "新建空白 Markdown / Excel 文件"),
    ("Ctrl + Shift + N", "新建分组（分组视图中为子分组）"),
    ("F2", "重命名或移动当前分组"),
    ("Shift + Delete", "删除当前分组（内容上移到上级）"),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key: &str) -> KeyPress<'_> {
        KeyPress { key, ..Default::default() }
    }
    fn ctrl(key: &str) -> KeyPress<'_> {
        KeyPress { key, control: true, ..Default::default() }
    }

    #[test]
    fn list_navigation_works_from_search_and_list_but_not_detail_inputs() {
        for area in [FocusArea::Search, FocusArea::Other] {
            assert_eq!(command_for(press("down"), area, false), Some(ManagerKey::Move(1)));
            assert_eq!(command_for(press("up"), area, false), Some(ManagerKey::Move(-1)));
            assert_eq!(command_for(ctrl("j"), area, false), Some(ManagerKey::Move(1)));
            assert_eq!(command_for(ctrl("k"), area, false), Some(ManagerKey::Move(-1)));
            assert_eq!(command_for(press("enter"), area, false), Some(ManagerKey::Open));
        }
        assert_eq!(command_for(press("down"), FocusArea::Detail, false), None);
        assert_eq!(command_for(press("enter"), FocusArea::Detail, false), None);
        assert_eq!(command_for(ctrl("j"), FocusArea::Detail, false), None);
    }

    #[test]
    fn delete_only_fires_when_not_typing() {
        assert_eq!(command_for(press("delete"), FocusArea::Other, false), Some(ManagerKey::Delete));
        assert_eq!(command_for(press("delete"), FocusArea::Search, false), None);
        assert_eq!(command_for(press("delete"), FocusArea::Detail, false), None);
    }

    #[test]
    fn global_chords_work_everywhere() {
        for area in [FocusArea::Search, FocusArea::Detail, FocusArea::Other] {
            assert_eq!(command_for(ctrl("n"), area, false), Some(ManagerKey::New));
            assert_eq!(command_for(ctrl("f"), area, false), Some(ManagerKey::FocusSearch));
            assert_eq!(command_for(ctrl("e"), area, false), Some(ManagerKey::Edit));
            assert_eq!(command_for(ctrl("/"), area, false), Some(ManagerKey::Shortcuts));
            assert_eq!(command_for(press("f1"), area, false), Some(ManagerKey::Shortcuts));
            assert_eq!(command_for(press("escape"), area, false), Some(ManagerKey::Escape));
        }
        assert_eq!(command_for(ctrl("1"), FocusArea::Other, false), Some(ManagerKey::View(QuickView::All)));
        assert_eq!(command_for(ctrl("4"), FocusArea::Other, false), Some(ManagerKey::View(QuickView::Trash)));
        assert_eq!(command_for(ctrl("5"), FocusArea::Other, false), None);
    }

    #[test]
    fn alt_o_summons_quick_search() {
        let alt_o = KeyPress { key: "o", alt: true, ..Default::default() };
        assert_eq!(command_for(alt_o, FocusArea::Search, false), Some(ManagerKey::QuickSearch));
        let alt_n = KeyPress { key: "n", alt: true, ..Default::default() };
        assert_eq!(command_for(alt_n, FocusArea::Other, false), None);
    }

    #[test]
    fn composition_blocks_every_command() {
        for key in [press("enter"), press("down"), press("escape"), ctrl("n"), ctrl("f"), press("delete")] {
            assert_eq!(command_for(key, FocusArea::Search, true), None, "{key:?}");
        }
    }

    #[test]
    fn plain_typing_and_shifted_keys_are_left_to_inputs() {
        assert_eq!(command_for(press("a"), FocusArea::Search, false), None);
        let shift_enter = KeyPress { key: "enter", shift: true, ..Default::default() };
        assert_eq!(command_for(shift_enter, FocusArea::Search, false), None);
        let ctrl_shift_z = KeyPress { key: "z", control: true, shift: true, ..Default::default() };
        assert_eq!(command_for(ctrl_shift_z, FocusArea::Detail, false), None, "redo stays with the editor");
        assert_eq!(command_for(ctrl("z"), FocusArea::Detail, false), None, "undo stays with the editor");
        assert_eq!(command_for(ctrl("v"), FocusArea::Detail, false), None, "paste stays with the editor");
        assert_eq!(command_for(press("tab"), FocusArea::Detail, false), None, "Tab stays with the editor");
    }

    #[test]
    fn editing_and_template_chords() {
        let chord = |key| KeyPress { key, control: true, shift: true, ..Default::default() };
        for area in [FocusArea::Search, FocusArea::Detail, FocusArea::Other] {
            assert_eq!(command_for(ctrl("s"), area, false), Some(ManagerKey::Save));
            assert_eq!(command_for(ctrl("i"), area, false), Some(ManagerKey::Import));
            assert_eq!(command_for(ctrl("o"), area, false), Some(ManagerKey::OpenFile));
            assert_eq!(command_for(chord("n"), area, false), Some(ManagerKey::NewGroup));
            assert_eq!(command_for(chord("m"), area, false), Some(ManagerKey::NewMarkdown));
            assert_eq!(command_for(chord("x"), area, false), Some(ManagerKey::NewXlsx));
            assert_eq!(command_for(chord("o"), area, false), Some(ManagerKey::OpenWith));
            assert_eq!(command_for(chord("e"), area, false), Some(ManagerKey::Export));
            assert_eq!(command_for(chord("c"), area, false), Some(ManagerKey::Copy));
            assert_eq!(command_for(chord("h"), area, false), Some(ManagerKey::Reveal));
            assert_eq!(command_for(press("f2"), area, false), Some(ManagerKey::EditGroup));
            assert_eq!(command_for(ctrl("s"), area, true), None, "composition blocks save");
        }
        let shift_delete = KeyPress { key: "delete", shift: true, ..Default::default() };
        assert_eq!(command_for(shift_delete, FocusArea::Other, false), Some(ManagerKey::DeleteGroup));
        assert_eq!(command_for(shift_delete, FocusArea::Detail, false), None);
    }

    #[test]
    fn shortcut_table_matches_implemented_commands() {
        assert_eq!(SHORTCUTS.len(), 26);
        assert_eq!(command_for(ctrl("t"), FocusArea::Other, false), Some(ManagerKey::CycleType));
        assert_eq!(command_for(ctrl("]"), FocusArea::Detail, false), Some(ManagerKey::StepView(1)));
        assert_eq!(command_for(ctrl("["), FocusArea::Search, false), Some(ManagerKey::StepView(-1)));
        let empty = KeyPress { key: "delete", control: true, shift: true, ..Default::default() };
        assert_eq!(command_for(empty, FocusArea::Other, false), Some(ManagerKey::EmptyTrash));
        assert_eq!(command_for(ctrl("r"), FocusArea::Other, false), Some(ManagerKey::Restore));
        assert!(SHORTCUTS.iter().any(|(k, _)| *k == "Ctrl + N"));
    }
}
