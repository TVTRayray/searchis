//! 验收探针：设置 `SEARCHIS_ACCEPTANCE_PROBE=1` 时，把生命周期事件逐行写到标准输出，
//! 供 `tools/acceptance` 在嵌套 KWin 中断言（`PROBE <ms> <event> [key=value…]`）。
//!
//! 只输出事件名、窗口名、错误码与耗时，从不输出片段正文、查询词或文件名。

use std::io::Write as _;
use std::sync::OnceLock;
use std::time::Instant;

static START: OnceLock<Instant> = OnceLock::new();
static ENABLED: OnceLock<bool> = OnceLock::new();

/// 进程启动时调用一次，作为时间基准。
pub fn init() {
    START.get_or_init(Instant::now);
    ENABLED.get_or_init(|| std::env::var_os("SEARCHIS_ACCEPTANCE_PROBE").is_some_and(|v| v == "1"));
}

pub fn enabled() -> bool {
    *ENABLED.get().unwrap_or(&false)
}

pub fn emit(event: &str, fields: &[(&str, &dyn std::fmt::Display)]) {
    if !enabled() {
        return;
    }
    let ms = START.get_or_init(Instant::now).elapsed().as_millis();
    let mut line = format!("PROBE {ms} {event}");
    for (key, value) in fields {
        line.push_str(&format!(" {key}={value}"));
    }
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}
