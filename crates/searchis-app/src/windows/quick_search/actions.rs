//! 检索窗口的条目动作在后台线程执行（复制、带格式复制、自动粘贴、导出、打开），
//! 结果经通道回到 UI 线程。自动粘贴的“销毁窗口 → 等待焦点交还 → 注入”由 core 编排
//! （[`SnippetService::paste_with_injector`]），本模块只把 core 的关闭回调转成 [`JobEvent::CloseWindow`]。

use std::sync::Arc;
use std::time::{Duration, Instant};

use searchis_core::error::AppError;
use searchis_core::model::{CopyInput, PasteInput, TemplateExportInput, TemplateFormatCopyInput, TemplateOpenInput};
use searchis_core::ports::{FormatClipboard, PasteInjector, TextClipboard};
use searchis_core::service::SnippetService;

use super::keys::ItemAction;

/// 需要经后台线程执行的动作。
#[derive(Debug, Clone)]
pub struct Job {
    pub action: ItemAction,
    pub id: String,
}

impl Job {
    /// 探针与日志里的动作名（不含任何用户数据）。
    pub fn name(&self) -> &'static str {
        action_name(self.action)
    }
}

pub fn action_name(action: ItemAction) -> &'static str {
    match action {
        ItemAction::CopyText => "copy-text",
        ItemAction::PasteText => "paste-text",
        ItemAction::FormatCopy { auto_paste: false } => "format-copy",
        ItemAction::FormatCopy { auto_paste: true } => "format-paste",
        ItemAction::Export => "export",
        ItemAction::Open => "open",
        ItemAction::Edit => "edit",
    }
}

/// 复制类动作的结果。
#[derive(Debug, Clone)]
pub struct Copied {
    pub usage_count: i64,
    /// `copied` / `pasted` / `degraded`。
    pub action: String,
    pub auto_paste_disabled: bool,
    pub injection_error: Option<AppError>,
    pub window_closed: bool,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone)]
pub enum JobOutcome {
    Copied(Copied),
    Exported { path: String, counted: bool },
    Opened,
}

#[derive(Debug)]
pub enum JobEvent {
    /// core 已确认剪贴板写入并决定注入：UI 现在销毁检索窗口，焦点交还呼出前的应用。
    CloseWindow,
    Done {
        result: Result<JobOutcome, AppError>,
        /// 从按键到动作完成（含剪贴板确认）的耗时。
        elapsed: Duration,
    },
}

/// 平台端口（UI 线程收集后交给后台线程）。
pub struct Ports {
    pub text: Arc<dyn TextClipboard>,
    pub formats: Arc<dyn FormatClipboard>,
    pub injector: Arc<dyn PasteInjector>,
}

/// 在独立线程执行动作。自动粘贴会阻塞等待焦点交还，因此不占用 gpui 后台执行器。
pub fn spawn(
    job: Job,
    started: Instant,
    service: Arc<SnippetService>,
    ports: Ports,
) -> async_channel::Receiver<JobEvent> {
    let (tx, rx) = async_channel::unbounded();
    let worker_tx = tx.clone();
    let spawned = std::thread::Builder::new()
        .name("searchis-quick-action".into())
        .spawn(move || {
            let close_tx = worker_tx.clone();
            let close_window = move || {
                let _ = close_tx.send_blocking(JobEvent::CloseWindow);
            };
            let result = run(&job, &service, &ports, &close_window);
            let _ = worker_tx.send_blocking(JobEvent::Done {
                result,
                elapsed: started.elapsed(),
            });
        });
    if spawned.is_err() {
        let _ = tx.send_blocking(JobEvent::Done {
            result: Err(AppError::new("INTERNAL_ERROR", "无法启动后台任务。请重试。")),
            elapsed: started.elapsed(),
        });
    }
    rx
}

fn operation_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

fn run(job: &Job, service: &SnippetService, ports: &Ports, close_window: &dyn Fn()) -> Result<JobOutcome, AppError> {
    match job.action {
        ItemAction::CopyText => {
            let outcome = service.copy(
                CopyInput {
                    id: job.id.clone(),
                    operation_id: operation_id(),
                    keep_open: false,
                },
                ports.text.as_ref(),
            )?;
            Ok(JobOutcome::Copied(Copied {
                usage_count: outcome.snippet.usage_count,
                action: "copied".into(),
                auto_paste_disabled: false,
                injection_error: None,
                window_closed: false,
                notes: Vec::new(),
            }))
        }
        ItemAction::PasteText => {
            let outcome = service.paste_with_injector(
                PasteInput {
                    snippet_id: job.id.clone(),
                    operation_id: operation_id(),
                    auto_paste: true,
                },
                ports.text.as_ref(),
                ports.injector.as_ref(),
                close_window,
            )?;
            Ok(JobOutcome::Copied(copied(outcome)))
        }
        ItemAction::FormatCopy { auto_paste } => {
            let outcome = service.template_format_copy_with_injector(
                TemplateFormatCopyInput {
                    id: job.id.clone(),
                    operation_id: operation_id(),
                    auto_paste,
                },
                ports.formats.as_ref(),
                ports.injector.as_ref(),
                close_window,
            )?;
            Ok(JobOutcome::Copied(copied(outcome)))
        }
        ItemAction::Export => {
            let outcome = service.template_export(TemplateExportInput {
                id: job.id.clone(),
                operation_id: operation_id(),
            })?;
            Ok(JobOutcome::Exported {
                path: outcome.path,
                counted: outcome.counted,
            })
        }
        ItemAction::Open => {
            service.template_open(TemplateOpenInput {
                id: job.id.clone(),
                desktop_id: None,
            })?;
            Ok(JobOutcome::Opened)
        }
        ItemAction::Edit => Err(AppError::new("INTERNAL_ERROR", "编辑不经后台任务执行。")),
    }
}

fn copied(outcome: searchis_core::service::InjectedPasteOutcome) -> Copied {
    Copied {
        usage_count: outcome.paste.snippet.usage_count,
        action: outcome.paste.action,
        auto_paste_disabled: outcome.paste.auto_paste_disabled,
        injection_error: outcome.injection_error,
        window_closed: outcome.window_closed,
        notes: outcome.notes,
    }
}

/// 自动粘贴被设置关闭时的提示（与 Tauri 版 `AUTO_PASTE_OFF` 一致）。
pub const AUTO_PASTE_OFF: &str = "自动粘贴已在设置中关闭";

/// 复制完成后窗口内要显示的提示；为空时立即关闭窗口（Tauri 版 `closeWithNotices`）。
pub fn copy_notices(copied: &Copied) -> Vec<String> {
    let mut notices = copied.notes.clone();
    if copied.auto_paste_disabled {
        notices.push(AUTO_PASTE_OFF.into());
    }
    if copied.action == "degraded"
        && !copied.window_closed
        && let Some(error) = &copied.injection_error
    {
        notices.push(error.message.clone());
    }
    notices
}

/// 导出成功提示（与 Tauri 版一致）。
pub fn export_notice(path: &str) -> String {
    if path.is_empty() { "已导出".into() } else { format!("已导出到 {path}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn copied(action: &str) -> Copied {
        Copied {
            usage_count: 1,
            action: action.into(),
            auto_paste_disabled: false,
            injection_error: None,
            window_closed: false,
            notes: vec![],
        }
    }

    #[test]
    fn plain_copy_and_paste_close_without_notice() {
        assert!(copy_notices(&copied("copied")).is_empty());
        assert!(copy_notices(&copied("pasted")).is_empty());
    }

    #[test]
    fn auto_paste_off_and_degraded_show_notices_before_closing() {
        let mut off = copied("copied");
        off.auto_paste_disabled = true;
        assert_eq!(copy_notices(&off), vec![AUTO_PASTE_OFF.to_string()]);

        let mut degraded = copied("degraded");
        degraded.injection_error = Some(AppError::new("X11_AUTOMATION_UNAVAILABLE", "自动粘贴不可用"));
        assert_eq!(copy_notices(&degraded), vec!["自动粘贴不可用".to_string()]);
        // 注入在窗口关闭之后失败：窗口已不存在，不在窗口内提示。
        degraded.window_closed = true;
        assert!(copy_notices(&degraded).is_empty());

        let mut notes = copied("copied");
        notes.notes = vec!["公式已转为数值".into()];
        notes.auto_paste_disabled = true;
        assert_eq!(copy_notices(&notes), vec!["公式已转为数值".to_string(), AUTO_PASTE_OFF.to_string()]);
    }

    #[test]
    fn export_notice_shows_path() {
        assert_eq!(export_notice("/tmp/a.xlsx"), "已导出到 /tmp/a.xlsx");
        assert_eq!(export_notice(""), "已导出");
    }

    #[test]
    fn action_names_carry_no_user_data() {
        assert_eq!(action_name(ItemAction::FormatCopy { auto_paste: true }), "format-paste");
        assert_eq!(action_name(ItemAction::CopyText), "copy-text");
    }
}
