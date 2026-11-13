//! 嵌套 KWin 验收用的“物理键盘”：一个常驻 fake_input 设备，从 stdin（FIFO）读取指令。
//!
//! 只用于 `tools/acceptance/run.sh` 的隔离会话，不进入发布二进制（契约 31：
//! 任意按键注入 API 只允许存在于测试驱动）。
//!
//! 指令（每行一条）：
//!   type <字母/数字/空格/-/./+/_/斜杠>   逐键输入（大写字母、`+`、`_` 经 Shift 输入）
//!   enter | space | backspace | escape | tab | up | down | delete | f1    单键
//!   chord <mod>[+<mod>…]+<key>   组合键，如 `chord alt+o`、`chord ctrl+v`、`chord ctrl+enter`、`chord shift+enter`、`chord ctrl+rbracket`、`chord ctrl+slash`、`chord ctrl+shift+delete`
//!   ctrl-v                       等同 `chord ctrl+v`（契约 31 的指令名）
//!   tap-shift                    单独敲一次 Shift（输入法场景的反向对照）
//!   f2 | home | end              单键（`chord ctrl+end` 等组合同样可用）
//!   pointer <x> <y>              指针移动到输出坐标（绝对，逻辑像素）
//!   pointer-drag <x1> <y1> <x2> <y2>   左键在 (x1,y1) 按下，分 20 步移到 (x2,y2) 后松开（拖放）
//!   click <x> <y>                指针移动到 (x,y) 并单击左键
//!
//! 与产品代码相同的约束：设备在启动时建立并常驻；预热用零位移指针移动，
//! 不用按键（Shift/Ctrl 单击会切换 Rime 中英文，原型报告约束 2）。

use std::{io::BufRead, time::Duration};

use wayland_client::{
    delegate_noop,
    globals::{registry_queue_init, GlobalListContents},
    protocol::wl_registry,
    Connection, Dispatch, EventQueue, QueueHandle,
};
use wayland_protocols_plasma::fake_input::client::org_kde_kwin_fake_input::OrgKdeKwinFakeInput;

const KEY_ENTER: u32 = 28;
const KEY_SPACE: u32 = 57;
const KEY_BACKSPACE: u32 = 14;
const KEY_ESC: u32 = 1;
const KEY_TAB: u32 = 15;
const KEY_UP: u32 = 103;
const KEY_DOWN: u32 = 108;
const KEY_DELETE: u32 = 111;
const KEY_F1: u32 = 59;
const KEY_F2: u32 = 60;
const KEY_HOME: u32 = 102;
const KEY_END: u32 = 107;
const BTN_LEFT: u32 = 0x110;
const KEY_SLASH: u32 = 53;
const KEY_LBRACKET: u32 = 26;
const KEY_RBRACKET: u32 = 27;
const KEY_LEFTCTRL: u32 = 29;
const KEY_LEFTSHIFT: u32 = 42;
const KEY_LEFTALT: u32 = 56;
const KEY_LEFTMETA: u32 = 125;

struct State;

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
delegate_noop!(State: ignore OrgKdeKwinFakeInput);

struct Keyboard {
    queue: EventQueue<State>,
    fake: OrgKdeKwinFakeInput,
    _conn: Connection,
}

impl Keyboard {
    fn connect() -> Result<Self, String> {
        let conn = Connection::connect_to_env().map_err(|e| format!("connect: {e}"))?;
        let (globals, mut queue) =
            registry_queue_init::<State>(&conn).map_err(|e| format!("registry: {e}"))?;
        let fake: OrgKdeKwinFakeInput = globals
            .bind(&queue.handle(), 4..=5, ())
            .map_err(|e| format!("fake_input not offered: {e}"))?;
        fake.authenticate("searchis-accept-driver".into(), "acceptance keyboard".into());
        queue.roundtrip(&mut State).map_err(|e| e.to_string())?;
        fake.pointer_motion(0.0, 0.0);
        queue.roundtrip(&mut State).map_err(|e| e.to_string())?;
        std::thread::sleep(Duration::from_millis(30));
        Ok(Self {
            queue,
            fake,
            _conn: conn,
        })
    }

    fn key(&mut self, code: u32, pressed: bool) -> Result<(), String> {
        self.fake.keyboard_key(code, u32::from(pressed));
        self.queue.roundtrip(&mut State).map(drop).map_err(|e| e.to_string())
    }

    fn pointer(&mut self, x: f64, y: f64) -> Result<(), String> {
        self.fake.pointer_motion_absolute(x, y);
        self.queue.roundtrip(&mut State).map(drop).map_err(|e| e.to_string())
    }

    fn button(&mut self, pressed: bool) -> Result<(), String> {
        self.fake.button(BTN_LEFT, u32::from(pressed));
        self.queue.roundtrip(&mut State).map(drop).map_err(|e| e.to_string())
    }

    fn tap(&mut self, code: u32) -> Result<(), String> {
        self.key(code, true)?;
        self.key(code, false)
    }
}

fn letter_code(ch: char) -> Option<u32> {
    const LETTERS: [u32; 26] = [
        30, 48, 46, 32, 18, 33, 34, 35, 23, 36, 37, 38, 50, 49, 24, 25, 16, 19, 31, 20, 22, 47,
        17, 45, 21, 44,
    ];
    match ch {
        'a'..='z' => Some(LETTERS[(ch as u8 - b'a') as usize]),
        '1'..='9' => Some(2 + (ch as u32 - '1' as u32)),
        '0' => Some(11),
        ' ' => Some(KEY_SPACE),
        '-' => Some(12),
        '.' => Some(52),
        _ => None,
    }
}

const KEY_EQUAL: u32 = 13;

/// `type` 支持的字符：(键码, 是否需要 Shift)。
fn typed_code(ch: char) -> Option<(u32, bool)> {
    match ch {
        'A'..='Z' => letter_code(ch.to_ascii_lowercase()).map(|code| (code, true)),
        '+' => Some((KEY_EQUAL, true)),
        '_' => Some((12, true)),
        '/' => Some((KEY_SLASH, false)),
        _ => letter_code(ch).map(|code| (code, false)),
    }
}

fn named_code(name: &str) -> Option<u32> {
    Some(match name {
        "enter" => KEY_ENTER,
        "escape" => KEY_ESC,
        "tab" => KEY_TAB,
        "space" => KEY_SPACE,
        "up" => KEY_UP,
        "down" => KEY_DOWN,
        "delete" => KEY_DELETE,
        "f1" => KEY_F1,
        "f2" => KEY_F2,
        "home" => KEY_HOME,
        "end" => KEY_END,
        "slash" => KEY_SLASH,
        "lbracket" => KEY_LBRACKET,
        "rbracket" => KEY_RBRACKET,
        _ => return None,
    })
}

fn modifier_code(name: &str) -> Option<u32> {
    Some(match name {
        "ctrl" => KEY_LEFTCTRL,
        "alt" => KEY_LEFTALT,
        "shift" => KEY_LEFTSHIFT,
        "meta" => KEY_LEFTMETA,
        _ => return None,
    })
}

fn run_line(kb: &mut Keyboard, line: &str) -> Result<(), String> {
    let (cmd, rest) = line.split_once(' ').unwrap_or((line, ""));
    match cmd {
        "type" => {
            for ch in rest.chars() {
                let (code, shift) = typed_code(ch).ok_or_else(|| format!("unsupported char {ch:?}"))?;
                if shift {
                    kb.key(KEY_LEFTSHIFT, true)?;
                }
                kb.tap(code)?;
                if shift {
                    kb.key(KEY_LEFTSHIFT, false)?;
                }
                std::thread::sleep(Duration::from_millis(15));
            }
            Ok(())
        }
        "enter" => kb.tap(KEY_ENTER),
        "space" => kb.tap(KEY_SPACE),
        "backspace" => kb.tap(KEY_BACKSPACE),
        "escape" => kb.tap(KEY_ESC),
        "tab" => kb.tap(KEY_TAB),
        "up" => kb.tap(KEY_UP),
        "down" => kb.tap(KEY_DOWN),
        "delete" => kb.tap(KEY_DELETE),
        "f1" => kb.tap(KEY_F1),
        "f2" => kb.tap(KEY_F2),
        "home" => kb.tap(KEY_HOME),
        "end" => kb.tap(KEY_END),
        "pointer" => {
            let v: Vec<f64> = rest.split_whitespace().filter_map(|n| n.parse().ok()).collect();
            let [x, y] = v[..] else { return Err("usage: pointer <x> <y>".into()) };
            kb.pointer(x, y)
        }
        "click" => {
            let v: Vec<f64> = rest.split_whitespace().filter_map(|n| n.parse().ok()).collect();
            let [x, y] = v[..] else { return Err("usage: click <x> <y>".into()) };
            kb.pointer(x, y)?;
            std::thread::sleep(Duration::from_millis(120));
            kb.button(true)?;
            std::thread::sleep(Duration::from_millis(60));
            kb.button(false)
        }
        "pointer-drag" => {
            let v: Vec<f64> = rest.split_whitespace().filter_map(|n| n.parse().ok()).collect();
            let [x1, y1, x2, y2] = v[..] else { return Err("usage: pointer-drag <x1> <y1> <x2> <y2>".into()) };
            kb.pointer(x1, y1)?;
            std::thread::sleep(Duration::from_millis(150));
            kb.button(true)?;
            std::thread::sleep(Duration::from_millis(150));
            for step in 1..=20 {
                let t = f64::from(step) / 20.0;
                kb.pointer(x1 + (x2 - x1) * t, y1 + (y2 - y1) * t)?;
                std::thread::sleep(Duration::from_millis(40));
            }
            std::thread::sleep(Duration::from_millis(300));
            kb.button(false)
        }
        "tap-shift" => kb.tap(KEY_LEFTSHIFT),
        "ctrl-v" => run_line(kb, "chord ctrl+v"),
        "chord" => {
            let parts: Vec<&str> = rest.split('+').collect();
            let (key, mods) = parts.split_last().ok_or("empty chord")?;
            let mods: Vec<u32> = mods
                .iter()
                .map(|m| modifier_code(m).ok_or_else(|| format!("bad modifier {m}")))
                .collect::<Result<_, _>>()?;
            let mut chars = key.chars();
            let code = match (chars.next(), chars.next()) {
                (Some(c), None) => letter_code(c),
                _ => named_code(key),
            }
            .ok_or_else(|| format!("bad key {key}"))?;
            for m in &mods {
                kb.key(*m, true)?;
            }
            kb.tap(code)?;
            for m in mods.iter().rev() {
                kb.key(*m, false)?;
            }
            Ok(())
        }
        other => Err(format!("unknown command {other}")),
    }
}

fn main() {
    let mut kb = match Keyboard::connect() {
        Ok(kb) => kb,
        Err(e) => {
            println!("DRIVER_UNAVAILABLE {e}");
            std::process::exit(2);
        }
    };
    println!("DRIVER_READY");
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        match run_line(&mut kb, line) {
            Ok(()) => println!("DRIVER_OK {line}"),
            Err(e) => println!("DRIVER_ERR {line}: {e}"),
        }
    }
}
