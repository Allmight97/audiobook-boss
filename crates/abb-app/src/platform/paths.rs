use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathOs {
    MacOs,
    Linux,
}

impl PathOs {
    pub const CURRENT: Self = if cfg!(target_os = "macos") {
        Self::MacOs
    } else {
        Self::Linux
    };
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    pub config_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub log_dir: PathBuf,
    pub keychain_service: String,
}

fn xdg_or(xdg: Option<PathBuf>, home: &std::path::Path, fallback: &[&str]) -> PathBuf {
    xdg.filter(|path| path.is_absolute()).unwrap_or_else(|| {
        fallback
            .iter()
            .fold(home.to_path_buf(), |path, part| path.join(part))
    })
}

pub fn app_paths_for(
    os: PathOs,
    identifier: &str,
    home: Option<PathBuf>,
    xdg_config: Option<PathBuf>,
    xdg_cache: Option<PathBuf>,
    xdg_data: Option<PathBuf>,
) -> Option<AppPaths> {
    let home = home?;
    let (config, cache, log_dir) = match os {
        PathOs::MacOs => {
            let library = home.join("Library");
            (
                library.join("Application Support"),
                library.join("Caches"),
                library.join("Logs").join(identifier),
            )
        }
        PathOs::Linux => (
            xdg_or(xdg_config, &home, &[".config"]),
            xdg_or(xdg_cache, &home, &[".cache"]),
            xdg_or(xdg_data, &home, &[".local", "share"])
                .join(identifier)
                .join("logs"),
        ),
    };
    Some(AppPaths {
        config_dir: config.join(identifier),
        cache_dir: cache.join(identifier),
        log_dir,
        keychain_service: format!("{identifier}.remote-source"),
    })
}

pub fn current_app_paths(identifier: &str) -> Option<AppPaths> {
    let var = |name: &str| std::env::var_os(name).map(PathBuf::from);
    app_paths_for(
        PathOs::CURRENT,
        identifier,
        dirs::home_dir(),
        var("XDG_CONFIG_HOME"),
        var("XDG_CACHE_HOME"),
        var("XDG_DATA_HOME"),
    )
}
