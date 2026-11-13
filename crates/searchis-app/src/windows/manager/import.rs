//! 文件模板导入（System Spec `file-templates`“导入与新建文件模板”）：系统文件选择对话框
//! （gpui `prompt_for_paths`，经 xdg-desktop-portal）与拖入窗口（gpui 外部路径拖放），
//! 都导入到当前分组视图对应的分组；多文件一次导入，逐个拒绝的文件只报告数量与错误码。

use std::path::PathBuf;

use gpui_kit::{Context, PathPromptOptions};
use searchis_core::model::TemplateImportInput;

use super::form;
use super::{ManagerWindow, Notice};
use crate::probe;

/// 文件选择对话框打不开时的提示（xdg-desktop-portal 缺失或拒绝）：失败对象 + 原因 + 下一步。
pub const PICKER_UNAVAILABLE: &str =
    "无法打开系统文件选择对话框：xdg-desktop-portal 不可用或拒绝了请求。请安装并启动 xdg-desktop-portal-kde，或把文件直接拖进窗口导入。";

impl ManagerWindow {
    /// “导入文件…”（“+”菜单或 Ctrl+I）。
    pub(super) fn pick_and_import(&mut self, cx: &mut Context<Self>) {
        if self.service(cx).is_none() || self.importing {
            return;
        }
        probe::emit("manager-import-pick", &[]);
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("导入".into()),
        });
        let group = self.current_group();
        cx.spawn(async move |this, cx| {
            let picked = receiver.await;
            let _ = this.update(cx, |this, cx| match picked {
                Ok(Ok(Some(paths))) => {
                    probe::emit("manager-import-picked", &[("count", &paths.len())]);
                    this.import_paths(paths, group, "picker", cx);
                }
                Ok(Ok(None)) => probe::emit("manager-import-picked", &[("count", &"cancelled")]),
                Ok(Err(_)) | Err(_) => {
                    probe::emit("manager-import-picked", &[("count", &"unavailable")]);
                    this.notice = Some(Notice { error: true, text: PICKER_UNAVAILABLE.to_string() });
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// 导入一批外部文件（选择或拖入）到 `group_id`；完成后选中第一个新模板。
    pub(super) fn import_paths(
        &mut self,
        paths: Vec<PathBuf>,
        group_id: Option<String>,
        source: &'static str,
        cx: &mut Context<Self>,
    ) {
        let Some(service) = self.service(cx) else {
            return;
        };
        if paths.is_empty() || self.importing {
            return;
        }
        self.importing = true;
        cx.notify();
        let input = TemplateImportInput {
            source_paths: paths.iter().map(|p| p.to_string_lossy().into_owned()).collect(),
            group_id,
            request_id: uuid::Uuid::new_v4().to_string(),
        };
        let task = cx.background_executor().spawn(async move { service.template_import(input) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.importing = false;
                match result {
                    Ok(outcome) => {
                        probe::emit(
                            "manager-import",
                            &[
                                ("source", &source),
                                ("created", &outcome.created.len()),
                                ("rejected", &outcome.rejected.len()),
                                ("auto-imported", &outcome.created.iter().all(|s| s.file_auto_imported)),
                            ],
                        );
                        let (ok, text) = form::import_summary(&outcome);
                        this.notice = Some(Notice { error: !ok, text });
                        match outcome.created.first() {
                            Some(first) => this.select_after_reload(first.id.clone(), cx),
                            None => this.reload(cx),
                        }
                    }
                    Err(error) => {
                        probe::emit("manager-import", &[("source", &source), ("result", &error.code)]);
                        this.notice = Some(Notice {
                            error: true,
                            text: format!("导入失败：{}（{}）", error.message, error.code),
                        });
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}

impl ManagerWindow {
    /// 拖入文件时覆盖在窗口上的提示层（Tauri 版 `manager-drop-overlay`）：说明目标分组与大小上限。
    pub(super) fn drop_overlay(&self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        use gpui_kit::assets::IconName;
        use gpui_kit::{
            FontWeight, InteractiveElement as _, IntoElement as _, ParentElement as _, Role,
            StatefulInteractiveElement as _, Styled as _, div, px,
        };

        let t = crate::theme::active_tokens(cx);
        let target = match self.current_group().and_then(|id| self.library.group(&id)) {
            Some(group) => format!("导入到分组「{}」；单个文件不超过 20 MB。", group.name),
            None => "导入到未分组；单个文件不超过 20 MB。".to_string(),
        };
        div()
            .id("manager-drop-overlay")
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .bg(t.canvas.hsla().opacity(0.92))
            .border_2()
            .border_color(t.accent.hsla())
            .rounded(px(crate::theme::radius::CARD))
            .text_color(t.fg.hsla())
            .role(Role::Status)
            .aria_label("松开以导入文件")
            .child(crate::style::icon(IconName::Upload, 28., cx))
            .child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child("松开以导入文件"))
            .child(div().text_size(px(12.)).text_color(t.fg_muted.hsla()).child(target))
            .into_any_element()
    }
}
