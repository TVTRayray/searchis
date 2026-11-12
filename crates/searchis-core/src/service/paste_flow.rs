//! v0.5 粘贴编排（PRD FR-PCK-03、D-21；契约 33）：经 [`PasteInjector`] 端口自动粘贴。
//!
//! 顺序：写剪贴板并确认 → 通知 UI 销毁检索窗口 → 等待焦点交还（[`FOCUS_RETURN_DELAY`]）
//! → 发送一次固定 `Ctrl + V` → 使用次数原子加 1。剪贴板写入失败时不计数、不注入；
//! 注入不可用或失败时退化为仅复制（`X11_AUTOMATION_UNAVAILABLE`），从不报告粘贴成功。
//! 新流程不记录、不校验目标窗口。旧的 `WindowManager` 路径（[`SnippetService::paste`]、
//! [`SnippetService::template_format_copy`]）保持不变，供迁移期 Tauri 版使用。

use std::time::Duration;

use super::{reject_file_content_action, SnippetService};
use crate::{
    error::AppError,
    format_copy,
    model::{PasteInput, PasteOutcome, TemplateFormatCopyInput},
    ports::{FormatClipboard, PasteInjector, TextClipboard},
};

/// 检索窗口销毁后等待合成器把焦点交还呼出前应用的时间（设计 §窗口模型，默认 250 ms）。
pub const FOCUS_RETURN_DELAY: Duration = Duration::from_millis(250);

/// 新流程的复制/粘贴结果，供 UI 决定关闭窗口与提示。
#[derive(Debug, Clone)]
pub struct InjectedPasteOutcome {
    /// `action`：`copied`（未请求或设置关闭自动粘贴）、`pasted`、`degraded`（仅复制）。
    pub paste: PasteOutcome,
    /// `degraded` 的原因（错误码 `X11_AUTOMATION_UNAVAILABLE`），UI 据此显示环境能力提示。
    pub injection_error: Option<AppError>,
    /// 编排过程中是否已调用 `close_window`（之后窗口已不存在，提示需另找位置）。
    pub window_closed: bool,
    /// 带格式复制的提示（如“公式已转为数值”）；文本片段为空。
    pub notes: Vec<String>,
}

struct InjectStep {
    action: &'static str,
    error: Option<AppError>,
    window_closed: bool,
}

fn inject_step(
    enabled: bool,
    injector: &dyn PasteInjector,
    close_window: &dyn Fn(),
    delay: Duration,
) -> InjectStep {
    if !enabled {
        return InjectStep {
            action: "copied",
            error: None,
            window_closed: false,
        };
    }
    // 先实测能力：不可用时窗口保留，由 UI 显示提示后再关闭（AC-04）。
    if let Err(error) = injector.check_available() {
        return InjectStep {
            action: "degraded",
            error: Some(error),
            window_closed: false,
        };
    }
    close_window();
    std::thread::sleep(delay);
    match injector.inject_ctrl_v() {
        Ok(()) => InjectStep {
            action: "pasted",
            error: None,
            window_closed: true,
        },
        Err(error) => InjectStep {
            action: "degraded",
            error: Some(error),
            window_closed: true,
        },
    }
}

#[cfg(test)]
fn unavailable() -> AppError {
    AppError::new(
        "X11_AUTOMATION_UNAVAILABLE",
        "当前环境无法自动粘贴，内容已复制到剪贴板。请手动按 Ctrl+V 粘贴。",
    )
}

fn check_operation_id(operation_id: &str) -> Result<(), AppError> {
    uuid::Uuid::parse_str(operation_id)
        .map(|_| ())
        .map_err(|_| AppError::validation("operationId", "operationId 必须是 UUID。"))
}

fn usage_failed() -> AppError {
    AppError::new(
        "DB_WRITE_FAILED",
        "已复制到剪贴板，但使用统计未更新。请稍后重试。",
    )
}

impl SnippetService {
    /// 文本片段：复制，按“请求标志 且 `settings.autoPaste`”自动粘贴。
    ///
    /// `close_window` 只在确定要注入时调用一次（剪贴板已确认写入之后）；本方法会阻塞
    /// [`FOCUS_RETURN_DELAY`]，调用方应在后台线程执行。
    pub fn paste_with_injector(
        &self,
        input: PasteInput,
        clipboard: &dyn TextClipboard,
        injector: &dyn PasteInjector,
        close_window: &dyn Fn(),
    ) -> Result<InjectedPasteOutcome, AppError> {
        self.paste_with_injector_after(input, clipboard, injector, close_window, FOCUS_RETURN_DELAY)
    }

    pub(crate) fn paste_with_injector_after(
        &self,
        input: PasteInput,
        clipboard: &dyn TextClipboard,
        injector: &dyn PasteInjector,
        close_window: &dyn Fn(),
        delay: Duration,
    ) -> Result<InjectedPasteOutcome, AppError> {
        check_operation_id(&input.operation_id)?;
        let snippet = self.get(&input.snippet_id)?;
        if snippet.deleted_at.is_some() {
            return Err(AppError::new("NOT_FOUND", "片段不存在或已删除。"));
        }
        reject_file_content_action(&snippet)?;
        if self.is_operation_processed(&input.operation_id)? {
            return Ok(InjectedPasteOutcome {
                paste: PasteOutcome {
                    snippet: self.item_for(&snippet),
                    action: "copied".into(),
                    target_valid: false,
                    counted: false,
                    auto_paste_disabled: false,
                },
                injection_error: None,
                window_closed: false,
                notes: Vec::new(),
            });
        }
        let setting_enabled = self.repository.get_settings()?.0.auto_paste;
        clipboard.write_text(snippet.content.clone())?;
        let step = inject_step(input.auto_paste && setting_enabled, injector, close_window, delay);
        let (updated, counted) = self
            .record_usage(&input.snippet_id, &input.operation_id)
            .map_err(|_| usage_failed())?;
        Ok(InjectedPasteOutcome {
            paste: PasteOutcome {
                snippet: self.item_for(&updated),
                action: step.action.into(),
                target_valid: step.action == "pasted",
                counted,
                auto_paste_disabled: input.auto_paste && !setting_enabled,
            },
            injection_error: step.error,
            window_closed: step.window_closed,
            notes: Vec::new(),
        })
    }

    /// 文件模板：带格式复制（成为剪贴板所有者后才继续），按同一规则自动粘贴。
    pub fn template_format_copy_with_injector(
        &self,
        input: TemplateFormatCopyInput,
        clipboard: &dyn FormatClipboard,
        injector: &dyn PasteInjector,
        close_window: &dyn Fn(),
    ) -> Result<InjectedPasteOutcome, AppError> {
        self.template_format_copy_with_injector_after(
            input,
            clipboard,
            injector,
            close_window,
            FOCUS_RETURN_DELAY,
        )
    }

    pub(crate) fn template_format_copy_with_injector_after(
        &self,
        input: TemplateFormatCopyInput,
        clipboard: &dyn FormatClipboard,
        injector: &dyn PasteInjector,
        close_window: &dyn Fn(),
        delay: Duration,
    ) -> Result<InjectedPasteOutcome, AppError> {
        check_operation_id(&input.operation_id)?;
        let (row, path) = self.live_template(&input.id)?;
        if self.is_operation_processed(&input.operation_id)? {
            let snippet = self.get(&input.id)?;
            return Ok(InjectedPasteOutcome {
                paste: PasteOutcome {
                    snippet: self.item_for(&snippet),
                    action: "copied".into(),
                    target_valid: false,
                    counted: false,
                    auto_paste_disabled: false,
                },
                injection_error: None,
                window_closed: false,
                notes: Vec::new(),
            });
        }
        let setting_enabled = self.repository.get_settings()?.0.auto_paste;
        let bytes = if matches!(row.ext.as_str(), "md" | "xlsx") {
            super::template_actions::read_template(&path)?
        } else {
            Vec::new()
        };
        let set = format_copy::build(&row.ext, &bytes, &path)?;
        clipboard.set_formats(set.formats)?;
        let step = inject_step(input.auto_paste && setting_enabled, injector, close_window, delay);
        let (updated, counted) = self
            .record_usage(&input.id, &input.operation_id)
            .map_err(|_| usage_failed())?;
        Ok(InjectedPasteOutcome {
            paste: PasteOutcome {
                snippet: self.item_for(&updated),
                action: step.action.into(),
                target_valid: step.action == "pasted",
                counted,
                auto_paste_disabled: input.auto_paste && !setting_enabled,
            },
            injection_error: step.error,
            window_closed: step.window_closed,
            notes: set.notes,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        sync::{Arc, Mutex},
    };

    use super::*;
    use crate::{
        model::{CreateSnippetInput, Snippet, TemplateImportInput},
        storage::Repository,
    };

    const NO_DELAY: Duration = Duration::ZERO;

    /// 记录端口调用顺序，用来断言“写剪贴板 → 关闭窗口 → 注入”的时序。
    #[derive(Default)]
    struct Journal(Mutex<Vec<String>>);

    impl Journal {
        fn push(&self, entry: &str) {
            self.0.lock().unwrap().push(entry.into());
        }
        fn entries(&self) -> Vec<String> {
            self.0.lock().unwrap().clone()
        }
    }

    struct Clip {
        journal: Arc<Journal>,
        fail: bool,
    }

    impl TextClipboard for Clip {
        fn write_text(&self, _text: String) -> Result<(), AppError> {
            if self.fail {
                return Err(AppError::new("CLIPBOARD_WRITE_FAILED", "模拟失败"));
            }
            self.journal.push("clipboard");
            Ok(())
        }
    }

    impl FormatClipboard for Clip {
        fn set_formats(&self, formats: Vec<(String, Vec<u8>)>) -> Result<(), AppError> {
            if self.fail {
                return Err(AppError::new("FORMAT_COPY_FAILED", "模拟失败"));
            }
            let names: Vec<_> = formats.into_iter().map(|(name, _)| name).collect();
            self.journal.push(&format!("formats:{}", names.join(",")));
            Ok(())
        }
    }

    struct Injector {
        journal: Arc<Journal>,
        available: bool,
        fail: bool,
    }

    impl PasteInjector for Injector {
        fn check_available(&self) -> Result<(), AppError> {
            if self.available {
                Ok(())
            } else {
                Err(unavailable())
            }
        }
        fn inject_ctrl_v(&self) -> Result<(), AppError> {
            if self.fail {
                return Err(unavailable());
            }
            self.journal.push("ctrl-v");
            Ok(())
        }
    }

    struct Env {
        _dir: tempfile::TempDir,
        service: SnippetService,
        journal: Arc<Journal>,
    }

    fn env() -> Env {
        let dir = tempfile::tempdir().unwrap();
        let repo = Repository::open(dir.path()).unwrap();
        let service = SnippetService::new(repo).with_templates(dir.path().join("templates"));
        Env {
            _dir: dir,
            service,
            journal: Arc::new(Journal::default()),
        }
    }

    impl Env {
        fn clip(&self, fail: bool) -> Clip {
            Clip {
                journal: Arc::clone(&self.journal),
                fail,
            }
        }

        fn injector(&self, available: bool, fail: bool) -> Injector {
            Injector {
                journal: Arc::clone(&self.journal),
                available,
                fail,
            }
        }

        fn snippet(&self, key: &str) -> Snippet {
            self.service
                .create(CreateSnippetInput {
                    key: key.into(),
                    title: key.into(),
                    content: "hello".into(),
                    aliases: vec![],
                    tags: vec![],
                    sensitive: false,
                    pinned: false,
                    group_id: None,
                    language: None,
                    request_id: uuid::Uuid::new_v4().to_string(),
                })
                .unwrap()
        }

        fn template(&self, name: &str, bytes: &[u8]) -> Snippet {
            let scratch = self._dir.path().join("scratch");
            fs::create_dir_all(&scratch).unwrap();
            let path = scratch.join(name);
            fs::write(&path, bytes).unwrap();
            self.service
                .template_import(TemplateImportInput {
                    source_paths: vec![path.to_string_lossy().into_owned()],
                    group_id: None,
                    request_id: uuid::Uuid::new_v4().to_string(),
                })
                .unwrap()
                .created
                .remove(0)
        }

        fn set_auto_paste(&self, enabled: bool) {
            let (mut settings, revision) = self.service.repository.get_settings().unwrap();
            settings.auto_paste = enabled;
            self.service
                .repository
                .update_settings(&settings, revision)
                .unwrap();
        }

        fn usage(&self, id: &str) -> i64 {
            self.service.get(id).unwrap().usage_count
        }

        fn paste(
            &self,
            id: &str,
            operation_id: &str,
            auto_paste: bool,
            clip: &Clip,
            injector: &Injector,
        ) -> Result<InjectedPasteOutcome, AppError> {
            let journal = Arc::clone(&self.journal);
            self.service.paste_with_injector_after(
                PasteInput {
                    snippet_id: id.into(),
                    operation_id: operation_id.into(),
                    auto_paste,
                },
                clip,
                injector,
                &move || journal.push("close-window"),
                NO_DELAY,
            )
        }

        fn format_copy(
            &self,
            id: &str,
            auto_paste: bool,
            clip: &Clip,
            injector: &Injector,
        ) -> Result<InjectedPasteOutcome, AppError> {
            let journal = Arc::clone(&self.journal);
            self.service.template_format_copy_with_injector_after(
                TemplateFormatCopyInput {
                    id: id.into(),
                    operation_id: uuid::Uuid::new_v4().to_string(),
                    auto_paste,
                },
                clip,
                injector,
                &move || journal.push("close-window"),
                NO_DELAY,
            )
        }
    }

    fn op() -> String {
        uuid::Uuid::new_v4().to_string()
    }

    #[test]
    fn focus_return_delay_defaults_to_250_ms() {
        assert_eq!(FOCUS_RETURN_DELAY, Duration::from_millis(250));
    }

    #[test]
    fn auto_paste_writes_clipboard_then_closes_window_then_injects_and_counts_once() {
        let env = env();
        let item = env.snippet("hello");
        let outcome = env
            .paste(&item.id, &op(), true, &env.clip(false), &env.injector(true, false))
            .unwrap();
        assert_eq!(env.journal.entries(), ["clipboard", "close-window", "ctrl-v"]);
        assert_eq!(outcome.paste.action, "pasted");
        assert!(outcome.paste.target_valid);
        assert!(outcome.paste.counted);
        assert!(outcome.window_closed);
        assert!(outcome.injection_error.is_none());
        assert_eq!(env.usage(&item.id), 1);
    }

    #[test]
    fn injector_unavailable_degrades_to_copy_keeps_window_and_still_counts() {
        let env = env();
        let item = env.snippet("hello");
        let outcome = env
            .paste(&item.id, &op(), true, &env.clip(false), &env.injector(false, false))
            .unwrap();
        assert_eq!(env.journal.entries(), ["clipboard"]);
        assert_eq!(outcome.paste.action, "degraded");
        assert!(!outcome.paste.target_valid);
        assert!(!outcome.window_closed, "window stays open to show the capability notice");
        assert_eq!(
            outcome.injection_error.map(|e| e.code),
            Some("X11_AUTOMATION_UNAVAILABLE")
        );
        assert_eq!(env.usage(&item.id), 1);
    }

    #[test]
    fn injection_failure_after_close_degrades_and_never_reports_pasted() {
        let env = env();
        let item = env.snippet("hello");
        let outcome = env
            .paste(&item.id, &op(), true, &env.clip(false), &env.injector(true, true))
            .unwrap();
        assert_eq!(env.journal.entries(), ["clipboard", "close-window"]);
        assert_eq!(outcome.paste.action, "degraded");
        assert!(outcome.window_closed);
        assert!(outcome.injection_error.is_some());
        assert_eq!(env.usage(&item.id), 1);
    }

    #[test]
    fn clipboard_failure_neither_injects_nor_counts() {
        let env = env();
        let item = env.snippet("hello");
        let error = env
            .paste(&item.id, &op(), true, &env.clip(true), &env.injector(true, false))
            .unwrap_err();
        assert_eq!(error.code, "CLIPBOARD_WRITE_FAILED");
        assert!(env.journal.entries().is_empty());
        assert_eq!(env.usage(&item.id), 0);
    }

    #[test]
    fn auto_paste_setting_off_copies_only_and_flags_disabled() {
        let env = env();
        env.set_auto_paste(false);
        let item = env.snippet("hello");
        let outcome = env
            .paste(&item.id, &op(), true, &env.clip(false), &env.injector(true, false))
            .unwrap();
        assert_eq!(env.journal.entries(), ["clipboard"]);
        assert_eq!(outcome.paste.action, "copied");
        assert!(outcome.paste.auto_paste_disabled);
        assert!(!outcome.window_closed);
        assert_eq!(env.usage(&item.id), 1);
    }

    #[test]
    fn copy_only_request_never_touches_injector() {
        let env = env();
        let item = env.snippet("hello");
        let outcome = env
            .paste(&item.id, &op(), false, &env.clip(false), &env.injector(true, false))
            .unwrap();
        assert_eq!(env.journal.entries(), ["clipboard"]);
        assert_eq!(outcome.paste.action, "copied");
        assert!(!outcome.paste.auto_paste_disabled);
    }

    #[test]
    fn same_operation_id_counts_once_and_skips_clipboard() {
        let env = env();
        let item = env.snippet("hello");
        let operation = op();
        let clip = env.clip(false);
        let injector = env.injector(true, false);
        env.paste(&item.id, &operation, true, &clip, &injector).unwrap();
        let again = env.paste(&item.id, &operation, true, &clip, &injector).unwrap();
        assert!(!again.paste.counted);
        assert_eq!(env.journal.entries(), ["clipboard", "close-window", "ctrl-v"]);
        assert_eq!(env.usage(&item.id), 1);
    }

    #[test]
    fn text_paste_rejects_file_templates_and_bad_operation_ids() {
        let env = env();
        let template = env.template("notes.md", b"# hi\n");
        let error = env
            .paste(&template.id, &op(), true, &env.clip(false), &env.injector(true, false))
            .unwrap_err();
        assert_eq!(error.code, "TEMPLATE_ACTION_UNSUPPORTED");
        let item = env.snippet("hello");
        let error = env
            .paste(&item.id, "not-a-uuid", true, &env.clip(false), &env.injector(true, false))
            .unwrap_err();
        assert_eq!(error.code, "VALIDATION_FAILED");
        assert!(env.journal.entries().is_empty());
    }

    #[test]
    fn template_format_copy_with_auto_paste_follows_the_same_order() {
        let env = env();
        let template = env.template("notes.md", b"# Title\n\nbody\n");
        let outcome = env
            .format_copy(&template.id, true, &env.clip(false), &env.injector(true, false))
            .unwrap();
        let entries = env.journal.entries();
        assert_eq!(entries.len(), 3, "{entries:?}");
        assert!(entries[0].starts_with("formats:") && entries[0].contains("text/html"));
        assert_eq!(&entries[1..], ["close-window", "ctrl-v"]);
        assert_eq!(outcome.paste.action, "pasted");
        assert_eq!(env.usage(&template.id), 1);
    }

    #[test]
    fn template_format_copy_failure_is_not_counted() {
        let env = env();
        let template = env.template("notes.md", b"# Title\n");
        let error = env
            .format_copy(&template.id, true, &env.clip(true), &env.injector(true, false))
            .unwrap_err();
        assert_eq!(error.code, "FORMAT_COPY_FAILED");
        assert!(env.journal.entries().is_empty());
        assert_eq!(env.usage(&template.id), 0);
    }

    #[test]
    fn template_format_copy_degrades_when_injector_unavailable() {
        let env = env();
        let template = env.template("report.pdf", b"%PDF-1.4\n");
        let outcome = env
            .format_copy(&template.id, true, &env.clip(false), &env.injector(false, false))
            .unwrap();
        assert_eq!(outcome.paste.action, "degraded");
        assert!(!outcome.window_closed);
        assert_eq!(env.usage(&template.id), 1);
    }
}
