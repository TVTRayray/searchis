//! 自动粘贴设备：常驻 KWin `org_kde_kwin_fake_input` 连接，只发送固定 `Ctrl + V`。
//!
//! 原型报告（`docs/gpui-migration/01-spike-report.md`，“实现约束”）证实并要求：
//!
//! 1. 注入设备在应用启动时建立并在进程生命周期内复用。KWin 每建立一个新的
//!    fake_input 设备会改变 seat 的键盘能力，若在用户打字时新建设备，
//!    fcitx5 会重新加载键盘并丢失状态。
//! 2. 新设备的第一个事件会被 KWin 丢弃，必须先预热；预热只能用零位移
//!    `pointer_motion`，**不能**用按键——单独的 Shift/Ctrl 敲击会切换
//!    Rime/fcitx5 的中英文模式。
//! 3. KWin 只向 `.desktop` 中声明 `X-KDE-Wayland-Interfaces=org_kde_kwin_fake_input`
//!    的可执行文件公开该全局对象；未授权时绑定失败，必须退化为仅复制。
//!
//! 连接放在后台线程 `searchis-paster` 中，调用方经通道发送请求并同步等待结果。
//! 本模块不提供任意按键注入 API（宪法 §4：自动粘贴只允许固定 `Ctrl + V`）。

use std::{
    fmt,
    sync::{mpsc, Arc, Mutex},
    time::Duration,
};

use searchis_core::error::AppError;
use wayland_client::{
    delegate_noop,
    globals::{registry_queue_init, GlobalListContents},
    protocol::wl_registry,
    Connection, Dispatch, EventQueue, QueueHandle,
};
use wayland_protocols_plasma::fake_input::client::org_kde_kwin_fake_input::OrgKdeKwinFakeInput;

use crate::wayland;

/// Linux evdev 键码（`linux/input-event-codes.h`）。
const KEY_LEFTCTRL: u32 = 29;
const KEY_V: u32 = 47;

/// 错误码：PRD D-21 保留原编码。
pub const AUTOMATION_UNAVAILABLE: &str = "X11_AUTOMATION_UNAVAILABLE";

/// 每次请求的最长等待时间；超时视为不可用，调用方退化为仅复制。
const REQUEST_TIMEOUT: Duration = Duration::from_secs(3);

/// 预热后等待 KWin 处理设备创建的时间（原型实测值）。
const WARM_UP_SETTLE: Duration = Duration::from_millis(30);

/// 注入能力不可用的原因。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InjectorUnavailable {
    /// 进程环境中没有 `WAYLAND_DISPLAY`（非 Wayland 会话）。
    NoWaylandSession,
    /// 无法连接合成器。
    ConnectFailed,
    /// 合成器未向本进程公开 `org_kde_kwin_fake_input` v4+：
    /// 协议不存在，或 `.desktop` 未声明授权（KWin 对两者表现相同）。
    NotOffered,
    /// 设备连接在运行中失效（E-14），且重新建立失败。
    DeviceLost,
    /// 注入线程已退出或在超时内无响应。
    NoResponse,
}

impl InjectorUnavailable {
    fn message(self) -> &'static str {
        match self {
            InjectorUnavailable::NoWaylandSession => {
                "自动粘贴不可用：当前不是 Wayland 会话。已仅复制，请手动粘贴。"
            }
            InjectorUnavailable::ConnectFailed => {
                "自动粘贴不可用：无法连接 KWin。已仅复制，请手动粘贴。"
            }
            InjectorUnavailable::NotOffered => {
                "自动粘贴不可用：KWin 未向 Searchis 开放 fake_input 按键注入。请确认以随附的 .desktop 启动（X-KDE-Wayland-Interfaces 授权）。已仅复制。"
            }
            InjectorUnavailable::DeviceLost => {
                "自动粘贴不可用：KWin 按键注入设备已失效且无法重建。已仅复制，请手动粘贴。"
            }
            InjectorUnavailable::NoResponse => {
                "自动粘贴不可用：按键注入线程无响应。已仅复制，请重启 Searchis。"
            }
        }
    }

    pub fn to_app_error(self) -> AppError {
        AppError::new(AUTOMATION_UNAVAILABLE, self.message())
    }
}

impl fmt::Display for InjectorUnavailable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}

/// 注入设备状态（最近一次实测结果）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InjectorStatus {
    /// 启动线程尚未完成首次连接。
    Starting,
    Ready,
    Unavailable(InjectorUnavailable),
}

/// 设备层错误：连接或协议出错，设备需要丢弃。
#[derive(Debug)]
pub(crate) struct DeviceError;

/// 键盘注入设备的最小抽象，供协议无关的状态机测试替换。
pub(crate) trait KeyDevice: Send {
    /// 用非按键事件预热新设备。
    fn warm_up(&mut self) -> Result<(), DeviceError>;
    /// 发送一次按键事件并等待合成器处理（roundtrip）。
    fn key(&mut self, code: u32, pressed: bool) -> Result<(), DeviceError>;
    /// 实测连接是否仍然有效（roundtrip）。
    fn ping(&mut self) -> Result<(), DeviceError>;
}

pub(crate) type Connector =
    Box<dyn FnMut() -> Result<Box<dyn KeyDevice>, InjectorUnavailable> + Send>;

enum Request {
    InjectCtrlV(mpsc::Sender<Result<(), InjectorUnavailable>>),
    Probe(mpsc::Sender<Result<(), InjectorUnavailable>>),
}

/// 常驻注入设备句柄。克隆共享同一个后台设备。
#[derive(Clone)]
pub struct Paster {
    requests: mpsc::Sender<Request>,
    status: Arc<Mutex<InjectorStatus>>,
}

impl Paster {
    /// 启动注入线程，并在线程内立即建立设备、认证、预热。
    ///
    /// 立即返回；首次连接结果可通过 [`Paster::status`] 或 [`Paster::probe`] 获取。
    /// 应用启动时调用一次，整个进程共享这一个设备。
    pub fn start() -> Self {
        Self::with_connector(Box::new(|| {
            FakeInputDevice::connect().map(|d| Box::new(d) as Box<dyn KeyDevice>)
        }))
    }

    pub(crate) fn with_connector(connector: Connector) -> Self {
        let (requests, rx) = mpsc::channel();
        let status = Arc::new(Mutex::new(InjectorStatus::Starting));
        let thread_status = Arc::clone(&status);
        let spawned = std::thread::Builder::new()
            .name("searchis-paster".into())
            .spawn(move || run(connector, rx, thread_status));
        if spawned.is_err() {
            *status.lock().unwrap_or_else(|e| e.into_inner()) =
                InjectorStatus::Unavailable(InjectorUnavailable::NoResponse);
        }
        Self { requests, status }
    }

    /// 最近一次实测的设备状态（不触发新的合成器往返）。
    pub fn status(&self) -> InjectorStatus {
        *self.status.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// 实时检测注入能力：对现有设备做一次 roundtrip，设备失效时尝试重建。
    pub fn probe(&self) -> Result<(), InjectorUnavailable> {
        self.request(Request::Probe)
    }

    /// 能力是否可用（实测）。
    pub fn available(&self) -> bool {
        self.probe().is_ok()
    }

    /// 发送固定 `Ctrl + V`：按下 LEFTCTRL → 按下 V → 释放 V → 释放 LEFTCTRL，
    /// 每步等待合成器 roundtrip。失败时返回 `X11_AUTOMATION_UNAVAILABLE`，
    /// 调用方必须退化为仅复制，不得报告自动粘贴成功。
    pub fn inject_ctrl_v(&self) -> Result<(), AppError> {
        self.request(Request::InjectCtrlV)
            .map_err(InjectorUnavailable::to_app_error)
    }

    fn request(
        &self,
        make: fn(mpsc::Sender<Result<(), InjectorUnavailable>>) -> Request,
    ) -> Result<(), InjectorUnavailable> {
        let (reply_tx, reply_rx) = mpsc::channel();
        self.requests
            .send(make(reply_tx))
            .map_err(|_| InjectorUnavailable::NoResponse)?;
        reply_rx
            .recv_timeout(REQUEST_TIMEOUT)
            .unwrap_or(Err(InjectorUnavailable::NoResponse))
    }
}

/// 注入线程主体：持有唯一设备，串行处理请求；所有句柄丢弃后退出。
fn run(mut connector: Connector, rx: mpsc::Receiver<Request>, status: Arc<Mutex<InjectorStatus>>) {
    let set_status = |value: InjectorStatus| {
        *status.lock().unwrap_or_else(|e| e.into_inner()) = value;
    };
    let mut device = open_device(&mut connector);
    set_status(match &device {
        Ok(_) => InjectorStatus::Ready,
        Err(reason) => InjectorStatus::Unavailable(*reason),
    });

    for request in rx {
        let (reply, inject) = match request {
            Request::InjectCtrlV(reply) => (reply, true),
            Request::Probe(reply) => (reply, false),
        };
        // 设备丢失或启动时不可用：本次请求时重新实测（E-14）。
        let mut fresh = false;
        if device.is_err() {
            device = open_device(&mut connector);
            fresh = true;
        }
        let result = match device.as_mut() {
            Err(reason) => Err(*reason),
            Ok(dev) => {
                let outcome = if inject {
                    send_ctrl_v(dev.as_mut())
                } else if fresh {
                    Ok(())
                } else {
                    dev.ping()
                };
                outcome.map_err(|DeviceError| InjectorUnavailable::DeviceLost)
            }
        };
        if let Err(reason) = result {
            if reason == InjectorUnavailable::DeviceLost {
                device = Err(reason);
            }
        }
        set_status(match result {
            Ok(()) => InjectorStatus::Ready,
            Err(reason) => InjectorStatus::Unavailable(reason),
        });
        let _ = reply.send(result);
    }
}

fn open_device(connector: &mut Connector) -> Result<Box<dyn KeyDevice>, InjectorUnavailable> {
    let mut device = connector()?;
    device
        .warm_up()
        .map_err(|DeviceError| InjectorUnavailable::DeviceLost)?;
    Ok(device)
}

/// 固定序列；任一步失败时尽力释放已按下的键，避免卡住修饰键。
fn send_ctrl_v(device: &mut dyn KeyDevice) -> Result<(), DeviceError> {
    device.key(KEY_LEFTCTRL, true)?;
    let body = device
        .key(KEY_V, true)
        .and_then(|()| device.key(KEY_V, false));
    if body.is_err() {
        let _ = device.key(KEY_V, false);
        let _ = device.key(KEY_LEFTCTRL, false);
        return body;
    }
    device.key(KEY_LEFTCTRL, false)
}

// ---------------------------------------------------------------------------
// 生产实现：KWin org_kde_kwin_fake_input
// ---------------------------------------------------------------------------

struct FakeState;

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for FakeState {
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
delegate_noop!(FakeState: ignore OrgKdeKwinFakeInput);

/// 已认证、已预热的 fake_input 设备（独立 Wayland 连接）。
struct FakeInputDevice {
    _conn: Connection,
    queue: EventQueue<FakeState>,
    fake: OrgKdeKwinFakeInput,
}

impl FakeInputDevice {
    fn connect() -> Result<Self, InjectorUnavailable> {
        if !wayland::session_present() {
            return Err(InjectorUnavailable::NoWaylandSession);
        }
        let conn = wayland::connect().ok_or(InjectorUnavailable::ConnectFailed)?;
        let (globals, mut queue) = registry_queue_init::<FakeState>(&conn)
            .map_err(|_| InjectorUnavailable::ConnectFailed)?;
        let qh = queue.handle();
        // keyboard_key 自 v4 起提供。
        let fake: OrgKdeKwinFakeInput = globals
            .bind(&qh, 4..=5, ())
            .map_err(|_| InjectorUnavailable::NotOffered)?;
        fake.authenticate(
            "Searchis".into(),
            "自动粘贴：检索窗口关闭后向原应用发送 Ctrl+V".into(),
        );
        queue
            .roundtrip(&mut FakeState)
            .map_err(|_| InjectorUnavailable::NotOffered)?;
        Ok(Self {
            _conn: conn,
            queue,
            fake,
        })
    }
}

impl KeyDevice for FakeInputDevice {
    fn warm_up(&mut self) -> Result<(), DeviceError> {
        // KWin 丢弃新设备的第一个事件；用零位移指针移动预热，绝不用按键
        // （原型报告约束 2：Shift/Ctrl 单击会切换输入法中英文）。
        self.fake.pointer_motion(0.0, 0.0);
        self.ping()?;
        std::thread::sleep(WARM_UP_SETTLE);
        Ok(())
    }

    fn key(&mut self, code: u32, pressed: bool) -> Result<(), DeviceError> {
        self.fake.keyboard_key(code, u32::from(pressed));
        self.ping()
    }

    fn ping(&mut self) -> Result<(), DeviceError> {
        self.queue
            .roundtrip(&mut FakeState)
            .map(drop)
            .map_err(|_| DeviceError)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    #[derive(Debug, Clone, PartialEq, Eq)]
    enum Ev {
        WarmUp(usize),
        Key(usize, u32, bool),
        Ping(usize),
    }

    /// 记录事件的替身设备；`fail_at` 指定第几个按键事件失败（全局计数）。
    struct FakeDevice {
        id: usize,
        log: Arc<Mutex<Vec<Ev>>>,
        keys: Arc<AtomicUsize>,
        fail_key_at: Option<usize>,
        dead: bool,
    }

    impl KeyDevice for FakeDevice {
        fn warm_up(&mut self) -> Result<(), DeviceError> {
            self.log.lock().unwrap().push(Ev::WarmUp(self.id));
            Ok(())
        }
        fn key(&mut self, code: u32, pressed: bool) -> Result<(), DeviceError> {
            let n = self.keys.fetch_add(1, Ordering::SeqCst);
            if self.dead || Some(n) == self.fail_key_at {
                self.dead = true;
                return Err(DeviceError);
            }
            self.log.lock().unwrap().push(Ev::Key(self.id, code, pressed));
            Ok(())
        }
        fn ping(&mut self) -> Result<(), DeviceError> {
            self.log.lock().unwrap().push(Ev::Ping(self.id));
            if self.dead {
                Err(DeviceError)
            } else {
                Ok(())
            }
        }
    }

    struct Harness {
        paster: Paster,
        log: Arc<Mutex<Vec<Ev>>>,
        connects: Arc<AtomicUsize>,
    }

    /// `plan[i]` 决定第 i 次连接的结果：Ok(fail_key_at) 或 Err(原因)。
    fn harness(plan: Vec<Result<Option<usize>, InjectorUnavailable>>) -> Harness {
        let log = Arc::new(Mutex::new(Vec::new()));
        let connects = Arc::new(AtomicUsize::new(0));
        let keys = Arc::new(AtomicUsize::new(0));
        let (l, c) = (Arc::clone(&log), Arc::clone(&connects));
        let paster = Paster::with_connector(Box::new(move || {
            let id = c.fetch_add(1, Ordering::SeqCst);
            let step = plan.get(id).cloned().unwrap_or(Ok(None));
            step.map(|fail_key_at| {
                Box::new(FakeDevice {
                    id,
                    log: Arc::clone(&l),
                    keys: Arc::clone(&keys),
                    fail_key_at,
                    dead: false,
                }) as Box<dyn KeyDevice>
            })
        }));
        Harness {
            paster,
            log,
            connects,
        }
    }

    #[test]
    fn ctrl_v_sequence_is_fixed_and_device_is_reused() {
        let h = harness(vec![Ok(None)]);
        h.paster.inject_ctrl_v().unwrap();
        h.paster.inject_ctrl_v().unwrap();
        assert_eq!(h.connects.load(Ordering::SeqCst), 1, "device must be resident");
        let seq = vec![
            Ev::Key(0, KEY_LEFTCTRL, true),
            Ev::Key(0, KEY_V, true),
            Ev::Key(0, KEY_V, false),
            Ev::Key(0, KEY_LEFTCTRL, false),
        ];
        let mut expected = vec![Ev::WarmUp(0)];
        expected.extend(seq.clone());
        expected.extend(seq);
        assert_eq!(*h.log.lock().unwrap(), expected);
        assert_eq!(h.paster.status(), InjectorStatus::Ready);
    }

    #[test]
    fn warm_up_happens_at_start_without_any_key() {
        let h = harness(vec![Ok(None)]);
        h.paster.probe().unwrap();
        let log = h.log.lock().unwrap().clone();
        assert_eq!(log, vec![Ev::WarmUp(0), Ev::Ping(0)]);
    }

    #[test]
    fn not_offered_reports_unavailable_and_never_succeeds() {
        let h = harness(vec![Err(InjectorUnavailable::NotOffered); 3]);
        let err = h.paster.inject_ctrl_v().unwrap_err();
        assert_eq!(err.code, AUTOMATION_UNAVAILABLE);
        assert!(!h.paster.available());
        assert_eq!(
            h.paster.status(),
            InjectorStatus::Unavailable(InjectorUnavailable::NotOffered)
        );
        assert!(h.log.lock().unwrap().is_empty(), "no key may be sent");
    }

    #[test]
    fn device_lost_mid_sequence_releases_ctrl_and_reconnects_next_time() {
        // 第 2 个按键（V 按下）失败；之后设备失效，下一次请求重建并预热。
        let h = harness(vec![Ok(Some(1)), Ok(None)]);
        let err = h.paster.inject_ctrl_v().unwrap_err();
        assert_eq!(err.code, AUTOMATION_UNAVAILABLE);
        assert_eq!(
            h.paster.status(),
            InjectorStatus::Unavailable(InjectorUnavailable::DeviceLost)
        );
        h.paster.inject_ctrl_v().unwrap();
        assert_eq!(h.connects.load(Ordering::SeqCst), 2);
        let log = h.log.lock().unwrap().clone();
        assert_eq!(log[0], Ev::WarmUp(0));
        assert_eq!(log[1], Ev::Key(0, KEY_LEFTCTRL, true));
        // 重建的设备先预热再注入完整序列。
        let tail: Vec<_> = log.iter().skip_while(|e| **e != Ev::WarmUp(1)).cloned().collect();
        assert_eq!(
            tail,
            vec![
                Ev::WarmUp(1),
                Ev::Key(1, KEY_LEFTCTRL, true),
                Ev::Key(1, KEY_V, true),
                Ev::Key(1, KEY_V, false),
                Ev::Key(1, KEY_LEFTCTRL, false),
            ]
        );
    }

    #[test]
    fn device_lost_and_rebuild_failed_stays_unavailable_until_recheck_succeeds() {
        // 设备在注入中失效（E-14），重建也失败：注入与能力检测都报告不可用、从不成功；
        // 之后合成器恢复，下一次请求重新检测并恢复可用。
        let h = harness(vec![
            Ok(Some(0)),
            Err(InjectorUnavailable::NotOffered),
            Err(InjectorUnavailable::ConnectFailed),
            Ok(None),
        ]);
        assert_eq!(h.paster.inject_ctrl_v().unwrap_err().code, AUTOMATION_UNAVAILABLE);
        assert_eq!(h.paster.inject_ctrl_v().unwrap_err().code, AUTOMATION_UNAVAILABLE);
        assert_eq!(h.paster.probe(), Err(InjectorUnavailable::ConnectFailed));
        assert_eq!(
            h.paster.status(),
            InjectorStatus::Unavailable(InjectorUnavailable::ConnectFailed)
        );
        assert!(
            !h.log.lock().unwrap().iter().any(|e| matches!(e, Ev::Key(..))),
            "no key event may reach the compositor while unavailable"
        );
        h.paster.inject_ctrl_v().unwrap();
        assert_eq!(h.connects.load(Ordering::SeqCst), 4);
    }

    #[test]
    fn unavailable_at_start_is_rechecked_on_next_paste() {
        let h = harness(vec![Err(InjectorUnavailable::ConnectFailed), Ok(None)]);
        assert_eq!(
            h.paster.probe(),
            Ok(()),
            "probe re-detects in real time (E-14)"
        );
        h.paster.inject_ctrl_v().unwrap();
        assert_eq!(h.connects.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn real_connect_without_wayland_session_reports_unavailable() {
        // 只在未设置 WAYLAND_DISPLAY 的环境下验证（CI/嵌套运行器以外）。
        if wayland::session_present() {
            return;
        }
        let paster = Paster::start();
        assert_eq!(paster.probe(), Err(InjectorUnavailable::NoWaylandSession));
        assert_eq!(paster.inject_ctrl_v().unwrap_err().code, AUTOMATION_UNAVAILABLE);
    }
}
