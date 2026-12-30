use std::{
    collections::BTreeSet,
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
    "toolbar_rest_2x",
    "hover_add_main_2x",
    "hover_add_caret_2x",
    "hover_import_main_2x",
    "hover_import_caret_2x",
    "add_menu_2x",
    "import_menu_2x",
    "focus_button_2x",
    "focus_dropdown_2x",
    "focus_dropdown_open",
    "focus_settings_tab1",
    "focus_settings_tab2",
    "focus_settings_tab3",
    "focus_split_caret_2x",
    "focus_split_menu_2x",
    "indexer_help_hover",
    "indexer_help_pinned",
    "loaded_cover",
    "audio_popover",
    "audio_popover_expanded",
    "naming_info",
    "modal_settings",
    "settings_dialog_read",
    "settings_dialog_recovered",
    "settings_dialog_save",
    "settings_workspace_read",
    "settings_workspace_recovered",
    "settings_workspace_save",
    "modal_lookup",
    "modal_remote",
    "modal_collision",
    "modal_restart",
    "mixed_audio",
    "retained_rate",
    "sample_rates",
    "title_bitrate",
    "title_refusal",
    "work_batch",
    "work_download",
    "work_download_done",
    "work_download_failed",
    "work_finished",
    "work_history",
    "work_running",
    "work_single",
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
    let expected: BTreeSet<String> = ["dark", "light"]
        .into_iter()
        .flat_map(|theme| {
            REQUIRED_SCENES
                .iter()
                .map(move |scene| format!("{theme}_{scene}.png"))
        })
        .collect();
    let found: BTreeSet<String> = pngs
        .iter()
        .filter_map(|png| Some(png.file_name()?.to_string_lossy().into_owned()))
        .collect();
    let missing: Vec<&str> = expected.difference(&found).map(String::as_str).collect();
    let unlisted: Vec<&str> = found.difference(&expected).map(String::as_str).collect();
    if !missing.is_empty() {
        return Err(format!(
            "visual capture in {} is missing expected scenes: {}",
            out.display(),
            missing.join(", ")
        )
        .into());
    }
    if !unlisted.is_empty() {
        return Err(format!(
            "visual capture in {} has scenes REQUIRED_SCENES does not list: {}. Fix: add them in crates/xtask/src/visual.rs, so losing one later fails",
            out.display(),
            unlisted.join(", ")
        )
        .into());
    }
    println!("Visual captures: {}", out.display());
    for png in pngs {
        println!("{}", png.display());
    }
    Ok(())
}
