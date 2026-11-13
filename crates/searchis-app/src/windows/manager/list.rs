//! 中栏（System Spec `manager-window`“管理窗口三栏骨架”）：搜索框、类型筛选、状态行、
//! 虚拟列表（10,000 条时只渲染可见行）与空状态。列表行只含类型图标、标题、Key、语言或扩展名徽标、
//! 分组名与更新日期；敏感片段只多一个提示点，行内与无障碍名称从不含正文。

use std::ops::Range;

use gpui_kit::assets::IconName;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::Disableable as _;
use gpui_kit::component::input::Input;
use gpui_kit::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement, Styled, Window, div, px, uniform_list,
};

use gpui_kit::component::Icon;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};

use super::dialogs::BlankKind;
use super::model::{Filter, Row, TypeFilter, empty_state, short_date};
use super::{LIST_WIDTH, ManagerWindow};
use crate::probe;
use crate::style::{self, ButtonTier};
use crate::theme::{active_tokens, font, radius};
use crate::windows::quick_search::row as qrow;

/// 列表行高度（56）加行间距（3）。uniform_list 要求每行同高。
const ROW_HEIGHT: f32 = 56.0;
const ROW_STRIDE: f32 = 59.0;

impl ManagerWindow {
    pub(super) fn list_pane(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = active_tokens(cx);
        let mut pane = div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(LIST_WIDTH))
            .h_full()
            .bg(t.list_pane.hsla())
            .border_r_1()
            .border_color(t.border.hsla())
            .child(self.toolbar(cx));
        if let Some(notice) = &self.notice {
            let color = if notice.error { t.danger.hsla() } else { t.fg.hsla() };
            pane = pane.child(
                div()
                    .id("manager-notice")
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_2()
                    .px(px(14.))
                    .py(px(8.))
                    .border_b_1()
                    .border_color(t.border.hsla())
                    .bg(if notice.error { t.surface.hsla() } else { t.selected_bg.hsla() })
                    .text_size(px(12.))
                    .text_color(color)
                    .role(Role::Status)
                    .aria_label(notice.text.clone())
                    .child(
                        style::icon(if notice.error { IconName::CircleAlert } else { IconName::Info }, 14., cx)
                            .text_color(color),
                    )
                    .child(div().flex_1().min_w_0().child(notice.text.clone()))
                    .child(
                        div()
                            .id("manager-notice-dismiss")
                            .flex_none()
                            .cursor_pointer()
                            .role(Role::Button)
                            .aria_label("关闭提示")
                            .child(style::icon(IconName::Close, 12., cx).text_color(t.fg_muted.hsla()))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.notice = None;
                                cx.notify();
                            })),
                    ),
            );
        }
        pane.child(self.list_body(cx))
    }

    fn toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = active_tokens(cx);
        let field = style::input_fill(
            Input::new(&self.search)
                .appearance(false)
                .cleanable(true)
                .aria_label("过滤片段")
                .prefix(style::icon(IconName::Search, 16., cx).text_color(t.fg_secondary.hsla())),
            cx,
        );
        // “+”菜单：新建文本片段 / 空白 md / 空白 xlsx / 导入文件（Tauri 版 `PlusMenu`）。
        let view = cx.entity().downgrade();
        let add = style::icon_button("manager-add", IconName::Plus, "新建或导入", cx).dropdown_menu(
            move |menu, _, _| {
                let item = |label: &'static str, icon: IconName, action: fn(&mut ManagerWindow, &mut Window, &mut Context<ManagerWindow>)| {
                    let view = view.clone();
                    PopupMenuItem::new(label).icon(Icon::new(icon)).on_click(move |_, window, cx| {
                        if let Some(view) = view.upgrade() {
                            view.update(cx, |this, cx| action(this, window, cx));
                        }
                    })
                };
                menu.item(item("新建文本片段", IconName::Type, |this, window, cx| this.start_new(None, window, cx)))
                    .item(item("新建空白 md", IconName::FileText, |this, window, cx| {
                        this.open_blank_dialog(BlankKind::Markdown, window, cx)
                    }))
                    .item(item("新建空白 xlsx", IconName::FileSpreadsheet, |this, window, cx| {
                        this.open_blank_dialog(BlankKind::Xlsx, window, cx)
                    }))
                    .item(item("导入文件…", IconName::Upload, |this, _, cx| this.pick_and_import(cx)))
            },
        );

        let chips = TypeFilter::ALL.iter().fold(
            div().id("manager-type-filter").flex().items_center().gap(px(6.)).pt(px(8.)).pb(px(2.)).role(Role::Group).aria_label("类型筛选"),
            |row, &type_filter| row.child(self.type_chip(type_filter, cx)),
        );

        let trash = self.filter == Filter::Trash;
        let meta_label = if trash {
            format!("回收站 · {} 条", self.visible.len())
        } else {
            format!("{} 条结果", self.visible.len())
        };
        let mut meta = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .pt(px(8.))
            .px(px(2.))
            .text_size(px(11.5))
            .text_color(t.fg_secondary.hsla())
            .child(div().flex_1().min_w_0().truncate().child(meta_label));
        if trash {
            let can_empty = self.library.counts.trash > 0 && !self.busy;
            meta = meta.child(
                style::button("manager-empty-trash", ButtonTier::Quiet, cx)
                    .small()
                    .icon(gpui_kit::component::Icon::new(IconName::Trash))
                    .label("清空回收站")
                    .disabled(!can_empty)
                    .on_click(cx.listener(|this, _, window, cx| this.confirm_empty(window, cx))),
            );
        } else {
            meta = meta
                .child(
                    style::button("manager-rescan", ButtonTier::Quiet, cx)
                        .small()
                        .icon(gpui_kit::component::Icon::new(IconName::RefreshCw))
                        .label(if self.scanning { "扫描中…" } else { "重新扫描" })
                        .tooltip("重新扫描模板目录")
                        .disabled(self.scanning)
                        .on_click(cx.listener(|this, _, _, cx| this.rescan(cx))),
                )
                .child(self.sort_button(cx));
        }

        let mut toolbar = div()
            .flex()
            .flex_col()
            .flex_none()
            .border_b_1()
            .border_color(t.border.hsla())
            .px(px(10.))
            .pt(px(12.))
            .pb(px(9.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(div().flex_1().min_w_0().child(style::focus_ring(field, false, radius::PILL, cx)))
                    .child(add),
            )
            .child(chips);
        if let Some(summary) = self.scan_summary.as_ref().filter(|_| !self.scanning) {
            toolbar = toolbar.child(
                div()
                    .id("manager-scan-summary")
                    .pt(px(6.))
                    .px(px(2.))
                    .text_size(px(11.5))
                    .text_color(t.fg_muted.hsla())
                    .role(Role::Status)
                    .aria_label(summary.clone())
                    .child(summary.clone()),
            );
        }
        toolbar.child(meta)
    }

    fn type_chip(&self, type_filter: TypeFilter, cx: &mut Context<Self>) -> AnyElement {
        let t = active_tokens(cx);
        let active = self.type_filter == type_filter;
        let chip = div()
            .id(("manager-type", type_filter as usize))
            .px(px(11.))
            .py(px(2.))
            .rounded(px(radius::PILL))
            .cursor_pointer()
            .text_size(px(12.))
            .role(Role::Button)
            .aria_label(type_filter.label())
            .aria_toggled(if active { gpui_kit::Toggled::True } else { gpui_kit::Toggled::False })
            .child(type_filter.label())
            .on_click(cx.listener(move |this, _, _, cx| this.set_type_filter(type_filter, cx)));
        if active {
            chip.bg(t.selected_bg.hsla())
                .border_1()
                .border_color(t.selected_border.hsla())
                .text_color(t.fg.hsla())
                .into_any_element()
        } else {
            chip.border_1()
                .border_color(gpui_kit::transparent_black())
                .text_color(t.fg_secondary.hsla())
                .hover(|s| s.bg(t.selected_bg.hsla().opacity(0.5)))
                .into_any_element()
        }
    }

    /// 排序：点击在 更新时间 / 使用频率 / Key 字母 / 名称首字母 之间循环；最近使用视图固定按最近使用时间。
    fn sort_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let recent = self.filter == Filter::Recent;
        style::button("manager-sort", ButtonTier::Secondary, cx)
            .small()
            .icon(gpui_kit::component::Icon::new(IconName::ArrowUpDown))
            .label(if recent { "最近使用" } else { self.sort.label() })
            .tooltip("排序方式")
            .disabled(recent)
            .on_click(cx.listener(|this, _, _, cx| this.cycle_sort(cx)))
    }

    fn list_body(&self, cx: &mut Context<Self>) -> AnyElement {
        if !self.loaded {
            return div().flex_1().into_any_element();
        }
        if self.visible.is_empty() {
            return self.empty_state(cx);
        }
        let list = uniform_list(
            "manager-list",
            self.visible.len(),
            cx.processor(|this, range: Range<usize>, _window: &mut Window, cx| {
                // 单行区间是 uniform_list 的行高测量帧，不是真实的可见区间。
                let measuring = range.len() == 1 && this.visible.len() > 1;
                if this.rendered != range && !measuring {
                    // 虚拟列表只渲染可见行：探针记录区间长度与总数。
                    probe::emit(
                        "manager-list-range",
                        &[("start", &range.start), ("rendered", &range.len()), ("total", &this.visible.len())],
                    );
                    this.rendered = range.clone();
                }
                range.map(|position| this.render_row(position, cx)).collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.list_scroll)
        .flex_1()
        .min_h_0()
        .px(px(6.))
        .pt(px(6.));
        div()
            .id("manager-list-box")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .role(Role::ListBox)
            .aria_label(if self.filter == Filter::Trash { "回收站条目" } else { "片段列表" })
            .child(list)
            .into_any_element()
    }

    fn render_row(&self, position: usize, cx: &mut Context<Self>) -> AnyElement {
        let t = active_tokens(cx);
        let row: &Row = &self.library.rows[self.visible[position]];
        let selected = self.selected.as_deref() == Some(row.id.as_str());
        let id = row.id.clone();

        let (icon, icon_color) = if row.is_file {
            let category = qrow::file_category(row.file_ext.as_deref());
            (category.icon(), category.color(t).hsla())
        } else if row.pinned {
            (IconName::StarFill, t.accent.hsla())
        } else {
            (qrow::language_icon(&row.language), t.accent.hsla())
        };
        let mark = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(32.))
            .rounded(px(radius::PILL))
            .bg(t.icon_bg.hsla())
            .child(style::icon(icon, 14., cx).text_color(icon_color));

        let badge = |text: String, color, border| {
            div()
                .flex_none()
                .px(px(7.))
                .border_1()
                .border_color(border)
                .rounded(px(radius::PILL))
                .font_family(font::MONO)
                .text_size(px(10.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color)
                .child(text)
        };
        let mut subline = div()
            .flex()
            .items_center()
            .gap(px(7.))
            .mt(px(3.))
            .overflow_hidden()
            .text_size(px(11.5))
            .text_color(if selected { t.fg_secondary.hsla() } else { t.fg_muted.hsla() })
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_family(font::MONO)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(t.fg_secondary.hsla())
                    .child(row.key.clone()),
            );
        if let Some(text) = qrow::type_badge(if row.is_file { "file" } else { "text" }, &row.language, row.file_ext.as_deref())
        {
            let (color, border) = if row.is_file {
                (t.fg_secondary.hsla(), t.border_strong.hsla())
            } else {
                (t.accent.hsla(), t.button_secondary_border.hsla())
            };
            subline = subline.child(badge(text, color, border));
        }
        if row.is_file && row.file_missing {
            subline = subline.child(badge("文件缺失".into(), t.danger.hsla(), t.danger.hsla()));
        }
        if let Some(group) = row.group_id.as_deref().and_then(|id| self.library.group(id)) {
            subline = subline.child(div().min_w_0().truncate().child(group.name.clone()));
        }
        let date = short_date(&row.updated_at);
        if !date.is_empty() {
            subline = subline.child(div().flex_none().child(format!("更新于 {date}")));
        }

        let mut element = div()
            .id(("manager-row", position))
            .flex()
            .w_full()
            .items_center()
            .gap(px(10.))
            .h(px(ROW_HEIGHT))
            .mb(px(ROW_STRIDE - ROW_HEIGHT))
            .px(px(10.))
            .rounded(px(radius::ROW))
            .border_1()
            .border_color(if selected { t.selected_border.hsla() } else { gpui_kit::transparent_black() })
            .cursor_pointer()
            .role(Role::ListBoxOption)
            .aria_label(row.accessible_name())
            .aria_selected(selected)
            .child(mark)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(px(13.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(t.fg.hsla())
                            .child(row.title.clone()),
                    )
                    .child(subline),
            );
        if row.sensitive {
            element = element.child(div().flex_none().size(px(7.)).rounded(px(radius::PILL)).bg(t.warning.hsla()));
        }
        element = if selected {
            element.bg(t.selected_bg.hsla())
        } else {
            element.hover(|s| s.bg(t.selected_bg.hsla().opacity(0.5)))
        };
        element
            .on_click(cx.listener(move |this, _, window, cx| this.select_row(id.clone(), window, cx)))
            .into_any_element()
    }

    fn empty_state(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = active_tokens(cx);
        let (title, hint) = empty_state(&self.filter, self.type_filter, &self.query);
        let mut empty = div()
            .id("manager-empty")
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
                    .size(px(38.))
                    .rounded(px(radius::PILL))
                    .bg(t.icon_bg.hsla())
                    .child(style::icon(IconName::Layers, 20., cx)),
            )
            .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).text_color(t.fg.hsla()).child(title))
            .child(div().text_center().child(hint));
        if self.filter != Filter::Trash && self.type_filter != TypeFilter::File && self.query.trim().is_empty() {
            empty = empty.child(
                style::button("manager-empty-new", ButtonTier::Secondary, cx)
                    .small()
                    .label("新建第一条片段")
                    .on_click(cx.listener(|this, _, window, cx| this.start_new(None, window, cx))),
            );
        }
        empty.into_any_element()
    }
}
