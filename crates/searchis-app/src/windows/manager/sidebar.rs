//! 左栏（System Spec `groups-language`“左栏结构”）：全部、固定、最近使用；可折叠分组树（带“+”、
//! 含“未分组”、显示条目数）；可整体折叠的标签区；回收站；底部按钮栏（速查、主题、设置）。
//! 分组名、标签名只作为纯文本显示，不进入探针与日志。

use gpui_kit::assets::IconName;
use gpui_kit::{
    AnyElement, Context, ElementId, FontWeight, Hsla, InteractiveElement, IntoElement, ParentElement, Role,
    SharedString, StatefulInteractiveElement, Styled, div, px,
};

use super::model::{Filter, TreeRow, can_add_child, flatten_groups};
use super::{ManagerRoute, ManagerWindow, SIDEBAR_WIDTH};
use crate::app;
use crate::command::SettingsSection;
use crate::style;
use crate::theme::{active_tokens, radius};

/// 左栏条目的行高与缩进（Tauri 版 `.manager-side-item` / `.manager-group-row`）。
const NAV_HEIGHT: f32 = 34.0;
const GROUP_HEIGHT: f32 = 32.0;
const GROUP_INDENT: f32 = 14.0;

impl ManagerWindow {
    pub(super) fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = active_tokens(cx);
        let entity = cx.entity();
        let shortcuts = entity.clone();
        let settings = entity;
        let counts = &self.library.counts;

        let mut scroll = div()
            .id("manager-side-scroll")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(self.nav_item(
                "manager-nav-all",
                Filter::All,
                "全部片段",
                IconName::Layers,
                t.accent.hsla(),
                Some(counts.all),
                cx,
            ))
            .child(self.nav_item(
                "manager-nav-pinned",
                Filter::Pinned,
                "固定片段",
                IconName::Star,
                t.warning.hsla(),
                Some(counts.pinned),
                cx,
            ))
            .child(self.nav_item(
                "manager-nav-recent",
                Filter::Recent,
                "最近使用",
                IconName::Clock,
                t.accent.hsla(),
                None,
                cx,
            ))
            .child(divider(cx))
            .child(self.group_section(cx))
            .child(divider(cx))
            .child(self.tag_section(cx))
            .child(divider(cx))
            .child(self.nav_item(
                "manager-nav-trash",
                Filter::Trash,
                "回收站",
                IconName::Trash,
                t.danger.hsla(),
                (counts.trash > 0).then_some(counts.trash),
                cx,
            ));
        scroll = scroll.pb_2();

        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(SIDEBAR_WIDTH))
            .h_full()
            .bg(t.sidebar.hsla())
            .border_r_1()
            .border_color(t.border.hsla())
            .pt(px(14.))
            .px(px(10.))
            .child(
                div()
                    .px(px(10.))
                    .pb(px(8.))
                    .text_size(px(11.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.fg_secondary.hsla())
                    .child("分类目录"),
            )
            .child(scroll)
            // 左栏底部三按钮（原顶部按钮栏）：快捷键速查、主题切换、设置。
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_1()
                    .mt_2()
                    .py(px(10.))
                    .border_t_1()
                    .border_color(t.border.hsla())
                    .child(
                        style::icon_button("manager-shortcuts", IconName::Keyboard, "键盘快捷键速查", cx).on_click(
                            move |_, window, cx| {
                                shortcuts.update(cx, |view, cx| view.navigate(ManagerRoute::Shortcuts, window, cx));
                            },
                        ),
                    )
                    .child(
                        style::icon_button("manager-theme", IconName::SunMoon, "切换主题", cx)
                            .on_click(|_, _, cx| app::toggle_theme(cx)),
                    )
                    .child(
                        style::icon_button("manager-settings", IconName::Settings, "打开设置", cx).on_click(
                            move |_, window, cx| {
                                settings.update(cx, |view, cx| {
                                    view.navigate(ManagerRoute::Settings(SettingsSection::Shortcuts), window, cx)
                                });
                            },
                        ),
                    ),
            )
    }

    /// 带图标、名称与计数的导航行。
    #[allow(clippy::too_many_arguments)]
    fn nav_item(
        &self,
        id: impl Into<ElementId>,
        filter: Filter,
        label: impl Into<SharedString>,
        icon: IconName,
        icon_color: Hsla,
        count: Option<usize>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = active_tokens(cx);
        let label: SharedString = label.into();
        let active = self.filter == filter;
        let target = filter;
        let mut row = row_base(id, active, NAV_HEIGHT, 10., cx)
            .gap(px(8.))
            .role(Role::Button)
            .aria_label(label.clone())
            .child(
                div()
                    .flex()
                    .flex_none()
                    .w(px(18.))
                    .justify_center()
                    .child(style::icon(icon, 16., cx).text_color(if active { t.accent.hsla() } else { icon_color })),
            )
            .child(div().flex_1().min_w_0().truncate().child(label));
        if let Some(count) = count {
            row = row.child(count_label(count, cx));
        }
        row.on_click(cx.listener(move |this, _, window, cx| this.set_filter(target.clone(), window, cx)))
            .into_any_element()
    }

    fn group_section(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = active_tokens(cx);
        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .px(px(4.))
            .pb(px(2.))
            .child(
                div()
                    .id("manager-groups-toggle")
                    .flex()
                    .items_center()
                    .gap(px(2.))
                    .px(px(4.))
                    .py(px(2.))
                    .rounded(px(radius::PILL))
                    .cursor_pointer()
                    .text_size(px(11.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.fg_secondary.hsla())
                    .role(Role::Button)
                    .aria_label("分组")
                    .aria_expanded(self.groups_open)
                    .child(style::icon(
                        if self.groups_open { IconName::ChevronDown } else { IconName::ChevronRight },
                        14.,
                        cx,
                    ).text_color(t.fg_secondary.hsla()))
                    .child("分组")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.groups_open = !this.groups_open;
                        cx.notify();
                    })),
            )
            .child(small_icon_button(
                "manager-group-add",
                IconName::Plus,
                "新建分组",
                cx.listener(|this, _, window, cx| this.request_group_dialog(None, window, cx)),
                cx,
            ));
        let mut section = div().flex().flex_col().child(header);
        if !self.groups_open {
            return section.into_any_element();
        }
        let tree = flatten_groups(&self.library.groups, &self.collapsed_groups);
        for row in &tree {
            section = section.child(self.group_row(row, cx));
        }
        section = section.child(self.ungrouped_row(cx));
        section.into_any_element()
    }

    fn group_row(&self, tree: &TreeRow, cx: &mut Context<Self>) -> AnyElement {
        let t = active_tokens(cx);
        let group = &self.library.groups[tree.index];
        let active = self.filter == Filter::Group(group.id.clone());
        let hover_group: SharedString = format!("manager-group-row-{}", tree.index).into();
        let select_id = group.id.clone();
        let toggle_id = group.id.clone();
        let add_id = group.id.clone();
        let open_icon = active || (!tree.collapsed && tree.has_children);

        let caret: AnyElement = if tree.has_children {
            div()
                .id(("manager-group-caret", tree.index))
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(20.))
                .rounded(px(radius::PILL))
                .cursor_pointer()
                .role(Role::Button)
                .aria_label(if tree.collapsed { "展开分组" } else { "折叠分组" })
                .child(
                    style::icon(
                        if tree.collapsed { IconName::ChevronRight } else { IconName::ChevronDown },
                        14.,
                        cx,
                    )
                    .text_color(t.fg_secondary.hsla()),
                )
                .on_click(cx.listener(move |this, _, _, cx| this.toggle_group(&toggle_id, cx)))
                .into_any_element()
        } else {
            div().flex_none().size(px(20.)).into_any_element()
        };

        let main = div()
            .id(("manager-group-main", tree.index))
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(px(7.))
            .h_full()
            .px(px(4.))
            .cursor_pointer()
            .role(Role::TreeItem)
            .aria_label(group.name.clone())
            .aria_selected(active)
            .child(
                style::icon(if open_icon { IconName::FolderOpen } else { IconName::Folder }, 16., cx)
                    .text_color(if active { t.accent.hsla() } else { t.fg_secondary.hsla() }),
            )
            .child(div().flex_1().min_w_0().truncate().child(group.name.clone()))
            .on_click(cx.listener(move |this, _, window, cx| this.set_filter(Filter::Group(select_id.clone()), window, cx)));

        let mut row = div()
            .id(("manager-group-row", tree.index))
            .group(hover_group.clone())
            .flex()
            .items_center()
            .h(px(GROUP_HEIGHT))
            .pl(px(4. + tree.level as f32 * GROUP_INDENT))
            .pr(px(4.))
            .rounded(px(radius::ROW))
            .text_size(px(13.))
            .text_color(if active { t.fg.hsla() } else { t.fg_secondary.hsla() })
            .child(caret)
            .child(main);
        if can_add_child(group) {
            // 悬停时显示“新建子分组”，其余时间让位给计数（树深最多 3 层，第 3 层不提供）。
            row = row.child(
                div().flex_none().invisible().group_hover(hover_group.clone(), |s| s.visible()).child(small_icon_button(
                    ("manager-group-add-child", tree.index),
                    IconName::Plus,
                    "新建子分组",
                    cx.listener(move |this, _, window, cx| this.request_group_dialog(Some(add_id.clone()), window, cx)),
                    cx,
                )),
            );
        }
        // 悬停时显示“重命名或移动”“删除分组”（Tauri 版 `GroupTree` 的行内动作）。
        let edit_group = group.clone();
        let delete_group = group.clone();
        row = row.child(
            div()
                .flex()
                .flex_none()
                .invisible()
                .group_hover(hover_group, |s| s.visible())
                .child(small_icon_button(
                    ("manager-group-edit", tree.index),
                    IconName::Pencil,
                    "重命名或移动",
                    cx.listener(move |this, _, window, cx| this.open_group_dialog(Some(edit_group.clone()), None, window, cx)),
                    cx,
                ))
                .child(small_icon_button(
                    ("manager-group-delete", tree.index),
                    IconName::Trash,
                    "删除分组",
                    cx.listener(move |this, _, window, cx| this.confirm_delete_group(delete_group.clone(), window, cx)),
                    cx,
                )),
        );
        let row = row.child(count_label(group.snippet_count.max(0) as usize, cx));
        if active { row.bg(t.selected_bg.hsla()) } else { row.hover(|s| s.bg(t.selected_bg.hsla().opacity(0.5))) }
            .into_any_element()
    }

    fn ungrouped_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = active_tokens(cx);
        let active = self.filter == Filter::Ungrouped;
        let row = row_base("manager-nav-ungrouped", active, GROUP_HEIGHT, 4. + 20., cx)
            .gap(px(7.))
            .role(Role::TreeItem)
            .aria_label("未分组")
            .aria_selected(active)
            .child(style::icon(IconName::Inbox, 16., cx).text_color(if active {
                t.accent.hsla()
            } else {
                t.fg_secondary.hsla()
            }))
            .child(div().flex_1().min_w_0().truncate().child("未分组"))
            .child(count_label(self.library.counts.ungrouped, cx));
        row.on_click(cx.listener(|this, _, window, cx| this.set_filter(Filter::Ungrouped, window, cx)))
            .into_any_element()
    }

    fn tag_section(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = active_tokens(cx);
        let header = div()
            .id("manager-tags-toggle")
            .flex()
            .items_center()
            .gap(px(2.))
            .px(px(10.))
            .pb(px(5.))
            .cursor_pointer()
            .text_size(px(11.5))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(t.fg_secondary.hsla())
            .role(Role::Button)
            .aria_label("标签")
            .aria_expanded(self.tags_open)
            .child(
                style::icon(if self.tags_open { IconName::ChevronDown } else { IconName::ChevronRight }, 14., cx)
                    .text_color(t.fg_secondary.hsla()),
            )
            .child("标签")
            .on_click(cx.listener(|this, _, _, cx| {
                this.tags_open = !this.tags_open;
                cx.notify();
            }));
        let mut section = div().flex().flex_col().child(header);
        if !self.tags_open {
            return section.into_any_element();
        }
        if self.library.counts.tags.is_empty() {
            return section
                .child(
                    div()
                        .px(px(10.))
                        .py(px(4.))
                        .text_size(px(12.))
                        .text_color(t.fg_muted.hsla())
                        .child("暂无标签"),
                )
                .into_any_element();
        }
        for (index, (tag, count)) in self.library.counts.tags.iter().enumerate() {
            section = section.child(self.nav_item(
                ("manager-nav-tag", index),
                Filter::Tag(tag.clone()),
                tag.clone(),
                IconName::Tag,
                t.fg_secondary.hsla(),
                Some(*count),
                cx,
            ));
        }
        section.into_any_element()
    }
}

/// 导航行的公共外观：圆角行、选中底色、悬停淡底。
fn row_base(
    id: impl Into<ElementId>,
    active: bool,
    height: f32,
    padding_left: f32,
    cx: &Context<ManagerWindow>,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    let t = active_tokens(cx);
    let row = div()
        .id(id)
        .flex()
        .items_center()
        .min_h(px(height))
        .pl(px(padding_left))
        .pr(px(10.))
        .rounded(px(radius::ROW))
        .cursor_pointer()
        .text_size(px(13.))
        .text_color(if active { t.fg.hsla() } else { t.fg_secondary.hsla() });
    if active {
        row.bg(t.selected_bg.hsla())
    } else {
        row.hover(|s| s.bg(t.selected_bg.hsla().opacity(0.5)))
    }
}

fn count_label(count: usize, cx: &Context<ManagerWindow>) -> impl IntoElement {
    div()
        .flex_none()
        .pl(px(6.))
        .text_size(px(11.5))
        .text_color(active_tokens(cx).fg_muted.hsla())
        .child(count.to_string())
}

fn divider(cx: &Context<ManagerWindow>) -> impl IntoElement {
    div().h(px(1.)).mx(px(6.)).my(px(10.)).flex_none().bg(active_tokens(cx).border.hsla())
}

/// 左栏区块标题里的小图标按钮（“+”）。
fn small_icon_button(
    id: impl Into<ElementId>,
    icon: IconName,
    label: &'static str,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
    cx: &Context<ManagerWindow>,
) -> impl IntoElement {
    let t = active_tokens(cx);
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .size(px(22.))
        .rounded(px(radius::PILL))
        .cursor_pointer()
        .role(Role::Button)
        .aria_label(label)
        .hover(|s| s.bg(t.selected_bg.hsla()))
        .child(style::icon(icon, 14., cx).text_color(t.fg_secondary.hsla()))
        .on_click(on_click)
}
