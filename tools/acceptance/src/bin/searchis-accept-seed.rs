//! 验收与基准截图用的数据准备工具：在当前 `XDG_DATA_HOME` / `XDG_CONFIG_HOME`
//! （必须是隔离会话的私有目录）下打开 Searchis 数据库并写入设置或示例数据。
//!
//! 只用于 `tools/acceptance/`，不进入发布二进制。
//!
//!   searchis-accept-seed theme <light|dark|system>   保存主题偏好
//!   searchis-accept-seed onboarded                   标记首次使用向导已完成
//!   searchis-accept-seed sample                      写入示例分组、文本片段与一个文件模板
//!   searchis-accept-seed show-theme                  打印已保存的主题偏好
//!   searchis-accept-seed quick <scratch-dir>         检索窗口场景（G4）：文本片段 qhello（正文 hello）
//!                                                    与 md / xlsx / pdf 文件模板 qmd、qxlsx、qpdf，超限 xlsx qbig
//!   searchis-accept-seed perf <scratch-dir>          NFR-PERF-06：1 MB md（pmd）与 5,000 单元格 xlsx（pxlsx）
//!   searchis-accept-seed setting <key> <json>        写入任意设置（如 autoPaste false、exportDir "\"/tmp/x\""）
//!   searchis-accept-seed usage <key>                 打印条目使用次数（USAGE <n>）
//!   searchis-accept-seed snippet <key> <content>     新建一条纯文本片段

use std::sync::Arc;

use std::path::Path;

use searchis_core::model::{CreateSnippetInput, GroupCreateInput, TemplateCreateBlankInput, TemplateImportInput};
use searchis_core::service::SnippetService;
use searchis_core::storage::Repository;

fn request_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

fn open() -> Result<SnippetService, String> {
    let data = searchis_core::paths::app_data_dir().ok_or("no data dir")?;
    let config = searchis_core::paths::app_config_dir().ok_or("no config dir")?;
    // 防呆：拒绝在真实用户目录写入（隔离会话的 XDG 目录都在临时工作目录下）。
    let home = std::env::var("HOME").unwrap_or_default();
    for dir in [&data, &config] {
        let real = !home.is_empty()
            && (dir.starts_with(format!("{home}/.local")) || dir.starts_with(format!("{home}/.config")));
        if real {
            return Err(format!("refusing to touch real user directory {}", dir.display()));
        }
    }
    let repo = Repository::open_with_paths(&data, &config).map_err(|e| e.code.to_string())?;
    Ok(SnippetService::new(repo)
        .with_file_opener(Arc::new(searchis_platform::files::SystemFileOpener))
        .with_templates(data.join("templates")))
}

fn set_setting(service: &SnippetService, key: &str, value: &str) -> Result<(), String> {
    let current = service.get_settings(false).map_err(|e| e.code.to_string())?;
    service
        .update_settings(key, &serde_json::Value::from(value), current.revision)
        .map_err(|e| e.code.to_string())?;
    Ok(())
}

fn snippet(key: &str, title: &str, content: &str, language: Option<&str>) -> CreateSnippetInput {
    CreateSnippetInput {
        key: key.into(),
        title: title.into(),
        content: content.into(),
        aliases: vec![],
        tags: vec![],
        sensitive: false,
        pinned: false,
        group_id: None,
        language: language.map(Into::into),
        request_id: request_id(),
    }
}

fn sample(service: &SnippetService) -> Result<(), String> {
    let code = |e: searchis_core::error::AppError| e.code.to_string();
    let ops = service
        .group_create(GroupCreateInput {
            name: "运维".into(),
            parent_id: None,
            request_id: request_id(),
        })
        .map_err(code)?;
    let mut items = vec![
        snippet(
            "nginx-reload",
            "重载 Nginx 配置",
            "sudo nginx -t && sudo systemctl reload nginx\n",
            Some("bash"),
        ),
        snippet(
            "pg-size",
            "查看数据库大小",
            "SELECT pg_size_pretty(pg_database_size(current_database()));\n",
            Some("sql"),
        ),
        snippet(
            "reply-thanks",
            "致谢回复",
            "感谢反馈，我们会在本周内处理并回复进展。",
            None,
        ),
        snippet("compose-up", "启动服务栈", "docker compose up -d --build\n", Some("bash")),
    ];
    items[0].group_id = Some(ops.id.clone());
    items[0].tags = vec!["nginx".into(), "deploy".into()];
    items[0].pinned = true;
    items[1].group_id = Some(ops.id.clone());
    items[1].tags = vec!["postgres".into()];
    items[3].group_id = Some(ops.id.clone());
    let mut secret = snippet("api-token", "测试环境令牌", "token-for-acceptance-only", None);
    secret.sensitive = true;
    items.push(secret);
    for item in items {
        service.create(item).map_err(code)?;
    }
    service
        .template_create_blank(TemplateCreateBlankInput {
            kind: "md".into(),
            title: "周报模板".into(),
            key: "weekly-report".into(),
            group_id: None,
            request_id: request_id(),
        })
        .map_err(code)?;
    Ok(())
}

fn set_json(service: &SnippetService, key: &str, raw: &str) -> Result<(), String> {
    let value: serde_json::Value = serde_json::from_str(raw).map_err(|e| format!("bad json: {e}"))?;
    let current = service.get_settings(false).map_err(|e| e.code.to_string())?;
    service
        .update_settings(key, &value, current.revision)
        .map_err(|e| format!("{}: {}", e.code, e.message))?;
    Ok(())
}

/// 把 scratch 目录中的文件导入为文件模板（Key 由文件名主干得出）。
fn import(service: &SnippetService, paths: &[std::path::PathBuf]) -> Result<(), String> {
    let outcome = service
        .template_import(TemplateImportInput {
            source_paths: paths.iter().map(|p| p.to_string_lossy().into_owned()).collect(),
            group_id: None,
            request_id: request_id(),
        })
        .map_err(|e| e.code.to_string())?;
    if !outcome.rejected.is_empty() {
        return Err(format!("rejected {} file(s)", outcome.rejected.len()));
    }
    Ok(())
}

fn write_xlsx(path: &Path, rows: u32, cols: u32) -> Result<(), String> {
    let mut book = umya_spreadsheet::new_file();
    let sheet = book.sheet_mut(0).map_err(|e| e.to_string())?;
    for r in 1..=rows {
        for c in 1..=cols {
            sheet.cell_mut((c, r)).set_value(format!("r{r}c{c}"));
        }
    }
    umya_spreadsheet::writer::xlsx::write(&book, path).map_err(|e| e.to_string())
}

fn quick(service: &SnippetService, dir: &Path) -> Result<(), String> {
    let mut hello = snippet("qhello", "粘贴验收", "hello", None);
    hello.pinned = false;
    service.create(hello).map_err(|e| e.code.to_string())?;
    let md = dir.join("qmd.md");
    std::fs::write(&md, "# 验收标题\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n- [x] done\n").map_err(|e| e.to_string())?;
    let xlsx = dir.join("qxlsx.xlsx");
    write_xlsx(&xlsx, 3, 3)?;
    let pdf = dir.join("qpdf.pdf");
    std::fs::write(&pdf, b"%PDF-1.4\n%acceptance\n").map_err(|e| e.to_string())?;
    // 超过 50,000 单元格：带格式复制必须返回 FORMAT_COPY_TOO_LARGE 且不计数。
    let big = dir.join("qbig.xlsx");
    write_xlsx(&big, 250, 201)?;
    import(service, &[md, xlsx, pdf, big])
}

fn perf(service: &SnippetService, dir: &Path) -> Result<(), String> {
    let md = dir.join("pmd.md");
    let mut text = String::from("# 性能样本\n\n");
    let mut n = 0;
    while text.len() < 1_000_000 - 200 {
        n += 1;
        text.push_str(&format!("段落 {n}：Searchis **带格式复制** 性能样本，包含 `代码` 与 [链接](https://example.com)。\n\n"));
    }
    std::fs::write(&md, text).map_err(|e| e.to_string())?;
    let xlsx = dir.join("pxlsx.xlsx");
    write_xlsx(&xlsx, 100, 50)?;
    import(service, &[md, xlsx])
}

fn usage(service: &SnippetService, key: &str) -> Result<(), String> {
    let item = service
        .list()
        .map_err(|e| e.code.to_string())?
        .into_iter()
        .find(|s| s.key == key && s.deleted_at.is_none())
        .ok_or_else(|| format!("no item {key}"))?;
    println!("USAGE {}", item.usage_count);
    Ok(())
}

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = open().and_then(|service| match args.first().map(String::as_str) {
        Some("theme") => set_setting(&service, "theme", args.get(1).map(String::as_str).unwrap_or("system")),
        // 跳过首次使用向导（基准截图用）。
        Some("onboarded") => set_setting(&service, "onboardingCompletedAt", "2026-11-12T00:00:00Z"),
        Some("sample") => sample(&service),
        Some("quick") => quick(&service, Path::new(args.get(1).map(String::as_str).unwrap_or("."))),
        Some("perf") => perf(&service, Path::new(args.get(1).map(String::as_str).unwrap_or("."))),
        Some("setting") => match (args.get(1), args.get(2)) {
            (Some(key), Some(value)) => set_json(&service, key, value),
            _ => Err("usage: setting <key> <json>".into()),
        },
        Some("snippet") => match (args.get(1), args.get(2)) {
            (Some(key), Some(content)) => service
                .create(snippet(key, key, content, None))
                .map(drop)
                .map_err(|e| e.code.to_string()),
            _ => Err("usage: snippet <key> <content>".into()),
        },
        Some("usage") => usage(&service, args.get(1).map(String::as_str).unwrap_or_default()),
        Some("show-theme") => service
            .get_settings(false)
            .map(|s| println!("THEME {}", s.settings.theme))
            .map_err(|e| e.code.to_string()),
        _ => Err("usage: searchis-accept-seed theme <light|dark|system> | onboarded | sample | show-theme | quick <dir> | perf <dir> | setting <key> <json> | usage <key> | snippet <key> <content>".into()),
    });
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("SEED_FAILED {error}");
            std::process::ExitCode::from(1)
        }
    }
}
