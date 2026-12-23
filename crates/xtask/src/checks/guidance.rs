use std::{collections::HashSet, fs, path::Path, sync::LazyLock};

use regex::Regex;

use crate::checks::regex;

use super::{git, report, Finding};
use crate::Result;

static GUIDANCE_FILE: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"(^|/)(AGENTS|REVIEW)\.md$|^README\.md$|^docs/.*\.md$|^vendor/[^/]+/ABB-PROVENANCE\.md$|^\.agents/skills/[a-z0-9]+(?:-[a-z0-9]+)*/[A-Z][A-Z0-9-]*\.md$",
    )
});
static MARKDOWN_HOMES: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"^(?:vendor|docs/specs)/|^(AGENTS|REVIEW|README|CHANGELOG)\.md$|^docs/(DECISIONS|claude-on-github)\.md$|^\.agents/skills/[a-z0-9]+(?:-[a-z0-9]+)*/[A-Z][A-Z0-9-]*\.md$",
    )
});
static SECOND_GUIDE: LazyLock<Regex> = LazyLock::new(|| regex(r"/AGENTS\.md$|(^|/)CLAUDE\.md$"));
static GPUI_BASE_LOCKED: LazyLock<Regex> = LazyLock::new(|| {
    regex(r#"(?m)^name = "gpui-base"\nversion = "([^"]+)"\nsource = "registry\+"#)
});
static GPUI_KIT_URL_REF: LazyLock<Regex> =
    LazyLock::new(|| regex(r"https://github\.com/longbridge/gpui-kit/(?:tree|blob)/([^/\s)]+)"));
static COMMAND_COPY: LazyLock<Regex> =
    LazyLock::new(|| regex(r"\bcargo (test|clippy|fmt|run|build|check|audit|deny)\b|--features\b"));
static CI_TRIGGERS: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"\bready_for_review\b|\bauto_merge_enabled\b|\bconverted_to_draft\b|\bmerge_group\b|\bcancel-in-progress\b",
    )
});
static CODE_SPAN: LazyLock<Regex> = LazyLock::new(|| regex(r"`([^`]+)`"));
static SCRIPT: LazyLock<Regex> =
    LazyLock::new(|| regex(r"(?:^|[\s(])(?:\./)?(scripts/[\w./-]+\.(?:sh|rs|ts|mjs))\b"));
static LOCAL_LINK: LazyLock<Regex> = LazyLock::new(|| regex(r"\]\(([^\s:#?)]+)(?:[?#][^)]*)?\)"));
static NOT_PATH: LazyLock<Regex> = LazyLock::new(|| regex(r"[\s*<>{}$~]|^[a-z]+://|^@|^-"));
static EXTENSION: LazyLock<Regex> = LazyLock::new(|| regex(r"(?i)\.[a-z0-9]+$"));
static LINE_SUFFIX: LazyLock<Regex> = LazyLock::new(|| regex(r":\d+(-\d+)?$"));

pub struct Context<'a> {
    pub top_level: HashSet<String>,
    pub exists: &'a dyn Fn(&str) -> bool,
}

const AGENT_GUIDE_WORDS: usize = 1000;

pub fn agent_guide_size_finding(text: &str) -> Option<Finding> {
    let words = text.split_whitespace().count();
    (words > AGENT_GUIDE_WORDS).then(|| {
        Finding::new("AGENTS.md", 1, format!("has {words} words; the limit is {AGENT_GUIDE_WORDS}, because every session reads all of it. Fix: delete lines that the code, a test or one command already shows."))
    })
}

pub fn markdown_home_findings(tracked: &[String]) -> Vec<Finding> {
    tracked
        .iter()
        .filter(|file| {
            SECOND_GUIDE.is_match(file)
                || (file.ends_with(".md") && !MARKDOWN_HOMES.is_match(file))
        })
        .map(|file| {
            if SECOND_GUIDE.is_match(file) {
                return Finding::new(file, 1, "is a second agent guide. Fix: delete it. Put an owner decision or an outside fact in the root AGENTS.md, and leave out what the code or a test shows. Root cause: guides beside the code go stale unread.");
            }
            Finding::new(file, 1, "is a Markdown file outside the allowlist. Fix: put an owner-requested plan in `docs/specs/<task>.md` and delete it when the work lands, or add the path to MARKDOWN_HOMES in crates/xtask/src/checks/guidance.rs only when a tool reads that file. Root cause: an unrequested document becomes a second copy of a rule a check should own.")
        })
        .collect()
}

fn looks_like_repo_path(span: &str) -> bool {
    span.contains('/')
        && !NOT_PATH.is_match(span)
        && !span.starts_with('/')
        && (EXTENSION.is_match(span) || span.ends_with('/'))
}

pub fn normalize(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|last| *last != "..") => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    parts.join("/")
}

fn path_finding(file: &str, span: &str, context: &Context<'_>) -> Option<String> {
    let target = LINE_SUFFIX.replace(span, "");
    let target = target.trim_end_matches('/');
    let dir = Path::new(file)
        .parent()
        .and_then(Path::to_str)
        .unwrap_or_default();
    let from_file = normalize(&format!("{dir}/{target}"));
    let exists_at = |path: &str| !path.starts_with("..") && (context.exists)(path);
    let top = target.split('/').next().unwrap_or_default();
    if !context.top_level.contains(top) && !exists_at(&from_file) {
        return None;
    }
    if (context.exists)(target) || exists_at(&from_file) {
        return None;
    }
    Some(format!(
        "`{span}` names a path that does not exist. Fix: point at the real file, or drop the path."
    ))
}

fn missing_references(file: &str, line: &str, context: &Context<'_>) -> Vec<String> {
    let dir = file.rsplit_once('/').map_or("", |(dir, _)| dir);
    LOCAL_LINK
        .captures_iter(line)
        .filter_map(|link| {
            let target = &link[1];
            let path = normalize(&format!("{dir}/{target}"));
            (path.starts_with("../") || !(context.exists)(&path)).then(|| {
                format!("Broken local link to `{target}`. Fix the path relative to {file}.")
            })
        })
        .collect()
}

fn line_findings(file: &str, line: &str, in_fence: bool, context: &Context<'_>) -> Vec<String> {
    let spans: Vec<&str> = if in_fence {
        vec![line]
    } else {
        CODE_SPAN
            .captures_iter(line)
            .filter_map(|c| c.get(1))
            .map(|m| m.as_str())
            .collect()
    };
    let mut messages = if in_fence {
        Vec::new()
    } else {
        missing_references(file, line, context)
    };
    for span in spans {
        if COMMAND_COPY.is_match(span) {
            messages.push(format!(
                "`{}` copies a command that an owner runs. Fix: name the lane (`cargo xtask verify <lane>`) or the owner (`cargo xtask`, `bash scripts/setup.sh`, `bash scripts/abb-dev.sh`), not its flags.",
                span.trim()
            ));
        }
        if in_fence || span.contains(char::is_whitespace) {
            for script in SCRIPT.captures_iter(span) {
                if !(context.exists)(&script[1]) {
                    messages.push(format!(
                        "Missing script `{}`. Use the current command or remove the example.",
                        &script[1]
                    ));
                }
            }
        } else if looks_like_repo_path(span) {
            messages.extend(path_finding(file, span, context));
        }
    }
    if CI_TRIGGERS.is_match(line) {
        messages.push(
            "Restates a fact owned by `.github/workflows/`. Fix: point at that workflow instead."
                .to_owned(),
        );
    }
    messages
}

pub fn check_guidance(file: &str, text: &str, context: &Context<'_>) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut in_fence = false;
    for (index, line) in text.split('\n').enumerate() {
        if line.trim_start().starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        for message in line_findings(file, line, in_fence, context) {
            findings.push(Finding::new(file, index + 1, message));
        }
    }
    findings
}

pub fn gpui_base_tag(cargo_lock: &str) -> Option<String> {
    let cap = GPUI_BASE_LOCKED.captures(cargo_lock)?;
    Some(format!("v{}", &cap[1]))
}

pub fn gpui_kit_ref_findings(file: &str, text: &str, expected_tag: &str) -> Vec<Finding> {
    let mut findings = Vec::new();
    for (index, line) in text.split('\n').enumerate() {
        for cap in GPUI_KIT_URL_REF.captures_iter(line) {
            let found = &cap[1];
            if found != expected_tag {
                findings.push(Finding::new(
                    file,
                    index + 1,
                    format!(
                        "links longbridge/gpui-kit at `{found}`, but Cargo.lock resolves gpui-base release `{expected_tag}`. Fix: re-read the adapted upstream sections at `{expected_tag}` and update the link."
                    ),
                ));
            }
        }
    }
    findings
}

pub fn run(root: &Path) -> Result<()> {
    let tracked = git::tracked(root)?;
    let exists = |path: &str| root.join(path).exists();
    let cargo_lock = fs::read_to_string(root.join("Cargo.lock"))
        .map_err(|error| format!("cannot read Cargo.lock: {error}"))?;
    let gpui_base_tag = gpui_base_tag(&cargo_lock);
    let context = Context {
        top_level: tracked
            .iter()
            .filter_map(|file| file.split('/').next())
            .map(str::to_owned)
            .collect(),
        exists: &exists,
    };
    let mut findings = markdown_home_findings(&tracked);
    if gpui_base_tag.is_none() {
        findings.push(Finding::new(
            "Cargo.lock",
            1,
            "resolves no crates.io release of gpui-base, so the gpui-kit link check cannot run. Fix: depend on a published gpui-base release.".to_owned(),
        ));
    }
    for file in tracked.iter().filter(|file| GUIDANCE_FILE.is_match(file)) {
        let text = fs::read_to_string(root.join(file))
            .map_err(|error| format!("cannot read guidance {file}: {error}"))?;
        findings.extend(check_guidance(file, &text, &context));
        if file == "AGENTS.md" {
            findings.extend(agent_guide_size_finding(&text));
        }
        if let Some(tag) = gpui_base_tag.as_deref() {
            findings.extend(gpui_kit_ref_findings(file, &text, tag));
        }
    }
    report("guidance", &findings)
}
