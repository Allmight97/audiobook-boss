use std::{env, fs, io::Write, path::Path, process::Command};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const SHARED: &[&str] = &[
    ".github/workflows/ci.yml",
    "scripts/ci-plan.rs",
    "scripts/setup.sh",
    "scripts/verify.sh",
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
                "scripts/check-rust-tiers.sh",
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
            SupplyChain => &[
                "crates/*/Cargo.toml",
                "package.json",
                "bun.lock",
                "bunfig.toml",
                "deny.toml",
            ],
            Tooling => &[
                "crates/**",
                "clippy.toml",
                "package.json",
                "bun.lock",
                "bunfig.toml",
                ".node-version",
                ".oxlintrc.json",
                ".oxfmtrc.json",
                "scripts/tsconfig.json",
                "scripts/**/*.ts",
                ".github/workflows/**",
                ".github/zizmor.yml",
                ".gitattributes",
                "scripts/*.mjs",
                "scripts/fixtures/**",
                "scripts/lane-paths.yml",
                "scripts/*.sh",
                ".githooks/**",
                ".claude/**",
                ".cursor/**",
                "**/*.md",
                "!CHANGELOG.md",
                "!site/**",
                "vendor/ffmpeg-sys-next-*/build.rs",
            ],
        }
    }

    pub fn matched(self, file: &str) -> Option<&'static str> {
        let extra: &[&str] = match self {
            Core => &["crates/xtask/src/complexity/**", "!crates/**/*.md"],
            Engine => &["crates/xtask/src/ffmpeg/**", "!crates/**/*.md"],
            Apple | Media | Host | Tooling | SupplyChain => &[],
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

pub fn required(root: &Path, base: &str) -> Result<Vec<Lane>> {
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
    let mut files = git(
        root,
        &[
            "diff",
            "--cached",
            "--no-renames",
            "--name-only",
            "-z",
            ancestor.trim(),
            "--",
        ],
    )?;
    files.push_str(&git(
        root,
        &["diff", "--no-renames", "--name-only", "-z", "--"],
    )?);
    files.push_str(&git(
        root,
        &["ls-files", "--others", "--exclude-standard", "-z"],
    )?);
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

fn job(os: &str, lanes: &[Lane], native: bool) -> String {
    let names = lanes
        .iter()
        .map(|l| l.name())
        .collect::<Vec<_>>()
        .join("\",\"");
    format!(r#"{{"os":"{os}","lanes":["{names}"],"native":{native}}}"#)
}

pub fn outputs(lanes: &[Lane]) -> String {
    let core = lanes.contains(&Core);
    let tooling = lanes.contains(&Tooling);
    let supply = lanes.contains(&SupplyChain);
    let mut jobs = Vec::new();
    let mut mac = [Engine, Media, Host]
        .into_iter()
        .filter(|l| lanes.contains(l))
        .collect::<Vec<_>>();
    let native = !mac.is_empty();
    if native {
        jobs.push(job("ubuntu-24.04", &mac, true));
    }
    if core {
        mac.insert(0, Core);
    }
    if lanes.contains(&Engine) || lanes.contains(&Media) || lanes.contains(&Apple) {
        mac.push(Apple);
    }
    if !mac.is_empty() {
        jobs.push(job("macos-26", &mac, native || mac.contains(&Apple)));
    }
    let rust = jobs.join(",");
    let needed = !jobs.is_empty();
    format!(
        r#"core={core}
tooling={tooling}
supply_chain={supply}
rust_needed={needed}
matrix={{"include":[{rust}]}}
plan={{"core":{core},"tooling":{tooling},"supplyChain":{supply},"rust":[{rust}]}}
"#
    )
}

pub fn run(root: &Path, args: &[String]) -> Result<()> {
    let args = args.iter().map(String::as_str).collect::<Vec<_>>();
    let lanes = match args.as_slice() {
        ["--explain", files @ ..] if !files.is_empty() => {
            for file in files {
                println!("{}", explain(file));
            }
            return Ok(());
        }
        ["needed", base] => {
            for lane in required(root, base)? {
                println!("{}", lane.name());
            }
            return Ok(());
        }
        [] | ["--advisories"] => {
            validate(root, &repository(root)?)?;
            if args.is_empty() {
                LANES.to_vec()
            } else {
                vec![SupplyChain]
            }
        }
        [base] if !base.starts_with('-') && *base != "needed" => required(root, base)?,
        _ => {
            return Err(
                "expected [base] | --advisories | --explain <paths...> | needed <base>".into(),
            )
        }
    };
    let output = outputs(&lanes);
    if let Some(path) = env::var_os("GITHUB_OUTPUT").filter(|p| !p.is_empty()) {
        fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?
            .write_all(output.as_bytes())?;
    } else {
        print!("{output}");
    }
    Ok(())
}
