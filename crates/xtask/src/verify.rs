use std::{
    collections::BTreeMap,
    env, fs,
    io::{self, Read, Write},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

use clap::{arg, builder::PossibleValuesParser, ArgMatches, Command as Cli};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{
    checks, clean, git,
    plan::{self, Changes},
    push, Result,
};

#[cfg(test)]
#[path = "verify_tests.rs"]
mod tests;

const CORES: &[&str] = &[
    "abb-audible-core",
    "abb-media-core",
    "abb-metadata-core",
    "abb-output-artifact-core",
    "abb-remote-source-core",
];
const RUST_TOOLS: &[&str] = &["rustc", "cargo", "clang", "mold"];
const NATIVE_TOOLS: &[&str] = &["cc", "opus", "ffmpeg", "ffprobe", "sdk"];
const ENV_KEYS: &[&str] = &[
    "CC",
    "CFLAGS",
    "CXXFLAGS",
    "LDFLAGS",
    "RUSTFLAGS",
    "CARGO_ENCODED_RUSTFLAGS",
    "CARGO_BUILD_TARGET",
    "SDKROOT",
    "MACOSX_DEPLOYMENT_TARGET",
    "ABB_FFMPEG",
    "ABB_FFPROBE",
];
const SKIP_MEDIA: &str = "test_cases::integration_media";
const XTASK: &str = "xtask";
const FMT_MARKER: &str = "rust-fmt.pass";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Pass,
    Fail,
    Skip,
    Invalidated,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Inputs {
    pub fingerprint: String,
    pub revision: String,
    pub os: String,
    pub arch: String,
    pub tools: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Receipt {
    #[serde(flatten)]
    pub inputs: Inputs,
    pub lane: String,
    pub status: Status,
    pub duration_seconds: u64,
    pub finished_at: String,
    pub log: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_after: Option<Inputs>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub program: &'static str,
    pub args: Vec<String>,
    pub counted: bool,
}

fn step(program: &'static str, args: &[&str]) -> Step {
    Step {
        program,
        args: args.iter().map(|a| (*a).to_owned()).collect(),
        counted: false,
    }
}

fn packages(command: &str, names: &[&str], tail: &[&str]) -> Step {
    let mut args = vec![command, "--locked"];
    names.iter().for_each(|name| args.extend(["-p", name]));
    args.extend(tail);
    step("cargo", &args)
}

fn counted_lib_tests(package: &str, filter: &str) -> Step {
    Step {
        counted: true,
        ..step(
            "cargo",
            &[
                "test", "--locked", "-p", package, "--lib", "--", "--color", "never", filter,
            ],
        )
    }
}

fn fmt() -> Step {
    step("cargo", &["fmt", "--all", "--", "--check"])
}

fn clippy(names: &[&str]) -> Step {
    packages("clippy", names, &["--all-targets", "--", "-D", "warnings"])
}

fn shell_files(root: &Path) -> Vec<String> {
    let mut files = Vec::new();
    for (dir, suffix) in [
        ("scripts", ".sh"),
        (".githooks", ""),
        (".claude/hooks", ".sh"),
    ] {
        let Ok(read) = fs::read_dir(root.join(dir)) else {
            continue;
        };
        let mut found: Vec<String> = read
            .filter_map(|entry| entry.ok())
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.ends_with(suffix))
            .map(|name| format!("{dir}/{name}"))
            .collect();
        found.sort();
        files.extend(found);
    }
    files
}

pub fn lane_steps(root: &Path, lane: &str, base: &str) -> Result<Vec<Step>> {
    let engine_skip = ["--", "--skip", SKIP_MEDIA];
    Ok(match lane {
        "core" => vec![
            fmt(),
            step("cargo", &[XTASK, "check", "tiers"]),
            step("cargo", &[XTASK, "check-complexity"]),
            packages("test", CORES, &[]),
            clippy(CORES),
        ],
        "engine" => vec![
            fmt(),
            packages(
                "test",
                &["abb-media-pipeline"],
                &[&["--lib"][..], &engine_skip].concat(),
            ),
            packages(
                "test",
                &["abb-engine"],
                &[
                    &["--lib", "--bin", "abb-dev", "--test", "all_tests"][..],
                    &engine_skip,
                ]
                .concat(),
            ),
            step("cargo", &[XTASK, "ffmpeg", "used-files", "check"]),
            packages("test", &["faac-sys"], &[]),
            packages("test", &["abb-ffmpeg"], &[]),
            packages("test", &["abb-engine"], &["--doc"]),
            clippy(&[
                "abb-media-pipeline",
                "abb-engine",
                "abb-ffmpeg",
                "abb-test-fixtures",
            ]),
        ],
        "media" => vec![
            fmt(),
            counted_lib_tests("abb-media-pipeline", SKIP_MEDIA),
            counted_lib_tests("abb-engine", SKIP_MEDIA),
            step("cargo", &[XTASK, "golden-path", "synthetic"]),
        ],
        "host" => vec![
            fmt(),
            packages("test", &["abb-app"], &[]),
            clippy(&["abb-app"]),
        ],
        "apple" => vec![fmt(), counted_lib_tests("abb-media-pipeline", "apple")],
        "tooling" => {
            let mut shellcheck = step("shellcheck", &["-S", "warning"]);
            shellcheck.args.extend(shell_files(root));
            vec![
                fmt(),
                packages("test", &[XTASK], &[]),
                clippy(&[XTASK]),
                step("cargo", &[XTASK, "check", "all", "--against", base]),
                shellcheck,
            ]
        }
        "supply-chain" => vec![step(
            "cargo",
            &["deny", "check", "advisories", "bans", "licenses", "sources"],
        )],
        _ => return Err(format!("unknown lane {lane}").into()),
    })
}

fn lane_tools(lane: &str) -> Vec<&'static str> {
    match lane {
        "core" => RUST_TOOLS.to_vec(),
        "tooling" => vec!["rustc", "cargo", "actionlint", "shellcheck", "zizmor"],
        "supply-chain" => [RUST_TOOLS, &["cargo-deny"]].concat(),
        _ => [RUST_TOOLS, NATIVE_TOOLS].concat(),
    }
}

fn setup_group(lane: &str) -> &'static str {
    match lane {
        "tooling" => "tooling",
        "supply-chain" => "supply-chain",
        _ => "rust",
    }
}

fn version(program: &str, args: &[&str]) -> String {
    match Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .output()
    {
        Ok(out) if out.status.success() => {
            let text = if out.stdout.trim_ascii().is_empty() {
                out.stderr
            } else {
                out.stdout
            };
            String::from_utf8_lossy(text.trim_ascii()).into_owned()
        }
        Ok(_) | Err(_) => "unavailable".to_owned(),
    }
}

fn probe(tool: &str) -> Option<String> {
    let env_or = |key: &str, fallback: &str| env::var(key).unwrap_or_else(|_| fallback.to_owned());
    let linux = env::consts::OS == "linux";
    Some(match tool {
        "rustc" => version("rustc", &["-vV"]),
        "cargo" => version("cargo", &["--version"]),
        "clang" | "mold" if !linux => return None,
        "clang" | "mold" => version(tool, &["--version"]),
        "cc" => version(&env_or("CC", "cc"), &["--version"]),
        "opus" => version("pkg-config", &["--modversion", "opus"]),
        "ffmpeg" => version(&env_or("ABB_FFMPEG", "ffmpeg"), &["-version"]),
        "ffprobe" => version(&env_or("ABB_FFPROBE", "ffprobe"), &["-version"]),
        "sdk" if env::consts::OS != "macos" => return None,
        "sdk" => version("xcrun", &["--show-sdk-version"]),
        "cargo-deny" => version("cargo", &["deny", "--version"]),
        "actionlint" => version("actionlint", &["-version"]),
        _ => version(tool, &["--version"]),
    })
}

pub fn fingerprint_files(root: &Path, files: &[String], context: &str) -> String {
    let mut hash = Sha256::new();
    hash.update(context.as_bytes());
    let mut sorted = files.to_vec();
    sorted.sort();
    for file in &sorted {
        let path = root.join(file);
        hash.update(format!("\0{file}\0").as_bytes());
        let Ok(meta) = fs::symlink_metadata(&path) else {
            hash.update(b"deleted");
            continue;
        };
        hash.update((meta.permissions().mode() & 0o777).to_string().as_bytes());
        let body = if meta.file_type().is_symlink() {
            fs::read_link(&path).map(|target| target.to_string_lossy().into_owned().into_bytes())
        } else {
            fs::read(&path)
        };
        hash.update(body.unwrap_or_else(|_| b"unreadable".to_vec()));
    }
    hex::encode(hash.finalize())
}

fn ratchet_identity(root: &Path) -> serde_json::Value {
    let base = checks::default_base(root);
    let merge_base = git(root, &["merge-base", "--", &base, "HEAD"])
        .unwrap_or_else(|_| format!("unresolved:{base}"));
    serde_json::json!({ "head": git(root, &["rev-parse", "HEAD"]).unwrap_or_default(), "mergeBase": merge_base })
}

pub fn inputs(root: &Path, lane: &str) -> Result<Inputs> {
    let files = plan::lane_input_files(root, lane)?;
    let tools: BTreeMap<String, String> = lane_tools(lane)
        .into_iter()
        .filter_map(|tool| probe(tool).map(|v| (tool.to_owned(), v)))
        .collect();
    let environment: BTreeMap<&str, Option<String>> = ENV_KEYS
        .iter()
        .map(|key| (*key, env::var(key).ok()))
        .collect();
    let ratchet = (lane == "tooling").then(|| ratchet_identity(root));
    let context = serde_json::json!({
        "lane": lane, "os": env::consts::OS, "arch": env::consts::ARCH,
        "tools": tools, "environment": environment, "ratchet": ratchet,
    });
    Ok(Inputs {
        fingerprint: fingerprint_files(root, &files, &context.to_string()),
        revision: git(root, &["rev-parse", "HEAD"])?,
        os: env::consts::OS.to_owned(),
        arch: env::consts::ARCH.to_owned(),
        tools,
    })
}

pub fn receipt_matches(receipt: Option<&Receipt>, fingerprint: &str) -> bool {
    receipt.is_some_and(|r| {
        r.status == Status::Pass
            && r.inputs.fingerprint == fingerprint
            && !r.inputs.tools.is_empty()
            && r.inputs.tools.values().all(|v| v != "unavailable")
    })
}

fn receipt_path(root: &Path, lane: &str) -> PathBuf {
    root.join(".logs/verification/receipts").join(format!(
        "{}-{}-{lane}.json",
        env::consts::OS,
        env::consts::ARCH
    ))
}

fn read_receipt(root: &Path, lane: &str) -> Option<Receipt> {
    serde_json::from_str(&fs::read_to_string(receipt_path(root, lane)).ok()?).ok()
}

fn write_json(path: &Path, value: &impl Serialize) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(path, format!("{}\n", serde_json::to_string_pretty(value)?))?;
    Ok(())
}

pub fn passed_tests(text: &str) -> u64 {
    text.lines()
        .filter(|line| line.starts_with("test result: ok."))
        .filter_map(|line| line.split_whitespace().nth(3)?.parse::<u64>().ok())
        .sum()
}

pub fn utc(secs: u64) -> [u64; 6] {
    let days = i64::try_from(secs / 86_400).unwrap_or_default() + 719_468;
    let era = days.div_euclid(146_097);
    let doe = days.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let [y, m, d] = [year, month, day].map(|v| u64::try_from(v).unwrap_or_default());
    [y, m, d, secs % 86_400 / 3600, secs % 3600 / 60, secs % 60]
}

fn now() -> [u64; 6] {
    utc(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default())
}

fn tee(reader: &mut impl Read, log: &mut fs::File, keep: bool) -> Result<Vec<u8>> {
    let mut captured = Vec::new();
    let mut buffer = [0; 8192];
    let mut stdout = io::stdout();
    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            return Ok(captured);
        }
        stdout.write_all(&buffer[..read])?;
        log.write_all(&buffer[..read])?;
        if keep {
            captured.extend_from_slice(&buffer[..read]);
        }
    }
}

fn run_step(
    root: &Path,
    step: &Step,
    lane: &str,
    log: &mut fs::File,
    run_dir: &Path,
) -> Result<()> {
    let is_fmt = step == &fmt();
    if is_fmt && run_dir.join(FMT_MARKER).exists() {
        return Ok(());
    }
    let shown = format!("$ {} {}\n", step.program, step.args.join(" "));
    print!("{shown}");
    log.write_all(shown.as_bytes())?;
    let (mut reader, writer) = io::pipe()?;
    let mut command = Command::new(step.program);
    command
        .current_dir(root)
        .args(&step.args)
        .stdin(Stdio::null())
        .stdout(writer.try_clone()?)
        .stderr(writer);
    let mut child = command.spawn().map_err(|e| {
        format!(
            "{}: {e}. Install with: bash scripts/setup.sh {}",
            step.program,
            setup_group(lane)
        )
    })?;
    drop(command);
    let captured = tee(&mut reader, log, step.counted)?;
    let status = child.wait()?;
    if !status.success() {
        return Err(format!("{} {} failed ({status})", step.program, step.args.join(" ")).into());
    }
    if step.counted && passed_tests(&String::from_utf8_lossy(&captured)) == 0 {
        let filter = step.args.last().map_or("", String::as_str);
        return Err(format!("the test filter \"{filter}\" ran zero tests; a renamed module would pass here silently").into());
    }
    if is_fmt {
        fs::write(run_dir.join(FMT_MARKER), "")?;
    }
    Ok(())
}

fn run_lane_steps(root: &Path, lane: &str, run_dir: &Path, log: &mut fs::File) -> Status {
    if lane == "apple" && env::consts::OS != "macos" {
        println!("SKIP apple: macOS only");
        return match log.write_all(b"SKIP apple: macOS only\n") {
            Ok(()) => Status::Skip,
            Err(_) => Status::Fail,
        };
    }
    let outcome = lane_steps(root, lane, &checks::default_base(root)).and_then(|steps| {
        steps
            .iter()
            .try_for_each(|s| run_step(root, s, lane, log, run_dir))
    });
    match outcome {
        Ok(()) => Status::Pass,
        Err(error) => {
            eprintln!("error: {error}");
            if let Err(write) = writeln!(log, "error: {error}") {
                eprintln!("error: cannot write {lane} log: {write}");
            }
            Status::Fail
        }
    }
}

fn run_lane(root: &Path, lane: &str, run_dir: &Path) -> Result<Receipt> {
    println!("\n======== {lane} ========");
    let before = inputs(root, lane).map_err(|e| format!("{lane} (input capture): {e}"))?;
    write_json(&run_dir.join(format!("{lane}.inputs.json")), &before)?;
    let log_path = run_dir.join(format!("{lane}.log"));
    let started = Instant::now();
    let outcome = run_lane_steps(root, lane, run_dir, &mut fs::File::create(&log_path)?);
    let after = inputs(root, lane)?;
    let status = if outcome == Status::Pass && after.fingerprint != before.fingerprint {
        Status::Invalidated
    } else {
        outcome
    };
    let [y, mo, d, h, mi, s] = now();
    let receipt = Receipt {
        observed_after: (status == Status::Invalidated).then_some(after),
        inputs: before,
        lane: lane.to_owned(),
        status,
        duration_seconds: started.elapsed().as_secs(),
        finished_at: format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}Z"),
        log: log_path
            .strip_prefix(root)
            .unwrap_or(&log_path)
            .display()
            .to_string(),
    };
    write_json(&run_dir.join(format!("{lane}.json")), &receipt)?;
    write_json(&receipt_path(root, lane), &receipt)?;
    if status == Status::Invalidated {
        eprintln!("{lane}: inputs changed during verification; rerun this lane");
    }
    Ok(receipt)
}

pub fn cli() -> Cli {
    Cli::new("verify")
        .about("Run verification lanes and record proof receipts")
        .arg(
            arg!([LANES] ... "Lanes to run (default: every lane except supply-chain)")
                .value_parser(PossibleValuesParser::new(plan::lane_names())),
        )
        .arg(arg!(--changed <BASE> "Run only lanes the changes since BASE affect that lack a current passing receipt").conflicts_with("LANES"))
        .arg(arg!(--pushed "Judge only the commit being pushed, named by the pre-push hook's standard input").requires("changed"))
}

fn changed_lanes(root: &Path, base: &str, changes: Changes) -> Result<Vec<String>> {
    env::set_var("ABB_FILE_SIZE_BASE", base);
    let mut lanes = plan::required_lanes_for_base(root, base, changes)?;
    let native = lanes
        .iter()
        .any(|lane| matches!(lane.as_str(), "engine" | "media" | "host"));
    if env::consts::OS == "macos" && native && !lanes.iter().any(|lane| lane == "apple") {
        lanes.push("apple".to_owned());
    }
    Ok(lanes)
}

fn without_receipts(root: &Path, lanes: Vec<String>) -> Result<Vec<String>> {
    let mut needed = Vec::new();
    for lane in lanes {
        let fingerprint = inputs(root, &lane)?.fingerprint;
        if receipt_matches(read_receipt(root, &lane).as_ref(), &fingerprint) {
            println!("current: {lane} has a passing receipt for these inputs");
        } else {
            needed.push(lane);
        }
    }
    Ok(needed)
}

pub fn select(root: &Path, matches: &ArgMatches) -> Result<Vec<String>> {
    if let Some(base) = matches.get_one::<String>("changed") {
        return without_receipts(root, changed_lanes(root, base, Changes::WorkingTree)?);
    }
    let mut lanes: Vec<String> = matches
        .get_many::<String>("LANES")
        .map(|l| l.cloned().collect())
        .unwrap_or_default();
    if lanes.is_empty() {
        lanes = plan::lane_names()
            .filter(|lane| *lane != "supply-chain")
            .map(str::to_owned)
            .collect();
    }
    let mut unique: Vec<String> = Vec::new();
    for lane in lanes {
        if !unique.contains(&lane) {
            unique.push(lane);
        }
    }
    Ok(unique)
}

fn summarize(run_dir: &Path, results: &[(String, Result<Receipt>)]) -> Result<bool> {
    println!("\n--------");
    let mut passed = true;
    let mut receipts = Vec::new();
    for (lane, result) in results {
        let (label, ok) = match result {
            Ok(r) => (
                format!("{:?}", r.status).to_uppercase(),
                matches!(r.status, Status::Pass | Status::Skip),
            ),
            Err(error) => (format!("FAIL ({error})"), false),
        };
        println!("{label} {lane}");
        passed &= ok;
        receipts.extend(result.as_ref().ok().cloned());
    }
    println!("Evidence: {}", run_dir.display());
    write_json(&run_dir.join("results.json"), &receipts)?;
    if let Ok(summary) = env::var("GITHUB_STEP_SUMMARY") {
        let mut file = fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(summary)?;
        for r in &receipts {
            writeln!(
                file,
                "- {}: **{:?}**, {}s, inputs `{}`",
                r.lane, r.status, r.duration_seconds, r.inputs.fingerprint
            )?;
        }
    }
    Ok(passed)
}

pub fn run(root: &Path, matches: &ArgMatches) -> Result<()> {
    match matches.get_one::<String>("changed") {
        Some(base) if matches.get_flag("pushed") => run_pushed(root, base),
        _ => run_lanes(root, &select(root, matches)?),
    }
}

fn run_pushed(root: &Path, base: &str) -> Result<()> {
    let Some(commit) = push::commit(root, &io::read_to_string(io::stdin())?)? else {
        println!("nothing to verify: this push updates no branch");
        return Ok(());
    };
    let lanes = changed_lanes(root, base, Changes::Head)?;
    push::require_committed(root, &commit, &lanes)?;
    run_lanes(root, &without_receipts(root, lanes.clone())?)?;
    push::require_committed(root, &commit, &lanes)
}

fn run_lanes(root: &Path, lanes: &[String]) -> Result<()> {
    clean::run_auto(root)?;
    let [y, mo, d, h, mi, s] = now();
    let run_dir = root.join(".logs/verification").join(format!(
        "run-{y:04}{mo:02}{d:02}T{h:02}{mi:02}{s:02}Z-{}",
        std::process::id()
    ));
    fs::create_dir_all(&run_dir)?;
    let results: Vec<(String, Result<Receipt>)> = lanes
        .iter()
        .map(|lane| (lane.clone(), run_lane(root, lane, &run_dir)))
        .collect();
    if summarize(&run_dir, &results)? {
        Ok(())
    } else {
        Err("verification failed".into())
    }
}
