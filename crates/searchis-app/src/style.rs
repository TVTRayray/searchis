//! 通用样式组件：纸张颗粒层、焦点光环、按钮层级、图标、标题。后续 slice 复用这些构件，
//! 不再各自拼颜色。所有颜色都经当前主题的 [`ThemeTokens`] 取得。

use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonVariants};
use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, Sizable};
use gpui_kit::{
    AnyElement, App, ElementId, FocusHandle, FontStyle, FontWeight, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Pixels, SharedString, Styled, Window, div, img, px,
};

use crate::assets::{GRAIN_PATH, GRAIN_TILE_PX};
use crate::theme::{ThemeTokens, active_tokens, font, radius};

/// 纸张颗粒层：平铺纹理，按 `grain_opacity` 绘制。与 Tauri 版 `::after` 一致叠在内容之上，
/// 但没有任何事件监听与 hitbox，不参与命中测试（等价 `pointer-events: none`）。
/// `inset` 用于圆角表面：内缩后平铺纹理不会越出圆角。
pub fn grain_layer(window: &Window, cx: &App, inset: Pixels) -> impl IntoElement {
    let tokens = active_tokens(cx);
    let viewport = window.viewport_size();
    let cols = (f32::from(viewport.width) / GRAIN_TILE_PX).ceil().max(1.0) as usize;
    let rows = (f32::from(viewport.height) / GRAIN_TILE_PX).ceil().max(1.0) as usize;
    let tile = px(GRAIN_TILE_PX);
    div()
        .absolute()
        .top(inset)
        .left(inset)
        .right(inset)
        .bottom(inset)
        .overflow_hidden()
        .opacity(tokens.grain_opacity)
        .children((0..rows * cols).map(move |i| {
            img(GRAIN_PATH)
                .absolute()
                .left(tile * (i % cols) as f32)
                .top(tile * (i / cols) as f32)
                .size(tile)
        }))
}

/// 焦点光环：2px 强调色光环，与控件之间留 2px 偏移。`focused` 为 false 时只保留同尺寸透明占位，
/// 避免获得焦点时布局跳动。
pub fn focus_ring(child: impl IntoElement, focused: bool, corner: f32, cx: &App) -> impl IntoElement {
    let tokens = active_tokens(cx);
    let ring = if focused {
        tokens.focus_ring.hsla()
    } else {
        gpui_kit::transparent_black()
    };
    div()
        .p(px(2.))
        .border_2()
        .border_color(ring)
        .rounded(px(corner + 4.))
        .child(child)
}

/// 填充式输入框底（无边框、胶囊形）。焦点光环由 [`focus_ring`] 或 gpui-kit 输入框自身提供。
pub fn input_fill<E: Styled>(element: E, cx: &App) -> E {
    let tokens = active_tokens(cx);
    element
        .bg(tokens.input.hsla())
        .border_0()
        .rounded(px(radius::PILL))
}

/// 按钮层级：每个界面最多一个主按钮。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonTier {
    /// 实心主按钮。
    Primary,
    /// 描边次要按钮。
    Secondary,
    /// 无底色的图标/文字按钮（工具栏、左栏底部）。
    Quiet,
}

/// 胶囊形按钮，颜色取自 token。
pub fn button(id: impl Into<ElementId>, tier: ButtonTier, cx: &App) -> Button {
    let t = active_tokens(cx);
    let base = Button::new(id).rounded(px(radius::PILL));
    match tier {
        ButtonTier::Primary => base.with_variant(gpui_kit::component::button::ButtonVariant::Custom(
            ButtonCustomVariant::new(cx)
                .color(t.button_primary_bg.hsla())
                .foreground(t.button_primary_fg.hsla())
                .hover(t.button_primary_hover.hsla())
                .active(t.button_primary_hover.hsla()),
        )),
        ButtonTier::Secondary => base
            .with_variant(gpui_kit::component::button::ButtonVariant::Custom(
                ButtonCustomVariant::new(cx)
                    .foreground(t.accent.hsla())
                    .hover(t.selected_bg.hsla())
                    .active(t.selected_bg.hsla()),
            ))
            .border_1()
            .border_color(t.button_secondary_border.hsla()),
        ButtonTier::Quiet => base.with_variant(gpui_kit::component::button::ButtonVariant::Custom(
            ButtonCustomVariant::new(cx)
                .foreground(t.fg_secondary.hsla())
                .hover(t.selected_bg.hsla())
                .active(t.selected_bg.hsla()),
        )),
    }
}

/// 图标按钮（左栏底部、工具栏）：安静层级，带提示文字（也作为无障碍名称）。
pub fn icon_button(
    id: impl Into<ElementId>,
    icon: IconName,
    tooltip: impl Into<SharedString>,
    cx: &App,
) -> Button {
    button(id, ButtonTier::Quiet, cx)
        .icon(Icon::new(icon))
        .small()
        .tooltip(tooltip)
}

/// lucide 图标（描边 1.5 已在资源加载时统一），强调色。
pub fn icon(name: IconName, size: f32, cx: &App) -> Icon {
    Icon::new(name)
        .size(px(size))
        .text_color(active_tokens(cx).accent.hsla())
}

/// 标题文字：Playfair Display，只用于 18px 及以上；中文不斜体（不设置 italic）。
pub fn heading(text: impl Into<SharedString>, size: f32, cx: &App) -> impl IntoElement {
    debug_assert!(size >= font::HEADING_MIN_PX, "heading font below 18px");
    let size = size.max(font::HEADING_MIN_PX);
    div()
        .font_family(font::HEADING)
        .font_weight(FontWeight::MEDIUM)
        .italic_if(false)
        .text_size(px(size))
        .text_color(active_tokens(cx).fg.hsla())
        .child(text.into())
}

/// 次级说明文字（muted）。
pub fn muted_text(text: impl Into<SharedString>, cx: &App) -> impl IntoElement {
    div()
        .text_sm()
        .text_color(active_tokens(cx).fg_muted.hsla())
        .child(text.into())
}

/// 窗口根：画布底色 + 正文字体 + 内容 + 颗粒层（颗粒层不拦截输入）。
/// Tab / Shift+Tab 在可聚焦控件间移动焦点（gpui 不提供默认绑定；子控件已消费的 Tab 不会到达这里）。
/// `focus` 是窗口自身的焦点（非 Tab 停靠点）：没有任何控件获得焦点时，按键只派发到焦点所在
/// 节点，因此窗口打开时应聚焦它，Tab 才能进入窗口内控件。
pub fn window_root(
    tokens: &ThemeTokens,
    focus: &FocusHandle,
    window: &Window,
    cx: &App,
    content: impl IntoElement,
) -> impl IntoElement {
    div()
        .id("searchis-window-root")
        .track_focus(focus)
        .relative()
        .size_full()
        .bg(tokens.canvas.hsla())
        .text_color(tokens.fg.hsla())
        .font_family(font::BODY)
        .on_key_down(|event: &KeyDownEvent, window, cx| {
            let keys = &event.keystroke;
            if keys.key != "tab" || keys.modifiers.control || keys.modifiers.alt || keys.modifiers.platform {
                return;
            }
            if keys.modifiers.shift {
                window.focus_prev(cx);
            } else {
                window.focus_next(cx);
            }
            cx.stop_propagation();
        })
        .child(div().size_full().child(content))
        .child(grain_layer(window, cx, px(0.)))
}

trait ItalicIf {
    fn italic_if(self, on: bool) -> Self;
}

impl<E: Styled> ItalicIf for E {
    fn italic_if(mut self, on: bool) -> Self {
        self.text_style().font_style = Some(if on { FontStyle::Italic } else { FontStyle::Normal });
        self
    }
}

/// 窗口 / 浮层阴影：gpui 预设的柔和大扩散阴影（`shadow_lg`，向外不超过 22px，落在检索窗口
/// 24px 透明留白内），颜色统一换成当前主题的 `shadow` token。
pub fn window_shadow<E: Styled>(element: E, cx: &App) -> E {
    let color = active_tokens(cx).shadow.hsla();
    let mut element = element.shadow_lg();
    if let Some(layers) = element.style().box_shadow.as_mut() {
        for layer in layers {
            layer.color = color;
        }
    }
    element
}

/// 把任意元素装进卡片表面（18px 圆角、surface 底、细边框）。
pub fn card(cx: &App, child: impl IntoElement) -> AnyElement {
    let t = active_tokens(cx);
    div()
        .bg(t.surface.hsla())
        .border_1()
        .border_color(t.border.hsla())
        .rounded(px(radius::CARD))
        .child(child)
        .into_any_element()
}

/// 按键提示胶囊（Tauri 版 `.raycast-kbd`）：等宽 11px、输入框底色、强边框。
pub fn kbd(text: impl Into<SharedString>, cx: &App) -> impl IntoElement {
    let t = active_tokens(cx);
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .min_w(px(18.))
        .h(px(20.))
        .px(px(7.))
        .font_family(font::MONO)
        .text_size(px(11.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(t.fg_secondary.hsla())
        .bg(t.input.hsla())
        .border_1()
        .border_color(t.border_strong.hsla())
        .rounded(px(radius::PILL))
        .child(text.into())
}
