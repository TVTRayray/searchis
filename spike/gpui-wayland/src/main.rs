//! Searchis GPUI Wayland spike.
//!
//! Modes:
//!   target                 normal window with a focused input; logs TARGET_VALUE=...
//!   popup [--cycles N]     layer-shell quick-search popup; Enter copies (html+text),
//!                          closes the popup, then injects Ctrl+V via fake_input
//!   inject <ascii> [enter] types text through fake_input (test driver)
//!   copy <text>            owns the clipboard via ext-data-control for 5 s

mod wl;

use std::{
    sync::OnceLock,
    time::{Duration, Instant},
};

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::*;
use gpui_kit::*;

static START: OnceLock<Instant> = OnceLock::new();

fn ms() -> u128 {
    START.get_or_init(Instant::now).elapsed().as_millis()
}

macro_rules! log {
    ($($arg:tt)*) => {{
        println!("[{:>6}ms] {}", ms(), format!($($arg)*));
        use std::io::Write as _;
        let _ = std::io::stdout().flush();
    }};
}

fn log_keys(cx: &mut App, who: &'static str) {
    cx.intercept_keystrokes(move |ev, _, _| {
        let k = &ev.keystroke;
        log!("{who}_KEY key={:?} char={:?} mods={:?}", k.key, k.key_char, k.modifiers);
    })
    .detach();
}

// ---------------------------------------------------------------------------
// target window
// ---------------------------------------------------------------------------

struct Target {
    input: Entity<InputState>,
    _subs: Vec<Subscription>,
}

impl Target {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("paste target"));
        let subs = vec![cx.subscribe_in(&input, window, |_, state, ev: &InputEvent, _, cx| {
            match ev {
                InputEvent::Change => log!("TARGET_VALUE={}", state.read(cx).value()),
                InputEvent::Focus => log!("TARGET_FOCUS"),
                InputEvent::Blur => log!("TARGET_BLUR"),
                _ => {}
            }
        })];
        Self { input, _subs: subs }
    }
}

impl Render for Target {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        v_flex().p_5().gap_2().size_full().child("spike target").child(Input::new(&self.input))
    }
}

fn run_target() {
    gpui_kit::application().run(|cx| {
        gpui_kit::init(cx);
        log_keys(cx, "TARGET");
        let options = WindowOptions {
            titlebar: Some(TitlebarOptions {
                title: Some("spike-target".into()),
                ..Default::default()
            }),
            window_bounds: Some(WindowBounds::centered(size(px(600.), px(200.)), cx)),
            app_id: Some("searchis-spike-target".into()),
            ..Default::default()
        };
        gpui_kit::open_window(options, cx, |window, cx| {
            let view = cx.new(|cx| Target::new(window, cx));
            if std::env::var("SPIKE_TARGET_NO_FOCUS").unwrap_or_default().is_empty() {
                let handle = view.read(cx).input.read(cx).focus_handle(cx);
                window.focus(&handle, cx);
            }
            view
        })
        .expect("open target");
        log!("TARGET_OPEN");
    });
}

// ---------------------------------------------------------------------------
// layer-shell popup
// ---------------------------------------------------------------------------

struct Popup {
    input: Entity<InputState>,
    first_frame_logged: bool,
    _subs: Vec<Subscription>,
}

struct Cycles(usize);
impl Global for Cycles {}

/// Optional "manager" toplevel opened at startup, re-activated from the popup.
struct Manager(Option<WindowHandle<Target>>);
impl Global for Manager {}

type PasteReply = std::sync::mpsc::Sender<Result<(), String>>;

/// One long-lived fake-input device for the whole app session, created at
/// startup, so the seat never changes while the user is typing.
struct Paster(std::sync::mpsc::Sender<PasteReply>);
impl Global for Paster {}

fn start_paster() -> Paster {
    let (tx, rx) = std::sync::mpsc::channel::<PasteReply>();
    std::thread::Builder::new()
        .name("paster".into())
        .spawn(move || {
            let mut fake = match wl::FakeInput::connect() {
                Ok(fake) => {
                    log!("PASTER_READY");
                    Some(fake)
                }
                Err(err) => {
                    log!("PASTER_UNAVAILABLE {err:#}");
                    None
                }
            };
            for reply in rx {
                let result = match fake.as_mut() {
                    Some(fake) => fake
                        .chord(wl::KEY_LEFTCTRL, wl::KEY_V)
                        .and_then(|()| fake.flush())
                        .map_err(|e| format!("{e:#}")),
                    None => Err("fake_input unavailable".into()),
                };
                let _ = reply.send(result);
            }
        })
        .expect("spawn paster");
    Paster(tx)
}

impl Popup {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("搜索片段…"));
        let subs = vec![cx.subscribe_in(&input, window, |_, state, ev: &InputEvent, window, cx| {
            match ev {
                InputEvent::Change => log!("POPUP_CHANGE={}", state.read(cx).value()),
                InputEvent::Focus => log!("POPUP_FOCUS"),
                InputEvent::Blur => log!("POPUP_BLUR"),
                InputEvent::PressEnter { .. } => {
                    let value = state.read(cx).value().to_string();
                    log!("POPUP_ENTER value={value}");
                    commit(value, window, cx);
                }
            }
        })];
        Self { input, first_frame_logged: false, _subs: subs }
    }
}

impl Render for Popup {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.first_frame_logged {
            self.first_frame_logged = true;
            log!("POPUP_FIRST_RENDER");
            if let Some(delay) = std::env::var("SPIKE_REFOCUS_MS").ok().filter(|v| !v.is_empty()) {
                // Workaround under test: force text-input disable -> enable so the
                // compositor sees an enabled-state transition for this surface.
                let delay: u64 = delay.parse().unwrap_or(50);
                let input = self.input.clone();
                cx.spawn_in(window, async move |_, cx| {
                    cx.background_executor().timer(Duration::from_millis(delay)).await;
                    let _ = cx.update(|window, cx| {
                        window.blur(cx);
                        log!("POPUP_REFOCUS blur");
                    });
                    cx.background_executor().timer(Duration::from_millis(150)).await;
                    let _ = cx.update(|window, cx| {
                        let handle = input.read(cx).focus_handle(cx);
                        window.focus(&handle, cx);
                        log!("POPUP_REFOCUS focus");
                    });
                })
                .detach();
            }
        }
        div().size_full().p_2().child(
            v_flex()
                .size_full()
                .p_4()
                .gap_2()
                .rounded_xl()
                .bg(cx.theme().background)
                .border_1()
                .border_color(cx.theme().border)
                .child(Input::new(&self.input).large()),
        )
    }
}

fn commit(value: String, window: &mut Window, cx: &mut App) {
    if value == "m" {
        window.remove_window();
        log!("POPUP_CLOSED (activate manager)");
        let manager = cx.global::<Manager>().0;
        match manager {
            Some(handle) => {
                let result = handle.update(cx, |_, window, _| window.activate_window());
                log!("MANAGER_ACTIVATE_REQUESTED ok={}", result.is_ok());
            }
            None => log!("MANAGER_MISSING"),
        }
        cx.spawn(async move |cx| {
            cx.background_executor().timer(Duration::from_millis(2000)).await;
            cx.update(|cx| cx.quit());
        })
        .detach();
        return;
    }
    let html = format!("<meta charset=\"utf-8\"><b>{value}</b>");
    let entries = vec![
        ("text/html".to_string(), html.into_bytes()),
        ("text/plain;charset=utf-8".to_string(), value.clone().into_bytes()),
        ("text/plain".to_string(), value.clone().into_bytes()),
        ("UTF8_STRING".to_string(), value.into_bytes()),
    ];
    match wl::set_clipboard(entries) {
        Ok(()) => log!("CLIP_SET"),
        Err(err) => log!("CLIP_SET_FAILED {err:#}"),
    }
    window.remove_window();
    log!("POPUP_CLOSED");

    cx.spawn(async move |cx| {
        cx.background_executor().timer(Duration::from_millis(250)).await;
        let (reply_tx, reply_rx) = std::sync::mpsc::channel();
        let sent = cx.update(|cx| cx.global::<Paster>().0.send(reply_tx).is_ok());
        let injected = match sent {
            true => cx
                .background_executor()
                .spawn(async move { reply_rx.recv().unwrap_or_else(|_| Err("paster gone".into())) })
                .await,
            false => Err("paster unavailable".to_string()),
        };
        match injected {
            Ok(()) => log!("PASTE_INJECTED"),
            Err(err) => log!("PASTE_FAILED {err}"),
        }
        cx.background_executor().timer(Duration::from_millis(1500)).await;
        let _ = cx.update(|cx| {
            let remaining = cx.global::<Cycles>().0.saturating_sub(1);
            cx.set_global(Cycles(remaining));
            if remaining > 0 {
                open_popup(cx);
            } else {
                log!("POPUP_DONE");
                cx.quit();
            }
        });
    })
    .detach();
}

fn open_popup(cx: &mut App) {
    use gpui_kit::layer_shell::*;
    let requested = ms();
    let variant = std::env::var("SPIKE_POPUP_KIND").unwrap_or_else(|_| "overlay-exclusive".into());
    log!("POPUP_OPEN_REQUEST kind={variant}");
    let layer = |layer, keyboard_interactivity| {
        WindowKind::LayerShell(LayerShellOptions {
            namespace: "searchis-quick-search".into(),
            layer,
            keyboard_interactivity,
            ..Default::default()
        })
    };
    let kind = match variant.as_str() {
        "overlay-ondemand" => layer(Layer::Overlay, KeyboardInteractivity::OnDemand),
        "top-ondemand" => layer(Layer::Top, KeyboardInteractivity::OnDemand),
        "top-exclusive" => layer(Layer::Top, KeyboardInteractivity::Exclusive),
        "toplevel" => WindowKind::Normal,
        "popup-kind" => WindowKind::PopUp,
        _ => layer(Layer::Overlay, KeyboardInteractivity::Exclusive),
    };
    let bounds = if matches!(kind, WindowKind::LayerShell(_)) {
        WindowBounds::Windowed(Bounds {
            origin: point(px(0.), px(0.)),
            size: size(px(720.), px(140.)),
        })
    } else {
        WindowBounds::centered(size(px(720.), px(140.)), cx)
    };
    let options = WindowOptions {
        titlebar: None,
        window_bounds: Some(bounds),
        app_id: Some("searchis-spike".into()),
        window_background: WindowBackgroundAppearance::Transparent,
        is_resizable: false,
        is_minimizable: false,
        kind,
        ..Default::default()
    };
    match gpui_kit::open_window(options, cx, |window, cx| {
        let view = cx.new(|cx| Popup::new(window, cx));
        let handle = view.read(cx).input.read(cx).focus_handle(cx);
        window.focus(&handle, cx);
        view
    }) {
        Ok(_) => log!("POPUP_OPENED in {}ms", ms() - requested),
        Err(err) => log!("POPUP_OPEN_FAILED {err:#}"),
    }
}

fn run_popup(cycles: usize) {
    gpui_kit::application()
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx| {
            gpui_kit::init(cx);
            log_keys(cx, "POPUP");
            cx.set_global(Cycles(cycles));
            cx.set_global(start_paster());
            if std::env::var("SPIKE_MANAGER").unwrap_or_default().is_empty() {
                cx.set_global(Manager(None));
                open_popup(cx);
            } else {
                let manager = open_manager(cx);
                cx.set_global(Manager(Some(manager)));
                cx.spawn(async move |cx| {
                    cx.background_executor().timer(Duration::from_millis(3000)).await;
                    cx.update(open_popup);
                })
                .detach();
            }
        });
}

fn open_manager(cx: &mut App) -> WindowHandle<Target> {
    let options = WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some("spike-manager".into()),
            ..Default::default()
        }),
        window_bounds: Some(WindowBounds::centered(size(px(900.), px(600.)), cx)),
        app_id: Some("searchis-spike".into()),
        ..Default::default()
    };
    let handle = cx
        .open_window(options, |window, cx| {
            cx.new(|cx| {
                cx.observe_window_activation(window, |_, window, _| {
                    log!("MANAGER_ACTIVE={}", window.is_window_active());
                })
                .detach();
                Target::new(window, cx)
            })
        })
        .expect("open manager");
    log!("MANAGER_OPEN");
    handle
}

// ---------------------------------------------------------------------------
// editor checks (byte-exact line endings + snippet languages)
// ---------------------------------------------------------------------------

const EDITOR_SAMPLES: &[&str] = &[
    "SELECT 1;\r\nSELECT 2;\r\n",
    "old\rmac\rline endings",
    "mixed\r\ncrlf\nlf\rcr",
    "末尾没有换行 中文 \t tab",
    "\r\n\r\n\n\n",
    "",
    "trailing spaces   \r\n  indented\r\n",
];

struct Blank;
impl Render for Blank {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn run_editor_check() {
    use gpui_kit::component::highlighter::Language;
    use gpui_kit::component::input::EditorState;

    gpui_kit::application().run(|cx| {
        gpui_kit::init(cx);
        for name in ["bash", "sql", "yaml", "json", "toml", "ini"] {
            let plain = matches!(Language::from_str(name), Language::Plain);
            log!("LANG {name} highlighter={}", if plain { "none(plain)" } else { "tree-sitter" });
        }
        cx.open_window(WindowOptions::default(), |window, cx| {
            let editor = cx.new(|cx| EditorState::new(window, cx).language("sql"));
            let mut failures = 0;
            for sample in EDITOR_SAMPLES {
                editor.update(cx, |state, cx| state.set_value(*sample, window, cx));
                let value = editor.read(cx).value().to_string();
                if value.as_bytes() == sample.as_bytes() {
                    log!("ROUNDTRIP ok {sample:?}");
                } else {
                    failures += 1;
                    log!("ROUNDTRIP FAIL {sample:?} -> {value:?}");
                }
            }
            log!("EDITOR_CHECK failures={failures}");
            cx.new(|_| Blank)
        })
        .expect("open editor window");
        cx.quit();
    });
}

fn main() -> anyhow::Result<()> {
    let _ = ms();
    let _ = env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn"))
        .format_timestamp_millis()
        .try_init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("target") => run_target(),
        Some("popup") => {
            let cycles = args
                .iter()
                .position(|a| a == "--cycles")
                .and_then(|i| args.get(i + 1))
                .and_then(|n| n.parse().ok())
                .unwrap_or(1);
            run_popup(cycles);
        }
        Some("inject") => {
            let text = args.get(1).cloned().unwrap_or_default();
            let mut fake = wl::FakeInput::connect()?;
            fake.type_ascii(&text)?;
            if args.iter().any(|a| a == "enter") {
                std::thread::sleep(Duration::from_millis(100));
                fake.tap(wl::KEY_ENTER)?;
            }
            fake.flush()?;
            log!("INJECTED {text:?}");
        }
        Some("editor-check") => run_editor_check(),
        Some("driver") => {
            // Long-lived test keyboard: one fake-input device for the whole run.
            // stdin lines: "type <ascii>", "enter", "space".
            let mut fake = wl::FakeInput::connect()?;
            log!("DRIVER_READY");
            for line in std::io::stdin().lines() {
                let line = line?;
                let (cmd, rest) = line.split_once(' ').unwrap_or((line.as_str(), ""));
                match cmd {
                    "type" => fake.type_ascii(rest)?,
                    "enter" => fake.tap(wl::KEY_ENTER)?,
                    "space" => fake.tap(57)?,
                    "" => continue,
                    other => log!("DRIVER_UNKNOWN {other}"),
                }
                fake.flush()?;
                log!("DRIVER {line}");
            }
        }
        Some("copy") => {
            let text = args.get(1).cloned().unwrap_or_else(|| "spike".into());
            wl::set_clipboard(vec![
                ("text/html".into(), format!("<b>{text}</b>").into_bytes()),
                ("text/plain;charset=utf-8".into(), text.into_bytes()),
            ])?;
            log!("COPIED");
            std::thread::sleep(Duration::from_secs(5));
        }
        _ => eprintln!(
            "usage: searchis-gpui-spike target|popup [--cycles N]|inject <text> [enter]|copy <text>"
        ),
    }
    Ok(())
}
