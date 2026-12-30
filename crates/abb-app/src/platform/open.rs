use std::ffi::OsStr;
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenAction {
    Open,
    Reveal,
}

#[cfg(target_os = "macos")]
pub const REVEAL_ACTION: &str = "Show in Finder";
#[cfg(not(target_os = "macos"))]
pub const REVEAL_ACTION: &str = "Show in Folder";

#[cfg(target_os = "macos")]
pub fn open_command(target: &OsStr, action: OpenAction) -> Command {
    let mut command = Command::new("open");
    if action == OpenAction::Reveal {
        command.arg("-R");
    }
    command.arg(target);
    command
}

#[cfg(not(target_os = "macos"))]
pub fn open_command(target: &OsStr, action: OpenAction) -> Command {
    let shown = match action {
        OpenAction::Open => Path::new(target),
        OpenAction::Reveal => Path::new(target).parent().unwrap_or(Path::new(target)),
    };
    let mut command = Command::new("xdg-open");
    command.arg(shown);
    command
}

fn run(mut command: Command) -> Result<(), String> {
    let program = command.get_program().to_string_lossy().into_owned();
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("{program} did not start: {error}"))?;
    let label = program.clone();
    if let Err(error) = std::thread::Builder::new()
        .name("abb-open-reaper".into())
        .spawn(move || match child.wait() {
            Ok(status) if status.success() => {}
            Ok(status) => log::warn!("{label} exited with {status}"),
            Err(error) => log::warn!("Failed waiting for {label}: {error}"),
        })
    {
        log::warn!("Could not spawn reaper for {program}: {error}");
    }
    Ok(())
}

pub fn open_path(path: &Path) -> Result<(), String> {
    run(open_command(path.as_os_str(), OpenAction::Open))
}

pub fn reveal_path(path: &Path) -> Result<(), String> {
    run(open_command(path.as_os_str(), OpenAction::Reveal))
}

pub fn open_url(url: &str) -> Result<(), String> {
    let parsed = url::Url::parse(url).map_err(|error| format!("{url} is not a link: {error}"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(format!("ABB only opens web links, not {url}"));
    }
    run(open_command(OsStr::new(parsed.as_str()), OpenAction::Open))
}
