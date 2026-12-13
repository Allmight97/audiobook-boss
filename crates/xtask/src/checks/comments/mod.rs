mod license;
mod scan;
mod shell;

#[cfg(test)]
#[path = "comments_tests.rs"]
mod tests;

use std::sync::LazyLock;

use regex::Regex;

use super::Finding;
use scan::Span;

pub const ALLOWLIST: &[(&str, &str)] = &[
    ("license", "A required license header stays in the file it names: the copyright, SPDX or permission notice, and a port provenance sentence. A narration sentence in that block does not."),
    ("safety", "Clippy requires `// SAFETY:` with a reason on unsafe (workspace lint undocumented_unsafe_blocks); the comment ends with the sentence it starts."),
    ("rustdoc-test", "A fenced rustdoc example in a crate `cargo xtask verify` runs with `cargo test --doc` is a test, not an explanation; a `text` or `ignore` fence, or one in another crate, runs nothing."),
    ("safety-doc", "A `/// # Safety` section on an `unsafe fn` states the caller contract; clippy missing_safety_doc skips non-public functions, and no other check can hold the contract."),
    ("shellcheck", "`# shellcheck shell=bash` selects the shell, and `# shellcheck disable=SC<id>` stays only when that id is in ALLOWED_SUPPRESSIONS."),
];

pub const ALLOWED_SUPPRESSIONS: &[(&str, &str)] = &[];

pub const DOCTESTED_CRATES: &[&str] = &["abb-engine"];

const SKIP_PREFIX: &[&str] = &[
    "vendor/",
    "crates/abb-engine/src/app_settings/saved_settings/",
    "scripts/fixtures/",
];

const PLAIN: &str = "is a comment, and a comment does not hold a constraint. Fix: delete it. If it names a constraint, encode that constraint in the API, a type, a lint rule, or a test, and put the fix in the failure text. Root cause: prose in code goes stale and gets copied as an excuse.";
const BARE: &str = "is a directive with no reason. Fix: add the reason its form requires (text after `// SAFETY:`, `# shellcheck disable=SC<id> # why`), or delete it and satisfy the check. Root cause: a suppression without a reason hides the constraint.";
const UNLISTED: &str = "Fix: satisfy the rule, or add it to ALLOWED_SUPPRESSIONS in crates/xtask/src/checks/comments/mod.rs with a reason, and only if the rule is style-only or faulty. Root cause: a suppression of a correctness rule hides a bug the rule would catch.";

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("comment policy regex")
}

static SAFETY: LazyLock<Regex> =
    LazyLock::new(|| regex(r"(?:^|\s)//\s*SAFETY:\s+\S|/\*\s*SAFETY:\s+\S"));
static SENTENCE_END: LazyLock<Regex> = LazyLock::new(|| regex(r#"[.!?][)"'`]*$"#));
static LINK_END: LazyLock<Regex> = LazyLock::new(|| regex(r"https?://\S+$"));
static BODY_OPEN: LazyLock<Regex> = LazyLock::new(|| regex(r"^\s*(?://[/!]?|/\*[*!]?|#)"));
static BODY_CLOSE: LazyLock<Regex> = LazyLock::new(|| regex(r"\*/\s*$"));
static SHELLCHECK: LazyLock<Regex> = LazyLock::new(|| regex(r"#\s*shellcheck\b"));
static SHELL_SELECTOR: LazyLock<Regex> =
    LazyLock::new(|| regex(r"#\s*shellcheck\s+shell=bash\s*$"));
static SHELL_DISABLE: LazyLock<Regex> =
    LazyLock::new(|| regex(r"#\s*shellcheck\s+disable=([A-Za-z0-9,]+)"));
static SHELL_REASON: LazyLock<Regex> =
    LazyLock::new(|| regex(r"#\s*shellcheck\s+disable=\S+\s+#\s+\S"));
static FENCE_ATTRIBUTE: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"^(?:rust|compile_fail|should_panic|no_run|test_harness|standalone_crate|edition\d{4}|E\d{4})$",
    )
});
static UNSAFE_FN: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r#"^(?:\s*#\[[^\n]*\]\s*)*\s*(?:pub(?:\([^)]*\))?\s+)?(?:const\s+)?(?:async\s+)?unsafe\s+(?:extern\s+"[^"]*"\s+)?fn\b"#,
    )
});

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Keep(&'static str),
    Plain,
    Bare,
    Unlisted(Vec<String>),
}

#[derive(Debug)]
pub struct Decision {
    pub line: usize,
    pub text: String,
    pub verdict: Verdict,
}

type Claims = Vec<Option<&'static str>>;

fn shell_file(file: &str) -> bool {
    file.ends_with(".sh") || file.starts_with(".githooks/")
}

pub fn is_policy_file(file: &str) -> bool {
    let scanned = [".rs", ".toml", ".yml", ".yaml"]
        .iter()
        .any(|ext| file.ends_with(ext))
        || shell_file(file);
    scanned && !SKIP_PREFIX.iter().any(|prefix| file.starts_with(prefix))
}

fn extract(file: &str, source: &str) -> Vec<Span> {
    if shell_file(file) {
        scan::extract_shell(source)
    } else if file.ends_with(".toml") {
        scan::extract_toml(source)
    } else if file.ends_with(".yml") || file.ends_with(".yaml") {
        scan::extract_yaml(source)
    } else {
        scan::extract_rust(source)
    }
}

fn classify(text: &str) -> Verdict {
    if !SHELLCHECK.is_match(text) {
        return Verdict::Plain;
    }
    if SHELL_SELECTOR.is_match(text) {
        return Verdict::Keep("shellcheck");
    }
    let Some(rules) = SHELL_DISABLE.captures(text).and_then(|c| c.get(1)) else {
        return Verdict::Bare;
    };
    let missing: Vec<String> = rules
        .as_str()
        .split(',')
        .map(str::trim)
        .filter(|rule| !rule.is_empty())
        .filter(|rule| !ALLOWED_SUPPRESSIONS.iter().any(|(id, _)| id == rule))
        .map(str::to_owned)
        .collect();
    if !missing.is_empty() {
        return Verdict::Unlisted(missing);
    }
    if SHELL_REASON.is_match(text) {
        Verdict::Keep("shellcheck")
    } else {
        Verdict::Bare
    }
}

fn is_plain(text: &str) -> bool {
    matches!(classify(text), Verdict::Plain | Verdict::Unlisted(_))
}

pub fn comment_body(text: &str) -> String {
    let open = BODY_OPEN.replace(text, "");
    BODY_CLOSE.replace(&open, "").trim().to_owned()
}

pub fn ends_sentence(span: &Span) -> bool {
    let body = comment_body(&span.text);
    SENTENCE_END.is_match(&body) || LINK_END.is_match(&body)
}

fn adjacent(source: &str, previous: &Span, next: &Span) -> bool {
    source.get(previous.end..next.start).is_some_and(|between| {
        between
            .strip_prefix('\n')
            .is_some_and(|rest| rest.bytes().all(|b| b == b' ' || b == b'\t'))
    })
}

fn group_spans<'a>(
    source: &str,
    spans: &[&'a Span],
    take: impl Fn(&Span) -> bool,
) -> Vec<Vec<&'a Span>> {
    let mut groups = Vec::new();
    let mut current: Vec<&Span> = Vec::new();
    for span in spans {
        let joins = current
            .last()
            .is_none_or(|last| adjacent(source, last, span));
        if !take(span) || !joins {
            if !current.is_empty() {
                groups.push(std::mem::take(&mut current));
            }
            if take(span) {
                current.push(span);
            }
            continue;
        }
        current.push(span);
    }
    if !current.is_empty() {
        groups.push(current);
    }
    groups
}

fn claim_sentence(group: &[&Span], claims: &mut Claims, at: usize, id: &'static str) {
    claims[at] = Some(id);
    let mut index = at;
    while index + 1 < group.len() && claims[index + 1].is_none() && is_plain(&group[index + 1].text)
    {
        if ends_sentence(group[index]) {
            break;
        }
        claims[index + 1] = Some(id);
        index += 1;
    }
}

fn claim_anchors(group: &[&Span], mut claims: Claims) -> Claims {
    for at in 0..group.len() {
        if claims[at].is_none() && !group[at].doc && SAFETY.is_match(&group[at].text) {
            claim_sentence(group, &mut claims, at, "safety");
        }
    }
    claims
}

fn runs_doctests(file: &str) -> bool {
    DOCTESTED_CRATES.iter().any(|name| {
        file.starts_with(&format!("crates/{name}/src/"))
            && !file.starts_with(&format!("crates/{name}/src/bin/"))
    })
}

fn fence_runs(info: &str) -> bool {
    info.split(|c: char| c.is_whitespace() || c == ',')
        .filter(|attribute| !attribute.is_empty())
        .all(|attribute| FENCE_ATTRIBUTE.is_match(attribute))
}

fn fence_claims(file: &str, group: &[&Span]) -> Claims {
    let runs = runs_doctests(file);
    let mut fence: Option<bool> = None;
    group
        .iter()
        .map(|span| {
            let body = comment_body(&span.text);
            let Some(info) = body.strip_prefix("```") else {
                return (fence == Some(true)).then_some("rustdoc-test");
            };
            let kept = fence.unwrap_or_else(|| runs && fence_runs(info));
            fence = if fence.is_none() { Some(kept) } else { None };
            kept.then_some("rustdoc-test")
        })
        .collect()
}

fn safety_doc_claims(source: &str, group: &[&Span], claims: Claims) -> Claims {
    let after = group
        .last()
        .map_or("", |last| source.get(last.end..).unwrap_or_default());
    if !UNSAFE_FN.is_match(after) {
        return claims;
    }
    let mut open = false;
    group
        .iter()
        .zip(claims)
        .map(|(span, claim)| {
            let body = comment_body(&span.text);
            open = body == "# Safety" || (open && !body.is_empty());
            if open {
                Some("safety-doc")
            } else {
                claim
            }
        })
        .collect()
}

fn mark_group(group: &[&Span], claims: &Claims, rest: &dyn Fn(&Span) -> Verdict) -> Vec<Decision> {
    if license::is_license_block(group) {
        return license::decisions(group, rest);
    }
    group
        .iter()
        .zip(claims)
        .map(|(span, claim)| decide(span, claim.map_or_else(|| rest(span), Verdict::Keep)))
        .collect()
}

pub fn decide(span: &Span, verdict: Verdict) -> Decision {
    Decision {
        line: span.line,
        text: span.text.clone(),
        verdict,
    }
}

pub fn decisions(file: &str, source: &str) -> Vec<Decision> {
    if !is_policy_file(file) {
        return Vec::new();
    }
    let spans = extract(file, source);
    let all: Vec<&Span> = spans.iter().collect();
    let mut marked = Vec::new();
    for group in group_spans(source, &all, |span| span.doc) {
        let claims = safety_doc_claims(source, &group, fence_claims(file, &group));
        let claims = claim_anchors(&group, claims);
        marked.extend(mark_group(&group, &claims, &|_| Verdict::Plain));
    }
    let plain: Vec<&Span> = spans.iter().filter(|span| !span.doc).collect();
    for group in group_spans(source, &plain, |_| true) {
        let claims = claim_anchors(&group, vec![None; group.len()]);
        marked.extend(mark_group(&group, &claims, &|span| classify(&span.text)));
    }
    marked.sort_by_key(|decision| decision.line);
    marked
}

fn message(decision: &Decision) -> Option<String> {
    let shown: String = decision
        .text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(80)
        .collect();
    match &decision.verdict {
        Verdict::Keep(_) => None,
        Verdict::Plain => {
            let shapes: Vec<&str> = ALLOWLIST.iter().map(|(id, _)| *id).collect();
            Some(format!(
                "`{shown}` {PLAIN} A comment may stay only in an ALLOWLIST shape ({}) in crates/xtask/src/checks/comments/mod.rs.",
                shapes.join(", ")
            ))
        }
        Verdict::Bare => Some(format!("`{shown}` {BARE}")),
        Verdict::Unlisted(rules) => {
            let names: Vec<String> = rules.iter().map(|rule| format!("`{rule}`")).collect();
            Some(format!(
                "`{shown}` suppresses {}. {UNLISTED}",
                names.join(", ")
            ))
        }
    }
}

pub fn findings(file: &str, source: &str) -> Vec<Finding> {
    decisions(file, source)
        .iter()
        .filter_map(|decision| {
            message(decision).map(|message| Finding::new(file, decision.line, message))
        })
        .collect()
}
