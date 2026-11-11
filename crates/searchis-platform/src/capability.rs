//! 运行环境能力检测（PRD FR-ONB-02、11.6）。所有值都来自当前环境，不使用固定文案。
//!
//! `fake_input` 授权的检测方法：KWin 按客户端可执行文件对应 `.desktop` 中的
//! `X-KDE-Wayland-Interfaces` 过滤受限全局对象，未授权的进程在注册表中看不到
//! `org_kde_kwin_fake_input`（嵌套 KWin 中实测，见验收场景 `unauthorized`）。
//! 因此：
//! - 传入常驻 [`Paster`] 时，以它的实时探测为准（已认证、已预热的设备完成一次
//!   合成器 roundtrip）——这是“注入被 KWin 接受”的直接证据；
//! - 未传入时只检查全局对象是否向本进程公开，不额外创建注入设备
//!   （原型报告约束 1：进程内只允许一个常驻设备）。

use std::{
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use serde::Serialize;

use crate::{kglobalaccel, paster::Paster, wayland};

const FAKE_INPUT: &str = "org_kde_kwin_fake_input";
const DATA_CONTROL: &str = "ext_data_control_manager_v1";
const LAYER_SHELL: &str = "zwlr_layer_shell_v1";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    /// `/etc/os-release` 的 `PRETTY_NAME`。
    pub distribution: Option<String>,
    /// `/etc/os-release` 的 `ID`（如 `arch`）。
    pub distribution_id: Option<String>,
    /// `XDG_CURRENT_DESKTOP`。
    pub desktop: Option<String>,
    /// KDE Plasma 版本（KWin 版本与 Plasma 同步发布）；只知道主版本时为 `6`。
    pub plasma_version: Option<String>,
    /// `wayland` / `x11` / 其他 `XDG_SESSION_TYPE` 值。
    pub session_type: Option<String>,
    pub kglobalaccel: bool,
    pub data_control: bool,
    pub layer_shell: bool,
    pub fake_input: bool,
    /// fake_input 结论的依据：`paster-probe`（实测注入设备）或 `registry`（全局对象可见）。
    pub fake_input_method: &'static str,
    pub tray_watcher: bool,
}

impl Capabilities {
    /// 是否符合 V1 支持基线（A-01）：Arch Linux + KDE Plasma 6 + Wayland。
    pub fn meets_baseline(&self) -> bool {
        self.distribution_id.as_deref() == Some("arch")
            && self
                .desktop
                .as_deref()
                .is_some_and(|d| d.split(':').any(|p| p.eq_ignore_ascii_case("KDE")))
            && self
                .plasma_version
                .as_deref()
                .is_some_and(|v| v == "6" || v.starts_with("6."))
            && self.session_type.as_deref() == Some("wayland")
    }
}

/// 检测当前环境。`paster` 为应用常驻注入设备（若已启动）。
pub fn detect(paster: Option<&Paster>) -> Capabilities {
    let os_release = std::fs::read_to_string("/etc/os-release")
        .or_else(|_| std::fs::read_to_string("/usr/lib/os-release"))
        .unwrap_or_default();
    let globals = wayland::list_globals().unwrap_or_default();
    let offered = |name: &str| globals.iter().any(|(iface, _)| iface == name);
    let fake_input_version_ok = globals
        .iter()
        .any(|(iface, version)| iface == FAKE_INPUT && *version >= 4);
    let (fake_input, fake_input_method) = match paster {
        Some(paster) => (paster.probe().is_ok(), "paster-probe"),
        None => (fake_input_version_ok, "registry"),
    };
    Capabilities {
        distribution: os_release_value(&os_release, "PRETTY_NAME"),
        distribution_id: os_release_value(&os_release, "ID"),
        desktop: env_value("XDG_CURRENT_DESKTOP"),
        plasma_version: plasma_version(),
        session_type: session_type(),
        kglobalaccel: kglobalaccel::service_available(),
        data_control: offered(DATA_CONTROL),
        layer_shell: offered(LAYER_SHELL),
        fake_input,
        fake_input_method,
        tray_watcher: name_has_owner("org.kde.StatusNotifierWatcher"),
    }
}

fn env_value(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

pub(crate) fn os_release_value(content: &str, key: &str) -> Option<String> {
    content.lines().find_map(|line| {
        let (k, v) = line.split_once('=')?;
        (k.trim() == key).then(|| v.trim().trim_matches(|c| c == '"' || c == '\'').to_owned())
    })
}

fn session_type() -> Option<String> {
    env_value("XDG_SESSION_TYPE")
        .map(|v| v.to_ascii_lowercase())
        .or_else(|| wayland::session_present().then(|| "wayland".to_owned()))
}

fn plasma_version() -> Option<String> {
    kwin_version().or_else(|| env_value("KDE_SESSION_VERSION"))
}

/// `kwin_wayland --version` → `kwin 6.8.1`（最多等 2 秒）。
fn kwin_version() -> Option<String> {
    let mut child = Command::new("kwin_wayland")
        .arg("--version")
        .env_remove("WAYLAND_DISPLAY")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let mut out = String::new();
    std::io::Read::read_to_string(&mut child.stdout.take()?, &mut out).ok()?;
    parse_kwin_version(&out)
}

pub(crate) fn parse_kwin_version(output: &str) -> Option<String> {
    let version = output.split_whitespace().nth(1)?;
    version
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_digit())
        .then(|| version.to_owned())
}

fn name_has_owner(name: &str) -> bool {
    zbus::blocking::Connection::session()
        .ok()
        .and_then(|conn| {
            zbus::blocking::fdo::DBusProxy::new(&conn)
                .ok()?
                .name_has_owner(name.try_into().ok()?)
                .ok()
        })
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn os_release_parsing() {
        let content = "NAME=\"Arch Linux\"\nPRETTY_NAME=\"Arch Linux\"\nID=arch\nBUILD_ID=rolling\n";
        assert_eq!(os_release_value(content, "ID").as_deref(), Some("arch"));
        assert_eq!(
            os_release_value(content, "PRETTY_NAME").as_deref(),
            Some("Arch Linux")
        );
        assert_eq!(os_release_value(content, "VERSION_ID"), None);
    }

    #[test]
    fn kwin_version_parsing() {
        assert_eq!(parse_kwin_version("kwin 6.8.1\n").as_deref(), Some("6.8.1"));
        assert_eq!(parse_kwin_version("kwin\n"), None);
        assert_eq!(parse_kwin_version("error: foo"), None);
    }

    fn sample() -> Capabilities {
        Capabilities {
            distribution: Some("Arch Linux".into()),
            distribution_id: Some("arch".into()),
            desktop: Some("KDE".into()),
            plasma_version: Some("6.8.1".into()),
            session_type: Some("wayland".into()),
            kglobalaccel: true,
            data_control: true,
            layer_shell: true,
            fake_input: true,
            fake_input_method: "registry",
            tray_watcher: true,
        }
    }

    #[test]
    fn baseline_requires_arch_kde6_wayland() {
        assert!(sample().meets_baseline());
        let mut c = sample();
        c.session_type = Some("x11".into());
        assert!(!c.meets_baseline());
        let mut c = sample();
        c.plasma_version = Some("5.27.11".into());
        assert!(!c.meets_baseline());
        let mut c = sample();
        c.desktop = Some("GNOME".into());
        assert!(!c.meets_baseline());
        let mut c = sample();
        c.distribution_id = Some("fedora".into());
        assert!(!c.meets_baseline());
        let mut c = sample();
        c.plasma_version = Some("6".into());
        assert!(c.meets_baseline(), "major-only version from KDE_SESSION_VERSION");
    }

    #[test]
    fn serializes_camel_case_for_ui() {
        let json = serde_json::to_string(&sample()).unwrap();
        assert!(json.contains("\"dataControl\":true"), "{json}");
        assert!(json.contains("\"fakeInputMethod\":\"registry\""), "{json}");
        assert!(json.contains("\"plasmaVersion\":\"6.8.1\""), "{json}");
    }
}
