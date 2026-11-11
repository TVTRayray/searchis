//! KDE KGlobalAccel 全局快捷键：zbus 进程内 D-Bus 调用（取代 Tauri 版的 `gdbus` 命令行）。
//!
//! - 服务 `org.kde.kglobalaccel`，对象 `/kglobalaccel`，接口 `org.kde.KGlobalAccel`；
//!   使用 KF6 的 `QKeySequence` 方法（`shortcutKeys`、`setShortcutKeys`、
//!   `globalShortcutAvailable`），不使用已弃用的 int 列表方法。
//! - 组件名 `searchis`、动作 ID `toggle_picker` 与 Tauri 版一致，用户已有设置继续生效。
//! - 更换快捷键：先查询目标组合是否被其他组件占用；写入后以 KGlobalAccel 返回的实际值
//!   校验，不一致即恢复原快捷键并返回 `SHORTCUT_CONFLICT`。D-Bus 不可用时返回
//!   `KGLOBALACCEL_UNAVAILABLE`，不改动原快捷键。
//! - 信号：组件对象 `org.kde.kglobalaccel.Component.globalShortcutPressed` →
//!   [`AppCommand::ToggleSearch`]。

use std::{fmt, thread::JoinHandle, time::Duration};

use searchis_core::error::AppError;
use serde::{Deserialize, Serialize};
use zbus::{blocking::Connection, zvariant::{OwnedObjectPath, Type}};

use crate::events::{emit, AppCommand, CommandSource, EventSender, PlatformEvent};

pub const SHORTCUT_CONFLICT: &str = "SHORTCUT_CONFLICT";
pub const KGLOBALACCEL_UNAVAILABLE: &str = "KGLOBALACCEL_UNAVAILABLE";

/// 组件与动作 ID（与 Tauri 版 `KGlobalAccelManager::new("searchis", "toggle_picker")` 一致）。
pub const COMPONENT: &str = "searchis";
pub const ACTION: &str = "toggle_picker";
const COMPONENT_FRIENDLY: &str = "Searchis";
const ACTION_FRIENDLY: &str = "打开/关闭检索窗口";

/// `setShortcutKeys` 标志：SetPresent | NoAutoloading（以应用设置为准，强制写入）。
const SET_PRESENT: u32 = 2;
const NO_AUTOLOADING: u32 = 4;

// ---------------------------------------------------------------------------
// 快捷键文本 ⇄ Qt 键值
// ---------------------------------------------------------------------------

const QT_SHIFT: i32 = 0x0200_0000;
const QT_CTRL: i32 = 0x0400_0000;
const QT_ALT: i32 = 0x0800_0000;
const QT_META: i32 = 0x1000_0000;
const QT_MODIFIER_MASK: i32 = QT_SHIFT | QT_CTRL | QT_ALT | QT_META;

/// 命名键（Qt::Key 值）。字母与数字按 ASCII 处理。
const NAMED_KEYS: &[(&str, i32)] = &[
    ("Space", 0x20),
    ("Esc", 0x0100_0000),
    ("Escape", 0x0100_0000),
    ("Tab", 0x0100_0001),
    ("Backspace", 0x0100_0003),
    ("Return", 0x0100_0004),
    ("Enter", 0x0100_0005),
    ("Ins", 0x0100_0006),
    ("Insert", 0x0100_0006),
    ("Del", 0x0100_0007),
    ("Delete", 0x0100_0007),
    ("Pause", 0x0100_0008),
    ("Print", 0x0100_0009),
    ("Home", 0x0100_0010),
    ("End", 0x0100_0011),
    ("Left", 0x0100_0012),
    ("Up", 0x0100_0013),
    ("Right", 0x0100_0014),
    ("Down", 0x0100_0015),
    ("PgUp", 0x0100_0016),
    ("PageUp", 0x0100_0016),
    ("PgDown", 0x0100_0017),
    ("PageDown", 0x0100_0017),
];

const PUNCTUATION: &str = "`-=[]\\;',./";

/// 一个组合键（修饰键 + 键），以 Qt 键值保存。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Accelerator(i32);

/// 快捷键文本无法解析。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidAccelerator;

impl Accelerator {
    /// 解析 `Alt+O`、`Ctrl+Shift+F2`、`Meta+Space` 等。修饰键不区分大小写，
    /// 必须至少包含一个修饰键（全局快捷键不允许裸键）。
    pub fn parse(text: &str) -> Result<Self, InvalidAccelerator> {
        let parts: Vec<&str> = text.split('+').map(str::trim).collect();
        // 允许以 "+" 作为键：如 "Ctrl++"。
        let (mods, key) = match parts.as_slice() {
            [mods @ .., "", ""] if !mods.is_empty() => (mods, "+"),
            [mods @ .., key] => (mods, *key),
            [] => return Err(InvalidAccelerator),
        };
        let mut value = 0;
        for m in mods {
            value |= match m.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => QT_CTRL,
                "alt" => QT_ALT,
                "shift" => QT_SHIFT,
                "meta" | "super" | "win" => QT_META,
                _ => return Err(InvalidAccelerator),
            };
        }
        if value == 0 {
            return Err(InvalidAccelerator);
        }
        Ok(Self(value | key_code(key).ok_or(InvalidAccelerator)?))
    }

    pub fn qt_key(self) -> i32 {
        self.0
    }

    pub fn from_qt_key(value: i32) -> Option<Self> {
        let key = value & !QT_MODIFIER_MASK;
        (value & QT_MODIFIER_MASK != 0 && key_name(key).is_some()).then_some(Self(value))
    }
}

impl fmt::Display for Accelerator {
    /// 与 Qt `QKeySequence::toString` 相同的修饰键顺序：Meta+Ctrl+Alt+Shift+键。
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (flag, name) in [(QT_META, "Meta"), (QT_CTRL, "Ctrl"), (QT_ALT, "Alt"), (QT_SHIFT, "Shift")] {
            if self.0 & flag != 0 {
                write!(f, "{name}+")?;
            }
        }
        f.write_str(&key_name(self.0 & !QT_MODIFIER_MASK).unwrap_or_default())
    }
}

fn key_code(key: &str) -> Option<i32> {
    let mut chars = key.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        let c = c.to_ascii_uppercase();
        if c.is_ascii_alphanumeric() || PUNCTUATION.contains(c) || c == '+' {
            return Some(c as i32);
        }
        return None;
    }
    if let Some(n) = key
        .strip_prefix(['F', 'f'])
        .and_then(|n| n.parse::<i32>().ok())
        .filter(|n| (1..=35).contains(n))
    {
        return Some(0x0100_0030 + n - 1);
    }
    NAMED_KEYS
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(key))
        .map(|(_, code)| *code)
}

fn key_name(code: i32) -> Option<String> {
    if let Some(c) = u8::try_from(code).ok().map(char::from) {
        if c == ' ' {
            return Some("Space".into());
        }
        if c.is_ascii_uppercase() || c.is_ascii_digit() || PUNCTUATION.contains(c) || c == '+' {
            return Some(c.to_string());
        }
        return None;
    }
    if (0x0100_0030..0x0100_0030 + 35).contains(&code) {
        return Some(format!("F{}", code - 0x0100_0030 + 1));
    }
    NAMED_KEYS
        .iter()
        .find(|(_, c)| *c == code)
        .map(|(name, _)| (*name).to_owned())
}

// ---------------------------------------------------------------------------
// D-Bus 接口
// ---------------------------------------------------------------------------

/// Qt `QKeySequence` 的 D-Bus 编码 `(ai)`：最多 4 个组合键。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct KeySequence {
    pub keys: Vec<i32>,
}

impl KeySequence {
    fn single(accel: Accelerator) -> Self {
        Self {
            keys: vec![accel.qt_key()],
        }
    }

    fn first(&self) -> Option<Accelerator> {
        self.keys
            .iter()
            .find(|k| **k != 0)
            .and_then(|k| Accelerator::from_qt_key(*k))
    }
}

#[zbus::proxy(
    interface = "org.kde.KGlobalAccel",
    default_service = "org.kde.kglobalaccel",
    default_path = "/kglobalaccel",
    gen_async = false,
    blocking_name = "KGlobalAccelProxy"
)]
trait KGlobalAccel {
    #[zbus(name = "doRegister")]
    fn do_register(&self, action_id: &[&str]) -> zbus::Result<()>;

    #[zbus(name = "shortcutKeys")]
    fn shortcut_keys(&self, action_id: &[&str]) -> zbus::Result<Vec<KeySequence>>;

    #[zbus(name = "setShortcutKeys")]
    fn set_shortcut_keys(
        &self,
        action_id: &[&str],
        keys: &[KeySequence],
        flags: u32,
    ) -> zbus::Result<Vec<KeySequence>>;

    #[zbus(name = "globalShortcutAvailable")]
    fn global_shortcut_available(&self, key: &KeySequence, component: &str) -> zbus::Result<bool>;

    #[zbus(name = "getComponent")]
    fn get_component(&self, component_unique: &str) -> zbus::Result<OwnedObjectPath>;
}

#[zbus::proxy(
    interface = "org.kde.kglobalaccel.Component",
    default_service = "org.kde.kglobalaccel",
    gen_async = false,
    blocking_name = "ComponentProxy"
)]
trait Component {
    #[zbus(signal, name = "globalShortcutPressed")]
    fn global_shortcut_pressed(
        &self,
        component_unique: &str,
        action_unique: &str,
        timestamp: i64,
    ) -> zbus::Result<()>;

    /// 触发一次动作（只供隔离验收使用，模拟按下快捷键）。
    #[zbus(name = "invokeShortcut")]
    fn invoke_shortcut(&self, action_name: &str) -> zbus::Result<()>;
}

fn unavailable() -> AppError {
    AppError::new(
        KGLOBALACCEL_UNAVAILABLE,
        "无法访问 KDE 全局快捷键服务（KGlobalAccel）。原快捷键保持不变；请确认在 KDE Plasma 会话中运行，或从托盘菜单打开检索窗口。",
    )
}

fn conflict(accel: &str) -> AppError {
    AppError::new(
        SHORTCUT_CONFLICT,
        format!("快捷键 {accel} 已被其他程序占用，原快捷键保持不变。请换一个组合键。"),
    )
}

/// Searchis 的全局快捷键（组件 `searchis` / 动作 `toggle_picker`）。
pub struct GlobalShortcut {
    conn: Connection,
    component: String,
    action: String,
}

impl GlobalShortcut {
    /// 连接会话总线并向 KGlobalAccel 注册动作（不改变已保存的快捷键）。
    pub fn connect() -> Result<Self, AppError> {
        let conn = Connection::session().map_err(|_| unavailable())?;
        Self::with_connection(conn, COMPONENT, ACTION)
    }

    pub fn with_connection(conn: Connection, component: &str, action: &str) -> Result<Self, AppError> {
        let this = Self {
            conn,
            component: component.to_owned(),
            action: action.to_owned(),
        };
        this.proxy()?
            .do_register(&this.action_id())
            .map_err(|_| unavailable())?;
        Ok(this)
    }

    fn action_id(&self) -> [&str; 4] {
        [&self.component, &self.action, COMPONENT_FRIENDLY, ACTION_FRIENDLY]
    }

    fn proxy(&self) -> Result<KGlobalAccelProxy<'_>, AppError> {
        KGlobalAccelProxy::new(&self.conn).map_err(|_| unavailable())
    }

    /// KGlobalAccel 中当前生效的快捷键；未设置时为 None。
    pub fn current(&self) -> Result<Option<Accelerator>, AppError> {
        let keys = self
            .proxy()?
            .shortcut_keys(&self.action_id())
            .map_err(|_| unavailable())?;
        Ok(keys.first().and_then(KeySequence::first))
    }

    /// 更换快捷键。冲突或失败时保留原有效快捷键。
    pub fn set(&self, accelerator: &str) -> Result<Accelerator, AppError> {
        let accel = Accelerator::parse(accelerator).map_err(|InvalidAccelerator| {
            AppError::validation(
                "globalShortcut",
                "快捷键格式无效。请使用“修饰键+键”，例如 Alt+O。",
            )
        })?;
        let proxy = self.proxy()?;
        let id = self.action_id();
        let previous = proxy.shortcut_keys(&id).map_err(|_| unavailable())?;
        if previous.first().and_then(KeySequence::first) == Some(accel) {
            return Ok(accel);
        }
        let wanted = KeySequence::single(accel);
        let free = proxy
            .global_shortcut_available(&wanted, &self.component)
            .map_err(|_| unavailable())?;
        if !free {
            return Err(conflict(&accel.to_string()));
        }
        let flags = SET_PRESENT | NO_AUTOLOADING;
        let applied = proxy.set_shortcut_keys(&id, &[wanted], flags);
        match applied {
            Ok(actual) if actual.first().and_then(KeySequence::first) == Some(accel) => Ok(accel),
            other => {
                // 未按请求生效：恢复原快捷键。
                let _ = proxy.set_shortcut_keys(&id, &previous, flags);
                Err(match other {
                    Ok(_) => conflict(&accel.to_string()),
                    Err(_) => unavailable(),
                })
            }
        }
    }

    /// 监听快捷键按下信号，转为 [`AppCommand::ToggleSearch`]。
    ///
    /// 在后台线程 `searchis-kglobalaccel` 中运行；KGlobalAccel 重启导致信号流结束时
    /// 重新注册并继续监听。事件接收端关闭后线程退出。
    pub fn listen(&self, events: EventSender) -> JoinHandle<()> {
        let conn = self.conn.clone();
        let (component, action) = (self.component.clone(), self.action.clone());
        std::thread::Builder::new()
            .name("searchis-kglobalaccel".into())
            .spawn(move || {
                while !events.is_closed() {
                    let _ = listen_once(&conn, &component, &action, &events);
                    std::thread::sleep(Duration::from_secs(1));
                }
            })
            .expect("spawn kglobalaccel listener")
    }
}

fn listen_once(
    conn: &Connection,
    component: &str,
    action: &str,
    events: &EventSender,
) -> zbus::Result<()> {
    let accel = KGlobalAccelProxy::new(conn)?;
    accel.do_register(&[component, action, COMPONENT_FRIENDLY, ACTION_FRIENDLY])?;
    let path = accel.get_component(component)?;
    let proxy = ComponentProxy::builder(conn).path(path)?.build()?;
    for signal in proxy.receive_global_shortcut_pressed()? {
        if events.is_closed() {
            break;
        }
        let Ok(args) = signal.args() else { continue };
        if args.component_unique == component && args.action_unique == action {
            emit(
                events,
                PlatformEvent::command(AppCommand::ToggleSearch, CommandSource::GlobalShortcut),
            );
        }
    }
    Ok(())
}

/// 对 KGlobalAccel 的某个组件动作调用 `invokeShortcut`（验收：模拟按下快捷键）。
pub fn invoke(conn: &Connection, component: &str, action: &str) -> zbus::Result<()> {
    let path = KGlobalAccelProxy::new(conn)?.get_component(component)?;
    ComponentProxy::builder(conn)
        .path(path)?
        .build()?
        .invoke_shortcut(action)
}

/// KGlobalAccel 服务是否在会话总线上可用（能力检测）。
pub fn service_available() -> bool {
    Connection::session()
        .ok()
        .and_then(|conn| {
            zbus::blocking::fdo::DBusProxy::new(&conn)
                .ok()?
                .name_has_owner("org.kde.kglobalaccel".try_into().ok()?)
                .ok()
        })
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_default_and_common_accelerators() {
        assert_eq!(Accelerator::parse("Alt+O").unwrap().qt_key(), QT_ALT | 'O' as i32);
        assert_eq!(Accelerator::parse("alt+o").unwrap().qt_key(), QT_ALT | 'O' as i32);
        assert_eq!(
            Accelerator::parse("Ctrl+Shift+F2").unwrap().qt_key(),
            QT_CTRL | QT_SHIFT | 0x0100_0031
        );
        assert_eq!(
            Accelerator::parse("Meta+Space").unwrap().qt_key(),
            QT_META | 0x20
        );
        assert_eq!(
            Accelerator::parse("Super + 1").unwrap().qt_key(),
            QT_META | '1' as i32
        );
        assert_eq!(Accelerator::parse("Ctrl++").unwrap().qt_key(), QT_CTRL | '+' as i32);
    }

    #[test]
    fn rejects_bare_keys_and_unknown_tokens() {
        for bad in ["", "O", "Alt+", "Hyper+O", "Alt+Ö", "Alt+F36", "Alt+Foo"] {
            assert_eq!(Accelerator::parse(bad), Err(InvalidAccelerator), "{bad:?}");
        }
    }

    #[test]
    fn formats_in_qt_order_and_round_trips() {
        for (input, shown) in [
            ("Alt+O", "Alt+O"),
            ("shift+ctrl+k", "Ctrl+Shift+K"),
            ("Alt+Meta+F12", "Meta+Alt+F12"),
            ("Ctrl+Alt+Space", "Ctrl+Alt+Space"),
            ("Ctrl+PageDown", "Ctrl+PgDown"),
        ] {
            let accel = Accelerator::parse(input).unwrap();
            assert_eq!(accel.to_string(), shown);
            assert_eq!(Accelerator::from_qt_key(accel.qt_key()), Some(accel));
            assert_eq!(Accelerator::parse(shown).unwrap(), accel);
        }
    }

    #[test]
    fn key_sequence_has_qt_dbus_signature() {
        assert_eq!(KeySequence::SIGNATURE.to_string(), "(ai)");
        let seq = KeySequence {
            keys: vec![0, QT_ALT | 'O' as i32],
        };
        assert_eq!(seq.first(), Accelerator::parse("Alt+O").ok());
        assert_eq!(KeySequence { keys: vec![] }.first(), None);
    }
}
