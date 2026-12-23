mod bundle;
mod checks;
mod clean;
mod complexity;
mod dev;
mod ffmpeg;
mod golden_path;
mod plan;
mod push;
mod release;
mod verify;
mod visual;
mod workflow_contract;

use std::{
    path::Path,
    process::{Command, ExitCode},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn described(cmd: &Command) -> String {
    std::iter::once(cmd.get_program())
        .chain(cmd.get_args())
        .map(|part| format!("{part:?}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn output(cmd: &mut Command) -> Result<String> {
    let out = cmd
        .output()
        .map_err(|e| format!("{}: {e}", described(cmd)))?;
    if !out.status.success() {
        return Err(format!(
            "{} failed ({}): {}{}",
            described(cmd),
            out.status,
            String::from_utf8_lossy(&out.stderr),
            String::from_utf8_lossy(&out.stdout)
        )
        .into());
    }
    Ok(String::from_utf8(out.stdout)?.trim().to_owned())
}

fn git(dir: &Path, args: &[&str]) -> Result<String> {
    output(Command::new("git").current_dir(dir).args(args))
}

#[cfg(test)]
fn outside_hooks(cmd: &mut Command) -> &mut Command {
    for key in [
        "GIT_DIR",
        "GIT_COMMON_DIR",
        "GIT_INDEX_FILE",
        "GIT_OBJECT_DIRECTORY",
        "GIT_PREFIX",
        "GIT_WORK_TREE",
    ] {
        cmd.env_remove(key);
    }
    cmd
}

fn execute(cmd: &mut Command) -> Result<()> {
    let status = cmd.status()?;
    if !status.success() {
        return Err(format!("{} failed ({status})", described(cmd)).into());
    }
    Ok(())
}

fn dispatch() -> Result<()> {
    let args = clap::Command::new("xtask")
        .subcommand_required(true)
        .subcommand(bundle::cli())
        .subcommand(checks::cli())
        .subcommand(clean::cli())
        .subcommand(complexity::cli())
        .subcommand(dev::cli())
        .subcommand(ffmpeg::cli())
        .subcommand(golden_path::cli())
        .subcommand(plan::cli())
        .subcommand(release::cli())
        .subcommand(verify::cli())
        .subcommand(visual::cli())
        .get_matches();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()?;
    checks::apply_setup_env(&root)?;
    match args.subcommand() {
        Some(("bundle", m)) => bundle::run(&root, m),
        Some(("check", m)) => checks::run(&root, m),
        Some(("clean", m)) => clean::run(&root, m),
        Some(("check-complexity", m)) => complexity::run(&root, m),
        Some(("dev", m)) => dev::run(&root, m),
        Some(("ffmpeg", m)) => ffmpeg::run(&root, m),
        Some(("golden-path", m)) => golden_path::run(&root, m),
        Some(("plan", m)) => plan::run(&root, m),
        Some(("release", m)) => release::run(&root, m),
        Some(("verify", m)) => verify::run(&root, m),
        Some(("visual", m)) => visual::run(&root, m),
        _ => Err("unknown xtask subcommand".into()),
    }
}

pub fn run() -> ExitCode {
    match dispatch() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("xtask: {e}");
            ExitCode::FAILURE
        }
    }
}
