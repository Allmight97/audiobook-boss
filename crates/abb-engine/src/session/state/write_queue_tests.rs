use std::collections::HashSet;
use std::path::PathBuf;

use super::{SaveItem, WriteQueue};
use abb_media_pipeline::metadata::MetadataIntentPatch;

fn item(name: &str) -> SaveItem {
    SaveItem {
        path: PathBuf::from(name),
        patch: MetadataIntentPatch::default(),
        revision: 1,
    }
}

#[test]
fn a_save_is_running_exactly_while_it_holds_a_file() {
    let mut queue = WriteQueue::default();
    let routing = queue.route(vec![item("/a.m4b")], &HashSet::new(), |_| false);
    assert_eq!(routing.immediate.len(), 1);
    assert!(queue.save_running());
    assert!(queue.is_writing());

    queue.release(&[PathBuf::from("/a.m4b")]);

    assert!(!queue.save_running());
    assert!(!queue.is_writing());
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct QueueModelKey {
    in_use: bool,
    accepted: u64,
    disk: u64,
    immediate_rev: Option<u64>,
    deferred_writing: Option<u64>,
    deferred_waiting: Option<u64>,
    deferred_failed: Option<u64>,
}

fn queue_item(revision: u64) -> SaveItem {
    SaveItem {
        path: PathBuf::from("/book.m4b"),
        patch: MetadataIntentPatch::default(),
        revision,
    }
}

fn rebuild_queue(key: &QueueModelKey) -> WriteQueue {
    let path = PathBuf::from("/book.m4b");
    let mut queue = WriteQueue::default();
    if key.immediate_rev.is_some() {
        let routing = queue.route(
            vec![queue_item(key.immediate_rev.unwrap_or(0))],
            &HashSet::new(),
            |_| false,
        );
        assert_eq!(routing.immediate.len(), 1);
    }
    if let Some(rev) = key.deferred_failed {
        let mut busy = HashSet::new();
        busy.insert(path.clone());
        let _ = queue.route(vec![queue_item(rev)], &busy, |_| false);
        if key.immediate_rev.is_none() {
            let ready = queue.take_ready(&HashSet::new());
            assert_eq!(ready.len(), 1);
            queue.finish_write(&ready[0], false);
        }
    }
    if let Some(rev) = key.deferred_writing {
        let mut busy = HashSet::new();
        busy.insert(path.clone());
        let _ = queue.route(vec![queue_item(rev)], &busy, |_| false);
        let ready = queue.take_ready(&HashSet::new());
        assert_eq!(ready.len(), 1);
    }
    if let Some(rev) = key.deferred_waiting {
        let mut busy = HashSet::new();
        busy.insert(path);
        let _ = queue.route(vec![queue_item(rev)], &busy, |_| false);
    }
    queue
}

fn snapshot_key(
    queue: &WriteQueue,
    in_use: bool,
    accepted: u64,
    disk: u64,
    immediate_rev: Option<u64>,
) -> QueueModelKey {
    let mut deferred_writing = None;
    let mut deferred_waiting = None;
    let mut deferred_failed = None;
    for write in &queue.deferred {
        match write.phase {
            super::DeferredPhase::Writing => deferred_writing = Some(write.item.revision),
            super::DeferredPhase::Waiting => deferred_waiting = Some(write.item.revision),
            super::DeferredPhase::Failed => deferred_failed = Some(write.item.revision),
        }
    }
    QueueModelKey {
        in_use,
        accepted,
        disk,
        immediate_rev,
        deferred_writing,
        deferred_waiting,
        deferred_failed,
    }
}

fn expand_queue_state(key: &QueueModelKey) -> Vec<QueueModelKey> {
    let path = PathBuf::from("/book.m4b");
    let mut in_use_set = HashSet::new();
    if key.in_use {
        in_use_set.insert(path.clone());
    }
    let mut nexts = Vec::new();

    if !key.in_use && key.immediate_rev.is_none() && key.deferred_writing.is_none() {
        let mut started = key.clone();
        started.in_use = true;
        nexts.push(started);
    }
    if key.in_use {
        let mut stopped = key.clone();
        stopped.in_use = false;
        nexts.push(stopped);
    }

    if key.accepted < 3 {
        let mut q = rebuild_queue(key);
        let rev = key.accepted + 1;
        let routing = q.route(vec![queue_item(rev)], &in_use_set, |_| false);
        let imm = if let Some(item) = routing.immediate.first() {
            assert!(!key.in_use, "must never start immediate write while in_use");
            assert!(key.immediate_rev.is_none());
            assert!(key.deferred_writing.is_none());
            assert!(key.deferred_waiting.is_none());
            Some(item.revision)
        } else {
            key.immediate_rev
        };
        nexts.push(snapshot_key(&q, key.in_use, rev, key.disk, imm));
    }

    if let Some(imm_rev) = key.immediate_rev {
        let mut q = rebuild_queue(key);
        assert!(
            imm_rev >= key.disk,
            "immediate write regressed disk revision"
        );
        q.release(std::slice::from_ref(&path));
        nexts.push(snapshot_key(&q, key.in_use, key.accepted, imm_rev, None));
    }

    {
        let mut q = rebuild_queue(key);
        let ready = q.take_ready(&in_use_set);
        if !ready.is_empty() {
            assert!(!key.in_use, "take_ready must never start while in_use");
            assert!(key.immediate_rev.is_none());
            assert_eq!(ready.len(), 1);
            nexts.push(snapshot_key(&q, key.in_use, key.accepted, key.disk, None));
        }
    }

    if let Some(w_rev) = key.deferred_writing {
        for ok in [true, false] {
            let mut q = rebuild_queue(key);
            if ok {
                assert!(
                    w_rev >= key.disk,
                    "deferred write regressed disk: w_rev={w_rev} < disk={}",
                    key.disk
                );
            }
            q.finish_write(&queue_item(w_rev), ok);
            let next_disk = if ok { w_rev } else { key.disk };
            nexts.push(snapshot_key(
                &q,
                key.in_use,
                key.accepted,
                next_disk,
                key.immediate_rev,
            ));
        }
    }

    nexts
}

#[test]
fn bfs_model_proves_write_queue_never_regresses_revision_or_writes_while_in_use() {
    use std::collections::VecDeque;

    let init = QueueModelKey {
        in_use: false,
        accepted: 0,
        disk: 0,
        immediate_rev: None,
        deferred_writing: None,
        deferred_waiting: None,
        deferred_failed: None,
    };
    let mut visited = HashSet::new();
    let mut queue = VecDeque::new();
    visited.insert(init.clone());
    queue.push_back(init);

    let mut transitions = 0usize;
    while let Some(state) = queue.pop_front() {
        assert!(state.disk <= state.accepted);
        if state.in_use {
            assert!(state.immediate_rev.is_none());
            assert!(state.deferred_writing.is_none());
        }
        for next in expand_queue_state(&state) {
            transitions += 1;
            if visited.insert(next.clone()) {
                queue.push_back(next);
            }
        }
    }

    assert!(visited.len() >= 40, "explored {} states", visited.len());
    assert!(transitions >= 90, "explored {} transitions", transitions);
}
