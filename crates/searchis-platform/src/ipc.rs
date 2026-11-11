//! 单实例与命令行控制：Unix socket `$XDG_RUNTIME_DIR/searchis.sock`。
//!
//! - 同一用户只能运行一个实例：`searchis.lock`（`flock`）保证只有一个进程能绑定 socket，
//!   即使两个进程同时启动或 socket 文件残留。
//! - 协议：客户端发送一行命令名（[`AppCommand::wire_name`]），服务端回复 `ok` 或
//!   `err <类别>`；客户端以回复判断是否送达，调用方据此设置退出码。
//! - 只允许当前用户：socket 与锁文件权限 `0600`，服务端用 `SO_PEERCRED` 校验对端 uid。
//! - socket 文件残留（进程崩溃）：拿到锁后发现旧文件即删除并重建。
//!
//! socket 路径与 Tauri 版一致，命令名兼容 Tauri 版别名。

use std::{
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, Read, Write},
    os::{
        fd::AsRawFd,
        unix::{
            fs::{FileTypeExt, OpenOptionsExt, PermissionsExt},
            net::{UnixListener, UnixStream},
        },
    },
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

use crate::events::{emit, AppCommand, CommandSource, EventSender, PlatformEvent};

const SOCKET_NAME: &str = "searchis.sock";
const LOCK_NAME: &str = "searchis.lock";
const IO_TIMEOUT: Duration = Duration::from_secs(2);
const MAX_LINE: u64 = 64;

/// 运行时目录：`$XDG_RUNTIME_DIR`，缺失时 `/tmp/searchis-<uid>`（目录权限 0700）。
pub fn runtime_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(dir);
    }
    PathBuf::from(format!("/tmp/searchis-{}", current_uid()))
}

pub fn socket_path() -> PathBuf {
    runtime_dir().join(SOCKET_NAME)
}

fn current_uid() -> u32 {
    // SAFETY: getuid 无副作用、总是成功。
    unsafe { libc::getuid() }
}

/// 转发命令失败的原因。
#[derive(Debug, PartialEq, Eq)]
pub enum SendError {
    /// 没有正在运行的实例（socket 不存在或拒绝连接）；调用方应启动新实例。
    NoInstance,
    /// 已连接但命令未被确认送达。
    NotDelivered(String),
}

/// 把命令交给已运行实例。`Ok(())` 表示对方已确认收到。
pub fn send(command: AppCommand) -> Result<(), SendError> {
    send_to(&socket_path(), command)
}

/// 同 [`send`]；用于 [`IpcServer::bind`] 返回 `AlreadyRunning` 之后：
/// 对方可能刚拿到锁、尚未开始监听，在 `wait` 内重试。
pub fn send_with_retry(command: AppCommand, wait: Duration) -> Result<(), SendError> {
    let deadline = Instant::now() + wait;
    loop {
        match send(command) {
            Err(SendError::NoInstance) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(50));
            }
            other => return other,
        }
    }
}

pub fn send_to(socket: &Path, command: AppCommand) -> Result<(), SendError> {
    let mut stream = UnixStream::connect(socket).map_err(|_| SendError::NoInstance)?;
    let failed = |what: &str| SendError::NotDelivered(what.to_owned());
    stream
        .set_read_timeout(Some(IO_TIMEOUT))
        .and_then(|()| stream.set_write_timeout(Some(IO_TIMEOUT)))
        .map_err(|_| failed("io"))?;
    writeln!(stream, "{}", command.wire_name()).map_err(|_| failed("write"))?;
    let mut reply = String::new();
    BufReader::new(&stream)
        .take(MAX_LINE)
        .read_line(&mut reply)
        .map_err(|_| failed("no-reply"))?;
    match reply.trim() {
        "ok" => Ok(()),
        "" => Err(failed("no-reply")),
        other => Err(SendError::NotDelivered(other.to_owned())),
    }
}

/// 绑定失败的原因。
#[derive(Debug)]
pub enum BindError {
    /// 已有实例在运行：调用方应改为转发命令。
    AlreadyRunning,
    Io(std::io::Error),
}

/// 单实例服务端：持有锁与监听 socket。drop 时删除 socket 文件并释放锁。
pub struct IpcServer {
    listener: UnixListener,
    socket: PathBuf,
    _lock: File,
}

impl Drop for IpcServer {
    fn drop(&mut self) {
        // 先删 socket 再释放锁（字段随后 drop），新实例拿到锁时不会看到本实例的 socket。
        let _ = fs::remove_file(&self.socket);
    }
}

impl IpcServer {
    /// 在默认运行时目录绑定。
    pub fn bind() -> Result<Self, BindError> {
        Self::bind_in(&runtime_dir())
    }

    /// 在指定目录绑定（测试与验收使用隔离目录）。
    pub fn bind_in(dir: &Path) -> Result<Self, BindError> {
        fs::create_dir_all(dir).map_err(BindError::Io)?;
        if dir.starts_with("/tmp") {
            let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
        }
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .mode(0o600)
            .open(dir.join(LOCK_NAME))
            .map_err(BindError::Io)?;
        // SAFETY: fd 有效；锁随 File 存活，进程退出时由内核释放。
        if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
            return Err(BindError::AlreadyRunning);
        }
        let socket = dir.join(SOCKET_NAME);
        match fs::symlink_metadata(&socket) {
            // 拿到锁说明旧实例已不在：残留 socket 直接清理重建。只删除 socket 类型的文件。
            Ok(meta) if meta.file_type().is_socket() => fs::remove_file(&socket).map_err(BindError::Io)?,
            Ok(_) => {
                return Err(BindError::Io(std::io::Error::new(
                    std::io::ErrorKind::AlreadyExists,
                    "socket path is occupied by a non-socket file",
                )))
            }
            Err(_) => {}
        }
        let listener = UnixListener::bind(&socket).map_err(BindError::Io)?;
        fs::set_permissions(&socket, fs::Permissions::from_mode(0o600)).map_err(BindError::Io)?;
        Ok(Self {
            listener,
            socket,
            _lock: lock,
        })
    }

    pub fn socket_path(&self) -> &Path {
        &self.socket
    }

    /// 在后台线程 `searchis-ipc` 接收命令并转为 [`PlatformEvent`]。
    pub fn serve(self, events: EventSender) -> IpcHandle {
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop);
        let socket = self.socket.clone();
        let thread = std::thread::Builder::new()
            .name("searchis-ipc".into())
            .spawn(move || self.accept_loop(&events, &thread_stop))
            .ok();
        IpcHandle {
            stop,
            socket,
            thread,
        }
    }

    fn accept_loop(self, events: &EventSender, stop: &AtomicBool) {
        let uid = current_uid();
        for stream in self.listener.incoming() {
            if stop.load(Ordering::SeqCst) {
                break;
            }
            let Ok(stream) = stream else { continue };
            handle_client(stream, uid, events);
        }
    }
}

fn handle_client(mut stream: UnixStream, uid: u32, events: &EventSender) {
    let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
    if peer_uid(&stream) != Some(uid) {
        let _ = writeln!(stream, "err denied");
        return;
    }
    let mut line = String::new();
    if BufReader::new(&stream)
        .take(MAX_LINE)
        .read_line(&mut line)
        .is_err()
    {
        return;
    }
    let reply = match AppCommand::from_wire(line.trim()) {
        Some(command) => {
            if events.is_closed() {
                "err closed"
            } else {
                emit(events, PlatformEvent::command(command, CommandSource::Ipc));
                "ok"
            }
        }
        None => "err unknown-command",
    };
    let _ = writeln!(stream, "{reply}");
}

fn peer_uid(stream: &UnixStream) -> Option<u32> {
    let mut cred = libc::ucred {
        pid: 0,
        uid: 0,
        gid: 0,
    };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: cred/len 指向有效内存，长度与 SO_PEERCRED 要求一致。
    let rc = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut cred as *mut libc::ucred).cast(),
            &mut len,
        )
    };
    (rc == 0).then_some(cred.uid)
}

/// 运行中的 IPC 服务；`shutdown` 或 drop 时停止并删除 socket 文件、释放锁。
pub struct IpcHandle {
    stop: Arc<AtomicBool>,
    socket: PathBuf,
    thread: Option<JoinHandle<()>>,
}

impl IpcHandle {
    pub fn shutdown(mut self) {
        self.stop_now();
    }

    fn stop_now(&mut self) {
        if self.stop.swap(true, Ordering::SeqCst) {
            return;
        }
        // 唤醒阻塞中的 accept。
        let _ = UnixStream::connect(&self.socket);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for IpcHandle {
    fn drop(&mut self) {
        self.stop_now();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::event_channel;

    #[test]
    fn second_instance_forwards_command_and_first_receives_it() {
        let dir = tempfile::tempdir().unwrap();
        let (tx, rx) = event_channel();
        let handle = IpcServer::bind_in(dir.path()).unwrap().serve(tx);
        let socket = dir.path().join(SOCKET_NAME);
        assert_eq!(
            fs::metadata(&socket).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert!(matches!(
            IpcServer::bind_in(dir.path()),
            Err(BindError::AlreadyRunning)
        ));
        for command in AppCommand::ALL {
            send_to(&socket, command).unwrap();
            assert_eq!(
                rx.recv_blocking().unwrap(),
                PlatformEvent::command(command, CommandSource::Ipc)
            );
        }
        handle.shutdown();
        assert!(!socket.exists(), "socket removed on shutdown");
        assert_eq!(send_to(&socket, AppCommand::ToggleSearch), Err(SendError::NoInstance));
        // 锁已释放：可以再次绑定。
        drop(IpcServer::bind_in(dir.path()).unwrap());
    }

    #[test]
    fn stale_socket_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join(SOCKET_NAME);
        // 模拟崩溃残留：socket 文件存在但无人监听。
        drop(UnixListener::bind(&socket).unwrap());
        assert!(socket.exists());
        assert_eq!(send_to(&socket, AppCommand::ShowManager), Err(SendError::NoInstance));
        let (tx, rx) = event_channel();
        let _handle = IpcServer::bind_in(dir.path()).unwrap().serve(tx);
        send_to(&socket, AppCommand::ShowManager).unwrap();
        assert_eq!(
            rx.recv_blocking().unwrap(),
            PlatformEvent::command(AppCommand::ShowManager, CommandSource::Ipc)
        );
    }

    #[test]
    fn non_socket_file_at_path_is_not_deleted() {
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join(SOCKET_NAME);
        fs::write(&socket, "user data").unwrap();
        assert!(matches!(IpcServer::bind_in(dir.path()), Err(BindError::Io(_))));
        assert_eq!(fs::read_to_string(&socket).unwrap(), "user data");
    }

    #[test]
    fn unknown_command_is_rejected_without_event() {
        let dir = tempfile::tempdir().unwrap();
        let (tx, rx) = event_channel();
        let _handle = IpcServer::bind_in(dir.path()).unwrap().serve(tx);
        let mut stream = UnixStream::connect(dir.path().join(SOCKET_NAME)).unwrap();
        writeln!(stream, "rm -rf /").unwrap();
        let mut reply = String::new();
        BufReader::new(&stream).read_line(&mut reply).unwrap();
        assert_eq!(reply.trim(), "err unknown-command");
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn closed_receiver_reports_not_delivered() {
        let dir = tempfile::tempdir().unwrap();
        let (tx, rx) = event_channel();
        drop(rx);
        let _handle = IpcServer::bind_in(dir.path()).unwrap().serve(tx);
        assert_eq!(
            send_to(&dir.path().join(SOCKET_NAME), AppCommand::Quit),
            Err(SendError::NotDelivered("err closed".into()))
        );
    }
}
