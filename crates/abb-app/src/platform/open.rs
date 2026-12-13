use std::ffi::OsStr;
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenAction {
    Open,
    Reveal,
}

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
    match command.status() {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(format!("{program} exited with {status}")),
        Err(error) => Err(format!("{program} did not start: {error}")),
    }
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
