//! 冷启动时的系统外观：gpui 从桌面门户异步取得外观，启动即开窗时首帧可能早于门户应答
//! （嵌套 KWin 实测先浅色、约 30 ms 后才切到深色）。这里在启动时另起线程读一次门户
//! `org.freedesktop.appearance color-scheme`，只用来判断“应等 gpui 收到哪个外观”；
//! 真正的外观仍以 gpui 的 `window_appearance` 为准（契约 32）。

use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use gpui_kit::WindowAppearance;

/// 等待门户应答与 gpui 外观对齐的上限；超时按 gpui 当前外观开窗，之后由外观观察者纠正。
pub const SETTLE_TIMEOUT: Duration = Duration::from_millis(300);

/// 门户 color-scheme：0 无偏好、1 偏好深色、2 偏好浅色（gpui 把无偏好视为浅色）。
pub fn appearance_from_scheme(scheme: u32) -> WindowAppearance {
    match scheme {
        1 => WindowAppearance::Dark,
        _ => WindowAppearance::Light,
    }
}

fn read_color_scheme() -> Option<u32> {
    let conn = zbus::blocking::Connection::session().ok()?;
    let reply = conn
        .call_method(
            Some("org.freedesktop.portal.Desktop"),
            "/org/freedesktop/portal/desktop",
            Some("org.freedesktop.portal.Settings"),
            "ReadOne",
            &("org.freedesktop.appearance", "color-scheme"),
        )
        .ok()?;
    let value: zbus::zvariant::OwnedValue = reply.body().deserialize().ok()?;
    u32::try_from(value).ok()
}

/// 后台读取门户外观；读不到（无门户、无会话总线）时发送 None。
pub fn spawn_read() -> Receiver<Option<WindowAppearance>> {
    let (tx, rx) = mpsc::channel();
    // 线程未能创建时发送端随闭包丢弃，接收端立即断开，按“读不到”处理。
    let _ = std::thread::Builder::new()
        .name("searchis-appearance".into())
        .spawn(move || {
            let _ = tx.send(read_color_scheme().map(appearance_from_scheme));
        });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scheme_mapping_matches_gpui() {
        assert_eq!(appearance_from_scheme(1), WindowAppearance::Dark);
        assert_eq!(appearance_from_scheme(2), WindowAppearance::Light);
        assert_eq!(appearance_from_scheme(0), WindowAppearance::Light);
        assert_eq!(appearance_from_scheme(7), WindowAppearance::Light);
    }
}
