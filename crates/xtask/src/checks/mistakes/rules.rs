use std::sync::LazyLock;

use regex::Regex;

use super::records;

pub struct Rule {
    pub applies: fn(&str) -> bool,
    pub comment: Option<&'static str>,
    pub recorded: Option<fn(&str, &str) -> bool>,
    pub find: fn(&str, bool) -> Option<String>,
    pub message: &'static str,
}

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("known-mistakes regex")
}

pub fn owned_shell(file: &str) -> bool {
    (file.ends_with(".sh") && !file.starts_with("vendor/")) || file.starts_with(".githooks/")
}

pub fn owned_rust(file: &str) -> bool {
    file.ends_with(".rs") && !file.starts_with("vendor/")
}

static TEST_NAME: LazyLock<Regex> = LazyLock::new(|| regex(r"(^|/|_)tests\.rs$"));
static TEST_DIR: LazyLock<Regex> = LazyLock::new(|| regex(r"(^|/)(tests|test_cases)/"));
static PURE_CORE_SRC: LazyLock<Regex> = LazyLock::new(|| regex(r"^crates/abb-[a-z-]+-core/src/"));

pub fn rust_test_file(file: &str) -> bool {
    TEST_NAME.is_match(file) || TEST_DIR.is_match(file)
}

pub fn owned_rust_source(file: &str) -> bool {
    owned_rust(file) && !rust_test_file(file)
}

const RULE_HOME: &str = "crates/xtask/src/checks/mistakes/";
const ENGINE_TIER_SOURCES: &[&str] = &["crates/abb-engine/src/", "crates/abb-media-pipeline/src/"];
const FORMAT_CLASSIFIER_HOMES: &[&str] = &[
    "crates/abb-media-pipeline/src/metadata/container.rs",
    "crates/abb-media-pipeline/src/audio/format.rs",
];

pub fn engine_tier_source(file: &str) -> bool {
    owned_rust_source(file)
        && ENGINE_TIER_SOURCES
            .iter()
            .any(|root| file.starts_with(root))
}

pub fn engine_dir(dir: &str, file: &str) -> bool {
    owned_rust_source(file)
        && ENGINE_TIER_SOURCES
            .iter()
            .any(|root| file.starts_with(&format!("{root}{dir}/")))
}

pub fn pure_core(file: &str) -> bool {
    owned_rust_source(file) && PURE_CORE_SRC.is_match(file)
}

fn session_state(file: &str) -> bool {
    engine_dir("session", file)
        && !file.ends_with("/runtime.rs")
        && !file.starts_with("crates/abb-engine/src/session/runtime/")
}

static QUOTED: LazyLock<Regex> = LazyLock::new(|| regex(r#""(?:[^"\\]|\\.)*""#));
static LINE_COMMENT: LazyLock<Regex> = LazyLock::new(|| regex(r"//.*$"));

pub fn code_only(line: &str) -> String {
    let unquoted = QUOTED.replace_all(line, "\"\"");
    LINE_COMMENT.replace(&unquoted, "").into_owned()
}

fn first(pattern: &Regex, text: &str) -> Option<String> {
    pattern.find(text).map(|m| m.as_str().to_owned())
}

fn compares(name: &str) -> String {
    format!(
        r"(?:==|!=)\s*{name}|{name}\s*(?:==|!=|=>|if\b|\|)|\b(?:contains|starts_with|ends_with)\(\s*{name}"
    )
}

const FORMAT_ONLY: &str = r#""(?:matroska|mov|mj2|3gp|3g2|adts|ipod)""#;
const EXTENSION_LIKE: &str = r#""(?:mp4|m4a|mp3|wav|flac|ogg|webm|aac)""#;

static PURE_IO: LazyLock<Regex> = LazyLock::new(|| regex(r"\b(?:std::(?:fs|net|process)|tokio)::"));
static PROVIDER: LazyLock<Regex> = LazyLock::new(|| regex(r"(?i)audible|indexer|prowlarr"));
static PROFILE_WRITE: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r#"(?:>>?|\btee(?:\s+-a)?)\s*"?(?:\$HOME|\$\{HOME\}|~)/\.(?:zshrc|zprofile|bashrc|bash_profile|profile)\b"#,
    )
});
static AUDIO_FILE: LazyLock<Regex> =
    LazyLock::new(|| regex(r"\bcrate::audio::(?:\{[^}]*)?\bAudioFile\b"));
static PROCESSING: LazyLock<Regex> = LazyLock::new(|| regex(r"\bcrate::processing\b"));
static REMOTE_SOURCE: LazyLock<Regex> = LazyLock::new(|| regex(r"\bcrate::remote_source\b"));
static FILE_MOVE: LazyLock<Regex> = LazyLock::new(|| regex(r"\bfs::(?:rename|copy|hard_link)\b"));
static FORMAT_ONLY_CMP: LazyLock<Regex> = LazyLock::new(|| regex(&compares(FORMAT_ONLY)));
static FORMAT_FIELD: LazyLock<Regex> =
    LazyLock::new(|| regex(r"\b(?:format_name|muxer_name|container_name|demuxer)\b"));
static EXTENSION_CMP: LazyLock<Regex> = LazyLock::new(|| regex(&compares(EXTENSION_LIKE)));
static FORMAT_MATCH: LazyLock<Regex> =
    LazyLock::new(|| regex(r"\bmatch\s+[^{]*\b(?:format_name|muxer_name)\(\)"));
static SESSION_IO: LazyLock<Regex> =
    LazyLock::new(|| regex(r"\b(?:std|tokio)::fs\b|\bFile::(?:open|create)\b"));
static GNU_ONLY: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        r"\b(sed|grep)\b[^|]*\\[?+|]",
        r"\bsed\b[^#|]*\s-i\b",
        r"\bgrep\b[^#|]*\s-[a-zA-Z]*P",
        r"\breadlink -f\b",
        r"\bdate\b[^#|]*\s-d\b",
        r"\bstat -c\b",
        r"\s-printf\b",
        r"\bdeclare -A\b",
        r"\b(mapfile|readarray)\b",
        r"\$\{\w+(,,|\^\^)\}",
    ]
    .into_iter()
    .map(regex)
    .collect()
});
static SILENCED: LazyLock<Regex> = LazyLock::new(|| regex(r"2>\s*/dev/null|\|\|\s*true\b"));
static CAPTURE_WITH_SILENCE: LazyLock<Regex> =
    LazyLock::new(|| regex(r"\$\((?:[^()]|\([^()]*\))*(2>\s*/dev/null|\|\|\s*true\b)"));
static PERMISSION_FAKE: LazyLock<Regex> =
    LazyLock::new(|| regex(r"\b(from_mode|set_mode)\(0o[0145][0-7]{2}\)|\bchattr\b"));
static TEST_ATTRIBUTE: LazyLock<Regex> =
    LazyLock::new(|| regex(r"^\s*(#\[test\]|#\[tokio::test|proptest!)"));
static VAGUE_JOIN: LazyLock<Regex> =
    LazyLock::new(|| regex(r#"reason\s*=\s*"(joined by (?:the|a) )"#));

fn format_comparison(line: &str) -> Option<String> {
    if let Some(found) = first(&FORMAT_ONLY_CMP, line) {
        return Some(found.trim().to_owned());
    }
    if FORMAT_FIELD.is_match(line) {
        if let Some(found) = first(&EXTENSION_CMP, line) {
            return Some(found.trim().to_owned());
        }
    }
    first(&FORMAT_MATCH, line).map(|found| found.trim().to_owned())
}

fn silenced_capture(line: &str, inside_capture: bool) -> Option<String> {
    if let Some(found) = CAPTURE_WITH_SILENCE.captures(line).and_then(|c| c.get(1)) {
        return Some(found.as_str().to_owned());
    }
    inside_capture.then(|| first(&SILENCED, line)).flatten()
}

pub static RULES: &[Rule] = &[
    Rule {
        applies: pure_core,
        comment: Some("//"),
        recorded: None,
        find: |line, _| first(&PURE_IO, &code_only(line)),
        message: "does I/O in a pure core. Fix: take the bytes, paths, or facts as input and let an engine-tier crate do the I/O.",
    },
    Rule {
        applies: |file| pure_core(file) && file.starts_with("crates/abb-remote-source-core/"),
        comment: Some("//"),
        recorded: None,
        find: |line, _| first(&PROVIDER, &code_only(line)),
        message: "names a provider in the provider-neutral core. Fix: put provider rules in abb-audible-core or the engine provider module.",
    },
    Rule {
        applies: owned_shell,
        comment: Some("#"),
        recorded: None,
        find: |line, _| first(&PROFILE_WRITE, line),
        message: "writes a shell profile; setup never edits profiles. Fix: print the line for the owner, or export it through `setup.sh --print-env`.",
    },
    Rule {
        applies: |file| engine_dir("metadata", file),
        comment: Some("//"),
        recorded: None,
        find: |line, _| first(&AUDIO_FILE, line),
        message: "reads the audio import model from metadata. Fix: pass the paths or tag facts metadata needs (`PassthroughSource`).",
    },
    Rule {
        applies: |file| engine_dir("audio", file),
        comment: Some("//"),
        recorded: None,
        find: |line, _| first(&PROCESSING, line),
        message: "reaches up into processing from the audio pipeline. Fix: import the leaf name from crate::execution, which processing only re-exports.",
    },
    Rule {
        applies: |file| engine_dir("work_runtime", file),
        comment: Some("//"),
        recorded: None,
        find: |line, _| first(&REMOTE_SOURCE, line),
        message: "reaches into remote_source from an owner that takes provider-neutral facts. Fix: receive the provider-neutral fact through its caller, so provider rules stay in remote_source.",
    },
    Rule {
        applies: |file| engine_dir("audio", file),
        comment: Some("//"),
        recorded: None,
        find: |line, _| first(&FILE_MOVE, &code_only(line)),
        message: "moves a file outside the output artifact boundary. Fix: stage locally and commit through crate::output_artifact, which publishes only complete content.",
    },
    Rule {
        applies: |file| engine_tier_source(file) && !FORMAT_CLASSIFIER_HOMES.contains(&file),
        comment: Some("//"),
        recorded: None,
        find: |line, _| format_comparison(line),
        message: "compares an FFmpeg format or muxer name. Fix: ask `Container` (metadata/container.rs) or `audio::format` (`is_mp4_family_format`, `is_matroska_format`, `muxer_for_path`) for the format fact.",
    },
    Rule {
        applies: session_state,
        comment: Some("//"),
        recorded: None,
        find: |line, _| first(&SESSION_IO, &code_only(line)),
        message: "does file I/O in a session state module. Fix: return a ticket (`ReadTicket`, `SavePlan`, `PlanTicket`) and let `runtime.rs` or `runtime/` perform the I/O.",
    },
    Rule {
        applies: owned_shell,
        comment: Some("#"),
        recorded: Some(|file, line| records::recorded(records::GNU_ALLOWANCES, file, line)),
        find: |line, _| GNU_ONLY.iter().find_map(|pattern| first(pattern, line)),
        message: "is GNU-only or needs bash 4; macOS runs BSD tools and bash 3.2. Fix: use sed -E, awk, or a portable form, or add `LineRecord { file, anchor, reason }` to GNU_ALLOWANCES in crates/xtask/src/checks/mistakes/records.rs with why it runs only on Linux.",
    },
    Rule {
        applies: owned_shell,
        comment: Some("#"),
        recorded: Some(|file, line| records::recorded(records::SILENCE_ALLOWANCES, file, line)),
        find: silenced_capture,
        message: "hides an error inside a command substitution, so a failure reads as empty output. Fix: let it fail, capture with 2>&1, or add `LineRecord { file, anchor, reason }` to SILENCE_ALLOWANCES in crates/xtask/src/checks/mistakes/records.rs with why the error does not matter.",
    },
    Rule {
        applies: |file| owned_rust(file) && !file.starts_with(RULE_HOME),
        comment: Some("//"),
        recorded: Some(|file, line| records::recorded(records::PERMISSION_FAKE_SITES, file, line)),
        find: |line, _| first(&PERMISSION_FAKE, line),
        message: "fakes an I/O failure with permission bits, which root ignores (cloud containers run as root). Fix: put a file where a directory is expected, or the reverse, or add `LineRecord { file, anchor, reason }` to PERMISSION_FAKE_SITES in crates/xtask/src/checks/mistakes/records.rs with why the test runs unprivileged.",
    },
    Rule {
        applies: owned_rust_source,
        comment: Some("//"),
        recorded: None,
        find: |line, _| TEST_ATTRIBUTE.captures(line).and_then(|c| c.get(1)).map(|m| m.as_str().to_owned()),
        message: "is a rust test outside a test file. Fix: move the test module to a sibling `<file>_tests.rs` (`#[cfg(test)] #[path = \"<file>_tests.rs\"] mod tests;`); tests live in files named `*tests.rs` and under `tests/` or `test_cases/`.",
    },
    Rule {
        applies: owned_rust,
        comment: None,
        recorded: None,
        find: |line, _| VAGUE_JOIN.captures(line).and_then(|c| c.get(1)).map(|m| m.as_str().to_owned()),
        message: "gives a vague join reason. Fix: name the function that joins the task, as `joined by <function>`.",
    },
];
