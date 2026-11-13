//! 右栏编辑（G5b `snippet-editing`）：文本片段表单与代码编辑器、文件模板详情表单的状态与动作——
//! 载入、未保存判定、保存（revision 冲突与写入失败都保留表单）、敏感正文延迟载入、复制、
//! 文件模板打开 / 打开方式 / 导出 / 带格式复制、未保存离开确认。纯逻辑在 [`super::form`]。
//!
//! 隐私：探针只记录种类、语言、长度、错误码与结果，不含正文、标题、Key 或文件名。

use gpui_kit::component::IndexPath;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::ButtonVariant;
use gpui_kit::component::input::{EditorState, InputEvent, InputState};
use gpui_kit::component::select::{SelectEvent, SelectItem, SelectState};
use gpui_kit::{
    App, AppContext as _, Context, Entity, EntityInputHandler as _, FocusHandle, Focusable as _, SharedString,
    Subscription, Window,
};
use searchis_core::error::AppError;
use searchis_core::model::{CopyInput, Snippet, TemplateExportInput, TemplateFormatCopyInput, TemplateOpenInput};

use super::form::{self, Field, SaveError, TemplateValues, TextValues};
use super::model::Filter;
use super::{ManagerRoute, ManagerWindow, Notice, run_on};
use crate::app;
use crate::probe;
use crate::theme::syntax;

/// 下拉选项（分组、语言、上级分组）。
#[derive(Clone)]
pub(super) struct Choice {
    value: String,
    title: SharedString,
}

impl SelectItem for Choice {
    type Value = String;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn value(&self) -> &String {
        &self.value
    }
}

pub(super) type ChoiceSelect = SelectState<Vec<Choice>>;

pub(super) fn choices(options: Vec<(String, String)>) -> Vec<Choice> {
    options.into_iter().map(|(value, title)| Choice { value, title: title.into() }).collect()
}

/// 新建下拉状态并选中 `value`（找不到时选第一项）。
pub(super) fn new_select(
    options: Vec<(String, String)>,
    value: &str,
    window: &mut Window,
    cx: &mut App,
) -> Entity<ChoiceSelect> {
    let index = options.iter().position(|(v, _)| v == value).unwrap_or(0);
    let items = choices(options);
    cx.new(|cx| SelectState::new(items, Some(IndexPath::new(index)), window, cx))
}

pub(super) fn selected(select: &Entity<ChoiceSelect>, cx: &App) -> String {
    select.read(cx).selected_value().cloned().unwrap_or_default()
}

fn new_input(value: &str, placeholder: &'static str, window: &mut Window, cx: &mut App) -> Entity<InputState> {
    let value = value.to_owned();
    cx.new(|cx| {
        let mut state = InputState::new(window, cx).placeholder(placeholder);
        state.set_value(value, window, cx);
        state
    })
}

fn text_of(input: &Entity<InputState>, cx: &App) -> String {
    input.read(cx).value().to_string()
}

/// 右栏当前内容（同一时刻只有一个，体积差异无关紧要）。
#[allow(clippy::large_enum_variant)]
pub(super) enum Detail {
    Text(SnippetForm),
    File(TemplateForm),
}

impl Detail {
    pub(super) fn id(&self) -> Option<&str> {
        match self {
            Detail::Text(form) => form.id.as_deref(),
            Detail::File(form) => Some(form.snippet.id.as_str()),
        }
    }

    pub(super) fn dirty(&self) -> bool {
        match self {
            Detail::Text(form) => form.dirty,
            Detail::File(form) => form.dirty,
        }
    }

    /// 表单所依据的记录版本（`updated_at`）；新建表单为空。
    pub(super) fn updated_at(&self) -> &str {
        match self {
            Detail::Text(form) => &form.updated_at,
            Detail::File(form) => &form.snippet.updated_at,
        }
    }

    /// 表单内全部文字输入（焦点区域判定、输入法组合态判定）。
    fn inputs(&self) -> Vec<Entity<InputState>> {
        match self {
            Detail::Text(f) => vec![f.key.clone(), f.title.clone(), f.aliases.clone(), f.tags.clone()],
            Detail::File(f) => vec![f.title.clone(), f.key.clone(), f.tags.clone(), f.aliases.clone()],
        }
    }

    fn focus_handles(&self, cx: &App) -> Vec<FocusHandle> {
        let mut handles: Vec<FocusHandle> = self.inputs().iter().map(|i| i.focus_handle(cx)).collect();
        match self {
            Detail::Text(f) => {
                handles.push(f.editor.focus_handle(cx));
                handles.push(f.group.focus_handle(cx));
                handles.push(f.language.focus_handle(cx));
            }
            Detail::File(f) => handles.push(f.group.focus_handle(cx)),
        }
        handles
    }
}

/// 文本片段表单（新建：`id == None`）。
pub(super) struct SnippetForm {
    pub id: Option<String>,
    pub revision: i64,
    /// 表单所依据的记录版本；片段库里同一条目的 `updated_at` 变了说明它在别处被改过。
    pub updated_at: String,
    pub deleted: bool,
    /// 打开或最近一次保存时的值：与当前值不同即“有未保存的修改”。
    baseline: TextValues,
    pub key: Entity<InputState>,
    pub title: Entity<InputState>,
    pub aliases: Entity<InputState>,
    pub tags: Entity<InputState>,
    pub editor: Entity<EditorState>,
    pub group: Entity<ChoiceSelect>,
    pub language: Entity<ChoiceSelect>,
    pub sensitive: bool,
    pub pinned: bool,
    /// 编辑器尚未载入正文时（敏感片段未展示）保存使用的原正文；从不渲染。
    stored_content: String,
    /// 正文已载入编辑器。敏感片段在用户点“显示明文”之前不载入（契约 35）。
    pub editor_loaded: bool,
    /// 敏感正文当前展示中。
    pub revealed: bool,
    pub char_count: usize,
    pub dirty: bool,
    pub error: Option<SaveError>,
    pub saving: bool,
    pub copied: bool,
    _subscriptions: Vec<Subscription>,
}

impl SnippetForm {
    pub fn is_new(&self) -> bool {
        self.id.is_none()
    }

    /// 当前全部字段值。
    /// 正文按打开/最近保存时的快照对齐换行（[`form::match_line_endings`]），保存与“未保存”判定用同一份字节。
    pub fn values(&self, cx: &App) -> TextValues {
        TextValues {
            key: text_of(&self.key, cx),
            title: text_of(&self.title, cx),
            content: if self.editor_loaded {
                form::match_line_endings(&self.baseline.content, self.editor.read(cx).value().to_string())
            } else {
                self.stored_content.clone()
            },
            aliases: text_of(&self.aliases, cx),
            tags: text_of(&self.tags, cx),
            group_id: selected(&self.group, cx),
            language: selected(&self.language, cx),
            sensitive: self.sensitive,
            pinned: self.pinned,
        }
    }

    pub fn field_error(&self, field: Field) -> Option<&str> {
        self.error.as_ref().filter(|e| e.field == field).map(|e| e.text.as_str())
    }
}

/// 文件模板详情表单。
pub(super) struct TemplateForm {
    pub snippet: Snippet,
    baseline: TemplateValues,
    pub title: Entity<InputState>,
    pub key: Entity<InputState>,
    pub tags: Entity<InputState>,
    pub aliases: Entity<InputState>,
    pub group: Entity<ChoiceSelect>,
    pub pinned: bool,
    /// 标题输入的实时文件名（标题与文件名联动）。
    pub file_name: String,
    pub dirty: bool,
    pub error: Option<SaveError>,
    pub saving: bool,
    /// 打开 / 导出 / 带格式复制的结果（成功, 文案）。
    pub action_result: Option<(bool, String)>,
    pub action_busy: bool,
    _subscriptions: Vec<Subscription>,
}

impl TemplateForm {
    pub fn values(&self, cx: &App) -> TemplateValues {
        TemplateValues {
            title: text_of(&self.title, cx),
            key: text_of(&self.key, cx),
            group_id: selected(&self.group, cx),
            tags: text_of(&self.tags, cx),
            aliases: text_of(&self.aliases, cx),
            pinned: self.pinned,
        }
    }

    pub fn ext(&self) -> &str {
        self.snippet.file_ext.as_deref().unwrap_or_default()
    }

    pub fn field_error(&self, field: Field) -> Option<&str> {
        self.error.as_ref().filter(|e| e.field == field).map(|e| e.text.as_str())
    }
}

/// 文件模板动作（后台执行）。
#[derive(Debug, Clone)]
pub(super) enum TemplateAction {
    Open(Option<String>),
    Export,
    FormatCopy,
}

impl TemplateAction {
    fn name(&self) -> &'static str {
        match self {
            TemplateAction::Open(None) => "open",
            TemplateAction::Open(Some(_)) => "open-with",
            TemplateAction::Export => "export",
            TemplateAction::FormatCopy => "format-copy",
        }
    }
}

/// 未保存离开确认通过后要执行的动作。
pub(super) type Leave = Box<dyn FnOnce(&mut ManagerWindow, &mut Window, &mut Context<ManagerWindow>)>;

impl ManagerWindow {
    // ------------------------------------------------------------------ 表单构建

    fn group_options(&self) -> Vec<(String, String)> {
        form::group_options(&self.library.groups)
    }

    /// 构建文本片段表单。`snippet == None` 为新建（预填 Key、当前分组）。
    pub(super) fn build_text_form(
        &mut self,
        snippet: Option<&Snippet>,
        prefill_key: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> SnippetForm {
        let group_view = match &self.filter {
            Filter::Group(id) => Some(id.as_str()),
            _ => None,
        };
        let baseline = match snippet {
            Some(s) => TextValues::from_snippet(s),
            None => TextValues::blank(prefill_key, group_view),
        };
        let key = new_input(&baseline.key, "例如 email-work, addr-office", window, cx);
        let title = new_input(&baseline.title, "例如 工作邮箱, 公司地址", window, cx);
        let aliases = new_input(&baseline.aliases, "mail, workmail, 邮箱", window, cx);
        let tags = new_input(&baseline.tags, "常用, 公司, 开发", window, cx);
        let language_name = baseline.language.clone();
        let editor = cx.new(|cx| super::editor::snippet_editor(&language_name, window, cx));
        let group = new_select(self.group_options(), &baseline.group_id, window, cx);
        let language_options =
            form::LANGUAGE_OPTIONS.iter().map(|(v, l)| (v.to_string(), l.to_string())).collect();
        let language = new_select(language_options, &baseline.language, window, cx);

        // 敏感片段：未展示前编辑器不载入正文。
        let load_now = !baseline.sensitive;
        if load_now {
            let content = baseline.content.clone();
            editor.update(cx, |state, cx| state.set_value(content, window, cx));
        }
        let mut subscriptions: Vec<Subscription> =
            [("key", &key), ("title", &title), ("aliases", &aliases), ("tags", &tags)]
                .into_iter()
                .map(|(name, input)| cx.subscribe_in(input, window, move |this, input, event: &InputEvent, _, cx| {
                    let len = matches!(event, InputEvent::Change).then(|| input.read(cx).value().chars().count());
                    on_field_event(this, name, event, len, cx)
                }))
                .collect();
        subscriptions.push(cx.subscribe_in(&editor, window, |this, editor, event: &InputEvent, _, cx| {
            let len = matches!(event, InputEvent::Change).then(|| editor.read(cx).value().len());
            on_field_event(this, "editor", event, len, cx)
        }));
        subscriptions.push(cx.subscribe_in(&group, window, |this, _, _: &SelectEvent<Vec<Choice>>, _, cx| {
            this.on_detail_changed(cx)
        }));
        subscriptions.push(cx.subscribe_in(
            &language,
            window,
            |this, _, event: &SelectEvent<Vec<Choice>>, _, cx| {
                let SelectEvent::Confirm(Some(language)) = event else {
                    return;
                };
                let language = language.clone();
                if let Some(Detail::Text(form)) = &this.detail {
                    form.editor.update(cx, |state, cx| state.set_highlighter(language.clone(), cx));
                }
                probe::emit(
                    "manager-editor-language",
                    &[("language", &language), ("highlighted", &syntax::has_grammar(&language))],
                );
                this.on_detail_changed(cx);
            },
        ));
        let char_count = baseline.content.chars().count();
        SnippetForm {
            id: snippet.map(|s| s.id.clone()),
            revision: snippet.map_or(0, |s| s.revision),
            updated_at: snippet.map(|s| s.updated_at.clone()).unwrap_or_default(),
            deleted: snippet.is_some_and(|s| s.deleted_at.is_some()),
            sensitive: baseline.sensitive,
            pinned: baseline.pinned,
            stored_content: baseline.content.clone(),
            editor_loaded: load_now,
            revealed: snippet.is_none(),
            char_count,
            baseline,
            key,
            title,
            aliases,
            tags,
            editor,
            group,
            language,
            dirty: false,
            error: None,
            saving: false,
            copied: false,
            _subscriptions: subscriptions,
        }
    }

    pub(super) fn build_template_form(
        &mut self,
        snippet: Snippet,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> TemplateForm {
        let baseline = TemplateValues::from_snippet(&snippet);
        let title = new_input(&baseline.title, "例如 周报模板", window, cx);
        let key = new_input(&baseline.key, "例如 weekly-report", window, cx);
        let tags = new_input(&baseline.tags, "", window, cx);
        let aliases = new_input(&baseline.aliases, "", window, cx);
        let group = new_select(self.group_options(), &baseline.group_id, window, cx);
        let mut subscriptions: Vec<Subscription> =
            [("title", &title), ("key", &key), ("tags", &tags), ("aliases", &aliases)]
                .into_iter()
                .map(|(name, input)| cx.subscribe_in(input, window, move |this, input, event: &InputEvent, _, cx| {
                    let len = matches!(event, InputEvent::Change).then(|| input.read(cx).value().chars().count());
                    on_field_event(this, name, event, len, cx)
                }))
                .collect();
        subscriptions.push(cx.subscribe_in(&group, window, |this, _, _: &SelectEvent<Vec<Choice>>, _, cx| {
            this.on_detail_changed(cx)
        }));
        let file_name = form::template_file_name(&baseline.title, snippet.file_ext.as_deref().unwrap_or_default());
        TemplateForm {
            pinned: baseline.pinned,
            file_name,
            baseline,
            snippet,
            title,
            key,
            tags,
            aliases,
            group,
            dirty: false,
            error: None,
            saving: false,
            action_result: None,
            action_busy: false,
            _subscriptions: subscriptions,
        }
    }

    /// 任一字段变化：重算“未保存”、字符数、实时文件名；清除该表单的旧错误。
    pub(super) fn on_detail_changed(&mut self, cx: &mut Context<Self>) {
        let Some(detail) = self.detail.as_mut() else {
            return;
        };
        match detail {
            Detail::Text(form) => {
                let values = form.values(cx);
                form.char_count = values.content.chars().count();
                let dirty = values != form.baseline;
                if dirty != form.dirty {
                    probe::emit("manager-dirty", &[("dirty", &dirty)]);
                }
                form.dirty = dirty;
                form.error = None;
                form.copied = false;
            }
            Detail::File(form) => {
                let values = form.values(cx);
                form.file_name = form::template_file_name(&values.title, form.ext());
                let dirty = values != form.baseline;
                if dirty != form.dirty {
                    probe::emit("manager-dirty", &[("dirty", &dirty)]);
                }
                form.dirty = dirty;
                form.error = None;
            }
        }
        cx.notify();
    }

    /// 分组增删改后刷新表单里的分组下拉选项，保留当前选择（分组被删时回到未分组）。
    pub(super) fn refresh_form_groups(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let options = self.group_options();
        let select = match &self.detail {
            Some(Detail::Text(form)) => form.group.clone(),
            Some(Detail::File(form)) => form.group.clone(),
            None => return,
        };
        let current = selected(&select, cx);
        let value = if options.iter().any(|(v, _)| *v == current) { current } else { String::new() };
        select.update(cx, |state, cx| {
            state.set_items(choices(options), window, cx);
            state.set_selected_value(&value, window, cx);
        });
        self.on_detail_changed(cx);
    }

    pub(super) fn detail_dirty(&self) -> bool {
        self.detail.as_ref().is_some_and(Detail::dirty)
    }

    /// 焦点在右栏表单的输入控件（含编辑器与下拉）中。
    pub(super) fn detail_focused(&self, window: &Window, cx: &App) -> bool {
        self.detail
            .as_ref()
            .is_some_and(|d| d.focus_handles(cx).iter().any(|h| h.contains_focused(window, cx)))
    }

    /// 焦点在文本片段正文编辑器中。
    pub(super) fn editor_focused(&self, window: &Window, cx: &App) -> bool {
        matches!(&self.detail, Some(Detail::Text(form)) if form.editor.focus_handle(cx).contains_focused(window, cx))
    }

    /// 右栏任一输入处于输入法组合态。
    pub(super) fn detail_composing(&self, window: &mut Window, cx: &mut App) -> bool {
        let Some(detail) = &self.detail else {
            return false;
        };
        let editor_composing = match detail {
            Detail::Text(form) => form
                .editor
                .update(cx, |state, cx| state.marked_text_range(window, cx))
                .is_some_and(|r| !r.is_empty()),
            Detail::File(_) => false,
        };
        editor_composing
            || detail.inputs().iter().any(|input| {
                input
                    .update(cx, |state, cx| state.marked_text_range(window, cx))
                    .is_some_and(|range| !range.is_empty())
            })
    }

    /// 聚焦表单第一个输入（新建与编辑：Key；文件模板：标题）。
    pub(super) fn focus_first_field(&self, window: &mut Window, cx: &mut App) {
        match &self.detail {
            Some(Detail::Text(form)) => form.key.update(cx, |s, cx| s.focus(window, cx)),
            Some(Detail::File(form)) => form.title.update(cx, |s, cx| s.focus(window, cx)),
            None => {}
        }
    }

    // ------------------------------------------------------------------ 载入

    /// 选中条目后在后台读取完整记录并建立表单（列表行不含正文与 revision）。
    pub(super) fn load_detail(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(service) = self.service(cx) else {
            return;
        };
        self.detail_seq += 1;
        let seq = self.detail_seq;
        self.detail_loading = Some(id.clone());
        let task = cx.background_executor().spawn({
            let id = id.clone();
            async move { service.get(&id) }
        });
        let handle = self.handle;
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = cx.update_window(handle, |_, window, cx| {
                let _ = this.update(cx, |this, cx| {
                    if this.detail_seq != seq {
                        return;
                    }
                    this.detail_loading = None;
                    if this.selected.as_deref() != Some(id.as_str()) {
                        return;
                    }
                    match result {
                        Ok(snippet) => this.show_snippet(snippet, window, cx),
                        Err(error) => {
                            probe::emit("manager-detail-error", &[("code", &error.code)]);
                            this.notice = Some(Notice::from_error(&error));
                            cx.notify();
                        }
                    }
                });
            });
        })
        .detach();
    }

    fn show_snippet(&mut self, snippet: Snippet, window: &mut Window, cx: &mut Context<Self>) {
        let is_file = snippet.kind == "file";
        probe::emit(
            "manager-detail",
            &[
                ("kind", &if is_file { "file" } else { "text" }),
                ("language", &if is_file { "-" } else { snippet.language.as_str() }),
                ("highlighted", &(!is_file && syntax::has_grammar(&snippet.language))),
                ("sensitive", &snippet.sensitive),
                // 敏感片段未展示时编辑器不载入正文：这里记录编辑器里的字节数（0）。
                ("editor-bytes", &if is_file || snippet.sensitive { 0 } else { snippet.content.len() }),
                ("trashed", &snippet.deleted_at.is_some()),
            ],
        );
        let detail = if is_file {
            Detail::File(self.build_template_form(snippet, window, cx))
        } else {
            let form = self.build_text_form(Some(&snippet), None, window, cx);
            if form.editor_loaded {
                // 换行与空白按字节保真：编辑器里的值与数据库正文逐字节一致。
                let same = form.editor.read(cx).value().as_bytes() == snippet.content.as_bytes();
                probe::emit("manager-editor-roundtrip", &[("same", &same), ("bytes", &snippet.content.len())]);
            }
            Detail::Text(form)
        };
        self.detail = Some(detail);
        cx.notify();
    }

    /// “重新载入”：放弃表单修改，取最新版本（REVISION_CONFLICT 之后）。
    pub(super) fn reload_detail(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.detail.as_ref().and_then(|d| d.id()).map(str::to_owned) {
            probe::emit("manager-detail-reload", &[]);
            self.detail = None;
            self.load_detail(id, cx);
            cx.notify();
        }
    }

    // ------------------------------------------------------------------ 未保存离开确认

    /// 右栏有未保存的修改时先确认再执行 `then`；否则直接执行。
    pub(super) fn guard_leave(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut ManagerWindow, &mut Window, &mut Context<ManagerWindow>) + 'static,
    ) {
        if !self.detail_dirty() {
            then(self, window, cx);
            return;
        }
        let pending: Leave = Box::new(then);
        self.leave_pending = Some(pending);
        probe::emit("manager-dialog", &[("kind", &"unsaved")]);
        let view = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |alert, _, _| {
            let ok_view = view.clone();
            let cancel_view = view.clone();
            alert
                .title("放弃未保存的修改？")
                .description("当前条目有未保存的修改，离开后这些修改会丢失。要保留修改，请选“继续编辑”后保存。")
                .ok_text("放弃修改")
                .ok_variant(ButtonVariant::Danger)
                .cancel_text("继续编辑")
                .show_cancel(true)
                .on_ok(move |_, window, cx| {
                    if let Some(view) = ok_view.upgrade() {
                        view.update(cx, |this, cx| {
                            probe::emit("manager-unsaved", &[("choice", &"discard")]);
                            this.detail = None;
                            if let Some(then) = this.leave_pending.take() {
                                then(this, window, cx);
                            }
                            cx.notify();
                        });
                    }
                    true
                })
                .on_cancel(move |_, _, cx| {
                    run_on(&cancel_view, cx, |this, _| {
                        probe::emit("manager-unsaved", &[("choice", &"keep")]);
                        this.leave_pending = None;
                    });
                    true
                })
        });
    }

    // ------------------------------------------------------------------ 保存

    pub(super) fn save_detail(&mut self, cx: &mut Context<Self>) {
        match &self.detail {
            Some(Detail::Text(form)) if !form.deleted => self.save_text(cx),
            Some(Detail::File(form)) if form.snippet.deleted_at.is_none() => self.save_template(cx),
            _ => {}
        }
    }

    fn save_text(&mut self, cx: &mut Context<Self>) {
        let Some(service) = self.service(cx) else {
            return;
        };
        let Some(Detail::Text(form)) = self.detail.as_mut() else {
            return;
        };
        if form.saving {
            return;
        }
        form.saving = true;
        form.error = None;
        let values = form.values(cx);
        let target = form.id.clone().map(|id| (id, form.revision));
        let op = if target.is_some() { "update" } else { "create" };
        cx.notify();
        let task = cx.background_executor().spawn({
            let values = values.clone();
            async move {
                match target {
                    Some((id, revision)) => service.update(values.to_update(&id, revision)),
                    None => service.create(values.to_create(uuid::Uuid::new_v4().to_string())),
                }
            }
        });
        let handle = self.handle;
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = cx.update_window(handle, |_, window, cx| {
                let _ = this.update(cx, |this, cx| this.finish_text_save(op, values, result, window, cx));
            });
        })
        .detach();
    }

    fn finish_text_save(
        &mut self,
        op: &'static str,
        sent: TextValues,
        result: Result<Snippet, AppError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Detail::Text(form)) = self.detail.as_mut() else {
            return;
        };
        form.saving = false;
        match result {
            Ok(saved) => {
                probe::emit(
                    "manager-save",
                    &[
                        ("kind", &"text"),
                        ("op", &op),
                        ("result", &"ok"),
                        ("bytes", &saved.content.len()),
                        ("same-bytes", &(saved.content.as_bytes() == sent.content.as_bytes())),
                    ],
                );
                // core 会规范化 Key、别名、标签：把保存结果写回输入框（正文按字节原样，不动编辑器）。
                let saved_values = TextValues::from_snippet(&saved);
                for (input, value) in [
                    (&form.key, &saved_values.key),
                    (&form.title, &saved_values.title),
                    (&form.aliases, &saved_values.aliases),
                    (&form.tags, &saved_values.tags),
                ] {
                    if input.read(cx).value().as_ref() != value.as_str() {
                        let value = value.clone();
                        input.update(cx, |s, cx| s.set_value(value, window, cx));
                    }
                }
                form.id = Some(saved.id.clone());
                form.revision = saved.revision;
                form.updated_at = saved.updated_at.clone();
                form.stored_content = saved.content.clone();
                form.baseline = saved_values;
                form.dirty = false;
                let created = op == "create";
                self.notice = Some(Notice::info(if created {
                    format!("片段“{}”已创建。", saved.title)
                } else {
                    format!("片段“{}”已保存。", saved.title)
                }));
                if created {
                    self.route = ManagerRoute::Library;
                }
                self.selected = Some(saved.id);
                self.reload(cx);
            }
            Err(error) => {
                probe::emit("manager-save", &[("kind", &"text"), ("op", &op), ("result", &error.code)]);
                form.error = Some(form::save_error(&error, "片段"));
            }
        }
        cx.notify();
    }

    fn save_template(&mut self, cx: &mut Context<Self>) {
        let Some(service) = self.service(cx) else {
            return;
        };
        let Some(Detail::File(form)) = self.detail.as_mut() else {
            return;
        };
        if form.saving {
            return;
        }
        form.saving = true;
        form.error = None;
        let values = form.values(cx);
        let input = values.to_update(&form.snippet.id, form.snippet.revision);
        cx.notify();
        let task = cx.background_executor().spawn(async move { service.template_update(input) });
        let handle = self.handle;
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = cx.update_window(handle, |_, window, cx| {
                let _ = this.update(cx, |this, cx| this.finish_template_save(values, result, window, cx));
            });
        })
        .detach();
    }

    fn finish_template_save(
        &mut self,
        sent: TemplateValues,
        result: Result<Snippet, AppError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Detail::File(form)) = self.detail.as_mut() else {
            return;
        };
        form.saving = false;
        match result {
            Ok(saved) => {
                let renamed = sent.title.trim() != saved.title;
                probe::emit(
                    "manager-save",
                    &[("kind", &"file"), ("op", &"update"), ("result", &"ok"), ("deduped", &renamed)],
                );
                let text = form::template_saved_text(&sent.title, &saved.title);
                let values = TemplateValues::from_snippet(&saved);
                for (input, value) in [
                    (&form.title, &values.title),
                    (&form.key, &values.key),
                    (&form.tags, &values.tags),
                    (&form.aliases, &values.aliases),
                ] {
                    if input.read(cx).value().as_ref() != value.as_str() {
                        let value = value.clone();
                        input.update(cx, |s, cx| s.set_value(value, window, cx));
                    }
                }
                form.file_name = form::template_file_name(&values.title, saved.file_ext.as_deref().unwrap_or_default());
                form.baseline = values;
                form.snippet = saved;
                form.dirty = false;
                form.action_result = Some((true, text.to_string()));
                self.reload(cx);
            }
            Err(error) => {
                probe::emit("manager-save", &[("kind", &"file"), ("op", &"update"), ("result", &error.code)]);
                form.error = Some(form::save_error(&error, "模板"));
                if error.code == "TEMPLATE_RECONCILE_PENDING" {
                    self.rescan(cx);
                }
            }
        }
        cx.notify();
    }

    // ------------------------------------------------------------------ 敏感正文

    /// “显示明文” / “隐藏”。第一次展示时才把正文载入编辑器。
    pub(super) fn toggle_reveal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Detail::Text(form)) = self.detail.as_mut() else {
            return;
        };
        form.revealed = !form.revealed;
        if form.revealed && !form.editor_loaded {
            let content = form.stored_content.clone();
            form.editor.update(cx, |state, cx| state.set_value(content, window, cx));
            form.editor_loaded = true;
        }
        let bytes = if form.editor_loaded { form.editor.read(cx).value().len() } else { 0 };
        let same = form.editor.read(cx).value().as_bytes() == form.stored_content.as_bytes();
        probe::emit("manager-reveal", &[("revealed", &form.revealed), ("editor-bytes", &bytes), ("same", &same)]);
        cx.notify();
    }

    pub(super) fn set_form_flag(&mut self, sensitive: Option<bool>, pinned: Option<bool>, cx: &mut Context<Self>) {
        match self.detail.as_mut() {
            Some(Detail::Text(form)) => {
                if let Some(value) = sensitive {
                    form.sensitive = value;
                }
                if let Some(value) = pinned {
                    form.pinned = value;
                }
            }
            Some(Detail::File(form)) => {
                if let Some(value) = pinned {
                    form.pinned = value;
                }
            }
            None => return,
        }
        self.on_detail_changed(cx);
    }

    // ------------------------------------------------------------------ 复制与文件模板动作

    /// 文本片段“仅复制”（Tauri 版“快速粘贴”在管理窗口里同样只复制）。
    pub(super) fn copy_text(&mut self, cx: &mut Context<Self>) {
        let Some(service) = self.service(cx) else {
            return;
        };
        let Some(Detail::Text(form)) = &self.detail else {
            return;
        };
        let Some(id) = form.id.clone().filter(|_| !form.deleted) else {
            return;
        };
        let clipboard = app::paste_ports(cx).text;
        let task = cx.background_executor().spawn(async move {
            service.copy(
                CopyInput { id, operation_id: uuid::Uuid::new_v4().to_string(), keep_open: true },
                clipboard.as_ref(),
            )
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(outcome) => {
                        probe::emit("manager-copy", &[("result", &"ok"), ("counted", &outcome.counted)]);
                        if let Some(Detail::Text(form)) = this.detail.as_mut() {
                            form.copied = true;
                        }
                        this.notice = Some(Notice::info(format!("已复制“{}”到剪贴板。", outcome.snippet.key)));
                        this.reload(cx);
                    }
                    Err(error) => {
                        probe::emit("manager-copy", &[("result", &error.code)]);
                        this.notice = Some(Notice::from_error(&error));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn run_template_action(&mut self, action: TemplateAction, cx: &mut Context<Self>) {
        let Some(service) = self.service(cx) else {
            return;
        };
        let Some(Detail::File(form)) = self.detail.as_mut() else {
            return;
        };
        if form.action_busy || form.snippet.deleted_at.is_some() {
            return;
        }
        if form.snippet.file_missing && !matches!(action, TemplateAction::Open(_)) {
            return;
        }
        form.action_busy = true;
        form.action_result = None;
        let id = form.snippet.id.clone();
        let name = action.name();
        let ports = app::paste_ports(cx);
        cx.notify();
        let task = cx.background_executor().spawn(async move {
            let operation_id = uuid::Uuid::new_v4().to_string();
            match action {
                TemplateAction::Open(desktop_id) => service
                    .template_open(TemplateOpenInput { id, desktop_id })
                    .map(|()| "已交给系统应用打开。".to_string()),
                TemplateAction::Export => service.template_export(TemplateExportInput { id, operation_id }).map(|o| {
                    if o.path.is_empty() { "已导出。".to_string() } else { format!("已导出到 {}", o.path) }
                }),
                // 管理窗口里只写剪贴板，不自动粘贴到其他窗口（Tauri 版 `formatCopy(id, op, false)`）。
                TemplateAction::FormatCopy => service
                    .template_format_copy_with_injector(
                        TemplateFormatCopyInput { id, operation_id, auto_paste: false },
                        ports.formats.as_ref(),
                        ports.injector.as_ref(),
                        &|| {},
                    )
                    .map(|o| {
                        if o.notes.is_empty() {
                            "已带格式复制。".to_string()
                        } else {
                            format!("已带格式复制（{}）。", o.notes.join("；"))
                        }
                    }),
            }
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                let code = result.as_ref().err().map_or("ok", |e| e.code);
                probe::emit("manager-template", &[("op", &name), ("result", &code)]);
                let missing = code == "TEMPLATE_FILE_MISSING";
                if let Some(Detail::File(form)) = this.detail.as_mut() {
                    form.action_busy = false;
                    form.action_result = Some(match result {
                        Ok(text) => (true, text),
                        Err(error) => (false, template_error_text(name, &error)),
                    });
                }
                if missing {
                    // 文件已被外部删除或改动：重新扫描（Tauri 版 `handleTemplateFileMissing`）。
                    this.rescan(cx);
                } else if name != "open" {
                    this.reload(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Ctrl+Shift+C：文本片段复制，文件模板带格式复制。
    pub(super) fn copy_current(&mut self, cx: &mut Context<Self>) {
        match &self.detail {
            Some(Detail::Text(_)) => self.copy_text(cx),
            Some(Detail::File(_)) => self.run_template_action(TemplateAction::FormatCopy, cx),
            None => {}
        }
    }
}

/// 表单字段事件：变化时重算未保存状态；探针只记录字段名与长度（编辑器为字节数），不含内容。
fn on_field_event(
    this: &mut ManagerWindow,
    field: &'static str,
    event: &InputEvent,
    len: Option<usize>,
    cx: &mut Context<ManagerWindow>,
) {
    match event {
        InputEvent::Change => {
            probe::emit("manager-form-input", &[("field", &field), ("len", &len.unwrap_or_default())]);
            this.on_detail_changed(cx);
        }
        InputEvent::Focus => probe::emit("manager-field-focus", &[("field", &field)]),
        _ => {}
    }
}

/// 文件模板动作失败文案：动作 + core 固定文案 + 错误码。
fn template_error_text(action: &str, error: &AppError) -> String {
    let what = match action {
        "open" | "open-with" => "打开失败",
        "export" => "导出失败",
        _ => "带格式复制失败",
    };
    format!("{what}：{}（{}）", error.message, error.code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_errors_name_the_action_and_code() {
        let text = template_error_text("export", &AppError::new("EXPORT_DIR_INVALID", "导出目录不可写。请在设置中更换。"));
        assert_eq!(text, "导出失败：导出目录不可写。请在设置中更换。（EXPORT_DIR_INVALID）");
        assert!(template_error_text("open-with", &AppError::new("TEMPLATE_OPEN_FAILED", "x")).starts_with("打开失败"));
    }

    #[test]
    fn action_names_carry_no_user_data() {
        assert_eq!(TemplateAction::Open(Some("org.kde.kate.desktop".into())).name(), "open-with");
        assert_eq!(TemplateAction::FormatCopy.name(), "format-copy");
    }
}
