//! 右栏表单的纯逻辑（无 gpui）：字段快照、未保存判定、保存输入、错误归属、分组/语言选项、
//! 标题与文件名联动、导入结果文案。规则来自 PRD FR-SNP / FR-MGT / E-09 / E-12、System Spec
//! `file-templates` 与 `groups-language`；交互参考 Tauri 版 `ManagerWindow.tsx`、`FileTemplateDetail.tsx`、
//! `GroupDialog.tsx`、`NewTemplateDialog.tsx` 与 `App.tsx` 的保存处理。
//!
//! 隐私：这里的值可能含正文，但只用于保存与比较；[`TextValues`] 的 Debug 不输出正文，文案函数
//! 只返回固定文字、错误码、Key 与计数。

use searchis_core::error::AppError;
use searchis_core::model::{
    CreateSnippetInput, Group, Snippet, TemplateImportOutcome, TemplateUpdateInput, UpdateSnippetInput,
};
use searchis_core::templates::names::{file_name, sanitize_stem};

/// 语言选择（值, 显示名）。顺序与 Tauri 版 `LANGUAGE_OPTIONS` 一致。
pub const LANGUAGE_OPTIONS: [(&str, &str); 7] = [
    ("plain", "纯文本"),
    ("bash", "Bash"),
    ("sql", "SQL"),
    ("yaml", "YAML"),
    ("json", "JSON"),
    ("toml", "TOML"),
    ("ini", "INI"),
];

/// 别名 / 标签输入：英文逗号分隔，去掉空项（与 Tauri 版 `splitList` 一致；去重与长度由 core 校验）。
pub fn split_list(value: &str) -> Vec<String> {
    value.split(',').map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned).collect()
}

pub fn join_list(values: &[String]) -> String {
    values.join(", ")
}

/// 原正文非空且只用 CRLF 换行（无裸 `\n`、无裸 `\r`）。
pub fn is_pure_crlf(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut has_crlf = false;
    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'\r' if bytes.get(i + 1) == Some(&b'\n') => has_crlf = true,
            b'\r' => return false,
            b'\n' if i == 0 || bytes[i - 1] != b'\r' => return false,
            _ => {}
        }
    }
    has_crlf
}

/// CRLF 换行保真（proposal 2026-11-13 人工决策）：编辑器在 CRLF 正文中按 Enter 插入 `\n`；原正文为纯 CRLF
/// 时把当前正文中的裸 `\n` 统一为 `\r\n`（已是 `\r\n` 的不重复转换）。原正文为 LF、混用或为空（新建）时原样返回。
pub fn match_line_endings(original: &str, current: String) -> String {
    if !is_pure_crlf(original) || !current.contains('\n') {
        return current;
    }
    let mut out = String::with_capacity(current.len() + 16);
    let mut prev = '\0';
    for c in current.chars() {
        if c == '\n' && prev != '\r' {
            out.push('\r');
        }
        out.push(c);
        prev = c;
    }
    out
}

/// 文本片段表单的全部字段值。
#[derive(Clone, PartialEq, Eq)]
pub struct TextValues {
    pub key: String,
    pub title: String,
    pub content: String,
    pub aliases: String,
    pub tags: String,
    /// 空串表示未分组。
    pub group_id: String,
    pub language: String,
    pub sensitive: bool,
    pub pinned: bool,
}

/// 手写 Debug：不输出正文与标题等用户数据。
impl std::fmt::Debug for TextValues {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TextValues")
            .field("content_bytes", &self.content.len())
            .field("language", &self.language)
            .field("sensitive", &self.sensitive)
            .field("pinned", &self.pinned)
            .finish_non_exhaustive()
    }
}

impl TextValues {
    /// 新建表单的初值：在分组视图里新建默认放进该分组（Tauri 版 `handleStartCreateNew`）。
    pub fn blank(prefill_key: Option<&str>, group_id: Option<&str>) -> TextValues {
        TextValues {
            key: prefill_key.unwrap_or_default().to_owned(),
            title: String::new(),
            content: String::new(),
            aliases: String::new(),
            tags: String::new(),
            group_id: group_id.unwrap_or_default().to_owned(),
            language: "plain".into(),
            sensitive: false,
            pinned: false,
        }
    }

    pub fn from_snippet(snippet: &Snippet) -> TextValues {
        TextValues {
            key: snippet.key.clone(),
            title: snippet.title.clone(),
            content: snippet.content.clone(),
            aliases: join_list(&snippet.aliases),
            tags: join_list(&snippet.tags),
            group_id: snippet.group_id.clone().unwrap_or_default(),
            language: if snippet.language.is_empty() { "plain".into() } else { snippet.language.clone() },
            sensitive: snippet.sensitive,
            pinned: snippet.pinned,
        }
    }

    /// 标题留空时用 Key 作标题（Tauri 版 `handleSave`）。
    fn title_or_key(&self) -> String {
        let title = self.title.trim();
        if title.is_empty() { self.key.trim().to_owned() } else { title.to_owned() }
    }

    fn group(&self) -> Option<String> {
        (!self.group_id.is_empty()).then(|| self.group_id.clone())
    }

    /// 新建输入。正文原样传给 core（不 trim，按字节保真）。
    pub fn to_create(&self, request_id: String) -> CreateSnippetInput {
        CreateSnippetInput {
            key: self.key.trim().to_owned(),
            title: self.title_or_key(),
            content: self.content.clone(),
            aliases: split_list(&self.aliases),
            tags: split_list(&self.tags),
            sensitive: self.sensitive,
            pinned: self.pinned,
            group_id: self.group(),
            language: Some(self.language.clone()),
            request_id,
        }
    }

    /// 更新输入，带打开表单时的 `revision`（E-09：并发修改由 core 以 REVISION_CONFLICT 拒绝）。
    pub fn to_update(&self, id: &str, revision: i64) -> UpdateSnippetInput {
        UpdateSnippetInput {
            id: id.to_owned(),
            revision,
            key: self.key.trim().to_owned(),
            title: self.title_or_key(),
            content: self.content.clone(),
            aliases: split_list(&self.aliases),
            tags: split_list(&self.tags),
            sensitive: self.sensitive,
            pinned: self.pinned,
            group_id: self.group(),
            language: Some(self.language.clone()),
        }
    }
}

/// 文件模板表单字段（没有正文与敏感开关）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateValues {
    pub title: String,
    pub key: String,
    pub group_id: String,
    pub tags: String,
    pub aliases: String,
    pub pinned: bool,
}

impl TemplateValues {
    pub fn from_snippet(snippet: &Snippet) -> TemplateValues {
        TemplateValues {
            title: snippet.title.clone(),
            key: snippet.key.clone(),
            group_id: snippet.group_id.clone().unwrap_or_default(),
            tags: join_list(&snippet.tags),
            aliases: join_list(&snippet.aliases),
            pinned: snippet.pinned,
        }
    }

    pub fn to_update(&self, id: &str, revision: i64) -> TemplateUpdateInput {
        TemplateUpdateInput {
            id: id.to_owned(),
            revision,
            title: self.title.trim().to_owned(),
            key: self.key.trim().to_owned(),
            group_id: (!self.group_id.is_empty()).then(|| self.group_id.clone()),
            tags: split_list(&self.tags),
            aliases: split_list(&self.aliases),
            pinned: self.pinned,
        }
    }
}

/// 文件名 = 标题（经与 core 相同的文件名清洗）+ 扩展名：标题输入时即时联动显示。
pub fn template_file_name(title: &str, ext: &str) -> String {
    file_name(&sanitize_stem(title), ext)
}

/// 文件大小（Tauri 版 `formatBytes`）。
pub fn format_bytes(size: Option<i64>) -> String {
    match size {
        None => "—".into(),
        Some(v) if v < 1024 => format!("{v} B"),
        Some(v) if v < 1024 * 1024 => format!("{:.1} KB", v as f64 / 1024.0),
        Some(v) => format!("{:.1} MB", v as f64 / 1024.0 / 1024.0),
    }
}

/// 保存失败落在哪个字段（就地显示）；其余显示在保存栏。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Key,
    Title,
    Content,
    Aliases,
    Tags,
    Language,
    Other,
}

/// 保存失败的界面文案：失败对象 + 原因（core 固定文案）+ 下一步 + 错误码。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveError {
    pub field: Field,
    pub code: &'static str,
    pub text: String,
}

/// core 错误 → 表单错误。表单内容一律保留（E-09 / E-12）；REVISION_CONFLICT 不覆盖数据库。
pub fn save_error(error: &AppError, kind: &str) -> SaveError {
    let field = match error.field.as_deref() {
        _ if error.code == "KEY_CONFLICT" => Field::Key,
        Some("key") => Field::Key,
        Some("title") => Field::Title,
        Some("content") => Field::Content,
        Some("aliases") => Field::Aliases,
        Some("tags") => Field::Tags,
        Some("language") => Field::Language,
        _ => Field::Other,
    };
    let text = match error.code {
        "KEY_CONFLICT" => format!(
            "Key“{}”已被其他条目使用，请更换 Key 后重新保存。（KEY_CONFLICT）",
            error.conflict_key.as_deref().unwrap_or_default()
        ),
        "REVISION_CONFLICT" => format!(
            "{kind}已在其他位置被修改，本次保存未写入，你的修改仍保留在表单中。请先复制需要的内容，再点“重新载入”取得最新版本。（REVISION_CONFLICT）"
        ),
        code => format!("保存{kind}失败：{}表单内容已保留，可修正后重试。（{code}）", with_period(&error.message)),
    };
    SaveError { field, code: error.code, text }
}

fn with_period(message: &str) -> String {
    let trimmed = message.trim();
    if trimmed.ends_with(['。', '！', '？', '.']) { trimmed.to_owned() } else { format!("{trimmed}。") }
}

/// 分组下拉选项：未分组 + 按树序缩进的分组（Tauri 版 `groupOptions`）。
pub fn group_options(groups: &[Group]) -> Vec<(String, String)> {
    let mut options = vec![(String::new(), "未分组".to_string())];
    walk(groups, None, &mut |group| {
        options.push((group.id.clone(), indent(group)));
        true
    });
    options
}

/// 分组对话框的“上级分组”选项：排除自身与子孙，且移动后整棵子树不超过 3 层（Tauri 版 `GroupDialog`）。
pub fn parent_options(groups: &[Group], editing: Option<&Group>) -> Vec<(String, String)> {
    let mut descendants = std::collections::HashSet::new();
    let mut subtree_height = 1;
    if let Some(group) = editing {
        fn collect(groups: &[Group], id: &str, level: i64, out: &mut std::collections::HashSet<String>, height: &mut i64) {
            *height = (*height).max(level);
            for child in groups.iter().filter(|g| g.parent_id.as_deref() == Some(id)) {
                out.insert(child.id.clone());
                collect(groups, &child.id, level + 1, out, height);
            }
        }
        collect(groups, &group.id, 1, &mut descendants, &mut subtree_height);
    }
    let mut options = vec![(String::new(), "（顶层）".to_string())];
    walk(groups, None, &mut |group| {
        let blocked = editing.is_some_and(|e| e.id == group.id) || descendants.contains(&group.id);
        if !blocked && group.depth + subtree_height <= 3 {
            options.push((group.id.clone(), indent(group)));
        }
        !blocked
    });
    options
}

fn indent(group: &Group) -> String {
    format!("{}{}", "　".repeat((group.depth - 1).max(0) as usize), group.name)
}

/// 先序遍历分组树（同级保持 core 顺序）；`visit` 返回 false 时不进入其子级。
fn walk(groups: &[Group], parent: Option<&str>, visit: &mut dyn FnMut(&Group) -> bool) {
    // 保持 core 给出的同级顺序（与左栏分组树一致）。
    for group in groups.iter().filter(|g| g.parent_id.as_deref() == parent) {
        if visit(group) {
            walk(groups, Some(&group.id), visit);
        }
    }
}

/// 分组对话框错误（Tauri 版 `groupErrorText`）。
pub fn group_error_text(error: &AppError) -> String {
    match error.code {
        "GROUP_NAME_INVALID" => "分组名需为 1–64 个字符，不含 /，不能以 . 开头。（GROUP_NAME_INVALID）".into(),
        "GROUP_NAME_CONFLICT" => "同级已有同名分组，请换一个名称。（GROUP_NAME_CONFLICT）".into(),
        "GROUP_DEPTH_EXCEEDED" => "分组最多 3 层，请选择更浅的上级分组。（GROUP_DEPTH_EXCEEDED）".into(),
        "REVISION_CONFLICT" => "分组已在其他位置修改，已重新载入，请关闭对话框后重试。（REVISION_CONFLICT）".into(),
        code => format!("{}（{code}）", with_period(&error.message)),
    }
}

/// 删除分组确认文案（契约 35“删除预览”；Tauri 版 `App.tsx`）。
pub fn group_delete_text(snippets: i64, children: i64) -> String {
    format!(
        "{snippets} 个条目和 {children} 个子分组会上移到上级分组，与上级重名的子分组会自动加 (2)。条目本身不会被删除。"
    )
}

/// 新建模板对话框：由标题推导 Key 建议（Tauri 版 `suggestKey`：保留字母数字与 `_` `.`，其余换成 `-`）。
pub fn suggest_key(title: &str) -> String {
    let mut key = String::new();
    for ch in title.chars() {
        if ch.is_alphanumeric() || matches!(ch, '_' | '.') {
            key.extend(ch.to_lowercase());
        } else if !key.ends_with('-') {
            key.push('-');
        }
    }
    key.trim_matches('-').chars().take(60).collect()
}

/// 导入结果提示（Tauri 版 `handleImportPaths`）：只含数量与错误码，不含文件名。
pub fn import_summary(outcome: &TemplateImportOutcome) -> (bool, String) {
    let mut codes: Vec<&str> = Vec::new();
    for rejected in &outcome.rejected {
        let text = if rejected.code == "TEMPLATE_TOO_LARGE" { "超过 20 MB 或条目已满" } else { rejected.code.as_str() };
        if !codes.contains(&text) {
            codes.push(text);
        }
    }
    let rejected_note = if outcome.rejected.is_empty() {
        String::new()
    } else {
        format!("，{} 个未导入（{}）", outcome.rejected.len(), codes.join("、"))
    };
    if outcome.created.is_empty() {
        (false, format!("没有文件被导入{rejected_note}。"))
    } else {
        (true, format!("已导入 {} 个文件{rejected_note}；文件以明文保存在模板目录。", outcome.created.len()))
    }
}

/// 模板保存成功提示：重名时 core 已加 ` (2)` 序号（标题与文件名双向联动）。
pub fn template_saved_text(requested_title: &str, saved_title: &str) -> &'static str {
    if requested_title.trim() != saved_title {
        "已保存，文件名已同步（重名已自动加序号）。"
    } else {
        "模板信息已保存。"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snippet(content: &str) -> Snippet {
        Snippet {
            id: "00000000-0000-4000-8000-000000000001".into(),
            key: "ngxr".into(),
            normalized_key: "ngxr".into(),
            title: "重载".into(),
            content: content.into(),
            aliases: vec!["a".into(), "b".into()],
            tags: vec!["运维".into()],
            pinned: true,
            sensitive: false,
            usage_count: 0,
            last_used_at: None,
            created_at: String::new(),
            updated_at: String::new(),
            deleted_at: None,
            revision: 3,
            group_id: Some("g1".into()),
            language: "bash".into(),
            kind: "text".into(),
            file_ext: None,
            file_size: None,
            file_mtime: None,
            file_missing: false,
            file_auto_imported: false,
        }
    }

    fn group(id: &str, name: &str, parent: Option<&str>, depth: i64, order: i64) -> Group {
        Group {
            id: id.into(),
            name: name.into(),
            parent_id: parent.map(str::to_owned),
            depth,
            sort_order: order,
            created_at: String::new(),
            updated_at: String::new(),
            revision: 1,
            snippet_count: 0,
        }
    }

    #[test]
    fn unchanged_values_round_trip_content_bytes() {
        // 原型 editor-check 的 7 组样例：表单值 → 更新输入，正文逐字节不变。
        for sample in SAMPLES {
            let values = TextValues::from_snippet(&snippet(sample));
            assert_eq!(values, TextValues::from_snippet(&snippet(sample)), "not dirty when unchanged");
            let input = values.to_update("id", 3);
            assert_eq!(input.content.as_bytes(), sample.as_bytes());
            assert_eq!(input.revision, 3);
        }
    }

    pub(crate) const SAMPLES: [&str; 7] = [
        "SELECT 1;\r\nSELECT 2;\r\n",
        "old\rmac\rline endings",
        "mixed\r\ncrlf\nlf\rcr",
        "末尾没有换行 中文 \t tab",
        "\r\n\r\n\n\n",
        "",
        "trailing spaces   \r\n  indented\r\n",
    ];

    #[test]
    fn crlf_body_normalizes_inserted_newlines() {
        let original = "SELECT 1;\r\nSELECT 2;\r\n";
        // 编辑器在 CRLF 正文中按 Enter 插入 `\n`。
        let edited = "SELECT 1;\r\nSELECT 3;\nSELECT 2;\r\n\n".to_owned();
        assert_eq!(match_line_endings(original, edited), "SELECT 1;\r\nSELECT 3;\r\nSELECT 2;\r\n\r\n");
        // 已是 `\r\n` 的不变成 `\r\r\n`。
        let already = "a\r\nb\r\nc".to_owned();
        assert_eq!(match_line_endings(original, already.clone()), already);
        assert!(!match_line_endings(original, "x\ny\r\n".into()).contains("\r\r"));
    }

    #[test]
    fn lf_mixed_and_new_bodies_are_not_rewritten() {
        let edited = "a\nb\r\nc\n".to_owned();
        for original in ["a\nb\n", "mixed\r\ncrlf\nlf\rcr", "a\r\nb\n", "old\rmac\r\n", "", "no newline"] {
            assert!(!is_pure_crlf(original), "{original:?}");
            assert_eq!(match_line_endings(original, edited.clone()), edited, "{original:?}");
        }
        assert!(is_pure_crlf("\r\n\r\n") && is_pure_crlf("x\r\n"));
    }

    #[test]
    fn unchanged_bodies_stay_byte_identical_after_normalization() {
        for sample in SAMPLES {
            assert_eq!(match_line_endings(sample, sample.to_owned()).as_bytes(), sample.as_bytes());
        }
    }

    #[test]
    fn values_map_every_field_to_core_inputs() {
        let values = TextValues::from_snippet(&snippet("echo"));
        assert_eq!(values.aliases, "a, b");
        assert_eq!(values.group_id, "g1");
        let create = values.to_create("req".into());
        assert_eq!(create.aliases, ["a", "b"]);
        assert_eq!(create.tags, ["运维"]);
        assert_eq!(create.group_id.as_deref(), Some("g1"));
        assert_eq!(create.language.as_deref(), Some("bash"));
        assert!(create.pinned && !create.sensitive);
        let mut ungrouped = values.clone();
        ungrouped.group_id.clear();
        assert_eq!(ungrouped.to_update("id", 1).group_id, None);
    }

    #[test]
    fn empty_title_falls_back_to_key_and_lists_drop_blanks() {
        let mut values = TextValues::blank(Some("  ab-c "), None);
        values.content = "x".into();
        values.aliases = " one, ,two ,".into();
        let input = values.to_create("r".into());
        assert_eq!(input.key, "ab-c");
        assert_eq!(input.title, "ab-c");
        assert_eq!(input.aliases, ["one", "two"]);
        assert_eq!(input.language.as_deref(), Some("plain"));
    }

    #[test]
    fn blank_form_in_group_view_defaults_to_that_group() {
        assert_eq!(TextValues::blank(None, Some("g2")).group_id, "g2");
        assert!(TextValues::blank(None, None).group_id.is_empty());
    }

    #[test]
    fn debug_never_prints_the_body() {
        let values = TextValues::from_snippet(&snippet("body-sentinel"));
        let text = format!("{values:?}");
        assert!(!text.contains("body-sentinel") && !text.contains("重载"), "{text}");
    }

    #[test]
    fn dirty_detection_is_value_based() {
        let base = TextValues::from_snippet(&snippet("a\r\nb"));
        let mut edited = base.clone();
        edited.content = "a\nb".into();
        assert_ne!(base, edited, "line ending change counts as an edit");
        let mut toggled = base.clone();
        toggled.sensitive = true;
        assert_ne!(base, toggled);
    }

    #[test]
    fn save_errors_keep_the_form_and_carry_codes() {
        let conflict = save_error(&AppError::new("REVISION_CONFLICT", "x"), "片段");
        assert_eq!(conflict.field, Field::Other);
        assert!(conflict.text.contains("REVISION_CONFLICT") && conflict.text.contains("仍保留"));
        let key = save_error(&AppError::key_conflict("dup".into()), "片段");
        assert_eq!(key.field, Field::Key);
        assert!(key.text.contains("dup") && key.text.contains("KEY_CONFLICT"));
        let invalid = save_error(&AppError::validation("title", "标题长度必须为 1–100 个字符。"), "片段");
        assert_eq!(invalid.field, Field::Title);
        assert_eq!(invalid.code, "VALIDATION_FAILED");
        // E-12：磁盘满等写入失败显示 core 文案与错误码，表单保留。
        let disk = save_error(&AppError::new("DB_WRITE_FAILED", "写入数据库失败，可能是磁盘空间不足"), "片段");
        assert_eq!(disk.field, Field::Other);
        assert!(disk.text.contains("磁盘空间不足。") && disk.text.contains("表单内容已保留") && disk.text.contains("DB_WRITE_FAILED"));
    }

    #[test]
    fn group_options_follow_tree_order_with_indentation() {
        let groups = vec![
            group("b", "运维", None, 1, 1),
            group("a", "行政", None, 1, 0),
            group("c", "nginx", Some("b"), 2, 0),
        ];
        let options = group_options(&groups);
        let labels: Vec<&str> = options.iter().map(|(_, l)| l.as_str()).collect();
        assert_eq!(labels, ["未分组", "运维", "　nginx", "行政"]);
        assert_eq!(options[0].0, "");
    }

    #[test]
    fn parent_options_exclude_self_descendants_and_too_deep_targets() {
        let groups = vec![
            group("a", "A", None, 1, 0),
            group("b", "B", Some("a"), 2, 0),
            group("c", "C", Some("b"), 3, 0),
            group("d", "D", None, 1, 1),
        ];
        // 新建：第 3 层不能再有子级。
        let new: Vec<String> = parent_options(&groups, None).into_iter().map(|(v, _)| v).collect();
        assert_eq!(new, ["", "a", "b", "d"]);
        // 移动 B（子树高 2）：不能放到自身、子孙或深度 2 以下。
        let b = groups[1].clone();
        let moving: Vec<String> = parent_options(&groups, Some(&b)).into_iter().map(|(v, _)| v).collect();
        assert_eq!(moving, ["", "a", "d"]);
    }

    #[test]
    fn file_name_follows_title_with_core_sanitizing() {
        assert_eq!(template_file_name("周报模板", "md"), "周报模板.md");
        assert_eq!(template_file_name("a/b", "xlsx"), sanitize_stem("a/b") + ".xlsx");
        assert_eq!(template_saved_text("周报", "周报 (2)"), "已保存，文件名已同步（重名已自动加序号）。");
        assert_eq!(template_saved_text("周报", "周报"), "模板信息已保存。");
    }

    #[test]
    fn suggest_key_matches_tauri_rule() {
        assert_eq!(suggest_key("周报 Template!"), "周报-template");
        assert_eq!(suggest_key("--a.b_c--"), "a.b_c");
        assert_eq!(suggest_key(""), "");
    }

    #[test]
    fn import_summary_counts_without_file_names() {
        use searchis_core::model::TemplateImportRejected;
        let outcome = TemplateImportOutcome {
            created: vec![snippet("x")],
            rejected: vec![
                TemplateImportRejected { name: "secret.bin".into(), code: "TEMPLATE_TOO_LARGE".into() },
                TemplateImportRejected { name: "other".into(), code: "TEMPLATE_TOO_LARGE".into() },
            ],
        };
        let (ok, text) = import_summary(&outcome);
        assert!(ok);
        assert_eq!(text, "已导入 1 个文件，2 个未导入（超过 20 MB 或条目已满）；文件以明文保存在模板目录。");
        assert!(!text.contains("secret"));
        let none = TemplateImportOutcome { created: vec![], rejected: vec![] };
        assert_eq!(import_summary(&none), (false, "没有文件被导入。".into()));
    }

    #[test]
    fn bytes_and_group_texts() {
        assert_eq!(format_bytes(Some(15)), "15 B");
        assert_eq!(format_bytes(Some(2048)), "2.0 KB");
        assert_eq!(format_bytes(None), "—");
        assert!(group_delete_text(3, 1).starts_with("3 个条目和 1 个子分组"));
        assert!(group_error_text(&AppError::new("GROUP_NAME_CONFLICT", "")).contains("GROUP_NAME_CONFLICT"));
    }
}
