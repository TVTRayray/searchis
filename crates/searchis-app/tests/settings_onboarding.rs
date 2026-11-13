//! G6 设置视图、备份与向导的数据层测试：用真实 core service（临时数据目录）验证设置项读写与回填、
//! 非法值保留原值、向导进度 / 完成语义、zip 备份往返（导出 → 重置 → 导入，含 Key 冲突与取消）。
//! 界面行为（控件、对话框、进度、探针）由嵌套 KWin 场景 `settings.sh` / `onboarding.sh` 覆盖。

use std::sync::Mutex;

use searchis_app::windows::manager::settings_text::{
    OnboardingState, import_done_text, onboarding_state, trash_choice_value,
};
use searchis_core::model::{CreateSnippetInput, ImportCommitInput};
use searchis_core::service::SnippetService;
use searchis_core::storage::Repository;
use serde_json::Value;

fn service(dir: &std::path::Path) -> SnippetService {
    let data = dir.join("data");
    let config = dir.join("config");
    let repo = Repository::open_with_paths(&data, &config).expect("open repository");
    SnippetService::new(repo).with_templates(data.join("templates"))
}

fn set(service: &SnippetService, key: &str, value: Value) -> Result<(), String> {
    let current = service.get_settings(false).map_err(|e| e.code.to_string())?;
    service
        .update_settings(key, &value, current.revision)
        .map(drop)
        .map_err(|e| e.code.to_string())
}

fn create(service: &SnippetService, key: &str, content: &str) {
    service
        .create(CreateSnippetInput {
            key: key.into(),
            title: format!("标题 {key}"),
            content: content.into(),
            aliases: vec![],
            tags: vec![],
            sensitive: key == "secret",
            pinned: false,
            group_id: None,
            language: None,
            request_id: uuid::Uuid::new_v4().to_string(),
        })
        .unwrap();
}

#[test]
fn every_setting_reads_back_after_writing() {
    let dir = tempfile::tempdir().unwrap();
    let service = service(dir.path());
    let export = dir.path().join("exports");
    std::fs::create_dir(&export).unwrap();
    set(&service, "globalShortcut", "Ctrl+Alt+K".into()).unwrap();
    set(&service, "autoPaste", false.into()).unwrap();
    set(&service, "launchAtLogin", false.into()).unwrap();
    set(&service, "theme", "dark".into()).unwrap();
    set(&service, "maxResultsCount", 50.into()).unwrap();
    set(&service, "trashAutoPurgeDays", 30.into()).unwrap();
    set(&service, "exportDir", export.to_string_lossy().as_ref().into()).unwrap();
    let settings = service.get_settings(false).unwrap().settings;
    assert_eq!(settings.global_shortcut, "Ctrl+Alt+K");
    assert!(!settings.auto_paste && !settings.launch_at_login);
    assert_eq!(settings.theme, "dark");
    assert_eq!(settings.max_results_count, 50);
    assert_eq!(trash_choice_value(settings.trash_auto_purge_days), "30");
    assert_eq!(settings.export_dir.as_deref(), Some(export.to_string_lossy().as_ref()));
    // 恢复默认：导出目录与回收站清理回到“未设置 / 关闭”。
    set(&service, "exportDir", Value::Null).unwrap();
    set(&service, "trashAutoPurgeDays", Value::Null).unwrap();
    let settings = service.get_settings(false).unwrap().settings;
    assert_eq!(settings.export_dir, None);
    assert_eq!(trash_choice_value(settings.trash_auto_purge_days), "");
}

#[test]
fn invalid_values_are_refused_and_keep_the_saved_value() {
    let dir = tempfile::tempdir().unwrap();
    let service = service(dir.path());
    let file = dir.path().join("a-file");
    std::fs::write(&file, b"x").unwrap();
    for (key, value) in [
        ("maxResultsCount", Value::from(4)),
        ("maxResultsCount", Value::from(101)),
        ("trashAutoPurgeDays", Value::from(5)),
        ("theme", Value::from("sepia")),
        ("exportDir", Value::from(file.to_string_lossy().as_ref())),
        ("exportDir", Value::from("relative/dir")),
        ("restoreClipboard", Value::from(true)),
    ] {
        assert_eq!(set(&service, key, value).unwrap_err(), "VALIDATION_FAILED", "{key}");
    }
    let settings = service.get_settings(false).unwrap().settings;
    assert_eq!((settings.max_results_count, settings.theme.as_str()), (20, "system"));
    assert_eq!((settings.trash_auto_purge_days, settings.export_dir), (None, None));
    assert!(!settings.restore_clipboard);
}

#[test]
fn wizard_progress_resumes_and_only_finish_or_skip_complete() {
    let dir = tempfile::tempdir().unwrap();
    let service = service(dir.path());
    let state = |service: &SnippetService| {
        onboarding_state(service.get_settings(false).unwrap().settings.onboarding_completed_at.as_deref())
    };
    assert_eq!(state(&service), OnboardingState::Pending { step: 1 });
    for step in [2, 3, 5] {
        let revision = service.get_settings(false).unwrap().revision;
        service.onboarding_progress(step, revision).unwrap();
        // 每一步都只是进度，不是完成：异常退出后回到该步。
        assert_eq!(state(&service), OnboardingState::Pending { step });
    }
    service.onboarding_complete("finish").unwrap();
    assert_eq!(state(&service), OnboardingState::Done);

    let skipped = tempfile::tempdir().unwrap();
    let service = self::service(skipped.path());
    let revision = service.get_settings(false).unwrap().revision;
    service.onboarding_progress(2, revision).unwrap();
    service.onboarding_complete("skip").unwrap();
    assert_eq!(
        onboarding_state(service.get_settings(false).unwrap().settings.onboarding_completed_at.as_deref()),
        OnboardingState::Done
    );
    assert_eq!(service.onboarding_complete("later").unwrap_err().code, "INVALID_ACTION");
}

#[test]
fn zip_backup_round_trip_restores_everything_and_conflicts_are_explicit() {
    let dir = tempfile::tempdir().unwrap();
    let service = service(dir.path());
    create(&service, "alpha", "first body");
    create(&service, "secret", "sensitive body");
    let preview = service.export_preview("").unwrap();
    assert_eq!((preview.snippet_count, preview.sensitive_count, preview.exceeds_limit), (2, 1, false));

    let zip = dir.path().join("backup.zip");
    let progress = Mutex::new(Vec::new());
    let outcome = service
        .export_confirm_with(zip.to_str().unwrap(), &|p| progress.lock().unwrap().push((p.phase, p.done, p.total)))
        .unwrap();
    assert_eq!((outcome.snippet_count, outcome.template_count), (2, 0));
    assert!(zip.is_file());
    // 不覆盖已有文件。
    assert_eq!(service.export_confirm_with(zip.to_str().unwrap(), &|_| {}).unwrap_err().code, "EXPORT_FAILED");

    // 重置后写入本地同 Key 条目：导入必须报告冲突。
    service.reset_examples().unwrap();
    create(&service, "alpha", "local body written after the reset");
    let validation = service.import_validate_with(zip.to_str().unwrap(), &|_| {}).unwrap();
    assert!(validation.valid);
    assert_eq!((validation.conflict_count, validation.conflict_keys.as_slice()), (1, ["alpha".to_string()].as_slice()));

    // 取消：丢弃暂存，不导入任何内容。
    service.import_discard(&validation.import_token);
    assert_eq!(
        service
            .import_commit_with(
                &ImportCommitInput { path: String::new(), import_token: validation.import_token.clone(), overwrite_conflicts: true },
                &|_| {}
            )
            .unwrap_err()
            .code,
        "IMPORT_FAILED"
    );
    assert!(!service.list().unwrap().iter().any(|s| s.key == "secret"));

    // 不覆盖冲突时 core 拒绝；选择覆盖后导入，现有同 Key 条目被取代。
    let validation = service.import_validate_with(zip.to_str().unwrap(), &|_| {}).unwrap();
    let refused = service.import_commit_with(
        &ImportCommitInput { path: String::new(), import_token: validation.import_token.clone(), overwrite_conflicts: false },
        &|_| {},
    );
    assert_eq!(refused.unwrap_err().code, "IMPORT_CONFLICT");
    let validation = service.import_validate_with(zip.to_str().unwrap(), &|_| {}).unwrap();
    let outcome = service
        .import_commit_with(
            &ImportCommitInput { path: String::new(), import_token: validation.import_token, overwrite_conflicts: true },
            &|_| {},
        )
        .unwrap();
    assert_eq!((outcome.inserted, outcome.replaced), (2, 1));
    assert_eq!(import_done_text(&outcome), "导入完成：新增 2 · 更新 0 · 覆盖冲突 1");
    let all = service.list().unwrap();
    assert_eq!(all.iter().find(|s| s.key == "alpha").unwrap().content, "first body");
    assert!(all.iter().any(|s| s.key == "secret" && s.sensitive));
}

#[test]
fn invalid_backup_is_reported_without_changing_data() {
    let dir = tempfile::tempdir().unwrap();
    let service = service(dir.path());
    create(&service, "keep", "kept");
    let junk = dir.path().join("junk.zip");
    std::fs::write(&junk, b"not a zip").unwrap();
    let before = service.list().unwrap().len();
    match service.import_validate_with(junk.to_str().unwrap(), &|_| {}) {
        Ok(validation) => assert!(!validation.valid && !validation.errors.is_empty()),
        Err(error) => assert!(error.code.starts_with("IMPORT_")),
    }
    assert_eq!(service.list().unwrap().len(), before);
}
