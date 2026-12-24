use std::{
    env, fs,
    fs::File,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread::sleep,
    time::Duration,
};

use regex::Regex;
use serde::Deserialize;
use serde_json::{json, Value};

use super::tools::{ensure, Harness};
use crate::Result;

const APP_LOG_FILTER: &str =
    "abb_app=info,abb_engine=info,abb_media_pipeline=info,encoding_run=info";
const LANDMARKS: [&str; 4] = [
    "Import",
    "Save All Changes",
    "Start Processing",
    "Work Center",
];

pub(super) fn smoke_identifier(pid: u32) -> String {
    format!("com.audiobook-boss.dev.smoke-{pid}")
}

pub(super) fn smoke_env(pid: u32, evidence: &Path) -> Vec<(&'static str, String)> {
    vec![
        ("RUST_LOG", APP_LOG_FILTER.to_owned()),
        ("ABB_APP_IDENTIFIER", smoke_identifier(pid)),
        (
            "ABB_LOG_DIR",
            evidence.join("app-logs").to_string_lossy().into_owned(),
        ),
    ]
}

pub(super) fn disposable_dirs(home: &Path, identifier: &str) -> Vec<PathBuf> {
    let library = home.join("Library");
    vec![
        library.join("Application Support").join(identifier),
        library.join("Caches").join(identifier),
    ]
}

#[derive(Debug, Deserialize)]
pub(super) struct Permissions {
    #[serde(default)]
    pub daemon_running: bool,
    #[serde(default)]
    pub accessibility: bool,
}

pub(super) fn check_permissions(json: &str) -> Result<()> {
    let perms: Permissions = serde_json::from_str(json)?;
    ensure(perms.daemon_running, || {
        "cua-driver daemon is not running".into()
    })?;
    ensure(perms.accessibility, || {
        "cua-driver lacks macOS Accessibility permission".into()
    })
}

pub(super) fn main_window(json: &str) -> Option<u64> {
    let data: Value = serde_json::from_str(json).ok()?;
    data.get("windows")?.as_array()?.iter().find_map(|window| {
        let size = |axis: &str| {
            window
                .pointer(&format!("/bounds/{axis}"))
                .and_then(Value::as_f64)
                .unwrap_or_default()
        };
        let indicator =
            window.get("kind").and_then(Value::as_str) == Some("window_sharing_indicator");
        let id = window.get("window_id").and_then(Value::as_u64)?;
        (!indicator && size("width") > 100.0 && size("height") > 100.0).then_some(id)
    })
}

pub(super) fn button_token(state: &Value, label: &Regex) -> Option<String> {
    let role = Regex::new("(?i)button").ok()?;
    state
        .get("elements")?
        .as_array()?
        .iter()
        .find_map(|element| {
            let text = |key: &str| element.get(key).and_then(Value::as_str).unwrap_or_default();
            let joined = ["title", "name", "label", "description"]
                .map(text)
                .join(" ");
            let is_button = role.is_match(
                &element
                    .get("role")
                    .map(Value::to_string)
                    .unwrap_or_default(),
            );
            (label.is_match(&joined) && is_button)
                .then(|| element.get("element_token")?.as_str().map(str::to_owned))
                .flatten()
        })
}

pub(super) fn screen_locked(state: &Value) -> bool {
    state
        .get("degraded_reason")
        .and_then(Value::as_str)
        .is_some_and(|reason| reason.starts_with("screen_locked"))
}

pub(super) fn named<'a>(state: &'a Value, name: &str) -> Option<&'a Value> {
    state.get("elements")?.as_array()?.iter().find(|element| {
        ["title", "name", "label", "description"]
            .iter()
            .any(|key| element.get(key).and_then(Value::as_str) == Some(name))
    })
}

fn token_of(element: &Value) -> Option<String> {
    element.get("element_token")?.as_str().map(str::to_owned)
}

pub(super) fn missing_landmarks(state_text: &str) -> Vec<&'static str> {
    LANDMARKS
        .into_iter()
        .filter(|landmark| !state_text.contains(landmark))
        .collect()
}

struct Session<'a> {
    harness: &'a Harness,
    name: String,
    app: Child,
    pid: u32,
    window: u64,
    dirs: Vec<PathBuf>,
}

impl Session<'_> {
    fn cua(&self, tool: &str, args: Value, screenshot: Option<&Path>) -> Result<String> {
        cua_call(self.harness, tool, &args, screenshot)
    }

    fn target(&self, extra: Value) -> Value {
        let mut base = json!({ "session": self.name, "pid": self.pid, "window_id": self.window });
        if let (Some(base), Value::Object(extra)) = (base.as_object_mut(), extra) {
            base.extend(extra);
        }
        base
    }

    fn state(&self, evidence: &str, screenshot: &str) -> Result<(Value, String)> {
        let args = self.target(json!({ "tree_format": "elements", "max_elements": 1000 }));
        let text = self.cua(
            "get_window_state",
            args,
            Some(&self.harness.evidence(screenshot)),
        )?;
        fs::write(self.harness.evidence(evidence), &text)?;
        let state = serde_json::from_str(&text)?;
        ensure(!screen_locked(&state), || {
            "the Mac's screen is locked, which hides every window's controls; unlock it and run again".into()
        })?;
        Ok((state, text))
    }

    fn wait_for<T>(&self, what: &str, look: impl Fn(&Value) -> Option<T>) -> Result<T> {
        for _ in 0..10 {
            sleep(Duration::from_millis(500));
            let (state, _) = self.state("gui-smoke-latest.json", "gui-smoke-latest.png")?;
            if let Some(found) = look(&state) {
                return Ok(found);
            }
        }
        Err(format!("ABB did not show {what} (see gui-smoke-latest.json)").into())
    }

    fn click(&self, token: &str, evidence: &str) -> Result<()> {
        let text = self.cua(
            "click",
            self.target(json!({ "element_token": token })),
            None,
        )?;
        fs::write(self.harness.evidence(evidence), text)?;
        Ok(())
    }
}

impl Drop for Session<'_> {
    fn drop(&mut self) {
        let end = json!({ "session": self.name });
        if let Err(e) = cua_call(self.harness, "end_session", &end, None) {
            eprintln!("gui-smoke: end_session failed: {e}");
        }
        stop(&mut self.app);
        for dir in &self.dirs {
            if dir.exists() {
                if let Err(e) = fs::remove_dir_all(dir) {
                    eprintln!("gui-smoke: could not remove {}: {e}", dir.display());
                }
            }
        }
    }
}

fn stop(app: &mut Child) {
    if !matches!(app.try_wait(), Ok(None)) {
        return;
    }
    if let Err(e) = Command::new("kill")
        .args(["-TERM", &app.id().to_string()])
        .status()
    {
        eprintln!("gui-smoke: kill -TERM failed: {e}");
    }
    for _ in 0..10 {
        if !matches!(app.try_wait(), Ok(None)) {
            return;
        }
        sleep(Duration::from_millis(500));
    }
    if let Err(e) = app.kill() {
        eprintln!("gui-smoke: kill failed: {e}");
    }
    if let Err(e) = app.wait() {
        eprintln!("gui-smoke: wait failed: {e}");
    }
}

fn cua_call(
    harness: &Harness,
    tool: &str,
    args: &Value,
    screenshot: Option<&Path>,
) -> Result<String> {
    let mut cmd = harness.command("cua-driver");
    cmd.args(["call", tool, &args.to_string()]);
    if let Some(path) = screenshot {
        cmd.arg("--screenshot-out-file").arg(path);
    }
    crate::output(&mut cmd)
}

fn test_bundle(harness: &Harness) -> Result<PathBuf> {
    if let Some(bundle) = env::var_os("ABB_TEST_BUNDLE").filter(|v| !v.is_empty()) {
        return Ok(bundle.into());
    }
    let matches = crate::bundle::cli().try_get_matches_from(["bundle", "--debug"])?;
    crate::bundle::run(&harness.root, &matches)?;
    let dir = harness.root.join("target/debug/bundle/macos");
    let prefix = format!("{} Dev ", crate::bundle::PRODUCT_NAME);
    let mut found: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
    for entry in fs::read_dir(&dir)? {
        let path = entry?.path();
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if name.starts_with(&prefix) && name.ends_with(".app") {
            found.push((fs::metadata(&path)?.modified()?, path));
        }
    }
    found.sort();
    found
        .pop()
        .map(|(_, path)| path)
        .ok_or_else(|| format!("no debug bundle in {}", dir.display()).into())
}

fn launch<'a>(harness: &'a Harness, app_bin: &Path) -> Result<Session<'a>> {
    let me = std::process::id();
    let identifier = smoke_identifier(me);
    let home = env::var_os("HOME").ok_or("HOME is not set")?;
    let log = File::create(harness.evidence("gui-smoke-app.log"))?;
    let app = Command::new(app_bin)
        .envs(smoke_env(me, &harness.evidence))
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log)
        .spawn()?;
    let pid = app.id();
    Ok(Session {
        harness,
        name: format!("abb-gui-smoke-{me}"),
        app,
        pid,
        window: 0,
        dirs: disposable_dirs(Path::new(&home), &identifier),
    })
}

fn wait_for_window(session: &mut Session) -> Result<()> {
    let mut last_error = String::from("none");
    for _ in 0..30 {
        ensure(matches!(session.app.try_wait(), Ok(None)), || {
            "test app exited early (see gui-smoke-app.log)".into()
        })?;
        match session.cua("list_windows", json!({ "pid": session.pid }), None) {
            Ok(text) => {
                if let Some(id) = main_window(&text) {
                    session.window = id;
                    return Ok(());
                }
            }
            Err(e) => last_error = e.to_string(),
        }
        sleep(Duration::from_millis(500));
    }
    Err(format!(
        "timed out waiting for ABB window (pid={}); last list_windows error: {last_error}",
        session.pid
    )
    .into())
}

fn find_metadata(session: &Session) -> Result<(String, String)> {
    let label = Regex::new("(?i)find metadata")?;
    let warm = session.target(json!({ "tree_format": "elements", "max_elements": 40 }));
    if let Err(e) = session.cua("get_window_state", warm, None) {
        eprintln!("gui-smoke: warm-up get_window_state failed: {e}");
    }
    for _ in 0..10 {
        sleep(Duration::from_millis(500));
        let (state, text) = session.state("gui-smoke-launch.json", "gui-smoke-launch.png")?;
        if let Some(token) = button_token(&state, &label) {
            return Ok((token, text));
        }
    }
    Err("the app accessibility tree did not expose Find Metadata button (see gui-smoke-launch.json)".into())
}

const LOOKUP_FIELD: &str = "Lookup title or ASIN";
const TYPED: &str = "Typed by the smoke test";

fn drive(session: &mut Session) -> Result<()> {
    wait_for_window(session)?;
    let (token, launch_text) = find_metadata(session)?;
    let missing = missing_landmarks(&launch_text);
    ensure(missing.is_empty(), || {
        format!("missing expected UI landmarks: {missing:?} (see gui-smoke-launch.json)")
    })?;
    session.click(&token, "gui-smoke-click-lookup.json")?;
    let lookup_field = || {
        session.wait_for("the lookup title field", |state| {
            named(state, LOOKUP_FIELD).and_then(token_of)
        })
    };
    session.click(&lookup_field()?, "gui-smoke-focus-lookup.json")?;
    let typing = json!({ "element_token": lookup_field()?, "text": TYPED });
    session.cua("type_text", session.target(typing), None)?;
    let close = session.wait_for("the typed lookup title", |state| {
        let typed = named(state, LOOKUP_FIELD)?.get("value")?.as_str()? == TYPED;
        typed.then(|| named(state, "Close").and_then(token_of))?
    })?;
    session.click(&close, "gui-smoke-close-lookup.json")?;
    session.wait_for("the closed lookup dialog", |state| {
        named(state, LOOKUP_FIELD).is_none().then_some(())
    })
}

pub(super) fn app_log_clean(text: &str) -> bool {
    !text.contains("panicked at") && !text.contains(" ERROR ")
}

pub(super) fn run(harness: &Harness, _log: &mut File) -> Result<()> {
    ensure(cfg!(target_os = "macos"), || {
        "gui-smoke requires macOS".into()
    })?;
    let perms = cua_call_raw(harness, &["permissions", "status", "--json"])
        .map_err(|e| format!("cua-driver is not usable: {e}"))?;
    fs::write(harness.evidence("gui-smoke-permissions.json"), &perms)?;
    check_permissions(&perms).map_err(|e| {
        format!("cua-driver preflight failed (see gui-smoke-permissions.json): {e}")
    })?;
    let bundle = test_bundle(harness)?;
    let app_bin = bundle.join("Contents/MacOS/abb-app");
    ensure(app_bin.is_file(), || {
        format!("test bundle binary not found: {}", app_bin.display())
    })?;
    {
        let mut session = launch(harness, &app_bin)?;
        drive(&mut session)?;
    }
    let app_log = fs::read_to_string(harness.evidence("gui-smoke-app.log"))?;
    ensure(app_log_clean(&app_log), || {
        "unexpected panic or ERROR in gui-smoke-app.log".into()
    })
}

fn cua_call_raw(harness: &Harness, args: &[&str]) -> Result<String> {
    crate::output(harness.command("cua-driver").args(args))
}
