//! 设计 token：`docs/design/design-tokens.md` 的手工映射（浅色“植物” / 深色“暖炭”）。
//!
//! 取值只能随该文档变更；单元测试逐行解析文档颜色表并与这里比对。
//! 组件不得直接写颜色，一律经 [`ThemeTokens`] 的语义字段取色。

use gpui_kit::{Hsla, Rgba};

/// 一个颜色 token：8 位 RGB + 不透明度（与文档中的 `#RRGGBB` / `rgba()` 写法一一对应）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TokenColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: f32,
}

impl TokenColor {
    pub const fn hex(rgb: u32) -> Self {
        Self {
            r: (rgb >> 16) as u8,
            g: (rgb >> 8) as u8,
            b: rgb as u8,
            a: 1.0,
        }
    }

    pub const fn rgba(r: u8, g: u8, b: u8, a: f32) -> Self {
        Self { r, g, b, a }
    }

    pub fn hsla(self) -> Hsla {
        Rgba {
            r: self.r as f32 / 255.0,
            g: self.g as f32 / 255.0,
            b: self.b as f32 / 255.0,
            a: self.a,
        }
        .into()
    }
}

impl From<TokenColor> for Hsla {
    fn from(color: TokenColor) -> Self {
        color.hsla()
    }
}

/// 一套主题的全部颜色 token（字段与文档颜色表逐行对应）。
#[derive(Debug, Clone, PartialEq)]
pub struct ThemeTokens {
    pub dark: bool,
    /// `--color-canvas` 窗口底色。
    pub canvas: TokenColor,
    /// `--color-surface` 详情区 / 卡片。
    pub surface: TokenColor,
    /// 侧栏底：管理窗口左栏、设置导航。
    pub sidebar: TokenColor,
    /// 列表栏底：管理窗口中栏。
    pub list_pane: TokenColor,
    /// 输入框 / 快捷键标签底（填充式输入、Kbd）。
    pub input: TokenColor,
    /// 代码块底。
    pub code_block: TokenColor,
    /// 快搜底栏。
    pub footer: TokenColor,
    pub fg: TokenColor,
    pub fg_secondary: TokenColor,
    pub fg_muted: TokenColor,
    pub fg_disabled: TokenColor,
    pub border: TokenColor,
    pub border_strong: TokenColor,
    /// `--color-accent`：强调文字与图标。
    pub accent: TokenColor,
    pub button_primary_bg: TokenColor,
    pub button_primary_fg: TokenColor,
    pub button_primary_hover: TokenColor,
    pub button_secondary_border: TokenColor,
    pub selected_bg: TokenColor,
    pub selected_border: TokenColor,
    pub icon_bg: TokenColor,
    pub focus_ring: TokenColor,
    pub highlight: TokenColor,
    /// 窗口 / 浮层阴影颜色（浅色文档只给出 RGB，透明度取 Tauri 版 `--shadow-window` 的 0.18）。
    pub shadow: TokenColor,
    pub success: TokenColor,
    pub warning: TokenColor,
    pub danger: TokenColor,
    pub file_doc: TokenColor,
    pub file_sheet: TokenColor,
    pub file_pdf: TokenColor,
    pub file_code: TokenColor,
    pub syntax_keyword: TokenColor,
    pub syntax_string: TokenColor,
    /// 注释：斜体渲染。
    pub syntax_comment: TokenColor,
    pub syntax_number: TokenColor,
    /// `--grain-opacity` 纸张颗粒不透明度。
    pub grain_opacity: f32,
}

const fn hex(rgb: u32) -> TokenColor {
    TokenColor::hex(rgb)
}

const fn rgba(r: u8, g: u8, b: u8, a: f32) -> TokenColor {
    TokenColor::rgba(r, g, b, a)
}

static BOTANICAL_LIGHT: ThemeTokens = ThemeTokens {
    dark: false,
    canvas: hex(0xF2EEE2),
    surface: hex(0xFAF8F1),
    sidebar: hex(0xEDE8DA),
    list_pane: hex(0xF6F3EA),
    input: hex(0xEDE8DC),
    code_block: hex(0xF2EEE3),
    footer: hex(0xF3EFE5),
    fg: hex(0x2D3A31),
    fg_secondary: hex(0x46524A),
    fg_muted: hex(0x66705F),
    fg_disabled: hex(0xA8AE9F),
    border: hex(0xE3DDD0),
    border_strong: hex(0xCFC7B6),
    accent: hex(0x5E7056),
    button_primary_bg: hex(0x2D3A31),
    button_primary_fg: hex(0xF9F8F4),
    button_primary_hover: hex(0xA65A44),
    button_secondary_border: hex(0x8C9A84),
    selected_bg: rgba(140, 154, 132, 0.20),
    selected_border: rgba(140, 154, 132, 0.60),
    icon_bg: rgba(140, 154, 132, 0.16),
    focus_ring: hex(0x8C9A84),
    highlight: rgba(214, 180, 90, 0.34),
    shadow: rgba(45, 58, 49, 0.18),
    success: hex(0x4D7C3A),
    warning: hex(0xA86A12),
    danger: hex(0xB23A2E),
    file_doc: hex(0x5F7183),
    file_sheet: hex(0x5E7056),
    file_pdf: hex(0xB0664F),
    file_code: hex(0x4B5850),
    syntax_keyword: hex(0xA65A44),
    syntax_string: hex(0x5E7056),
    syntax_comment: hex(0x8A8F84),
    syntax_number: hex(0x5F7183),
    grain_opacity: 0.06,
};

static EMBER_DARK: ThemeTokens = ThemeTokens {
    dark: true,
    canvas: hex(0x1A1917),
    surface: hex(0x262624),
    sidebar: hex(0x1F1E1D),
    list_pane: hex(0x232321),
    input: hex(0x30302E),
    code_block: hex(0x1F1E1D),
    footer: hex(0x1F1E1D),
    fg: hex(0xF5F4EE),
    fg_secondary: hex(0xC2C0B6),
    fg_muted: hex(0x9C9A92),
    fg_disabled: hex(0x6B6A64),
    border: rgba(222, 220, 209, 0.11),
    border_strong: rgba(222, 220, 209, 0.22),
    accent: hex(0xE5916F),
    button_primary_bg: hex(0xB35838),
    button_primary_fg: hex(0xFFF8F2),
    button_primary_hover: hex(0xA9522F),
    button_secondary_border: rgba(229, 145, 111, 0.55),
    selected_bg: rgba(217, 119, 87, 0.16),
    selected_border: rgba(217, 119, 87, 0.45),
    icon_bg: rgba(217, 119, 87, 0.14),
    focus_ring: hex(0xD97757),
    highlight: rgba(214, 170, 80, 0.30),
    shadow: rgba(0, 0, 0, 0.45),
    success: hex(0x8FBF7A),
    warning: hex(0xE0B05A),
    danger: hex(0xE5806F),
    file_doc: hex(0x93A9C6),
    file_sheet: hex(0x9BBF84),
    file_pdf: hex(0xE3907C),
    file_code: hex(0xB5AFA2),
    syntax_keyword: hex(0xE59A7A),
    syntax_string: hex(0xA9C98F),
    syntax_comment: hex(0x8A877E),
    syntax_number: hex(0x9DB4D3),
    grain_opacity: 0.035,
};

impl ThemeTokens {
    /// 浅色“植物”。
    pub fn botanical_light() -> &'static ThemeTokens {
        &BOTANICAL_LIGHT
    }

    /// 深色“暖炭”。
    pub fn ember_dark() -> &'static ThemeTokens {
        &EMBER_DARK
    }
}

/// 两套主题共用的形状 token（px）。输入框、按钮、快捷键标签、徽标为胶囊形。
pub mod radius {
    pub const WINDOW: f32 = 26.0;
    pub const CARD: f32 = 18.0;
    pub const ROW: f32 = 14.0;
    pub const PILL: f32 = 999.0;
}

/// 两套主题共用的字体 token。
pub mod font {
    /// 标题：只用于 18px 及以上，中文不斜体。
    pub const HEADING: &str = "Playfair Display";
    /// 正文。随包的 fontsource 拉丁子集把 name 表中的家族名写成了
    /// “Source Sans 3 ExtraLight”（字重仍为 400/500/600）；浏览器靠 `@font-face` 改名，
    /// gpui 按 name 表查找，所以这里必须用实际家族名。
    pub const BODY: &str = "Source Sans 3 ExtraLight";
    pub const MONO: &str = "JetBrains Mono";
    /// 中文回退（系统 `noto-fonts-cjk`）。
    pub const CJK_SANS: &str = "Noto Sans CJK SC";
    pub const CJK_SERIF: &str = "Noto Serif CJK SC";
    /// 标题最小字号。
    pub const HEADING_MIN_PX: f32 = 18.0;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 文档中一个单元格里的取值；`a` 为 None 表示文档未给出透明度（`rgba(45,58,49,…)`）。
    #[derive(Debug, Clone, Copy)]
    struct DocColor {
        r: u8,
        g: u8,
        b: u8,
        a: Option<f32>,
    }

    fn parse_hex(text: &str) -> DocColor {
        let v = u32::from_str_radix(&text[1..7], 16).expect("hex color");
        DocColor {
            r: (v >> 16) as u8,
            g: (v >> 8) as u8,
            b: v as u8,
            a: Some(1.0),
        }
    }

    fn parse_rgba(text: &str) -> DocColor {
        let inner = text.trim_start_matches("rgba(").trim_end_matches(')');
        let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
        assert_eq!(parts.len(), 4, "rgba components in {text}");
        let channel = |s: &str| s.parse::<u8>().expect("rgb channel");
        let alpha = match parts[3] {
            "…" | "..." => None,
            a => Some(a.parse::<f32>().expect("alpha")),
        };
        DocColor {
            r: channel(parts[0]),
            g: channel(parts[1]),
            b: channel(parts[2]),
            a: alpha,
        }
    }

    /// 解析一个主题列单元格：`a / b / c`（斜杠两侧空格可省），每段取反引号内的值；
    /// 只写 `.22` 的段沿用前一段 rgba 的 RGB。
    fn parse_cell(cell: &str) -> Vec<DocColor> {
        let mut values: Vec<DocColor> = Vec::new();
        for part in cell.split('/') {
            let raw = part
                .split('`')
                .nth(1)
                .unwrap_or(part)
                .trim()
                .to_string();
            let color = if raw.starts_with('#') {
                parse_hex(&raw)
            } else if raw.starts_with("rgba(") {
                parse_rgba(&raw)
            } else if raw.starts_with('.') {
                let prev = *values.last().expect("alpha shorthand needs a previous rgba");
                DocColor {
                    a: Some(raw.parse::<f32>().expect("alpha shorthand")),
                    ..prev
                }
            } else {
                panic!("unrecognized color value {raw:?} in cell {cell:?}");
            };
            values.push(color);
        }
        values
    }

    /// 文档颜色表：每行 (第一列, 浅色单元格, 深色单元格)。
    fn doc_rows() -> Vec<(String, String, String)> {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/design/design-tokens.md");
        let text = std::fs::read_to_string(path).expect("read docs/design/design-tokens.md");
        let section = text
            .split("## 色彩")
            .nth(1)
            .expect("color section")
            .split("\n## ")
            .next()
            .unwrap();
        section
            .lines()
            .filter(|line| line.starts_with('|'))
            .skip(2) // 表头与分隔行
            .map(|line| {
                let cells: Vec<String> = line
                    .trim()
                    .trim_matches('|')
                    .split('|')
                    .map(|c| c.trim().to_string())
                    .collect();
                assert!(cells.len() >= 3, "malformed row {line}");
                (cells[0].clone(), cells[1].clone(), cells[2].clone())
            })
            .collect()
    }

    type Pick = fn(&ThemeTokens) -> TokenColor;

    /// 文档行（第一列前缀）→ 该行依次对应的 token 字段。
    fn mapping() -> Vec<(&'static str, Vec<Pick>)> {
        vec![
            ("`--color-canvas`", vec![|t| t.canvas]),
            ("`--color-surface`", vec![|t| t.surface]),
            ("侧栏底", vec![|t| t.sidebar]),
            ("列表栏底", vec![|t| t.list_pane]),
            ("输入框 / 快捷键标签底", vec![|t| t.input]),
            ("代码块 / 底栏", vec![|t| t.code_block, |t| t.footer]),
            ("`--color-fg` / secondary / muted", vec![|t| t.fg, |t| t.fg_secondary, |t| t.fg_muted]),
            ("`--color-fg-disabled`", vec![|t| t.fg_disabled]),
            ("`--color-border` / strong", vec![|t| t.border, |t| t.border_strong]),
            ("`--color-accent`", vec![|t| t.accent]),
            ("主按钮底 / 文字", vec![|t| t.button_primary_bg, |t| t.button_primary_fg]),
            ("主按钮悬停", vec![|t| t.button_primary_hover]),
            ("`--color-btn-secondary-border`", vec![|t| t.button_secondary_border]),
            ("选中背景 / 选中描边", vec![|t| t.selected_bg, |t| t.selected_border]),
            ("`--color-icon-bg`", vec![|t| t.icon_bg]),
            ("`--color-focus-ring`", vec![|t| t.focus_ring]),
            ("`--color-highlight`", vec![|t| t.highlight]),
            ("阴影颜色", vec![|t| t.shadow]),
            ("success / warning / danger", vec![|t| t.success, |t| t.warning, |t| t.danger]),
            (
                "`--color-file-doc/sheet/pdf/code`",
                vec![|t| t.file_doc, |t| t.file_sheet, |t| t.file_pdf, |t| t.file_code],
            ),
            (
                "`--color-syntax-keyword/string/comment/number`",
                vec![
                    |t| t.syntax_keyword,
                    |t| t.syntax_string,
                    |t| t.syntax_comment,
                    |t| t.syntax_number,
                ],
            ),
        ]
    }

    fn assert_matches(row: &str, theme: &str, doc: DocColor, actual: TokenColor) {
        assert_eq!(
            (doc.r, doc.g, doc.b),
            (actual.r, actual.g, actual.b),
            "{theme} row {row}: rgb differs"
        );
        if let Some(a) = doc.a {
            assert!((a - actual.a).abs() < 1e-6, "{theme} row {row}: alpha {a} vs {}", actual.a);
        }
    }

    #[test]
    fn tokens_match_design_tokens_doc_row_by_row() {
        let rows = doc_rows();
        let mapping = mapping();
        assert_eq!(
            rows.len(),
            mapping.len(),
            "design-tokens.md color table has {} rows, theme mapping has {}",
            rows.len(),
            mapping.len()
        );
        let mut checked = 0;
        for ((label, light, dark), (prefix, picks)) in rows.iter().zip(&mapping) {
            assert!(label.starts_with(prefix), "row order: expected {prefix}, found {label}");
            let light_values = parse_cell(light);
            let dark_values = parse_cell(dark);
            assert_eq!(light_values.len(), picks.len(), "light values in row {label}");
            // 深色列只写一个值时对整行所有字段生效（如“代码块 / 底栏”）。
            assert!(
                dark_values.len() == picks.len() || dark_values.len() == 1,
                "dark values in row {label}"
            );
            for (i, pick) in picks.iter().enumerate() {
                let dark_doc = dark_values[if dark_values.len() == 1 { 0 } else { i }];
                assert_matches(label, "light", light_values[i], pick(ThemeTokens::botanical_light()));
                assert_matches(label, "dark", dark_doc, pick(ThemeTokens::ember_dark()));
                checked += 2;
            }
        }
        assert_eq!(checked, 2 * 35, "every color token checked in both themes");
    }

    #[test]
    fn grain_opacity_matches_doc() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/design/design-tokens.md");
        let text = std::fs::read_to_string(path).unwrap();
        assert!(text.contains("`--grain-opacity` 浅色 0.06、深色 0.035"));
        assert_eq!(ThemeTokens::botanical_light().grain_opacity, 0.06);
        assert_eq!(ThemeTokens::ember_dark().grain_opacity, 0.035);
    }

    #[test]
    fn shapes_match_doc() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/design/design-tokens.md");
        let text = std::fs::read_to_string(path).unwrap();
        for (token, value) in [
            ("`--radius-window` | 26px", radius::WINDOW),
            ("`--radius-card` | 18px", radius::CARD),
            ("`--radius-row` | 14px", radius::ROW),
            ("`--radius-pill` | 999px", radius::PILL),
        ] {
            assert!(text.contains(token), "doc row {token}");
            let px: f32 = token.split("| ").nth(1).unwrap().trim_end_matches("px").parse().unwrap();
            assert_eq!(px, value);
        }
        assert!(text.contains("\"Playfair Display\""));
        assert!(text.contains("JetBrains Mono"));
        assert!(text.contains("\"Source Sans 3\""));
    }

    #[test]
    fn hsla_conversion_keeps_alpha() {
        let c = TokenColor::rgba(140, 154, 132, 0.2).hsla();
        assert!((c.a - 0.2).abs() < 1e-6);
        let opaque = TokenColor::hex(0x2D3A31).hsla();
        assert_eq!(opaque.a, 1.0);
    }
}
