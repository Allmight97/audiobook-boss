mod release;
#[cfg(test)]
#[path = "ffmpeg_tests.rs"]
mod tests;
mod upstream;
mod used_files;

use std::{
    env, fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

use clap::{arg, ArgMatches, Command as Cli};

use crate::{output, Result};

const SYS_CRATE: &str = "vendor/ffmpeg-sys-next-9.0.1";

pub(crate) trait Gh {
    fn call(&self, args: &[String], input: Option<&str>) -> Result<String>;
}

struct GhCli;

impl Gh for GhCli {
    fn call(&self, args: &[String], input: Option<&str>) -> Result<String> {
        let Some(body) = input else {
            return output(Command::new("gh").args(args));
        };
        let mut child = Command::new("gh")
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        child
            .stdin
            .take()
            .ok_or("gh stdin unavailable")?
            .write_all(body.as_bytes())?;
        let out = child.wait_with_output()?;
        if !out.status.success() {
            return Err(format!(
                "gh {} failed ({}): {}",
                args.join(" "),
                out.status,
                String::from_utf8_lossy(&out.stderr)
            )
            .into());
        }
        Ok(String::from_utf8(out.stdout)?.trim().to_owned())
    }
}

fn pinned(root: &Path) -> Result<String> {
    Ok(
        fs::read_to_string(root.join(SYS_CRATE).join("ffmpeg-revision"))?
            .trim()
            .to_owned(),
    )
}

fn repo_slug() -> Result<String> {
    match env::var("GITHUB_REPOSITORY") {
        Ok(slug) if !slug.is_empty() => Ok(slug),
        _ => output(Command::new("gh").args([
            "repo",
            "view",
            "--json",
            "nameWithOwner",
            "--jq",
            ".nameWithOwner",
        ])),
    }
}

pub fn cli() -> Cli {
    Cli::new("ffmpeg")
        .about("Track and verify vendored FFmpeg provenance")
        .subcommand_required(true)
        .subcommand(
            Cli::new("used-files")
                .about(
                    "Compare or rewrite ffmpeg-used-files.txt from this build's dependency files",
                )
                .arg(
                    arg!([MODE] "check (default) or write")
                        .value_parser(["check", "write"])
                        .default_value("check"),
                ),
        )
        .subcommand(
            Cli::new("upstream").about("List upstream FFmpeg commits that touch compiled files"),
        )
        .subcommand(
            Cli::new("pin")
                .about("Move the FFmpeg pin to a commit or release tag")
                .arg(arg!(<REF> "FFmpeg commit hash or release tag such as n9.2")),
        )
        .subcommand(
            Cli::new("release-check")
                .about("Comment on the tracking issue once an FFmpeg release contains the pin")
                .arg(arg!(<ISSUE> "Tracking issue number").value_parser(clap::value_parser!(u64))),
        )
}

pub fn run(root: &Path, matches: &ArgMatches) -> Result<()> {
    let message = match matches.subcommand() {
        Some(("used-files", m)) => {
            let write = m.get_one::<String>("MODE").map(String::as_str) == Some("write");
            used_files::run(root, write)?
        }
        Some(("upstream", _)) => upstream::render_report(&upstream::build_report(root)?),
        Some(("pin", m)) => {
            let commitish = m.get_one::<String>("REF").ok_or("pin needs a ref")?;
            release::move_pin(root, commitish, &GhCli)?
        }
        Some(("release-check", m)) => {
            let issue = *m
                .get_one::<u64>("ISSUE")
                .ok_or("release-check needs an issue")?;
            release::sync_release_check(&pinned(root)?, issue, &GhCli, &repo_slug()?)?
        }
        _ => return Err("unknown ffmpeg subcommand".into()),
    };
    println!("{message}");
    Ok(())
}
