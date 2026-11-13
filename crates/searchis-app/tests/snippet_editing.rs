//! G5b 右栏表单的数据层测试：用真实 core service（临时数据目录）验证表单值 → core 输入的映射——
//! 换行字节往返、revision 冲突保留数据库、校验错误归属字段、标题与文件名联动的 ` (2)`、
//! 删除分组预览与上移、导入结果文案与“自动导入”标记。界面行为由嵌套 KWin 场景 `snippet-editing.sh` 覆盖。

use searchis_app::windows::manager::form::{
    self, Field, TemplateValues, TextValues, group_delete_text, import_summary, parent_options, save_error,
    template_saved_text,
};
use searchis_core::model::{GroupCreateInput, GroupDeleteInput, TemplateCreateBlankInput, TemplateImportInput};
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

const SAMPLES: [&str; 7] = [
    "SELECT 1;\r\nSELECT 2;\r\n",
    "old\rmac\rline endings",
    "mixed\r\ncrlf\nlf\rcr",
    "末尾没有换行 中文 \t tab",
    "\r\n\r\n\n\n",
    "",
    "trailing spaces   \r\n  indented\r\n",
];

#[test]
fn line_endings_survive_create_open_and_unchanged_save() {
    let dir = tempfile::tempdir().unwrap();
    let service = service(dir.path());
    for (n, sample) in SAMPLES.iter().enumerate() {
        let mut values = TextValues::blank(Some(&format!("eol-{n}")), None);
        values.content = (*sample).to_string();
        values.language = "sql".into();
        let created = service.create(values.to_create(rid()));
        if sample.is_empty() {
            // core 不接受空正文：错误落在正文字段，表单保留。
            let error = save_error(&created.unwrap_err(), "片段");
            assert_eq!((error.field, error.code), (Field::Content, "VALIDATION_FAILED"));
            continue;
        }
        let created = created.unwrap();
        // 打开表单 → 不修改 → 保存。
        let opened = service.get(&created.id).unwrap();
        let form_values = TextValues::from_snippet(&opened);
        let saved = service.update(form_values.to_update(&opened.id, opened.revision)).unwrap();
        assert_eq!(saved.content.as_bytes(), sample.as_bytes(), "sample {n}");
        assert_eq!(service.get(&created.id).unwrap().content.as_bytes(), sample.as_bytes());
        assert_eq!(saved.revision, opened.revision + 1);
    }
}

#[test]
fn stale_revision_is_refused_and_database_keeps_the_other_write() {
    let dir = tempfile::tempdir().unwrap();
    let service = service(dir.path());
    let mut values = TextValues::blank(Some("ngxr"), None);
    values.content = "sudo nginx -t\n".into();
    let snippet = service.create(values.to_create(rid())).unwrap();

    // 表单打开时的值与 revision。
    let mut form_values = TextValues::from_snippet(&snippet);
    // 另一处先保存。
    let mut other = TextValues::from_snippet(&snippet);
    other.title = "外部修改".into();
    let external = service.update(other.to_update(&snippet.id, snippet.revision)).unwrap();
    // 当前表单用旧 revision 保存。
    form_values.title = "我的修改".into();
    let error = service.update(form_values.to_update(&snippet.id, snippet.revision)).unwrap_err();
    let shown = save_error(&error, "片段");
    assert_eq!(shown.code, "REVISION_CONFLICT");
    assert!(shown.text.contains("仍保留"));
    let current = service.get(&snippet.id).unwrap();
    assert_eq!(current.title, "外部修改");
    assert_eq!(current.revision, external.revision);
}

#[test]
fn key_conflict_and_field_errors_land_on_their_fields() {
    let dir = tempfile::tempdir().unwrap();
    let service = service(dir.path());
    let mut first = TextValues::blank(Some("dup"), None);
    first.content = "a".into();
    service.create(first.to_create(rid())).unwrap();
    let mut second = TextValues::blank(Some("DUP"), None);
    second.content = "b".into();
    let error = save_error(&service.create(second.to_create(rid())).unwrap_err(), "片段");
    assert_eq!((error.field, error.code), (Field::Key, "KEY_CONFLICT"));
    let mut bad = TextValues::blank(Some("ok"), None);
    bad.content = "x".repeat(100 * 1024 + 1);
    let error = save_error(&service.create(bad.to_create(rid())).unwrap_err(), "片段");
    assert_eq!(error.field, Field::Content);
    let mut exact = TextValues::blank(Some("exact"), None);
    exact.content = "x".repeat(100 * 1024);
    assert_eq!(service.create(exact.to_create(rid())).unwrap().content.len(), 100 * 1024);
}

#[test]
fn template_title_rename_dedupes_with_suffix_and_moves_file() {
    let dir = tempfile::tempdir().unwrap();
    let service = service(dir.path());
    let blank = |title: &str, key: &str| {
        service
            .template_create_blank(TemplateCreateBlankInput {
                kind: "md".into(),
                title: title.into(),
                key: key.into(),
                group_id: None,
                request_id: rid(),
            })
            .unwrap()
    };
    blank("周报", "weekly");
    let monthly = blank("月报", "monthly");
    let mut values = TemplateValues::from_snippet(&monthly);
    values.title = "周报".into();
    assert_eq!(form::template_file_name(&values.title, "md"), "周报.md");
    let saved = service.template_update(values.to_update(&monthly.id, monthly.revision)).unwrap();
    assert_eq!(saved.title, "周报 (2)");
    assert_eq!(template_saved_text(&values.title, &saved.title), "已保存，文件名已同步（重名已自动加序号）。");
    let root = dir.path().join("data/templates");
    assert!(root.join("周报 (2).md").is_file());
    assert!(!root.join("月报.md").exists());
}

#[test]
fn group_delete_preview_and_move_up_with_suffix() {
    let dir = tempfile::tempdir().unwrap();
    let service = service(dir.path());
    let group = |name: &str, parent: Option<&str>| {
        service
            .group_create(GroupCreateInput { name: name.into(), parent_id: parent.map(Into::into), request_id: rid() })
            .unwrap()
    };
    let ops = group("运维", None);
    group("nginx", Some(&ops.id));
    group("nginx", None);
    for n in 0..3 {
        let mut values = TextValues::blank(Some(&format!("ops-{n}")), Some(&ops.id));
        values.content = "x".into();
        service.create(values.to_create(rid())).unwrap();
    }
    let groups = service.group_list().unwrap();
    // 对话框的上级分组选项：移动“运维”（子树高 2）时不能放到自身或子孙下。
    let ops_record = groups.iter().find(|g| g.id == ops.id).unwrap();
    let options = parent_options(&groups, Some(ops_record));
    assert!(options.iter().all(|(id, _)| id != &ops.id));
    assert_eq!(options.len(), 2, "top level + the top-level nginx");

    let preview = service.group_delete_preview(&ops.id).unwrap();
    assert_eq!((preview.snippet_count, preview.child_group_count), (3, 1));
    assert!(group_delete_text(preview.snippet_count, preview.child_group_count).starts_with("3 个条目和 1 个子分组"));
    let outcome = service.group_delete(GroupDeleteInput { id: ops.id.clone(), revision: ops_record.revision }).unwrap();
    assert_eq!((outcome.moved_snippets, outcome.moved_groups), (3, 1));
    let names: Vec<String> = service.group_list().unwrap().into_iter().map(|g| g.name).collect();
    assert!(names.contains(&"nginx (2)".to_string()), "{names:?}");
}

#[test]
fn import_marks_auto_imported_and_summarises_without_names() {
    let dir = tempfile::tempdir().unwrap();
    let service = service(dir.path());
    let reports = service
        .group_create(GroupCreateInput { name: "报表".into(), parent_id: None, request_id: rid() })
        .unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("周报.xlsx"), b"not really xlsx").unwrap();
    std::fs::write(src.join("notes.md"), b"# n\n").unwrap();
    let outcome = service
        .template_import(TemplateImportInput {
            source_paths: vec![
                src.join("周报.xlsx").to_string_lossy().into_owned(),
                src.join("notes.md").to_string_lossy().into_owned(),
                src.join("missing.md").to_string_lossy().into_owned(),
            ],
            group_id: Some(reports.id.clone()),
            request_id: rid(),
        })
        .unwrap();
    assert_eq!(outcome.created.len(), 2);
    assert!(outcome.created.iter().all(|s| s.file_auto_imported && s.group_id.as_deref() == Some(reports.id.as_str())));
    assert!(dir.path().join("data/templates/报表/周报.xlsx").is_file());
    let (ok, text) = import_summary(&outcome);
    assert!(ok);
    assert!(text.starts_with("已导入 2 个文件，1 个未导入"), "{text}");
    assert!(!text.contains("missing") && !text.contains("周报"));
}
