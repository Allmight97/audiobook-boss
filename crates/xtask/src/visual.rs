use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

use clap::{Arg, ArgMatches, Command as ClapCommand};

use crate::{execute, Result};

pub fn cli() -> ClapCommand {
    ClapCommand::new("visual")
        .about("Capture headless GPUI visual QA screenshots")
        .arg(
            Arg::new("out")
                .long("out")
                .value_name("DIR")
                .help("Output directory for captured PNGs"),
        )
}

fn default_out_dir(root: &Path) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    root.join(".logs")
        .join("visual")
        .join(format!("run-{stamp}-{}", std::process::id()))
}

const REQUIRED_SCENES: &[&str] = &[
    "full",
    "toolbar_rest",
    "hover_add_main",
    "hover_add_caret",
    "hover_import_main",
    "hover_import_caret",
    "add_menu",
    "import_menu",
    "loaded_cover",
    "audio_popover",
    "audio_popover_expanded",
    "naming_info",
    "modal_settings",
    "modal_lookup",
    "modal_remote",
    "modal_collision",
    "modal_restart",
    "mixed_audio",
    "retained_rate",
    "sample_rates",
    "title_bitrate",
    "title_refusal",
    "work_history",
    "work_warning",
];

pub fn run(root: &Path, matches: &ArgMatches) -> Result<()> {
    let out = matches
        .get_one::<String>("out")
        .map(PathBuf::from)
        .unwrap_or_else(|| default_out_dir(root));
    fs::create_dir_all(&out)?;
    let out = out.canonicalize()?;
    execute(
        Command::new("cargo")
            .current_dir(root)
            .env("ABB_VISUAL_DUMP", &out)
            .args([
                "test",
                "--locked",
                "-p",
                "abb-app",
                "workspace::visual_tests",
            ]),
    )?;
    let mut pngs: Vec<PathBuf> = fs::read_dir(&out)?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "png"))
        .collect();
    pngs.sort();
    let missing: Vec<String> = ["dark", "light"]
        .into_iter()
        .flat_map(|theme| {
            REQUIRED_SCENES
                .iter()
                .map(move |scene| format!("{theme}_{scene}.png"))
        })
        .filter(|name| !out.join(name).is_file())
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "visual capture in {} is missing expected scenes: {}",
            out.display(),
            missing.join(", ")
        )
        .into());
    }
    println!("Visual captures: {}", out.display());
    for png in pngs {
        println!("{}", png.display());
    }
    Ok(())
}
