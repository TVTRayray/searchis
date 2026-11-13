//! 右栏路由与共用构件：文本片段表单（[`super::detail_text`]）、文件模板详情（[`super::detail_file`]）、
//! 详情载入前的摘要（标题、Key、类型、分组、标签与使用次数，从不含正文）、快捷键清单与设置占位
//! （设置视图由 G6 填充）。

use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::Disableable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, div, px,
};
use searchis_core::error::AppError;

use super::editing::Detail;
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
            ManagerRoute::Library => match (&self.detail, self.selected_row()) {
                (Some(Detail::Text(form)), _) => self.text_form(form, cx),
                (Some(Detail::File(form)), _) => self.file_detail(form, cx),
                // 完整记录载入前先显示摘要。
                (None, Some(row)) => self.summary(row, cx),
                (None, None) => self.no_selection(cx),
            },
            ManagerRoute::NewSnippet => match &self.detail {
                Some(Detail::Text(form)) => self.text_form(form, cx),
                _ => page("新建文本片段", "填写 Key、标题与正文后保存。", cx),
            },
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

/// 右栏页面容器（与 Tauri 版 `.manager-editor-inner` 同宽同边距）。
pub(super) fn editor_page() -> gpui_kit::Div {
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
}

/// 表单卡片（18px 圆角、surface 底、细边框），内部分节以分隔线隔开。
pub(super) fn form_card(cx: &Context<ManagerWindow>) -> gpui_kit::Div {
    let t = active_tokens(cx);
    div()
        .flex()
        .flex_col()
        .bg(t.surface.hsla())
        .border_1()
        .border_color(t.border.hsla())
        .rounded(px(radius::CARD))
}

/// 卡片中的一节：标题 + 右侧说明 + 内容。`last` 为 false 时底部有分隔线。
pub(super) fn section(
    title: &'static str,
    hint: Option<AnyElement>,
    body: impl IntoElement,
    last: bool,
    cx: &Context<ManagerWindow>,
) -> AnyElement {
    let t = active_tokens(cx);
    let mut heading = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(title));
    if let Some(hint) = hint {
        heading = heading.child(hint);
    }
    let el = div().flex().flex_col().gap(px(12.)).px(px(20.)).py(px(18.)).child(heading).child(body);
    if last { el.into_any_element() } else { el.border_b_1().border_color(t.border.hsla()).into_any_element() }
}

/// 分节右侧的说明文字。
pub(super) fn hint(text: &'static str, cx: &Context<ManagerWindow>) -> AnyElement {
    div().text_size(px(11.5)).text_color(active_tokens(cx).fg_muted.hsla()).child(text).into_any_element()
}

/// 两列表单网格。
pub(super) fn grid(cells: Vec<AnyElement>) -> impl IntoElement {
    let mut grid = div().flex().flex_col().gap(px(12.));
    let mut cells = cells.into_iter();
    while let Some(first) = cells.next() {
        let mut row = div().flex().gap(px(14.)).child(div().flex_1().min_w_0().child(first));
        row = match cells.next() {
            Some(second) => row.child(div().flex_1().min_w_0().child(second)),
            None => row.child(div().flex_1()),
        };
        grid = grid.child(row);
    }
    grid
}

/// 带标签与说明的字段；`error` 为就地错误（Key 冲突、校验失败）。
pub(super) fn field(
    label: &'static str,
    note: &'static str,
    control: impl IntoElement,
    error: Option<&str>,
    cx: &Context<ManagerWindow>,
) -> AnyElement {
    let t = active_tokens(cx);
    let mut el = div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(
            div()
                .flex()
                .items_baseline()
                .gap(px(6.))
                .text_size(px(12.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(label)
                .child(div().font_weight(FontWeight::NORMAL).text_color(t.fg_muted.hsla()).child(note)),
        )
        .child(control);
    if let Some(error) = error {
        el = el.child(
            div()
                .id("manager-field-error")
                .text_size(px(11.5))
                .text_color(t.danger.hsla())
                .role(Role::Alert)
                .aria_label(error.to_string())
                .child(error.to_string()),
        );
    }
    el.into_any_element()
}

/// 开关行（敏感内容防护、固定到顶部）。
pub(super) fn switch_row(
    id: &'static str,
    title: &'static str,
    note: &'static str,
    checked: bool,
    disabled: bool,
    on_change: impl Fn(&bool, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
    cx: &Context<ManagerWindow>,
) -> AnyElement {
    let t = active_tokens(cx);
    div()
        .flex()
        .flex_1()
        .min_w_0()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .px(px(16.))
        .py(px(12.))
        .border_1()
        .border_color(t.border.hsla())
        .rounded(px(radius::CARD))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(title))
                .child(div().text_size(px(11.5)).text_color(t.fg_muted.hsla()).child(note)),
        )
        .child(
            gpui_kit::component::switch::Switch::new(id)
                .checked(checked)
                .disabled(disabled)
                .accessibility_label(title)
                .color(t.accent.hsla())
                .on_change(on_change),
        )
        .into_any_element()
}

/// 保存栏：左侧状态 / 错误，右侧保存按钮。
pub(super) fn save_bar(status: impl IntoElement, button: impl IntoElement, cx: &Context<ManagerWindow>) -> AnyElement {
    let t = active_tokens(cx);
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(14.))
        .pt(px(14.))
        .border_t_1()
        .border_color(t.border.hsla())
        .text_size(px(12.))
        .text_color(t.fg_muted.hsla())
        .child(div().flex_1().min_w_0().child(status))
        .child(button)
        .into_any_element()
}

/// 保存栏左侧的错误行（REVISION_CONFLICT / 写入失败等，带“重新载入”）。
pub(super) fn save_error_line(text: &str, conflict: bool, cx: &mut Context<ManagerWindow>) -> AnyElement {
    let t = active_tokens(cx);
    let mut line = div()
        .id("manager-save-error")
        .flex()
        .items_center()
        .gap(px(8.))
        .text_color(t.danger.hsla())
        .role(Role::Alert)
        .aria_label(text.to_string())
        .child(div().flex_1().min_w_0().child(text.to_string()));
    if conflict {
        line = line.child(
            style::button("manager-reload-detail", ButtonTier::Quiet, cx)
                .small()
                .label("重新载入")
                .on_click(cx.listener(|this, _, _, cx| this.reload_detail(cx))),
        );
    }
    line.into_any_element()
}
