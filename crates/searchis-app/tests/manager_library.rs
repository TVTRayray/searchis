//! G5a 管理窗口数据层测试：用真实 core service（临时数据目录）验证回收站生命周期对片段库的影响、
//! 敏感条目不泄露正文，并复测 10,000 条 + 100 个分组时的筛选耗时（NFR-PERF-02 的纯逻辑部分）。

use std::time::Instant;

use searchis_app::windows::manager::model::{Filter, Library, Sort, TypeFilter, visible};
use searchis_core::model::{CreateSnippetInput, GroupCreateInput, Snippet, TemplateCreateBlankInput};
use searchis_core::service::SnippetService;
use searchis_core::storage::Repository;

fn rid() -> String {
    uuid::Uuid::new_v4().to_string()
}

fn service(dir: &std::path::Path) -> SnippetService {
    let data = dir.join("data");
    let config = dir.join("config");
    let repo = Repository::open_with_paths(&data, &config).expect("open repository");
    SnippetService::new(repo).with_templates(data.join("templates"))
}

fn create(service: &SnippetService, key: &str, content: &str, sensitive: bool) -> Snippet {
    service
        .create(CreateSnippetInput {
            key: key.into(),
            title: format!("标题 {key}"),
            content: content.into(),
            aliases: vec![],
            tags: vec![],
            sensitive,
            pinned: false,
            group_id: None,
            language: None,
            request_id: rid(),
        })
        .expect("create snippet")
}

#[test]
fn trash_lifecycle_is_reflected_in_the_library() {
    let dir = tempfile::tempdir().unwrap();
    let service = service(dir.path());
    let a = create(&service, "alpha", "one", false);
    let b = create(&service, "beta", "two", false);
    let tpl = service
        .template_create_blank(TemplateCreateBlankInput {
            kind: "md".into(),
            title: "周报".into(),
            key: "weekly".into(),
            group_id: None,
            request_id: rid(),
        })
        .expect("blank template");

    let lib = Library::load(&service).unwrap();
    assert_eq!((lib.counts.all, lib.counts.trash), (3, 0));

    service.trash_move(&a.id).unwrap();
    service.trash_move(&tpl.id).unwrap();
    let lib = Library::load(&service).unwrap();
    assert_eq!((lib.counts.all, lib.counts.trash), (1, 2));
    let shown = visible(&lib.rows, &Filter::Trash, TypeFilter::All, "", Sort::Key);
    let keys: Vec<_> = shown.iter().map(|&i| lib.rows[i].key.as_str()).collect();
    assert_eq!(keys, ["alpha", "weekly"]);
    assert!(visible(&lib.rows, &Filter::All, TypeFilter::File, "", Sort::Key).is_empty());
    assert!(lib.row_by_id(&tpl.id).unwrap().is_file);

    // 恢复（含文件模板，文件随状态移动）。
    service.trash_restore(&a.id).unwrap();
    service.trash_restore(&tpl.id).unwrap();
    let lib = Library::load(&service).unwrap();
    assert_eq!((lib.counts.all, lib.counts.trash), (3, 0));
    assert_eq!(visible(&lib.rows, &Filter::All, TypeFilter::File, "", Sort::Key).len(), 1);

    // 彻底删除一条、清空其余。
    service.trash_move(&a.id).unwrap();
    service.trash_move(&b.id).unwrap();
    service.trash_purge_one(&a.id).unwrap();
    let lib = Library::load(&service).unwrap();
    assert_eq!((lib.counts.all, lib.counts.trash), (1, 1));
    assert!(lib.row_by_id(&a.id).is_none());
    assert_eq!(service.trash_empty().unwrap(), 1);
    let lib = Library::load(&service).unwrap();
    assert_eq!((lib.counts.all, lib.counts.trash, lib.rows.len()), (1, 0, 1));
}

#[test]
fn restore_failures_surface_core_codes_and_leave_records_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let service = service(dir.path());
    let a = create(&service, "alpha", "one", false);
    // 未在回收站：拒绝恢复，记录不变。
    let error = service.trash_restore(&a.id).unwrap_err();
    assert_eq!(error.code, "NOT_TRASHED");
    let lib = Library::load(&service).unwrap();
    assert_eq!((lib.counts.all, lib.counts.trash), (1, 0));
    // Key 唯一约束包含软删除记录：同名 Key 在回收站期间无法创建，恢复冲突的前置状态由数据库约束阻止。
    service.trash_move(&a.id).unwrap();
    let conflict = service
        .create(CreateSnippetInput {
            key: "ALPHA".into(),
            title: "x".into(),
            content: "y".into(),
            aliases: vec![],
            tags: vec![],
            sensitive: false,
            pinned: false,
            group_id: None,
            language: None,
            request_id: rid(),
        })
        .unwrap_err();
    assert_eq!(conflict.code, "KEY_CONFLICT");
    assert_eq!(Library::load(&service).unwrap().counts.trash, 1);
}

#[test]
fn sensitive_snippets_are_searchable_by_body_but_never_expose_it() {
    let dir = tempfile::tempdir().unwrap();
    let service = service(dir.path());
    create(&service, "pw", "Hunter2-Secret", true);
    create(&service, "plain", "nothing here", false);
    let lib = Library::load(&service).unwrap();
    let hit = visible(&lib.rows, &Filter::All, TypeFilter::All, "hunter2", Sort::Key);
    assert_eq!(hit.len(), 1);
    let row = &lib.rows[hit[0]];
    assert!(row.sensitive);
    let exposed = format!("{} {} {} {:?}", row.title, row.key, row.accessible_name(), row);
    assert!(!exposed.to_lowercase().contains("hunter2"), "row exposes body: {exposed}");
}

#[test]
fn filtering_ten_thousand_rows_with_a_hundred_groups_stays_interactive() {
    let filler = "perf lorem ipsum 内容 ".repeat(100);
    let groups: Vec<_> = (0..100)
        .map(|n| {
            let dir = tempfile::tempdir().unwrap();
            let svc = service(dir.path());
            // 只为拿到合法的 Group 结构体字段；分组由 core 创建，避免手写结构。
            let g = svc
                .group_create(GroupCreateInput { name: format!("g{n}"), parent_id: None, request_id: rid() })
                .unwrap();
            g
        })
        .collect();
    let snippets: Vec<Snippet> = (0..10_000)
        .map(|n| Snippet {
            id: format!("id-{n}"),
            key: format!("perf-{n:05}"),
            normalized_key: format!("perf-{n:05}"),
            title: format!("性能片段 {n}"),
            content: format!("{filler}{n}"),
            aliases: vec![],
            tags: vec![format!("tag{}", n % 20)],
            pinned: n % 50 == 0,
            sensitive: n % 97 == 0,
            usage_count: i64::from(n % 13),
            last_used_at: (n % 3 == 0).then(|| format!("2026-01-{:02}T00:00:00.000Z", 1 + n % 28)),
            created_at: "2026-01-01T00:00:00.000Z".into(),
            updated_at: format!("2026-02-{:02}T00:00:{:02}.000Z", 1 + n % 28, n % 60),
            deleted_at: (n % 211 == 0).then(|| "2026-03-01T00:00:00.000Z".into()),
            revision: 1,
            group_id: (n % 4 != 0).then(|| groups[n as usize % groups.len()].id.clone()),
            language: "plain".into(),
            kind: if n % 40 == 0 { "file".into() } else { "text".into() },
            file_ext: None,
            file_size: None,
            file_mtime: None,
            file_missing: false,
            file_auto_imported: false,
        })
        .collect();
    let lib = Library::new(&snippets, groups);
    assert_eq!(lib.rows.len(), 10_000);

    let mut samples = Vec::new();
    for query in ["p", "pe", "per", "perf", "perf0", "perf01", "perf012", "perf0123", "9999", "tag7", "zzzz"] {
        let started = Instant::now();
        let shown = visible(&lib.rows, &Filter::All, TypeFilter::All, query, Sort::Updated);
        samples.push(started.elapsed().as_secs_f64() * 1000.0);
        assert!(shown.len() <= lib.counts.all);
    }
    let started = Instant::now();
    let by_group = visible(&lib.rows, &Filter::Group(lib.groups[7].id.clone()), TypeFilter::All, "", Sort::Key);
    samples.push(started.elapsed().as_secs_f64() * 1000.0);
    assert!(!by_group.is_empty());
    samples.sort_by(f64::total_cmp);
    let worst = *samples.last().unwrap();
    eprintln!("manager filter over 10,000 rows (debug build), ms: {samples:.1?}");
    // 调试构建下的宽松上限（发布构建的 p95 由 `run.sh --only mperf` 记录）。
    assert!(worst < 500.0, "filter pass took {worst:.1} ms");
}
