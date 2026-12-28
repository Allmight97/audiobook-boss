use std::{path::Path, process::Command};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const SHARED: &[&str] = &[
    "scripts/setup.sh",
    "crates/xtask/src/verify.rs",
    "crates/xtask/src/plan.rs",
    "crates/xtask/src/plan_core.rs",
    "Cargo.toml",
    "Cargo.lock",
    ".cargo/config.toml",
    "rust-toolchain.toml",
];
const RUST: &[&str] = &[
    "clippy.toml",
    "vendor/**",
    "crates/*/Cargo.toml",
    "!crates/xtask/**",
    "!crates/**/*.md",
];
const PRODUCT: &[&str] = &["crates/**", "!crates/xtask/**", "!crates/**/*.md"];
pub const NO_LANE_RULES: &[(&str, &str)] = &[
    ("CHANGELOG.md", "release history, written by hand"),
    ("LICENSE", "legal text"),
    (".gitignore", "read by git only"),
    (".cbmignore", "editor settings"),
    (".git-blame-ignore-revs", "git blame settings"),
    (".vscode/**", "editor recommendations"),
    (".github/FUNDING.yml", "GitHub sponsor button"),
    (".github/dependabot.yml", "Dependabot configuration"),
    ("site/**", "deployed by pages.yml"),
    ("blood/**", "Blood port experiment, tested by blood test"),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lane {
    Core,
    Engine,
    Media,
    Host,
    Apple,
    Tooling,
    SupplyChain,
}

use Lane::{Apple, Core, Engine, Host, Media, SupplyChain, Tooling};
pub const LANES: &[Lane] = &[Core, Engine, Media, Host, Apple, Tooling, SupplyChain];

impl Lane {
    pub fn name(self) -> &'static str {
        match self {
            Core => "core",
            Engine => "engine",
            Media => "media",
            Host => "host",
            Apple => "apple",
            Tooling => "tooling",
            SupplyChain => "supply-chain",
        }
    }

    fn rules(self) -> &'static [&'static str] {
        match self {
            Core => &[
                "crates/*/src/**",
                "crates/abb-*-core/**",
                "!crates/xtask/**",
                "!crates/**/*.md",
            ],
            Engine | Media | Host => PRODUCT,
            Apple => &[
                "crates/abb-media-pipeline/**",
                "crates/abb-ffmpeg/**",
                "crates/abb-media-core/**",
                "crates/abb-metadata-core/**",
                "crates/abb-output-artifact-core/**",
                "crates/abb-test-fixtures/**",
                "!crates/**/*.md",
            ],
            SupplyChain => &["crates/*/Cargo.toml", "deny.toml"],
            Tooling => &[
                "crates/**",
                "clippy.toml",
                ".github/workflows/**",
                ".github/actionlint.yaml",
                ".github/zizmor.yml",
                ".gitattributes",
                "scripts/*.sh",
                ".githooks/**",
                ".claude/**",
                ".cursor/**",
                "**/*.md",
                "!CHANGELOG.md",
                "!site/**",
                "vendor/ffmpeg-sys-next/build.rs",
            ],
        }
    }

    pub fn matched(self, file: &str) -> Option<&'static str> {
        let extra: &[&str] = match self {
            Core => &[
                "crates/xtask/src/complexity/**",
                "crates/xtask/src/checks/tiers.rs",
                "!crates/**/*.md",
            ],
            Engine => &["crates/xtask/src/ffmpeg/**", "!crates/**/*.md"],
            Media => &["crates/xtask/src/golden_path/**", "!crates/**/*.md"],
            Apple | Host | Tooling | SupplyChain => &[],
        };
        match_rules(SHARED, file)
            .or_else(|| match_rules(extra, file))
            .or_else(|| match_rules(self.rules(), file))
            .or_else(|| {
                if matches!(self, Tooling | SupplyChain) {
                    None
                } else {
                    match_rules(RUST, file)
                }
            })
    }
}

pub fn match_rules(rules: &'static [&'static str], file: &str) -> Option<&'static str> {
    let mut found = None;
    for &rule in rules {
        if let Some(ignore) = rule.strip_prefix('!') {
            if glob(ignore, file) {
                return None;
            }
        } else if found.is_none() && glob(rule, file) {
            found = Some(rule);
        }
    }
    found
}

pub fn glob(pattern: &str, file: &str) -> bool {
    if pattern == "**" {
        return true;
    }
    if let Some(rest) = pattern.strip_prefix("**/") {
        return glob(rest, file)
            || file
                .split_once('/')
                .is_some_and(|(_, tail)| glob(pattern, tail));
    }
    let (p, next) = pattern.split_once('/').unwrap_or((pattern, ""));
    let (part, tail) = file.split_once('/').unwrap_or((file, ""));
    if !segment(p, part) {
        return false;
    }
    if next.is_empty() {
        return tail.is_empty();
    }
    next == "**" || (!tail.is_empty() && glob(next, tail))
}

fn segment(mut pattern: &str, mut value: &str) -> bool {
    while let Some(c) = pattern.chars().next() {
        pattern = &pattern[c.len_utf8()..];
        if c == '*' {
            return pattern.is_empty()
                || value
                    .char_indices()
                    .any(|(i, _)| segment(pattern, &value[i..]))
                || segment(pattern, "");
        }
        let Some(actual) = value.chars().next() else {
            return false;
        };
        if c != '?' && c != actual {
            return false;
        }
        value = &value[actual.len_utf8()..];
    }
    value.is_empty()
}

fn exemption(file: &str) -> Option<(&'static str, &'static str)> {
    NO_LANE_RULES
        .iter()
        .copied()
        .find(|(rule, reason)| !reason.trim().is_empty() && glob(rule, file))
}

pub fn explain(file: &str) -> String {
    let mut text = file.to_owned();
    for &lane in LANES {
        if let Some(rule) = lane.matched(file) {
            text.push_str(&format!("\n  {}  {rule}", lane.name()));
        }
    }
    if text == file {
        if let Some((rule, reason)) = exemption(file) {
            text.push_str(&format!("\n  no-lane  {rule}  {reason}"));
        } else {
            text.push_str("\n  unmapped");
        }
    }
    text
}

fn git(root: &Path, args: &[&str]) -> Result<String> {
    let out = Command::new("git").args(args).current_dir(root).output()?;
    if !out.status.success() {
        return Err(format!("git {args:?}: {}", String::from_utf8_lossy(&out.stderr)).into());
    }
    Ok(String::from_utf8(out.stdout)?)
}

pub fn repository(root: &Path) -> Result<String> {
    git(
        root,
        &[
            "ls-files",
            "--cached",
            "--others",
            "--exclude-standard",
            "-z",
        ],
    )
}

fn validate(root: &Path, files: &str) -> Result<()> {
    for file in files.split_terminator('\0') {
        if LANES.iter().any(|lane| lane.matched(file).is_some()) || exemption(file).is_some() {
            continue;
        }
        match root.join(file).symlink_metadata() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e.into()),
            Ok(_) => return Err(format!("Unmapped verification path: {file}").into()),
        }
    }
    Ok(())
}

fn unstaged(root: &Path) -> Result<String> {
    let mut files = git(root, &["diff", "--no-renames", "--name-only", "-z", "--"])?;
    files.push_str(&git(
        root,
        &["ls-files", "--others", "--exclude-standard", "-z"],
    )?);
    Ok(files)
}

pub fn uncommitted(root: &Path) -> Result<String> {
    let mut files = git(
        root,
        &[
            "diff",
            "--cached",
            "--no-renames",
            "--name-only",
            "-z",
            "HEAD",
            "--",
        ],
    )?;
    files.push_str(&unstaged(root)?);
    Ok(files)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Changes {
    WorkingTree,
    Head,
}

pub fn required(root: &Path, base: &str, changes: Changes) -> Result<Vec<Lane>> {
    validate(root, &repository(root)?)?;
    let sha = git(
        root,
        &[
            "rev-parse",
            "--verify",
            "--end-of-options",
            &format!("{base}^{{commit}}"),
        ],
    )?;
    let ancestor = git(root, &["merge-base", "--", sha.trim(), "HEAD"])?;
    let mut args = vec!["diff", "--no-renames", "--name-only", "-z"];
    match changes {
        Changes::WorkingTree => args.extend(["--cached", ancestor.trim(), "--"]),
        Changes::Head => args.extend([ancestor.trim(), "HEAD", "--"]),
    }
    let mut files = git(root, &args)?;
    if changes == Changes::WorkingTree {
        files.push_str(&unstaged(root)?);
    }
    Ok(LANES
        .iter()
        .copied()
        .filter(|lane| {
            files
                .split_terminator('\0')
                .any(|file| lane.matched(file).is_some())
        })
        .collect())
}
