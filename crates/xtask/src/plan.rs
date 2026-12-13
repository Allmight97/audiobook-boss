use std::path::Path;

use clap::Command;

pub const ALL_LANES: &[&str] = &[
    "core",
    "engine",
    "media",
    "host",
    "apple",
    "tooling",
    "supply-chain",
];

#[path = "plan_core.rs"]
mod core;

pub fn cli() -> clap::Command {
    Command::new("plan")
        .about("Plan verification lanes and CI matrix from changed files")
        .arg(clap::Arg::new("base"))
        .arg(
            clap::Arg::new("advisories")
                .long("advisories")
                .action(clap::ArgAction::SetTrue)
                .conflicts_with("base"),
        )
        .arg(
            clap::Arg::new("explain")
                .long("explain")
                .num_args(1..)
                .conflicts_with_all(["base", "advisories"]),
        )
        .args_conflicts_with_subcommands(true)
        .subcommand(Command::new("needed").arg(clap::Arg::new("base").required(true)))
}

pub fn run(root: &Path, matches: &clap::ArgMatches) -> crate::Result<()> {
    if let Some(needed) = matches.subcommand_matches("needed") {
        let base = needed.get_one::<String>("base").ok_or("missing base")?;
        for lane in required_lanes_for_base(root, base)? {
            println!("{lane}");
        }
        return Ok(());
    }
    let args = if let Some(paths) = matches.get_many::<String>("explain") {
        std::iter::once("--explain".to_owned())
            .chain(paths.cloned())
            .collect()
    } else if matches.get_flag("advisories") {
        vec!["--advisories".to_owned()]
    } else {
        matches
            .get_one::<String>("base")
            .cloned()
            .into_iter()
            .collect()
    };
    core::run(root, &args)
}

pub fn required_lanes_for_base(root: &Path, base: &str) -> crate::Result<Vec<String>> {
    Ok(core::required(root, base)?
        .iter()
        .map(|lane| lane.name().to_owned())
        .collect())
}

pub fn lane_input_files(root: &Path, lane: &str) -> crate::Result<Vec<String>> {
    let lane = core::LANES
        .iter()
        .find(|l| l.name() == lane)
        .ok_or_else(|| format!("unknown lane: {lane}"))?;
    let mut files: Vec<_> = core::repository(root)?
        .split_terminator('\0')
        .filter(|file| *file == ".gitignore" || lane.matched(file).is_some())
        .map(str::to_owned)
        .collect();
    files.sort_unstable();
    files.dedup();
    Ok(files)
}

#[cfg(test)]
#[path = "plan_tests.rs"]
mod tests;
