//! 检索窗口（占位）：wlr-layer-shell 覆盖层（Overlay、独占键盘、无锚点居中），
//! 每次唤起新建、关闭即销毁；Esc 关闭。结果列表与复制粘贴由 quick-search（G4）实现。

use gpui_kit::component::input::{Input, InputState};
use gpui_kit::assets::IconName;
use gpui_kit::component::Sizable;
use gpui_kit::layer_shell::{KeyboardInteractivity, Layer, LayerShellOptions};
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Context, Entity, Focusable, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Render, Styled, Subscription, Window,
    WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions, div, point, px, size,
};
use searchis_core::error::AppError;

use crate::app::Shell;
use crate::probe;
use crate::style;
use crate::theme::{self, active_tokens, radius};

/// 与 Tauri 版 `search` 窗口相同的外框尺寸（含阴影留白）。
const WINDOW_WIDTH: f32 = 830.0;
const WINDOW_HEIGHT: f32 = 550.0;
/// 阴影留白：内容表面四周透明区域。
const SHADOW_GUTTER: f32 = 24.0;
pub const NAMESPACE: &str = "searchis-quick-search";

pub fn init(_cx: &mut App) {}

pub struct QuickSearchWindow {
    input: Entity<InputState>,
    error: Option<AppError>,
    first_frame_reported: bool,
    _subscriptions: Vec<Subscription>,
}

impl QuickSearchWindow {
    fn new(error: Option<AppError>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("搜索片段或文件模板…"));
        let subscriptions = vec![cx.observe_window_appearance(window, |_, window, cx| {
            theme::sync_system_appearance(window, cx);
        })];
        if let Some(error) = &error {
            probe::emit("quick-search-error", &[("code", &error.code)]);
        }
        Self {
            input,
            error,
            first_frame_reported: false,
            _subscriptions: subscriptions,
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, _: &mut Context<Self>) {
        // 输入法组合态中的 Esc 由输入法自己消费，不会到达这里。
        if event.keystroke.key == "escape" {
            probe::emit("quick-search-closed", &[("by", &"escape")]);
            window.remove_window();
        }
    }

    fn report_first_frame(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.first_frame_reported {
            return;
        }
        self.first_frame_reported = true;
        probe::emit("quick-search-palette", &[("palette", &theme::current_palette(cx).name())]);
        cx.on_next_frame(window, |_, _, cx| {
            let shell = cx.global::<Shell>();
            let opens = shell.quick_search_opens;
            if let Some(at) = shell.toggle_requested_at {
                let ms = at.elapsed().as_secs_f64() * 1000.0;
                probe::emit(
                    "quick-search-frame",
                    &[("open", &opens), ("ms", &format!("{ms:.1}"))],
                );
            }
        });
    }
}

impl Render for QuickSearchWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.report_first_frame(window, cx);
        let t = active_tokens(cx);
        let status = match &self.error {
            Some(error) => div()
                .flex()
                .items_center()
                .gap_2()
                .text_color(t.danger.hsla())
                .child(style::icon(IconName::TriangleAlert, 16., cx).text_color(t.danger.hsla()))
                .child(format!("{}（{}）", error.message, error.code))
                .into_any_element(),
            None => style::muted_text("输入关键词开始检索", cx).into_any_element(),
        };
        let surface = style::window_shadow(div(), cx)
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .rounded(px(radius::WINDOW))
            .bg(t.canvas.hsla())
            .border_1()
            .border_color(t.border.hsla())
            .overflow_hidden()
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .p_5()
                    .child(style::input_fill(
                        Input::new(&self.input).large().appearance(false),
                        cx,
                    ))
                    .child(status),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .px_5()
                    .py_2()
                    .bg(t.footer.hsla())
                    .border_t_1()
                    .border_color(t.border.hsla())
                    .child(style::muted_text("Esc 关闭", cx)),
            )
            // 颗粒层叠在最上层但不参与命中测试（与 Tauri 版 `::after` + `pointer-events: none` 一致）；
            // 内缩 8px 使平铺纹理落在 26px 圆角之内。
            .child(style::grain_layer(window, cx, px(8.)));
        div()
            .id("quick-search-root")
            .key_context("QuickSearch")
            .on_key_down(cx.listener(Self::on_key_down))
            .size_full()
            .p(px(SHADOW_GUTTER))
            .font_family(theme::font::BODY)
            .text_color(t.fg.hsla())
            .child(surface)
    }
}

/// 打开检索窗口并聚焦输入框。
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
