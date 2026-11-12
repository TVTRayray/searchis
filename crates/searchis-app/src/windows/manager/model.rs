//! 管理窗口的数据模型与纯逻辑（无 gpui）：列表行、左栏视图筛选、类型筛选、管理检索、排序、
//! 分组树展开与计数。规则来自 PRD FR-MGT-01～03 与 System Spec `groups-language`；
//! Tauri 版 `ManagerWindow.tsx` / `GroupTree.tsx` 是交互参考。
//!
//! 隐私：[`Row`] 不保存可渲染的正文。文本片段正文只以小写副本留在私有的检索字段里（PRD FR-MGT-02：
//! 敏感片段可被正文命中），从不进入渲染、探针或日志。

use std::collections::{BTreeMap, HashSet};

use searchis_core::error::AppError;
use searchis_core::model::{Group, Snippet};
use searchis_core::service::SnippetService;

/// 左栏视图。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Filter {
    All,
    Pinned,
    Recent,
    /// 分组（只含直接成员，与 Tauri 版一致）。
    Group(String),
    Ungrouped,
    Tag(String),
    Trash,
}

impl Filter {
    /// 探针与日志里的视图名；分组与标签不输出名称（分组名隐私）。
    pub fn name(&self) -> &'static str {
        match self {
            Filter::All => "all",
            Filter::Pinned => "pinned",
            Filter::Recent => "recent",
            Filter::Group(_) => "group",
            Filter::Ungrouped => "ungrouped",
            Filter::Tag(_) => "tag",
            Filter::Trash => "trash",
        }
    }
}

/// 中栏类型筛选，与左栏视图叠加生效（FR-MGT-01）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeFilter {
    All,
    Text,
    File,
}

impl TypeFilter {
    pub const ALL: [TypeFilter; 3] = [TypeFilter::All, TypeFilter::Text, TypeFilter::File];

    pub fn label(self) -> &'static str {
        match self {
            TypeFilter::All => "全部",
            TypeFilter::Text => "文本",
            TypeFilter::File => "文件",
        }
    }

    pub fn next(self) -> TypeFilter {
        match self {
            TypeFilter::All => TypeFilter::Text,
            TypeFilter::Text => TypeFilter::File,
            TypeFilter::File => TypeFilter::All,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            TypeFilter::All => "all",
            TypeFilter::Text => "text",
            TypeFilter::File => "file",
        }
    }
}

/// 排序（FR-MGT-03）；相同时以 Key 升序稳定排序。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    Updated,
    Usage,
    Key,
    Title,
}

impl Sort {
    pub fn label(self) -> &'static str {
        match self {
            Sort::Updated => "更新时间",
            Sort::Usage => "使用频率",
            Sort::Key => "Key 字母",
            Sort::Title => "名称首字母",
        }
    }

    pub fn next(self) -> Sort {
        match self {
            Sort::Updated => Sort::Usage,
            Sort::Usage => Sort::Key,
            Sort::Key => Sort::Title,
            Sort::Title => Sort::Updated,
        }
    }
}

/// 列表行：渲染所需的全部字段，不含可渲染的正文。
#[derive(Clone)]
pub struct Row {
    pub id: String,
    pub key: String,
    pub title: String,
    pub is_file: bool,
    pub language: String,
    pub file_ext: Option<String>,
    pub file_missing: bool,
    pub pinned: bool,
    pub sensitive: bool,
    pub group_id: Option<String>,
    pub tags: Vec<String>,
    pub updated_at: String,
    pub last_used_at: Option<String>,
    pub usage_count: i64,
    pub deleted: bool,
    /// 检索用小写字段：Key、标题、别名、标签（仅检索，不渲染）。
    fields_lc: Vec<String>,
    /// 文本片段正文的小写副本（仅检索，不渲染）；文件模板不参与正文匹配。
    body_lc: String,
}

/// 手写 Debug：不输出检索用的小写副本（含正文），避免经 `{:?}` 进入日志或断言信息。
impl std::fmt::Debug for Row {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Row")
            .field("id", &self.id)
            .field("is_file", &self.is_file)
            .field("pinned", &self.pinned)
            .field("sensitive", &self.sensitive)
            .field("deleted", &self.deleted)
            .finish_non_exhaustive()
    }
}

impl Row {
    pub fn from_snippet(snippet: &Snippet) -> Row {
        let is_file = snippet.kind == "file";
        let mut fields_lc = vec![snippet.key.to_lowercase(), snippet.title.to_lowercase()];
        fields_lc.extend(snippet.aliases.iter().map(|a| a.to_lowercase()));
        fields_lc.extend(snippet.tags.iter().map(|t| t.to_lowercase()));
        Row {
            id: snippet.id.clone(),
            key: snippet.key.clone(),
            title: snippet.title.clone(),
            is_file,
            language: snippet.language.clone(),
            file_ext: snippet.file_ext.clone(),
            file_missing: snippet.file_missing,
            pinned: snippet.pinned,
            sensitive: snippet.sensitive,
            group_id: snippet.group_id.clone(),
            tags: snippet.tags.clone(),
            updated_at: snippet.updated_at.clone(),
            last_used_at: snippet.last_used_at.clone(),
            usage_count: snippet.usage_count,
            deleted: snippet.deleted_at.is_some(),
            fields_lc,
            body_lc: if is_file { String::new() } else { snippet.content.to_lowercase() },
        }
    }

    /// 管理检索（FR-MGT-02）：Key、标题、别名、标签与文本正文，不区分大小写的子串匹配。
    /// `query_lc` 已小写且去掉首尾空白；空查询匹配所有行。
    pub fn matches(&self, query_lc: &str) -> bool {
        query_lc.is_empty()
            || self.fields_lc.iter().any(|f| f.contains(query_lc))
            || self.body_lc.contains(query_lc)
    }

    /// 无障碍名称与屏幕阅读文本：只含标题与 Key，敏感片段另加“敏感内容”，从不含正文。
    pub fn accessible_name(&self) -> String {
        let mut name = format!("{}，Key {}", self.title, self.key);
        if self.sensitive {
            name.push_str("，敏感内容");
        }
        if self.is_file && self.file_missing {
            name.push_str("，文件缺失");
        }
        name
    }
}

/// 左栏计数（只统计未删除条目；回收站单独计数）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Counts {
    pub all: usize,
    pub pinned: usize,
    pub recent: usize,
    pub ungrouped: usize,
    pub trash: usize,
    pub tags: BTreeMap<String, usize>,
}

/// 一次加载的片段库快照。
#[derive(Debug, Clone, Default)]
pub struct Library {
    pub rows: Vec<Row>,
    pub groups: Vec<Group>,
    pub counts: Counts,
}

impl Library {
    pub fn new(snippets: &[Snippet], groups: Vec<Group>) -> Library {
        let rows: Vec<Row> = snippets.iter().map(Row::from_snippet).collect();
        let counts = Counts::of(&rows);
        Library { rows, groups, counts }
    }

    /// 从 core 读取片段与分组（在后台线程调用）。
    pub fn load(service: &SnippetService) -> Result<Library, AppError> {
        let snippets = service.list()?;
        let groups = service.group_list()?;
        Ok(Library::new(&snippets, groups))
    }

    pub fn row_by_id(&self, id: &str) -> Option<&Row> {
        self.rows.iter().find(|r| r.id == id)
    }

    pub fn group(&self, id: &str) -> Option<&Group> {
        self.groups.iter().find(|g| g.id == id)
    }
}

impl Counts {
    pub fn of(rows: &[Row]) -> Counts {
        let mut counts = Counts::default();
        for row in rows {
            if row.deleted {
                counts.trash += 1;
                continue;
            }
            counts.all += 1;
            counts.pinned += usize::from(row.pinned);
            counts.recent += usize::from(row.last_used_at.is_some());
            counts.ungrouped += usize::from(row.group_id.is_none());
            for tag in &row.tags {
                *counts.tags.entry(tag.clone()).or_default() += 1;
            }
        }
        counts
    }
}

/// 视图 + 类型筛选 + 查询 + 排序后的可见行（行序号，指向 `rows`）。
/// 最近使用视图固定按 `lastUsedAt` 降序（FR-MGT-01），忽略所选排序。
pub fn visible(rows: &[Row], filter: &Filter, type_filter: TypeFilter, query: &str, sort: Sort) -> Vec<usize> {
    let query_lc = query.trim().to_lowercase();
    let mut indices: Vec<usize> = rows
        .iter()
        .enumerate()
        .filter(|(_, row)| in_view(row, filter))
        .filter(|(_, row)| match type_filter {
            TypeFilter::All => true,
            TypeFilter::Text => !row.is_file,
            TypeFilter::File => row.is_file,
        })
        .filter(|(_, row)| row.matches(&query_lc))
        .map(|(i, _)| i)
        .collect();
    let by_key = |a: &Row, b: &Row| a.key.cmp(&b.key);
    indices.sort_by(|&a, &b| {
        let (a, b) = (&rows[a], &rows[b]);
        let primary = if *filter == Filter::Recent {
            b.last_used_at.cmp(&a.last_used_at)
        } else {
            match sort {
                Sort::Updated => b.updated_at.cmp(&a.updated_at),
                Sort::Usage => b.usage_count.cmp(&a.usage_count),
                Sort::Key => a.key.cmp(&b.key),
                Sort::Title => a.title.cmp(&b.title),
            }
        };
        primary.then_with(|| by_key(a, b))
    });
    indices
}

fn in_view(row: &Row, filter: &Filter) -> bool {
    if *filter == Filter::Trash {
        return row.deleted;
    }
    if row.deleted {
        return false;
    }
    match filter {
        Filter::All => true,
        Filter::Pinned => row.pinned,
        Filter::Recent => row.last_used_at.is_some(),
        Filter::Group(id) => row.group_id.as_deref() == Some(id.as_str()),
        Filter::Ungrouped => row.group_id.is_none(),
        Filter::Tag(tag) => row.tags.contains(tag),
        Filter::Trash => unreachable!("handled above"),
    }
}

/// 分组树的一行（已展平）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeRow {
    /// 在 `groups` 中的序号。
    pub index: usize,
    /// 缩进层级，根为 0。
    pub level: usize,
    pub has_children: bool,
    pub collapsed: bool,
}

/// 把分组展平成可见的树行：保持 core 给出的同级顺序，折叠的分组隐藏子孙；
/// 找不到父级的分组按根处理（与 Tauri 版 `buildTree` 一致）。
pub fn flatten_groups(groups: &[Group], collapsed: &HashSet<String>) -> Vec<TreeRow> {
    let ids: HashSet<&str> = groups.iter().map(|g| g.id.as_str()).collect();
    let mut children: BTreeMap<Option<&str>, Vec<usize>> = BTreeMap::new();
    for (index, group) in groups.iter().enumerate() {
        let parent = group.parent_id.as_deref().filter(|p| ids.contains(p));
        children.entry(parent).or_default().push(index);
    }
    let mut out = Vec::with_capacity(groups.len());
    let mut stack: Vec<(usize, usize)> = children
        .get(&None)
        .into_iter()
        .flatten()
        .rev()
        .map(|&i| (i, 0))
        .collect();
    while let Some((index, level)) = stack.pop() {
        let group = &groups[index];
        let kids = children.get(&Some(group.id.as_str()));
        let is_collapsed = collapsed.contains(&group.id);
        out.push(TreeRow {
            index,
            level,
            has_children: kids.is_some_and(|k| !k.is_empty()),
            collapsed: is_collapsed,
        });
        if !is_collapsed && let Some(kids) = kids {
            stack.extend(kids.iter().rev().map(|&i| (i, level + 1)));
        }
    }
    out
}

/// 左栏自上而下可见的视图顺序（键盘 Ctrl+[ / Ctrl+] 切换用）：全部、固定、最近使用、
/// 分组树（折叠的分组不含子孙；整个分组区折叠时不含分组）、未分组、标签（标签区展开时）、回收站。
pub fn view_order(library: &Library, collapsed: &HashSet<String>, groups_open: bool, tags_open: bool) -> Vec<Filter> {
    let mut order = vec![Filter::All, Filter::Pinned, Filter::Recent];
    if groups_open {
        order.extend(
            flatten_groups(&library.groups, collapsed)
                .iter()
                .map(|row| Filter::Group(library.groups[row.index].id.clone())),
        );
        order.push(Filter::Ungrouped);
    }
    if tags_open {
        order.extend(library.counts.tags.keys().cloned().map(Filter::Tag));
    }
    order.push(Filter::Trash);
    order
}

/// 从 `current` 起移动 `delta` 个视图，不越过两端；当前视图不在顺序里（如其分组被折叠）时从第一个起算。
pub fn step_view(order: &[Filter], current: &Filter, delta: i32) -> Filter {
    let position = order.iter().position(|f| f == current).map_or(0, |p| p as i32);
    let next = (position + delta).clamp(0, order.len() as i32 - 1) as usize;
    order[next].clone()
}

/// 分组还能否新建子分组（树深最多 3 层）。
pub fn can_add_child(group: &Group) -> bool {
    group.depth < 3
}

/// 更新日期的短显示：`2026-11-12T08:00:00.000Z` → `11/12`。
pub fn short_date(updated_at: &str) -> String {
    match (updated_at.get(5..7), updated_at.get(8..10)) {
        (Some(month), Some(day)) if updated_at.get(4..5) == Some("-") => {
            format!("{}/{}", month.trim_start_matches('0'), day.trim_start_matches('0'))
        }
        _ => String::new(),
    }
}

/// 文件模板扫描摘要（“新增 1 · 更新 0 · 缺失 0”）。
pub fn scan_summary(added: i64, updated: i64, missing: i64) -> String {
    format!("新增 {added} · 更新 {updated} · 缺失 {missing}")
}

/// 空状态文案：(标题, 说明)。
pub fn empty_state(filter: &Filter, type_filter: TypeFilter, query: &str) -> (&'static str, &'static str) {
    if *filter == Filter::Trash {
        return ("回收站为空", "放入回收站的条目会保留在这里，可恢复或彻底删除。");
    }
    if !query.trim().is_empty() {
        return ("暂无匹配的条目", "换一个关键词，或清除过滤条件。");
    }
    match type_filter {
        TypeFilter::File => ("暂无文件模板", "通过“+”菜单导入文件，或把文件拖进窗口。"),
        _ => ("暂无匹配的条目", "从一个简短、可重复使用的 Key 开始。"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snippet(id: &str, key: &str) -> Snippet {
        Snippet {
            id: id.into(),
            key: key.into(),
            normalized_key: key.into(),
            title: format!("T-{key}"),
            content: String::new(),
            aliases: vec![],
            tags: vec![],
            pinned: false,
            sensitive: false,
            usage_count: 0,
            last_used_at: None,
            created_at: "2026-01-01T00:00:00.000Z".into(),
            updated_at: "2026-01-01T00:00:00.000Z".into(),
            deleted_at: None,
            revision: 1,
            group_id: None,
            language: "plain".into(),
            kind: "text".into(),
            file_ext: None,
            file_size: None,
            file_mtime: None,
            file_missing: false,
            file_auto_imported: false,
        }
    }

    fn group(id: &str, name: &str, parent: Option<&str>, depth: i64, count: i64) -> Group {
        Group {
            id: id.into(),
            name: name.into(),
            parent_id: parent.map(Into::into),
            depth,
            sort_order: 0,
            created_at: String::new(),
            updated_at: String::new(),
            revision: 1,
            snippet_count: count,
        }
    }

    fn keys(lib: &Library, ix: &[usize]) -> Vec<String> {
        ix.iter().map(|&i| lib.rows[i].key.clone()).collect()
    }

    fn library() -> Library {
        let mut a = snippet("1", "alpha");
        a.pinned = true;
        a.group_id = Some("g-nginx".into());
        a.tags = vec!["web".into()];
        a.updated_at = "2026-02-01T00:00:00.000Z".into();
        a.usage_count = 5;
        let mut b = snippet("2", "beta");
        b.group_id = Some("g-nginx".into());
        b.last_used_at = Some("2026-03-01T00:00:00.000Z".into());
        b.updated_at = "2026-03-01T00:00:00.000Z".into();
        let mut c = snippet("3", "gamma");
        c.kind = "file".into();
        c.file_ext = Some("xlsx".into());
        c.last_used_at = Some("2026-04-01T00:00:00.000Z".into());
        c.tags = vec!["web".into(), "office".into()];
        c.content = "should-not-match-body".into();
        let mut d = snippet("4", "pw");
        d.sensitive = true;
        d.content = "Hunter2-secret".into();
        let mut e = snippet("5", "gone");
        e.deleted_at = Some("2026-05-01T00:00:00.000Z".into());
        let groups = vec![
            group("g-ops", "运维", None, 1, 0),
            group("g-nginx", "nginx", Some("g-ops"), 2, 2),
        ];
        Library::new(&[a, b, c, d, e], groups)
    }

    fn run(lib: &Library, filter: Filter, type_filter: TypeFilter, query: &str, sort: Sort) -> Vec<String> {
        keys(lib, &visible(&lib.rows, &filter, type_filter, query, sort))
    }

    #[test]
    fn group_filter_lists_direct_members() {
        let lib = library();
        let got = run(&lib, Filter::Group("g-nginx".into()), TypeFilter::All, "", Sort::Key);
        assert_eq!(got, ["alpha", "beta"]);
        assert_eq!(lib.group("g-nginx").unwrap().snippet_count, 2);
        // 父级分组不含子分组成员。
        assert!(run(&lib, Filter::Group("g-ops".into()), TypeFilter::All, "", Sort::Key).is_empty());
    }

    #[test]
    fn views_exclude_trashed_and_trash_shows_only_deleted() {
        let lib = library();
        assert_eq!(run(&lib, Filter::All, TypeFilter::All, "", Sort::Key), ["alpha", "beta", "gamma", "pw"]);
        assert_eq!(run(&lib, Filter::Trash, TypeFilter::All, "", Sort::Key), ["gone"]);
        assert_eq!(run(&lib, Filter::Pinned, TypeFilter::All, "", Sort::Key), ["alpha"]);
        assert_eq!(run(&lib, Filter::Ungrouped, TypeFilter::All, "", Sort::Key), ["gamma", "pw"]);
        assert_eq!(run(&lib, Filter::Tag("web".into()), TypeFilter::All, "", Sort::Key), ["alpha", "gamma"]);
        assert_eq!(
            lib.counts,
            Counts {
                all: 4,
                pinned: 1,
                recent: 2,
                ungrouped: 2,
                trash: 1,
                tags: BTreeMap::from([("office".into(), 1), ("web".into(), 2)]),
            }
        );
    }

    #[test]
    fn type_filter_stacks_with_view() {
        let lib = library();
        assert_eq!(run(&lib, Filter::All, TypeFilter::File, "", Sort::Key), ["gamma"]);
        assert_eq!(run(&lib, Filter::All, TypeFilter::Text, "", Sort::Key), ["alpha", "beta", "pw"]);
        assert_eq!(run(&lib, Filter::Tag("web".into()), TypeFilter::Text, "", Sort::Key), ["alpha"]);
        assert!(run(&lib, Filter::Pinned, TypeFilter::File, "", Sort::Key).is_empty());
    }

    #[test]
    fn query_covers_key_title_alias_tag_and_text_body_case_insensitively() {
        let mut lib = library();
        assert_eq!(run(&lib, Filter::All, TypeFilter::All, "  ALPH ", Sort::Key), ["alpha"]);
        assert_eq!(run(&lib, Filter::All, TypeFilter::All, "t-bet", Sort::Key), ["beta"]);
        assert_eq!(run(&lib, Filter::All, TypeFilter::All, "OFFICE", Sort::Key), ["gamma"]);
        // 敏感片段可被正文命中；文件模板不参与正文匹配。
        assert_eq!(run(&lib, Filter::All, TypeFilter::All, "hunter2", Sort::Key), ["pw"]);
        assert!(run(&lib, Filter::All, TypeFilter::All, "should-not-match", Sort::Key).is_empty());
        let mut alias = snippet("6", "zeta");
        alias.aliases = vec!["Mail".into()];
        lib = Library::new(&[alias], vec![]);
        assert_eq!(run(&lib, Filter::All, TypeFilter::All, "mail", Sort::Key), ["zeta"]);
    }

    #[test]
    fn sorting_is_stable_with_key_tiebreak() {
        let lib = library();
        assert_eq!(run(&lib, Filter::All, TypeFilter::All, "", Sort::Updated), ["beta", "alpha", "gamma", "pw"]);
        assert_eq!(run(&lib, Filter::All, TypeFilter::All, "", Sort::Usage), ["alpha", "beta", "gamma", "pw"]);
        assert_eq!(run(&lib, Filter::All, TypeFilter::All, "", Sort::Title), ["alpha", "beta", "gamma", "pw"]);
        assert_eq!(Sort::Updated.next().next().next().next(), Sort::Updated);
        assert_eq!(TypeFilter::All.next().next().next(), TypeFilter::All);
    }

    #[test]
    fn recent_view_orders_by_last_used_desc_regardless_of_sort() {
        let lib = library();
        for sort in [Sort::Key, Sort::Updated, Sort::Usage, Sort::Title] {
            assert_eq!(run(&lib, Filter::Recent, TypeFilter::All, "", sort), ["gamma", "beta"]);
        }
    }

    #[test]
    fn sensitive_row_exposes_no_body_anywhere() {
        let lib = library();
        let row = lib.row_by_id("4").unwrap();
        assert_eq!(row.accessible_name(), "T-pw，Key pw，敏感内容");
        let rendered = format!("{} {} {}", row.title, row.key, row.accessible_name());
        assert!(!rendered.to_lowercase().contains("hunter2"));
        // Debug 输出不含检索用的正文副本。
        assert!(!format!("{row:?}").to_lowercase().contains("hunter2"));
        assert!(row.title != "Hunter2-secret" && row.key != "Hunter2-secret");
    }

    #[test]
    fn group_tree_flattens_with_collapse_and_depth() {
        let groups = vec![
            group("a", "A", None, 1, 0),
            group("a1", "A1", Some("a"), 2, 1),
            group("a11", "A11", Some("a1"), 3, 1),
            group("b", "B", None, 1, 0),
            group("orphan", "O", Some("missing"), 2, 0),
        ];
        let open = flatten_groups(&groups, &HashSet::new());
        let shape: Vec<_> = open.iter().map(|r| (groups[r.index].id.as_str(), r.level, r.has_children)).collect();
        assert_eq!(
            shape,
            [("a", 0, true), ("a1", 1, true), ("a11", 2, false), ("b", 0, false), ("orphan", 0, false)]
        );
        let folded = flatten_groups(&groups, &HashSet::from(["a".to_string()]));
        let ids: Vec<_> = folded.iter().map(|r| groups[r.index].id.as_str()).collect();
        assert_eq!(ids, ["a", "b", "orphan"]);
        assert!(folded[0].collapsed);
        assert!(can_add_child(&groups[1]) && !can_add_child(&groups[2]));
    }

    #[test]
    fn view_order_follows_the_sidebar_and_steps_without_wrapping() {
        let lib = library();
        let order = view_order(&lib, &HashSet::new(), true, true);
        assert_eq!(
            order,
            [
                Filter::All,
                Filter::Pinned,
                Filter::Recent,
                Filter::Group("g-ops".into()),
                Filter::Group("g-nginx".into()),
                Filter::Ungrouped,
                Filter::Tag("office".into()),
                Filter::Tag("web".into()),
                Filter::Trash,
            ]
        );
        let folded = view_order(&lib, &HashSet::from(["g-ops".to_string()]), true, false);
        assert_eq!(
            folded,
            [Filter::All, Filter::Pinned, Filter::Recent, Filter::Group("g-ops".into()), Filter::Ungrouped, Filter::Trash]
        );
        assert_eq!(view_order(&lib, &HashSet::new(), false, false).len(), 4);
        assert_eq!(step_view(&order, &Filter::Recent, 1), Filter::Group("g-ops".into()));
        assert_eq!(step_view(&order, &Filter::All, -1), Filter::All);
        assert_eq!(step_view(&order, &Filter::Trash, 1), Filter::Trash);
        // 当前视图不在顺序里（分组被折叠隐藏）：从第一个视图起算。
        assert_eq!(step_view(&folded, &Filter::Group("g-nginx".into()), 1), Filter::Pinned);
    }

    #[test]
    fn formatting_helpers() {
        assert_eq!(short_date("2026-11-02T08:00:00.000Z"), "11/2");
        assert_eq!(short_date("2026-01-12T08:00:00.000Z"), "1/12");
        assert_eq!(short_date("bad"), "");
        assert_eq!(scan_summary(1, 0, 2), "新增 1 · 更新 0 · 缺失 2");
        assert_eq!(empty_state(&Filter::Trash, TypeFilter::All, "").0, "回收站为空");
        assert_eq!(empty_state(&Filter::All, TypeFilter::File, "").0, "暂无文件模板");
        assert_eq!(empty_state(&Filter::All, TypeFilter::File, "x").0, "暂无匹配的条目");
        assert_eq!(Filter::Group("secret-name".into()).name(), "group");
    }
}
