//! 右栏文件模板详情（契约 35；Tauri 版 `FileTemplateDetail.tsx`）：标题区、文件缺失提示、
//! 文件信息卡片（实时文件名、大小、修改时间、自动导入；打开 / 打开方式… / 导出 / 带格式复制）、
//! 元数据表单（标题即文件名、Key、分组、标签、别名、固定）与保存栏。不预览文件内容，没有敏感开关。

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::select::Select;
use gpui_kit::component::{Disableable as _, Icon, Sizable as _};
use gpui_kit::{
    AnyElement, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement as _, Styled, div, px,
};

use super::detail::{editor_page, field, form_card, grid, hint, save_bar, save_error_line, section, switch_row};
use super::editing::{TemplateAction, TemplateForm};
use super::form::{self, Field};
use super::{ManagerWindow, TrashOp};
use crate::style::{self, ButtonTier};
use crate::theme::{active_tokens, font, radius};
use crate::windows::quick_search::row as qrow;

fn fill_input(
    input: &Entity<gpui_kit::component::input::InputState>,
    label: &'static str,
    disabled: bool,
    mono: bool,
    cx: &Context<ManagerWindow>,
) -> AnyElement {
    let mut el = Input::new(input).appearance(false).disabled(disabled).aria_label(label);
    if mono {
        el = el.font_family(font::MONO);
    }
    style::input_fill(el, cx).into_any_element()
}

/// 修改时间：`YYYY-MM-DD HH:MM`（core 给出 RFC 3339 时间）。
fn short_time(value: &str) -> String {
    value.get(..16).map(|v| v.replace('T', " ")).unwrap_or_default()
}

impl ManagerWindow {
    pub(super) fn file_detail(&self, form: &TemplateForm, cx: &mut Context<Self>) -> AnyElement {
        let t = active_tokens(cx);
        let snippet = &form.snippet;
        let trashed = snippet.deleted_at.is_some();
        let category = qrow::file_category(snippet.file_ext.as_deref());
        let mark = |cx: &Context<Self>| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(32.))
                .rounded(px(radius::PILL))
                .bg(t.icon_bg.hsla())
                .child(style::icon(category.icon(), 14., cx).text_color(category.color(t).hsla()))
        };

        // ---------------------------------------------------------------- 标题区
        let id = snippet.id.clone();
        let mut actions = div().flex().flex_none().items_center().gap(px(8.));
        if trashed {
            let purge_id = id.clone();
            actions = actions
                .child(
                    style::button("manager-restore", ButtonTier::Secondary, cx)
                        .small()
                        .icon(Icon::new(IconName::RotateCcw))
                        .label("恢复")
                        .disabled(self.busy)
                        .on_click(cx.listener(move |this, _, _, cx| this.run_trash_op(TrashOp::Restore(id.clone()), cx))),
                )
                .child(
                    Button::new("manager-purge")
                        .rounded(px(radius::PILL))
                        .with_variant(gpui_kit::component::button::ButtonVariant::Danger)
                        .small()
                        .icon(Icon::new(IconName::Trash))
                        .label("彻底删除")
                        .disabled(self.busy)
                        .on_click(cx.listener(move |this, _, window, cx| this.confirm_purge(purge_id.clone(), window, cx))),
                );
        } else {
            actions = actions.child(
                style::icon_button("manager-trash", IconName::Trash, "放入回收站", cx)
                    .disabled(self.busy)
                    .on_click(cx.listener(move |this, _, _, cx| this.run_trash_op(TrashOp::Move(id.clone()), cx))),
            );
        }
        let state = if snippet.file_missing {
            "文件缺失"
        } else if trashed {
            "已删除"
        } else {
            "文件模板"
        };
        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(14.))
            .pb(px(14.))
            .border_b_1()
            .border_color(t.border.hsla())
            .child(
                div()
                    .flex()
                    .min_w_0()
                    .items_center()
                    .gap(px(10.))
                    .child(mark(cx))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .child(div().min_w_0().truncate().child(style::heading(snippet.title.clone(), 22., cx)))
                            .child(
                                div()
                                    .mt(px(3.))
                                    .text_size(px(11.5))
                                    .text_color(t.fg_muted.hsla())
                                    .child(format!("{state} · 文件以明文保存在模板目录")),
                            ),
                    ),
            )
            .child(actions);
        let mut page = editor_page().child(header);

        if snippet.file_missing {
            page = page.child(
                div()
                    .id("manager-missing-banner")
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .px(px(14.))
                    .py(px(10.))
                    .rounded(px(radius::ROW))
                    .border_1()
                    .border_color(t.danger.hsla())
                    .text_size(px(12.))
                    .text_color(t.danger.hsla())
                    .role(Role::Status)
                    .child(style::icon(IconName::TriangleAlert, 16., cx).text_color(t.danger.hsla()))
                    .child("文件缺失：模板目录里找不到这个文件。放回原位后重新扫描即可自动恢复。"),
            );
        }

        // ---------------------------------------------------------------- 文件信息卡片
        let mut meta = form::format_bytes(snippet.file_size);
        if let Some(mtime) = snippet.file_mtime.as_deref().map(short_time).filter(|s| !s.is_empty()) {
            meta.push_str(&format!(" · 修改于 {mtime}"));
        }
        if snippet.file_auto_imported {
            meta.push_str(" · 自动导入");
        }
        let mut file_card = div()
            .id("manager-file-card")
            .flex()
            .flex_col()
            .gap(px(12.))
            .p(px(18.))
            .bg(t.surface.hsla())
            .border_1()
            .border_color(t.border.hsla())
            .rounded(px(radius::CARD))
            .role(Role::Group)
            .aria_label("文件信息")
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(mark(cx))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(13.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(form.file_name.clone()),
                            )
                            .child(div().text_size(px(11.5)).text_color(t.fg_muted.hsla()).child(meta)),
                    ),
            );
        if !trashed {
            let blocked = snippet.file_missing || form.action_busy;
            file_card = file_card.child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(
                        style::button("manager-open", ButtonTier::Primary, cx)
                            .small()
                            .icon(Icon::new(IconName::ExternalLink))
                            .label("打开")
                            .disabled(form.action_busy)
                            .on_click(cx.listener(|this, _, _, cx| this.run_template_action(TemplateAction::Open(None), cx))),
                    )
                    .child(
                        style::button("manager-open-with", ButtonTier::Secondary, cx)
                            .small()
                            .icon(Icon::new(IconName::AppWindow))
                            .label("打开方式…")
                            .disabled(form.action_busy)
                            .on_click(cx.listener(|this, _, window, cx| this.open_with_dialog(window, cx))),
                    )
                    .child(
                        style::button("manager-export", ButtonTier::Secondary, cx)
                            .small()
                            .icon(Icon::new(IconName::Download))
                            .label("导出")
                            .tooltip("导出一份副本到导出目录")
                            .disabled(blocked)
                            .on_click(cx.listener(|this, _, _, cx| this.run_template_action(TemplateAction::Export, cx))),
                    )
                    .child(
                        style::button("manager-format-copy", ButtonTier::Secondary, cx)
                            .small()
                            .icon(Icon::new(IconName::Copy))
                            .label("带格式复制")
                            .tooltip("带格式复制到剪贴板（不自动粘贴）")
                            .disabled(blocked)
                            .on_click(cx.listener(|this, _, _, cx| this.run_template_action(TemplateAction::FormatCopy, cx))),
                    ),
            );
        }
        page = page.child(file_card);
        if let Some((ok, text)) = &form.action_result {
            page = page.child(
                div()
                    .id("manager-file-action-result")
                    .text_size(px(12.))
                    .text_color(if *ok { t.fg_secondary.hsla() } else { t.danger.hsla() })
                    .role(if *ok { Role::Status } else { Role::Alert })
                    .aria_label(text.clone())
                    .child(text.clone()),
            );
        }

        // ---------------------------------------------------------------- 元数据表单
        let basics = section(
            "基本信息",
            Some(hint("标题就是文件名，改标题会同步重命名文件。", cx)),
            grid(vec![
                field(
                    "标题",
                    "同时是文件名（不含扩展名）",
                    fill_input(&form.title, "模板标题", trashed, false, cx),
                    form.field_error(Field::Title),
                    cx,
                ),
                field(
                    "Key",
                    "唯一快速检索标识",
                    fill_input(&form.key, "模板 Key", trashed, true, cx),
                    form.field_error(Field::Key),
                    cx,
                ),
                field(
                    "分组",
                    "移动分组会同步移动文件",
                    style::input_fill(Select::new(&form.group).accessibility_label("分组").disabled(trashed).appearance(false), cx),
                    None,
                    cx,
                ),
                field("标签", "英文逗号分隔", fill_input(&form.tags, "标签", trashed, false, cx), form.field_error(Field::Tags), cx),
                field(
                    "别名",
                    "英文逗号分隔",
                    fill_input(&form.aliases, "别名", trashed, false, cx),
                    form.field_error(Field::Aliases),
                    cx,
                ),
            ]),
            false,
            cx,
        );
        let behaviour = section(
            "行为",
            None,
            div().flex().child(switch_row(
                "manager-template-pinned",
                "固定到顶部",
                "在检索列表中优先靠前显示",
                form.pinned,
                trashed,
                cx.listener(|this, checked: &bool, _, cx| this.set_form_flag(None, Some(*checked), cx)),
                cx,
            )),
            true,
            cx,
        );
        page = page.child(form_card(cx).child(basics).child(behaviour));

        if !trashed {
            let status: AnyElement = match form.error.as_ref().filter(|e| e.field == Field::Other) {
                Some(error) => save_error_line(&error.text, error.code == "REVISION_CONFLICT", cx),
                None => div()
                    .child(if form.saving {
                        "正在保存…"
                    } else if form.dirty {
                        "有未保存的修改（Ctrl+S 保存）。"
                    } else {
                        "保存会同步更新文件名与所在目录。"
                    })
                    .into_any_element(),
            };
            // “打开”是本界面的主按钮；保存为次要。自动导入的模板未修改也可保存（确认自动生成的 Key）。
            let button = style::button("manager-save", ButtonTier::Secondary, cx)
                .label("保存模板信息")
                .disabled(form.saving || (!form.dirty && !snippet.file_auto_imported))
                .on_click(cx.listener(|this, _, _, cx| this.save_detail(cx)));
            page = page.child(save_bar(status, button, cx));
        }
        page.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::short_time;

    #[test]
    fn mtime_is_shortened_to_minutes() {
        assert_eq!(short_time("2026-11-12T10:11:53.123Z"), "2026-11-12 10:11");
        assert_eq!(short_time("bad"), "");
    }
}
