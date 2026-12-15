use std::path::{Path, PathBuf};
use std::rc::Rc;

use abb_engine::session::{OutputPreview, SessionIntent, SessionReply};
use abb_engine::EngineEvent;
use gpui::{AppContext as _, Entity, TestAppContext};

use crate::bridge::{BridgeConfig, EngineBridge};
use crate::link::SessionLink;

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
    cx.executor().allow_parking();
    let folder = tempfile::TempDir::new().expect("temp dir");
    let bridge = bridge(folder.path());
    let link = cx.update(|cx| SessionLink::new(bridge, cx).expect("the first snapshot"));
    Rig { link, folder }
}

impl Rig {
    pub fn submit_collision(&self) {
        let wav = self.wav("Collision Book");
        let _ = self.import(&[wav]);
        let out_dir = self.folder.path().join("out");
        std::fs::create_dir_all(&out_dir).expect("out dir");
        let directory = out_dir.to_string_lossy().into_owned();
        let reply = self.reply(SessionIntent::SetOutputDirectory { directory });
        if let Some(OutputPreview::Path { path }) = reply.update.output.as_ref().map(|o| &o.preview)
        {
            let target = Path::new(path);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent).expect("target parent");
            }
            std::fs::write(target, b"existing").expect("existing output");
        }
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
    cx.run_until_parked();
}

pub fn shows(cx: &mut gpui::VisualTestContext, selector: &'static str) -> bool {
    cx.run_until_parked();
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
