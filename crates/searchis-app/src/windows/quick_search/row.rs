//! 结果行 Q-A 的显示规则（System Spec `groups-language`“快搜结果行 Q-A”、`formatted-copy-export`
//! “快搜结果行显示文件模板”）：图标、徽标、分组标题、匹配高亮与底栏状态。与 Tauri 版
//! `QuickSearchWindow.tsx` / `FileTypeIcon.tsx` 的规则一一对应；渲染只用纯文本元素。

use std::ops::Range;

use gpui_kit::assets::IconName;

use crate::theme::{ThemeTokens, TokenColor};

/// 文件模板类别（决定图标与颜色 token）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileCategory {
    Doc,
    Sheet,
    Pdf,
    Code,
}

pub fn file_category(ext: Option<&str>) -> FileCategory {
    let ext = ext.unwrap_or_default().to_ascii_lowercase();
    match ext.as_str() {
        "xlsx" | "xls" | "xlsm" | "csv" | "tsv" | "ods" => FileCategory::Sheet,
        "pdf" => FileCategory::Pdf,
        "md" | "markdown" | "txt" | "doc" | "docx" | "odt" | "rtf" | "ppt" | "pptx" | "odp" => {
            FileCategory::Doc
        }
        _ => FileCategory::Code,
    }
}

impl FileCategory {
    pub fn icon(self) -> IconName {
        match self {
            FileCategory::Sheet => IconName::FileSpreadsheet,
            FileCategory::Pdf => IconName::FileType,
            FileCategory::Doc => IconName::FileText,
            FileCategory::Code => IconName::FileCode,
        }
    }

    pub fn color(self, t: &ThemeTokens) -> TokenColor {
        match self {
            FileCategory::Sheet => t.file_sheet,
            FileCategory::Pdf => t.file_pdf,
            FileCategory::Doc => t.file_doc,
            FileCategory::Code => t.file_code,
        }
    }
}

/// 文本片段左侧类型图标：按 language 区分，默认 FileText。
pub fn language_icon(language: &str) -> IconName {
    match language {
        "bash" => IconName::Terminal,
        "sql" => IconName::Database,
        "json" => IconName::Braces,
        "yaml" | "toml" | "ini" => IconName::FileCode,
        _ => IconName::FileText,
    }
}

/// 右侧类型徽标：文件模板为大写扩展名；文本片段为大写语言（plain 不显示）。
pub fn type_badge(kind: &str, language: &str, file_ext: Option<&str>) -> Option<String> {
    if kind == "file" {
        return file_ext.filter(|e| !e.is_empty()).map(str::to_uppercase);
    }
    (language != "plain" && !language.is_empty()).then(|| language.to_uppercase())
}

/// 匹配高亮：查询词去首尾空白后，在文本中不区分大小写地找第一处出现，返回字节区间。
pub fn highlight_range(text: &str, query: &str) -> Option<Range<usize>> {
    let needle: Vec<char> = query.trim().chars().flat_map(char::to_lowercase).collect();
    if needle.is_empty() {
        return None;
    }
    for (start, _) in text.char_indices() {
        let mut matched = 0;
        for (i, ch) in text[start..].char_indices() {
            let lower: Vec<char> = ch.to_lowercase().collect();
            if needle.len() < matched + lower.len() || needle[matched..matched + lower.len()] != lower[..] {
                break;
            }
            matched += lower.len();
            if matched == needle.len() {
                return Some(start..start + i + ch.len_utf8());
            }
        }
    }
    None
}

/// 分组标题：有固定片段时分“固定片段 · N”“全部结果 · M”，否则“匹配片段结果 · M 条”。
pub fn group_headings(pinned: usize, ordinary: usize) -> (Option<String>, Option<String>) {
    let pinned_heading = (pinned > 0).then(|| format!("固定片段 · {pinned}"));
    let ordinary_heading = (ordinary > 0).then(|| {
        if pinned > 0 {
            format!("全部结果 · {ordinary}")
        } else {
            format!("匹配片段结果 · {ordinary} 条")
        }
    });
    (pinned_heading, ordinary_heading)
}

/// 底栏状态（FR-SCH-03）。
pub fn status_text(loading: bool, shown: usize, total: i64) -> String {
    if loading {
        "检索中…".into()
    } else {
        format!("展示 {shown} / 总数 {total}")
    }
}

/// 无结果状态文字（FR-SCH-04）。
pub fn empty_text(query: &str) -> &'static str {
    if query.is_empty() { "暂无片段数据" } else { "没有匹配的片段" }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlight_is_case_insensitive_first_match_in_bytes() {
        assert_eq!(highlight_range("nginx-reload", "NGX"), None);
        assert_eq!(highlight_range("nginx-reload", " Rel "), Some(6..9));
        assert_eq!(highlight_range("重载 Nginx 配置", "nginx"), Some(7..12));
        assert_eq!(highlight_range("周报模板", "模板"), Some(6..12));
        assert_eq!(highlight_range("abc", "   "), None);
        assert_eq!(highlight_range("aaa", "aa"), Some(0..2));
    }

    #[test]
    fn file_badges_and_categories() {
        assert_eq!(type_badge("file", "plain", Some("xlsx")).as_deref(), Some("XLSX"));
        assert_eq!(file_category(Some("xlsx")), FileCategory::Sheet);
        assert_eq!(file_category(Some("XLSX")).icon(), IconName::FileSpreadsheet);
        assert_eq!(file_category(Some("pdf")), FileCategory::Pdf);
        assert_eq!(file_category(Some("md")), FileCategory::Doc);
        assert_eq!(file_category(Some("sh")), FileCategory::Code);
        assert_eq!(file_category(None), FileCategory::Code);
    }

    #[test]
    fn language_badges_and_icons() {
        assert_eq!(type_badge("text", "bash", None).as_deref(), Some("BASH"));
        assert_eq!(type_badge("text", "plain", None), None);
        assert_eq!(language_icon("bash"), IconName::Terminal);
        assert_eq!(language_icon("sql"), IconName::Database);
        assert_eq!(language_icon("json"), IconName::Braces);
        assert_eq!(language_icon("ini"), IconName::FileCode);
        assert_eq!(language_icon("plain"), IconName::FileText);
    }

    #[test]
    fn headings_status_and_empty_state_match_tauri_copy() {
        assert_eq!(
            group_headings(1, 5),
            (Some("固定片段 · 1".into()), Some("全部结果 · 5".into()))
        );
        assert_eq!(group_headings(0, 3), (None, Some("匹配片段结果 · 3 条".into())));
        assert_eq!(group_headings(2, 0), (Some("固定片段 · 2".into()), None));
        assert_eq!(status_text(false, 6, 6), "展示 6 / 总数 6");
        assert_eq!(status_text(true, 6, 6), "检索中…");
        assert_eq!(empty_text(""), "暂无片段数据");
        assert_eq!(empty_text("zzz"), "没有匹配的片段");
    }
}
