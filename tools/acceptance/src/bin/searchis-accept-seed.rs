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
//!   searchis-accept-seed manager                     管理窗口场景（G5a）：两层分组 运维/nginx、标签、固定、敏感片段 pw、
//!                                                    md 模板、两条回收站条目（trash-a、trash-b）
//!   searchis-accept-seed manager-perf                NFR-PERF-02：10,000 条片段（约 2 KB 正文）与 100 个分组
//!   searchis-accept-seed setting <key> <json>        写入任意设置（如 autoPaste false、exportDir "\"/tmp/x\""）
//!   searchis-accept-seed usage <key>                 打印条目使用次数（USAGE <n>）
//!   searchis-accept-seed snippet <key> <content>     新建一条纯文本片段
//!   searchis-accept-seed editing                     片段编辑场景（G5b）：换行样例 eol-1～6（原型 editor-check 的非空样例）、
//!                                                    bash 片段 ngxr、ini 片段 cfg、敏感片段 pw、接近 100 KB 的 big、
//!                                                    分组 运维（3 条 + 子分组 nginx）与顶层同名分组 nginx、分组 报表与其中的
//!                                                    md 模板 周报模板 / 月报 / report
//!   searchis-accept-seed bump <key>                  在应用之外修改条目标题（制造 revision 冲突）
//!   searchis-accept-seed dump <key>                  打印 DUMP rev=… bytes=… fnv=… title-len=… group=… lang=…（不打印正文）
//!   searchis-accept-seed groups                      打印 GROUPS n=… 与每个分组的 GROUP depth=… children=… count=… name-len=…

use std::sync::Arc;

use std::path::Path;

use searchis_core::model::{CreateSnippetInput, GroupCreateInput, TemplateCreateBlankInput, TemplateImportInput};
use searchis_core::service::SnippetService;
use searchis_core::storage::Repository;

/// 只用于记录使用次数：不写任何真实剪贴板。
struct NullClipboard;

impl searchis_core::ports::TextClipboard for NullClipboard {
    fn write_text(&self, _text: String) -> Result<(), searchis_core::error::AppError> {
        Ok(())
    }
}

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

/// G5a 管理窗口夹具。正文里的哨兵串 `body-sentinel-*` 用来证明列表与日志里没有正文。
fn manager(service: &SnippetService) -> Result<(), String> {
    let code = |e: searchis_core::error::AppError| e.code.to_string();
    let group = |name: &str, parent: Option<&str>| {
        service
            .group_create(GroupCreateInput {
                name: name.into(),
                parent_id: parent.map(Into::into),
                request_id: request_id(),
            })
            .map_err(|e| e.code.to_string())
    };
    let ops = group("运维", None)?;
    let nginx = group("nginx", Some(&ops.id))?;
    let admin = group("行政", None)?;
    let mut items = vec![
        snippet("ngx-reload", "重载 Nginx", "sudo nginx -t && sudo systemctl reload nginx", Some("bash")),
        snippet("ngx-test", "测试 Nginx 配置", "sudo nginx -t", Some("bash")),
        snippet("ops-note", "运维备忘", "body-sentinel-ops", None),
        snippet("adm-addr", "公司地址", "body-sentinel-addr", None),
        snippet("pin-me", "固定片段", "body-sentinel-pin", None),
        snippet("loose-one", "未分组片段", "body-sentinel-loose", None),
        snippet("trash-a", "待删除甲", "body-sentinel-trash-a", None),
        snippet("trash-b", "待删除乙", "body-sentinel-trash-b", None),
    ];
    items[0].group_id = Some(nginx.id.clone());
    items[0].tags = vec!["web".into()];
    items[1].group_id = Some(nginx.id.clone());
    items[1].tags = vec!["web".into(), "ops".into()];
    items[2].group_id = Some(ops.id.clone());
    items[3].group_id = Some(admin.id.clone());
    items[4].pinned = true;
    let mut secret = snippet("pw", "测试环境令牌", "body-sentinel-secret-token", None);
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
    // 一条使用过的片段（最近使用视图）。
    let used = service.list().map_err(code)?.into_iter().find(|s| s.key == "ngx-test").ok_or("ngx-test")?;
    service
        .copy(
            searchis_core::model::CopyInput { id: used.id, operation_id: request_id(), keep_open: false },
            &NullClipboard,
        )
        .map_err(code)?;
    for key in ["trash-a", "trash-b"] {
        let item = service.list().map_err(code)?.into_iter().find(|s| s.key == key).ok_or(key)?;
        service.trash_move(&item.id).map_err(code)?;
    }
    Ok(())
}

/// 原型 `editor-check` 的换行样例（core 不接受空正文，空样例由单元测试覆盖）。
pub const EOL_SAMPLES: [&str; 6] = [
    "SELECT 1;\r\nSELECT 2;\r\n",
    "old\rmac\rline endings",
    "mixed\r\ncrlf\nlf\rcr",
    "末尾没有换行 中文 \t tab",
    "\r\n\r\n\n\n",
    "trailing spaces   \r\n  indented\r\n",
];

/// 正文上限 100 KB（102,400 字节）。`big` 比上限少 1 字节：再输入 1 个字符可保存，2 个则超限。
const BIG_BYTES: usize = 100 * 1024 - 1;

/// G5b 片段编辑场景。
fn editing(service: &SnippetService) -> Result<(), String> {
    let code = |e: searchis_core::error::AppError| e.code.to_string();
    let group = |name: &str, parent: Option<&str>| {
        service
            .group_create(GroupCreateInput { name: name.into(), parent_id: parent.map(Into::into), request_id: request_id() })
            .map_err(|e| e.code.to_string())
    };
    let ops = group("运维", None)?;
    group("nginx", Some(&ops.id))?;
    group("nginx", None)?;
    let reports = group("报表", None)?;
    for (n, sample) in EOL_SAMPLES.iter().enumerate() {
        let mut item = snippet(&format!("eol-{}", n + 1), &format!("换行样例 {}", n + 1), sample, Some("sql"));
        item.group_id = Some(ops.id.clone()).filter(|_| n < 3);
        service.create(item).map_err(code)?;
    }
    service.create(snippet("ngxr", "重载 Nginx 配置", "sudo nginx -t && sudo systemctl reload nginx\n", Some("bash"))).map_err(code)?;
    service.create(snippet("cfg", "INI 配置", "[server]\nport = 8080\n", Some("ini"))).map_err(code)?;
    let mut secret = snippet("pw", "测试环境令牌", "body-sentinel-secret-token", None);
    secret.sensitive = true;
    service.create(secret).map_err(code)?;
    let mut body = String::with_capacity(BIG_BYTES);
    while body.len() < BIG_BYTES {
        body.push_str(if body.len() % 80 == 79 { "\n" } else { "x" });
    }
    service.create(snippet("big", "大正文", &body, None)).map_err(code)?;
    for (title, key) in [("周报模板", "weekly-report"), ("月报", "monthly-report"), ("report", "report-a")] {
        service
            .template_create_blank(TemplateCreateBlankInput {
                kind: "md".into(),
                title: title.into(),
                key: key.into(),
                group_id: Some(reports.id.clone()),
                request_id: request_id(),
            })
            .map_err(code)?;
    }
    Ok(())
}

fn find(service: &SnippetService, key: &str) -> Result<searchis_core::model::Snippet, String> {
    service
        .list()
        .map_err(|e| e.code.to_string())?
        .into_iter()
        .find(|s| s.key == key && s.deleted_at.is_none())
        .ok_or_else(|| format!("no item {key}"))
}

/// FNV-1a 64 位：比较正文字节而不打印正文。
fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3))
}

fn dump(service: &SnippetService, key: &str) -> Result<(), String> {
    let item = find(service, key)?;
    let group = item.group_id.as_deref().map_or("none", |_| "set");
    println!(
        "DUMP rev={} bytes={} fnv={:016x} title-len={} group={group} lang={} sensitive={} pinned={} auto={}",
        item.revision,
        item.content.len(),
        fnv(item.content.as_bytes()),
        item.title.chars().count(),
        item.language,
        item.sensitive,
        item.pinned,
        item.file_auto_imported
    );
    Ok(())
}

fn bump(service: &SnippetService, key: &str) -> Result<(), String> {
    let item = find(service, key)?;
    service
        .update(searchis_core::model::UpdateSnippetInput {
            id: item.id,
            revision: item.revision,
            key: item.key,
            title: format!("{}（外部修改）", item.title),
            content: item.content,
            aliases: item.aliases,
            tags: item.tags,
            sensitive: item.sensitive,
            pinned: item.pinned,
            group_id: item.group_id,
            language: Some(item.language),
        })
        .map(drop)
        .map_err(|e| e.code.to_string())
}

fn groups(service: &SnippetService) -> Result<(), String> {
    let groups = service.group_list().map_err(|e| e.code.to_string())?;
    println!("GROUPS n={}", groups.len());
    for g in &groups {
        let children = groups.iter().filter(|c| c.parent_id.as_deref() == Some(g.id.as_str())).count();
        println!(
            "GROUP depth={} children={children} count={} name-len={} suffix2={}",
            g.depth,
            g.snippet_count,
            g.name.chars().count(),
            g.name.ends_with(" (2)")
        );
    }
    Ok(())
}

/// 10,000 条片段（每条约 2 KB 正文）与 100 个分组（3 层）：NFR-PERF-02 管理窗口复测。
fn manager_perf(service: &SnippetService) -> Result<(), String> {
    let code = |e: searchis_core::error::AppError| e.code.to_string();
    let mut groups = Vec::new();
    for top in 0..10 {
        let root = service
            .group_create(GroupCreateInput {
                name: format!("g{top}"),
                parent_id: None,
                request_id: request_id(),
            })
            .map_err(code)?;
        groups.push(root.id.clone());
        for mid in 0..3 {
            let child = service
                .group_create(GroupCreateInput {
                    name: format!("g{top}-{mid}"),
                    parent_id: Some(root.id.clone()),
                    request_id: request_id(),
                })
                .map_err(code)?;
            groups.push(child.id.clone());
            for leaf in 0..2 {
                let grandchild = service
                    .group_create(GroupCreateInput {
                        name: format!("g{top}-{mid}-{leaf}"),
                        parent_id: Some(child.id.clone()),
                        request_id: request_id(),
                    })
                    .map_err(code)?;
                groups.push(grandchild.id);
            }
        }
    }
    let filler = "perf lorem ipsum 内容 ".repeat(100);
    for n in 0..10_000u32 {
        let mut item = snippet(&format!("perf-{n:05}"), &format!("性能片段 {n}"), &format!("{filler}{n}"), None);
        item.group_id = (n % 4 != 0).then(|| groups[n as usize % groups.len()].clone());
        item.tags = vec![format!("tag{}", n % 20)];
        item.pinned = n % 50 == 0;
        service.create(item).map_err(code)?;
    }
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

/// G6：创建 `n` 条文本片段（key `many-001`…），检索结果数验收用。
fn many(service: &SnippetService, n: usize) -> Result<(), String> {
    for i in 1..=n {
        let key = format!("many-{i:03}");
        service
            .create(snippet(&key, &format!("批量条目 {i}"), &format!("many {i}"), None))
            .map_err(|e| e.code.to_string())?;
    }
    Ok(())
}

/// G6（AC-36）：两层分组「归档 / 旧版本」，并把 many-001…003 放进子分组。
fn nested_groups(service: &SnippetService) -> Result<(), String> {
    let code = |e: searchis_core::error::AppError| e.code.to_string();
    let root = service
        .group_create(GroupCreateInput { name: "归档".into(), parent_id: None, request_id: request_id() })
        .map_err(code)?;
    let child = service
        .group_create(GroupCreateInput { name: "旧版本".into(), parent_id: Some(root.id), request_id: request_id() })
        .map_err(code)?;
    for n in 1..=3 {
        let item = find(service, &format!("many-{n:03}"))?;
        service
            .update(searchis_core::model::UpdateSnippetInput {
                id: item.id,
                revision: item.revision,
                key: item.key,
                title: item.title,
                content: item.content,
                aliases: item.aliases,
                tags: item.tags,
                sensitive: item.sensitive,
                pinned: item.pinned,
                group_id: Some(child.id.clone()),
                language: Some(item.language),
            })
            .map_err(code)?;
    }
    Ok(())
}

/// G6（AC-36）：把条目（含文件模板）放进回收站。
fn trash(service: &SnippetService, key: &str) -> Result<(), String> {
    let item = find(service, key)?;
    service.trash_move(&item.id).map(drop).map_err(|e| e.code.to_string())
}

/// G6：打印全部设置（验收读取；只含设置值与计数，不含片段内容）。
fn show_settings(service: &SnippetService) -> Result<(), String> {
    let response = service.get_settings(false).map_err(|e| e.code.to_string())?;
    let s = response.settings;
    println!(
        "SETTINGS shortcut={} autoPaste={} launchAtLogin={} theme={} maxResults={} trashDays={} exportDir={} onboarding={}",
        s.global_shortcut,
        s.auto_paste,
        s.launch_at_login,
        s.theme,
        s.max_results_count,
        s.trash_auto_purge_days.map_or("off".to_string(), |d| d.to_string()),
        s.export_dir.as_deref().unwrap_or("none"),
        s.onboarding_completed_at.as_deref().unwrap_or("none"),
    );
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
        Some("manager") => manager(&service),
        Some("manager-perf") => manager_perf(&service),
        Some("editing") => editing(&service),
        Some("dump") => dump(&service, args.get(1).map(String::as_str).unwrap_or_default()),
        Some("bump") => bump(&service, args.get(1).map(String::as_str).unwrap_or_default()),
        Some("groups") => groups(&service),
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
        Some("nested-groups") => nested_groups(&service),
        Some("trash") => trash(&service, args.get(1).map(String::as_str).unwrap_or_default()),
        Some("many") => many(&service, args.get(1).and_then(|n| n.parse().ok()).unwrap_or(60)),
        Some("show-settings") => show_settings(&service),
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
