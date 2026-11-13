//! 嵌套 KWin 验收中的“被测应用”：用 `searchis-platform` 的生产实现组装一个最小常驻进程，
//! 输出可断言的日志行。只用于 `tools/acceptance/run.sh`。
//!
//! 子命令：
//!   app                  常驻：启动即建立注入设备（预热）、剪贴板持有者、单实例 IPC；
//!                        从 stdin 读取控制指令（见 `app_command`），平台事件打印为 `EVENT …`
//!   send <flag>          第二实例：单实例锁被占用时转发命令，退出码 0=已送达，
//!                        2=没有运行中的实例（调用方应启动新实例），3=未送达
//!   caps                 一次性能力检测（不建立注入设备，依据为注册表）
//!   fallback <text>      一次性：建立注入设备、复制文本、尝试 Ctrl+V，打印结果后持有剪贴板 3 秒
//!   hold-shortcut <组合键> [秒]   另一个组件占用该全局快捷键并保持（G6：设置视图快捷键冲突验收）
//!   shortcut             KGlobalAccel 场景：注册 Alt+O、冲突保留、等待按键/调用信号
//!
//! 日志只含状态与错误码，不含剪贴板内容（与产品日志规则一致）。

use std::{
    io::BufRead,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};

use searchis_core::ports::{FormatClipboard, TextClipboard};
use searchis_platform::{
    capability,
    clipboard::WaylandClipboard,
    event_channel,
    ipc::{self, BindError, IpcServer, SendError},
    kglobalaccel::{self, GlobalShortcut},
    paster::Paster,
    AppCommand, PlatformEvent,
};

macro_rules! out {
    ($($arg:tt)*) => {{
        println!($($arg)*);
    }};
}

fn caps_json(paster: Option<&Paster>) -> String {
    serde_json::to_string(&capability::detect(paster)).unwrap_or_default()
}

fn result_line<E: std::fmt::Display>(name: &str, r: Result<(), E>) {
    match r {
        Ok(()) => out!("{name} ok"),
        Err(e) => out!("{name} err {e}"),
    }
}

fn app() {
    let server = match IpcServer::bind() {
        Ok(server) => server,
        Err(BindError::AlreadyRunning) => {
            out!("APP_ALREADY_RUNNING");
            std::process::exit(4);
        }
        Err(BindError::Io(e)) => {
            out!("APP_IPC_ERROR {e}");
            std::process::exit(5);
        }
    };
    // 与产品启动顺序一致：注入设备在启动时建立并预热，之后常驻复用。
    let paster = Paster::start();
    let clipboard = WaylandClipboard::start();
    let (tx, rx) = event_channel();
    let _ipc = server.serve(tx);
    let _ = paster.probe();
    out!("APP_READY paster={:?}", paster.status());

    // 剪贴板被接管时打印一次 CLIP_RELEASED。
    let watch = clipboard.clone();
    let was_owned = Arc::new(AtomicBool::new(false));
    std::thread::spawn(move || loop {
        let owned = watch.owns_selection();
        if was_owned.swap(owned, Ordering::SeqCst) && !owned {
            out!("CLIP_RELEASED");
        }
        std::thread::sleep(Duration::from_millis(30));
    });

    // 控制指令与平台事件在主线程串行处理；收到 Quit 后正常退出（IPC 句柄 drop 删除 socket）。
    let (input_tx, input) = std::sync::mpsc::channel::<Input>();
    let lines = input_tx.clone();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if lines.send(Input::Line(line)).is_err() {
                break;
            }
        }
        let _ = lines.send(Input::StdinClosed);
    });
    std::thread::spawn(move || {
        while let Ok(event) = rx.recv_blocking() {
            if input_tx.send(Input::Event(event)).is_err() {
                break;
            }
        }
    });
    for message in input {
        match message {
            Input::Line(line) if line.trim() == "quit" => break,
            Input::Line(line) => app_command(line.trim(), &paster, &clipboard),
            // 无控制输入时（stdin 为 /dev/null）继续作为常驻实例运行，直到 Quit 或被杀死。
            Input::StdinClosed => out!("APP_STDIN_CLOSED"),
            Input::Event(PlatformEvent::Command { command, source, .. }) => {
                out!("EVENT {command:?} {source:?}");
                if command == AppCommand::Quit {
                    break;
                }
            }
            Input::Event(other) => out!("EVENT {other:?}"),
        }
    }
    out!("APP_EXIT");
}

enum Input {
    Line(String),
    StdinClosed,
    Event(PlatformEvent),
}

fn app_command(line: &str, paster: &Paster, clipboard: &WaylandClipboard) {
    let (cmd, arg) = line.split_once(' ').unwrap_or((line, ""));
    match cmd {
        "" => {}
        "copy-text" => result_line(
            "COPY_TEXT",
            clipboard.write_text(arg.to_owned()).map_err(|e| e.code),
        ),
        "copy-formats" => {
            // text/html 取文件字节；text/plain 为固定短文本（规范化会补 charset 别名）。
            let html = match std::fs::read(Path::new(arg)) {
                Ok(bytes) => bytes,
                Err(e) => return out!("COPY_FORMATS err read {e}"),
            };
            let bytes = html.len();
            let r = clipboard
                .set_formats(vec![
                    ("text/html".into(), html),
                    ("text/plain".into(), b"searchis acceptance plain".to_vec()),
                ])
                .map_err(|e| e.code);
            result_line("COPY_FORMATS", r);
            out!("COPY_FORMATS_BYTES {bytes}");
        }
        "paste" => result_line("PASTE", paster.inject_ctrl_v().map_err(|e| e.code)),
        "owned" => out!("CLIP_OWNED {}", clipboard.owns_selection()),
        "caps" => out!("CAPS {}", caps_json(Some(paster))),
        "status" => out!("PASTER_STATUS {:?}", paster.status()),
        other => out!("UNKNOWN_COMMAND {other}"),
    }
}

fn send(flag: &str) -> i32 {
    let Some(command) = AppCommand::from_cli_flag(flag) else {
        out!("SEND unknown flag");
        return 64;
    };
    // 与 G3 二进制的约定一致：先尝试成为唯一实例；锁被占用则转发。
    match IpcServer::bind() {
        Ok(server) => {
            drop(server);
            out!("SEND no-instance");
            2
        }
        Err(BindError::AlreadyRunning) => {
            match ipc::send_with_retry(command, Duration::from_secs(2)) {
                Ok(()) => {
                    out!("SEND delivered {}", command.wire_name());
                    0
                }
                Err(SendError::NoInstance) => {
                    out!("SEND no-instance");
                    2
                }
                Err(SendError::NotDelivered(why)) => {
                    out!("SEND not-delivered {why}");
                    3
                }
            }
        }
        Err(BindError::Io(e)) => {
            out!("SEND io {e}");
            3
        }
    }
}

fn fallback(text: &str) {
    let paster = Paster::start();
    let clipboard = WaylandClipboard::start();
    out!("FALLBACK_PROBE {:?}", paster.probe());
    result_line("COPY_TEXT", clipboard.write_text(text.to_owned()).map_err(|e| e.code));
    result_line("PASTE", paster.inject_ctrl_v().map_err(|e| e.code));
    out!("PASTER_STATUS {:?}", paster.status());
    out!("FALLBACK_HOLDING");
    std::thread::sleep(Duration::from_secs(3));
}

fn shortcut() {
    let shortcut = match GlobalShortcut::connect() {
        Ok(s) => s,
        Err(e) => {
            out!("SHORTCUT_CONNECT err {}", e.code);
            return;
        }
    };
    match shortcut.set("Alt+O") {
        Ok(a) => out!("SHORTCUT_SET ok {a}"),
        Err(e) => out!("SHORTCUT_SET err {}", e.code),
    }
    // 另一个组件占用 Ctrl+Alt+K，Searchis 改用它必须失败且保留 Alt+O。
    let other = zbus::blocking::Connection::session()
        .ok()
        .and_then(|conn| GlobalShortcut::with_connection(conn, "searchis-acceptance-other", "launch").ok());
    match other.as_ref().map(|o| o.set("Ctrl+Alt+K")) {
        Some(Ok(a)) => out!("OTHER_SET ok {a}"),
        Some(Err(e)) => out!("OTHER_SET err {}", e.code),
        None => out!("OTHER_SET err connect"),
    }
    match shortcut.set("Ctrl+Alt+K") {
        Ok(a) => out!("SHORTCUT_CHANGE ok {a}"),
        Err(e) => out!("SHORTCUT_CHANGE err {}", e.code),
    }
    match shortcut.current() {
        Ok(Some(a)) => out!("SHORTCUT_CURRENT {a}"),
        Ok(None) => out!("SHORTCUT_CURRENT none"),
        Err(e) => out!("SHORTCUT_CURRENT err {}", e.code),
    }
    let (tx, rx) = event_channel();
    let _listener = shortcut.listen(tx);
    std::thread::sleep(Duration::from_millis(500));
    out!("SHORTCUT_LISTENING");
    // 先等驱动按下真实组合键（Alt+O 经 KWin 输入管线触发），再用 invokeShortcut 验证一次。
    match recv_timeout(&rx, Duration::from_secs(10)) {
        Some(event) => out!("SHORTCUT_KEY_EVENT {event:?}"),
        None => out!("SHORTCUT_KEY_EVENT none"),
    }
    if let Ok(conn) = zbus::blocking::Connection::session() {
        let _ = kglobalaccel::invoke(&conn, kglobalaccel::COMPONENT, kglobalaccel::ACTION);
    }
    match recv_timeout(&rx, Duration::from_secs(5)) {
        Some(event) => out!("SHORTCUT_INVOKE_EVENT {event:?}"),
        None => out!("SHORTCUT_INVOKE_EVENT none"),
    }
}

/// 以另一个组件占用 `combo` 并保持 `seconds` 秒（默认 120）；Searchis 改用它必须得到 SHORTCUT_CONFLICT。
fn hold_shortcut(combo: &str, seconds: u64) -> i32 {
    let other = zbus::blocking::Connection::session()
        .ok()
        .and_then(|conn| GlobalShortcut::with_connection(conn, "searchis-acceptance-holder", "hold").ok());
    match other.as_ref().map(|o| o.set(combo)) {
        Some(Ok(a)) => out!("HOLD_SET ok {a}"),
        Some(Err(e)) => {
            out!("HOLD_SET err {}", e.code);
            return 1;
        }
        None => {
            out!("HOLD_SET err connect");
            return 1;
        }
    }
    std::thread::sleep(Duration::from_secs(seconds));
    0
}

fn recv_timeout<T>(rx: &async_channel::Receiver<T>, timeout: Duration) -> Option<T> {
    let deadline = std::time::Instant::now() + timeout;
    loop {
        if let Ok(v) = rx.try_recv() {
            return Some(v);
        }
        if std::time::Instant::now() >= deadline {
            return None;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match args.first().map(String::as_str) {
        Some("app") => {
            app();
            0
        }
        Some("send") => send(args.get(1).map(String::as_str).unwrap_or("")),
        Some("caps") => {
            out!("CAPS {}", caps_json(None));
            0
        }
        Some("fallback") => {
            fallback(args.get(1).map(String::as_str).unwrap_or("fallback"));
            0
        }
        Some("shortcut") => {
            shortcut();
            0
        }
        Some("hold-shortcut") => hold_shortcut(
            args.get(1).map(String::as_str).unwrap_or("Ctrl+Alt+J"),
            args.get(2).and_then(|n| n.parse().ok()).unwrap_or(120),
        ),
        _ => {
            eprintln!("usage: searchis-accept-probe app|send <flag>|caps|fallback <text>|shortcut|hold-shortcut <combo>");
            64
        }
    };
    std::process::exit(code);
}
