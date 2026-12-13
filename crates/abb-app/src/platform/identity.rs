use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};

pub const PRODUCTION_IDENTIFIER: &str = "com.audiobook-boss";
pub const PRODUCT_NAME: &str = "AudioBook Boss";
const IDENTIFIER_OVERRIDE: &str = "ABB_APP_IDENTIFIER";
const CHECKOUT_ID_LEN: usize = 12;
const DEV_NAME_ID_LEN: usize = 6;

pub const BUILD_REVISION: &str = env!("ABB_BUILD_REVISION");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchIdentity {
    pub identifier: String,
    pub product_name: String,
}

pub fn refuses_production_identity(debug_build: bool, identifier: &str) -> bool {
    debug_build && identifier == PRODUCTION_IDENTIFIER
}

pub fn production_identity_refusal() -> String {
    format!(
        "This development build carries the installed app's identity \
         ({PRODUCTION_IDENTIFIER}), so it would use your real settings, stored \
         credentials, and output folder. Unset {IDENTIFIER_OVERRIDE} or build \
         the release app."
    )
}

fn checkout_id(root: &str) -> String {
    let digest = Sha256::digest(root.as_bytes());
    let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    hex[..CHECKOUT_ID_LEN].to_string()
}

pub fn dev_identifier_for_root(root: &str) -> String {
    format!("{PRODUCTION_IDENTIFIER}.dev.{}", checkout_id(root))
}

fn dev_product_name(root: &str) -> String {
    format!(
        "{PRODUCT_NAME} Dev {}",
        &checkout_id(root)[..DEV_NAME_ID_LEN]
    )
}

pub fn launch_identity(
    debug_build: bool,
    checkout_root: &Path,
    identifier_override: Option<String>,
) -> LaunchIdentity {
    let root = checkout_root.to_string_lossy();
    let product_name = if debug_build {
        dev_product_name(&root)
    } else {
        PRODUCT_NAME.to_string()
    };
    let identifier = identifier_override
        .filter(|identifier| !identifier.trim().is_empty())
        .unwrap_or_else(|| {
            if debug_build {
                dev_identifier_for_root(&root)
            } else {
                PRODUCTION_IDENTIFIER.to_string()
            }
        });
    LaunchIdentity {
        identifier,
        product_name,
    }
}

pub fn checkout_root() -> PathBuf {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest
        .join("../..")
        .canonicalize()
        .unwrap_or_else(|_| manifest.to_path_buf())
}

pub fn current_launch_identity() -> LaunchIdentity {
    launch_identity(
        cfg!(debug_assertions),
        &checkout_root(),
        std::env::var(IDENTIFIER_OVERRIDE).ok(),
    )
}

pub fn launch_run_id(unix_seconds: u64, pid: u32) -> String {
    format!("{unix_seconds}-{pid}")
}

pub fn current_run_id() -> String {
    let unix_seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    launch_run_id(unix_seconds, std::process::id())
}

pub fn window_title(identifier: &str, product_name: &str, revision: &str) -> Option<String> {
    (identifier != PRODUCTION_IDENTIFIER)
        .then(|| format!("{product_name} [{identifier} · {revision}]"))
}
