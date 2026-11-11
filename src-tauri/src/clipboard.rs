use searchis_core::{error::AppError, ports::TextClipboard};

pub struct TauriTextClipboard {
    app: tauri::AppHandle,
}

impl TauriTextClipboard {
    pub fn new(app: tauri::AppHandle) -> Self {
        Self { app }
    }
}

impl TextClipboard for TauriTextClipboard {
    fn write_text(&self, text: String) -> Result<(), AppError> {
        use tauri_plugin_clipboard_manager::ClipboardExt;
        self.app.clipboard().write_text(text).map_err(|_| {
            AppError::new(
                "CLIPBOARD_WRITE_FAILED",
                "无法写入系统剪贴板。请检查剪贴板管理器后重试。",
            )
        })
    }
}
