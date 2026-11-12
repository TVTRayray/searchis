//! 私有总线上的 `org.freedesktop.portal.Desktop` 替身：只实现 Settings 接口的
//! `org.freedesktop.appearance color-scheme`，用于在嵌套 KWin 中验证“跟随系统”主题的
//! 首帧与实时切换（G3 app-shell）。只在 tools/acceptance 的私有 D-Bus 上运行。
//!
//! 用法：`searchis-accept-portal <light|dark>`，之后从标准输入逐行读取 `light` / `dark`
//! 切换外观并发出 `SettingChanged`。就绪后在标准输出打印 `PORTAL_READY`，每次切换打印
//! `PORTAL_SET <scheme>`。

use std::collections::HashMap;
use std::io::BufRead as _;
use std::sync::{Arc, Mutex};

use zbus::object_server::SignalEmitter;
use zbus::zvariant::{OwnedValue, Value};

const NAMESPACE: &str = "org.freedesktop.appearance";
const KEY: &str = "color-scheme";
const PATH: &str = "/org/freedesktop/portal/desktop";

/// color-scheme 取值：0 无偏好、1 偏好深色、2 偏好浅色。
fn scheme(name: &str) -> Option<u32> {
    match name {
        "dark" => Some(1),
        "light" => Some(2),
        _ => None,
    }
}

struct Settings {
    scheme: Arc<Mutex<u32>>,
}

impl Settings {
    fn value(&self, namespace: &str, key: &str) -> zbus::fdo::Result<OwnedValue> {
        if namespace == NAMESPACE && key == KEY {
            Ok(OwnedValue::from(*self.scheme.lock().unwrap()))
        } else {
            Err(zbus::fdo::Error::Failed(format!("org.freedesktop.portal.Error.NotFound: {namespace} {key}")))
        }
    }
}

#[zbus::interface(name = "org.freedesktop.portal.Settings")]
impl Settings {
    #[zbus(name = "ReadOne")]
    fn read_one(&self, namespace: String, key: String) -> zbus::fdo::Result<OwnedValue> {
        self.value(&namespace, &key)
    }

    /// 旧版接口：返回值多包一层 variant。
    #[zbus(name = "Read")]
    fn read(&self, namespace: String, key: String) -> zbus::fdo::Result<OwnedValue> {
        let inner = self.value(&namespace, &key)?;
        OwnedValue::try_from(Value::Value(Box::new(Value::from(inner))))
            .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))
    }

    #[zbus(name = "ReadAll")]
    fn read_all(&self, namespaces: Vec<String>) -> HashMap<String, HashMap<String, OwnedValue>> {
        let mut all = HashMap::new();
        if namespaces.is_empty() || namespaces.iter().any(|n| n == NAMESPACE || n == "org.freedesktop.*") {
            let mut values = HashMap::new();
            values.insert(KEY.to_string(), OwnedValue::from(*self.scheme.lock().unwrap()));
            all.insert(NAMESPACE.to_string(), values);
        }
        all
    }

    #[zbus(signal, name = "SettingChanged")]
    async fn setting_changed(emitter: &SignalEmitter<'_>, namespace: &str, key: &str, value: Value<'_>) -> zbus::Result<()>;

    #[zbus(property, name = "version")]
    fn version(&self) -> u32 {
        2
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let initial = std::env::args().nth(1).as_deref().and_then(scheme).ok_or("usage: searchis-accept-portal <light|dark>")?;
    let state = Arc::new(Mutex::new(initial));
    let conn = zbus::blocking::connection::Builder::session()?
        .serve_at(PATH, Settings { scheme: Arc::clone(&state) })?
        .name("org.freedesktop.portal.Desktop")?
        .build()?;
    println!("PORTAL_READY");
    let iface = conn.object_server().interface::<_, Settings>(PATH)?;
    for line in std::io::stdin().lock().lines() {
        let line = line?;
        let Some(value) = scheme(line.trim()) else {
            eprintln!("PORTAL_ERR unknown {line}");
            continue;
        };
        *state.lock().unwrap() = value;
        zbus::block_on(Settings::setting_changed(iface.signal_emitter(), NAMESPACE, KEY, Value::from(value)))?;
        println!("PORTAL_SET {}", line.trim());
    }
    Ok(())
}
