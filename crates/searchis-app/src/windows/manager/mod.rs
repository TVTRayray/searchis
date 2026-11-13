//! 管理窗口：普通 xdg-toplevel，`app_id = io.searchis.desktop`。
//!
//! G5a（`manager-window`）实现三栏的导航与浏览部分：左栏（全部/固定/最近使用、分组树、标签、回收站、
//! 底部三按钮）、中栏（搜索、类型筛选、排序、虚拟列表、空状态）、回收站视图（恢复、彻底删除、清空、
//! Key 冲突拒绝恢复）与键盘操作。G5b（`snippet-editing`）填充右栏：文本片段表单与代码编辑器、
//! 文件模板详情（[`editing`]）、分组 / 新建模板 / 打开方式对话框（[`dialogs`]）、导入与拖入（[`import`]）。
//! G6（`settings-onboarding`）：设置视图（[`settings`]，含备份与重置）、快捷键速查对话框（[`shortcuts`]）与首次使用向导
//! （[`onboarding`]）；设置与向导占满窗口，不经过左 / 中 / 右三栏。
//!
//! 数据与筛选规则见 [`model`]，表单规则见 [`form`]，键盘语义见 [`keys`]。列表只渲染纯文本元素，行内与无障碍名称
//! 从不包含正文（敏感遮挡）；探针与日志只记录视图名、计数、耗时与错误码，不含分组名、标签名或查询词。

mod detail;
mod detail_file;
mod detail_text;
mod dialogs;
mod editing;
pub mod editor;
pub mod form;
mod import;
pub mod keys;
mod list;
pub mod model;
mod onboarding;
mod settings;
pub mod settings_text;
mod shortcuts;
mod sidebar;

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Instant;

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Context, Entity, EntityInputHandler as _, ExternalPaths, FocusHandle,
    Focusable as _, InteractiveElement as _, IntoElement, KeystrokeEvent, ParentElement, Render, Size, Styled, Subscription, TitlebarOptions,
    UniformListScrollHandle, WeakEntity, Window, WindowBackgroundAppearance, WindowBounds, WindowOptions, div, px,
    size,
};
use searchis_core::error::AppError;
use searchis_core::model::ManagerRequest;
use searchis_core::service::SnippetService;

use self::dialogs::BlankKind;
use self::editing::{Detail, TemplateAction};
use self::keys::{FocusArea, ManagerKey, QuickView};
use self::model::{Filter, Library, Sort, TypeFilter};
use crate::app::{self, Shell};
use crate::command::{AppCommand, SettingsSection};
use crate::probe;
use crate::style;
use crate::theme::{self, active_tokens};
use crate::windows::quick_search::keys::KeyPress;

const SIDEBAR_WIDTH: f32 = 212.0;
const LIST_WIDTH: f32 = 330.0;

pub fn init(_cx: &mut App) {}

/// 管理窗口当前视图。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManagerRoute {
    /// 片段库（默认）。
    Library,
    /// 新建文本片段表单。
    NewSnippet,
    /// 设置视图的某个分节。
    Settings(SettingsSection),
    /// 首次使用向导（尚未完成时代替片段库）。
    Onboarding,
}

impl ManagerRoute {
    pub fn name(self) -> &'static str {
        match self {
            ManagerRoute::Library => "library",
            ManagerRoute::NewSnippet => "new-snippet",
            ManagerRoute::Settings(SettingsSection::About) => "settings-about",
            ManagerRoute::Settings(_) => "settings",
            ManagerRoute::Onboarding => "onboarding",
        }
    }
}

/// 窗口内提示条（Tauri 版 toast 的位置：中栏顶部）。文案来自固定字符串或 core 的固定错误信息。
#[derive(Debug, Clone)]
struct Notice {
    error: bool,
    text: String,
}

/// 回收站相关操作（在后台线程调用 core）。
#[derive(Debug, Clone)]
enum TrashOp {
    Move(String),
    Restore(String),
    Purge(String),
    Empty,
}

impl TrashOp {
    fn name(&self) -> &'static str {
        match self {
            TrashOp::Move(_) => "move",
            TrashOp::Restore(_) => "restore",
            TrashOp::Purge(_) => "purge",
            TrashOp::Empty => "empty",
        }
    }
}

enum TrashDone {
    Moved,
    Restored,
    Purged,
    Emptied(i64),
}

pub struct ManagerWindow {
    focus: FocusHandle,
    first_frame_reported: bool,
    route: ManagerRoute,
    /// 检索窗口带来的、尚未处理的请求（Ctrl+E 编辑目标要等片段库载入后才能选中）。
    request: Option<ManagerRequest>,
    error: Option<AppError>,
    library: Library,
    /// 片段库至少载入过一次（之前列表显示空白而不是“暂无条目”）。
    loaded: bool,
    filter: Filter,
    type_filter: TypeFilter,
    sort: Sort,
    query: String,
    /// 当前视图下可见行（指向 `library.rows`）。
    visible: Vec<usize>,
    selected: Option<String>,
    search: Entity<InputState>,
    /// 右栏表单：选中条目的编辑表单 / 文件模板详情，或新建文本片段表单。
    detail: Option<Detail>,
    /// 详情载入序号：只接受最近一次载入的结果。
    detail_seq: u64,
    /// 正在后台载入详情的条目。
    detail_loading: Option<String>,
    /// 未保存离开确认通过后要执行的动作。
    leave_pending: Option<editing::Leave>,
    /// 片段库重新载入后要选中的条目（新建模板、导入之后）。
    pending_select: Option<String>,
    /// 分组变化后，下一帧刷新表单里的分组下拉选项。
    refresh_group_choices: bool,
    importing: bool,
    /// 外部文件正拖在窗口上方（探针只在变化时输出）。
    drag_over: bool,
    /// 编辑器里按过 Esc：下一次 Tab / Shift+Tab 移出编辑器（CodeMirror 语义；否则 Tab 用于缩进）。
    editor_tab_release: bool,
    handle: AnyWindowHandle,
    /// 当前表单对话框的订阅（对话框关闭后由下一个对话框替换）。
    dialog_subscriptions: Vec<Subscription>,
    /// 打开中的“打开方式”对话框（↑/↓ 在候选间移动）。
    open_with: Option<Entity<dialogs::OpenWithState>>,
    collapsed_groups: HashSet<String>,
    groups_open: bool,
    tags_open: bool,
    list_scroll: UniformListScrollHandle,
    /// 虚拟列表最近一次渲染的行区间（探针只在变化时输出，证明只渲染可见行）。
    rendered: std::ops::Range<usize>,
    notice: Option<Notice>,
    scanning: bool,
    scan_summary: Option<String>,
    busy: bool,
    /// 下一帧清空搜索框（编辑请求在没有 Window 的位置处理时使用）。
    clear_search_input: bool,
    /// 设置视图（首次进入设置时创建，之后复用）。
    settings_view: Option<Entity<settings::SettingsView>>,
    /// 首次使用向导（未完成时存在）。
    onboarding: Option<Entity<onboarding::Onboarding>>,
    _subscriptions: Vec<Subscription>,
}

impl ManagerWindow {
    fn new(route: ManagerRoute, error: Option<AppError>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("过滤片段…"));
        let handle = window.window_handle();
        let view = cx.entity().downgrade();
        let subscriptions = vec![
            cx.observe_window_appearance(window, |_, window, cx| {
                theme::sync_system_appearance(window, cx);
            }),
            cx.subscribe_in(&search, window, Self::on_search_event),
            cx.intercept_keystrokes(move |event, window, cx| intercept(&view, handle, event, window, cx)),
        ];
        let close_view = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            // 有未保存的修改时先确认（契约 35）；确认放弃后再关闭。
            let dirty = close_view.upgrade().is_some_and(|v| v.read(cx).detail_dirty());
            if dirty && !window.has_active_dialog(cx) {
                if let Some(view) = close_view.upgrade() {
                    view.update(cx, |this, cx| {
                        this.guard_leave(window, cx, |_, window, _| {
                            probe::emit("manager-closed", &[]);
                            window.remove_window();
                        })
                    });
                }
                return false;
            }
            // 只销毁窗口，进程常驻（QuitMode::Explicit）。
            probe::emit("manager-closed", &[]);
            true
        });
        match &error {
            Some(error) => probe::emit("manager-error-page", &[("code", &error.code)]),
            None => probe::emit("manager-route", &[("route", &route.name())]),
        }
        let mut this = Self {
            focus: cx.focus_handle(),
            first_frame_reported: false,
            route: ManagerRoute::Library,
            request: None,
            error,
            library: Library::default(),
            loaded: false,
            filter: Filter::All,
            type_filter: TypeFilter::All,
            sort: Sort::Updated,
            query: String::new(),
            visible: Vec::new(),
            selected: None,
            search,
            detail: None,
            detail_seq: 0,
            detail_loading: None,
            leave_pending: None,
            pending_select: None,
            refresh_group_choices: false,
            importing: false,
            drag_over: false,
            editor_tab_release: false,
            handle,
            dialog_subscriptions: Vec::new(),
            open_with: None,
            collapsed_groups: HashSet::new(),
            groups_open: true,
            tags_open: true,
            list_scroll: UniformListScrollHandle::new(),
            rendered: 0..0,
            notice: None,
            scanning: false,
            scan_summary: None,
            busy: false,
            clear_search_input: false,
            settings_view: None,
            onboarding: None,
            _subscriptions: subscriptions,
        };
        if this.error.is_none() {
            this.reload(cx);
            // 打开管理窗口时后台扫描模板目录（System Spec `file-templates`）。
            this.rescan(cx);
            match route {
                ManagerRoute::NewSnippet => this.start_new(None, window, cx),
                ManagerRoute::Settings(section) => {
                    this.ensure_settings(section, window, cx);
                    this.route = route;
                }
                // 默认入口：向导尚未完成时先显示向导（FR-ONB-01）。
                ManagerRoute::Library if this.onboarding_pending(cx) => {
                    this.start_onboarding(window, cx);
                }
                _ => this.route = route,
            }
        } else {
            this.route = route;
        }
        this
    }

    fn service(&self, cx: &App) -> Option<Arc<SnippetService>> {
        if self.error.is_some() {
            return None;
        }
        cx.global::<Shell>().core.service.clone()
    }

    // ------------------------------------------------------------------ 导航与请求

    pub fn navigate(&mut self, route: ManagerRoute, window: &mut Window, cx: &mut Context<Self>) {
        if route == ManagerRoute::NewSnippet {
            self.start_new(None, window, cx);
            return;
        }
        // 向导未完成时“片段库”入口回到向导（设置里按 Esc 返回向导）；向导里没有可去的片段库。
        let route = if route == ManagerRoute::Library && self.onboarding.is_some() { ManagerRoute::Onboarding } else { route };
        if route == ManagerRoute::Onboarding && self.route == ManagerRoute::Onboarding {
            return;
        }
        self.guard_leave(window, cx, move |this, window, cx| {
            // 离开新建表单时焦点回到窗口本身（表单输入框随之卸载）。
            if this.route == ManagerRoute::NewSnippet {
                this.detail = None;
                window.focus(&this.focus, cx);
            }
            if let ManagerRoute::Settings(section) = route {
                this.ensure_settings(section, window, cx);
            } else if this.route != route {
                window.focus(&this.focus, cx);
            }
            this.route = route;
            probe::emit("manager-route", &[("route", &route.name())]);
            cx.notify();
        });
    }

    /// 检索窗口跳转：Ctrl+E 编辑条目（片段库并选中）或 Ctrl+N 以规范化 Key 新建文本片段。
    pub fn apply_request(&mut self, request: ManagerRequest, window: &mut Window, cx: &mut Context<Self>) {
        let kind = if request.edit_id.is_some() { "edit" } else { "new-snippet" };
        probe::emit(
            "manager-request",
            &[("kind", &kind), ("prefill", &request.prefill_key.is_some())],
        );
        match request.edit_id {
            Some(_) => self.guard_leave(window, cx, move |this, _, cx| {
                this.request = Some(request);
                this.consume_edit_request(cx);
            }),
            None => self.start_new(request.prefill_key, window, cx),
        }
    }

    /// 尚未处理的检索窗口请求（编辑目标等待片段库载入时保留）。
    pub fn pending_request(&self) -> Option<&ManagerRequest> {
        self.request.as_ref()
    }

    /// 片段库已载入时选中编辑目标（必要时切到回收站视图并清空搜索）；未载入则保留到载入完成。
    fn consume_edit_request(&mut self, cx: &mut Context<Self>) {
        if !self.loaded {
            return;
        }
        let Some(id) = self.request.take().and_then(|r| r.edit_id) else {
            return;
        };
        if self.route == ManagerRoute::NewSnippet {
            self.detail = None;
        }
        self.route = ManagerRoute::Library;
        match self.library.row_by_id(&id).map(|row| row.deleted) {
            Some(deleted) => {
                self.query.clear();
                self.clear_search_input = true;
                self.type_filter = TypeFilter::All;
                self.filter = if deleted { Filter::Trash } else { Filter::All };
                self.refresh_visible();
                self.select(Some(id), cx);
                probe::emit("manager-edit-target", &[("found", &true)]);
            }
            None => probe::emit("manager-edit-target", &[("found", &false)]),
        }
        cx.notify();
    }

    // ------------------------------------------------------------------ 数据载入

    fn reload(&mut self, cx: &mut Context<Self>) {
        let Some(service) = self.service(cx) else {
            return;
        };
        let task = cx.background_executor().spawn(async move { Library::load(&service) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(library) => this.apply_library(library, cx),
                Err(error) => {
                    probe::emit("manager-load-error", &[("code", &error.code)]);
                    this.notice = Some(Notice::from_error(&error));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn apply_library(&mut self, library: Library, cx: &mut Context<Self>) {
        let groups_changed = self.library.groups.iter().map(|g| (&g.id, &g.name, &g.parent_id)).ne(library
            .groups
            .iter()
            .map(|g| (&g.id, &g.name, &g.parent_id)));
        self.refresh_group_choices |= groups_changed && self.loaded;
        self.library = library;
        self.loaded = true;
        // 当前分组已不存在（被删除）时回到全部。
        if let Filter::Group(id) = &self.filter
            && self.library.group(id).is_none()
        {
            self.filter = Filter::All;
        }
        self.refresh_visible();
        let counts = &self.library.counts;
        probe::emit(
            "manager-library",
            &[
                ("rows", &self.library.rows.len()),
                ("all", &counts.all),
                ("trash", &counts.trash),
                ("groups", &self.library.groups.len()),
                ("visible", &self.visible.len()),
            ],
        );
        // 没有未保存修改的表单，若其条目在别处被改过（删除分组时上移、检索窗口复制、外部写入），
        // 丢弃后按最新记录重建，避免拿旧 revision 保存或把差异误判为“未保存”。
        let stale = self.detail.as_ref().is_some_and(|detail| {
            !detail.dirty()
                && detail
                    .id()
                    .and_then(|id| self.library.row_by_id(id))
                    .is_some_and(|row| row.updated_at != detail.updated_at())
        });
        if stale && self.route == ManagerRoute::Library {
            probe::emit("manager-detail-refresh", &[]);
            self.detail = None;
        }
        if let Some(id) = self.pending_select.take() {
            self.select_existing(id, cx);
        }
        self.ensure_selection(cx);
        self.consume_edit_request(cx);
        self.ensure_detail(cx);
        cx.notify();
    }

    /// 片段库视图里有选中条目但右栏没有表单（放弃修改、回收站操作之后）：载入它的详情。
    fn ensure_detail(&mut self, cx: &mut Context<Self>) {
        if self.detail.is_some() || self.route != ManagerRoute::Library {
            return;
        }
        if let Some(id) = self.selected.clone()
            && self.detail_loading.as_deref() != Some(id.as_str())
        {
            self.load_detail(id, cx);
        }
    }

    /// 重新载入片段库后选中 `id`（新建模板、导入）。
    fn select_after_reload(&mut self, id: String, cx: &mut Context<Self>) {
        self.pending_select = Some(id);
        self.reload(cx);
    }

    /// 选中已载入的条目；不在当前视图里时切到“全部”并清空筛选。
    fn select_existing(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(deleted) = self.library.row_by_id(&id).map(|row| row.deleted) else {
            return;
        };
        if self.route == ManagerRoute::NewSnippet && !self.detail_dirty() {
            self.detail = None;
            self.route = ManagerRoute::Library;
        }
        if !self.visible.iter().any(|&i| self.library.rows[i].id == id) {
            self.query.clear();
            self.clear_search_input = true;
            self.type_filter = TypeFilter::All;
            self.filter = if deleted { Filter::Trash } else { Filter::All };
            self.refresh_visible();
        }
        self.select(Some(id), cx);
    }

    /// 重新计算可见行并记录耗时（NFR-PERF-02 复测）。
    fn refresh_visible(&mut self) {
        let started = Instant::now();
        self.visible = model::visible(&self.library.rows, &self.filter, self.type_filter, &self.query, self.sort);
        probe::emit(
            "manager-visible",
            &[
                ("view", &self.filter.name()),
                ("type", &self.type_filter.name()),
                ("count", &self.visible.len()),
                ("ms", &format!("{:.2}", started.elapsed().as_secs_f64() * 1000.0)),
            ],
        );
    }

    /// 选中项不在可见行里时选第一行（Tauri 版行为）；新建表单打开或表单有未保存修改时不改选择。
    fn ensure_selection(&mut self, cx: &mut Context<Self>) {
        if self.route == ManagerRoute::NewSnippet || self.detail_dirty() {
            return;
        }
        let still_visible = self
            .selected
            .as_ref()
            .is_some_and(|id| self.visible.iter().any(|&i| self.library.rows[i].id == *id));
        if !still_visible {
            let first = self.visible.first().map(|&i| self.library.rows[i].id.clone());
            self.select(first, cx);
        }
        self.ensure_detail(cx);
    }

    fn rescan(&mut self, cx: &mut Context<Self>) {
        let Some(service) = self.service(cx) else {
            return;
        };
        if self.scanning {
            return;
        }
        self.scanning = true;
        cx.notify();
        let task = cx.background_executor().spawn(async move { service.template_scan() });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.scanning = false;
                match result {
                    Ok(scan) => {
                        probe::emit(
                            "manager-scan",
                            &[("added", &scan.added), ("updated", &scan.updated), ("missing", &scan.missing)],
                        );
                        this.scan_summary = Some(model::scan_summary(scan.added, scan.updated, scan.missing));
                        this.reload(cx);
                    }
                    Err(error) => {
                        probe::emit("manager-scan-error", &[("code", &error.code)]);
                        this.notice = Some(Notice::from_error(&error));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    // ------------------------------------------------------------------ 选择与筛选

    /// 用户切换左栏视图：右栏有未保存修改时先确认。
    fn set_filter(&mut self, filter: Filter, window: &mut Window, cx: &mut Context<Self>) {
        self.guard_leave(window, cx, move |this, _, cx| this.apply_filter(filter, cx));
    }

    fn apply_filter(&mut self, filter: Filter, cx: &mut Context<Self>) {
        if self.route == ManagerRoute::NewSnippet {
            self.detail = None;
        }
        self.route = ManagerRoute::Library;
        probe::emit("manager-view", &[("view", &filter.name())]);
        self.filter = filter;
        self.refresh_visible();
        self.selected = None;
        self.ensure_selection(cx);
        self.list_scroll.scroll_to_item(0, gpui_kit::ScrollStrategy::Top);
        cx.notify();
    }

    fn set_type_filter(&mut self, type_filter: TypeFilter, cx: &mut Context<Self>) {
        self.type_filter = type_filter;
        self.refresh_visible();
        self.ensure_selection(cx);
        cx.notify();
    }

    fn cycle_sort(&mut self, cx: &mut Context<Self>) {
        self.sort = self.sort.next();
        self.refresh_visible();
        cx.notify();
    }

    fn select(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        if self.selected == id {
            self.ensure_detail(cx);
            return;
        }
        // 换了条目：旧表单丢弃（调用方已做未保存确认），后台载入新条目的完整记录。
        if self.detail.as_ref().and_then(Detail::id) != id.as_deref() {
            self.detail = None;
        }
        if let Some(row) = id.as_deref().and_then(|id| self.library.row_by_id(id)) {
            probe::emit(
                "manager-selected",
                &[
                    ("kind", &if row.is_file { "file" } else { "text" }),
                    ("sensitive", &row.sensitive),
                    ("trashed", &row.deleted),
                ],
            );
            if let Some(position) = self.visible.iter().position(|&i| self.library.rows[i].id == row.id) {
                self.list_scroll
                    .scroll_to_item(position, gpui_kit::ScrollStrategy::Nearest);
            }
        }
        self.selected = id;
        self.ensure_detail(cx);
        cx.notify();
    }

    fn select_row(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.route == ManagerRoute::Library && self.selected.as_deref() == Some(id.as_str()) {
            return;
        }
        self.guard_leave(window, cx, move |this, _, cx| {
            if this.route == ManagerRoute::NewSnippet {
                this.detail = None;
            }
            this.route = ManagerRoute::Library;
            this.select(Some(id), cx);
        });
    }

    fn move_selection(&mut self, delta: i32, window: &mut Window, cx: &mut Context<Self>) {
        if self.visible.is_empty() {
            return;
        }
        self.guard_leave(window, cx, move |this, _, cx| this.move_selection_now(delta, cx));
    }

    fn move_selection_now(&mut self, delta: i32, cx: &mut Context<Self>) {
        if self.visible.is_empty() {
            return;
        }
        let last = self.visible.len() as i32 - 1;
        let current = self
            .selected
            .as_ref()
            .and_then(|id| self.visible.iter().position(|&i| self.library.rows[i].id == *id))
            .map_or(if delta > 0 { -1 } else { last + 1 }, |p| p as i32);
        let next = (current + delta).clamp(0, last) as usize;
        let id = self.library.rows[self.visible[next]].id.clone();
        if self.route == ManagerRoute::NewSnippet {
            self.detail = None;
        }
        self.route = ManagerRoute::Library;
        self.select(Some(id), cx);
    }

    fn selected_row(&self) -> Option<&model::Row> {
        self.selected.as_deref().and_then(|id| self.library.row_by_id(id))
    }

    fn on_search_event(
        &mut self,
        input: &Entity<InputState>,
        event: &InputEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !matches!(event, InputEvent::Change) {
            return;
        }
        let value = input.read(cx).value().to_string();
        if value == self.query {
            return;
        }
        self.query = value;
        probe::emit("manager-query", &[("len", &self.query.chars().count())]);
        self.refresh_visible();
        self.ensure_selection(cx);
        self.list_scroll.scroll_to_item(0, gpui_kit::ScrollStrategy::Top);
        cx.notify();
    }

    fn clear_query(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search.update(cx, |state, cx| state.set_value("", window, cx));
        if !self.query.is_empty() {
            self.query.clear();
            self.refresh_visible();
            self.ensure_selection(cx);
            cx.notify();
        }
    }

    // ------------------------------------------------------------------ 新建文本片段

    /// 新建文本片段（Ctrl+N、“+”菜单、检索窗口 Ctrl+N 预填 Key）：右栏有未保存修改时先确认。
    fn start_new(&mut self, prefill_key: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.guard_leave(window, cx, move |this, window, cx| this.open_new_form(prefill_key, window, cx));
    }

    fn open_new_form(&mut self, prefill_key: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.route = ManagerRoute::NewSnippet;
        let form = self.build_text_form(None, prefill_key.as_deref(), window, cx);
        form.key.update(cx, |state, cx| state.focus(window, cx));
        self.detail = Some(Detail::Text(form));
        // 表单在下一帧才挂载：再次聚焦第一个输入框，保证从快捷键 / 请求进入时焦点落在 Key。
        cx.defer_in(window, |this, window, cx| this.focus_first_field(window, cx));
        probe::emit("manager-route", &[("route", &ManagerRoute::NewSnippet.name())]);
        probe::emit("manager-new-form", &[("prefill", &prefill_key.is_some())]);
        cx.notify();
    }

    // ------------------------------------------------------------------ 回收站操作

    fn run_trash_op(&mut self, op: TrashOp, cx: &mut Context<Self>) {
        let Some(service) = self.service(cx) else {
            return;
        };
        if self.busy {
            return;
        }
        self.busy = true;
        self.notice = None;
        cx.notify();
        let name = op.name();
        let task = cx.background_executor().spawn(async move {
            match op {
                TrashOp::Move(id) => service.trash_move(&id).map(|_| TrashDone::Moved),
                TrashOp::Restore(id) => service.trash_restore(&id).map(|_| TrashDone::Restored),
                TrashOp::Purge(id) => service.trash_purge_one(&id).map(|()| TrashDone::Purged),
                TrashOp::Empty => service.trash_empty().map(TrashDone::Emptied),
            }
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                let outcome = trash_outcome(name, result);
                probe::emit("manager-trash", &[("op", &name), ("result", &outcome.code)]);
                // 条目状态变了（已删除 / 已恢复）：载入后按新状态重建右栏。
                if outcome.code == "ok" && !this.detail_dirty() && this.route == ManagerRoute::Library {
                    this.detail = None;
                }
                this.notice = Some(outcome.notice);
                this.reload(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// 彻底删除前的二次确认（FR-MGT-04：文案含 Key 与“不可恢复”）。
    fn confirm_purge(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.library.row_by_id(&id) else {
            return;
        };
        let description = format!("将永久删除“{}”（Key：{}），此操作不可恢复。", row.title, row.key);
        probe::emit("manager-dialog", &[("kind", &"purge")]);
        let view = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |alert, _, _| {
            let view = view.clone();
            let id = id.clone();
            alert
                .title("彻底删除")
                .description(description.clone())
                .ok_text("彻底删除")
                .cancel_text("取消")
                .show_cancel(true)
                .on_ok(move |_, _, cx| {
                    run_on(&view, cx, |this, cx| this.run_trash_op(TrashOp::Purge(id.clone()), cx));
                    true
                })
        });
    }

    /// 清空回收站前的二次确认（FR-MGT-05：文案含待删除数量与“不可恢复”）。
    fn confirm_empty(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.library.counts.trash;
        if count == 0 {
            return;
        }
        let description = format!("将永久删除回收站中的 {count} 条条目，此操作不可恢复。");
        probe::emit("manager-dialog", &[("kind", &"empty"), ("count", &count)]);
        let view = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |alert, _, _| {
            let view = view.clone();
            alert
                .title("清空回收站")
                .description(description.clone())
                .ok_text("清空")
                .cancel_text("取消")
                .show_cancel(true)
                .on_ok(move |_, _, cx| {
                    run_on(&view, cx, |this, cx| this.run_trash_op(TrashOp::Empty, cx));
                    true
                })
        });
    }

    fn move_selected_to_trash(&mut self, cx: &mut Context<Self>) {
        if let Some(row) = self.selected_row().filter(|row| !row.deleted) {
            let id = row.id.clone();
            self.run_trash_op(TrashOp::Move(id), cx);
        }
    }

    fn restore_selected(&mut self, cx: &mut Context<Self>) {
        if let Some(row) = self.selected_row().filter(|row| row.deleted) {
            let id = row.id.clone();
            self.run_trash_op(TrashOp::Restore(id), cx);
        }
    }

    fn purge_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(row) = self.selected_row().filter(|row| row.deleted) {
            let id = row.id.clone();
            self.confirm_purge(id, window, cx);
        }
    }

    // ------------------------------------------------------------------ 分组树

    fn toggle_group(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.collapsed_groups.remove(id) {
            self.collapsed_groups.insert(id.to_string());
        }
        cx.notify();
    }

    /// 左栏“+”与子级“+”：新建分组对话框。
    fn request_group_dialog(&mut self, parent: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        probe::emit("manager-group-new", &[("child", &parent.is_some())]);
        self.open_group_dialog(None, parent, window, cx);
    }

    // ------------------------------------------------------------------ 键盘

    fn focus_area(&self, window: &Window, cx: &App) -> FocusArea {
        if self.search.focus_handle(cx).contains_focused(window, cx) {
            return FocusArea::Search;
        }
        if self.detail_focused(window, cx) { FocusArea::Detail } else { FocusArea::Other }
    }

    fn composing(&self, window: &mut Window, cx: &mut App) -> bool {
        let search = self
            .search
            .update(cx, |state, cx| state.marked_text_range(window, cx))
            .is_some_and(|range| !range.is_empty());
        let settings = match (&self.settings_view, self.route) {
            (Some(view), ManagerRoute::Settings(_)) => view.update(cx, |view, cx| view.composing(window, cx)),
            _ => false,
        };
        let onboarding = match (&self.onboarding, self.route) {
            (Some(view), ManagerRoute::Onboarding) => view.update(cx, |view, cx| view.composing(window, cx)),
            _ => false,
        };
        search || settings || onboarding || self.detail_composing(window, cx)
    }

    /// 拦截到的按键；返回 true 表示已处理（不再交给输入框或其他处理器）。
    fn on_keystroke(&mut self, event: &KeystrokeEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        // 对话框打开时按键归对话框（Esc、Enter、Tab）；“打开方式”列表另外接受 ↑/↓。
        if self.error.is_some() {
            return false;
        }
        if window.has_active_dialog(cx) {
            let key = event.keystroke.key.as_str();
            let plain = !event.keystroke.modifiers.modified();
            if let Some(state) = self.open_with.clone().filter(|_| plain && (key == "up" || key == "down")) {
                state.update(cx, |s, cx| {
                    s.step(if key == "up" { -1 } else { 1 });
                    cx.notify();
                });
                probe::emit("manager-open-with-move", &[]);
                return true;
            }
            return false;
        }
        let keystroke = &event.keystroke;
        let modifiers = keystroke.modifiers;
        let press = KeyPress {
            key: &keystroke.key,
            control: modifiers.control,
            shift: modifiers.shift,
            alt: modifiers.alt,
            platform: modifiers.platform,
        };
        let area = self.focus_area(window, cx);
        let composing = self.composing(window, cx);
        // 编辑器里 Tab 用于缩进；先按 Esc 再按 Tab / Shift+Tab 才把焦点移出编辑器（CodeMirror 语义）。
        let released = std::mem::take(&mut self.editor_tab_release);
        if !composing && !modifiers.control && !modifiers.alt && self.editor_focused(window, cx) {
            if released && keystroke.key == "tab" {
                if modifiers.shift {
                    window.focus_prev(cx);
                } else {
                    window.focus_next(cx);
                }
                probe::emit("manager-editor-tab-release", &[]);
                return true;
            }
            if !released && keystroke.key == "escape" && !modifiers.shift {
                self.editor_tab_release = true;
                probe::emit("manager-editor-escape", &[]);
                return true;
            }
        }
        let Some(command) = keys::command_for(press, area, composing) else {
            return false;
        };
        // 设置与向导没有片段库的列表 / 表单：库内快捷键一律不生效（Delete 等不能作用到看不见的条目）。
        match self.route {
            ManagerRoute::Settings(_) => return self.on_settings_key(&command, window, cx),
            ManagerRoute::Onboarding => {
                if command == ManagerKey::Shortcuts {
                    shortcuts::open(window, cx);
                    return true;
                }
                return false;
            }
            _ => {}
        }
        probe::emit("manager-key", &[("cmd", &keys::name(command))]);
        match command {
            ManagerKey::FocusSearch => self.search.update(cx, |state, cx| state.focus(window, cx)),
            ManagerKey::Move(delta) => self.move_selection(delta, window, cx),
            ManagerKey::Open | ManagerKey::Edit => {
                if self.selected_row().is_some() || self.detail.is_some() {
                    // 打开详情：焦点进入右栏第一个输入框（文本片段 Key / 文件模板标题）。
                    if self.detail.is_some() {
                        self.focus_first_field(window, cx);
                    } else {
                        window.focus(&self.focus, cx);
                    }
                    probe::emit("manager-open-detail", &[("ready", &self.detail.is_some())]);
                } else if command == ManagerKey::Edit {
                    return false;
                }
            }
            ManagerKey::New => self.start_new(None, window, cx),
            ManagerKey::Delete => {
                if self.filter == Filter::Trash {
                    self.purge_selected(window, cx);
                } else {
                    self.move_selected_to_trash(cx);
                }
            }
            ManagerKey::EmptyTrash => {
                if self.filter != Filter::Trash {
                    return false;
                }
                self.confirm_empty(window, cx);
            }
            ManagerKey::Restore => {
                if self.filter != Filter::Trash {
                    return false;
                }
                self.restore_selected(cx);
            }
            ManagerKey::View(view) => self.set_filter(
                match view {
                    QuickView::All => Filter::All,
                    QuickView::Pinned => Filter::Pinned,
                    QuickView::Recent => Filter::Recent,
                    QuickView::Trash => Filter::Trash,
                },
                window,
                cx,
            ),
            ManagerKey::CycleType => self.set_type_filter(self.type_filter.next(), cx),
            ManagerKey::StepView(delta) => {
                let order = model::view_order(&self.library, &self.collapsed_groups, self.groups_open, self.tags_open);
                let next = model::step_view(&order, &self.filter, delta);
                self.set_filter(next, window, cx);
            }
            ManagerKey::Shortcuts => shortcuts::open(window, cx),
            ManagerKey::QuickSearch => cx.defer(|cx| app::dispatch(AppCommand::ShowQuickSearch, cx)),
            ManagerKey::Escape => {
                if area == FocusArea::Detail && self.route == ManagerRoute::NewSnippet {
                    // 关闭新建表单，回到片段库（有输入时先确认放弃）。
                    self.guard_leave(window, cx, |this, window, cx| {
                        this.detail = None;
                        this.route = ManagerRoute::Library;
                        window.focus(&this.focus, cx);
                        probe::emit("manager-route", &[("route", &ManagerRoute::Library.name())]);
                        if let Some(id) = this.selected.clone() {
                            this.load_detail(id, cx);
                        }
                        cx.notify();
                    });
                } else if area == FocusArea::Detail {
                    // 编辑表单：焦点回到列表（修改保留，仍可 Ctrl+S 保存）。
                    window.focus(&self.focus, cx);
                    probe::emit("manager-detail-leave", &[]);
                } else if self.notice.take().is_some() {
                    cx.notify();
                } else if area == FocusArea::Search {
                    if self.query.is_empty() {
                        window.focus(&self.focus, cx);
                    } else {
                        self.clear_query(window, cx);
                    }
                } else {
                    return false;
                }
            }
            ManagerKey::Save => {
                if self.detail.is_none() {
                    return false;
                }
                self.save_detail(cx);
            }
            ManagerKey::NewGroup => {
                let parent = self.current_group_record().filter(model::can_add_child).map(|g| g.id);
                self.request_group_dialog(parent, window, cx);
            }
            ManagerKey::EditGroup => {
                let Some(group) = self.current_group_record() else {
                    return false;
                };
                self.open_group_dialog(Some(group), None, window, cx);
            }
            ManagerKey::DeleteGroup => {
                let Some(group) = self.current_group_record() else {
                    return false;
                };
                self.confirm_delete_group(group, window, cx);
            }
            ManagerKey::Import => self.pick_and_import(cx),
            ManagerKey::NewMarkdown => self.open_blank_dialog(BlankKind::Markdown, window, cx),
            ManagerKey::NewXlsx => self.open_blank_dialog(BlankKind::Xlsx, window, cx),
            ManagerKey::OpenFile | ManagerKey::OpenWith | ManagerKey::Export => {
                if !matches!(self.detail, Some(Detail::File(_))) {
                    return false;
                }
                match command {
                    ManagerKey::OpenWith => self.open_with_dialog(window, cx),
                    ManagerKey::Export => self.run_template_action(TemplateAction::Export, cx),
                    _ => self.run_template_action(TemplateAction::Open(None), cx),
                }
            }
            ManagerKey::Copy => {
                if self.detail.is_none() {
                    return false;
                }
                self.copy_current(cx);
            }
            ManagerKey::Reveal => {
                if !matches!(&self.detail, Some(Detail::Text(form)) if form.sensitive) {
                    return false;
                }
                self.toggle_reveal(window, cx);
            }
        }
        true
    }
}

/// 回收站操作的界面结果：提示条与探针结果码（成功为 `ok`）。失败时界面不做任何修改，
/// 只重新载入（KEY_CONFLICT：两条记录都没有被改动）。
struct TrashOutcome {
    code: &'static str,
    notice: Notice,
}

fn trash_outcome(op: &str, result: Result<TrashDone, AppError>) -> TrashOutcome {
    match result {
        Ok(done) => TrashOutcome {
            code: "ok",
            notice: Notice::info(match done {
                TrashDone::Moved => "已放入回收站。".to_string(),
                TrashDone::Restored => "已恢复。".to_string(),
                TrashDone::Purged => "已彻底删除。".to_string(),
                TrashDone::Emptied(count) => format!("已清空回收站，永久删除 {count} 条。"),
            }),
        },
        // E-10：恢复时 Key 与现有记录冲突，拒绝恢复；提示用户先改 Key 或永久删除其中一条。
        Err(error) if op == "restore" && error.code == "KEY_CONFLICT" => TrashOutcome {
            code: error.code,
            notice: Notice {
                error: true,
                text: format!(
                    "无法恢复：Key“{}”已被现有条目使用。请先修改冲突的 Key，或永久删除其中一条。（{}）",
                    error.conflict_key.as_deref().unwrap_or_default(),
                    error.code
                ),
            },
        },
        Err(error) => TrashOutcome {
            code: error.code,
            notice: Notice::from_error(&error),
        },
    }
}

impl Notice {
    fn info(text: String) -> Notice {
        Notice { error: false, text }
    }

    /// core 的错误信息是固定文案（失败对象 + 原因 + 下一步），不含用户数据；同时显示错误码。
    fn from_error(error: &AppError) -> Notice {
        Notice {
            error: true,
            text: format!("{}（{}）", error.message, error.code),
        }
    }
}

/// 在窗口实体上执行动作（对话框回调等拿不到 `Context` 的位置）。
fn run_on(view: &WeakEntity<ManagerWindow>, cx: &mut App, f: impl FnOnce(&mut ManagerWindow, &mut Context<ManagerWindow>)) {
    if let Some(view) = view.upgrade() {
        view.update(cx, f);
    }
}

fn intercept(
    view: &WeakEntity<ManagerWindow>,
    handle: AnyWindowHandle,
    event: &KeystrokeEvent,
    window: &mut Window,
    cx: &mut App,
) {
    if window.window_handle() != handle {
        return;
    }
    let Some(view) = view.upgrade() else {
        return;
    };
    if view.update(cx, |this, cx| this.on_keystroke(event, window, cx)) {
        cx.stop_propagation();
    }
}

impl Render for ManagerWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.first_frame_reported {
            self.first_frame_reported = true;
            probe::emit("manager-frame", &[("palette", &theme::current_palette(cx).name())]);
        }
        if std::mem::take(&mut self.clear_search_input) {
            self.search.update(cx, |state, cx| state.set_value("", window, cx));
        }
        if std::mem::take(&mut self.refresh_group_choices) {
            self.refresh_form_groups(window, cx);
        }
        let dragging = cx.has_active_drag();
        if dragging != self.drag_over {
            self.drag_over = dragging;
            probe::emit("manager-drag-over", &[("active", &dragging)]);
        }
        let tokens = active_tokens(cx);
        let content = match self.error.clone() {
            Some(error) => self.error_page(&error, cx).into_any_element(),
            None if matches!(self.route, ManagerRoute::Settings(_)) && self.settings_view.is_some() => {
                self.settings_view.clone().map_or_else(|| div().into_any_element(), |view| div().size_full().child(view).into_any_element())
            }
            None if self.route == ManagerRoute::Onboarding && self.onboarding.is_some() => {
                self.onboarding.clone().map_or_else(|| div().into_any_element(), |view| div().size_full().child(view).into_any_element())
            }
            None => div()
                .id("manager-drop-target")
                .relative()
                .flex()
                .size_full()
                .child(self.sidebar(cx))
                .child(self.list_pane(cx))
                .child(self.detail(cx))
                .children(cx.has_active_drag().then(|| self.drop_overlay(cx)))
                // 拖入文件：导入到当前分组视图对应的分组（System Spec `file-templates`）。
                .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                    let paths = paths.paths().to_vec();
                    probe::emit("manager-drop", &[("count", &paths.len())]);
                    let group = this.current_group();
                    this.import_paths(paths, group, "drop", cx);
                }))
                .into_any_element(),
        };
        style::window_root(tokens, &self.focus, window, cx, content)
    }
}

/// 新建管理窗口。
pub fn open(
    route: ManagerRoute,
    error: Option<AppError>,
    cx: &mut App,
) -> gpui_kit::Result<(AnyWindowHandle, Entity<ManagerWindow>)> {
    let options = WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some("Searchis".into()),
            ..Default::default()
        }),
        window_bounds: Some(WindowBounds::centered(size(px(1100.), px(760.)), cx)),
        window_min_size: Some(Size {
            width: px(760.),
            height: px(560.),
        }),
        app_id: Some(searchis_core::paths::APP_IDENTIFIER.into()),
        window_background: WindowBackgroundAppearance::Opaque,
        ..Default::default()
    };
    let opened = gpui_kit::open_window(options, cx, |window, cx| {
        theme::sync_system_appearance(window, cx);
        let view = cx.new(|cx| ManagerWindow::new(route, error, window, cx));
        let focus = view.read(cx).focus.clone();
        window.focus(&focus, cx);
        view
    })?;
    probe::emit("manager-opened", &[]);
    Ok(opened)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restore_key_conflict_is_refused_with_guidance_and_code() {
        let outcome = trash_outcome("restore", Err(AppError::key_conflict("hello".into())));
        assert_eq!(outcome.code, "KEY_CONFLICT");
        assert!(outcome.notice.error);
        assert!(outcome.notice.text.contains("hello") && outcome.notice.text.contains("KEY_CONFLICT"));
        assert!(outcome.notice.text.contains("修改冲突的 Key") && outcome.notice.text.contains("永久删除"));
    }

    #[test]
    fn other_failures_show_core_message_and_code() {
        let outcome = trash_outcome("purge", Err(AppError::new("TRASH_PURGE_FAILED", "文件删除失败。")));
        assert_eq!(outcome.code, "TRASH_PURGE_FAILED");
        assert_eq!(outcome.notice.text, "文件删除失败。（TRASH_PURGE_FAILED）");
    }

    #[test]
    fn success_messages_carry_counts_only() {
        let outcome = trash_outcome("empty", Ok(TrashDone::Emptied(3)));
        assert_eq!(outcome.code, "ok");
        assert!(!outcome.notice.error);
        assert_eq!(outcome.notice.text, "已清空回收站，永久删除 3 条。");
    }
}
