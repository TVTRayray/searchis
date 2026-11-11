//! Wayland 剪贴板持有者：`ext_data_control_v1`，独立连接与线程 `searchis-clipboard`。
//!
//! 行为（Delta Spec “Wayland 剪贴板持有者”，PRD FR-FMT-01）：
//!
//! - 一次写入同时提供多个 MIME 类型；`set_selection` 之后做一次合成器 roundtrip，
//!   确认新数据源仍是当前选区后才向调用方返回成功。
//! - 合成器转发其他客户端的读取请求（`send`），按请求的 MIME 类型把数据写入管道；
//!   每次写入在独立线程中完成，大于 10 MB 的数据也能完整写出且不阻塞事件循环。
//! - 被其他程序接管（`cancelled`）后销毁数据源并释放数据，此后不再响应旧内容。
//! - 新写入替换旧数据源（旧源同样收到 `cancelled`）。
//! - 不读取其他应用的剪贴板内容（宪法 §2.9）：收到的 offer 一律直接销毁。
//!
//! 原型来源：`spike/gpui-wayland/src/wl.rs`（`set_clipboard`），本实现改为常驻线程，
//! 补齐连接失效重建、设备 `finished`、超时与错误码。

use std::{
    fs::File,
    io::{Read, Write},
    os::{
        fd::{AsFd, AsRawFd, OwnedFd},
        unix::net::UnixStream,
    },
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex,
    },
    time::Duration,
};

use searchis_core::{
    error::AppError,
    ports::{FormatClipboard, TextClipboard},
};
use wayland_client::{
    backend::WaylandError,
    delegate_noop, event_created_child,
    globals::{registry_queue_init, GlobalListContents},
    protocol::{wl_registry, wl_seat::WlSeat},
    Connection, Dispatch, EventQueue, QueueHandle,
};
use wayland_protocols::ext::data_control::v1::client::{
    ext_data_control_device_v1::{self, ExtDataControlDeviceV1},
    ext_data_control_manager_v1::ExtDataControlManagerV1,
    ext_data_control_offer_v1::ExtDataControlOfferV1,
    ext_data_control_source_v1::{self, ExtDataControlSourceV1},
};

use crate::wayland;

pub const CLIPBOARD_WRITE_FAILED: &str = "CLIPBOARD_WRITE_FAILED";
pub const FORMAT_COPY_FAILED: &str = "FORMAT_COPY_FAILED";

/// UTF-8 纯文本的标准 MIME 名。
pub const MIME_TEXT_UTF8: &str = "text/plain;charset=utf-8";

/// 纯文本写入同时提供的格式（Wayland 与 XWayland 应用都能读取）。
pub const TEXT_MIME_TYPES: [&str; 4] = [MIME_TEXT_UTF8, "text/plain", "UTF8_STRING", "TEXT"];

const REQUEST_TIMEOUT: Duration = Duration::from_secs(3);

/// 剪贴板写入失败的原因（只含类别，不含内容）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardUnavailable {
    NoWaylandSession,
    ConnectFailed,
    /// 合成器未提供 `ext_data_control_manager_v1`。
    ProtocolMissing,
    NoSeat,
    /// 合成器未接受选区（数据源在确认前即被取消）。
    Rejected,
    /// 连接在写入过程中断开且重建失败。
    ConnectionLost,
    /// 没有可写入的格式或格式名非法。
    InvalidFormats,
    /// 持有者线程已退出或超时无响应。
    NoResponse,
}

impl ClipboardUnavailable {
    fn reason(self) -> &'static str {
        match self {
            ClipboardUnavailable::NoWaylandSession => "当前不是 Wayland 会话",
            ClipboardUnavailable::ConnectFailed => "无法连接 KWin",
            ClipboardUnavailable::ProtocolMissing => {
                "合成器不支持 ext_data_control_v1 剪贴板协议"
            }
            ClipboardUnavailable::NoSeat => "合成器没有可用的输入座位",
            ClipboardUnavailable::Rejected => "合成器未接受新的剪贴板内容",
            ClipboardUnavailable::ConnectionLost => "与 KWin 的连接已断开",
            ClipboardUnavailable::InvalidFormats => "没有可写入的剪贴板格式",
            ClipboardUnavailable::NoResponse => "剪贴板线程无响应",
        }
    }

    fn to_app_error(self, code: &'static str) -> AppError {
        AppError::new(
            code,
            format!(
                "写入系统剪贴板失败：{}。内容未复制，请重试；持续失败请重启 Searchis。",
                self.reason()
            ),
        )
    }
}

/// 一组 MIME → 字节。字节以 `Arc` 共享，同一内容的多个别名不复制。
type Payload = Arc<Vec<(String, Arc<[u8]>)>>;

/// 纯文本写入的格式集合。
pub fn text_formats(text: String) -> Vec<(String, Arc<[u8]>)> {
    let bytes: Arc<[u8]> = Arc::from(text.into_bytes());
    TEXT_MIME_TYPES
        .iter()
        .map(|mime| ((*mime).to_owned(), Arc::clone(&bytes)))
        .collect()
}

/// 规范化格式转换产物：去掉重复 MIME（保留第一个）与空名；
/// 含 `text/plain` 但缺少 `text/plain;charset=utf-8` 时补上（同一份字节）。
pub fn normalize_formats(formats: Vec<(String, Vec<u8>)>) -> Vec<(String, Arc<[u8]>)> {
    let mut out: Vec<(String, Arc<[u8]>)> = Vec::with_capacity(formats.len() + 1);
    for (mime, bytes) in formats {
        if mime.is_empty() || mime.contains('\0') || out.iter().any(|(m, _)| *m == mime) {
            continue;
        }
        out.push((mime, Arc::from(bytes)));
    }
    let has_utf8 = out.iter().any(|(m, _)| m == MIME_TEXT_UTF8);
    if !has_utf8 {
        if let Some(pos) = out.iter().position(|(m, _)| m == "text/plain") {
            let bytes = Arc::clone(&out[pos].1);
            out.insert(pos, (MIME_TEXT_UTF8.to_owned(), bytes));
        }
    }
    out
}

enum Request {
    Set(Payload, mpsc::Sender<Result<(), ClipboardUnavailable>>),
    Shutdown,
}

struct Shared {
    requests: Mutex<mpsc::Sender<Request>>,
    wake: UnixStream,
    owned: Arc<AtomicBool>,
}

impl Shared {
    fn send(&self, request: Request) -> bool {
        let sent = self
            .requests
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .send(request)
            .is_ok();
        sent && (&self.wake).write_all(&[1]).is_ok()
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        self.send(Request::Shutdown);
    }
}

/// 剪贴板持有者句柄。克隆共享同一线程与连接。
#[derive(Clone)]
pub struct WaylandClipboard {
    shared: Arc<Shared>,
}

impl WaylandClipboard {
    /// 启动持有者线程。连接在首次写入时建立，断开后在下一次写入时重建。
    pub fn start() -> Self {
        let (tx, rx) = mpsc::channel();
        let owned = Arc::new(AtomicBool::new(false));
        let (wake_tx, wake_rx) = UnixStream::pair().expect("socketpair for clipboard wake-up");
        let _ = wake_rx.set_nonblocking(true);
        let thread_owned = Arc::clone(&owned);
        let _ = std::thread::Builder::new()
            .name("searchis-clipboard".into())
            .spawn(move || Holder::new(thread_owned).run(rx, wake_rx));
        Self {
            shared: Arc::new(Shared {
                requests: Mutex::new(tx),
                wake: wake_tx,
                owned,
            }),
        }
    }

    /// 以多个 MIME 类型持有剪贴板；合成器确认后返回。
    pub fn set_mime_data(&self, formats: Vec<(String, Arc<[u8]>)>) -> Result<(), ClipboardUnavailable> {
        if formats.is_empty() {
            return Err(ClipboardUnavailable::InvalidFormats);
        }
        let (reply_tx, reply_rx) = mpsc::channel();
        if !self.shared.send(Request::Set(Arc::new(formats), reply_tx)) {
            return Err(ClipboardUnavailable::NoResponse);
        }
        reply_rx
            .recv_timeout(REQUEST_TIMEOUT)
            .unwrap_or(Err(ClipboardUnavailable::NoResponse))
    }

    /// Searchis 当前是否仍持有剪贴板（被其他程序接管后为 false）。
    pub fn owns_selection(&self) -> bool {
        self.shared.owned.load(Ordering::SeqCst)
    }
}

impl TextClipboard for WaylandClipboard {
    fn write_text(&self, text: String) -> Result<(), AppError> {
        self.set_mime_data(text_formats(text))
            .map_err(|e| e.to_app_error(CLIPBOARD_WRITE_FAILED))
    }
}

impl FormatClipboard for WaylandClipboard {
    fn set_formats(&self, formats: Vec<(String, Vec<u8>)>) -> Result<(), AppError> {
        self.set_mime_data(normalize_formats(formats))
            .map_err(|e| e.to_app_error(FORMAT_COPY_FAILED))
    }
}

// ---------------------------------------------------------------------------
// 持有者线程
// ---------------------------------------------------------------------------

struct SourceData {
    payload: Payload,
    generation: u64,
}

struct HolderState {
    /// 当前选区对应的数据源世代号；被接管或断线后为 None。
    current: Option<u64>,
    owned: Arc<AtomicBool>,
    device_finished: bool,
}

impl HolderState {
    fn release(&mut self) {
        self.current = None;
        self.owned.store(false, Ordering::SeqCst);
    }
}

struct Live {
    conn: Connection,
    queue: EventQueue<HolderState>,
    manager: ExtDataControlManagerV1,
    device: ExtDataControlDeviceV1,
    _seat: WlSeat,
}

struct Holder {
    state: HolderState,
    live: Option<Live>,
    generation: u64,
}

impl Holder {
    fn new(owned: Arc<AtomicBool>) -> Self {
        Self {
            state: HolderState {
                current: None,
                owned,
                device_finished: false,
            },
            live: None,
            generation: 0,
        }
    }

    fn run(mut self, rx: mpsc::Receiver<Request>, wake: UnixStream) {
        loop {
            if let Some(live) = self.live.as_mut() {
                let healthy = live.queue.dispatch_pending(&mut self.state).is_ok()
                    && live.conn.flush().is_ok()
                    && !self.state.device_finished;
                if !healthy {
                    self.drop_connection();
                    continue;
                }
            }
            let guard = match self.live.as_ref() {
                Some(live) => match live.queue.prepare_read() {
                    Some(guard) => Some(guard),
                    // 队列里还有未分发的事件。
                    None => continue,
                },
                None => None,
            };
            let (wayland_ready, wake_ready) = match &guard {
                Some(g) => {
                    let r = wayland::poll_readable(&[g.connection_fd(), wake.as_fd()], None);
                    (r[0], r[1])
                }
                None => (false, wayland::poll_readable(&[wake.as_fd()], None)[0]),
            };
            if let Some(guard) = guard {
                if wayland_ready {
                    match guard.read() {
                        Ok(_) => {}
                        Err(WaylandError::Io(e)) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                        Err(_) => self.drop_connection(),
                    }
                }
            }
            if wake_ready {
                drain(&wake);
                loop {
                    match rx.try_recv() {
                        Ok(Request::Set(payload, reply)) => {
                            let _ = reply.send(self.set_selection(payload));
                        }
                        Ok(Request::Shutdown) | Err(mpsc::TryRecvError::Disconnected) => return,
                        Err(mpsc::TryRecvError::Empty) => break,
                    }
                }
            }
        }
    }

    fn drop_connection(&mut self) {
        self.live = None;
        self.state.release();
        self.state.device_finished = false;
    }

    /// 设置选区；已有连接失效时重建一次再试。
    fn set_selection(&mut self, payload: Payload) -> Result<(), ClipboardUnavailable> {
        let reused = self.live.is_some();
        match self.try_set_selection(Arc::clone(&payload)) {
            Err(ClipboardUnavailable::ConnectionLost) if reused => self.try_set_selection(payload),
            other => other,
        }
    }

    fn try_set_selection(&mut self, payload: Payload) -> Result<(), ClipboardUnavailable> {
        if self.live.is_none() {
            self.live = Some(connect()?);
        }
        let live = self.live.as_mut().expect("connected above");
        self.generation += 1;
        let generation = self.generation;
        let qh = live.queue.handle();
        let source = live.manager.create_data_source(
            &qh,
            SourceData {
                payload: Arc::clone(&payload),
                generation,
            },
        );
        for (mime, _) in payload.iter() {
            source.offer(mime.clone());
        }
        live.device.set_selection(Some(&source));
        self.state.current = Some(generation);
        let confirmed = live.queue.roundtrip(&mut self.state).is_ok() && !self.state.device_finished;
        if !confirmed {
            self.drop_connection();
            return Err(ClipboardUnavailable::ConnectionLost);
        }
        if self.state.current != Some(generation) {
            return Err(ClipboardUnavailable::Rejected);
        }
        self.state.owned.store(true, Ordering::SeqCst);
        Ok(())
    }
}

fn connect() -> Result<Live, ClipboardUnavailable> {
    if !wayland::session_present() {
        return Err(ClipboardUnavailable::NoWaylandSession);
    }
    let conn = wayland::connect().ok_or(ClipboardUnavailable::ConnectFailed)?;
    let (globals, queue) = registry_queue_init::<HolderState>(&conn)
        .map_err(|_| ClipboardUnavailable::ConnectFailed)?;
    let qh = queue.handle();
    let manager: ExtDataControlManagerV1 = globals
        .bind(&qh, 1..=1, ())
        .map_err(|_| ClipboardUnavailable::ProtocolMissing)?;
    let seat: WlSeat = globals
        .bind(&qh, 1..=9, ())
        .map_err(|_| ClipboardUnavailable::NoSeat)?;
    let device = manager.get_data_device(&seat, &qh, ());
    Ok(Live {
        conn,
        queue,
        manager,
        device,
        _seat: seat,
    })
}

fn drain(wake: &UnixStream) {
    let mut buf = [0u8; 64];
    while matches!((&*wake).read(&mut buf), Ok(n) if n > 0) {}
}

/// 在独立线程中把数据写入读取方的管道；未知 MIME 直接关闭管道。
fn serve(payload: &Payload, mime: &str, fd: OwnedFd) {
    let Some(bytes) = payload
        .iter()
        .find(|(m, _)| m == mime)
        .map(|(_, bytes)| Arc::clone(bytes))
    else {
        return;
    };
    set_blocking(&fd);
    let _ = std::thread::Builder::new()
        .name("searchis-clip-send".into())
        .spawn(move || {
            // 读取方提前关闭时得到 EPIPE（Rust 忽略 SIGPIPE），直接放弃。
            let _ = File::from(fd).write_all(&bytes);
        });
}

fn set_blocking(fd: &OwnedFd) {
    let raw = fd.as_raw_fd();
    // SAFETY: raw 来自仍然有效的 OwnedFd；fcntl 只读写文件状态标志。
    unsafe {
        let flags = libc::fcntl(raw, libc::F_GETFL);
        if flags >= 0 && flags & libc::O_NONBLOCK != 0 {
            libc::fcntl(raw, libc::F_SETFL, flags & !libc::O_NONBLOCK);
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for HolderState {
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
delegate_noop!(HolderState: ignore WlSeat);
delegate_noop!(HolderState: ignore ExtDataControlManagerV1);
delegate_noop!(HolderState: ignore ExtDataControlOfferV1);

impl Dispatch<ExtDataControlDeviceV1, ()> for HolderState {
    fn event(
        state: &mut Self,
        _: &ExtDataControlDeviceV1,
        event: ext_data_control_device_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            // 不读取其他应用的剪贴板：offer 直接销毁。
            ext_data_control_device_v1::Event::Selection { id: Some(offer) }
            | ext_data_control_device_v1::Event::PrimarySelection { id: Some(offer) } => {
                offer.destroy()
            }
            ext_data_control_device_v1::Event::Finished => state.device_finished = true,
            _ => {}
        }
    }

    event_created_child!(HolderState, ExtDataControlDeviceV1, [
        ext_data_control_device_v1::EVT_DATA_OFFER_OPCODE => (ExtDataControlOfferV1, ()),
    ]);
}

impl Dispatch<ExtDataControlSourceV1, SourceData> for HolderState {
    fn event(
        state: &mut Self,
        source: &ExtDataControlSourceV1,
        event: ext_data_control_source_v1::Event,
        data: &SourceData,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_data_control_source_v1::Event::Send { mime_type, fd } => {
                serve(&data.payload, &mime_type, fd)
            }
            ext_data_control_source_v1::Event::Cancelled => {
                source.destroy();
                if state.current == Some(data.generation) {
                    state.release();
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mimes(formats: &[(String, Arc<[u8]>)]) -> Vec<&str> {
        formats.iter().map(|(m, _)| m.as_str()).collect()
    }

    #[test]
    fn text_offers_four_aliases_sharing_one_buffer() {
        let formats = text_formats("hello1".into());
        assert_eq!(mimes(&formats), TEXT_MIME_TYPES.to_vec());
        for (_, bytes) in &formats {
            assert_eq!(&**bytes, b"hello1");
            assert!(Arc::ptr_eq(bytes, &formats[0].1));
        }
    }

    #[test]
    fn plain_text_gets_utf8_alias_before_it() {
        let formats = normalize_formats(vec![
            ("text/html".into(), b"<b>x</b>".to_vec()),
            ("text/plain".into(), b"x".to_vec()),
            ("UTF8_STRING".into(), b"x".to_vec()),
        ]);
        assert_eq!(
            mimes(&formats),
            vec!["text/html", MIME_TEXT_UTF8, "text/plain", "UTF8_STRING"]
        );
        assert_eq!(&*formats[1].1, b"x");
    }

    #[test]
    fn existing_utf8_alias_and_non_text_sets_are_kept() {
        let formats = normalize_formats(vec![
            (MIME_TEXT_UTF8.into(), b"a".to_vec()),
            ("text/plain".into(), b"b".to_vec()),
        ]);
        assert_eq!(mimes(&formats), vec![MIME_TEXT_UTF8, "text/plain"]);
        assert_eq!(&*formats[0].1, b"a");

        let formats = normalize_formats(vec![("XML Spreadsheet".into(), b"<x/>".to_vec())]);
        assert_eq!(mimes(&formats), vec!["XML Spreadsheet"]);
    }

    #[test]
    fn duplicates_and_invalid_names_are_dropped() {
        let formats = normalize_formats(vec![
            ("text/html".into(), b"1".to_vec()),
            ("text/html".into(), b"2".to_vec()),
            ("".into(), b"3".to_vec()),
            ("bad\0name".into(), b"4".to_vec()),
        ]);
        assert_eq!(mimes(&formats), vec!["text/html"]);
        assert_eq!(&*formats[0].1, b"1");
    }

    #[test]
    fn empty_write_is_rejected_with_format_error_code() {
        let clipboard = WaylandClipboard::start();
        let err = clipboard.set_formats(Vec::new()).unwrap_err();
        assert_eq!(err.code, FORMAT_COPY_FAILED);
        assert!(!clipboard.owns_selection());
    }

    #[test]
    fn without_wayland_session_writes_fail_with_port_error_codes() {
        // 真实会话中不运行：单元测试不得写用户剪贴板。
        if wayland::session_present() {
            return;
        }
        let clipboard = WaylandClipboard::start();
        assert_eq!(
            clipboard.write_text("x".into()).unwrap_err().code,
            CLIPBOARD_WRITE_FAILED
        );
        assert_eq!(
            clipboard
                .set_formats(vec![("text/plain".into(), b"x".to_vec())])
                .unwrap_err()
                .code,
            FORMAT_COPY_FAILED
        );
        assert!(!clipboard.owns_selection());
    }

    #[test]
    fn serve_writes_large_payload_completely_through_a_pipe() {
        let big: Arc<[u8]> = (0..12 * 1024 * 1024).map(|i| (i % 251) as u8).collect();
        let payload: Payload = Arc::new(vec![("text/html".into(), Arc::clone(&big))]);
        let (mut reader, writer) = UnixStream::pair().unwrap();
        serve(&payload, "text/html", OwnedFd::from(writer));
        let mut got = Vec::new();
        reader.read_to_end(&mut got).unwrap();
        assert_eq!(got.len(), big.len());
        assert!(got == *big);
    }

    #[test]
    fn serve_closes_pipe_for_unknown_mime() {
        let payload: Payload = Arc::new(vec![("text/html".into(), Arc::from(&b"x"[..]))]);
        let (mut reader, writer) = UnixStream::pair().unwrap();
        serve(&payload, "image/png", OwnedFd::from(writer));
        let mut got = Vec::new();
        reader.read_to_end(&mut got).unwrap();
        assert!(got.is_empty());
    }
}
