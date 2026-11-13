//! 首次使用向导（System Spec `settings-backup` 之外的 PRD FR-ONB-01～03，v0.5）：6 步——产品说明、
//! 全局快捷键、Arch Linux / KDE / Wayland 环境检查（平台层实测值，含 fake_input 授权与托盘可用性）、
//! 创建首条片段、检索演练、完成。只有完成第 6 步或点击“跳过向导”才写入完成状态；每次换步都把
//! 步骤写入 `onboardingCompletedAt = "step:N"`，异常退出后回到上次步骤（core 约定）。
//!
//! 隐私：探针只记录步骤号、结果码与布尔值，不含 Key、标题或正文。

use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::component::Disableable as _;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::input::{Editor, EditorState, Input, InputEvent, InputState};
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, EntityInputHandler as _, FocusHandle, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement, Render, Role, StatefulInteractiveElement as _, Styled,
    Subscription, WeakEntity, Window, div, px,
};
use searchis_core::error::AppError;
use searchis_core::model::CreateSnippetInput;
use searchis_core::service::SnippetService;
use searchis_platform::capability::Capabilities;

use super::editor::snippet_editor;
use super::settings::apply_global_shortcut;
use super::settings_text::{self as text, ONBOARDING_STEPS, OnboardingState};
use super::ManagerWindow;
use crate::app::Shell;
use crate::probe;
use crate::style::{self, ButtonTier};
use crate::theme::{active_tokens, font, radius};

/// 向导所在步骤之后的“已创建”记录：演练使用创建时的 Key 与正文。
struct Created {
    key: String,
    content: String,
}

pub(super) struct Onboarding {
    manager: WeakEntity<ManagerWindow>,
    service: Option<Arc<SnippetService>>,
    focus: FocusHandle,
    step: i32,
    shortcut: Entity<InputState>,
    shortcut_current: String,
    shortcut_error: Option<String>,
    shortcut_pending: bool,
    key: Entity<InputState>,
    title: Entity<InputState>,
    content: Entity<EditorState>,
    created: Option<Created>,
    create_error: Option<String>,
    creating: bool,
    drill: Entity<InputState>,
    drill_done: bool,
    caps: Option<Capabilities>,
    caps_loading: bool,
    finishing: bool,
    /// 下一帧把快捷键输入框恢复为已生效的值。
    resync_shortcut: bool,
    _subscriptions: Vec<Subscription>,
}

fn input(value: &str, placeholder: &'static str, window: &mut Window, cx: &mut App) -> Entity<InputState> {
    let value = value.to_owned();
    cx.new(|cx| {
        let mut state = InputState::new(window, cx).placeholder(placeholder);
        state.set_value(value, window, cx);
        state
    })
}

impl Onboarding {
    pub(super) fn new(
        manager: WeakEntity<ManagerWindow>,
        service: Option<Arc<SnippetService>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let settings = service.as_ref().and_then(|s| s.get_settings(false).ok()).map(|r| r.settings);
        let step = match settings.as_ref().map(|s| text::onboarding_state(s.onboarding_completed_at.as_deref())) {
            Some(OnboardingState::Pending { step }) => step,
            _ => 1,
        };
        let shortcut_current = settings.map(|s| s.global_shortcut).unwrap_or_else(|| "Alt+O".into());
        let shortcut = input(&shortcut_current, "例如 Alt+O", window, cx);
        let key = input(text::DEMO_KEY, "检索标识", window, cx);
        let title = input(text::DEMO_TITLE, "标题", window, cx);
        let content = cx.new(|cx| snippet_editor("plain", window, cx));
        content.update(cx, |state, cx| state.set_value(text::DEMO_CONTENT, window, cx));
        let drill = input("", "输入 Key 后按回车…", window, cx);
        let subscriptions = vec![
            cx.subscribe_in(&shortcut, window, |this, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.apply_shortcut(cx);
                } else if matches!(event, InputEvent::Change) && this.shortcut_error.take().is_some() {
                    cx.notify();
                }
            }),
            cx.subscribe_in(&drill, window, |this, _, event: &InputEvent, _, cx| match event {
                InputEvent::PressEnter { .. } => this.check_drill(cx),
                InputEvent::Change => {
                    this.drill_done = false;
                    cx.notify();
                }
                _ => {}
            }),
        ];
        let mut view = Self {
            manager,
            service,
            focus: cx.focus_handle(),
            step,
            shortcut,
            shortcut_current,
            shortcut_error: None,
            shortcut_pending: false,
            key,
            title,
            content,
            created: None,
            create_error: None,
            creating: false,
            drill,
            drill_done: false,
            caps: None,
            caps_loading: false,
            finishing: false,
            resync_shortcut: false,
            _subscriptions: subscriptions,
        };
        view.entered(window, cx);
        view
    }

    /// 输入法组合态（向导里的输入框）。
    pub(super) fn composing(&self, window: &mut Window, cx: &mut App) -> bool {
        let inputs = [&self.shortcut, &self.key, &self.title, &self.drill];
        inputs
            .iter()
            .any(|input| input.update(cx, |s, cx| s.marked_text_range(window, cx)).is_some_and(|r| !r.is_empty()))
            || self.content.update(cx, |s, cx| s.marked_text_range(window, cx)).is_some_and(|r| !r.is_empty())
    }

    /// 进入某一步：探针、第 3 步检测环境、第 5 步聚焦演练输入框。
    fn entered(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        probe::emit("onboarding-step", &[("step", &self.step)]);
        match self.step {
            2 => self.shortcut.update(cx, |s, cx| s.focus(window, cx)),
            3 => {
                // 没有输入框的步骤：焦点回到向导自身，Tab 从第一个按钮开始（上一步 → 跳过向导 → 下一步）。
                window.focus(&self.focus, cx);
                self.detect_environment(cx);
            }
            4 => self.key.update(cx, |s, cx| s.focus(window, cx)),
            5 => self.drill.update(cx, |s, cx| s.focus(window, cx)),
            _ => window.focus(&self.focus, cx),
        }
    }

    /// 平台层实测：发行版、Plasma、会话、KGlobalAccel、data-control、layer-shell、fake_input、托盘。
    fn detect_environment(&mut self, cx: &mut Context<Self>) {
        self.caps_loading = true;
        let paster = cx.global::<Shell>().paster().cloned();
        let task = cx
            .background_executor()
            .spawn(async move { searchis_platform::capability::detect(paster.as_ref()) });
        cx.spawn(async move |this, cx| {
            let caps = task.await;
            let _ = this.update(cx, |this, cx| {
                probe::emit(
                    "onboarding-env",
                    &[
                        ("distro", &caps.distribution_id.clone().unwrap_or_default()),
                        ("session", &caps.session_type.clone().unwrap_or_default()),
                        ("fake-input", &caps.fake_input),
                        ("tray", &caps.tray_watcher),
                        ("kglobalaccel", &caps.kglobalaccel),
                        ("baseline", &caps.meets_baseline()),
                    ],
                );
                this.caps = Some(caps);
                this.caps_loading = false;
                cx.notify();
            });
        })
        .detach();
    }

    // ------------------------------------------------------------------ 导航

    fn go(&mut self, step: i32, window: &mut Window, cx: &mut Context<Self>) {
        let step = step.clamp(1, ONBOARDING_STEPS);
        if step == self.step {
            return;
        }
        self.step = step;
        self.save_progress(step, cx);
        self.entered(window, cx);
        cx.notify();
    }

    /// 步骤写入设置（失败不阻塞向导，只记录结果码）。
    fn save_progress(&self, step: i32, cx: &mut Context<Self>) {
        let Some(service) = self.service.clone() else {
            return;
        };
        let task = cx.background_executor().spawn(async move {
            let current = service.get_settings(false)?;
            service.onboarding_progress(step, current.revision)
        });
        cx.spawn(async move |_, _| {
            let result = task.await;
            probe::emit(
                "onboarding-progress",
                &[("step", &step), ("result", &result.as_ref().err().map_or("ok", |e| e.code))],
            );
        })
        .detach();
    }

    fn next(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.step == 4 {
            self.create_first_snippet(window, cx);
        } else {
            self.go(self.step + 1, window, cx);
        }
    }

    fn previous(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.go(self.step - 1, window, cx);
    }

    /// 完成第 6 步或跳过：写入完成状态后进入片段库。
    fn complete(&mut self, action: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(service) = self.service.clone() else {
            return;
        };
        if self.finishing {
            return;
        }
        self.finishing = true;
        let handle = window.window_handle();
        let task = cx.background_executor().spawn(async move { service.onboarding_complete(action) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = cx.update_window(handle, |_, window, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.finishing = false;
                    probe::emit(
                        "onboarding-complete",
                        &[("action", &action), ("result", &result.as_ref().err().map_or("ok", |e| e.code))],
                    );
                    if result.is_ok()
                        && let Some(manager) = this.manager.upgrade()
                    {
                        manager.update(cx, |manager, cx| manager.finish_onboarding(window, cx));
                    }
                    cx.notify();
                });
            });
        })
        .detach();
    }

    // ------------------------------------------------------------------ 第 2 步：全局快捷键

    fn apply_shortcut(&mut self, cx: &mut Context<Self>) {
        let Some(service) = self.service.clone() else {
            return;
        };
        let new = self.shortcut.read(cx).value().trim().to_string();
        let old = self.shortcut_current.clone();
        if self.shortcut_pending || new == old {
            return;
        }
        if new.is_empty() {
            self.shortcut_error = Some("请输入快捷键，例如 Alt+O。".into());
            cx.notify();
            return;
        }
        self.shortcut_pending = true;
        self.shortcut_error = None;
        cx.notify();
        let task = {
            let (new, old) = (new.clone(), old.clone());
            cx.background_executor().spawn(async move { apply_global_shortcut(&service, &new, &old) })
        };
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.shortcut_pending = false;
                probe::emit("onboarding-shortcut", &[("result", &result.as_ref().err().map_or("ok", |e| e.code))]);
                match result {
                    Ok(_) => this.shortcut_current = new,
                    Err(error) => {
                        this.shortcut_error = Some(text::shortcut_failure_text(&error, &old));
                        this.resync_shortcut = true;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    // ------------------------------------------------------------------ 第 4 步：创建首条片段

    fn create_first_snippet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // 已创建过（返回上一步后再前进）：不重复创建。
        if self.created.is_some() {
            self.go(5, window, cx);
            return;
        }
        let Some(service) = self.service.clone() else {
            return;
        };
        if self.creating {
            return;
        }
        let key = self.key.read(cx).value().to_string();
        let content = self.content.read(cx).value().to_string();
        let input = CreateSnippetInput {
            key: key.clone(),
            title: self.title.read(cx).value().to_string(),
            content: content.clone(),
            aliases: vec![],
            tags: vec![],
            sensitive: false,
            pinned: false,
            group_id: None,
            language: None,
            request_id: uuid::Uuid::new_v4().to_string(),
        };
        self.creating = true;
        self.create_error = None;
        cx.notify();
        let handle = window.window_handle();
        let task = cx.background_executor().spawn(async move { service.create(input) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = cx.update_window(handle, |_, window, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.creating = false;
                    probe::emit("onboarding-create", &[("result", &result.as_ref().err().map_or("ok", |e| e.code))]);
                    match result {
                        Ok(snippet) => {
                            this.created = Some(Created { key: snippet.key, content });
                            this.go(5, window, cx);
                        }
                        Err(error) => {
                            this.create_error = Some(create_error_text(&error));
                            cx.notify();
                        }
                    }
                });
            });
        })
        .detach();
    }

    // ------------------------------------------------------------------ 第 5 步：检索演练

    fn drill_key(&self) -> String {
        self.created.as_ref().map_or_else(|| text::DEMO_KEY.to_string(), |c| c.key.clone())
    }

    fn check_drill(&mut self, cx: &mut Context<Self>) {
        let typed = self.drill.read(cx).value().trim().to_lowercase();
        self.drill_done = typed == self.drill_key().to_lowercase();
        probe::emit("onboarding-drill", &[("matched", &self.drill_done)]);
        cx.notify();
    }
}

/// 创建失败文案：校验错误带字段提示，其他错误带错误码。
fn create_error_text(error: &AppError) -> String {
    text::error_text(error)
}

// ---------------------------------------------------------------------- 渲染

impl Render for Onboarding {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::mem::take(&mut self.resync_shortcut) {
            let current = self.shortcut_current.clone();
            self.shortcut.update(cx, |state, cx| state.set_value(current, window, cx));
        }
        let t = active_tokens(cx);
        let body = match self.step {
            1 => self.step_welcome(cx),
            2 => self.step_shortcut(cx),
            3 => self.step_environment(cx),
            4 => self.step_create(cx),
            5 => self.step_drill(cx),
            _ => self.step_done(cx),
        };
        let card = div()
            .id("onboarding-card")
            .flex()
            .flex_col()
            .w_full()
            .max_w(px(760.))
            .min_h(px(540.))
            .rounded(px(radius::CARD))
            .bg(t.surface.hsla())
            .border_1()
            .border_color(t.border.hsla())
            .role(Role::Region)
            .aria_label("首次使用向导")
            .child(
                div()
                    .px(px(20.))
                    .py(px(12.))
                    .border_b_1()
                    .border_color(t.border.hsla())
                    .text_center()
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.fg_secondary.hsla())
                    .child(format!("Searchis 首次使用向导 (步骤 {} / {ONBOARDING_STEPS})", self.step)),
            )
            .child(self.stepper(cx))
            .child(div().flex().flex_col().flex_1().justify_center().px(px(32.)).py(px(16.)).child(body))
            .child(self.footer(cx));
        div()
            .id("onboarding")
            .flex()
            .size_full()
            .items_center()
            .justify_center()
            .p(px(24.))
            .bg(t.canvas.hsla())
            .track_focus(&self.focus)
            .child(card)
    }
}

impl Onboarding {
    fn stepper(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = active_tokens(cx);
        let mut bar = div().flex().items_center().justify_between().px(px(48.)).py(px(18.));
        for index in 1..=ONBOARDING_STEPS {
            let (bg, fg, border) = if index == self.step {
                (t.accent.hsla(), t.surface.hsla(), t.accent.hsla())
            } else if index < self.step {
                (t.success.hsla(), t.surface.hsla(), t.success.hsla())
            } else {
                (t.input.hsla(), t.fg_muted.hsla(), t.border.hsla())
            };
            bar = bar.child(
                div()
                    .id(format!("onboarding-dot-{index}"))
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(32.))
                    .rounded(px(radius::PILL))
                    .bg(bg)
                    .border_1()
                    .border_color(border)
                    .text_size(px(12.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(fg)
                    .aria_label(format!("第 {index} 步"))
                    .child(if index < self.step {
                        style::icon(IconName::Check, 16., cx).text_color(fg).into_any_element()
                    } else {
                        div().child(index.to_string()).into_any_element()
                    }),
            );
        }
        bar.into_any_element()
    }

    fn footer(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = active_tokens(cx);
        let last = self.step >= ONBOARDING_STEPS;
        let primary = if last {
            style::button("onboarding-finish", ButtonTier::Primary, cx)
                .label("开始使用")
                .disabled(self.finishing)
                .on_click(cx.listener(|this, _, window, cx| this.complete("finish", window, cx)))
        } else {
            style::button("onboarding-next", ButtonTier::Primary, cx)
                .icon(gpui_kit::component::Icon::new(IconName::ArrowRight))
                .label(if self.step == 4 && self.created.is_none() { "创建并继续" } else { "下一步" })
                .disabled(self.creating)
                .on_click(cx.listener(|this, _, window, cx| this.next(window, cx)))
        };
        div()
            .flex()
            .items_center()
            .justify_between()
            .px(px(20.))
            .py(px(14.))
            .border_t_1()
            .border_color(t.border.hsla())
            .child(
                style::button("onboarding-previous", ButtonTier::Secondary, cx)
                    .icon(gpui_kit::component::Icon::new(IconName::ArrowLeft))
                    .label("上一步")
                    .disabled(self.step == 1)
                    .on_click(cx.listener(|this, _, window, cx| this.previous(window, cx))),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .children((!last).then(|| {
                        style::button("onboarding-skip", ButtonTier::Quiet, cx)
                            .label("跳过向导")
                            .disabled(self.finishing)
                            .on_click(cx.listener(|this, _, window, cx| this.complete("skip", window, cx)))
                    }))
                    .child(primary),
            )
            .into_any_element()
    }

    fn step_welcome(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = active_tokens(cx);
        centered(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(64.))
                .rounded(px(radius::CARD))
                .bg(t.icon_bg.hsla())
                .child(style::icon(IconName::Zap, 32., cx)),
            "欢迎体验 Searchis",
            Some("一个本地优先、键盘优先的文本片段检索与快速粘贴工具。按全局快捷键呼出，输入 2～5 个 Key 字符并回车，即刻写入剪贴板并粘贴。"),
            div()
                .flex()
                .gap(px(12.))
                .child(badge("键盘驱动", cx))
                .child(badge("毫秒搜索", cx))
                .child(badge("SQLCipher 本地存储", cx)),
            cx,
        )
    }

    fn step_shortcut(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = active_tokens(cx);
        let mut control = div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(10.))
            .w_full()
            .max_w(px(360.))
            .child(div().text_size(px(12.)).text_color(t.fg_secondary.hsla()).child("当前唤醒快捷键"))
            .child(
                div().w_full().font_family(font::MONO).child(style::input_fill(
                    Input::new(&self.shortcut).appearance(false).aria_label("全局呼出快捷键"),
                    cx,
                )),
            )
            .child(
                style::button("onboarding-shortcut-apply", ButtonTier::Secondary, cx)
                    .small()
                    .label(if self.shortcut_pending { "正在注册…" } else { "更改快捷键" })
                    .disabled(self.shortcut_pending)
                    .on_click(cx.listener(|this, _, _, cx| this.apply_shortcut(cx))),
            )
            .child(
                div()
                    .id("onboarding-shortcut-state")
                    .text_size(px(12.))
                    .text_color(t.fg_muted.hsla())
                    .child(format!("已生效：{}", self.shortcut_current)),
            );
        if let Some(error) = &self.shortcut_error {
            control = control.child(
                div()
                    .id("onboarding-shortcut-error")
                    .text_size(px(12.))
                    .text_color(t.danger.hsla())
                    .role(Role::Alert)
                    .aria_label(error.clone())
                    .child(error.clone()),
            );
        }
        centered(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(48.))
                .rounded(px(radius::PILL))
                .bg(t.icon_bg.hsla())
                .child(style::icon(IconName::Keyboard, 24., cx)),
            "配置全局呼出快捷键",
            Some("无论当前在前台使用什么应用，按下该组合键即可呼出检索窗口。输入后按 Enter 或点击“更改快捷键”；注册失败时保留原快捷键。"),
            control,
            cx,
        )
    }

    fn step_environment(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = active_tokens(cx);
        let mut list = div().id("onboarding-env").flex().flex_col().w_full().max_w(px(560.)).text_left();
        let summary = match (&self.caps, self.caps_loading) {
            (Some(caps), _) => {
                for row in text::env_rows(caps) {
                    list = list.child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(12.))
                            .py(px(7.))
                            .border_b_1()
                            .border_color(t.border.hsla())
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .min_w_0()
                                    .child(div().text_size(px(13.)).font_weight(FontWeight::MEDIUM).child(row.name))
                                    .children(row.note.map(|note| {
                                        div().text_size(px(11.5)).text_color(t.fg_muted.hsla()).child(note)
                                    })),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .px(px(10.))
                                    .py(px(3.))
                                    .rounded(px(radius::PILL))
                                    .bg(t.input.hsla())
                                    .text_size(px(12.))
                                    .text_color(if row.ok { t.success.hsla() } else { t.warning.hsla() })
                                    .child(format!("{} {}", row.value, if row.ok { "✓" } else { "!" })),
                            ),
                    );
                }
                text::env_summary(caps)
            }
            (None, _) => "正在检测当前运行环境…".to_string(),
        };
        centered(
            style::icon(IconName::ShieldCheck, 32., cx).text_color(t.success.hsla()),
            "Arch Linux / KDE / Wayland 环境检查",
            Some("以下结果来自当前运行环境的实际检测。自动粘贴需要 KWin 的按键注入能力。"),
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(10.))
                .w_full()
                .child(list)
                .child(
                    div()
                        .id("onboarding-env-summary")
                        .text_size(px(12.))
                        .text_color(t.fg_secondary.hsla())
                        .child(summary),
                ),
            cx,
        )
    }

    fn step_create(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = active_tokens(cx);
        let field = |label: &'static str, control: AnyElement| {
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(div().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).child(label))
                .child(control)
        };
        let mut form = div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .w_full()
            .max_w(px(480.))
            .text_left()
            .child(field(
                "Key (检索标识)",
                div()
                    .font_family(font::MONO)
                    .child(style::input_fill(Input::new(&self.key).appearance(false).aria_label("Key"), cx))
                    .into_any_element(),
            ))
            .child(field(
                "标题",
                style::input_fill(Input::new(&self.title).appearance(false).aria_label("标题"), cx).into_any_element(),
            ))
            .child(field(
                "文本内容",
                div()
                    .p(px(4.))
                    .rounded(px(radius::CARD))
                    .bg(t.input.hsla())
                    .child(Editor::new(&self.content).appearance(false).bordered(false).aria_label("文本内容").h(px(96.)))
                    .into_any_element(),
            ));
        if self.created.is_some() {
            form = form.child(
                div().id("onboarding-created").text_size(px(12.)).text_color(t.success.hsla()).child("首条片段已创建。"),
            );
        }
        if let Some(error) = &self.create_error {
            form = form.child(
                div()
                    .id("onboarding-create-error")
                    .text_size(px(12.))
                    .text_color(t.danger.hsla())
                    .role(Role::Alert)
                    .aria_label(error.clone())
                    .child(error.clone()),
            );
        }
        centered(
            style::icon(IconName::Plus, 28., cx),
            "创建你的第一条片段",
            Some("设置简短好记的 Key 标识，并填入要粘贴的内容。"),
            form,
            cx,
        )
    }

    fn step_drill(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = active_tokens(cx);
        let key = self.drill_key();
        let mut control = div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(10.))
            .w_full()
            .max_w(px(420.))
            .child(
                div().w_full().font_family(font::MONO).child(style::input_fill(
                    Input::new(&self.drill).appearance(false).aria_label("演练输入"),
                    cx,
                )),
            );
        if self.drill_done {
            let content = self.created.as_ref().map(|c| c.content.clone());
            control = control.child(
                div()
                    .id("onboarding-drill-ok")
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .w_full()
                    .p(px(12.))
                    .rounded(px(radius::CARD))
                    .bg(t.input.hsla())
                    .border_1()
                    .border_color(t.border.hsla())
                    .role(Role::Status)
                    .aria_label("演练成功")
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .text_size(px(12.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.success.hsla())
                            .child(style::icon(IconName::CircleCheck, 14., cx).text_color(t.success.hsla()))
                            .child("演练成功：检索命中了这条片段"),
                    )
                    .children(content.map(|content| {
                        div().text_size(px(12.)).text_color(t.fg_secondary.hsla()).child(content)
                    }))
                    .child(div().text_size(px(11.5)).text_color(t.fg_muted.hsla()).child("演练不会写入剪贴板或向其他窗口发送按键。")),
            );
        }
        centered(
            style::icon(IconName::Terminal, 26., cx),
            "演练检索",
            Some(&format!("在下方输入框中输入 Key「{key}」并按回车，体验检索命中。")),
            control,
            cx,
        )
    }

    fn step_done(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = active_tokens(cx);
        centered(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(64.))
                .rounded(px(radius::PILL))
                .bg(t.success.hsla())
                .child(style::icon(IconName::CircleCheck, 40., cx).text_color(t.surface.hsla())),
            "向导全部完成",
            Some("你已经了解 Searchis 的键盘交互流程。点击“开始使用”进入片段库。"),
            div(),
            cx,
        )
    }
}

fn badge(label: &'static str, cx: &App) -> impl IntoElement {
    let t = active_tokens(cx);
    div()
        .px(px(10.))
        .py(px(4.))
        .rounded(px(radius::PILL))
        .bg(t.input.hsla())
        .text_size(px(12.))
        .text_color(t.fg_secondary.hsla())
        .child(label)
}

/// 居中的一步：图标、标题、说明与控件。
fn centered(
    icon: impl IntoElement,
    title: &'static str,
    description: Option<&str>,
    control: impl IntoElement,
    cx: &App,
) -> AnyElement {
    let t = active_tokens(cx);
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(14.))
        .text_center()
        .child(icon)
        .child(style::heading(title, 22., cx))
        .children(description.map(|text| {
            div().max_w(px(520.)).text_size(px(12.5)).text_color(t.fg_secondary.hsla()).child(text.to_string())
        }))
        .child(control)
        .into_any_element()
}
