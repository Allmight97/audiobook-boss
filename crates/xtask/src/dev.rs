use std::{
    env,
    ffi::OsString,
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    path::Path,
    process::{Command, Stdio},
};

use clap::{Arg, ArgMatches};

use crate::Result;

pub fn cli() -> clap::Command {
    clap::Command::new("dev")
        .about("Launch abb-app with native stderr capture")
        .arg(
            Arg::new("args")
                .last(true)
                .num_args(0..)
                .value_parser(clap::value_parser!(OsString)),
        )
}

pub fn run(root: &Path, matches: &ArgMatches) -> Result<()> {
    let dir = root.join(".logs/app");
    fs::create_dir_all(&dir)?;
    let mut log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("native.log"))?;
    let mut child = Command::new("cargo")
        .current_dir(root)
        .args(["run", "--locked", "-p", "abb-app", "--"])
        .args(matches.get_many::<OsString>("args").into_iter().flatten())
        .env(
            "RUST_LOG",
            env::var_os("RUST_LOG").unwrap_or_else(|| "info".into()),
        )
        .stderr(Stdio::piped())
        .spawn()?;
    let mut pipe = child.stderr.take().ok_or("missing cargo stderr")?;
    let result = tee(&mut pipe, &mut log);
    drop(pipe);
    let status = child.wait()?;
    result?;
    if !status.success() {
        return Err(format!("cargo run failed ({status})").into());
    }
    Ok(())
}

fn tee(pipe: &mut impl Read, log: &mut impl Write) -> io::Result<()> {
    let mut terminal = io::stderr().lock();
    let mut buf = [0; 8192];
    loop {
        let n = pipe.read(&mut buf)?;
        if n == 0 {
            return Ok(());
        }
        terminal.write_all(&buf[..n])?;
        log.write_all(&buf[..n])?;
    }
}
