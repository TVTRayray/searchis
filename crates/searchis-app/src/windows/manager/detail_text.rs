//! 右栏文本片段表单（契约 35；Tauri 版 `ManagerWindow.tsx` 表单部分）：标题区（复制 / 快速粘贴 /
//! 回收站或恢复 / 彻底删除）、基本信息（Key、标题）、文本内容（gpui-kit 代码编辑器，按语言高亮；
//! 敏感片段默认遮挡且不载入正文）、元信息（分组、语言、别名、标签）、行为（敏感、固定）与保存栏。

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Editor, Input};
use gpui_kit::component::select::Select;
use gpui_kit::component::{Disableable as _, Icon, Sizable as _};
use gpui_kit::{
    AnyElement, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement, Styled, div, px,
};

use super::detail::{editor_page, field, form_card, grid, hint, save_bar, save_error_line, section, switch_row};
use super::editing::SnippetForm;
use super::form::Field;
use super::{ManagerWindow, TrashOp};
use crate::style::{self, ButtonTier};
use crate::theme::{active_tokens, font, radius};

/// 编辑区高度（Tauri 版 CodeMirror 最小 176、最大 420）。
const EDITOR_HEIGHT: f32 = 300.0;

fn fill_input(input: &Entity<gpui_kit::component::input::InputState>, label: &'static str, disabled: bool, mono: bool, cx: &Context<ManagerWindow>) -> AnyElement {
    let mut el = Input::new(input).appearance(false).disabled(disabled).aria_label(label);
    if mono {
        el = el.font_family(font::MONO);
    }
    style::input_fill(el, cx).into_any_element()
}

impl ManagerWindow {
    pub(super) fn text_form(&self, form: &SnippetForm, cx: &mut Context<Self>) -> AnyElement {
        let t = active_tokens(cx);
        let readonly = form.deleted;

        // ---------------------------------------------------------------- 标题区
        let (heading, status, dot) = if form.is_new() {
            ("创建新文本片段".to_string(), "新建模式", t.accent.hsla())
        } else if form.deleted {
            (self.selected_title(), "已删除", t.fg_muted.hsla())
        } else {
            (self.selected_title(), "已加密保存", t.success.hsla())
        };
        let mut actions = div().flex().flex_none().items_center().gap(px(8.));
        if let Some(id) = form.id.clone() {
            if form.deleted {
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
                actions = actions
                    .child(
                        style::button("manager-copy", ButtonTier::Secondary, cx)
                            .small()
                            .icon(Icon::new(if form.copied { IconName::Check } else { IconName::Copy }))
                            .label(if form.copied { "已复制" } else { "仅复制" })
                            .on_click(cx.listener(|this, _, _, cx| this.copy_text(cx))),
                    )
                    // Tauri 版管理窗口的“快速粘贴”同样只复制（焦点仍在管理窗口，没有粘贴目标）。
                    .child(
                        style::button("manager-quick-paste", ButtonTier::Primary, cx)
                            .small()
                            .label("快速粘贴")
                            .on_click(cx.listener(|this, _, _, cx| this.copy_text(cx))),
                    )
                    .child(
                        style::icon_button("manager-trash", IconName::Trash, "放入回收站", cx)
                            .disabled(self.busy)
                            .on_click(cx.listener(move |this, _, _, cx| this.run_trash_op(TrashOp::Move(id.clone()), cx))),
                    );
            }
        }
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
                    .child(div().flex_none().size(px(8.)).rounded(px(radius::PILL)).bg(dot))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .child(div().min_w_0().truncate().child(style::heading(heading, 22., cx)))
                            .child(div().mt(px(3.)).text_size(px(11.5)).text_color(t.fg_muted.hsla()).child(status)),
                    ),
            )
            .child(actions);

        // ---------------------------------------------------------------- 基本信息
        let basics = section(
            "基本信息",
            Some(hint("用 Key 找到它，用标题认出它。", cx)),
            grid(vec![
                field(
                    "Key",
                    "唯一快速检索标识 (支持 Ctrl+Z)",
                    fill_input(&form.key, "Key", readonly, true, cx),
                    form.field_error(Field::Key),
                    cx,
                ),
                field(
                    "标题",
                    "展示名称 (支持 Ctrl+Z)",
                    fill_input(&form.title, "标题", readonly, false, cx),
                    form.field_error(Field::Title),
                    cx,
                ),
            ]),
            false,
            cx,
        );

        // ---------------------------------------------------------------- 文本内容
        let mut tools = div()
            .flex()
            .items_center()
            .gap(px(10.))
            .text_size(px(11.5))
            .text_color(t.fg_muted.hsla());
        if form.sensitive {
            tools = tools.child(
                style::button("manager-reveal", ButtonTier::Quiet, cx)
                    .small()
                    .icon(Icon::new(if form.revealed { IconName::EyeOff } else { IconName::Eye }))
                    .label(if form.revealed { "隐藏" } else { "显示明文" })
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_reveal(window, cx))),
            );
        }
        tools = tools.child(format!("{} 字符", form.char_count));
        let body: AnyElement = if form.sensitive && !form.revealed {
            // 遮挡面板：不含正文；编辑器此时未载入正文（契约 35）。
            div()
                .id("manager-sensitive-panel")
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(6.))
                .h(px(EDITOR_HEIGHT * 0.6))
                .rounded(px(radius::CARD))
                .bg(t.code_block.hsla())
                .cursor_pointer()
                .text_size(px(12.))
                .text_color(t.fg_muted.hsla())
                .role(Role::Button)
                .aria_label("显示敏感文本正文")
                .child(style::icon(IconName::Shield, 24., cx).text_color(t.warning.hsla()))
                .child(div().font_weight(FontWeight::SEMIBOLD).text_color(t.fg.hsla()).child("敏感文本正文默认已安全隐藏"))
                .child("点击此处或按 Ctrl+Shift+H 显示明文正文")
                .on_click(cx.listener(|this, _, window, cx| this.toggle_reveal(window, cx)))
                .into_any_element()
        } else {
            div()
                .p(px(4.))
                .rounded(px(radius::CARD))
                .bg(t.input.hsla())
                .child(
                    Editor::new(&form.editor)
                        .appearance(false)
                        .bordered(false)
                        .readonly(readonly)
                        .aria_label("文本内容")
                        .h(px(EDITOR_HEIGHT)),
                )
                .into_any_element()
        };
        let mut content_body = div().flex().flex_col().gap(px(6.)).child(body);
        if let Some(error) = form.field_error(Field::Content) {
            content_body = content_body.child(div().text_size(px(11.5)).text_color(t.danger.hsla()).child(error.to_string()));
        }
        let content = section("文本内容", Some(tools.into_any_element()), content_body, false, cx);

        // ---------------------------------------------------------------- 元信息
        let meta = section(
            "元信息",
            Some(hint("别名和标签帮助你更快找到片段。", cx)),
            grid(vec![
                field(
                    "分组",
                    "最多 3 层",
                    style::input_fill(Select::new(&form.group).accessibility_label("分组").disabled(readonly).appearance(false), cx),
                    None,
                    cx,
                ),
                field(
                    "语言",
                    "只影响高亮与徽标",
                    style::input_fill(
                        Select::new(&form.language).accessibility_label("语言").disabled(readonly).appearance(false),
                        cx,
                    ),
                    form.field_error(Field::Language),
                    cx,
                ),
                field(
                    "别名",
                    "英文逗号分隔 (支持 Ctrl+Z)",
                    fill_input(&form.aliases, "别名", readonly, false, cx),
                    form.field_error(Field::Aliases),
                    cx,
                ),
                field(
                    "标签",
                    "英文逗号分隔 (支持 Ctrl+Z)",
                    fill_input(&form.tags, "标签", readonly, false, cx),
                    form.field_error(Field::Tags),
                    cx,
                ),
            ]),
            false,
            cx,
        );

        // ---------------------------------------------------------------- 行为
        let behaviour = section(
            "行为",
            Some(hint("控制片段在检索和编辑时的表现。", cx)),
            div()
                .flex()
                .gap(px(14.))
                .child(switch_row(
                    "manager-sensitive",
                    "敏感内容防护",
                    "开启后默认隐藏正文内容",
                    form.sensitive,
                    readonly,
                    cx.listener(|this, checked: &bool, _, cx| this.set_form_flag(Some(*checked), None, cx)),
                    cx,
                ))
                .child(switch_row(
                    "manager-pinned",
                    "固定到顶部",
                    "在检索列表中优先靠前显示",
                    form.pinned,
                    readonly,
                    cx.listener(|this, checked: &bool, _, cx| this.set_form_flag(None, Some(*checked), cx)),
                    cx,
                )),
            true,
            cx,
        );

        let card = form_card(cx).child(basics).child(content).child(meta).child(behaviour);

        // ---------------------------------------------------------------- 保存栏
        let mut page = editor_page().child(header).child(card);
        if !readonly {
            let status: AnyElement = match form.error.as_ref().filter(|e| e.field == Field::Other) {
                Some(error) => save_error_line(&error.text, error.code == "REVISION_CONFLICT", cx),
                None => div()
                    .child(if form.saving {
                        "正在保存…"
                    } else if form.dirty {
                        "有未保存的修改（Ctrl+S 保存）。"
                    } else {
                        "保存后会写入本地加密数据库。"
                    })
                    .into_any_element(),
            };
            // 每个界面最多一个主按钮：编辑已有片段时“快速粘贴”是主按钮，保存为次要。
            let tier = if form.is_new() { ButtonTier::Primary } else { ButtonTier::Secondary };
            let button = style::button("manager-save", tier, cx)
                .label("保存片段数据")
                .disabled(form.saving)
                .on_click(cx.listener(|this, _, _, cx| this.save_detail(cx)));
            page = page.child(save_bar(status, button, cx));
        }
        page.into_any_element()
    }

    /// 选中条目的标题（标题区）：保存后以列表数据为准。
    fn selected_title(&self) -> String {
        self.selected_row().map(|r| r.title.clone()).unwrap_or_default()
    }
}
