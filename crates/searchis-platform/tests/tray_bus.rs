//! SNI 托盘在私有 D-Bus 上的行为（E-20）：Watcher 不存在时启动不失败；
//! Watcher 出现后注册一次；Watcher 重启后重新注册一次且名称不变；左键激活转为命令。
//! 单测试二进制：需要把 `DBUS_SESSION_BUS_ADDRESS` 指向私有总线（ksni 只连接会话总线）。

mod support;

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use searchis_platform::{event_channel, tray::Tray, AppCommand, CommandSource, PlatformEvent};
use support::{wait_until, PrivateBus};

#[derive(Clone, Default)]
struct FakeWatcher {
    registered: Arc<Mutex<Vec<String>>>,
}

#[zbus::interface(name = "org.kde.StatusNotifierWatcher")]
impl FakeWatcher {
    #[zbus(name = "RegisterStatusNotifierItem")]
    fn register_status_notifier_item(&self, service: String) {
        self.registered.lock().unwrap().push(service);
    }

    #[zbus(name = "RegisterStatusNotifierHost")]
    fn register_status_notifier_host(&self, _service: String) {}

    #[zbus(property, name = "RegisteredStatusNotifierItems")]
    fn registered_status_notifier_items(&self) -> Vec<String> {
        self.registered.lock().unwrap().clone()
    }

    #[zbus(property, name = "IsStatusNotifierHostRegistered")]
    fn is_status_notifier_host_registered(&self) -> bool {
        true
    }

    #[zbus(property, name = "ProtocolVersion")]
    fn protocol_version(&self) -> i32 {
        0
    }
}

fn start_watcher(bus: &PrivateBus) -> (zbus::blocking::Connection, FakeWatcher) {
    let watcher = FakeWatcher::default();
    let conn = zbus::blocking::connection::Builder::address(bus.address.as_str())
        .unwrap()
        .name("org.kde.StatusNotifierWatcher")
        .unwrap()
        .serve_at("/StatusNotifierWatcher", watcher.clone())
        .unwrap()
        .build()
        .unwrap();
    (conn, watcher)
}

#[test]
fn tray_survives_missing_watcher_and_registers_once_per_watcher() {
    let Some(bus) = PrivateBus::start() else {
        eprintln!("dbus-daemon unavailable; skipping");
        return;
    };
    // SAFETY（2021 edition 下 set_var 安全）：本测试二进制只有这一个测试，不并发读取环境。
    std::env::set_var("DBUS_SESSION_BUS_ADDRESS", &bus.address);

    let (tx, rx) = event_channel();
    let tray = Tray::spawn(tx, "searchis").expect("tray starts without a watcher");
    assert!(tray.is_running());

    let (conn1, watcher1) = start_watcher(&bus);
    assert!(wait_until(Duration::from_secs(5), || !watcher1
        .registered
        .lock()
        .unwrap()
        .is_empty()));
    std::thread::sleep(Duration::from_millis(500));
    let first = watcher1.registered.lock().unwrap().clone();
    assert_eq!(first.len(), 1, "registered exactly once: {first:?}");

    // Watcher 重启（Plasma 面板重启）：旧名称释放，新 Watcher 上线。
    drop(conn1);
    std::thread::sleep(Duration::from_millis(300));
    let (_conn2, watcher2) = start_watcher(&bus);
    assert!(wait_until(Duration::from_secs(5), || !watcher2
        .registered
        .lock()
        .unwrap()
        .is_empty()));
    std::thread::sleep(Duration::from_millis(500));
    let second = watcher2.registered.lock().unwrap().clone();
    assert_eq!(second, first, "re-registered once with the same name");

    // 左键激活 → 显示管理窗口。
    let client = bus.connect();
    client
        .call_method(
            Some(first[0].as_str()),
            "/StatusNotifierItem",
            Some("org.kde.StatusNotifierItem"),
            "Activate",
            &(0i32, 0i32),
        )
        .unwrap();
    let event = rx.recv_blocking().unwrap();
    assert!(matches!(
        event,
        PlatformEvent::Command {
            command: AppCommand::ShowManager,
            source: CommandSource::Tray,
            ..
        }
    ));
    tray.shutdown();
}
