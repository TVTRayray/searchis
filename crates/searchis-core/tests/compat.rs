//! G1 兼容性：数据路径解析与 迁移前版本一致；core 重新打开既有数据目录时内容一致且不触发 Schema 迁移。

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
};

use searchis_core::{
    model::{CreateSnippetInput, GroupCreateInput, SearchInput, TemplateCreateBlankInput},
    paths,
    service::SnippetService,
    storage::Repository,
};

/// 环境变量是进程级状态：路径测试串行执行。
static ENV: Mutex<()> = Mutex::new(());

fn env_guard() -> MutexGuard<'static, ()> {
    ENV.lock().unwrap_or_else(|e| e.into_inner())
}

fn with_env<R>(vars: &[(&str, Option<&str>)], f: impl FnOnce() -> R) -> R {
    let saved: Vec<_> = vars
        .iter()
        .map(|(k, _)| (*k, std::env::var_os(k)))
        .collect();
    for (k, v) in vars {
        match v {
            Some(v) => std::env::set_var(k, v),
            None => std::env::remove_var(k),
        }
    }
    let result = f();
    for (k, v) in saved {
        match v {
            Some(v) => std::env::set_var(k, v),
            None => std::env::remove_var(k),
        }
    }
    result
}

/// 迁移前版本的解析方式：`dirs` + bundle identifier（`app_log_dir` 用 `data_local_dir`）。
fn legacy_paths() -> (PathBuf, PathBuf, PathBuf) {
    let id = "io.searchis.desktop";
    (
        dirs::data_dir().unwrap().join(id),
        dirs::config_dir().unwrap().join(id),
        dirs::data_local_dir().unwrap().join(id).join("logs"),
    )
}

fn core_paths() -> (PathBuf, PathBuf, PathBuf) {
    (
        paths::app_data_dir().unwrap(),
        paths::app_config_dir().unwrap(),
        paths::app_log_dir().unwrap(),
    )
}

#[test]
fn paths_match_legacy_resolution_with_xdg_overrides() {
    let _g = env_guard();
    with_env(
        &[
            ("HOME", Some("/home/tester")),
            ("XDG_DATA_HOME", Some("/xdg/data")),
            ("XDG_CONFIG_HOME", Some("/xdg/config")),
        ],
        || {
            assert_eq!(core_paths(), legacy_paths());
            assert_eq!(
                core_paths().0,
                PathBuf::from("/xdg/data/io.searchis.desktop")
            );
        },
    );
}

#[test]
fn paths_match_legacy_resolution_with_home_fallback() {
    let _g = env_guard();
    with_env(
        &[
            ("HOME", Some("/home/tester")),
            ("XDG_DATA_HOME", None),
            ("XDG_CONFIG_HOME", None),
        ],
        || {
            assert_eq!(core_paths(), legacy_paths());
            assert_eq!(
                core_paths().1,
                PathBuf::from("/home/tester/.config/io.searchis.desktop")
            );
            assert_eq!(
                core_paths().2,
                PathBuf::from("/home/tester/.local/share/io.searchis.desktop/logs")
            );
        },
    );
}

#[test]
fn relative_xdg_values_are_ignored_like_dirs() {
    let _g = env_guard();
    with_env(
        &[
            ("HOME", Some("/home/tester")),
            ("XDG_DATA_HOME", Some("relative/data")),
            ("XDG_CONFIG_HOME", Some("relative/config")),
        ],
        || assert_eq!(core_paths(), legacy_paths()),
    );
}

fn snapshot(service: &SnippetService) -> (Vec<String>, Vec<String>, String, Vec<String>) {
    let mut snippets: Vec<String> = service
        .list()
        .unwrap()
        .into_iter()
        .map(|s| format!("{}|{}|{}|{}", s.id, s.key, s.kind, s.content.len()))
        .collect();
    snippets.sort();
    let mut groups: Vec<String> = service
        .group_list()
        .unwrap()
        .into_iter()
        .map(|g| format!("{}|{}", g.id, g.name))
        .collect();
    groups.sort();
    let (settings, _) = service_settings(service);
    let hits = service
        .search(SearchInput {
            query: "fixture".into(),
            limit: 20,
        })
        .unwrap()
        .items
        .into_iter()
        .map(|i| i.id)
        .collect();
    (snippets, groups, settings, hits)
}

fn service_settings(service: &SnippetService) -> (String, i64) {
    let response = service.get_settings(false).unwrap();
    (serde_json::to_string(&response.settings).unwrap(), 0)
}

fn file_hashes(dir: &Path) -> Vec<(String, String)> {
    use sha2::{Digest, Sha256};
    let mut out = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                let digest = Sha256::digest(fs::read(&path).unwrap());
                out.push((
                    entry.file_name().to_string_lossy().into_owned(),
                    hex::encode(digest),
                ));
            }
        }
    }
    out.sort();
    out
}

#[test]
fn existing_data_directory_reopens_unchanged_without_schema_migration() {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("data");
    let config = root.path().join("config");

    // 以现有 Schema 写入一份夹具（存储代码与迁移前逐字节相同）。
    let before = {
        let repository = Repository::open_with_paths(&data, &config).unwrap();
        let service = SnippetService::new(repository).with_templates(data.join("templates"));
        let group = service
            .group_create(GroupCreateInput {
                name: "工作".into(),
                parent_id: None,
                request_id: uuid::Uuid::new_v4().to_string(),
            })
            .unwrap();
        service
            .create(CreateSnippetInput {
                key: "fixture-one".into(),
                title: "夹具一".into(),
                content: "正文 fixture".into(),
                aliases: vec!["别名".into()],
                tags: vec!["t".into()],
                sensitive: false,
                pinned: true,
                group_id: Some(group.id.clone()),
                language: None,
                request_id: uuid::Uuid::new_v4().to_string(),
            })
            .unwrap();
        service
            .template_create_blank(TemplateCreateBlankInput {
                kind: "md".into(),
                title: "fixture 模板".into(),
                key: "fixture-tpl".into(),
                group_id: None,
                request_id: uuid::Uuid::new_v4().to_string(),
            })
            .unwrap();
        snapshot(&service)
    };
    let hashes_before = file_hashes(&data.join("templates"));
    let key_before = fs::read(config.join("database.key")).unwrap();
    assert!(!hashes_before.is_empty());

    let service = SnippetService::new(Repository::open_with_paths(&data, &config).unwrap())
        .with_templates(data.join("templates"));
    assert_eq!(snapshot(&service), before);
    assert_eq!(file_hashes(&data.join("templates")), hashes_before);
    assert_eq!(fs::read(config.join("database.key")).unwrap(), key_before);

    // Schema 已是最新：重新打开不得产生迁移前备份。
    let backups: Vec<_> = fs::read_dir(&data)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".bak"))
        .collect();
    assert!(backups.is_empty(), "unexpected migration backup: {backups:?}");
}
