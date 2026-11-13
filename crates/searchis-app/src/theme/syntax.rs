//! 代码编辑器的语法高亮主题（契约 35 / `groups-language` Delta：高亮色只取语法高亮 token）。
//!
//! 与 Tauri 版 `CodeEditor.tsx` 的 `highlightStyle` 同一映射：关键字、类型名、标题 → keyword；
//! 字符串、正则 → string；注释 → comment（token 文档规定斜体）；数字、布尔、常量、属性名、标签 → number。
//! 其余 tree-sitter 捕获名不着色，按正文前景色显示。

use std::sync::Arc;

use gpui_kit::component::highlighter::{HighlightTheme, Language};

use super::tokens::{ThemeTokens, TokenColor};

/// 捕获名 → 语法 token（keyword / string / comment / number）。
const CAPTURES: &[(&str, Slot)] = &[
    ("keyword", Slot::Keyword),
    ("type", Slot::Keyword),
    ("title", Slot::Keyword),
    ("constructor", Slot::Keyword),
    ("string", Slot::String),
    ("string.regex", Slot::String),
    ("string.special", Slot::String),
    ("string.escape", Slot::String),
    ("comment", Slot::Comment),
    ("comment.doc", Slot::Comment),
    ("number", Slot::Number),
    ("boolean", Slot::Number),
    ("constant", Slot::Number),
    ("property", Slot::Number),
    ("attribute", Slot::Number),
    ("label", Slot::Number),
];

#[derive(Debug, Clone, Copy)]
enum Slot {
    Keyword,
    String,
    Comment,
    Number,
}

fn css(color: TokenColor) -> String {
    let alpha = (color.a.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02X}{:02X}{:02X}{:02X}", color.r, color.g, color.b, alpha)
}

/// 由当前配色的 token 生成 gpui-kit 高亮主题（Zed 主题 JSON 结构）。
pub fn highlight_theme(t: &ThemeTokens) -> Arc<HighlightTheme> {
    let mut syntax = serde_json::Map::new();
    for (capture, slot) in CAPTURES {
        let color = match slot {
            Slot::Keyword => t.syntax_keyword,
            Slot::String => t.syntax_string,
            Slot::Comment => t.syntax_comment,
            Slot::Number => t.syntax_number,
        };
        let mut style = serde_json::json!({ "color": css(color) });
        if matches!(slot, Slot::Comment) {
            style["font_style"] = "italic".into();
        }
        syntax.insert((*capture).to_string(), style);
    }
    let json = serde_json::json!({
        "name": if t.dark { "searchis-ember" } else { "searchis-botanical" },
        "appearance": if t.dark { "dark" } else { "light" },
        "style": {
            "editor.background": css(t.input),
            "editor.foreground": css(t.fg),
            "editor.line_number": css(t.fg_muted),
            "editor.active_line_number": css(t.fg_secondary),
            "syntax": syntax,
        },
    });
    // 结构固定、取值都来自 token：反序列化失败只可能是 gpui-kit 主题格式变化，测试会拦下。
    Arc::new(serde_json::from_value(json).expect("highlight theme JSON matches gpui-kit schema"))
}

/// 片段语言是否有 tree-sitter 语法（`ini`、`plain` 没有，按纯文本显示）。
pub fn has_grammar(language: &str) -> bool {
    !matches!(Language::from_str(language), Language::Plain)
}

#[cfg(test)]
mod tests {
    use super::*;
    use searchis_core::model::LANGUAGES;

    #[test]
    fn highlight_theme_uses_only_syntax_tokens() {
        for tokens in [ThemeTokens::botanical_light(), ThemeTokens::ember_dark()] {
            let theme = highlight_theme(tokens);
            let keyword = theme.style.syntax.style("keyword").and_then(|s| s.color);
            assert_eq!(keyword, Some(tokens.syntax_keyword.hsla()));
            let string = theme.style.syntax.style("string").and_then(|s| s.color);
            assert_eq!(string, Some(tokens.syntax_string.hsla()));
            let comment = theme.style.syntax.style("comment").unwrap();
            assert_eq!(comment.color, Some(tokens.syntax_comment.hsla()));
            assert_eq!(comment.font_style, Some(gpui_kit::FontStyle::Italic));
            let number = theme.style.syntax.style("number").and_then(|s| s.color);
            assert_eq!(number, Some(tokens.syntax_number.hsla()));
            // 未映射的捕获名不着色（正文前景色）。
            assert!(theme.style.syntax.style("variable").and_then(|s| s.color).is_none());
            assert!(theme.style.syntax.style("function").and_then(|s| s.color).is_none());
        }
    }

    #[test]
    fn five_languages_highlight_and_ini_plain_do_not() {
        let highlighted: Vec<&str> = LANGUAGES.iter().copied().filter(|l| has_grammar(l)).collect();
        assert_eq!(highlighted, ["bash", "sql", "yaml", "json", "toml"]);
        assert!(!has_grammar("ini"));
        assert!(!has_grammar("plain"));
    }
}
