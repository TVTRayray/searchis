//! 设置视图（System Spec `settings-backup`“设置视图 S1”）：左侧分节导航 + 偏好设置滚动页，
//! 八个入口（返回片段与七个分节：快捷键与启动、粘贴行为、外观主题、文件与导出、检索与数据、
//! 备份与重置、关于）。全部设置项读写 core 设置并即时生效；耗时操作（备份导出 / 导入 / 重置）
//! 在后台线程执行（[`backup`]），界面只显示进度。
//!
//! 隐私：探针与日志只记录设置键名、结果码与计数，不含路径、快捷键文本以外的用户数据。

mod backup;

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::Disableable as _;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::progress::Progress;
use gpui_kit::component::select::{Select, SelectEvent};
use gpui_kit::component::switch::Switch;
use gpui_kit::{
    AnyElement, AnyWindowHandle, App, AppContext as _, Context, Entity, EntityInputHandler as _, FocusHandle, FontWeight,
    Focusable as _, InteractiveElement as _, IntoElement, ParentElement, PathPromptOptions, Render, Role, ScrollHandle,
    StatefulInteractiveElement as _, Styled, Subscription, WeakEntity, Window, div, px,
};
use searchis_core::error::AppError;
use searchis_core::model::{Settings, SettingsPaths};
use searchis_core::service::SnippetService;
use searchis_platform::autostart::Autostart;
use searchis_platform::kglobalaccel::GlobalShortcut;

use super::editing::{self, Choice, ChoiceSelect};
use super::settings_text as text;
use super::{ManagerRoute, ManagerWindow, Notice, SIDEBAR_WIDTH};
use crate::app;
use crate::command::SettingsSection;
use crate::probe;
use crate::style::{self, ButtonTier};
use crate::theme::{ThemePreference, active_tokens, font, radius};

/// 分节顺序、图标与说明（与 Tauri 版 `SECTIONS` 一致）。
const SECTIONS: [(SettingsSection, IconName, &str); 7] = [
    (SettingsSection::Shortcuts, IconName::Keyboard, "用一个组合键从桌面任意位置呼出快速检索。"),
    (SettingsSection::Paste, IconName::Zap, "决定选中片段后是否尝试向原窗口发送 Ctrl+V。"),
    (SettingsSection::Appearance, IconName::Sun, "管理窗口与独立快速检索窗口共享后端主题设置。"),
    (SettingsSection::Files, IconName::FolderOpen, "文件模板的导出位置与存放目录。"),
    (SettingsSection::Data, IconName::Search, "这些值会写入本地设置，并在重启后保持。"),
    (SettingsSection::Backup, IconName::HardDrive, "备份为 zip 压缩包（backup.json + 模板文件），全部为明文；备份包含文件模板原文件，含敏感片段时请确认存放位置。"),
    (SettingsSection::About, IconName::Info, ""),
];

/// 滚动区第 0 个子元素是页面标题，分节从 1 开始。
fn section_index(section: SettingsSection) -> usize {
    1 + SECTIONS.iter().position(|(s, _, _)| *s == section).unwrap_or(0)
}

/// 点击分节后在这段时间内不让滚动位置改写高亮（末尾分节无法滚到顶部）。
const PIN_FOR: Duration = Duration::from_millis(800);

/// 备份进行中的状态：标题与后台线程更新的进度。
#[derive(Clone)]
pub(super) struct Busy {
    pub label: &'static str,
    pub done: Arc<AtomicU64>,
    pub total: Arc<AtomicU64>,
}

impl Busy {
    pub fn new(label: &'static str) -> Self {
        Self { label, done: Arc::new(AtomicU64::new(0)), total: Arc::new(AtomicU64::new(0)) }
    }

    /// 0–100；总量未知时为 None（不确定进度条）。
    pub fn percent(&self) -> Option<f32> {
        let total = self.total.load(Ordering::Relaxed);
        (total > 0).then(|| (self.done.load(Ordering::Relaxed) as f32 / total as f32 * 100.0).min(100.0))
    }
}

pub(super) struct SettingsView {
    manager: WeakEntity<ManagerWindow>,
    /// 所在窗口（异步任务回到界面线程后弹对话框需要窗口）。
    handle: AnyWindowHandle,
    service: Option<Arc<SnippetService>>,
    focus: FocusHandle,
    settings: Settings,
    autostart_actual: bool,
    autostart_error: Option<String>,
    paths: Option<SettingsPaths>,
    shortcut: Entity<InputState>,
    shortcut_error: Option<String>,
    shortcut_pending: bool,
    export_dir: Entity<InputState>,
    export_dir_error: Option<String>,
    export_dir_hint: Option<String>,
    max_results: Entity<ChoiceSelect>,
    trash_days: Entity<ChoiceSelect>,
    /// 外观主题三张选项卡的键盘焦点（Tab 可达，Enter / Space 选择）。
    theme_focus: [FocusHandle; 3],
    /// 每个分节的容器焦点：Tab 把焦点移进某个分节时滚动到该分节。
    section_focus: Vec<FocusHandle>,
    focused_section: Option<SettingsSection>,
    scroll: ScrollHandle,
    active: SettingsSection,
    pinned_until: Option<Instant>,
    notice: Option<Notice>,
    busy: Option<Busy>,
    last_export: Option<String>,
    /// 下一帧把控件值同步为已保存的设置（渲染里才有 `Window`）。
    resync: bool,
    _subscriptions: Vec<Subscription>,
}

/// 开机启动条目：Exec 为当前可执行文件 + `--background`（登录后只常驻，不开窗）。
pub(super) fn autostart_entry() -> Result<Autostart, AppError> {
    let exe = std::env::current_exe().map_err(|_| {
        AppError::new("AUTOSTART_UPDATE_FAILED", "无法确定 Searchis 可执行文件路径。请从安装位置重新启动。")
    })?;
    Autostart::new(vec![exe.to_string_lossy().into_owned(), "--background".into()])
}

fn input(value: &str, placeholder: &'static str, window: &mut Window, cx: &mut App) -> Entity<InputState> {
    let value = value.to_owned();
    cx.new(|cx| {
        let mut state = InputState::new(window, cx).placeholder(placeholder);
        state.set_value(value, window, cx);
        state
    })
}

fn max_results_options() -> Vec<(String, String)> {
    text::MAX_RESULT_CHOICES.iter().map(|n| (n.to_string(), format!("{n} 条"))).collect()
}

fn trash_options() -> Vec<(String, String)> {
    text::TRASH_CHOICES.iter().map(|(days, label)| (text::trash_choice_value(*days), (*label).to_string())).collect()
}

/// 更换全局快捷键（向导与设置共用）：先向 KGlobalAccel 注册，再保存设置；任一步失败都保留原值
/// （保存失败时把已注册的新快捷键还原为旧值）。
pub(super) fn apply_global_shortcut(
    service: &SnippetService,
    new: &str,
    old: &str,
) -> Result<Settings, AppError> {
    let global = GlobalShortcut::connect()?;
    global.set(new)?;
    let saved = service.get_settings(false).and_then(|current| {
        service.update_settings("globalShortcut", &serde_json::Value::from(new), current.revision)
    });
    if saved.is_err() && !old.is_empty() {
        let _ = global.set(old);
    }
    saved
}

impl SettingsView {
    pub(super) fn new(
        manager: WeakEntity<ManagerWindow>,
        service: Option<Arc<SnippetService>>,
        section: SettingsSection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (settings, autostart_actual) = Self::read_settings(service.as_deref());
        let paths = service.as_ref().and_then(|s| s.settings_paths().ok());
        let shortcut = input(&settings.global_shortcut, "例如 Alt+O", window, cx);
        let export_dir = input(&Self::effective_export_dir(&settings, paths.as_ref()), "未找到系统下载目录，请选择一个目录", window, cx);
        let max_results = editing::new_select(max_results_options(), &settings.max_results_count.to_string(), window, cx);
        let trash_days = editing::new_select(trash_options(), &text::trash_choice_value(settings.trash_auto_purge_days), window, cx);
        let subscriptions = vec![
            cx.subscribe_in(&shortcut, window, |this, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.apply_shortcut(cx);
                } else if matches!(event, InputEvent::Change) && this.shortcut_error.take().is_some() {
                    cx.notify();
                }
            }),
            cx.subscribe_in(&export_dir, window, |this, _, event: &InputEvent, _, cx| match event {
                InputEvent::PressEnter { .. } => this.apply_export_dir_draft(cx),
                InputEvent::Change => {
                    this.export_dir_error = None;
                    cx.notify();
                }
                _ => {}
            }),
            cx.subscribe_in(&max_results, window, |this, _, event: &SelectEvent<Vec<Choice>>, window, cx| {
                if let SelectEvent::Confirm(Some(value)) = event
                    && let Ok(count) = value.parse::<i64>()
                    && count != this.settings.max_results_count
                {
                    this.save_setting("maxResultsCount", serde_json::Value::from(count), cx);
                }
                window.focus(&this.focus, cx);
            }),
            cx.subscribe_in(&trash_days, window, |this, _, event: &SelectEvent<Vec<Choice>>, window, cx| {
                if let SelectEvent::Confirm(Some(value)) = event {
                    let days = text::parse_trash_choice(value);
                    if days != this.settings.trash_auto_purge_days {
                        this.save_setting("trashAutoPurgeDays", days.map_or(serde_json::Value::Null, Into::into), cx);
                    }
                }
                window.focus(&this.focus, cx);
            }),
        ];
        let mut view = Self {
            manager,
            handle: window.window_handle(),
            service,
            focus: cx.focus_handle(),
            settings,
            autostart_actual,
            autostart_error: None,
            paths,
            shortcut,
            shortcut_error: None,
            shortcut_pending: false,
            export_dir,
            export_dir_error: None,
            export_dir_hint: None,
            max_results,
            trash_days,
            theme_focus: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            section_focus: SECTIONS.iter().map(|_| cx.focus_handle()).collect(),
            focused_section: None,
            scroll: ScrollHandle::new(),
            active: section,
            pinned_until: None,
            notice: None,
            busy: None,
            last_export: None,
            resync: false,
            _subscriptions: subscriptions,
        };
        view.show_section(section);
        probe::emit("settings-opened", &[("section", &section.id())]);
        view
    }

    /// 设置与开机启动的实际状态（XDG Autostart 文件）。
    fn read_settings(service: Option<&SnippetService>) -> (Settings, bool) {
        let actual = autostart_entry().and_then(|a| a.is_enabled()).unwrap_or(false);
        let settings = service
            .and_then(|s| s.get_settings(actual).ok())
            .map(|r| r.settings)
            .unwrap_or_default();
        (settings, actual)
    }

    fn effective_export_dir(settings: &Settings, paths: Option<&SettingsPaths>) -> String {
        settings
            .export_dir
            .clone()
            .or_else(|| paths.and_then(|p| p.default_export_dir.clone()))
            .unwrap_or_default()
    }

    /// 窗口已存在时再次进入设置（托盘“设置”/“关于”）：重新读取设置并定位分节。
    pub(super) fn reopen(&mut self, section: SettingsSection, cx: &mut Context<Self>) {
        let (settings, actual) = Self::read_settings(self.service.as_deref());
        self.settings = settings;
        self.autostart_actual = actual;
        self.resync = true;
        self.show_section(section);
        probe::emit("settings-opened", &[("section", &section.id())]);
        cx.notify();
    }

    /// 滚动到分节并高亮（探针记录定位结果）。
    fn show_section(&mut self, section: SettingsSection) {
        self.active = section;
        self.pinned_until = Some(Instant::now() + PIN_FOR);
        self.scroll.scroll_to_top_of_item(section_index(section));
        probe::emit("settings-section", &[("section", &section.id())]);
    }

    pub(super) fn busy(&self) -> bool {
        self.busy.is_some()
    }

    /// 任一输入处于输入法组合态。
    pub(super) fn composing(&self, window: &mut Window, cx: &mut App) -> bool {
        [&self.shortcut, &self.export_dir].iter().any(|input| {
            input.update(cx, |state, cx| state.marked_text_range(window, cx)).is_some_and(|range| !range.is_empty())
        })
    }

    /// 焦点在下拉框内（Esc 交给下拉框关闭菜单，不返回片段库）。
    pub(super) fn select_focused(&self, window: &Window, cx: &App) -> bool {
        [&self.max_results, &self.trash_days]
            .iter()
            .any(|select| select.focus_handle(cx).contains_focused(window, cx))
    }

    /// 把控件值同步为已保存的设置（快捷键失败回到原值、导出目录保存后规范化、重新进入设置）。
    fn sync_controls(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shortcut = self.settings.global_shortcut.clone();
        self.shortcut.update(cx, |state, cx| state.set_value(shortcut, window, cx));
        let dir = Self::effective_export_dir(&self.settings, self.paths.as_ref());
        self.export_dir.update(cx, |state, cx| state.set_value(dir, window, cx));
        let count = self.settings.max_results_count.to_string();
        self.max_results.update(cx, |select, cx| select.set_selected_value(&count, window, cx));
        let days = text::trash_choice_value(self.settings.trash_auto_purge_days);
        self.trash_days.update(cx, |select, cx| select.set_selected_value(&days, window, cx));
    }

    // ------------------------------------------------------------------ 保存

    /// 保存一个设置项（后台读取最新 revision 后更新）；失败时提示错误码并重新读取。
    fn save_setting(&mut self, key: &'static str, value: serde_json::Value, cx: &mut Context<Self>) {
        let Some(service) = self.service.clone() else {
            return;
        };
        let task = cx.background_executor().spawn(async move {
            let current = service.get_settings(false)?;
            service.update_settings(key, &value, current.revision)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| this.saved(key, result, cx));
        })
        .detach();
    }

    fn saved(&mut self, key: &'static str, result: Result<Settings, AppError>, cx: &mut Context<Self>) {
        probe::emit(
            "settings-saved",
            &[("key", &key), ("result", &result.as_ref().err().map_or("ok", |e| e.code))],
        );
        match result {
            Ok(settings) => {
                self.settings = settings;
                self.resync = key == "exportDir";
            }
            Err(error) => {
                if key == "exportDir" {
                    self.export_dir_error = Some(text::error_text(&error));
                } else {
                    self.notice = Some(Notice::from_error(&error));
                }
                let (settings, actual) = Self::read_settings(self.service.as_deref());
                self.settings = settings;
                self.autostart_actual = actual;
                self.resync = key != "exportDir";
            }
        }
        cx.notify();
    }

    fn apply_shortcut(&mut self, cx: &mut Context<Self>) {
        let Some(service) = self.service.clone() else {
            return;
        };
        let new = self.shortcut.read(cx).value().trim().to_string();
        let old = self.settings.global_shortcut.clone();
        if self.shortcut_pending {
            return;
        }
        if new.is_empty() {
            self.shortcut_error = Some("请输入快捷键，例如 Alt+O。".into());
            cx.notify();
            return;
        }
        if new == old {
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
                probe::emit(
                    "settings-shortcut",
                    &[("result", &result.as_ref().err().map_or("ok", |e| e.code))],
                );
                match result {
                    Ok(settings) => this.settings = settings,
                    Err(error) => {
                        this.shortcut_error = Some(text::shortcut_failure_text(&error, &old));
                        // 注册失败保留原有效快捷键：输入框回到已保存的值。
                        this.resync = true;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn set_autostart(&mut self, enabled: bool, cx: &mut Context<Self>) {
        let Some(service) = self.service.clone() else {
            return;
        };
        self.autostart_error = None;
        let task = cx.background_executor().spawn(async move {
            let actual = autostart_entry()?.set_enabled(enabled)?;
            let current = service.get_settings(actual)?;
            service.update_settings("launchAtLogin", &serde_json::Value::from(actual), current.revision)?;
            Ok::<bool, AppError>(actual)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                probe::emit(
                    "settings-autostart",
                    &[
                        ("result", &result.as_ref().err().map_or("ok", |e| e.code)),
                        ("actual", &result.as_ref().ok().copied().unwrap_or(false)),
                    ],
                );
                let (settings, actual) = Self::read_settings(this.service.as_deref());
                this.settings = settings;
                this.autostart_actual = actual;
                if let Err(error) = result {
                    this.autostart_error = Some(text::error_text(&error));
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn set_theme(&mut self, theme: ThemePreference, cx: &mut Context<Self>) {
        if self.settings.theme == theme.as_setting() {
            return;
        }
        self.settings.theme = theme.as_setting().to_string();
        app::set_theme(theme, cx);
        probe::emit("settings-saved", &[("key", &"theme"), ("result", &"ok")]);
        cx.notify();
    }

    fn apply_export_dir_draft(&mut self, cx: &mut Context<Self>) {
        let draft = self.export_dir.read(cx).value().trim().to_string();
        let value = if draft.is_empty() { serde_json::Value::Null } else { serde_json::Value::from(draft) };
        self.export_dir_hint = None;
        self.save_setting("exportDir", value, cx);
    }

    fn export_dir_dirty(&self, cx: &App) -> bool {
        self.export_dir.read(cx).value().trim() != Self::effective_export_dir(&self.settings, self.paths.as_ref())
    }

    /// “选择…”：目录选择对话框（xdg-desktop-portal）；不可用时提示直接输入路径。
    fn pick_export_dir(&mut self, cx: &mut Context<Self>) {
        probe::emit("settings-export-dir-pick", &[]);
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("选择".into()),
        });
        cx.spawn(async move |this, cx| {
            let picked = receiver.await;
            let _ = this.update(cx, |this, cx| match picked {
                Ok(Ok(Some(paths))) => {
                    probe::emit("settings-export-dir-picked", &[("count", &paths.len())]);
                    if let Some(path) = paths.first() {
                        this.export_dir_hint = None;
                        this.save_setting("exportDir", serde_json::Value::from(path.to_string_lossy().into_owned()), cx);
                    }
                }
                Ok(Ok(None)) => probe::emit("settings-export-dir-picked", &[("count", &"cancelled")]),
                Ok(Err(_)) | Err(_) => {
                    probe::emit("settings-export-dir-picked", &[("count", &"unavailable")]);
                    this.export_dir_hint = Some(text::PORTAL_DIR_UNAVAILABLE.to_string());
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn open_templates_dir(&mut self, cx: &mut Context<Self>) {
        let Some(service) = self.service.clone() else {
            return;
        };
        let task = cx.background_executor().spawn(async move { service.templates_dir_open() });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                probe::emit(
                    "settings-templates-open",
                    &[("result", &result.as_ref().err().map_or("ok", |e| e.code))],
                );
                if let Err(error) = result {
                    this.notice =
                        Some(Notice { error: true, text: format!("打开模板目录失败：{}", text::error_text(&error)) });
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// “返回片段”（Esc）：回到片段库。
    pub(super) fn back(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(manager) = self.manager.upgrade() {
            manager.update(cx, |manager, cx| manager.navigate(ManagerRoute::Library, window, cx));
        }
    }
}

// ---------------------------------------------------------------------- 管理窗口接线

impl ManagerWindow {
    /// 创建（或复用）设置视图并定位到分节。
    pub(super) fn ensure_settings(&mut self, section: SettingsSection, window: &mut Window, cx: &mut Context<Self>) {
        match self.settings_view.clone() {
            Some(view) => view.update(cx, |view, cx| view.reopen(section, cx)),
            None => {
                let manager = cx.entity().downgrade();
                let service = self.service(cx);
                self.settings_view = Some(cx.new(|cx| SettingsView::new(manager, service, section, window, cx)));
            }
        }
        if let Some(view) = self.settings_view.clone() {
            let focus = view.read(cx).focus.clone();
            window.focus(&focus, cx);
        }
    }

    /// 首次使用向导尚未完成（无完成时间，或只有 `step:N` 进度）。
    pub(super) fn onboarding_pending(&self, cx: &App) -> bool {
        self.service(cx)
            .and_then(|service| service.get_settings(false).ok())
            .is_some_and(|response| {
                matches!(
                    text::onboarding_state(response.settings.onboarding_completed_at.as_deref()),
                    text::OnboardingState::Pending { .. }
                )
            })
    }

    pub(super) fn start_onboarding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let manager = cx.entity().downgrade();
        let service = self.service(cx);
        let view = cx.new(|cx| super::onboarding::Onboarding::new(manager, service, window, cx));
        self.onboarding = Some(view);
        self.route = ManagerRoute::Onboarding;
        probe::emit("manager-route", &[("route", &ManagerRoute::Onboarding.name())]);
        cx.notify();
    }

    /// 向导完成或跳过：进入片段库。
    pub(super) fn finish_onboarding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.onboarding = None;
        self.route = ManagerRoute::Library;
        window.focus(&self.focus, cx);
        probe::emit("manager-route", &[("route", &ManagerRoute::Library.name())]);
        self.reload(cx);
        cx.notify();
    }

    /// 导入 / 重置之后：重新载入片段库并重新扫描模板目录（Tauri 版 `onDataChanged`）。
    pub(super) fn data_changed(&mut self, cx: &mut Context<Self>) {
        // 详情表单可能指向已被替换的条目：清空后由选中项重新载入。
        if self.route != ManagerRoute::NewSnippet {
            self.detail = None;
        }
        self.reload(cx);
        self.rescan(cx);
    }

    /// 设置路由下的按键：只响应速查、检索窗口呼出、新建与 Esc 返回；其余交给输入控件。
    pub(super) fn on_settings_key(
        &mut self,
        key: &super::keys::ManagerKey,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        use super::keys::ManagerKey;
        let Some(view) = self.settings_view.clone() else {
            return false;
        };
        let (busy, select_focused) = {
            let state = view.read(cx);
            (state.busy(), state.select_focused(window, cx))
        };
        match key {
            ManagerKey::Escape if busy => true,
            ManagerKey::Escape if select_focused => false,
            ManagerKey::Escape => {
                // 已在管理窗口的更新中：直接导航，不能再经设置视图回调管理窗口。
                self.navigate(ManagerRoute::Library, window, cx);
                true
            }
            ManagerKey::Shortcuts => {
                super::shortcuts::open(window, cx);
                true
            }
            ManagerKey::QuickSearch => {
                cx.defer(|cx| app::dispatch(crate::command::AppCommand::ShowQuickSearch, cx));
                true
            }
            ManagerKey::New if !busy => {
                self.start_new(None, window, cx);
                true
            }
            _ => false,
        }
    }
}

// ---------------------------------------------------------------------- 渲染

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::mem::take(&mut self.resync) {
            self.sync_controls(window, cx);
        }
        self.follow_focus(window, cx);
        self.track_active_section();
        let t = active_tokens(cx);
        // 滚动区的直接子元素依次是页面标题与七个分节：`ScrollHandle` 按子元素序号定位分节。
        let mut header = div()
            .id("settings-header")
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(12.))
            .w_full()
            .max_w(px(900.))
            .child(div().id("settings-title").role(Role::Heading).child(style::heading("偏好设置", 28., cx)));
        if let Some(notice) = self.notice.clone() {
            header = header.child(self.notice_bar(notice, cx));
        }
        let mut content = div()
            .id("settings-scroll")
            .flex()
            .flex_col()
            .items_center()
            .gap(px(16.))
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .bg(t.canvas.hsla())
            .px(px(30.))
            .pt(px(22.))
            .pb(px(40.))
            .on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
            .child(header);
        for (section, icon, description) in SECTIONS {
            let body = match section {
                SettingsSection::Shortcuts => self.shortcuts_body(cx),
                SettingsSection::Paste => self.paste_body(cx),
                SettingsSection::Appearance => self.appearance_body(window, cx),
                SettingsSection::Files => self.files_body(cx),
                SettingsSection::Data => self.data_body(cx),
                SettingsSection::Backup => self.backup_body(cx),
                SettingsSection::About => self.about_body(cx),
            };
            let (title, description) = match section {
                SettingsSection::About => ("关于 Searchis".to_string(), format!("版本 {}", env!("CARGO_PKG_VERSION"))),
                other => (other.label().to_string(), description.to_string()),
            };
            let focus = self.section_focus[section_index(section) - 1].clone();
            content = content.child(section_card(section, icon, title, description, body, focus, cx));
        }
        let root = div()
            .id("settings-view")
            .relative()
            .flex()
            .size_full()
            .track_focus(&self.focus)
            .child(self.side_nav(cx))
            .child(content);
        match self.busy.clone() {
            Some(busy) => {
                // 进行中仍在逐帧渲染：验收用它证明耗时操作没有冻结界面线程。
                probe::emit("settings-busy-frame", &[]);
                root.child(self.busy_overlay(busy, cx)).into_any_element()
            }
            None => root.into_any_element(),
        }
    }
}

impl SettingsView {
    /// 键盘焦点移进另一个分节时滚动到该分节（浏览器里的“焦点滚入视野”）。
    fn follow_focus(&mut self, window: &Window, cx: &App) {
        let current = SECTIONS
            .iter()
            .zip(&self.section_focus)
            .find(|(_, handle)| handle.contains_focused(window, cx))
            .map(|((section, _, _), _)| *section);
        if current != self.focused_section {
            self.focused_section = current;
            if let Some(section) = current {
                self.scroll.scroll_to_top_of_item(section_index(section));
                self.active = section;
                self.pinned_until = Some(Instant::now() + PIN_FOR);
            }
        }
    }

    /// 滚动时按上一帧布局更新高亮的分节（点击分节后的短时间内保持点击的结果）。
    fn track_active_section(&mut self) {
        if self.pinned_until.is_some_and(|until| Instant::now() < until) {
            return;
        }
        let top = self.scroll.bounds().origin.y + px(96.);
        let mut current = SECTIONS[0].0;
        for (section, _, _) in SECTIONS {
            if self.scroll.bounds_for_item(section_index(section)).is_some_and(|b| b.origin.y <= top) {
                current = section;
            }
        }
        self.active = current;
    }

    fn side_nav(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = active_tokens(cx);
        let mut nav = div()
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(
                side_item(
                    "settings-back",
                    false,
                    IconName::ArrowLeft,
                    "返回片段",
                    Some("Esc"),
                    cx,
                )
                .on_click(cx.listener(|this, _, window, cx| this.back(window, cx))),
            )
            .child(div().h(px(1.)).mx(px(6.)).my(px(10.)).bg(t.border.hsla()));
        for (section, icon, _) in SECTIONS {
            nav = nav.child(
                side_item(
                    format!("settings-nav-{}", section.id()),
                    self.active == section,
                    icon,
                    section.label(),
                    None,
                    cx,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.show_section(section);
                    cx.notify();
                })),
            );
        }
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
                    .child("设置"),
            )
            .child(nav)
    }

    fn notice_bar(&self, notice: Notice, cx: &mut Context<Self>) -> AnyElement {
        let t = active_tokens(cx);
        let color = if notice.error { t.danger.hsla() } else { t.fg.hsla() };
        div()
            .id("settings-notice")
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(14.))
            .py(px(10.))
            .rounded(px(radius::CARD))
            .border_1()
            .border_color(t.border.hsla())
            .bg(if notice.error { t.surface.hsla() } else { t.selected_bg.hsla() })
            .text_size(px(12.5))
            .text_color(color)
            .role(Role::Status)
            .aria_label(notice.text.clone())
            .child(style::icon(if notice.error { IconName::CircleAlert } else { IconName::Info }, 14., cx).text_color(color))
            .child(div().flex_1().min_w_0().child(notice.text))
            .child(
                style::icon_button("settings-notice-dismiss", IconName::Close, "关闭提示", cx)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.notice = None;
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    // ---------------------------------------------------------------- 快捷键与启动

    fn shortcuts_body(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = active_tokens(cx);
        let mut shortcut_control = div().flex().flex_col().items_end().gap(px(6.)).child(
            div()
                .w(px(220.))
                .font_family(font::MONO)
                .child(style::input_fill(
                    Input::new(&self.shortcut).appearance(false).aria_label("全局呼出快捷键"),
                    cx,
                )),
        );
        if self.shortcut_pending {
            shortcut_control = shortcut_control.child(muted("正在向 KGlobalAccel 注册…", cx));
        }
        let mut body = div()
            .flex()
            .flex_col()
            .child(row(
                "全局呼出快捷键",
                "注册失败时会保留上一次可用快捷键。按 Enter 应用。",
                shortcut_control,
                cx,
            ));
        if let Some(error) = &self.shortcut_error {
            body = body.child(error_text_line("settings-shortcut-error", error, cx));
        }
        body.child(rule(cx))
            .child(row(
                "开机自动启动",
                "使用 XDG Autostart，当前状态以系统文件为准。",
                Switch::new("settings-autostart")
                    .checked(self.autostart_actual)
                    .accessibility_label("开机自动启动")
                    .color(t.accent.hsla())
                    .on_change(cx.listener(|this, checked: &bool, _, cx| this.set_autostart(*checked, cx))),
                cx,
            ))
            .child(
                div()
                    .id("settings-autostart-state")
                    .pt(px(2.))
                    .text_size(px(12.))
                    .text_color(t.fg_muted.hsla())
                    .child(format!("实际状态：{}", if self.autostart_actual { "已启用" } else { "未启用" })),
            )
            .children(
                self.autostart_error
                    .as_ref()
                    .map(|error| error_text_line("settings-autostart-error", error, cx)),
            )
            .into_any_element()
    }

    // ---------------------------------------------------------------- 粘贴行为

    fn paste_body(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = active_tokens(cx);
        div()
            .flex()
            .flex_col()
            .child(row(
                "自动粘贴",
                "关闭后仍可复制到剪贴板，但不会注入键盘事件。",
                Switch::new("settings-auto-paste")
                    .checked(self.settings.auto_paste)
                    .accessibility_label("自动粘贴")
                    .color(t.accent.hsla())
                    .on_change(cx.listener(|this, checked: &bool, _, cx| {
                        this.settings.auto_paste = *checked;
                        this.save_setting("autoPaste", serde_json::Value::from(*checked), cx);
                        cx.notify();
                    })),
                cx,
            ))
            .child(rule(cx))
            .child(note_block("剪贴板恢复已关闭", "V1 不保存或恢复用户原有剪贴板内容。", cx))
            .into_any_element()
    }

    // ---------------------------------------------------------------- 外观主题

    fn appearance_body(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let t = active_tokens(cx);
        let selected = ThemePreference::parse(&self.settings.theme);
        let mut grid = div().id("settings-theme").flex().gap(px(12.)).role(Role::Group).aria_label("外观主题");
        for (index, (theme, icon)) in [
            (ThemePreference::Light, IconName::Sun),
            (ThemePreference::Dark, IconName::Moon),
            (ThemePreference::System, IconName::Monitor),
        ]
        .into_iter()
        .enumerate()
        {
            let (label, hint) = text::theme_label(theme);
            let on = selected == theme;
            let focus = self.theme_focus[index].clone();
            let focused = focus.is_focused(window);
            let card = div()
                .id(format!("settings-theme-{}", theme.as_setting()))
                .flex()
                .flex_1()
                .items_center()
                .gap(px(10.))
                .px(px(14.))
                .py(px(12.))
                .rounded(px(radius::CARD))
                .border_1()
                .border_color(if focused {
                    t.accent.hsla()
                } else if on {
                    t.selected_border.hsla()
                } else {
                    t.border.hsla()
                })
                .cursor_pointer()
                .track_focus(&focus)
                .role(Role::Button)
                .aria_label(label)
                .aria_selected(on)
                .on_key_down(cx.listener(move |this, event: &gpui_kit::KeyDownEvent, _, cx| {
                    if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                        this.set_theme(theme, cx);
                        cx.stop_propagation();
                    }
                }))
                .child(style::icon(icon, 16., cx))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).text_color(t.fg.hsla()).child(label))
                        .child(div().text_size(px(11.5)).text_color(t.fg_muted.hsla()).child(hint)),
                )
                .children(on.then(|| style::icon(IconName::Check, 14., cx)))
                .on_click(cx.listener(move |this, _, _, cx| this.set_theme(theme, cx)));
            grid = grid.child(if on { card.bg(t.selected_bg.hsla()) } else { card.hover(|s| s.bg(t.selected_bg.hsla().opacity(0.5))) });
        }
        let dark = crate::theme::current_palette(cx).is_dark();
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(grid)
            .child(
                div()
                    .id("settings-theme-state")
                    .text_size(px(12.))
                    .text_color(t.fg_muted.hsla())
                    .child(format!("当前渲染：{}", text::rendered_label(dark))),
            )
            .into_any_element()
    }

    // ---------------------------------------------------------------- 文件与导出

    fn files_body(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = active_tokens(cx);
        let dirty = self.export_dir_dirty(cx);
        let mut buttons = div().flex().flex_none().items_center().gap(px(8.));
        if dirty {
            buttons = buttons.child(
                style::button("settings-export-dir-apply", ButtonTier::Secondary, cx)
                    .small()
                    .label("应用")
                    .on_click(cx.listener(|this, _, _, cx| this.apply_export_dir_draft(cx))),
            );
        }
        buttons = buttons
            .child(
                style::button("settings-export-dir-pick", ButtonTier::Secondary, cx)
                    .small()
                    .label("选择…")
                    .on_click(cx.listener(|this, _, _, cx| this.pick_export_dir(cx))),
            )
            .child(
                style::button("settings-export-dir-reset", ButtonTier::Secondary, cx)
                    .small()
                    .label("恢复默认")
                    .disabled(self.settings.export_dir.is_none())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.export_dir_error = None;
                        this.export_dir_hint = None;
                        this.save_setting("exportDir", serde_json::Value::Null, cx);
                    })),
            );
        let mut field = div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child("导出目录"))
            .child(muted(
                "快搜窗口对文件模板按 Shift+Enter 时，文件导出到这里。未设置时使用系统下载目录。",
                cx,
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div().flex_1().min_w_0().font_family(font::MONO).child(style::input_fill(
                            Input::new(&self.export_dir).appearance(false).aria_label("导出目录"),
                            cx,
                        )),
                    )
                    .child(buttons),
            );
        if let Some(error) = &self.export_dir_error {
            field = field.child(error_text_line("settings-export-dir-error", error, cx));
        }
        if let Some(hint) = &self.export_dir_hint {
            field = field.child(
                div().id("settings-export-dir-hint").text_size(px(12.)).text_color(t.fg_muted.hsla()).child(hint.clone()),
            );
        }
        field = field.child(
            div()
                .id("settings-export-dir-state")
                .text_size(px(12.))
                .text_color(t.fg_muted.hsla())
                .child(if self.settings.export_dir.is_some() { "使用自定义导出目录。" } else { "使用默认下载目录。" }),
        );
        let templates_dir = self.paths.as_ref().map_or("…".to_string(), |p| p.templates_dir.clone());
        div()
            .flex()
            .flex_col()
            .child(field)
            .child(rule(cx))
            .child(note_block(
                "导出文件名规则",
                "标题_日期.扩展名，例如 周报_2026-10-19.md；重名自动加 (2)、(3)，不会覆盖已有文件。",
                cx,
            ))
            .child(rule(cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(16.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .gap(px(2.))
                            .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child("模板目录（只读）"))
                            .child(
                                div()
                                    .id("settings-templates-dir")
                                    .font_family(font::MONO)
                                    .text_size(px(12.))
                                    .text_color(t.fg_muted.hsla())
                                    .child(templates_dir),
                            ),
                    )
                    .child(
                        style::button("settings-templates-open", ButtonTier::Secondary, cx)
                            .small()
                            .icon(Icon::new(IconName::FolderOpen))
                            .label("打开")
                            .on_click(cx.listener(|this, _, _, cx| this.open_templates_dir(cx))),
                    ),
            )
            .child(div().pt(px(12.)).child(note_block("明文存放", "文件模板以明文存放，不受数据库加密保护。", cx)))
            .into_any_element()
    }

    // ---------------------------------------------------------------- 检索与数据

    fn data_body(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .child(row(
                "最大结果数",
                "快速检索一次最多展示多少条结果。",
                div().w(px(140.)).child(Select::new(&self.max_results).accessibility_label("最大结果数").w_full()),
                cx,
            ))
            .child(rule(cx))
            .child(row(
                "回收站自动清理",
                "关闭，或在片段进入回收站后经过指定天数清理。",
                div().w(px(140.)).child(Select::new(&self.trash_days).accessibility_label("回收站自动清理").w_full()),
                cx,
            ))
            .into_any_element()
    }

    // ---------------------------------------------------------------- 关于

    fn about_body(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = active_tokens(cx);
        let card = |icon: IconName, title: &'static str, body: &'static str, cx: &Context<Self>| {
            div()
                .flex()
                .flex_col()
                .flex_1()
                .gap(px(4.))
                .px(px(14.))
                .py(px(12.))
                .rounded(px(radius::CARD))
                .border_1()
                .border_color(active_tokens(cx).border.hsla())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_size(px(12.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(style::icon(icon, 14., cx))
                        .child(title),
                )
                .child(div().text_size(px(12.)).text_color(active_tokens(cx).fg_muted.hsla()).child(body))
        };
        div()
            .id("settings-about-body")
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .size(px(44.))
                            .rounded(px(radius::CARD))
                            .bg(t.icon_bg.hsla())
                            .font_family(font::HEADING)
                            .text_size(px(22.))
                            .text_color(t.accent.hsla())
                            .child("S"),
                    )
                    .child(div().text_size(px(13.)).text_color(t.fg_secondary.hsla()).child(text::ABOUT_TEXT)),
            )
            .child(
                div()
                    .flex()
                    .gap(px(12.))
                    .child(card(IconName::ShieldCheck, "本地加密", "SQLCipher 数据库级加密存储", cx))
                    .child(card(IconName::Sparkles, "系统集成", "KGlobalAccel 全局快捷键 / StatusNotifierItem 托盘", cx)),
            )
            .into_any_element()
    }
}

// ---------------------------------------------------------------------- 构件

fn side_item(
    id: impl Into<gpui_kit::ElementId>,
    active: bool,
    icon: IconName,
    label: &'static str,
    trailing: Option<&'static str>,
    cx: &App,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    let t = active_tokens(cx);
    let row = div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(8.))
        .min_h(px(34.))
        .px(px(10.))
        .rounded(px(radius::ROW))
        .cursor_pointer()
        .text_size(px(13.))
        .text_color(if active { t.fg.hsla() } else { t.fg_secondary.hsla() })
        .role(Role::Button)
        .aria_label(label)
        .child(style::icon(icon, 16., cx))
        .child(div().flex_1().min_w_0().child(label))
        .children(trailing.map(|text| {
            div().flex_none().font_family(font::MONO).text_size(px(11.)).text_color(t.fg_muted.hsla()).child(text)
        }));
    if active {
        row.bg(t.selected_bg.hsla()).aria_selected(true)
    } else {
        row.hover(|s| s.bg(t.selected_bg.hsla().opacity(0.5)))
    }
}

fn section_card(
    section: SettingsSection,
    icon: IconName,
    title: String,
    description: String,
    body: AnyElement,
    focus: FocusHandle,
    cx: &App,
) -> impl IntoElement {
    let t = active_tokens(cx);
    div()
        .id(format!("settings-{}", section.id()))
        .track_focus(&focus)
        .flex()
        .flex_col()
        .flex_none()
        .w_full()
        .max_w(px(900.))
        .gap(px(14.))
        .p(px(20.))
        .rounded(px(radius::CARD))
        .bg(t.surface.hsla())
        .border_1()
        .border_color(t.border.hsla())
        .role(Role::Region)
        .aria_label(section.label())
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .size(px(32.))
                        .rounded(px(radius::PILL))
                        .bg(t.icon_bg.hsla())
                        .child(style::icon(icon, 16., cx)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .child(style::heading(title, 20., cx))
                        .children((!description.is_empty()).then(|| {
                            div().text_size(px(12.)).text_color(t.fg_secondary.hsla()).child(description)
                        })),
                ),
        )
        .child(body)
}

fn row(title: &'static str, note: &'static str, control: impl IntoElement, cx: &App) -> impl IntoElement {
    let t = active_tokens(cx);
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .py(px(6.))
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .gap(px(2.))
                .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).text_color(t.fg.hsla()).child(title))
                .child(div().text_size(px(12.)).text_color(t.fg_muted.hsla()).child(note)),
        )
        .child(div().flex_none().child(control))
}

fn rule(cx: &App) -> impl IntoElement {
    div().h(px(1.)).my(px(8.)).bg(active_tokens(cx).border.hsla())
}

fn muted(text: &'static str, cx: &App) -> impl IntoElement {
    div().text_size(px(12.)).text_color(active_tokens(cx).fg_muted.hsla()).child(text)
}

fn note_block(title: &'static str, body: &'static str, cx: &App) -> impl IntoElement {
    let t = active_tokens(cx);
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .px(px(14.))
        .py(px(12.))
        .rounded(px(radius::CARD))
        .bg(t.input.hsla())
        .border_1()
        .border_color(t.border.hsla())
        .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(title))
        .child(div().text_size(px(12.)).text_color(t.fg_muted.hsla()).child(body))
}

fn error_text_line(id: &'static str, text: &str, cx: &App) -> AnyElement {
    div()
        .id(id)
        .pt(px(4.))
        .text_size(px(12.))
        .text_color(active_tokens(cx).danger.hsla())
        .role(Role::Alert)
        .aria_label(text.to_string())
        .child(text.to_string())
        .into_any_element()
}

/// 进行中的遮罩：标题 + 进度条；期间设置视图不接受其他操作。
fn progress_card(busy: &Busy, cx: &App) -> AnyElement {
    let t = active_tokens(cx);
    let percent = busy.percent();
    let bar = match percent {
        Some(value) => Progress::new("settings-progress").value(value),
        None => Progress::new("settings-progress").loading(true),
    };
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .w(px(380.))
        .p(px(22.))
        .rounded(px(radius::CARD))
        .bg(t.surface.hsla())
        .border_1()
        .border_color(t.border_strong.hsla())
        .id("settings-busy-card")
        .role(Role::Dialog)
        .aria_label(busy.label)
        .child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(busy.label))
        .child(bar)
        .child(muted_owned(
            match percent {
                Some(value) => format!("{}%", value.round() as i64),
                None => "请稍候，期间管理窗口暂停写入。".to_string(),
            },
            cx,
        ))
        .into_any_element()
}

fn muted_owned(text: String, cx: &App) -> impl IntoElement {
    div().text_size(px(12.)).text_color(active_tokens(cx).fg_muted.hsla()).child(text)
}

impl SettingsView {
    fn busy_overlay(&self, busy: Busy, cx: &mut Context<Self>) -> AnyElement {
        let t = active_tokens(cx);
        div()
            .id("settings-busy")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(t.canvas.hsla().opacity(0.8))
            .occlude()
            .child(progress_card(&busy, cx))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn section_indices_follow_the_page_order() {
        assert_eq!(section_index(SettingsSection::Shortcuts), 1);
        assert_eq!(section_index(SettingsSection::About), 7);
        assert_eq!(SECTIONS.len(), 7);
    }

    #[test]
    fn busy_percent_is_unknown_until_a_total_is_reported() {
        let busy = Busy::new("正在导出备份…");
        assert_eq!(busy.percent(), None);
        busy.total.store(200, Ordering::Relaxed);
        busy.done.store(50, Ordering::Relaxed);
        assert_eq!(busy.percent(), Some(25.0));
        busy.done.store(500, Ordering::Relaxed);
        assert_eq!(busy.percent(), Some(100.0));
    }

    #[test]
    fn select_options_cover_the_allowed_values() {
        let values: Vec<String> = max_results_options().into_iter().map(|(v, _)| v).collect();
        assert_eq!(values, ["5", "10", "20", "50", "100"]);
        let trash: Vec<String> = trash_options().into_iter().map(|(v, _)| v).collect();
        assert_eq!(trash, ["", "7", "30", "90"]);
    }
}
