//! 检索窗口（G4 / `quick-search`）：wlr-layer-shell 覆盖层（Overlay、独占键盘、无锚点居中），
//! 每次唤起新建、关闭即销毁。输入 → 检索 → 选择 → 复制 / 带格式复制 / 自动粘贴 / 导出 / 打开 / 编辑。
//!
//! 交互以 Tauri 版 `src/components/QuickSearchWindow.tsx` 与 System Spec 为准：
//! - 按键语义见 [`keys`]（FR-PCK-02 v0.4）；输入法组合态下一律交给输入法（E-16）。
//! - 结果行 Q-A 见 [`row`]；敏感片段只显示标题、Key 与“敏感”徽标，结果中本来就不含正文（E-15）。
//! - 复制类动作在后台线程执行（[`actions`]），自动粘贴时序由 core 编排。
//!
//! 结果键（Enter、上下、Ctrl+数字…）在按键分派之前经 `intercept_keystrokes` 拦截：输入框自身
//! 绑定了 Enter / 上下 / Esc，且单行模式下吞掉上下键，冒泡阶段无法再收到。
//! 日志与探针只记录动作名、计数与错误码，从不记录查询词或正文。

pub mod actions;
pub mod keys;
pub mod row;

use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::Sizable;
use gpui_kit::layer_shell::{KeyboardInteractivity, Layer, LayerShellOptions};
use gpui_kit::{
    AnyElement, AnyWindowHandle, App, AppContext as _, Context, Entity, EntityInputHandler, Focusable,
    FontWeight, HighlightStyle, InteractiveElement, IntoElement, KeystrokeEvent, MouseButton,
    ParentElement, Render, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, StyledText,
    Subscription, WeakEntity, Window, WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions,
    div, point, px, size,
};
use searchis_core::error::AppError;
use searchis_core::model::{ManagerRequest, SearchInput, SearchResultItem};
use searchis_core::service::SnippetService;

use self::actions::{Job, JobEvent, JobOutcome};
use self::keys::{ItemAction, ItemKind, KeyCommand, KeyPress};
use crate::app::{self, Shell};
use crate::command::AppCommand;
use crate::probe;
use crate::style::{self, ButtonTier};
use crate::theme::{self, active_tokens, font, radius};

/// 与 Tauri 版 `search` 窗口相同的外框尺寸（含阴影留白）。
const WINDOW_WIDTH: f32 = 830.0;
const WINDOW_HEIGHT: f32 = 550.0;
/// 阴影留白：内容表面四周透明区域。
const SHADOW_GUTTER: f32 = 24.0;
pub const NAMESPACE: &str = "searchis-quick-search";
/// 默认结果数（FR-SCH-03），设置读取失败时使用。
const DEFAULT_LIMIT: i64 = 20;
/// 有提示时先让用户看清再关闭（Tauri 版 `closeWithNotices` 的 1100 ms）。
const NOTICE_CLOSE_DELAY: Duration = Duration::from_millis(1100);
pub const PLACEHOLDER: &str = "搜索 Key、别名、标题、标签或正文…";

pub fn init(_cx: &mut App) {}

pub struct QuickSearchWindow {
    input: Entity<InputState>,
    query: String,
    results: Vec<SearchResultItem>,
    total: i64,
    selected: Option<usize>,
    loading: bool,
    /// 数据库不可用（启动错误）时为 Some：只显示错误，不检索。
    unavailable: Option<AppError>,
    /// 最近一次动作或检索的错误（窗口保留）。
    error: Option<AppError>,
    notice: Option<String>,
    /// 后台动作进行中：期间忽略新的条目动作（Tauri 版 `copyingRef`）。
    busy: bool,
    closing: bool,
    limit: i64,
    search_seq: u64,
    scroll: ScrollHandle,
    first_frame_reported: bool,
    focus_reported: bool,
    _subscriptions: Vec<Subscription>,
}

impl QuickSearchWindow {
    fn new(unavailable: Option<AppError>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(PLACEHOLDER));
        let handle = window.window_handle();
        let view = cx.entity().downgrade();
        let subscriptions = vec![
            cx.observe_window_appearance(window, |_, window, cx| {
                theme::sync_system_appearance(window, cx);
            }),
            cx.subscribe_in(&input, window, Self::on_input_event),
            // 键盘焦点由合成器在覆盖层映射后交给本窗口（wl_keyboard.enter）；此前按下的键仍发往原应用。
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() && !this.focus_reported {
                    this.focus_reported = true;
                    report_latency("quick-search-focused", cx);
                }
            }),
            cx.intercept_keystrokes(move |event, window, cx| {
                intercept(&view, handle, event, window, cx);
            }),
        ];
        if let Some(error) = &unavailable {
            probe::emit("quick-search-error", &[("code", &error.code)]);
        }
        let limit = cx
            .global::<Shell>()
            .core
            .service
            .as_ref()
            .and_then(|service| service.get_settings(false).ok())
            .map(|s| s.settings.max_results_count)
            .filter(|n| (5..=100).contains(n))
            .unwrap_or(DEFAULT_LIMIT);
        let pending = cx.global_mut::<Shell>().take_quick_search_notice();
        let mut this = Self {
            input,
            query: String::new(),
            results: Vec::new(),
            total: 0,
            selected: None,
            loading: false,
            unavailable,
            error: pending,
            notice: None,
            busy: false,
            closing: false,
            limit,
            search_seq: 0,
            scroll: ScrollHandle::new(),
            first_frame_reported: false,
            focus_reported: false,
            _subscriptions: subscriptions,
        };
        this.search(cx);
        this
    }

    fn service(&self, cx: &App) -> Option<Arc<SnippetService>> {
        if self.unavailable.is_some() {
            return None;
        }
        cx.global::<Shell>().core.service.clone()
    }

    fn on_input_event(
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
        probe::emit("quick-search-query", &[("len", &self.query.chars().count())]);
        self.notice = None;
        self.search(cx);
    }

    /// 在后台执行检索；只采用最新一次请求的结果（Tauri 版 `seqRef`）。
    fn search(&mut self, cx: &mut Context<Self>) {
        let Some(service) = self.service(cx) else {
            return;
        };
        self.search_seq += 1;
        let seq = self.search_seq;
        self.loading = true;
        let input = SearchInput {
            query: self.query.clone(),
            limit: self.limit,
        };
        let started = Instant::now();
        let task = cx.background_executor().spawn(async move { service.search(input) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if seq != this.search_seq {
                    return;
                }
                this.loading = false;
                match result {
                    Ok(response) => {
                        this.error = this.error.take().filter(|e| e.code != "SEARCH_FAILED");
                        this.selected = (!response.items.is_empty()).then_some(0);
                        this.results = response.items;
                        this.total = response.total;
                    }
                    Err(error) => {
                        this.results.clear();
                        this.total = 0;
                        this.selected = None;
                        probe::emit("quick-search-search-error", &[("code", &error.code)]);
                        this.error = Some(error);
                    }
                }
                this.scroll.scroll_to_item(0);
                probe::emit(
                    "quick-search-results",
                    &[
                        ("shown", &this.results.len()),
                        ("total", &this.total),
                        ("ms", &format!("{:.1}", started.elapsed().as_secs_f64() * 1000.0)),
                    ],
                );
                this.emit_selection();
                cx.notify();
            });
        })
        .detach();
    }

    fn composing(&self, window: &mut Window, cx: &mut App) -> bool {
        self.input
            .update(cx, |state, cx| state.marked_text_range(window, cx))
            .is_some_and(|range| !range.is_empty())
    }

    /// 拦截到的按键；返回 true 表示已处理（不再交给输入框）。
    fn on_keystroke(&mut self, event: &KeystrokeEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let keystroke = &event.keystroke;
        let modifiers = keystroke.modifiers;
        let press = KeyPress {
            key: &keystroke.key,
            control: modifiers.control,
            shift: modifiers.shift,
            alt: modifiers.alt,
            platform: modifiers.platform,
        };
        let composing = self.composing(window, cx);
        let Some(command) = keys::command_for(press, composing) else {
            return false;
        };
        match command {
            KeyCommand::Close => self.close("escape", window, cx),
            KeyCommand::Move(delta) => self.move_selection(delta, cx),
            KeyCommand::NewFromQuery => self.create_from_query(window, cx),
            KeyCommand::AutoPaste(Some(index)) => self.run_command(command, Some(index), window, cx),
            _ => self.run_command(command, self.selected, window, cx),
        }
        true
    }

    fn move_selection(&mut self, delta: i32, cx: &mut Context<Self>) {
        if self.results.is_empty() {
            return;
        }
        let last = self.results.len() as i32 - 1;
        let current = self.selected.map_or(0, |i| i as i32);
        let next = (current + delta).clamp(0, last) as usize;
        if Some(next) != self.selected {
            self.selected = Some(next);
            self.scroll.scroll_to_item(self.child_index(next));
            self.emit_selection();
            cx.notify();
        }
    }

    fn emit_selection(&self) {
        if let Some(item) = self.selected.and_then(|i| self.results.get(i)) {
            let kind = ItemKind::of(&item.kind);
            probe::emit(
                "quick-search-selected",
                &[
                    ("index", &self.selected.unwrap_or_default()),
                    ("kind", &if kind == ItemKind::File { "file" } else { "text" }),
                ],
            );
        }
    }

    /// 结果在滚动容器中的子元素序号（分组标题也占位）。
    fn child_index(&self, index: usize) -> usize {
        let pinned = self.results.iter().filter(|r| r.pinned).count();
        let heading_before = if self.results.get(index).is_some_and(|r| r.pinned) || pinned == 0 {
            1
        } else {
            2
        };
        // 渲染顺序：固定片段在前、普通结果在后（与 core 排序一致：pinned 优先）。
        let position = self.display_order().iter().position(|&i| i == index).unwrap_or(index);
        position + heading_before
    }

    /// 显示顺序：固定片段一组在前，其余一组在后，各自保持检索排序。
    fn display_order(&self) -> Vec<usize> {
        let (pinned, ordinary): (Vec<usize>, Vec<usize>) =
            (0..self.results.len()).partition(|&i| self.results[i].pinned);
        pinned.into_iter().chain(ordinary).collect()
    }

    fn run_command(&mut self, command: KeyCommand, index: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        // 无结果时选择、复制、粘贴、导出、打开、编辑都不执行写入（FR-PCK-02）。
        let Some(index) = index.filter(|&i| i < self.results.len()) else {
            return;
        };
        let kind = ItemKind::of(&self.results[index].kind);
        if let Some(action) = keys::item_action(command, kind) {
            self.run_item_action(action, index, window, cx);
        }
    }

    fn run_item_action(&mut self, action: ItemAction, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.closing {
            return;
        }
        let Some(item) = self.results.get(index) else {
            return;
        };
        let id = item.id.clone();
        if action == ItemAction::Edit {
            probe::emit("quick-search-action", &[("action", &"edit"), ("result", &"manager")]);
            self.close_then_dispatch("edit", window, cx, move |cx| {
                app::show_manager_request(ManagerRequest { edit_id: Some(id), prefill_key: None }, cx);
            });
            return;
        }
        let Some(service) = self.service(cx) else {
            return;
        };
        self.busy = true;
        self.error = None;
        self.notice = None;
        self.selected = Some(index);
        cx.notify();
        let job = Job { action, id };
        let name = job.name();
        let receiver = actions::spawn(job, Instant::now(), service, app::paste_ports(cx));
        let view = cx.entity().downgrade();
        let handle = window.window_handle();
        cx.spawn(async move |_, cx| {
            while let Ok(event) = receiver.recv().await {
                match event {
                    JobEvent::CloseWindow => cx.update(|cx| {
                        let _ = handle.update(cx, |_, window, cx| {
                            if let Some(view) = view.upgrade() {
                                view.update(cx, |this, cx| this.close("paste", window, cx));
                            }
                        });
                    }),
                    JobEvent::Done { result, elapsed } => {
                        cx.update(|cx| finish_job(&view, handle, name, result, elapsed, cx));
                    }
                }
            }
        })
        .detach();
    }

    fn on_job_done(&mut self, result: Result<JobOutcome, AppError>, window: &mut Window, cx: &mut Context<Self>) {
        self.busy = false;
        match result {
            Err(error) => {
                self.error = Some(error);
            }
            Ok(JobOutcome::Copied(copied)) => {
                self.set_usage(copied.usage_count);
                let notices = actions::copy_notices(&copied);
                if notices.is_empty() {
                    self.close("action", window, cx);
                } else {
                    probe::emit("quick-search-notice", &[("count", &notices.len())]);
                    self.notice = Some(notices.join(" "));
                    self.close_later(window, cx);
                }
            }
            Ok(JobOutcome::Exported { path, counted }) => {
                if counted && let Some(item) = self.selected.and_then(|i| self.results.get_mut(i)) {
                    item.usage_count += 1;
                }
                probe::emit("quick-search-notice", &[("count", &1)]);
                self.notice = Some(actions::export_notice(&path));
            }
            Ok(JobOutcome::Opened) => self.close("action", window, cx),
        }
        cx.notify();
    }

    fn set_usage(&mut self, usage_count: i64) {
        if let Some(item) = self.selected.and_then(|i| self.results.get_mut(i)) {
            item.usage_count = usage_count;
        }
    }

    /// Ctrl+N：以规范化后的查询词为 Key 新建文本片段（FR-SCH-04，不丢弃用户输入）。
    fn create_from_query(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.query.trim().to_string();
        if raw.is_empty() || self.closing {
            return;
        }
        let Some(service) = self.service(cx) else {
            return;
        };
        match service.prepare_new(&raw) {
            Ok(prepared) => {
                probe::emit("quick-search-action", &[("action", &"new"), ("result", &"manager")]);
                self.close_then_dispatch("new", window, cx, move |cx| {
                    app::show_manager_request(
                        ManagerRequest { edit_id: None, prefill_key: Some(prepared.normalized_key) },
                        cx,
                    );
                });
            }
            Err(error) => {
                probe::emit("quick-search-action", &[("action", &"new"), ("result", &"error"), ("code", &error.code)]);
                self.error = Some(error);
                cx.notify();
            }
        }
    }

    fn close(&mut self, by: &str, window: &mut Window, _cx: &mut Context<Self>) {
        if self.closing {
            return;
        }
        self.closing = true;
        probe::emit("quick-search-closed", &[("by", &by)]);
        window.remove_window();
    }

    fn close_later(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(NOTICE_CLOSE_DELAY).await;
            let _ = this.update_in(cx, |this, window, cx| this.close("notice", window, cx));
        })
        .detach();
    }

    /// 关闭检索窗口后在应用层执行（跳转管理窗口）。
    fn close_then_dispatch(
        &mut self,
        by: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut App) + 'static,
    ) {
        self.close(by, window, cx);
        cx.defer(then);
    }

    fn report_first_frame(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.first_frame_reported {
            return;
        }
        self.first_frame_reported = true;
        probe::emit("quick-search-palette", &[("palette", &theme::current_palette(cx).name())]);
        cx.on_next_frame(window, |_, _, cx| report_latency("quick-search-frame", cx));
    }

    // ------------------------------------------------------------------ 渲染

    fn render_input_row(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = active_tokens(cx);
        let field = style::input_fill(
            Input::new(&self.input)
                .large()
                .appearance(false)
                .aria_label("检索文本片段")
                .prefix(style::icon(IconName::Search, 16., cx).text_color(t.fg_secondary.hsla())),
            cx,
        );
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_3()
            .h(px(54.))
            .px(px(14.))
            .border_b_1()
            .border_color(t.border.hsla())
            .child(div().flex_1().min_w_0().child(style::focus_ring(field, true, radius::PILL, cx)))
            .child(style::kbd("Esc", cx))
    }

    fn render_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let t = active_tokens(cx);
        let banner = |icon: IconName, color, bg, text: String| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap_2()
                .px(px(18.))
                .py_2()
                .border_b_1()
                .border_color(t.border.hsla())
                .bg(bg)
                .text_size(px(12.5))
                .text_color(color)
                .child(style::icon(icon, 16., cx).text_color(color))
                .child(div().min_w_0().truncate().child(text))
                .into_any_element()
        };
        if let Some(error) = self.unavailable.as_ref().or(self.error.as_ref()) {
            // core 的错误信息是固定文案（失败对象 + 原因 + 下一步），不含用户数据。
            return Some(banner(IconName::CircleAlert, t.danger.hsla(), t.surface.hsla(), error.message.clone()));
        }
        self.notice
            .as_ref()
            .map(|notice| banner(IconName::Info, t.fg.hsla(), t.selected_bg.hsla(), notice.clone()))
    }

    fn render_results(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = active_tokens(cx);
        if self.results.is_empty() {
            return self.render_empty(cx);
        }
        let pinned = self.results.iter().filter(|r| r.pinned).count();
        let (pinned_heading, ordinary_heading) = row::group_headings(pinned, self.results.len() - pinned);
        let heading = |text: String| {
            div()
                .px_3()
                .pt_2()
                .pb_1()
                .text_size(px(11.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(t.fg_muted.hsla())
                .child(text)
                .into_any_element()
        };
        let mut children: Vec<AnyElement> = Vec::with_capacity(self.results.len() + 2);
        let order = self.display_order();
        if let Some(text) = pinned_heading {
            children.push(heading(text));
        }
        for (position, &index) in order.iter().enumerate() {
            if position == pinned && let Some(text) = ordinary_heading.clone() {
                children.push(heading(text));
            }
            children.push(self.render_row(index, cx));
        }
        div()
            .id("quick-search-results")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .px_2()
            .py_1()
            .children(children)
            .into_any_element()
    }

    fn render_row(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let t = active_tokens(cx);
        let item = &self.results[index];
        let selected = self.selected == Some(index);
        let is_file = item.kind == "file";
        let highlight = HighlightStyle {
            background_color: Some(t.highlight.hsla()),
            ..Default::default()
        };
        let marked = |text: &str| {
            let styled = StyledText::new(SharedString::from(text.to_string()));
            match row::highlight_range(text, &self.query) {
                Some(range) => styled.with_highlights([(range, highlight)]),
                None => styled,
            }
        };
        // 左侧类型图标（淡色圆形底）：文件按扩展名类别着色；固定的文本片段显示星标。
        let (icon, icon_color) = if is_file {
            let category = row::file_category(item.file_ext.as_deref());
            (category.icon(), category.color(t).hsla())
        } else if item.pinned {
            (IconName::StarFill, t.accent.hsla())
        } else {
            (row::language_icon(&item.language), t.accent.hsla())
        };
        let mark = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(32.))
            .rounded(px(radius::PILL))
            .bg(t.icon_bg.hsla())
            .child(style::icon(icon, 16., cx).text_color(icon_color));
        let separator = || div().text_color(t.fg_muted.hsla()).child("·");
        let mut subline = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .min_w_0()
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_family(font::MONO)
                    .text_size(px(11.5))
                    .text_color(t.fg_secondary.hsla())
                    .child(marked(&item.key)),
            );
        if let Some(group) = &item.group_name {
            subline = subline.child(separator()).child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(11.5))
                    .text_color(t.fg_secondary.hsla())
                    .child(group.clone()),
            );
        }
        subline = subline.child(separator()).child(
            div()
                .flex_none()
                .text_size(px(11.))
                .text_color(t.fg_muted.hsla())
                .child(format!("{} 次", item.usage_count)),
        );
        let text_block = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap_1()
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(14.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(t.fg.hsla())
                    .child(marked(&item.title)),
            )
            .child(subline);
        let pill = |border, color| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(3.))
                .px(px(7.))
                .border_1()
                .border_color(border)
                .rounded(px(radius::PILL))
                .text_color(color)
        };
        let mut badges = div().flex().flex_none().items_center().gap(px(6.));
        if is_file && item.pinned {
            badges = badges.child(style::icon(IconName::StarFill, 12., cx));
        }
        if item.sensitive {
            badges = badges.child(
                pill(t.danger.hsla(), t.danger.hsla())
                    .text_size(px(11.))
                    .child(style::icon(IconName::Lock, 12., cx).text_color(t.danger.hsla()))
                    .child("敏感"),
            );
        }
        if let Some(badge) = row::type_badge(&item.kind, &item.language, item.file_ext.as_deref()) {
            let (border, color) = if is_file {
                (t.border_strong.hsla(), t.fg_secondary.hsla())
            } else {
                (t.button_secondary_border.hsla(), t.accent.hsla())
            };
            badges = badges.child(
                pill(border, color)
                    .font_family(font::MONO)
                    .text_size(px(10.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(badge),
            );
        }
        let entity = cx.entity();
        let right_click = entity.clone();
        let mut element = div()
            .id(("quick-search-row", index))
            .flex()
            .items_center()
            .gap_3()
            .mx_1()
            .my(px(2.))
            .px_3()
            .py_2()
            .rounded(px(radius::ROW))
            .border_1()
            .border_color(if selected { t.selected_border.hsla() } else { gpui_kit::transparent_black() })
            .when_selected(selected, t.selected_bg.hsla())
            .cursor_pointer()
            .child(mark)
            .child(text_block)
            .child(badges)
            // 单击：选中并执行 Enter 的动作（Tauri 版 `onSelect`）；右键：在管理窗口编辑。
            .on_click(move |_, window, cx| {
                entity.update(cx, |this, cx| {
                    this.selected = Some(index);
                    this.run_command(KeyCommand::Primary, Some(index), window, cx);
                });
            })
            .on_mouse_down(MouseButton::Right, move |_, window, cx| {
                right_click.update(cx, |this, cx| {
                    this.selected = Some(index);
                    this.run_item_action(ItemAction::Edit, index, window, cx);
                });
            });
        if index < 9 {
            element = element.child(style::kbd(format!("Ctrl+{}", index + 1), cx));
        }
        element.into_any_element()
    }

    fn render_empty(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = active_tokens(cx);
        let mut empty = div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_3()
            .px_4();
        if self.unavailable.is_some() || self.loading {
            return empty.into_any_element();
        }
        empty = empty.child(
            div()
                .text_size(px(12.5))
                .text_color(t.fg_muted.hsla())
                .child(row::empty_text(&self.query)),
        );
        if !self.query.is_empty() {
            let entity = cx.entity();
            empty = empty.child(
                style::button("quick-search-create", ButtonTier::Primary, cx)
                    .small()
                    .label("以该查询词为 Key 新建片段  Ctrl+N")
                    .on_click(move |_, window, cx| {
                        entity.update(cx, |this, cx| this.create_from_query(window, cx));
                    }),
            );
        }
        empty.into_any_element()
    }

    fn render_footer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = active_tokens(cx);
        let kind = self
            .selected
            .and_then(|i| self.results.get(i))
            .map_or(ItemKind::Text, |item| ItemKind::of(&item.kind));
        let entity = cx.entity();
        let status = if self.unavailable.is_some() {
            String::new()
        } else {
            format!(" · {}", row::status_text(self.loading, self.results.len(), self.total))
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .gap_3()
            .px(px(18.))
            .py(px(9.))
            .border_t_1()
            .border_color(t.border.hsla())
            .bg(t.footer.hsla())
            .text_size(px(12.))
            .text_color(t.fg_secondary.hsla())
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .child(div().font_weight(FontWeight::SEMIBOLD).text_color(t.fg.hsla()).child("Searchis"))
                            .child(status),
                    )
                    .child(
                        style::icon_button("quick-search-manager", IconName::LayoutGrid, "打开管理界面", cx).on_click(
                            move |_, window, cx| {
                                entity.update(cx, |this, cx| {
                                    this.close_then_dispatch("manager", window, cx, |cx| {
                                        app::dispatch(AppCommand::ShowManager, cx);
                                    });
                                });
                            },
                        ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_end()
                    .gap_x_3()
                    .gap_y_1()
                    .children(keys::footer_hints(kind).iter().map(|(label, key)| {
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(*label)
                            .child(style::kbd(*key, cx))
                    })),
            )
    }
}

/// 唤起延迟探针：从切换命令到达 UI 线程到首帧 / 获得键盘焦点。
fn report_latency(event: &str, cx: &App) {
    let shell = cx.global::<Shell>();
    if let Some(at) = shell.toggle_requested_at {
        let ms = at.elapsed().as_secs_f64() * 1000.0;
        probe::emit(event, &[("open", &shell.quick_search_opens), ("ms", &format!("{ms:.1}"))]);
    }
}

/// 选中行底色（无选中时不设底色，透出表面）。
trait WhenSelected {
    fn when_selected(self, selected: bool, color: gpui_kit::Hsla) -> Self;
}

impl<E: Styled> WhenSelected for E {
    fn when_selected(self, selected: bool, color: gpui_kit::Hsla) -> Self {
        if selected { self.bg(color) } else { self }
    }
}

/// 全局按键拦截：只处理本检索窗口获得焦点时的按键。
fn intercept(
    view: &WeakEntity<QuickSearchWindow>,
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

/// 后台动作完成：窗口仍在时更新视图；窗口已因自动粘贴关闭时，失败与退化信息留到下次打开检索窗口显示。
fn finish_job(
    view: &WeakEntity<QuickSearchWindow>,
    handle: AnyWindowHandle,
    name: &str,
    result: Result<JobOutcome, AppError>,
    elapsed: Duration,
    cx: &mut App,
) {
    let ms = format!("{:.1}", elapsed.as_secs_f64() * 1000.0);
    match &result {
        Ok(JobOutcome::Copied(copied)) => {
            let code = copied.injection_error.as_ref().map_or("", |e| e.code);
            probe::emit(
                "quick-search-action",
                &[("action", &name), ("result", &copied.action), ("usage", &copied.usage_count), ("code", &code), ("ms", &ms)],
            );
        }
        Ok(JobOutcome::Exported { counted, .. }) => {
            probe::emit("quick-search-action", &[("action", &name), ("result", &"exported"), ("counted", counted), ("ms", &ms)]);
        }
        Ok(JobOutcome::Opened) => {
            probe::emit("quick-search-action", &[("action", &name), ("result", &"opened"), ("ms", &ms)]);
        }
        Err(error) => {
            probe::emit("quick-search-action", &[("action", &name), ("result", &"error"), ("code", &error.code), ("ms", &ms)]);
        }
    }
    let logger = Arc::clone(&cx.global::<Shell>().core.logger);
    match &result {
        Err(error) => logger.failure(name, error),
        Ok(JobOutcome::Copied(copied)) => match &copied.injection_error {
            Some(error) => logger.failure(name, error),
            None => logger.record(name, "OK"),
        },
        Ok(_) => logger.record(name, "OK"),
    }
    let shown = view.upgrade().is_some_and(|view| {
        handle
            .update(cx, |_, window, cx| {
                view.update(cx, |this, cx| {
                    if this.closing {
                        return false;
                    }
                    this.on_job_done(result.clone(), window, cx);
                    true
                })
            })
            .unwrap_or(false)
    });
    if shown {
        return;
    }
    // 窗口已关闭（自动粘贴先销毁了窗口）：注入失败或计数失败留到下次唤起时提示。
    let deferred = match result {
        Err(error) => Some(error),
        Ok(JobOutcome::Copied(copied)) if copied.action == "degraded" => copied.injection_error,
        Ok(_) => None,
    };
    if let Some(error) = deferred {
        cx.global_mut::<Shell>().set_quick_search_notice(error);
    }
}

impl Render for QuickSearchWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.report_first_frame(window, cx);
        let t = active_tokens(cx);
        let surface = style::window_shadow(div(), cx)
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .rounded(px(radius::WINDOW))
            .bg(t.surface.hsla())
            .border_1()
            .border_color(t.border.hsla())
            .overflow_hidden()
            .child(self.render_input_row(cx))
            .children(self.render_banner(cx))
            .child(self.render_results(cx))
            .child(self.render_footer(cx))
            // 颗粒层叠在最上层但不参与命中测试（与 Tauri 版 `::after` + `pointer-events: none` 一致）；
            // 内缩 8px 使平铺纹理落在 26px 圆角之内。
            .child(style::grain_layer(window, cx, px(8.)));
        div()
            .id("quick-search-root")
            .key_context("QuickSearch")
            .size_full()
            .p(px(SHADOW_GUTTER))
            .font_family(theme::font::BODY)
            .text_color(t.fg.hsla())
            .child(surface)
    }
}

/// 打开检索窗口并聚焦输入框（不预填、不清空：新窗口的输入框从空开始，首字符直接进入输入框）。
pub fn open(error: Option<AppError>, cx: &mut App) -> gpui_kit::Result<AnyWindowHandle> {
    let options = WindowOptions {
        titlebar: None,
        window_bounds: Some(WindowBounds::Windowed(gpui_kit::Bounds {
            origin: point(px(0.), px(0.)),
            size: size(px(WINDOW_WIDTH), px(WINDOW_HEIGHT)),
        })),
        app_id: Some(searchis_core::paths::APP_IDENTIFIER.into()),
        // 透明背景只用于显示 26px 圆角与阴影；内容表面不透明，不使用任何模糊效果。
        window_background: WindowBackgroundAppearance::Transparent,
        is_resizable: false,
        is_minimizable: false,
        kind: WindowKind::LayerShell(LayerShellOptions {
            namespace: NAMESPACE.into(),
            layer: Layer::Overlay,
            keyboard_interactivity: KeyboardInteractivity::Exclusive,
            ..Default::default()
        }),
        ..Default::default()
    };
    let (handle, _) = gpui_kit::open_window(options, cx, |window, cx| {
        theme::sync_system_appearance(window, cx);
        let view = cx.new(|cx| QuickSearchWindow::new(error, window, cx));
        let focus = view.read(cx).input.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        view
    })?;
    probe::emit("quick-search-opened", &[]);
    Ok(handle)
}
