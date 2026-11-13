//! 随二进制发货的资源：字体、纸张颗粒纹理与 lucide 图标。

use std::borrow::Cow;

use gpui_kit::assets::Assets as KitAssets;
use gpui_kit::{App, AssetSource, Result, SharedString};

/// 纸张颗粒纹理（256×256 灰度噪声，平铺使用）。
pub const GRAIN_PATH: &str = "searchis/grain.png";
pub const GRAIN_TILE_PX: f32 = 256.0;
const GRAIN_PNG: &[u8] = include_bytes!("../assets/textures/grain.png");

gpui_kit::assets::icon_assets!(ShellIcons, [
    Keyboard, Moon, Settings, Sun, SunMoon, Search, TriangleAlert, Info, X,
    // 检索窗口结果行 Q-A 与底栏（G4）。
    FileText, FileCode, FileSpreadsheet, FileType, Terminal, Database, Braces, StarFill, Lock,
    LayoutGrid, CircleAlert,
    // 管理窗口左栏、列表与详情（G5a）。
    Layers, Star, Clock, Folder, FolderOpen, Inbox, ChevronDown, ChevronRight, Plus, Tag, Trash, RotateCcw,
    RefreshCw, ArrowUpDown, Shield, Close,
    // 右栏表单、文件模板详情、“+”菜单与拖入提示（G5b）。
    Pencil, Copy, Check, Eye, EyeOff, ExternalLink, AppWindow, Download, Upload, Type,
    // 设置视图与首次向导（G6）。
    ArrowLeft, ArrowRight, Zap, HardDrive, Monitor, ShieldCheck, Sparkles, CircleCheck,
]);

/// 应用资源源：本应用资源 → 本应用选用的图标 → gpui-kit 组件默认图标。
///
/// lucide 原始 SVG 描边为 2；设计规范要求 1.5，加载时统一改写（含 gpui-kit 组件内部图标）。
pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path == GRAIN_PATH {
            return Ok(Some(Cow::Borrowed(GRAIN_PNG)));
        }
        let found = match ShellIcons.load(path)? {
            Some(bytes) => Some(bytes),
            None => KitAssets.load(path).ok().flatten(),
        };
        Ok(found.map(|bytes| {
            if path.ends_with(".svg") {
                thin_stroke(bytes)
            } else {
                bytes
            }
        }))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut all = ShellIcons.list(path)?;
        all.extend(KitAssets.list(path)?);
        if GRAIN_PATH.starts_with(path) {
            all.push(GRAIN_PATH.into());
        }
        Ok(all)
    }
}

/// `stroke-width="2"` → `stroke-width="1.5"`（只改写这一属性，其他内容原样）。
fn thin_stroke(svg: Cow<'static, [u8]>) -> Cow<'static, [u8]> {
    const FROM: &[u8] = b"stroke-width=\"2\"";
    const TO: &[u8] = b"stroke-width=\"1.5\"";
    if !svg.windows(FROM.len()).any(|w| w == FROM) {
        return svg;
    }
    let mut out = Vec::with_capacity(svg.len() + 8);
    let mut rest: &[u8] = &svg;
    while let Some(pos) = rest.windows(FROM.len()).position(|w| w == FROM) {
        out.extend_from_slice(&rest[..pos]);
        out.extend_from_slice(TO);
        rest = &rest[pos + FROM.len()..];
    }
    out.extend_from_slice(rest);
    Cow::Owned(out)
}

/// 随包字体（OFL，拉丁子集，由 Tauri 版 `src/assets/fonts/*.woff2` 解压为 TTF）。
const FONTS: &[&[u8]] = &[
    include_bytes!("../assets/fonts/playfair-display-latin-500-normal.ttf"),
    include_bytes!("../assets/fonts/playfair-display-latin-500-italic.ttf"),
    include_bytes!("../assets/fonts/playfair-display-latin-600-normal.ttf"),
    include_bytes!("../assets/fonts/source-sans-3-latin-400-normal.ttf"),
    include_bytes!("../assets/fonts/source-sans-3-latin-500-normal.ttf"),
    include_bytes!("../assets/fonts/source-sans-3-latin-600-normal.ttf"),
    include_bytes!("../assets/fonts/jetbrains-mono-latin-400-normal.ttf"),
    include_bytes!("../assets/fonts/jetbrains-mono-latin-500-normal.ttf"),
    include_bytes!("../assets/fonts/jetbrains-mono-latin-600-normal.ttf"),
    include_bytes!("../assets/fonts/jetbrains-mono-latin-700-normal.ttf"),
];

/// 注册随包字体。中文字形由系统 Noto CJK 回退提供。
pub fn register_fonts(cx: &mut App) -> Result<()> {
    cx.text_system()
        .add_fonts(FONTS.iter().map(|bytes| Cow::Borrowed(*bytes)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stroke_is_thinned_everywhere() {
        let svg = br#"<svg stroke-width="2"><path stroke-width="2"/><g stroke-width="20"/></svg>"#;
        let out = thin_stroke(Cow::Borrowed(&svg[..]));
        assert_eq!(
            std::str::from_utf8(&out).unwrap(),
            r#"<svg stroke-width="1.5"><path stroke-width="1.5"/><g stroke-width="20"/></svg>"#
        );
        let plain = thin_stroke(Cow::Borrowed(&b"<svg/>"[..]));
        assert!(matches!(plain, Cow::Borrowed(_)));
    }

    #[test]
    fn shell_icons_and_grain_load_with_thin_stroke() {
        for path in ["icons/keyboard.svg", "icons/sun-moon.svg", "icons/settings.svg"] {
            let bytes = AppAssets.load(path).unwrap().unwrap_or_else(|| panic!("{path}"));
            let text = std::str::from_utf8(&bytes).unwrap();
            assert!(text.contains("stroke-width=\"1.5\""), "{path}");
            assert!(!text.contains("stroke-width=\"2\""), "{path}");
        }
        let grain = AppAssets.load(GRAIN_PATH).unwrap().unwrap();
        assert_eq!(&grain[1..4], b"PNG");
    }

    #[test]
    fn every_icon_the_windows_use_is_bundled() {
        use gpui_kit::assets::IconName::*;
        // 与 windows/ 下所有 `IconName::X` 用法同步；缺失时界面上图标会静默消失。
        for icon in [
            Keyboard, SunMoon, Settings, Search, TriangleAlert, Info, Close, FileText, FileCode, FileSpreadsheet,
            FileType, Terminal, Database, Braces, StarFill, Lock, CircleAlert, Layers, Star, Clock, Folder,
            FolderOpen, Inbox, ChevronDown, ChevronRight, Plus, Tag, Trash, RotateCcw, RefreshCw, ArrowUpDown,
            Shield, Pencil, Copy, Check, Eye, EyeOff, ExternalLink, AppWindow, Download, Upload, Type,
            ArrowLeft, ArrowRight, Zap, HardDrive, Monitor, ShieldCheck, Sparkles, CircleCheck, Sun, Moon,
        ] {
            let path = icon.path();
            assert!(AppAssets.load(&path).unwrap().is_some(), "missing icon {path}");
        }
    }

    #[test]
    fn bundled_fonts_are_truetype() {
        for bytes in FONTS {
            assert_eq!(&bytes[..4], &[0, 1, 0, 0], "TrueType sfnt header");
        }
    }
}
