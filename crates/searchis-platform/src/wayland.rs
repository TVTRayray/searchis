//! 各 Wayland 线程共用的小工具：连接、全局对象列表与 fd 轮询。
//!
//! 每个能力都打开自己的 `wl_display` 连接（原型报告约束：剪贴板持有者与
//! 注入设备不得与 gpui 共用连接，避免阻塞或打乱 UI 事件循环）。

use std::{
    os::fd::{AsRawFd, BorrowedFd},
    time::Duration,
};

use wayland_client::{
    globals::{registry_queue_init, GlobalListContents},
    protocol::wl_registry,
    Connection, Dispatch, QueueHandle,
};

/// 当前进程环境是否指向一个 Wayland 合成器。
pub(crate) fn session_present() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
        || std::env::var_os("WAYLAND_SOCKET").is_some_and(|v| !v.is_empty())
}

/// 建立新的 Wayland 连接；`WAYLAND_DISPLAY` 缺失时直接失败，不尝试默认 socket。
pub(crate) fn connect() -> Option<Connection> {
    if !session_present() {
        return None;
    }
    Connection::connect_to_env().ok()
}

struct GlobalsOnly;

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for GlobalsOnly {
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

/// 合成器向本连接公开的全局对象（接口名、版本）。
///
/// KWin 对受限接口（如 `org_kde_kwin_fake_input`）按客户端可执行文件对应的
/// `.desktop` 中 `X-KDE-Wayland-Interfaces` 过滤，未授权的客户端看不到该全局对象。
pub(crate) fn list_globals() -> Option<Vec<(String, u32)>> {
    let conn = connect()?;
    let (globals, _queue) = registry_queue_init::<GlobalsOnly>(&conn).ok()?;
    Some(
        globals
            .contents()
            .clone_list()
            .into_iter()
            .map(|g| (g.interface, g.version))
            .collect(),
    )
}

/// 等待任一 fd 可读。返回每个 fd 是否可读；超时返回全 false。
pub(crate) fn poll_readable(fds: &[BorrowedFd<'_>], timeout: Option<Duration>) -> Vec<bool> {
    let mut pollfds: Vec<libc::pollfd> = fds
        .iter()
        .map(|fd| libc::pollfd {
            fd: fd.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        })
        .collect();
    let timeout_ms = timeout.map_or(-1, |t| t.as_millis().min(i32::MAX as u128) as i32);
    loop {
        // SAFETY: pollfds 是有效的、长度正确的数组，且 fd 在调用期间由调用方借用保持打开。
        let rc = unsafe { libc::poll(pollfds.as_mut_ptr(), pollfds.len() as libc::nfds_t, timeout_ms) };
        if rc >= 0 {
            break;
        }
        if std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted {
            break;
        }
    }
    pollfds
        .iter()
        .map(|p| p.revents & (libc::POLLIN | libc::POLLHUP | libc::POLLERR) != 0)
        .collect()
}
