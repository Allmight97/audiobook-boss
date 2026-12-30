use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Write};
use std::path::Path;

pub const CURRENT_LOG: &str = "abb.log";
pub const PREVIOUS_LOG: &str = "abb.previous.log";
pub const LAUNCH_LOCK: &str = "abb.log.lock";
pub const MAX_LOG_BYTES: u64 = 5 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rotation {
    EveryPrimaryLaunch,
    OverLimit,
}

impl Rotation {
    pub const CURRENT: Self = if cfg!(debug_assertions) {
        Self::EveryPrimaryLaunch
    } else {
        Self::OverLimit
    };

    fn wants(self, current: &Path) -> bool {
        let size = fs::metadata(current).map_or(0, |log| log.len());
        match self {
            Self::EveryPrimaryLaunch => size > 0,
            Self::OverLimit => size > MAX_LOG_BYTES,
        }
    }
}

pub struct LogFile {
    file: File,
    _primary_claim: Option<File>,
}

impl Write for LogFile {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.file.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

fn say_before_logger(message: std::fmt::Arguments<'_>) {
    #[expect(
        clippy::let_underscore_must_use,
        reason = "the logger does not exist yet and stderr is the only place to say so"
    )]
    let _ = writeln!(io::stderr(), "{message}");
}

fn claim_primary(dir: &Path) -> Option<File> {
    let claim = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join(LAUNCH_LOCK))
        .and_then(|lock| match lock.try_lock() {
            Ok(()) => Ok(Some(lock)),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(error)) => Err(error),
        });
    claim.unwrap_or_else(|error| {
        say_before_logger(format_args!(
            "Log launch lock failed, so ABB keeps adding to the current log: {error}"
        ));
        None
    })
}

#[expect(
    clippy::disallowed_methods,
    reason = "the previous log is disposable; a crash mid-rename loses only a log"
)]
pub fn open_log(dir: &Path, rotation: Rotation) -> io::Result<LogFile> {
    fs::create_dir_all(dir)?;
    let current = dir.join(CURRENT_LOG);
    let primary_claim = claim_primary(dir);
    if primary_claim.is_some() && rotation.wants(&current) {
        if let Err(error) = fs::rename(&current, dir.join(PREVIOUS_LOG)) {
            say_before_logger(format_args!(
                "Log rotation failed, so ABB keeps adding to the current log: {error}"
            ));
        }
    }
    let file = OpenOptions::new().create(true).append(true).open(current)?;
    Ok(LogFile {
        file,
        _primary_claim: primary_claim,
    })
}

pub const DEFAULT_LOG_FILTER: &str = "info,encoding_run=off";

pub struct StderrAndFile {
    file: LogFile,
}

impl StderrAndFile {
    pub fn new(file: LogFile) -> Self {
        Self { file }
    }
}

impl Write for StderrAndFile {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "stderr is a convenience copy; the log file write is the one reported"
        )]
        let _ = io::stderr().write_all(buf);
        self.file.write_all(buf)?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "stderr is a convenience copy; the log file flush is the one reported"
        )]
        let _ = io::stderr().flush();
        self.file.flush()
    }
}

pub fn init_logger(log_dir: Option<&Path>) {
    let mut builder = env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or(DEFAULT_LOG_FILTER),
    );
    let open_error = match log_dir
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no home folder"))
        .and_then(|dir| open_log(dir, Rotation::CURRENT))
    {
        Ok(file) => {
            builder.target(env_logger::Target::Pipe(Box::new(StderrAndFile::new(file))));
            None
        }
        Err(error) => Some(error),
    };
    builder.init();
    if let Some(error) = open_error {
        log::warn!("Log file unavailable, logging to stderr only: {error}");
    }
    let print_panic = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        log::error!("{panic}");
        print_panic(panic);
    }));
}
