use std::path::{Path, PathBuf};
use std::rc::Rc;

use abb_engine::session::{SessionIntent, SessionReply};
use abb_engine::EngineEvent;
use gpui::{Entity, TestAppContext};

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
