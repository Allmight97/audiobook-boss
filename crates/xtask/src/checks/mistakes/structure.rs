use std::{collections::BTreeSet, path::Path, sync::LazyLock};

use regex::Regex;
use syn::{
    visit::{self, Visit},
    Expr, ExprCall, Lit,
};

use crate::checks::regex;

use super::super::Finding;
use super::records::CARGO_EXACT_PIN_REASONS;
use super::rules::owned_rust_source;

static MOD_TESTS: LazyLock<Regex> = LazyLock::new(|| regex(r"^\s*mod tests;"));
static PATH_ATTR: LazyLock<Regex> = LazyLock::new(|| regex(r#"#\[path = "([^"]+)"\]"#));
static OUTPUT_ARTIFACT_REEXPORT: LazyLock<Regex> =
    LazyLock::new(|| regex(r"\bpub(?:\([^)]*\))?\s+use\s+crate::(?:\{[^;]*?\b)?output_artifact\b"));
static COMMENT_LINE: LazyLock<Regex> = LazyLock::new(|| regex(r"(?m)^\s*//.*$"));
static PUBLIC_ITEM: LazyLock<Regex> = LazyLock::new(|| {
    regex(r#"^\s*pub\s+(?:(?:const|unsafe|async|extern\s+"C")\s+)*(?:fn|type)\b|^\s*pub\s+\w+\s*:"#)
});
static FN_OR_TYPE: LazyLock<Regex> = LazyLock::new(|| regex(r"\b(?:fn|type)\b"));
static RAW_POINTER: LazyLock<Regex> = LazyLock::new(|| regex(r"\*\s*(?:const|mut)\b"));
static EXACT_PIN: LazyLock<Regex> = LazyLock::new(|| regex(r#""=\d"#));
static EXACT_CRATE: LazyLock<Regex> = LazyLock::new(|| regex(r"^\s*([A-Za-z0-9_-]+)\s*="));

pub fn test_module_findings(file: &str, lines: &[&str]) -> Vec<Finding> {
    if !owned_rust_source(file) {
        return Vec::new();
    }
    let path = Path::new(file);
    let base = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    let folder = path
        .parent()
        .and_then(Path::file_name)
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    let allowed = match (base, folder) {
        ("mod", _) => vec![format!("{folder}_tests.rs"), "tests.rs".to_owned()],
        (_, "bin") => vec![format!("{base}/tests.rs")],
        _ => vec![format!("{base}_tests.rs")],
    };
    let expected = &allowed[0];
    lines
        .iter()
        .enumerate()
        .filter(|(_, line)| MOD_TESTS.is_match(line))
        .filter_map(|(index, _)| {
            let declared = index
                .checked_sub(1)
                .and_then(|previous| PATH_ATTR.captures(lines[previous]))
                .and_then(|c| c.get(1))
                .map_or("tests.rs", |m| m.as_str());
            (!allowed.iter().any(|name| name == declared)).then(|| {
                Finding::new(file, index + 1, format!(
                    "`mod tests;` loads {declared}, not the sibling {expected}. Fix: `#[cfg(test)] #[path = \"{expected}\"] mod tests;`."
                ))
            })
        })
        .collect()
}

fn processing_source(file: &str) -> bool {
    file == "crates/abb-media-pipeline/src/processing.rs"
        || super::rules::engine_dir("processing", file)
}

pub fn processing_reexport_findings(file: &str, text: &str) -> Vec<Finding> {
    if !processing_source(file) {
        return Vec::new();
    }
    let code = COMMENT_LINE.replace_all(text, "");
    OUTPUT_ARTIFACT_REEXPORT
        .find_iter(&code)
        .map(|found| {
            let line = code[..found.start()].matches('\n').count() + 1;
            let shown = found.as_str().split_whitespace().collect::<Vec<_>>().join(" ");
            Finding::new(file, line, format!(
                "`{shown}` re-exports output artifact types from processing, which gives one type two import paths. Fix: callers import it from `crate::output_artifact`."
            ))
        })
        .collect()
}

fn signature(lines: &[&str], index: usize) -> String {
    let line = lines[index];
    let mut end = index;
    if line.trim_end().ends_with(':') {
        end = (index + 1).min(lines.len() - 1);
    } else if FN_OR_TYPE.is_match(line) {
        while end < lines.len() - 1 {
            let trimmed = lines[end].trim_end();
            if trimmed.ends_with('{') || trimmed.ends_with(';') {
                break;
            }
            end += 1;
        }
    }
    let joined = lines[index..=end].join(" ");
    joined.split('{').next().unwrap_or_default().to_owned()
}

pub fn ffmpeg_pointer_findings(file: &str, lines: &[&str]) -> Vec<Finding> {
    if !owned_rust_source(file) || !file.starts_with("crates/abb-ffmpeg/src/") {
        return Vec::new();
    }
    (0..lines.len())
        .filter(|index| PUBLIC_ITEM.is_match(lines[*index]))
        .filter(|index| RAW_POINTER.is_match(&signature(lines, *index)))
        .map(|index| {
            Finding::new(file, index + 1, "puts a raw pointer in the public abb-ffmpeg surface, so the engine would hold an FFmpeg lifetime. Fix: take and return owned values or a borrowing wrapper; keep pointers `pub(crate)`.")
        })
        .collect()
}

fn exact_crate(line: &str) -> Option<&str> {
    if !EXACT_PIN.is_match(line) || line.trim_start().starts_with('#') {
        return None;
    }
    EXACT_CRATE.captures(line)?.get(1).map(|m| m.as_str())
}

pub fn cargo_pin_findings(file: &str, text: &str) -> Vec<Finding> {
    let is_manifest = Path::new(file)
        .file_name()
        .is_some_and(|name| name == "Cargo.toml");
    if !is_manifest || file.starts_with("vendor/") {
        return Vec::new();
    }
    let mut findings = Vec::new();
    let mut pinned = BTreeSet::new();
    for (index, line) in text.split('\n').enumerate() {
        let Some(name) = exact_crate(line) else {
            continue;
        };
        pinned.insert(name);
        if !CARGO_EXACT_PIN_REASONS.iter().any(|(pin, _)| *pin == name) {
            findings.push(Finding::new(file, index + 1, format!(
                "`{}` is an exact pin without a recorded reason. Fix: add `(\"<crate>\", \"<why>; unpin when <trigger>\")` to CARGO_EXACT_PIN_REASONS in crates/xtask/src/checks/mistakes/records.rs.",
                line.trim()
            )));
        }
    }
    if file == "Cargo.toml" {
        for (name, reason) in CARGO_EXACT_PIN_REASONS {
            if !pinned.contains(name) {
                findings.push(Finding::new(file, 1, format!(
                    "`{name}` is recorded in CARGO_EXACT_PIN_REASONS but is not an exact pin. Fix: delete that record when the pin is gone ({reason})."
                )));
            }
        }
    }
    findings
}

fn is_int_literal(expr: &Expr) -> bool {
    matches!(
        expr,
        Expr::Lit(syn::ExprLit {
            lit: Lit::Int(_),
            ..
        })
    )
}

fn call_name(expr: &Expr) -> Option<String> {
    let Expr::Path(path) = expr else {
        return None;
    };
    path.path
        .segments
        .last()
        .map(|segment| segment.ident.to_string())
}

struct RawColorVisitor<'a> {
    file: &'a str,
    findings: Vec<Finding>,
}

impl<'ast> Visit<'ast> for RawColorVisitor<'_> {
    fn visit_expr_call(&mut self, call: &'ast ExprCall) {
        if let Some(name) = call_name(&call.func) {
            let bad = match name.as_str() {
                "rgb" | "rgba" | "hsla" | "black" | "white" | "RgbaHex" => true,
                "color" | "alpha_color" => call.args.first().is_some_and(is_int_literal),
                _ => false,
            };
            if bad {
                self.findings.push(Finding::new(
                    self.file,
                    1,
                    format!(
                        "`{name}(...)` constructs a raw color outside crates/abb-app/src/theme.rs. Fix: add a semantic token on `Theme` in crates/abb-app/src/theme.rs and convert it via `color(...)` or `alpha_color(...)`."
                    ),
                ));
            }
        }
        visit::visit_expr_call(self, call);
    }
}

pub fn raw_color_findings(file: &str, text: &str) -> Vec<Finding> {
    if !owned_rust_source(file)
        || !file.starts_with("crates/abb-app/src/")
        || file == "crates/abb-app/src/theme.rs"
    {
        return Vec::new();
    }
    let Ok(ast) = syn::parse_file(text) else {
        return Vec::new();
    };
    let mut visitor = RawColorVisitor {
        file,
        findings: Vec::new(),
    };
    visitor.visit_file(&ast);
    visitor.findings
}
