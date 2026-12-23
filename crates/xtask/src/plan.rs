use std::path::Path;

use clap::Command;

pub fn lane_names() -> impl Iterator<Item = &'static str> {
    core::LANES.iter().map(|lane| lane.name())
}

#[path = "plan_core.rs"]
mod core;

pub use core::Changes;

pub fn cli() -> clap::Command {
    Command::new("plan")
        .about("Show which verification lanes cover files or changes")
        .arg_required_else_help(true)
        .arg(clap::Arg::new("explain").long("explain").num_args(1..))
        .args_conflicts_with_subcommands(true)
        .subcommand(Command::new("needed").arg(clap::Arg::new("base").required(true)))
}

pub fn run(root: &Path, matches: &clap::ArgMatches) -> crate::Result<()> {
    if let Some(needed) = matches.subcommand_matches("needed") {
        let base = needed.get_one::<String>("base").ok_or("missing base")?;
        for lane in required_lanes_for_base(root, base, Changes::WorkingTree)? {
            println!("{lane}");
        }
    }
    for path in matches.get_many::<String>("explain").into_iter().flatten() {
        println!("{}", core::explain(path));
    }
    Ok(())
}

pub fn required_lanes_for_base(
    root: &Path,
    base: &str,
    changes: Changes,
) -> crate::Result<Vec<String>> {
    Ok(core::required(root, base, changes)?
        .iter()
        .map(|lane| lane.name().to_owned())
        .collect())
}

fn lane_inputs(files: &str, lane: &str) -> crate::Result<Vec<String>> {
    let lane = core::LANES
        .iter()
        .find(|l| l.name() == lane)
        .ok_or_else(|| format!("unknown lane: {lane}"))?;
    let mut files: Vec<_> = files
        .split_terminator('\0')
        .filter(|file| *file == ".gitignore" || lane.matched(file).is_some())
        .map(str::to_owned)
        .collect();
    files.sort_unstable();
    files.dedup();
    Ok(files)
}

pub fn lane_input_files(root: &Path, lane: &str) -> crate::Result<Vec<String>> {
    lane_inputs(&core::repository(root)?, lane)
}

pub fn uncommitted_inputs(root: &Path, lanes: &[String]) -> crate::Result<Vec<String>> {
    let changed = core::uncommitted(root)?;
    let mut files = Vec::new();
    for lane in lanes {
        files.extend(lane_inputs(&changed, lane)?);
    }
    files.sort_unstable();
    files.dedup();
    Ok(files)
}

#[cfg(test)]
#[path = "plan_tests.rs"]
mod tests;
