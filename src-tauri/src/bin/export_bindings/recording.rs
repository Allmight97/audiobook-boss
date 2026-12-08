use std::path::{Path, PathBuf};
use std::sync::Arc;

use abb_engine::{DiscardEvents, Engine, EngineConfig};
use serde_json::{Map, Value};

pub struct FixtureEngine {
    pub engine: Engine,
    pub root: PathBuf,
}

impl FixtureEngine {
    pub fn start(name: &str, settings_toml: Option<&str>) -> Self {
        let root = std::env::temp_dir().join(format!(
            "abb-contract-fixture-{}-{name}",
            std::process::id()
        ));
        #[expect(
            clippy::let_underscore_must_use,
            reason = "the fixture folder is usually absent before a run"
        )]
        let _ = std::fs::remove_dir_all(&root);
        if let Some(toml) = settings_toml {
            std::fs::create_dir_all(root.join("config"))
                .expect("failed to create the config folder");
            std::fs::write(root.join("config/settings.toml"), toml)
                .expect("failed to write settings.toml");
        }
        let engine = Engine::start(EngineConfig {
            cache_dir: root.join("cache"),
            config_dir: root.join("config"),
            app_identifier: "com.audiobook-boss.contract-fixture".into(),
            events: Arc::new(DiscardEvents),
        })
        .expect("failed to start the fixture engine");
        Self { engine, root }
    }

    pub fn finish(self) {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "shutdown outcome is not part of the recorded fixture"
        )]
        let _ = tauri::async_runtime::block_on(self.engine.shutdown());
        drop(self.engine);
        #[expect(
            clippy::let_underscore_must_use,
            reason = "best-effort removal of the fixture folder"
        )]
        let _ = std::fs::remove_dir_all(self.root);
    }
}

pub fn write_fixture(fixtures: &Path, name: &str, value: &Value) {
    std::fs::create_dir_all(fixtures).expect("failed to create the fixtures folder");
    let mut text = serde_json::to_string_pretty(value).expect("fixture serializes");
    text.push('\n');
    std::fs::write(fixtures.join(name), text)
        .unwrap_or_else(|error| panic!("failed to write {name}: {error}"));
}

pub fn export_fresh(fixtures: &Path) {
    let fixture = FixtureEngine::start("fresh", None);
    let mut normalizer = Normalizer::new(&fixture.root);
    let mut settings = serde_json::to_value(tauri::async_runtime::block_on(
        fixture.engine.settings_snapshot(),
    ))
    .expect("settings snapshot serializes");
    normalizer.apply(&mut settings);
    write_fixture(fixtures, "settings-fresh.json", &settings);
    let mut session = serde_json::to_value(fixture.engine.session_snapshot())
        .expect("session snapshot serializes");
    normalizer.apply(&mut session);
    write_fixture(fixtures, "session-fresh.json", &session);
    fixture.finish();
}

pub struct Normalizer {
    roots: Vec<(String, String)>,
    titles: Vec<String>,
}

const MACHINE_JOBS: u64 = 4;
const IO_ERROR_MESSAGE: &str = "IO operation failed: <operating system error>";

impl Normalizer {
    pub fn new(root: &Path) -> Self {
        let mut spellings = Vec::new();
        if let Ok(canonical) = root.canonicalize() {
            spellings.push(canonical.to_string_lossy().into_owned());
        }
        spellings.push(root.to_string_lossy().into_owned());
        let roots = spellings
            .into_iter()
            .flat_map(|spelling| {
                [
                    (encode_component(&spelling), encode_component("/fixture")),
                    (spelling, "/fixture".to_string()),
                ]
            })
            .collect();
        Self {
            roots,
            titles: Vec::new(),
        }
    }

    pub fn apply(&mut self, value: &mut Value) {
        self.register_titles(value);
        self.rewrite(value);
    }

    pub fn real_title_ids(&self) -> &[String] {
        &self.titles
    }

    fn register_titles(&mut self, value: &Value) {
        let Some(Value::Array(titles)) = value.pointer("/titles/titles") else {
            return;
        };
        let ids = titles.iter().flat_map(|title| {
            let sources = title["sources"].as_array().into_iter().flatten();
            std::iter::once(&title["anchor"])
                .chain(sources.map(|source| &source["file"]))
                .filter_map(|file| file["inputId"].as_str())
        });
        for id in ids {
            if !self.titles.iter().any(|known| known == id) {
                self.titles.push(id.to_string());
            }
        }
    }

    fn rewrite(&self, value: &mut Value) {
        match value {
            Value::String(text) => *text = self.rewrite_text(text),
            Value::Array(items) => {
                for item in items {
                    self.rewrite(item);
                }
            }
            Value::Object(map) => {
                pin_machine_values(map);
                let entries: Vec<(String, Value)> = std::mem::take(map).into_iter().collect();
                for (key, mut entry) in entries {
                    let key = self.rewrite_text(&key);
                    self.rewrite(&mut entry);
                    map.insert(key, entry);
                }
            }
            Value::Null | Value::Bool(_) | Value::Number(_) => {}
        }
    }

    fn rewrite_text(&self, text: &str) -> String {
        if is_uuid(text) {
            let position = self
                .titles
                .iter()
                .position(|known| known == text)
                .unwrap_or_else(|| {
                    panic!("title id {text} is in a snapshot but not in a titles list")
                });
            return format!("title-{}", position + 1);
        }
        self.roots
            .iter()
            .fold(text.to_string(), |text, (root, fixture)| {
                text.replace(root, fixture)
            })
    }
}

fn pin_machine_values(map: &mut Map<String, Value>) {
    if map.get("code") == Some(&Value::from("io_error")) && map.contains_key("detail") {
        map.insert("detail".into(), Value::from(""));
        map.insert("message".into(), Value::from(IO_ERROR_MESSAGE));
    }
    if map.contains_key("aacAtAvailable") {
        map.insert("aacAtAvailable".into(), Value::Bool(true));
    }
    if map.get("encoder") == Some(&Value::from("aac_at")) && map.contains_key("available") {
        map.insert("available".into(), Value::Bool(true));
    }
    if map.contains_key("sourceFingerprint") {
        map.insert("sourceFingerprint".into(), Value::from("fixture"));
    }
    if map.contains_key("autoEffective") {
        map.insert("autoEffective".into(), Value::from(MACHINE_JOBS));
    }
    if map.contains_key("effective")
        && map.get("preference") == Some(&serde_json::json!({"mode": "auto"}))
    {
        map.insert("effective".into(), Value::from(MACHINE_JOBS));
    }
}

fn encode_component(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')' => char::from(byte).to_string(),
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

fn is_uuid(text: &str) -> bool {
    text.len() == 36
        && text.char_indices().all(|(index, character)| match index {
            8 | 13 | 18 | 23 => character == '-',
            _ => character.is_ascii_hexdigit(),
        })
}
