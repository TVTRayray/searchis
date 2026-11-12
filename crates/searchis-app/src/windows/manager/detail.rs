//! 右栏：G5a 只显示选中条目的摘要（回收站条目带恢复 / 彻底删除）、新建文本片段表单骨架、
//! 快捷键清单与设置占位；编辑表单与编辑器由 G5b（`snippet-editing`）、设置视图由 G6 填充。
//! 摘要只含标题、Key、类型、分组、标签与使用次数，敏感片段只显示遮挡提示，从不含正文。

use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::Disableable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, div, px,
};
use searchis_core::error::AppError;

use super::keys::SHORTCUTS;
use super::model::{Row, short_date};
use super::{ManagerRoute, ManagerWindow};
use crate::style::{self, ButtonTier};
use crate::theme::{active_tokens, font, radius};
use crate::windows::quick_search::row as qrow;

impl ManagerWindow {
    pub(super) fn detail(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = active_tokens(cx);
        let body = match self.route {
            ManagerRoute::Library => match self.selected_row() {
                Some(row) => self.summary(row, cx),
                None => self.no_selection(cx),
            },
            ManagerRoute::NewSnippet => self.new_form(cx),
            ManagerRoute::Settings(section) => page(section.label(), "设置", cx),
            ManagerRoute::Shortcuts => self.shortcut_list(cx),
        };
        div()
            .id("manager-detail")
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(t.surface.hsla())
            .overflow_y_scroll()
            .child(body)
    }

    fn no_selection(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = active_tokens(cx);
        div()
            .flex()
            .flex_col()
            .flex_1()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .p(px(24.))
            .text_size(px(12.))
            .text_color(t.fg_muted.hsla())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(52.))
                    .rounded(px(radius::PILL))
                    .bg(t.icon_bg.hsla())
                    .child(style::icon(IconName::Layers, 24., cx)),
            )
            .child(style::heading("未选择任何片段", 20., cx))
            .child(div().child("在左侧选择一个片段查看详情，或直接新建。"))
            .child(
                style::button("manager-detail-new", ButtonTier::Primary, cx)
                    .label("新建片段")
                    .on_click(cx.listener(|this, _, window, cx| this.start_new(None, window, cx))),
            )
            .into_any_element()
    }

    /// 选中条目摘要：标题、状态、操作与元信息；不含正文。
    fn summary(&self, row: &Row, cx: &mut Context<Self>) -> AnyElement {
        let t = active_tokens(cx);
        let id = row.id.clone();
        let status_color = if row.deleted { t.fg_muted.hsla() } else { t.success.hsla() };
        let mut actions = div().flex().flex_none().items_center().gap(px(8.));
        if row.deleted {
            let restore_id = id.clone();
            let purge_id = id.clone();
            actions = actions
                .child(
                    style::button("manager-restore", ButtonTier::Secondary, cx)
                        .small()
                        .icon(Icon::new(IconName::RotateCcw))
                        .label("恢复")
                        .disabled(self.busy)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.run_trash_op(super::TrashOp::Restore(restore_id.clone()), cx)
                        })),
                )
                .child(
                    Button::new("manager-purge")
                        .rounded(px(radius::PILL))
                        .danger()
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
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.run_trash_op(super::TrashOp::Move(id.clone()), cx)
                    })),
            );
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
                    .child(div().flex_none().size(px(8.)).rounded(px(radius::PILL)).bg(status_color))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .child(div().min_w_0().truncate().child(style::heading(row.title.clone(), 22., cx)))
                            .child(
                                div()
                                    .mt(px(3.))
                                    .text_size(px(11.5))
                                    .text_color(t.fg_muted.hsla())
                                    .child(if row.deleted { "已删除" } else { "已加密保存" }),
                            ),
                    ),
            )
            .child(actions);

        let kind_text = if row.is_file {
            match row.file_ext.as_deref().filter(|e| !e.is_empty()) {
                Some(ext) => format!("文件模板 · {}", ext.to_uppercase()),
                None => "文件模板".to_string(),
            }
        } else {
            match qrow::type_badge("text", &row.language, None) {
                Some(language) => format!("文本片段 · {language}"),
                None => "文本片段".to_string(),
            }
        };
        let group_name = row
            .group_id
            .as_deref()
            .and_then(|id| self.library.group(id))
            .map_or_else(|| "未分组".to_string(), |g| g.name.clone());
        let tags = if row.tags.is_empty() { "无".to_string() } else { row.tags.join("、") };
        let mut facts = div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(fact("Key", row.key.clone(), true, cx))
            .child(fact("类型", kind_text, false, cx))
            .child(fact("分组", group_name, false, cx))
            .child(fact("标签", tags, false, cx))
            .child(fact("使用次数", row.usage_count.to_string(), false, cx));
        let date = short_date(&row.updated_at);
        if !date.is_empty() {
            facts = facts.child(fact("更新于", date, false, cx));
        }
        if row.pinned {
            facts = facts.child(fact("固定", "已固定到顶部".to_string(), false, cx));
        }
        if row.is_file && row.file_missing {
            facts = facts.child(fact("状态", "文件缺失".to_string(), false, cx));
        }

        let mut card = div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .p(px(18.))
            .bg(t.surface.hsla())
            .border_1()
            .border_color(t.border.hsla())
            .rounded(px(radius::CARD))
            .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child("基本信息"))
            .child(facts);
        if row.sensitive && !row.is_file {
            // 敏感文本正文默认遮挡；摘要里永远不展示正文。
            card = card.child(
                div()
                    .id("manager-sensitive-panel")
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(6.))
                    .p(px(18.))
                    .rounded(px(radius::CARD))
                    .bg(t.code_block.hsla())
                    .text_size(px(12.))
                    .text_color(t.fg_muted.hsla())
                    .role(Role::Group)
                    .aria_label("敏感文本正文已隐蔽")
                    .child(style::icon(IconName::Shield, 24., cx).text_color(t.warning.hsla()))
                    .child(div().font_weight(FontWeight::SEMIBOLD).text_color(t.fg.hsla()).child("敏感文本正文默认已安全隐蔽"))
                    .child("详情中不会显示正文。"),
            );
        }
        div()
            .flex()
            .flex_col()
            .w_full()
            .max_w(px(760.))
            .mx_auto()
            .gap(px(18.))
            .px(px(28.))
            .pt(px(22.))
            .pb(px(30.))
            .child(header)
            .child(card)
            .into_any_element()
    }

    /// 新建文本片段表单骨架：Key 输入框获得焦点；其余字段与保存由 G5b 提供。
    fn new_form(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = active_tokens(cx);
        let Some(form) = &self.form else {
            return page("新建文本片段", "填写 Key、标题与正文后保存。", cx);
        };
        let labelled = |label: &'static str, hint: &'static str, input: Input| {
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(6.))
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap(px(6.))
                        .text_size(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(label)
                        .child(div().font_weight(FontWeight::NORMAL).text_color(t.fg_muted.hsla()).child(hint)),
                )
                .child(style::input_fill(input, cx))
        };
        div()
            .flex()
            .flex_col()
            .w_full()
            .max_w(px(760.))
            .mx_auto()
            .gap(px(18.))
            .px(px(28.))
            .pt(px(22.))
            .pb(px(30.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .pb(px(14.))
                    .border_b_1()
                    .border_color(t.border.hsla())
                    .child(div().flex_none().size(px(8.)).rounded(px(radius::PILL)).bg(t.accent.hsla()))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(style::heading("创建新文本片段", 22., cx))
                            .child(div().mt(px(3.)).text_size(px(11.5)).text_color(t.fg_muted.hsla()).child("新建模式")),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .p(px(18.))
                    .bg(t.surface.hsla())
                    .border_1()
                    .border_color(t.border.hsla())
                    .rounded(px(radius::CARD))
                    .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child("基本信息"))
                    .child(
                        div()
                            .flex()
                            .gap(px(14.))
                            .child(labelled(
                                "Key",
                                "唯一快速检索标识",
                                Input::new(&form.key).appearance(false).aria_label("Key"),
                            ))
                            .child(labelled(
                                "标题",
                                "展示名称",
                                Input::new(&form.title).appearance(false).aria_label("标题"),
                            )),
                    )
                    .child(style::muted_text("正文、分组、语言、别名与标签等字段随片段编辑一并提供。", cx)),
            )
            .into_any_element()
    }

    fn shortcut_list(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = active_tokens(cx);
        let mut list = div().flex().flex_col().gap(px(2.));
        for (keys, description) in SHORTCUTS {
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .py(px(8.))
                    .border_b_1()
                    .border_color(t.border.hsla())
                    .text_size(px(12.5))
                    .child(div().text_color(t.fg_secondary.hsla()).child(*description))
                    .child(style::kbd(*keys, cx)),
            );
        }
        div()
            .flex()
            .flex_col()
            .w_full()
            .max_w(px(760.))
            .mx_auto()
            .gap(px(14.))
            .px(px(28.))
            .pt(px(22.))
            .pb(px(30.))
            .child(style::heading("快捷键速查", 28., cx))
            .child(style::muted_text("管理窗口快捷键；检索窗口快捷键见其底栏。", cx))
            .child(list)
            .into_any_element()
    }

    pub(super) fn error_page(&self, error: &AppError, cx: &mut Context<Self>) -> impl IntoElement {
        let t = active_tokens(cx);
        div().size_full().flex().items_center().justify_center().p_8().child(style::card(
            cx,
            div()
                .flex()
                .flex_col()
                .gap_3()
                .p_8()
                .max_w(px(560.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(style::icon(IconName::TriangleAlert, 22., cx).text_color(t.danger.hsla()))
                        .child(style::heading("无法打开数据库", 24., cx)),
                )
                // core 的错误信息是固定文案（失败对象 + 原因 + 下一步），不含用户数据。
                .child(div().text_color(t.fg_secondary.hsla()).child(error.message.clone()))
                .child(style::muted_text(format!("错误码：{}", error.code), cx))
                .child(style::muted_text(
                    "Searchis 仍在后台运行；修复数据目录或密钥文件后，通过托盘“退出”并重新启动。",
                    cx,
                )),
        ))
    }
}

/// 标题 + 说明的简单页（设置占位、表单缺省）。
fn page(title: impl Into<SharedString>, hint: &'static str, cx: &Context<ManagerWindow>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .gap_2()
        .p_8()
        .child(style::heading(title, 28., cx))
        .child(style::muted_text(hint, cx))
        .into_any_element()
}

/// 摘要里的一行“标签：值”。
fn fact(label: &'static str, value: String, mono: bool, cx: &Context<ManagerWindow>) -> impl IntoElement {
    let t = active_tokens(cx);
    let mut value_el = div().flex_1().min_w_0().text_size(px(13.)).text_color(t.fg.hsla()).child(value);
    if mono {
        value_el = value_el.font_family(font::MONO);
    }
    div()
        .flex()
        .items_baseline()
        .gap(px(14.))
        .child(div().flex_none().w(px(72.)).text_size(px(12.)).text_color(t.fg_muted.hsla()).child(label))
        .child(value_el)
}
