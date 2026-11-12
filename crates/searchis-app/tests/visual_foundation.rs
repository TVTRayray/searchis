//! `visual-foundation` Delta 的机械检查（契约 32 成功标准最后一项）。
//!
//! 1. 等价于 `grep -rnE "Blurred|background_effect|blur|glass|Figtree|HeaderBar" crates/searchis-app/src`
//!    无任何结果（含注释）。
//! 2. 颜色只经主题 token：除 `theme/tokens.rs` 外，源码不出现颜色字面量构造。

use std::path::{Path, PathBuf};

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

fn app_sources() -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    sources(&root, &mut files);
    assert!(files.len() > 5, "src not found");
    files
        .into_iter()
        .map(|p| {
            let rel = p.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
            (rel, std::fs::read_to_string(&p).unwrap())
        })
        .collect()
}

#[test]
fn no_glass_blur_figtree_or_headerbar() {
    const FORBIDDEN: [&str; 6] = ["Blurred", "background_effect", "blur", "glass", "Figtree", "HeaderBar"];
    let mut hits = Vec::new();
    for (file, text) in app_sources() {
        for (n, line) in text.lines().enumerate() {
            if FORBIDDEN.iter().any(|w| line.contains(w)) {
                hits.push(format!("{file}:{}: {}", n + 1, line.trim()));
            }
        }
    }
    assert!(hits.is_empty(), "visual-foundation grep hits:\n{}", hits.join("\n"));
}

/// 颜色字面量构造：`rgb(` / `rgba(` / `hsla(` 自由函数（`.hsla()` 取 token 不算）、`Rgba {` / `Hsla {`
/// 结构体字面量与 `0xRRGGBB`。
fn color_literal(line: &str) -> bool {
    let free_call = |name: &str| {
        line.match_indices(name).any(|(i, _)| {
            let before = line[..i].chars().next_back();
            !matches!(before, Some(c) if c == '.' || c == '_' || c.is_alphanumeric())
        })
    };
    let hex = line.match_indices("0x").any(|(i, _)| {
        let digits = line[i + 2..].chars().take_while(|c| c.is_ascii_hexdigit() || *c == '_').filter(|c| *c != '_').count();
        digits == 6 || digits == 8
    });
    free_call("rgb(") || free_call("rgba(") || free_call("hsla(") || line.contains("Rgba {") || line.contains("Hsla {") || hex
}

#[test]
fn colors_only_come_from_theme_tokens() {
    let mut hits = Vec::new();
    for (file, text) in app_sources() {
        if file == "theme/tokens.rs" {
            continue;
        }
        for (n, line) in text.lines().enumerate() {
            if color_literal(line) {
                hits.push(format!("{file}:{}: {}", n + 1, line.trim()));
            }
        }
    }
    assert!(hits.is_empty(), "hard-coded colors outside theme/tokens.rs:\n{}", hits.join("\n"));
}

#[test]
fn color_literal_detector() {
    assert!(color_literal("let c = rgb(0x112233);"));
    assert!(color_literal("    hsla(0.1, 0.2, 0.3, 1.0)"));
    assert!(color_literal("Rgba { r: 1.0, g: 0.0, b: 0.0, a: 1.0 }"));
    assert!(color_literal("const X: u32 = 0xFF8800;"));
    assert!(!color_literal(".bg(t.canvas.hsla())"));
    assert!(!color_literal("let mask = 0xff;"));
}
