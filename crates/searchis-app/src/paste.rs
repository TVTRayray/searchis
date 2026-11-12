//! 平台实现到 core 端口的接线：常驻注入设备 [`Paster`] → [`PasteInjector`]；
//! 剪贴板持有者缺失时的失败替身。

use searchis_core::error::AppError;
use searchis_core::ports::{FormatClipboard, PasteInjector, TextClipboard};
use searchis_platform::paster::{AUTOMATION_UNAVAILABLE, InjectorUnavailable, Paster};

/// 常驻 fake_input 设备（G2）实现 core 的注入端口。能力检测走一次实时 roundtrip，
/// 设备失效时由平台层重建一次。
pub struct PasterInjector(pub Paster);

impl PasteInjector for PasterInjector {
    fn check_available(&self) -> Result<(), AppError> {
        self.0.probe().map_err(InjectorUnavailable::to_app_error)
    }

    fn inject_ctrl_v(&self) -> Result<(), AppError> {
        self.0.inject_ctrl_v()
    }
}

/// 注入设备不存在：只复制。也用作验收的“注入不可用”场景（见 [`injector_disabled_for_acceptance`]）。
pub struct NoInjector;

impl PasteInjector for NoInjector {
    fn check_available(&self) -> Result<(), AppError> {
        Err(AppError::new(
            AUTOMATION_UNAVAILABLE,
            "自动粘贴不可用：KWin 按键注入不可用。已仅复制，请手动粘贴。",
        ))
    }

    fn inject_ctrl_v(&self) -> Result<(), AppError> {
        self.check_available()
    }
}

/// 剪贴板持有者未能启动时的替身：写入一律失败（不计数）。
pub struct NoClipboard;

impl TextClipboard for NoClipboard {
    fn write_text(&self, _text: String) -> Result<(), AppError> {
        Err(AppError::new(
            "CLIPBOARD_WRITE_FAILED",
            "无法写入剪贴板：剪贴板服务不可用。请重启 Searchis 后重试。",
        ))
    }
}

impl FormatClipboard for NoClipboard {
    fn set_formats(&self, _formats: Vec<(String, Vec<u8>)>) -> Result<(), AppError> {
        Err(AppError::new(
            "FORMAT_COPY_FAILED",
            "无法写入剪贴板：剪贴板服务不可用。请重启 Searchis 后重试。",
        ))
    }
}

/// 嵌套 KWin 验收的 AC-04 场景：KWin 6.8.1 不限制 fake_input，无法从外部让注入不可用，
/// 因此只在验收探针模式（`SEARCHIS_ACCEPTANCE_PROBE=1`）下读取
/// `SEARCHIS_ACCEPTANCE_NO_INJECTOR=1`，以“注入不可用”运行。正常运行时此开关无效。
pub fn injector_disabled_for_acceptance() -> bool {
    crate::probe::enabled()
        && std::env::var_os("SEARCHIS_ACCEPTANCE_NO_INJECTOR").is_some_and(|v| v == "1")
}
