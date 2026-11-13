//! 管理窗口对话框（契约 35）：分组新建 / 重命名或移动、删除分组预览、新建空白 md/xlsx、打开方式。
//!
//! 全部是 gpui-kit 对话框：焦点在对话框内循环，Esc 取消，确认按钮是唯一主按钮。表单对话框在
//! 确认后于后台调用 core；失败时错误就地显示、保留输入，成功才关闭（Tauri 版 `GroupDialog` /
//! `NewTemplateDialog` 语义）。gpui-base 对话框关闭约 250 ms 后把焦点还给打开前的元素。

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::{ButtonVariant, ButtonVariants as _};
use gpui_kit::component::dialog::{DialogButtonProps, DialogFooter};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::select::Select;
use gpui_kit::component::Disableable as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement, Role, StatefulInteractiveElement as _, Styled, Subscription, Window, div, px,
};
use searchis_core::model::{
    Group, GroupCreateInput, GroupDeleteInput, GroupUpdateInput, OpenWithCandidate, TemplateCreateBlankInput,
};

use super::editing::{self, TemplateAction};
use super::form;
use super::model::Filter;
use super::{ManagerWindow, Notice, run_on};
use crate::probe;
use crate::style::{self, ButtonTier};
use crate::theme::{active_tokens, font, radius};

/// 对话框的提交 / 启动回调（按钮、Enter 与输入框回车共用）。
type Submit = Rc<dyn Fn(&mut Window, &mut App)>;
type Launch = Rc<dyn Fn(Option<String>, &mut Window, &mut App)>;

/// 表单对话框的可变状态（构建函数每次渲染都会重新读取）。
#[derive(Default)]
struct FormState {
    error: Option<String>,
    busy: bool,
}

/// 打开方式对话框状态。
#[derive(Default)]
pub(super) struct OpenWithState {
    loading: bool,
    items: Vec<OpenWithCandidate>,
    remembered: Option<String>,
    error: Option<String>,
    /// 键盘选中的候选（↑/↓ 移动，Enter 打开）；默认是上次使用的应用。
    selected: usize,
}

impl OpenWithState {
    /// ↑/↓：在候选之间移动（不越界）。
    pub(super) fn step(&mut self, delta: i32) {
        if self.items.is_empty() {
            return;
        }
        let last = self.items.len() as i32 - 1;
        self.selected = (self.selected as i32 + delta).clamp(0, last) as usize;
    }

    fn chosen(&self) -> Option<String> {
        self.items.get(self.selected).map(|item| item.desktop_id.clone())
    }
}

/// 新建空白模板的种类。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BlankKind {
    Markdown,
    Xlsx,
}

impl BlankKind {
    fn ext(self) -> &'static str {
        match self {
            BlankKind::Markdown => "md",
            BlankKind::Xlsx => "xlsx",
        }
    }

    fn label(self) -> &'static str {
        match self {
            BlankKind::Markdown => "Markdown",
            BlankKind::Xlsx => "Excel",
        }
    }
}

fn labelled(label: &'static str, hint: &'static str, control: impl IntoElement, cx: &App) -> impl IntoElement {
    let t = active_tokens(cx);
    div()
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
                .child(div().font_weight(FontWeight::NORMAL).text_color(t.fg_muted.hsla()).child(hint)),
        )
        .child(control)
}

fn error_line(error: Option<&String>, cx: &App) -> Option<AnyElement> {
    let t = active_tokens(cx);
    error.map(|text| {
        div()
            .id("dialog-error")
            .text_size(px(12.))
            .text_color(t.danger.hsla())
            .role(Role::Alert)
            .aria_label(text.clone())
            .child(text.clone())
            .into_any_element()
    })
}

/// 对话框底栏：取消（次要）+ 确认（唯一主按钮；破坏性动作用危险样式）。
fn footer(
    ok_label: &'static str,
    danger: bool,
    busy: bool,
    submit: Submit,
    cx: &App,
) -> DialogFooter {
    let ok = if danger {
        gpui_kit::component::button::Button::new("dialog-ok")
            .rounded(px(radius::PILL))
            .with_variant(ButtonVariant::Danger)
    } else {
        style::button("dialog-ok", ButtonTier::Primary, cx)
    };
    DialogFooter::new()
        .child(
            style::button("dialog-cancel", ButtonTier::Secondary, cx)
                .label("取消")
                .on_click(|_, window, cx| window.close_dialog(cx)),
        )
        .child(ok.label(ok_label).disabled(busy).on_click(move |_, window, cx| submit(window, cx)))
}

fn new_input(value: &str, placeholder: &'static str, window: &mut Window, cx: &mut App) -> Entity<InputState> {
    let value = value.to_owned();
    cx.new(|cx| {
        let mut state = InputState::new(window, cx).placeholder(placeholder);
        state.set_value(value, window, cx);
        state
    })
}

impl ManagerWindow {
    /// 当前分组视图的分组 id（导入、新建模板与新建子分组的目标）；其他视图为未分组。
    pub(super) fn current_group(&self) -> Option<String> {
        match &self.filter {
            Filter::Group(id) => Some(id.clone()),
            _ => None,
        }
    }

    // ------------------------------------------------------------------ 分组

    /// 新建分组（`editing == None`，`parent` 为初始上级）或重命名 / 移动分组。
    pub(super) fn open_group_dialog(
        &mut self,
        editing: Option<Group>,
        parent: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.service(cx).is_none() {
            return;
        }
        probe::emit("manager-dialog", &[("kind", &if editing.is_some() { "group-edit" } else { "group-new" })]);
        let name = new_input(editing.as_ref().map_or("", |g| g.name.as_str()), "例如 运维、财务", window, cx);
        let initial_parent = match &editing {
            Some(group) => group.parent_id.clone().unwrap_or_default(),
            None => parent.unwrap_or_default(),
        };
        let parent_select =
            editing::new_select(form::parent_options(&self.library.groups, editing.as_ref()), &initial_parent, window, cx);
        let state = cx.new(|_| FormState::default());
        let view = cx.entity().downgrade();
        let submit: Submit = {
            let (name, parent_select, state, view, editing) =
                (name.clone(), parent_select.clone(), state.clone(), view.clone(), editing.clone());
            Rc::new(move |window, cx| {
                if state.read(cx).busy {
                    return;
                }
                let name_value = name.read(cx).value().to_string();
                let parent_value = editing::selected(&parent_select, cx);
                state.update(cx, |s, cx| {
                    s.busy = true;
                    s.error = None;
                    cx.notify();
                });
                let handle = window.window_handle();
                let editing = editing.clone();
                let state = state.clone();
                run_on(&view, cx, move |this, cx| {
                    this.submit_group(editing, name_value, parent_value, state, handle, cx)
                });
            })
        };
        let enter = submit.clone();
        let subscription: Subscription = cx.subscribe_in(&name, window, move |_, _, event: &InputEvent, window, cx| {
            match event {
                InputEvent::PressEnter { .. } => enter(window, cx),
                // 焦点循环的验收探针：Tab 走完对话框内控件后回到名称输入框。
                InputEvent::Focus => probe::emit("dialog-field-focus", &[("field", &"group-name")]),
                _ => {}
            }
        });
        self.dialog_subscriptions = vec![subscription];
        let title = if editing.is_some() { "重命名或移动分组" } else { "新建分组" };
        let ok_label = if editing.is_some() { "保存" } else { "创建" };
        let first = Cell::new(true);
        window.open_dialog(cx, move |dialog, window, cx| {
            if first.replace(false) {
                name.update(cx, |s, cx| s.focus(window, cx));
            }
            let s = state.read(cx);
            let ok = submit.clone();
            let props_ok = submit.clone();
            dialog
                .title(title)
                .w(px(420.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(14.))
                        .child(labelled(
                            "名称",
                            "1–64 个字符",
                            style::input_fill(Input::new(&name).appearance(false).aria_label("分组名称"), cx),
                            cx,
                        ))
                        .child(labelled(
                            "上级分组",
                            "最多 3 层",
                            Select::new(&parent_select).accessibility_label("上级分组").w_full(),
                            cx,
                        ))
                        .children(error_line(s.error.as_ref(), cx)),
                )
                .footer(footer(ok_label, false, s.busy, ok, cx))
                .button_props(DialogButtonProps::default().on_ok(move |_, window, cx| {
                    props_ok(window, cx);
                    false
                }))
        });
    }

    fn submit_group(
        &mut self,
        editing: Option<Group>,
        name: String,
        parent: String,
        state: Entity<FormState>,
        handle: gpui_kit::AnyWindowHandle,
        cx: &mut Context<Self>,
    ) {
        let Some(service) = self.service(cx) else {
            return;
        };
        let parent_id = (!parent.is_empty()).then_some(parent);
        let op = if editing.is_some() { "update" } else { "create" };
        let task = cx.background_executor().spawn(async move {
            match editing {
                Some(group) => service
                    .group_update(GroupUpdateInput { id: group.id, revision: group.revision, name, parent_id })
                    .map(|_| ()),
                None => service
                    .group_create(GroupCreateInput { name, parent_id, request_id: uuid::Uuid::new_v4().to_string() })
                    .map(|_| ()),
            }
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let code = result.as_ref().err().map_or("ok", |e| e.code);
            probe::emit("manager-group", &[("op", &op), ("result", &code)]);
            let _ = cx.update_window(handle, |_, window, cx| {
                let _ = this.update(cx, |this, cx| {
                    match result {
                        Ok(()) => {
                            window.close_dialog(cx);
                            this.notice = Some(Notice::info(
                                if op == "create" { "分组已创建。" } else { "分组已保存。" }.to_string(),
                            ));
                        }
                        Err(error) => {
                            let text = form::group_error_text(&error);
                            state.update(cx, |s, cx| {
                                s.busy = false;
                                s.error = Some(text);
                                cx.notify();
                            });
                        }
                    }
                    this.reload(cx);
                    cx.notify();
                });
            });
        })
        .detach();
    }

    /// 删除分组：先读预览（条目数与子分组数），确认后在 core 单事务中上移内容。
    pub(super) fn confirm_delete_group(&mut self, group: Group, window: &mut Window, cx: &mut Context<Self>) {
        let Some(service) = self.service(cx) else {
            return;
        };
        let handle = window.window_handle();
        let id = group.id.clone();
        let task = cx.background_executor().spawn(async move { service.group_delete_preview(&id) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = cx.update_window(handle, |_, window, cx| {
                let _ = this.update(cx, |this, cx| match result {
                    Ok(preview) => {
                        probe::emit(
                            "manager-dialog",
                            &[
                                ("kind", &"group-delete"),
                                ("snippets", &preview.snippet_count),
                                ("children", &preview.child_group_count),
                            ],
                        );
                        let description = form::group_delete_text(preview.snippet_count, preview.child_group_count);
                        let view = cx.entity().downgrade();
                        let group = group.clone();
                        window.open_alert_dialog(cx, move |alert, _, _| {
                            let view = view.clone();
                            let group = group.clone();
                            alert
                                .title("删除分组？")
                                .description(description.clone())
                                .ok_text("确认删除分组")
                                .ok_variant(ButtonVariant::Danger)
                                .cancel_text("取消")
                                .show_cancel(true)
                                .on_ok(move |_, _, cx| {
                                    let group = group.clone();
                                    run_on(&view, cx, move |this, cx| this.delete_group(group, cx));
                                    true
                                })
                        });
                    }
                    Err(error) => {
                        probe::emit("manager-group", &[("op", &"delete-preview"), ("result", &error.code)]);
                        this.notice = Some(Notice::from_error(&error));
                        cx.notify();
                    }
                });
            });
        })
        .detach();
    }

    fn delete_group(&mut self, group: Group, cx: &mut Context<Self>) {
        let Some(service) = self.service(cx) else {
            return;
        };
        let task = cx.background_executor().spawn(async move {
            service.group_delete(GroupDeleteInput { id: group.id, revision: group.revision })
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(outcome) => {
                        probe::emit(
                            "manager-group",
                            &[
                                ("op", &"delete"),
                                ("result", &"ok"),
                                ("moved-snippets", &outcome.moved_snippets),
                                ("moved-groups", &outcome.moved_groups),
                            ],
                        );
                        this.notice = Some(Notice::info("分组已删除，其中的内容已上移到上级。".to_string()));
                    }
                    Err(error) => {
                        probe::emit("manager-group", &[("op", &"delete"), ("result", &error.code)]);
                        this.notice = Some(Notice::from_error(&error));
                    }
                }
                this.reload(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// 当前分组视图对应的分组（F2 / Shift+Delete 的目标）。
    pub(super) fn current_group_record(&self) -> Option<Group> {
        self.current_group().and_then(|id| self.library.group(&id).cloned())
    }

    // ------------------------------------------------------------------ 新建空白模板

    pub(super) fn open_blank_dialog(&mut self, kind: BlankKind, window: &mut Window, cx: &mut Context<Self>) {
        if self.service(cx).is_none() {
            return;
        }
        probe::emit("manager-dialog", &[("kind", &format!("new-{}", kind.ext()))]);
        let title = new_input("", "例如 周报模板", window, cx);
        let key = new_input("", "", window, cx);
        let state = cx.new(|_| FormState::default());
        let key_touched = Rc::new(Cell::new(false));
        let group = self.current_group();
        let view = cx.entity().downgrade();
        let submit: Submit = {
            let (title, key, state, view) = (title.clone(), key.clone(), state.clone(), view.clone());
            Rc::new(move |window, cx| {
                if state.read(cx).busy {
                    return;
                }
                let title_value = title.read(cx).value().trim().to_string();
                let key_value = key.read(cx).value().trim().to_string();
                state.update(cx, |s, cx| {
                    s.busy = true;
                    s.error = None;
                    cx.notify();
                });
                let handle = window.window_handle();
                let state = state.clone();
                let group = group.clone();
                run_on(&view, cx, move |this, cx| {
                    this.submit_blank(kind, title_value, key_value, group, state, handle, cx)
                });
            })
        };
        let mut subscriptions = Vec::new();
        {
            let (key, key_touched, submit) = (key.clone(), key_touched.clone(), submit.clone());
            subscriptions.push(cx.subscribe_in(&title, window, move |_, title, event: &InputEvent, window, cx| {
                match event {
                    // 用户没改过 Key 时由标题推导建议（set_value 不触发 Change，不会误标为已修改）。
                    InputEvent::Change if !key_touched.get() => {
                        let suggestion = form::suggest_key(&title.read(cx).value());
                        key.update(cx, |s, cx| s.set_value(suggestion, window, cx));
                    }
                    InputEvent::PressEnter { .. } => submit(window, cx),
                    _ => {}
                }
            }));
        }
        {
            let (key_touched, submit) = (key_touched.clone(), submit.clone());
            subscriptions.push(cx.subscribe_in(&key, window, move |_, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => key_touched.set(true),
                InputEvent::PressEnter { .. } => submit(window, cx),
                _ => {}
            }));
        }
        self.dialog_subscriptions = subscriptions;
        let heading = format!("新建空白 {} 文件", kind.label());
        let first = Cell::new(true);
        window.open_dialog(cx, move |dialog, window, cx| {
            if first.replace(false) {
                title.update(cx, |s, cx| s.focus(window, cx));
            }
            let s = state.read(cx);
            let props_ok = submit.clone();
            dialog
                .title(heading.clone())
                .w(px(420.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(14.))
                        .child(labelled(
                            "标题",
                            if kind == BlankKind::Markdown { "同时作为文件名（.md）" } else { "同时作为文件名（.xlsx）" },
                            style::input_fill(Input::new(&title).appearance(false).aria_label("新模板标题"), cx),
                            cx,
                        ))
                        .child(labelled(
                            "Key",
                            "唯一快速检索标识",
                            style::input_fill(
                                Input::new(&key).appearance(false).font_family(font::MONO).aria_label("新模板 Key"),
                                cx,
                            ),
                            cx,
                        ))
                        .children(error_line(s.error.as_ref(), cx)),
                )
                .footer(footer("创建", false, s.busy, submit.clone(), cx))
                .button_props(DialogButtonProps::default().on_ok(move |_, window, cx| {
                    props_ok(window, cx);
                    false
                }))
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn submit_blank(
        &mut self,
        kind: BlankKind,
        title: String,
        key: String,
        group_id: Option<String>,
        state: Entity<FormState>,
        handle: gpui_kit::AnyWindowHandle,
        cx: &mut Context<Self>,
    ) {
        let Some(service) = self.service(cx) else {
            return;
        };
        let task = cx.background_executor().spawn(async move {
            service.template_create_blank(TemplateCreateBlankInput {
                kind: kind.ext().into(),
                title,
                key,
                group_id,
                request_id: uuid::Uuid::new_v4().to_string(),
            })
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let code = result.as_ref().err().map_or("ok", |e| e.code);
            probe::emit("manager-new-template", &[("kind", &kind.ext()), ("result", &code)]);
            let _ = cx.update_window(handle, |_, window, cx| {
                let _ = this.update(cx, |this, cx| {
                    match result {
                        Ok(created) => {
                            window.close_dialog(cx);
                            this.notice = Some(Notice::info(format!(
                                "已新建 {} 模板；文件以明文保存在模板目录。",
                                kind.label()
                            )));
                            this.select_after_reload(created.id, cx);
                        }
                        Err(error) => {
                            let text = if error.code == "KEY_CONFLICT" {
                                format!(
                                    "Key“{}”已被使用，请换一个。（KEY_CONFLICT）",
                                    error.conflict_key.as_deref().unwrap_or_default()
                                )
                            } else {
                                format!("{}（{}）", error.message, error.code)
                            };
                            state.update(cx, |s, cx| {
                                s.busy = false;
                                s.error = Some(text);
                                cx.notify();
                            });
                        }
                    }
                    cx.notify();
                });
            });
        })
        .detach();
    }

    // ------------------------------------------------------------------ 打开方式

    /// “打开方式…”：列出能打开该类型的 `.desktop` 应用，标出上次使用的应用（按扩展名记忆）。
    pub(super) fn open_with_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(service) = self.service(cx) else {
            return;
        };
        let Some(editing::Detail::File(form)) = &self.detail else {
            return;
        };
        if form.snippet.deleted_at.is_some() {
            return;
        }
        let id = form.snippet.id.clone();
        let ext = form.ext().to_string();
        let state = cx.new(|_| OpenWithState { loading: true, ..Default::default() });
        let task = cx.background_executor().spawn(async move {
            let candidates = service.template_open_with_candidates(&id);
            let remembered = service
                .get_settings(false)
                .ok()
                .and_then(|r| r.settings.open_with_by_extension.get(&ext).cloned());
            (candidates, remembered)
        });
        {
            let state = state.clone();
            cx.spawn(async move |this, cx| {
                let (candidates, remembered) = task.await;
                state.update(cx, |s, cx| {
                    s.loading = false;
                    s.remembered = remembered;
                    match candidates {
                        Ok(items) => s.items = items,
                        Err(error) => s.error = Some(format!("无法读取可用应用：{}（{}）", error.message, error.code)),
                    }
                    s.selected = s
                        .remembered
                        .as_ref()
                        .and_then(|r| s.items.iter().position(|i| &i.desktop_id == r))
                        .unwrap_or(0);
                    probe::emit(
                        "manager-open-with",
                        &[("candidates", &s.items.len()), ("remembered", &s.remembered.is_some())],
                    );
                    cx.notify();
                });
                let _ = this.update(cx, |_, cx| cx.notify());
            })
            .detach();
        }
        probe::emit("manager-dialog", &[("kind", &"open-with")]);
        self.open_with = Some(state.clone());
        let view = cx.entity().downgrade();
        // 用选中的候选打开（Enter / “打开”按钮 / 点击某一项）。
        let launch: Launch = {
            let view = view.clone();
            Rc::new(move |desktop_id, window, cx| {
                window.close_dialog(cx);
                if let Some(desktop_id) = desktop_id {
                    run_on(&view, cx, move |this, cx| this.run_template_action(TemplateAction::Open(Some(desktop_id)), cx));
                }
            })
        };
        window.open_dialog(cx, move |dialog, _, cx| {
            let t = active_tokens(cx);
            let s = state.read(cx);
            let mut list = div().id("open-with-list").flex().flex_col().gap(px(6.)).role(Role::Menu).aria_label("打开方式");
            if s.loading {
                list = list.child(style::muted_text("正在查找应用…", cx));
            } else if let Some(error) = &s.error {
                list = list.children(error_line(Some(error), cx));
            } else if s.items.is_empty() {
                list = list.child(style::muted_text("没有找到可打开此类型的应用。", cx));
            }
            for (index, item) in s.items.iter().enumerate() {
                let remembered = s.remembered.as_deref() == Some(item.desktop_id.as_str());
                let selected = index == s.selected;
                let desktop_id = item.desktop_id.clone();
                let launch = launch.clone();
                let row = div()
                    .id(("open-with-item", index))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
                    .px(px(12.))
                    .py(px(7.))
                    .rounded(px(radius::ROW))
                    .border_1()
                    .border_color(if selected { t.selected_border.hsla() } else { gpui_kit::transparent_black() })
                    .cursor_pointer()
                    .text_size(px(13.))
                    .role(Role::MenuItem)
                    .aria_label(item.name.clone())
                    .aria_selected(selected)
                    .child(div().min_w_0().truncate().child(item.name.clone()))
                    .children(remembered.then(|| div().flex_none().text_size(px(11.)).text_color(t.fg_muted.hsla()).child("上次使用")))
                    .on_click(move |_, window, cx| launch(Some(desktop_id.clone()), window, cx));
                list = list.child(if selected { row.bg(t.selected_bg.hsla()) } else { row.hover(|s| s.bg(t.selected_bg.hsla().opacity(0.5))) });
            }
            let chosen = s.chosen();
            let ok_launch = launch.clone();
            let props_launch = launch.clone();
            let props_state = state.clone();
            let close_view = view.clone();
            dialog
                .title("打开方式")
                .w(px(420.))
                .child(div().flex().flex_col().gap(px(8.)).child(list).child(style::muted_text("↑/↓ 选择，Enter 打开。", cx)))
                .footer(
                    DialogFooter::new()
                        .child(
                            style::button("open-with-cancel", ButtonTier::Secondary, cx)
                                .label("取消")
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        )
                        .child(
                            style::button("open-with-ok", ButtonTier::Primary, cx)
                                .label("打开")
                                .disabled(chosen.is_none())
                                .on_click(move |_, window, cx| ok_launch(chosen.clone(), window, cx)),
                        ),
                )
                .button_props(DialogButtonProps::default().on_ok(move |_, window, cx| {
                    let chosen = props_state.read(cx).chosen();
                    props_launch(chosen, window, cx);
                    false
                }))
                .on_close(move |_, _, cx| run_on(&close_view, cx, |this, _| this.open_with = None))
        });
    }
}
