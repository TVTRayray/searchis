//! 常驻进程：启动顺序、全局状态与应用命令通道。
//!
//! 启动顺序（契约 32）：日志 → core service（数据库失败进入只读错误页）→ 平台层
//! （注入设备、剪贴板持有者、KGlobalAccel、托盘、IPC）→ gpui 初始化与主题 → 预热检索资源。
//! 任一平台能力不可用都只记录错误码，不阻止启动。

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use async_channel::Receiver;
use gpui_kit::{AnyWindowHandle, App, Entity, Global, QuitMode};
use searchis_core::error::AppError;
use searchis_core::logging::DiagnosticLogger;
use searchis_core::model::{ManagerRequest, SearchInput};
use searchis_core::service::SnippetService;
use searchis_core::storage::Repository;
use searchis_platform::clipboard::WaylandClipboard;
use searchis_platform::ipc::{IpcHandle, IpcServer};
use searchis_platform::kglobalaccel::GlobalShortcut;
use searchis_platform::paster::Paster;
use searchis_platform::tray::Tray;
use searchis_platform::{EventSender, PlatformEvent, event_channel};

use crate::assets::{AppAssets, register_fonts};
use crate::command::{AppCommand, SettingsSection};
use crate::paste::{NoClipboard, NoInjector, PasterInjector, injector_disabled_for_acceptance};
use crate::probe;
use crate::theme::{self, AppTheme, ThemePreference};
use crate::windows::manager::{self, ManagerRoute, ManagerWindow};
use crate::windows::quick_search::{self, actions::Ports};

/// core 服务；数据库打不开时 `service` 为 None，界面显示 `startup_error`（沿用 Tauri 版语义）。
pub struct CoreState {
    pub service: Option<Arc<SnippetService>>,
    pub startup_error: Option<AppError>,
    pub logger: Arc<DiagnosticLogger>,
}

impl CoreState {
    /// 数据库不可用时界面展示的错误（与 Tauri 版 `AppState::service` 的回退一致）。
    pub fn unavailable_error(&self) -> Option<AppError> {
        match &self.service {
            Some(_) => None,
            None => Some(self.startup_error.clone().unwrap_or_else(|| {
                AppError::new("DB_OPEN_FAILED", "数据库未初始化。请重启应用或检查数据目录。")
            })),
        }
    }
}

/// 常驻平台句柄；退出时按顺序释放（托盘、IPC、剪贴板持有者、注入设备）。
#[derive(Default)]
struct PlatformHandles {
    paster: Option<Paster>,
    clipboard: Option<WaylandClipboard>,
    tray: Option<Tray>,
    ipc: Option<IpcHandle>,
}

/// 应用外壳的全局状态（只在 UI 线程访问）。
pub struct Shell {
    pub core: CoreState,
    platform: PlatformHandles,
    manager: Option<(AnyWindowHandle, Entity<ManagerWindow>)>,
    quick_search: Option<AnyWindowHandle>,
    /// 最近一次切换命令到达 UI 线程的时刻，用于唤起延迟测量。
    pub(crate) toggle_requested_at: Option<Instant>,
    pub(crate) quick_search_opens: u32,
    /// 自动粘贴先销毁了检索窗口、之后注入或计数失败：下次唤起检索窗口时显示。
    quick_search_notice: Option<AppError>,
}

impl Global for Shell {}

impl Shell {
    pub fn paster(&self) -> Option<&Paster> {
        self.platform.paster.as_ref()
    }

    pub fn clipboard(&self) -> Option<&WaylandClipboard> {
        self.platform.clipboard.as_ref()
    }

    pub(crate) fn set_quick_search_notice(&mut self, error: AppError) {
        self.quick_search_notice = Some(error);
    }

    pub(crate) fn take_quick_search_notice(&mut self) -> Option<AppError> {
        self.quick_search_notice.take()
    }
}

/// 检索窗口动作使用的平台端口：剪贴板持有者与常驻注入设备（缺失时用失败替身，退化为仅复制）。
pub fn paste_ports(cx: &App) -> Ports {
    let shell = cx.global::<Shell>();
    let (text, formats): (Arc<dyn searchis_core::ports::TextClipboard>, Arc<dyn searchis_core::ports::FormatClipboard>) =
        match shell.clipboard() {
            Some(clipboard) => (Arc::new(clipboard.clone()), Arc::new(clipboard.clone())),
            None => (Arc::new(NoClipboard), Arc::new(NoClipboard)),
        };
    let injector: Arc<dyn searchis_core::ports::PasteInjector> = match shell.paster() {
        Some(paster) if !injector_disabled_for_acceptance() => Arc::new(PasterInjector(paster.clone())),
        _ => Arc::new(NoInjector),
    };
    Ports {
        text,
        formats,
        injector,
    }
}

fn log_dir() -> PathBuf {
    searchis_core::paths::app_log_dir()
        .unwrap_or_else(|| searchis_platform::ipc::runtime_dir().join("searchis-logs"))
}

fn open_core(logger: &Arc<DiagnosticLogger>) -> CoreState {
    let dirs = searchis_core::paths::app_data_dir().zip(searchis_core::paths::app_config_dir());
    let opened = match dirs {
        Some((data_dir, config_dir)) => Repository::open_with_paths(&data_dir, &config_dir).map(|repo| {
            SnippetService::new(repo)
                .with_file_opener(Arc::new(searchis_platform::files::SystemFileOpener))
                .with_templates(data_dir.join("templates"))
        }),
        None => Err(AppError::new(
            "DB_OPEN_FAILED",
            "无法确定应用数据目录。请检查 HOME 或 XDG_DATA_HOME 环境变量。",
        )),
    };
    match opened {
        Ok(service) => CoreState {
            service: Some(Arc::new(service)),
            startup_error: None,
            logger: Arc::clone(logger),
        },
        Err(error) => {
            logger.failure("database_startup", &error);
            probe::emit("database-error", &[("code", &error.code)]);
            CoreState {
                service: None,
                startup_error: Some(error),
                logger: Arc::clone(logger),
            }
        }
    }
}

fn saved_preferences(core: &CoreState) -> (ThemePreference, Option<String>) {
    match core.service.as_ref().map(|s| s.get_settings(false)) {
        Some(Ok(response)) => (
            ThemePreference::parse(&response.settings.theme),
            Some(response.settings.global_shortcut),
        ),
        Some(Err(error)) => {
            core.logger.failure("settings_load", &error);
            (ThemePreference::System, None)
        }
        None => (ThemePreference::System, None),
    }
}

/// KGlobalAccel：后台线程注册与监听，服务缺失时只记录错误码。
fn start_global_shortcut(shortcut: Option<String>, events: EventSender, logger: Arc<DiagnosticLogger>) {
    let spawned = std::thread::Builder::new()
        .name("searchis-shortcut-setup".into())
        .spawn(move || match GlobalShortcut::connect() {
            Ok(global) => {
                if let Some(shortcut) = shortcut.filter(|s| !s.is_empty()) {
                    match global.set(&shortcut) {
                        Ok(_) => logger.record("shortcut_register", "OK"),
                        Err(error) => logger.failure("shortcut_register", &error),
                    }
                }
                probe::emit("platform", &[("kglobalaccel", &"ok")]);
                // 监听线程自持连接；本线程结束不影响监听。
                drop(global.listen(events));
            }
            Err(error) => {
                logger.failure("shortcut_register", &error);
                probe::emit("platform", &[("kglobalaccel", &error.code)]);
            }
        });
    if spawned.is_err() {
        // 线程未能创建：闭包（连同 logger）已被丢弃，这里无从记录；全局快捷键视为不可用。
        probe::emit("platform", &[("kglobalaccel", &"KGLOBALACCEL_UNAVAILABLE")]);
    }
}

fn start_platform(
    ipc: Option<IpcServer>,
    shortcut: Option<String>,
    events: &EventSender,
    logger: &Arc<DiagnosticLogger>,
) -> PlatformHandles {
    // 注入设备在启动时建立并常驻复用（宪法 §5）；剪贴板持有者使用独立连接与线程。
    let paster = Paster::start();
    let clipboard = WaylandClipboard::start();
    start_global_shortcut(shortcut, events.clone(), Arc::clone(logger));
    let tray = match Tray::spawn(events.clone(), "searchis") {
        Ok(tray) => Some(tray),
        Err(_) => {
            logger.record("tray_register", "TRAY_UNAVAILABLE");
            probe::emit("platform", &[("tray", &"unavailable")]);
            None
        }
    };
    let ipc = ipc.map(|server| server.serve(events.clone()));
    if ipc.is_none() {
        logger.record("ipc_bind", "IPC_UNAVAILABLE");
    }
    PlatformHandles {
        paster: Some(paster),
        clipboard: Some(clipboard),
        tray,
        ipc,
    }
}

/// 启动常驻进程并进入 gpui 事件循环。`command` 为启动后立即执行的命令（`--background` 时为 None）。
pub fn run(command: Option<AppCommand>, ipc: Option<IpcServer>) {
    // 1. 日志
    let logger = Arc::new(DiagnosticLogger::open(&log_dir()));
    logger.record(
        "startup_environment",
        &format!(
            "OK_{}_{}_{}_{}",
            std::env::consts::OS,
            std::env::consts::ARCH,
            std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_else(|_| "unknown".into()),
            std::env::var("XDG_SESSION_TYPE").unwrap_or_else(|_| "unknown".into()),
        ),
    );
    // 2. core service
    let core = open_core(&logger);
    let (preference, shortcut) = saved_preferences(&core);
    // 跟随系统且启动即开窗：并行读取门户外观，供首个窗口等待 gpui 外观对齐（见 theme::system）。
    let system_appearance = (preference == ThemePreference::System
        && command.is_some_and(|c| c != AppCommand::Quit))
    .then(theme::system::spawn_read);
    // 3. 平台层
    let (events, receiver) = event_channel();
    let platform = start_platform(ipc, shortcut, &events, &logger);
    probe::emit("platform-started", &[]);

    // 4. gpui 初始化与主题
    gpui_kit::application()
        .with_assets(AppAssets)
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx: &mut App| {
            gpui_kit::init(cx);
            if register_fonts(cx).is_err() {
                logger.record("fonts_register", "FONT_REGISTER_FAILED");
            }
            // 首帧主题：在创建任何窗口之前解析并应用。
            theme::apply_theme(cx, preference);
            probe::emit("theme", &[("palette", &palette_name(cx))]);
            quick_search::init(cx);
            manager::init(cx);
            cx.set_global(Shell {
                core,
                platform,
                manager: None,
                quick_search: None,
                toggle_requested_at: None,
                quick_search_opens: 0,
                quick_search_notice: None,
            });
            spawn_event_loop(receiver, cx);
            // 5. 预热检索服务（检索索引在后台建立好，首次唤起不等待它）。
            prewarm(cx);
            probe::emit("ready", &[]);
            if let Some(command) = command {
                match system_appearance {
                    Some(appearance) => dispatch_after_appearance_settles(command, appearance, cx),
                    None => dispatch(command, cx),
                }
            }
        });
}

/// 启动命令会开窗且主题跟随系统：等 gpui 收到门户外观（与本进程读到的一致）再执行，
/// 首帧不先画浅色再切深色。门户读不到或超时则立即执行，之后由外观观察者纠正。
fn dispatch_after_appearance_settles(
    command: AppCommand,
    portal: std::sync::mpsc::Receiver<Option<gpui_kit::WindowAppearance>>,
    cx: &mut App,
) {
    let deadline = Instant::now() + theme::system::SETTLE_TIMEOUT;
    cx.spawn(async move |cx| {
        let expected = loop {
            match portal.try_recv() {
                Ok(appearance) => break appearance,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => break None,
                Err(std::sync::mpsc::TryRecvError::Empty) if Instant::now() >= deadline => break None,
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    cx.background_executor().timer(SETTLE_POLL).await;
                }
            }
        };
        if let Some(expected) = expected {
            while Instant::now() < deadline
                && cx.update(|cx| cx.window_appearance()) != expected
            {
                cx.background_executor().timer(SETTLE_POLL).await;
            }
        }
        cx.update(|cx| {
            let preference = cx.global::<AppTheme>().preference;
            let before = cx.global::<AppTheme>().palette;
            theme::apply_theme(cx, preference);
            if cx.global::<AppTheme>().palette != before {
                probe::emit("theme", &[("palette", &palette_name(cx)), ("by", &"system")]);
            }
            dispatch(command, cx);
        });
    })
    .detach();
}

const SETTLE_POLL: std::time::Duration = std::time::Duration::from_millis(5);

fn palette_name(cx: &App) -> &'static str {
    cx.global::<AppTheme>().palette.name()
}

fn prewarm(cx: &mut App) {
    let Some(service) = cx.global::<Shell>().core.service.clone() else {
        return;
    };
    cx.background_executor()
        .spawn(async move {
            let _ = service.search(SearchInput {
                query: String::new(),
                limit: 20,
            });
        })
        .detach();
}

/// 平台事件 → 应用命令，在 UI 线程逐个执行。
fn spawn_event_loop(receiver: Receiver<PlatformEvent>, cx: &mut App) {
    cx.spawn(async move |cx| {
        while let Ok(event) = receiver.recv().await {
            let PlatformEvent::Command { command, .. } = event else {
                continue;
            };
            let command = AppCommand::from(command);
            cx.update(|cx| dispatch(command, cx));
        }
    })
    .detach();
}

/// 执行一条应用命令（托盘、IPC、快捷键与窗口内入口共用）。
pub fn dispatch(command: AppCommand, cx: &mut App) {
    probe::emit("command", &[("name", &command.name())]);
    match command {
        AppCommand::ToggleQuickSearch => {
            cx.global_mut::<Shell>().toggle_requested_at = Some(Instant::now());
            if !close_quick_search(cx) {
                open_quick_search(cx);
            }
        }
        AppCommand::ShowQuickSearch => {
            cx.global_mut::<Shell>().toggle_requested_at = Some(Instant::now());
            if !quick_search_open(cx) {
                open_quick_search(cx);
            }
        }
        AppCommand::ShowManager => show_manager(None, cx),
        AppCommand::NewSnippet => show_manager(Some(ManagerRoute::NewSnippet), cx),
        AppCommand::OpenSettings(section) => show_manager(Some(ManagerRoute::Settings(section)), cx),
        AppCommand::OpenAbout => show_manager(Some(ManagerRoute::Settings(SettingsSection::About)), cx),
        AppCommand::Quit => quit(cx),
    }
}

fn quick_search_open(cx: &mut App) -> bool {
    let Some(handle) = cx.global::<Shell>().quick_search else {
        return false;
    };
    handle.update(cx, |_, _, _| ()).is_ok()
}

/// 关闭已打开的检索窗口；返回是否确实关闭了一个窗口。
fn close_quick_search(cx: &mut App) -> bool {
    let Some(handle) = cx.global_mut::<Shell>().quick_search.take() else {
        return false;
    };
    let closed = handle.update(cx, |_, window, _| window.remove_window()).is_ok();
    if closed {
        probe::emit("quick-search-closed", &[("by", &"toggle")]);
    }
    closed
}

fn open_quick_search(cx: &mut App) {
    let error = cx.global::<Shell>().core.unavailable_error();
    match quick_search::open(error, cx) {
        Ok(handle) => {
            let shell = cx.global_mut::<Shell>();
            shell.quick_search = Some(handle);
            shell.quick_search_opens += 1;
        }
        Err(_) => {
            cx.global::<Shell>()
                .core
                .logger
                .record("quick_search_open", "LAYER_SHELL_UNAVAILABLE");
            probe::emit("quick-search-open-failed", &[]);
        }
    }
}

/// 显示管理窗口：已有窗口时激活（`activate_window`）并按需导航，否则新建。
fn show_manager(route: Option<ManagerRoute>, cx: &mut App) {
    if let Some((handle, view)) = cx.global::<Shell>().manager.clone()
        && handle
            .update(cx, |_, window, cx| {
                window.activate_window();
                if let Some(route) = route {
                    view.update(cx, |view, cx| view.navigate(route, window, cx));
                }
            })
            .is_ok()
    {
        probe::emit("manager-activated", &[]);
        return;
    }
    let error = cx.global::<Shell>().core.unavailable_error();
    match manager::open(route.unwrap_or(ManagerRoute::Library), error, cx) {
        Ok(opened) => cx.global_mut::<Shell>().manager = Some(opened),
        Err(_) => {
            cx.global::<Shell>()
                .core
                .logger
                .record("manager_open", "WINDOW_OPEN_FAILED");
            probe::emit("manager-open-failed", &[]);
        }
    }
}

/// 检索窗口 Ctrl+E / Ctrl+N：显示管理窗口并交给它编辑目标或预填 Key。
pub fn show_manager_request(request: ManagerRequest, cx: &mut App) {
    show_manager(None, cx);
    if let Some((handle, view)) = cx.global::<Shell>().manager.clone() {
        let _ = handle.update(cx, |_, window, cx| {
            view.update(cx, |view, cx| view.apply_request(request, window, cx));
        });
    }
}

/// 管理窗口左栏底部“切换主题”：浅/深互换，立即应用并保存到设置。
pub fn toggle_theme(cx: &mut App) {
    let next = theme::toggled(cx.global::<AppTheme>().palette);
    set_theme(next, cx);
}

/// 设置视图“外观主题”与左栏切换共用：立即应用主题并保存到设置（失败只记录错误码）。
pub fn set_theme(next: ThemePreference, cx: &mut App) {
    theme::apply_theme(cx, next);
    probe::emit("theme", &[("palette", &palette_name(cx))]);
    let core = &cx.global::<Shell>().core;
    if let Some(service) = &core.service {
        let saved = service.get_settings(false).and_then(|current| {
            service.update_settings(
                "theme",
                &serde_json::Value::from(next.as_setting()),
                current.revision,
            )
        });
        if let Err(error) = saved {
            core.logger.failure("settings_update", &error);
        }
    }
}

/// 退出：关闭窗口，释放托盘、IPC、剪贴板持有者与注入设备，然后结束进程。
fn quit(cx: &mut App) {
    let platform = std::mem::take(&mut cx.global_mut::<Shell>().platform);
    let PlatformHandles {
        paster,
        clipboard,
        tray,
        ipc,
    } = platform;
    if let Some(tray) = tray {
        tray.shutdown();
    }
    if let Some(ipc) = ipc {
        ipc.shutdown();
    }
    drop(clipboard);
    drop(paster);
    cx.global::<Shell>().core.logger.record("shutdown", "OK");
    probe::emit("quit", &[]);
    cx.quit();
}
