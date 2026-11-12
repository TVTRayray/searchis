//! 管理窗口（占位）：普通 xdg-toplevel，`app_id = io.searchis.desktop`。
//! 三栏空壳 + 左栏底部三按钮（速查占位、主题切换、设置占位）；数据库打不开时显示错误页。
//! 三栏内容由 manager-window（G5a）、snippet-editing（G5b）、settings-onboarding（G6）实现。

use gpui_kit::assets::IconName;
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Context, Entity, FocusHandle, IntoElement, ParentElement, Render,
    Size, Styled, Subscription, TitlebarOptions, Window, WindowBackgroundAppearance, WindowBounds,
    WindowOptions, div, px, size,
};
use searchis_core::error::AppError;
use searchis_core::model::ManagerRequest;

use crate::app;
use crate::command::SettingsSection;
use crate::probe;
use crate::style;
use crate::theme::{self, active_tokens};

const SIDEBAR_WIDTH: f32 = 248.0;
const LIST_WIDTH: f32 = 340.0;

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
    /// 快捷键速查。
    Shortcuts,
}

impl ManagerRoute {
    pub fn name(self) -> &'static str {
        match self {
            ManagerRoute::Library => "library",
            ManagerRoute::NewSnippet => "new-snippet",
            ManagerRoute::Settings(SettingsSection::About) => "settings-about",
            ManagerRoute::Settings(_) => "settings",
            ManagerRoute::Shortcuts => "shortcuts",
        }
    }
}

pub struct ManagerWindow {
    focus: FocusHandle,
    first_frame_reported: bool,
    route: ManagerRoute,
    /// 检索窗口带来的请求（Ctrl+E 编辑目标 / Ctrl+N 预填 Key），由 G5 的列表与表单消费。
    request: Option<ManagerRequest>,
    error: Option<AppError>,
    _subscriptions: Vec<Subscription>,
}

impl ManagerWindow {
    fn new(route: ManagerRoute, error: Option<AppError>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let subscriptions = vec![
            cx.observe_window_appearance(window, |_, window, cx| {
                theme::sync_system_appearance(window, cx);
            }),
        ];
        window.on_window_should_close(cx, |_, _| {
            // 只销毁窗口，进程常驻（QuitMode::Explicit）。
            probe::emit("manager-closed", &[]);
            true
        });
        match &error {
            Some(error) => probe::emit("manager-error-page", &[("code", &error.code)]),
            None => probe::emit("manager-route", &[("route", &route.name())]),
        }
        Self {
            focus: cx.focus_handle(),
            first_frame_reported: false,
            route,
            request: None,
            error,
            _subscriptions: subscriptions,
        }
    }

    pub fn navigate(&mut self, route: ManagerRoute, cx: &mut Context<Self>) {
        self.route = route;
        probe::emit("manager-route", &[("route", &route.name())]);
        cx.notify();
    }

    /// 检索窗口跳转：Ctrl+E 编辑条目（片段库并选中）或 Ctrl+N 以规范化 Key 新建文本片段。
    pub fn apply_request(&mut self, request: ManagerRequest, cx: &mut Context<Self>) {
        let (route, kind) = match (&request.edit_id, &request.prefill_key) {
            (Some(_), _) => (ManagerRoute::Library, "edit"),
            (None, _) => (ManagerRoute::NewSnippet, "new-snippet"),
        };
        probe::emit(
            "manager-request",
            &[("kind", &kind), ("prefill", &request.prefill_key.is_some())],
        );
        self.request = Some(request);
        self.navigate(route, cx);
    }

    /// 尚未处理的检索窗口请求（G5 读取后清空）。
    pub fn pending_request(&self) -> Option<&ManagerRequest> {
        self.request.as_ref()
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = active_tokens(cx);
        let entity = cx.entity();
        let shortcuts = entity.clone();
        let settings = entity;
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(SIDEBAR_WIDTH))
            .h_full()
            .bg(t.sidebar.hsla())
            .border_r_1()
            .border_color(t.border.hsla())
            .child(div().px_5().pt_5().pb_3().child(style::heading("Searchis", 22., cx)))
            .child(div().flex_1())
            // 左栏底部三按钮（原顶部按钮栏）：快捷键速查、主题切换、设置。
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .px_3()
                    .py_3()
                    .border_t_1()
                    .border_color(t.border.hsla())
                    .child(
                        style::icon_button("manager-shortcuts", IconName::Keyboard, "快捷键速查", cx)
                            .on_click(move |_, _, cx| {
                                shortcuts.update(cx, |view, cx| view.navigate(ManagerRoute::Shortcuts, cx));
                            }),
                    )
                    .child(
                        style::icon_button("manager-theme", IconName::SunMoon, "切换主题", cx)
                            .on_click(|_, _, cx| app::toggle_theme(cx)),
                    )
                    .child(
                        style::icon_button("manager-settings", IconName::Settings, "设置", cx)
                            .on_click(move |_, _, cx| {
                                settings.update(cx, |view, cx| {
                                    view.navigate(ManagerRoute::Settings(SettingsSection::Shortcuts), cx)
                                });
                            }),
                    ),
            )
    }

    fn list_pane(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = active_tokens(cx);
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(LIST_WIDTH))
            .h_full()
            .bg(t.list_pane.hsla())
            .border_r_1()
            .border_color(t.border.hsla())
    }

    fn detail(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (title, hint) = match self.route {
            ManagerRoute::Library => ("片段库", "从左侧选择分组，或从中间列表选择条目。"),
            ManagerRoute::NewSnippet => ("新建文本片段", "填写 Key、标题与正文后保存。"),
            ManagerRoute::Settings(section) => (section.label(), "设置"),
            ManagerRoute::Shortcuts => ("快捷键速查", "全部可用快捷键。"),
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .h_full()
            .gap_2()
            .p_8()
            .child(style::heading(title, 28., cx))
            .child(style::muted_text(hint, cx))
    }

    fn error_page(&self, error: &AppError, cx: &mut Context<Self>) -> impl IntoElement {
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

impl Render for ManagerWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.first_frame_reported {
            self.first_frame_reported = true;
            probe::emit("manager-frame", &[("palette", &theme::current_palette(cx).name())]);
        }
        let tokens = active_tokens(cx);
        let content = match self.error.clone() {
            Some(error) => self.error_page(&error, cx).into_any_element(),
            None => div()
                .flex()
                .size_full()
                .child(self.sidebar(cx))
                .child(self.list_pane(cx))
                .child(self.detail(cx))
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
