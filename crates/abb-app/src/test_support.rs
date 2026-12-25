use std::path::{Path, PathBuf};
use std::rc::Rc;

use abb_engine::session::{OutputPreview, SessionIntent, SessionReply};
use abb_engine::EngineEvent;
use gpui::{AppContext as _, Entity, TestAppContext};

use crate::bridge::{BridgeConfig, EngineBridge};
use crate::link::SessionLink;

mod drawn;
pub use drawn::{recording, silent_text};

pub struct Rig {
    pub link: SessionLink,
    pub folder: tempfile::TempDir,
}

pub fn bridge(folder: &Path) -> Rc<EngineBridge> {
    Rc::new(
        EngineBridge::start(BridgeConfig {
            cache_dir: folder.join("cache"),
            config_dir: folder.join("config"),
            app_identifier: "com.audiobook-boss.app-test".into(),
        })
        .expect("the engine starts"),
    )
}

pub fn rig(cx: &mut TestAppContext) -> Rig {
    *cx = TestAppContext::build_with_text_system(
        cx.dispatcher.clone(),
        cx.test_function_name(),
        recording(std::sync::Arc::new(gpui::NoopTextSystem)),
    );
    cx.executor().allow_parking();
    let folder = tempfile::TempDir::new().expect("temp dir");
    let bridge = bridge(folder.path());
    let link = cx.update(|cx| SessionLink::new(bridge, cx).expect("the first snapshot"));
    Rig { link, folder }
}

impl Rig {
    pub fn submit_collision(&self) {
        let [first, second] = ["Collision Book", "Second Clash"];
        let _ = self.import(&[self.wav(first)]);
        let out_dir = self.folder.path().join("out");
        std::fs::create_dir_all(&out_dir).expect("out dir");
        let directory = out_dir.to_string_lossy().into_owned();
        let reply = self.reply(SessionIntent::SetOutputDirectory { directory });
        if let Some(OutputPreview::Path { path }) = reply.update.output.as_ref().map(|o| &o.preview)
        {
            for target in [path.clone(), path.replace(first, second)] {
                let target = Path::new(&target);
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent).expect("target parent");
                }
                std::fs::write(target, b"existing").expect("existing output");
            }
        }
        let _ = self.import(&[self.wav(second)]);
        let _ = self.reply(SessionIntent::Submit);
        self.settle();
    }

    pub fn wav(&self, name: &str) -> PathBuf {
        let path = self.folder.path().join(format!("{name}.wav"));
        abb_test_fixtures::wav::write_wav(&path, 1, Some(name), Some("Narrator"));
        path
    }

    pub fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.folder.path().join(name);
        std::fs::write(&path, bytes).expect("test file");
        path
    }

    pub fn reply(&self, intent: SessionIntent) -> SessionReply {
        let bridge = &self.link.bridge;
        bridge.block_on(bridge.begin_session(intent).finish())
    }

    pub fn binding(&self) -> u64 {
        self.link
            .bridge
            .session_snapshot()
            .metadata
            .expect("metadata")
            .binding
    }

    pub fn settle(&self) {
        self.link.bridge.wait_until_settled();
    }

    pub fn drain(&self, cx: &mut TestAppContext) {
        self.settle();
        cx.update(|cx| self.link.drain_events(cx));
    }

    pub fn events(&self) -> Vec<EngineEvent> {
        self.settle();
        std::iter::from_fn(|| self.link.bridge.next_event()).collect()
    }

    pub fn import(&self, paths: &[PathBuf]) -> SessionReply {
        let paths = paths
            .iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect();
        let reply = self.reply(SessionIntent::Import { paths });
        self.settle();
        reply
    }
}

pub fn notifications<T: 'static>(
    entity: &Entity<T>,
    cx: &mut TestAppContext,
) -> Rc<std::cell::Cell<usize>> {
    let count = Rc::new(std::cell::Cell::new(0));
    let seen = Rc::clone(&count);
    cx.update(|cx| {
        cx.observe(entity, move |_, _| seen.set(seen.get() + 1))
            .detach();
    });
    count
}

pub fn settled_cover(
    cache: &Entity<crate::ui::cover_cache::CoverCache>,
    address: &str,
    cx: &mut TestAppContext,
) -> Option<crate::ui::cover_cache::CoverEntry> {
    use crate::ui::cover_cache::CoverEntry;
    for _ in 0..500 {
        cx.run_until_parked();
        let entry = cache.read_with(cx, |cache, _| cache.entry(address).cloned());
        if entry != Some(CoverEntry::Loading) {
            return entry;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    Some(CoverEntry::Loading)
}

pub fn open_workspace(
    rig: &Rig,
    cx: &mut TestAppContext,
) -> (
    Entity<crate::workspace::WorkspaceView>,
    gpui::VisualTestContext,
) {
    cx.update(|cx| {
        gpui_base::init(cx);
        crate::shell::bind_keys(cx);
    });
    let link = rig.link.clone();
    let window = cx.add_window(|window, cx| {
        let workspace = cx.new(|cx| crate::workspace::WorkspaceView::new(link, window, cx));
        gpui_base::Root::new(workspace, window, cx)
    });
    let view = window
        .read_with(cx, |root, _| root.view().clone().downcast())
        .expect("the window")
        .expect("the workspace view");
    let cx = gpui::VisualTestContext::from_window(window.into(), cx);
    cx.run_until_parked();
    (view, cx)
}

pub fn settle_view(rig: &Rig, cx: &mut gpui::VisualTestContext) {
    for _ in 0..4 {
        cx.run_until_parked();
        rig.settle();
        cx.update(|_, cx| rig.link.drain_events(cx));
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_drivable(cx);
}

fn assert_drivable(cx: &mut gpui::VisualTestContext) {
    cx.run_until_parked();
    assert_eq!(
        unreachable_controls(&Tree::read(cx)),
        Vec::<String>::new(),
        "every control has a role and a readable name an agent can find"
    );
    assert_eq!(
        silent_text(cx),
        Vec::<String>::new(),
        "every word on screen is readable in the accessibility tree"
    );
    let tree = Tree::read(cx);
    let clickable = tree
        .nodes
        .iter()
        .filter(|node| node.accepts("Click") && node.role != "ComboBox");
    let pressable = cx.update(crate::ui::press::pressable_count);
    assert_eq!(
        clickable.count(),
        pressable,
        "every control except a menu button, which opens directly, is pressed through ui::press"
    );
}

pub fn press_as_agent(cx: &mut gpui::VisualTestContext, selector: &'static str) {
    let bounds = cx.debug_bounds(selector).expect(selector);
    cx.update(|window, cx| crate::ui::press::press_at(bounds, window, cx));
    cx.run_until_parked();
}

#[derive(Clone, Debug)]
pub struct Node {
    pub role: String,
    pub name: String,
    pub value: String,
    pub placeholder: String,
    pub description: String,
    pub selected: bool,
    pub expanded: Option<bool>,
    pub place: Option<(u64, u64)>,
    pub actions: Vec<String>,
    pub source: String,
}

#[derive(Debug)]
pub struct Tree {
    pub nodes: Vec<Node>,
    pub tab_stops: usize,
    pub frame: u64,
}

impl Tree {
    pub fn read(cx: &mut gpui::VisualTestContext) -> Self {
        cx.simulate_accessibility_activation();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        Self::last_drawn(cx)
    }

    pub fn last_drawn(cx: &mut gpui::VisualTestContext) -> Self {
        let json = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .expect("an accessibility tree");
        let tree: serde_json::Value = serde_json::from_str(&json).expect("tree JSON");
        let nodes = tree["nodes"].as_object().expect("nodes").values();
        Self {
            nodes: nodes.map(Node::parse).collect(),
            tab_stops: tree["frame"]["tab_stop_count"]
                .as_u64()
                .and_then(|count| usize::try_from(count).ok())
                .expect("a tab stop count"),
            frame: tree["frame"]["frame_number"].as_u64().expect("a frame"),
        }
    }

    pub fn find(&self, role: &str, name: &str) -> Option<&Node> {
        self.nodes
            .iter()
            .find(|node| node.role == role && node.name == name)
    }

    pub fn says(&self, text: &str) -> bool {
        self.nodes.iter().any(|node| node.value.contains(text))
    }
}

impl Node {
    fn parse(node: &serde_json::Value) -> Self {
        let aria = &node["aria"];
        let text = |value: &serde_json::Value| value.as_str().unwrap_or_default().to_string();
        Self {
            role: text(&aria["role"]),
            name: text(&aria["label"]),
            value: text(&aria["value"]),
            placeholder: text(&aria["placeholder"]),
            description: text(&aria["description"]),
            selected: aria["selected"].as_bool().unwrap_or_default(),
            expanded: aria["expanded"].as_bool(),
            place: aria["position_in_set"]
                .as_u64()
                .zip(aria["size_of_set"].as_u64()),
            actions: aria["on_action"]
                .as_array()
                .map(|actions| actions.iter().map(text).collect())
                .unwrap_or_default(),
            source: format!("{} {}", node["element_id"], node["source_location"]),
        }
    }

    fn accepts(&self, action: &str) -> bool {
        self.actions.iter().any(|offered| offered == action)
    }
}

const CONTROLS: [&str; 11] = [
    "Button",
    "CheckBox",
    "ComboBox",
    "Link",
    "ListBoxOption",
    "MultilineTextInput",
    "PasswordInput",
    "RadioButton",
    "Switch",
    "Tab",
    "TextInput",
];

pub fn unreachable_controls(tree: &Tree) -> Vec<String> {
    let controls: Vec<&Node> = tree
        .nodes
        .iter()
        .filter(|node| {
            CONTROLS.contains(&node.role.as_str())
                || node.accepts("Click")
                || node.accepts("SetValue")
        })
        .collect();
    let mut found: Vec<String> = controls
        .iter()
        .filter(|node| !node.name.chars().any(char::is_alphanumeric))
        .map(|node| format!("unnamed {} {:?} at {}", node.role, node.name, node.source))
        .collect();
    let mut seen = std::collections::HashSet::new();
    found.extend(
        controls
            .iter()
            .filter(|node| !seen.insert((&node.role, &node.name)))
            .map(|node| format!("repeated {} {:?} at {}", node.role, node.name, node.source)),
    );
    let focusable = tree
        .nodes
        .iter()
        .filter(|node| node.accepts("Focus"))
        .count();
    if focusable < tree.tab_stops {
        found.push(format!(
            "{} of {} tab stops are missing from the tree",
            tree.tab_stops - focusable,
            tree.tab_stops
        ));
    }
    found
}

pub fn shows(cx: &mut gpui::VisualTestContext, selector: &'static str) -> bool {
    assert_drivable(cx);
    cx.debug_bounds(selector).is_some()
}

pub fn click_with(
    rig: &Rig,
    cx: &mut gpui::VisualTestContext,
    selector: &'static str,
    modifiers: gpui::Modifiers,
) {
    cx.run_until_parked();
    let bounds = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is not shown"));
    cx.simulate_click(bounds.center(), modifiers);
    settle_view(rig, cx);
}

pub fn click(rig: &Rig, cx: &mut gpui::VisualTestContext, selector: &'static str) {
    click_with(rig, cx, selector, gpui::Modifiers::none());
}

pub fn primary(key: &str) -> String {
    if cfg!(target_os = "macos") {
        format!("cmd-{key}")
    } else {
        format!("ctrl-{key}")
    }
}

pub fn press(cx: &mut gpui::VisualTestContext, key: &'static str) {
    let keystroke = gpui::Keystroke::parse(key).expect("a keystroke");
    cx.simulate_event(gpui::KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.simulate_event(gpui::KeyUpEvent { keystroke });
    cx.run_until_parked();
}
