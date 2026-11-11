//! KGlobalAccel 适配在私有 D-Bus 上对一个替身服务的行为测试：
//! 注册、查询、更换、冲突保留原值、服务缺失、信号转命令。
//! 真实 KWin 内的 KGlobalAccel 由 `tools/acceptance/run.sh` 的 kglobalaccel 场景覆盖。

mod support;

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use searchis_platform::{
    event_channel,
    kglobalaccel::{Accelerator, GlobalShortcut, KeySequence, ACTION, COMPONENT},
    AppCommand, CommandSource, PlatformEvent,
};
use support::{wait_until, PrivateBus};
use zbus::{object_server::SignalEmitter, zvariant::OwnedObjectPath};

type Action = (String, String);

#[derive(Default)]
struct Registry {
    keys: HashMap<Action, Vec<KeySequence>>,
}

impl Registry {
    fn owner_of(&self, key: i32) -> Option<Action> {
        self.keys
            .iter()
            .find(|(_, seqs)| seqs.iter().any(|s| s.keys.first() == Some(&key)))
            .map(|(a, _)| a.clone())
    }
}

/// KF6 KGlobalAccel 的最小替身：被其他组件占用的组合键不会被分配（与真实服务一致）。
struct FakeAccel {
    registry: Arc<Mutex<Registry>>,
    /// 模拟 `globalShortcutAvailable` 与实际分配不一致的情况。
    lie_available: bool,
}

fn action(id: &[String]) -> Action {
    (id[0].clone(), id[1].clone())
}

#[zbus::interface(name = "org.kde.KGlobalAccel")]
impl FakeAccel {
    #[zbus(name = "doRegister")]
    fn do_register(&self, action_id: Vec<String>) {
        self.registry
            .lock()
            .unwrap()
            .keys
            .entry(action(&action_id))
            .or_default();
    }

    #[zbus(name = "shortcutKeys")]
    fn shortcut_keys(&self, action_id: Vec<String>) -> Vec<KeySequence> {
        self.registry
            .lock()
            .unwrap()
            .keys
            .get(&action(&action_id))
            .cloned()
            .unwrap_or_default()
    }

    #[zbus(name = "setShortcutKeys")]
    fn set_shortcut_keys(&self, action_id: Vec<String>, keys: Vec<KeySequence>, _flags: u32) -> Vec<KeySequence> {
        let me = action(&action_id);
        let mut reg = self.registry.lock().unwrap();
        let granted: Vec<KeySequence> = keys
            .into_iter()
            .filter(|seq| match seq.keys.first().and_then(|k| reg.owner_of(*k)) {
                Some(owner) => owner == me,
                None => true,
            })
            .collect();
        reg.keys.insert(me, granted.clone());
        granted
    }

    #[zbus(name = "globalShortcutAvailable")]
    fn global_shortcut_available(&self, key: KeySequence, component: String) -> bool {
        if self.lie_available {
            return true;
        }
        match key.keys.first().and_then(|k| self.registry.lock().unwrap().owner_of(*k)) {
            Some((owner_component, _)) => owner_component == component,
            None => true,
        }
    }

    #[zbus(name = "getComponent")]
    fn get_component(&self, component_unique: String) -> OwnedObjectPath {
        OwnedObjectPath::try_from(format!("/component/{component_unique}")).unwrap()
    }
}

struct FakeComponent {
    component: String,
}

#[zbus::interface(name = "org.kde.kglobalaccel.Component")]
impl FakeComponent {
    #[zbus(name = "invokeShortcut")]
    async fn invoke_shortcut(
        &self,
        action_name: String,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) {
        let _ = Self::global_shortcut_pressed(&emitter, &self.component, &action_name, 0).await;
    }

    #[zbus(signal, name = "globalShortcutPressed")]
    async fn global_shortcut_pressed(
        emitter: &SignalEmitter<'_>,
        component_unique: &str,
        action_unique: &str,
        timestamp: i64,
    ) -> zbus::Result<()>;
}

fn serve(bus: &PrivateBus, lie_available: bool) -> (zbus::blocking::Connection, Arc<Mutex<Registry>>) {
    let registry = Arc::new(Mutex::new(Registry::default()));
    // 另一个组件已占用 Ctrl+Alt+K。
    registry.lock().unwrap().keys.insert(
        ("other-app".into(), "launch".into()),
        vec![KeySequence {
            keys: vec![Accelerator::parse("Ctrl+Alt+K").unwrap().qt_key()],
        }],
    );
    let conn = zbus::blocking::connection::Builder::address(bus.address.as_str())
        .unwrap()
        .name("org.kde.kglobalaccel")
        .unwrap()
        .serve_at(
            "/kglobalaccel",
            FakeAccel {
                registry: Arc::clone(&registry),
                lie_available,
            },
        )
        .unwrap()
        .serve_at(
            format!("/component/{COMPONENT}"),
            FakeComponent {
                component: COMPONENT.into(),
            },
        )
        .unwrap()
        .build()
        .unwrap();
    (conn, registry)
}

macro_rules! bus_or_skip {
    () => {
        match PrivateBus::start() {
            Some(bus) => bus,
            None => {
                eprintln!("dbus-daemon unavailable; skipping");
                return;
            }
        }
    };
}

#[test]
fn set_query_and_conflict_keeps_previous_shortcut() {
    let bus = bus_or_skip!();
    let (_server, _registry) = serve(&bus, false);
    let shortcut = GlobalShortcut::with_connection(bus.connect(), COMPONENT, ACTION).unwrap();
    assert_eq!(shortcut.current().unwrap(), None);

    let alt_o = shortcut.set("Alt+O").unwrap();
    assert_eq!(alt_o.to_string(), "Alt+O");
    assert_eq!(shortcut.current().unwrap(), Some(alt_o));

    let err = shortcut.set("Ctrl+Alt+K").unwrap_err();
    assert_eq!(err.code, "SHORTCUT_CONFLICT");
    assert_eq!(shortcut.current().unwrap(), Some(alt_o), "Alt+O stays effective");

    let err = shortcut.set("K").unwrap_err();
    assert_eq!(err.code, "VALIDATION_FAILED");
    assert_eq!(shortcut.current().unwrap(), Some(alt_o));

    let meta_space = shortcut.set("Meta+Space").unwrap();
    assert_eq!(shortcut.current().unwrap(), Some(meta_space));
}

#[test]
fn rejected_assignment_is_rolled_back() {
    let bus = bus_or_skip!();
    let (_server, registry) = serve(&bus, true);
    let shortcut = GlobalShortcut::with_connection(bus.connect(), COMPONENT, ACTION).unwrap();
    let alt_o = shortcut.set("Alt+O").unwrap();
    // 可用性查询说“可用”，但服务实际未分配：必须检测到并恢复 Alt+O。
    let err = shortcut.set("Ctrl+Alt+K").unwrap_err();
    assert_eq!(err.code, "SHORTCUT_CONFLICT");
    assert_eq!(shortcut.current().unwrap(), Some(alt_o));
    let reg = registry.lock().unwrap();
    assert_eq!(
        reg.keys[&(COMPONENT.to_owned(), ACTION.to_owned())],
        vec![KeySequence { keys: vec![alt_o.qt_key()] }]
    );
}

#[test]
fn missing_service_reports_kglobalaccel_unavailable() {
    let bus = bus_or_skip!();
    let err = GlobalShortcut::with_connection(bus.connect(), COMPONENT, ACTION)
        .err()
        .expect("no KGlobalAccel on the bus");
    assert_eq!(err.code, "KGLOBALACCEL_UNAVAILABLE");
}

#[test]
fn pressed_signal_becomes_toggle_command() {
    let bus = bus_or_skip!();
    let (server, _registry) = serve(&bus, false);
    let shortcut = GlobalShortcut::with_connection(bus.connect(), COMPONENT, ACTION).unwrap();
    shortcut.set("Alt+O").unwrap();
    let (tx, rx) = event_channel();
    let _listener = shortcut.listen(tx);
    let invoker = bus.connect();
    let mut got = None;
    // 监听线程订阅信号需要片刻：重复触发直到收到。
    assert!(wait_until(Duration::from_secs(5), || {
        let _ = searchis_platform::kglobalaccel::invoke(&invoker, COMPONENT, ACTION);
        std::thread::sleep(Duration::from_millis(100));
        got = rx.try_recv().ok();
        got.is_some()
    }));
    assert_eq!(
        got.unwrap(),
        PlatformEvent::command(AppCommand::ToggleSearch, CommandSource::GlobalShortcut)
    );
    // 其他动作的信号不触发命令。
    while rx.try_recv().is_ok() {}
    let _ = searchis_platform::kglobalaccel::invoke(&invoker, COMPONENT, "other_action");
    std::thread::sleep(Duration::from_millis(300));
    assert!(rx.try_recv().is_err());
    drop(server);
}
