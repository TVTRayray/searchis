//! 备份与重置流程（System Spec `settings-backup`）：zip 导出（估算与上限、敏感确认、进度）、
//! 导入（校验、预览、Key 冲突选择、进度、失败回滚提示）、重置示例数据确认。
//! 全部耗时操作在后台线程调用 core，界面只轮询进度；对话框与文案来自 [`crate::windows::dialogs`]
//! 与 [`super::text`]。

use std::path::PathBuf;
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{ButtonVariant, ButtonVariants as _};
use gpui_kit::component::{Disableable as _, Icon, Sizable as _, WindowExt as _};
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement, PathPromptOptions, Styled, Window, div, px,
};
use searchis_core::error::AppError;
use searchis_core::model::{BackupProgress, ImportCommitInput, ImportValidation};

use super::{Busy, SettingsView, rule};
use crate::probe;
use crate::style::{self, ButtonTier};
use crate::theme::{active_tokens, font};
use crate::windows::dialogs::{self, ConflictChoice};
use crate::windows::manager::{Notice, run_on, settings_text as text};

/// 进度轮询间隔：只刷新界面，不影响后台线程。
const TICK: Duration = Duration::from_millis(80);

/// 只有“知道了”按钮的提示对话框（失败原因、无效备份、超过上限）。
fn info_dialog(window: &mut Window, cx: &mut App, title: &'static str, body: String) {
    probe::emit("dialog", &[("kind", &"backup-info"), ("title", &title)]);
    window.open_alert_dialog(cx, move |alert, _, _| {
        alert.title(title).description(body.clone()).ok_text("知道了")
    });
}

impl SettingsView {
    // ------------------------------------------------------------------ 进度

    /// 进入进行中状态并轮询进度（后台线程写进度，这里只触发重绘）。
    fn begin_busy(&mut self, label: &'static str, cx: &mut Context<Self>) -> Busy {
        let busy = Busy::new(label);
        self.busy = Some(busy.clone());
        probe::emit("settings-busy", &[("label", &label), ("active", &true)]);
        cx.notify();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                let keep = this.update(cx, |this, cx| {
                    if this.busy.is_none() {
                        return false;
                    }
                    cx.notify();
                    true
                });
                if !matches!(keep, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
        busy
    }

    fn end_busy(&mut self, cx: &mut Context<Self>) {
        self.busy = None;
        probe::emit("settings-busy", &[("active", &false)]);
        cx.notify();
    }

    fn progress_sink(busy: &Busy) -> impl Fn(BackupProgress) + Send + Sync + 'static {
        let (done, total) = (busy.done.clone(), busy.total.clone());
        move |progress: BackupProgress| {
            total.store(progress.total, std::sync::atomic::Ordering::Relaxed);
            done.store(progress.done, std::sync::atomic::Ordering::Relaxed);
        }
    }

    // ------------------------------------------------------------------ 导出

    pub(super) fn start_export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(service) = self.service.clone() else {
            return;
        };
        if self.busy.is_some() {
            return;
        }
        let handle = window.window_handle();
        let task = cx.background_executor().spawn(async move { service.export_preview("") });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = cx.update_window(handle, |_, window, cx| {
                let _ = this.update(cx, |this, cx| this.export_previewed(result, window, cx));
            });
        })
        .detach();
    }

    fn export_previewed(
        &mut self,
        result: Result<searchis_core::model::ExportPreview, AppError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match result {
            Err(error) => {
                probe::emit("backup-export", &[("stage", &"preview"), ("result", &error.code)]);
                info_dialog(window, cx, "导出失败", text::error_text(&error));
            }
            Ok(preview) if preview.exceeds_limit => {
                probe::emit("backup-export", &[("stage", &"preview"), ("result", &"exceeds-limit")]);
                info_dialog(window, cx, "备份内容超过上限", text::export_limit_text(&preview));
            }
            Ok(preview) if preview.sensitive_count > 0 => {
                probe::emit(
                    "backup-export",
                    &[("stage", &"preview"), ("result", &"sensitive"), ("count", &preview.sensitive_count)],
                );
                let view = cx.entity().downgrade();
                dialogs::open_sensitive_export_dialog(
                    window,
                    cx,
                    preview.sensitive_count,
                    preview.template_count,
                    move |window, cx| {
                        if let Some(view) = view.upgrade() {
                            view.update(cx, |this, cx| this.pick_export_path(window, cx));
                        }
                    },
                );
            }
            Ok(preview) => {
                probe::emit(
                    "backup-export",
                    &[("stage", &"preview"), ("result", &"ok"), ("snippets", &preview.snippet_count)],
                );
                self.pick_export_path(window, cx);
            }
        }
    }

    /// 保存位置：系统“保存文件”对话框（xdg-desktop-portal），默认放在导出目录。
    fn pick_export_path(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dir = {
            let configured = Self::effective_export_dir(&self.settings, self.paths.as_ref());
            if configured.is_empty() { std::env::var("HOME").unwrap_or_default() } else { configured }
        };
        let name = text::backup_file_name(chrono::Local::now().naive_local());
        let receiver = cx.prompt_for_new_path(&PathBuf::from(dir), Some(&name));
        let handle = window.window_handle();
        cx.spawn(async move |this, cx| {
            let picked = receiver.await;
            let _ = cx.update_window(handle, |_, window, cx| {
                let _ = this.update(cx, |this, cx| match picked {
                    Ok(Ok(Some(path))) => {
                        probe::emit("backup-export", &[("stage", &"path-picked")]);
                        this.run_export(path, cx);
                    }
                    Ok(Ok(None)) => probe::emit("backup-export", &[("stage", &"path-cancelled")]),
                    Ok(Err(_)) | Err(_) => {
                        probe::emit("backup-export", &[("stage", &"path-picker"), ("result", &"unavailable")]);
                        info_dialog(window, cx, "导出失败", text::PORTAL_FILE_UNAVAILABLE.to_string());
                    }
                });
            });
        })
        .detach();
    }

    fn run_export(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let Some(service) = self.service.clone() else {
            return;
        };
        let busy = self.begin_busy("正在导出备份…", cx);
        let sink = Self::progress_sink(&busy);
        let target = path.to_string_lossy().into_owned();
        let task = cx
            .background_executor()
            .spawn(async move { service.export_confirm_with(&target, &sink) });
        self.finish_with_window(task, move |this, result, window, cx| {
            this.end_busy(cx);
            match result {
                Ok(outcome) => {
                    probe::emit(
                        "backup-export",
                        &[
                            ("stage", &"done"),
                            ("result", &"ok"),
                            ("snippets", &outcome.snippet_count),
                            ("templates", &outcome.template_count),
                        ],
                    );
                    this.notice = Some(Notice::info(text::export_done_text(&outcome)));
                    this.last_export = Some(outcome.path);
                }
                Err(error) => {
                    probe::emit("backup-export", &[("stage", &"done"), ("result", &error.code)]);
                    info_dialog(window, cx, "导出失败", text::error_text(&error));
                }
            }
            cx.notify();
        }, cx);
    }

    /// 等待后台任务，再在有 `Window` 的上下文里处理结果（对话框需要窗口）。
    fn finish_with_window<T: 'static>(
        &mut self,
        task: gpui_kit::Task<T>,
        done: impl FnOnce(&mut Self, T, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let handle = self.handle;
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = cx.update_window(handle, |_, window, cx| {
                let _ = this.update(cx, |this, cx| done(this, result, window, cx));
            });
        })
        .detach();
    }

    // ------------------------------------------------------------------ 导入

    pub(super) fn start_import(&mut self, cx: &mut Context<Self>) {
        if self.service.is_none() || self.busy.is_some() {
            return;
        }
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("导入".into()),
        });
        let handle = self.handle;
        cx.spawn(async move |this, cx| {
            let picked = receiver.await;
            let _ = cx.update_window(handle, |_, window, cx| {
                let _ = this.update(cx, |this, cx| match picked {
                    Ok(Ok(Some(paths))) => match paths.into_iter().next() {
                        Some(path) => {
                            probe::emit("backup-import", &[("stage", &"picked")]);
                            this.run_validate(path, cx);
                        }
                        None => probe::emit("backup-import", &[("stage", &"cancelled")]),
                    },
                    Ok(Ok(None)) => probe::emit("backup-import", &[("stage", &"cancelled")]),
                    Ok(Err(_)) | Err(_) => {
                        probe::emit("backup-import", &[("stage", &"picker"), ("result", &"unavailable")]);
                        info_dialog(window, cx, "导入失败", text::PORTAL_FILE_UNAVAILABLE.to_string());
                    }
                });
            });
        })
        .detach();
    }

    fn run_validate(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let Some(service) = self.service.clone() else {
            return;
        };
        let busy = self.begin_busy("正在校验并解压备份…", cx);
        let sink = Self::progress_sink(&busy);
        let source = path.to_string_lossy().into_owned();
        let task = cx
            .background_executor()
            .spawn(async move { service.import_validate_with(&source, &sink) });
        self.finish_with_window(task, move |this, result, window, cx| {
            this.end_busy(cx);
            match result {
                Err(error) => {
                    probe::emit("backup-import", &[("stage", &"validate"), ("result", &error.code)]);
                    info_dialog(window, cx, "导入失败", text::import_failed_text(&error));
                }
                Ok(validation) if !validation.valid => {
                    probe::emit(
                        "backup-import",
                        &[("stage", &"validate"), ("result", &"invalid"), ("errors", &validation.errors.len())],
                    );
                    let mut body = String::from("IMPORT_SCHEMA_INVALID：备份内容未通过校验，未导入任何内容。");
                    for line in &validation.errors {
                        body.push_str("\n· ");
                        body.push_str(line);
                    }
                    info_dialog(window, cx, "备份文件无效", body);
                }
                Ok(validation) => this.preview_import(path, validation, window, cx),
            }
        }, cx);
    }

    /// 预览：无冲突时确认导入；有冲突时由 Key 冲突对话框选择“覆盖并导入”或取消（取消不导入任何内容）。
    fn preview_import(&mut self, path: PathBuf, validation: ImportValidation, window: &mut Window, cx: &mut Context<Self>) {
        probe::emit(
            "backup-import",
            &[
                ("stage", &"preview"),
                ("new", &validation.new_count),
                ("update", &validation.update_count),
                ("conflicts", &validation.conflict_count),
            ],
        );
        let summary = text::import_preview_text(&validation);
        let view = cx.entity().downgrade();
        let token = validation.import_token.clone();
        let decide = move |choice: ConflictChoice, cx: &mut App| {
            let Some(view) = view.upgrade() else {
                return;
            };
            view.update(cx, |this, cx| match choice {
                ConflictChoice::Overwrite => this.run_commit(path.clone(), token.clone(), true, cx),
                ConflictChoice::Cancel => this.discard_import(&token, cx),
            });
        };
        if validation.conflict_count > 0 {
            dialogs::open_key_conflict_dialog(
                window,
                cx,
                validation.conflict_count as usize,
                validation.conflict_keys.clone(),
                Some(&summary),
                move |choice, _, cx| decide(choice, cx),
            );
        } else {
            let decide = std::rc::Rc::new(decide);
            let (ok, cancel) = (decide.clone(), decide);
            window.open_alert_dialog(cx, move |alert, _, _| {
                let (ok, cancel) = (ok.clone(), cancel.clone());
                alert
                    .title("导入备份预览")
                    .description(summary.clone())
                    .ok_text("确认导入")
                    .cancel_text("取消")
                    .show_cancel(true)
                    .on_ok(move |_, _, cx| {
                        ok(ConflictChoice::Overwrite, cx);
                        true
                    })
                    .on_cancel(move |_, _, cx| {
                        cancel(ConflictChoice::Cancel, cx);
                        true
                    })
            });
        }
    }

    fn discard_import(&mut self, token: &str, cx: &mut Context<Self>) {
        probe::emit("backup-import", &[("stage", &"discarded")]);
        if let Some(service) = self.service.clone() {
            let token = token.to_string();
            cx.background_executor().spawn(async move { service.import_discard(&token) }).detach();
        }
    }

    fn run_commit(&mut self, path: PathBuf, token: String, overwrite: bool, cx: &mut Context<Self>) {
        let Some(service) = self.service.clone() else {
            return;
        };
        let busy = self.begin_busy("正在导入备份…", cx);
        let sink = Self::progress_sink(&busy);
        let input = ImportCommitInput {
            path: path.to_string_lossy().into_owned(),
            import_token: token,
            overwrite_conflicts: overwrite,
        };
        let task = cx
            .background_executor()
            .spawn(async move { service.import_commit_with(&input, &sink) });
        self.finish_with_window(task, move |this, result, window, cx| {
            this.end_busy(cx);
            match result {
                Ok(outcome) => {
                    probe::emit(
                        "backup-import",
                        &[
                            ("stage", &"done"),
                            ("result", &"ok"),
                            ("inserted", &outcome.inserted),
                            ("updated", &outcome.updated),
                            ("replaced", &outcome.replaced),
                        ],
                    );
                    this.notice = Some(Notice::info(text::import_done_text(&outcome)));
                    this.data_changed(cx);
                }
                Err(error) => {
                    probe::emit("backup-import", &[("stage", &"done"), ("result", &error.code)]);
                    info_dialog(window, cx, "导入失败", text::import_failed_text(&error));
                }
            }
            cx.notify();
        }, cx);
    }

    /// 导入 / 重置之后让片段库重新载入并重新扫描（Tauri 版 `onDataChanged`）。
    fn data_changed(&mut self, cx: &mut Context<Self>) {
        let (settings, actual) = Self::read_settings(self.service.as_deref());
        self.settings = settings;
        self.autostart_actual = actual;
        self.resync = true;
        let manager = self.manager.clone();
        cx.defer(move |cx| run_on(&manager, cx, |manager, cx| manager.data_changed(cx)));
    }

    // ------------------------------------------------------------------ 重置

    pub(super) fn confirm_reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy.is_some() {
            return;
        }
        probe::emit("dialog", &[("kind", &"reset-examples")]);
        let view = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |alert, _, _| {
            let view = view.clone();
            alert
                .title("重置示例数据？")
                .description(text::RESET_CONFIRM_TEXT)
                .ok_text("确认重置")
                .ok_variant(ButtonVariant::Danger)
                .cancel_text("取消")
                .show_cancel(true)
                .on_ok(move |_, _, cx| {
                    if let Some(view) = view.upgrade() {
                        view.update(cx, |this, cx| this.run_reset(cx));
                    }
                    true
                })
        });
    }

    fn run_reset(&mut self, cx: &mut Context<Self>) {
        let Some(service) = self.service.clone() else {
            return;
        };
        self.begin_busy("正在重置示例数据…", cx);
        let task = cx.background_executor().spawn(async move { service.reset_examples() });
        self.finish_with_window(task, move |this, result, window, cx| {
            this.end_busy(cx);
            match result {
                Ok(count) => {
                    probe::emit("backup-reset", &[("result", &"ok"), ("count", &count)]);
                    this.notice = Some(Notice::info(text::reset_done_text(count)));
                    this.data_changed(cx);
                }
                Err(error) => {
                    probe::emit("backup-reset", &[("result", &error.code)]);
                    info_dialog(window, cx, "重置失败", text::error_text(&error));
                }
            }
            cx.notify();
        }, cx);
    }

    // ------------------------------------------------------------------ 渲染

    pub(super) fn backup_body(&self, cx: &mut Context<Self>) -> AnyElement {
        let busy = self.busy.is_some();
        let action = |title: &'static str,
                      note: &'static str,
                      extra: Option<String>,
                      button: gpui_kit::component::button::Button,
                      cx: &Context<Self>| {
            let t = active_tokens(cx);
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(16.))
                .py(px(6.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .gap(px(2.))
                        .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(title))
                        .child(div().text_size(px(12.)).text_color(t.fg_muted.hsla()).child(note))
                        .children(extra.map(|path| {
                            div()
                                .id("settings-last-export")
                                .font_family(font::MONO)
                                .text_size(px(12.))
                                .text_color(t.fg_muted.hsla())
                                .child(format!("上次导出：{path}"))
                        })),
                )
                .child(div().flex_none().child(button))
        };
        div()
            .flex()
            .flex_col()
            .child(action(
                "导出备份",
                "分组、片段、回收站记录、允许备份的设置与全部模板文件。",
                self.last_export.clone(),
                style::button("settings-export-backup", ButtonTier::Secondary, cx)
                    .small()
                    .icon(Icon::new(IconName::Download))
                    .label("导出…")
                    .disabled(busy)
                    .on_click(cx.listener(|this, _, window, cx| this.start_export(window, cx))),
                cx,
            ))
            .child(rule(cx))
            .child(action(
                "导入备份",
                "接受 zip 备份包和旧版 JSON 备份；先校验并预览，确认后才写入。",
                None,
                style::button("settings-import-backup", ButtonTier::Secondary, cx)
                    .small()
                    .icon(Icon::new(IconName::Upload))
                    .label("选择文件…")
                    .disabled(busy)
                    .on_click(cx.listener(|this, _, _, cx| this.start_import(cx))),
                cx,
            ))
            .child(rule(cx))
            .child(action(
                "重置示例数据",
                "清除全部片段、分组和文件模板（含文件），再写入内置示例。建议先导出备份。",
                None,
                gpui_kit::component::button::Button::new("settings-reset-examples")
                    .rounded(px(crate::theme::radius::PILL))
                    .danger()
                    .small()
                    .icon(Icon::new(IconName::RotateCcw))
                    .label("重置")
                    .disabled(busy)
                    .on_click(cx.listener(|this, _, window, cx| this.confirm_reset(window, cx))),
                cx,
            ))
            .into_any_element()
    }
}
