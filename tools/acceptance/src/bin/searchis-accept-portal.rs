//! 私有总线上的 `org.freedesktop.portal.Desktop` 替身：只实现 Settings 接口的
//! `org.freedesktop.appearance color-scheme`，用于在嵌套 KWin 中验证“跟随系统”主题的
//! 首帧与实时切换（G3 app-shell）。只在 tools/acceptance 的私有 D-Bus 上运行。
//!
//! 用法：`searchis-accept-portal <light|dark>`，之后从标准输入逐行读取 `light` / `dark`
//! 切换外观并发出 `SettingChanged`。就绪后在标准输出打印 `PORTAL_READY`，每次切换打印
//! `PORTAL_SET <scheme>`。
//!
//! G5b：另实现 `org.freedesktop.portal.FileChooser.OpenFile`（xdg-desktop-portal 的文件选择替身）。
//! 环境变量 `PORTAL_PICK_LIST` 指向一个文本文件，每行一个绝对路径，作为“用户选中的文件”返回；
//! 文件为空或不存在时按“用户取消”应答。每次请求打印 `PORTAL_PICK n=<条数> multiple=<bool> directory=<bool>`
//! （`directory=true` 时同一份列表作为选中的目录返回）。
//!
//! G6：另实现 `SaveFile`。环境变量 `PORTAL_SAVE_LIST` 指向一个文本文件，第一行是“用户选择的保存路径”；
//! 文件为空或不存在时按取消应答。每次请求打印 `PORTAL_SAVE n=<0|1>`。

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

/// 文件选择替身。
struct FileChooser {
    list: Option<std::path::PathBuf>,
    save: Option<std::path::PathBuf>,
}

#[zbus::interface(name = "org.freedesktop.portal.FileChooser")]
impl FileChooser {
    #[zbus(name = "OpenFile")]
    fn open_file(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        _parent_window: String,
        _title: String,
        options: HashMap<String, OwnedValue>,
    ) -> zbus::fdo::Result<zbus::zvariant::OwnedObjectPath> {
        let sender = header.sender().map(|s| s.to_string()).unwrap_or_default();
        let token = options
            .get("handle_token")
            .and_then(|v| String::try_from(v.try_clone().ok()?).ok())
            .unwrap_or_else(|| "t".into());
        let multiple = options.get("multiple").and_then(|v| bool::try_from(v).ok()).unwrap_or(false);
        let directory = options.get("directory").and_then(|v| bool::try_from(v).ok()).unwrap_or(false);
        let path = format!(
            "/org/freedesktop/portal/desktop/request/{}/{token}",
            sender.trim_start_matches(':').replace('.', "_")
        );
        let uris: Vec<String> = self
            .list
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .unwrap_or_default()
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(|l| format!("file://{l}"))
            .collect();
        println!("PORTAL_PICK n={} multiple={multiple} directory={directory}", uris.len());
        let conn = conn.clone();
        let reply_path = path.clone();
        // 应答在方法返回之后发出（ashpd 先订阅 Response 再调用 OpenFile）。
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(200));
            let code: u32 = if uris.is_empty() { 1 } else { 0 };
            let mut results: HashMap<&str, Value<'_>> = HashMap::new();
            results.insert("uris", Value::from(uris));
            let _ = zbus::block_on(conn.emit_signal(
                Some(sender.as_str()),
                reply_path.as_str(),
                "org.freedesktop.portal.Request",
                "Response",
                &(code, results),
            ));
        });
        zbus::zvariant::OwnedObjectPath::try_from(path).map_err(|e| zbus::fdo::Error::Failed(e.to_string()))
    }

    #[zbus(name = "SaveFile")]
    fn save_file(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        _parent_window: String,
        _title: String,
        options: HashMap<String, OwnedValue>,
    ) -> zbus::fdo::Result<zbus::zvariant::OwnedObjectPath> {
        let sender = header.sender().map(|s| s.to_string()).unwrap_or_default();
        let token = options
            .get("handle_token")
            .and_then(|v| String::try_from(v.try_clone().ok()?).ok())
            .unwrap_or_else(|| "t".into());
        let path = format!(
            "/org/freedesktop/portal/desktop/request/{}/{token}",
            sender.trim_start_matches(':').replace('.', "_")
        );
        let uris: Vec<String> = self
            .save
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .unwrap_or_default()
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .take(1)
            .map(|l| format!("file://{l}"))
            .collect();
        println!("PORTAL_SAVE n={}", uris.len());
        let conn = conn.clone();
        let reply_path = path.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(200));
            let code: u32 = if uris.is_empty() { 1 } else { 0 };
            let mut results: HashMap<&str, Value<'_>> = HashMap::new();
            results.insert("uris", Value::from(uris));
            let _ = zbus::block_on(conn.emit_signal(
                Some(sender.as_str()),
                reply_path.as_str(),
                "org.freedesktop.portal.Request",
                "Response",
                &(code, results),
            ));
        });
        zbus::zvariant::OwnedObjectPath::try_from(path).map_err(|e| zbus::fdo::Error::Failed(e.to_string()))
    }

    #[zbus(property, name = "version")]
    fn version(&self) -> u32 {
        4
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let initial = std::env::args().nth(1).as_deref().and_then(scheme).ok_or("usage: searchis-accept-portal <light|dark>")?;
    let state = Arc::new(Mutex::new(initial));
    let conn = zbus::blocking::connection::Builder::session()?
        .serve_at(PATH, Settings { scheme: Arc::clone(&state) })?
        .serve_at(PATH, FileChooser {
            list: std::env::var_os("PORTAL_PICK_LIST").map(Into::into),
            save: std::env::var_os("PORTAL_SAVE_LIST").map(Into::into),
        })?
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
