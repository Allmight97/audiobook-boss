use super::codec::{parse_and_verify_journal, ParsedJournal};
use super::planner::{
    capture_from_store, classify_target, plan_rollback, JournalStore, RollbackOp,
    TargetJournalMatch,
};
use crate::errors::{MediaError, Result};
use crate::metadata::mp4::writer::{ByteEdit, SurgicalPatch};
use std::collections::{HashSet, VecDeque};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct MemStore {
    cache: Vec<u8>,
    disk: Vec<u8>,
}

impl MemStore {
    fn new(initial: Vec<u8>) -> Self {
        Self {
            cache: initial.clone(),
            disk: initial,
        }
    }

    fn write_byte(&mut self, offset: usize, byte: u8) {
        if offset >= self.cache.len() {
            self.cache.resize(offset + 1, 0);
        }
        self.cache[offset] = byte;
    }

    fn crash_power_loss(&mut self) {
        self.cache = self.disk.clone();
    }

    fn flush_length_only_before_bytes(&mut self) {
        if self.cache.len() > self.disk.len() {
            self.disk.resize(self.cache.len(), 0);
        }
    }
}

impl JournalStore for MemStore {
    fn file_len(&mut self) -> Result<u64> {
        Ok(self.cache.len() as u64)
    }

    fn read_exact_at(&mut self, offset: u64, len: usize) -> Result<Vec<u8>> {
        let start = usize::try_from(offset).map_err(|_| MediaError::General("offset".into()))?;
        let end = start.saturating_add(len);
        if end > self.cache.len() {
            return Err(MediaError::General("eof".into()));
        }
        Ok(self.cache[start..end].to_vec())
    }

    fn write_all_at(&mut self, offset: u64, bytes: &[u8]) -> Result<()> {
        let start = usize::try_from(offset).map_err(|_| MediaError::General("offset".into()))?;
        let end = start.saturating_add(bytes.len());
        if end > self.cache.len() {
            self.cache.resize(end, 0);
        }
        self.cache[start..end].copy_from_slice(bytes);
        Ok(())
    }

    fn set_len(&mut self, len: u64) -> Result<()> {
        let len = usize::try_from(len).map_err(|_| MediaError::General("len".into()))?;
        self.cache.resize(len, 0);
        Ok(())
    }

    fn sync_all(&mut self) -> Result<()> {
        self.disk = self.cache.clone();
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Phase {
    Patching {
        step: usize,
    },
    Recovering {
        start_len: u64,
        start_class: TargetJournalMatch,
        op: usize,
        byte_idx: usize,
    },
    IdleClean,
    SetAside,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ModelState {
    store: MemStore,
    has_journal: bool,
    phase: Phase,
    crashes: u8,
}

#[derive(Debug, Clone)]
enum ForwardStep {
    WriteByte { offset: usize, byte: u8 },
    SetLen(usize),
    Sync,
    RemoveJournal,
}

fn forward_steps(original_len: usize, patch: &SurgicalPatch) -> Vec<ForwardStep> {
    let mut steps = Vec::new();
    for edit in &patch.edits {
        for (i, &byte) in edit.data.iter().enumerate() {
            steps.push(ForwardStep::WriteByte {
                offset: edit.offset as usize + i,
                byte,
            });
        }
    }
    if patch.final_len as usize != original_len {
        steps.push(ForwardStep::SetLen(patch.final_len as usize));
    }
    steps.push(ForwardStep::Sync);
    steps.push(ForwardStep::RemoveJournal);
    steps
}

fn expected_target_bytes(original: &[u8], patch: &SurgicalPatch) -> Vec<u8> {
    let mut expected = original.to_vec();
    for edit in &patch.edits {
        let start = edit.offset as usize;
        let end = start + edit.data.len();
        if end > expected.len() {
            expected.resize(end, 0);
        }
        expected[start..end].copy_from_slice(&edit.data);
    }
    expected.resize(patch.final_len as usize, 0);
    expected
}

fn step_patching(state: &ModelState, step: usize, fwd: &[ForwardStep]) -> Option<ModelState> {
    if step >= fwd.len() {
        return None;
    }
    let mut next = state.clone();
    match fwd[step] {
        ForwardStep::WriteByte { offset, byte } => {
            next.store.write_byte(offset, byte);
            next.phase = Phase::Patching { step: step + 1 };
        }
        ForwardStep::SetLen(len) => {
            next.store.set_len(len as u64).expect("set_len");
            next.phase = Phase::Patching { step: step + 1 };
        }
        ForwardStep::Sync => {
            next.store.sync_all().expect("sync");
            next.phase = Phase::Patching { step: step + 1 };
        }
        ForwardStep::RemoveJournal => {
            next.has_journal = false;
            next.phase = Phase::IdleClean;
        }
    }
    Some(next)
}

fn step_recovering(
    state: &ModelState,
    parsed: &ParsedJournal,
    start_len: u64,
    start_class: TargetJournalMatch,
    op: usize,
    byte_idx: usize,
) -> ModelState {
    let active_ops = plan_rollback(start_len, parsed, start_class);
    let mut next = state.clone();
    if op >= active_ops.len() {
        next.has_journal = false;
        next.phase = Phase::IdleClean;
        return next;
    }
    match active_ops[op] {
        RollbackOp::WriteExtent(idx) => {
            let extent = &parsed.extents[idx];
            if byte_idx < extent.pre_bytes.len() {
                next.store.write_byte(
                    extent.offset as usize + byte_idx,
                    extent.pre_bytes[byte_idx],
                );
                next.phase = if byte_idx + 1 == extent.pre_bytes.len() {
                    Phase::Recovering {
                        start_len,
                        start_class,
                        op: op + 1,
                        byte_idx: 0,
                    }
                } else {
                    Phase::Recovering {
                        start_len,
                        start_class,
                        op,
                        byte_idx: byte_idx + 1,
                    }
                };
            } else {
                next.phase = Phase::Recovering {
                    start_len,
                    start_class,
                    op: op + 1,
                    byte_idx: 0,
                };
            }
        }
        RollbackOp::SetLen(len) => {
            next.store.set_len(len).expect("set_len");
            next.phase = Phase::Recovering {
                start_len,
                start_class,
                op: op + 1,
                byte_idx: 0,
            };
        }
        RollbackOp::Sync => {
            next.store.sync_all().expect("sync");
            next.phase = Phase::Recovering {
                start_len,
                start_class,
                op: op + 1,
                byte_idx: 0,
            };
        }
    }
    next
}

fn explore_patch_crash_safety(
    original: Vec<u8>,
    patch: SurgicalPatch,
    max_crashes: u8,
    allow_weak_disk_len_before_data: bool,
) -> (usize, usize) {
    let mut init_store = MemStore::new(original.clone());
    let (parsed, encoded) =
        capture_from_store(&mut init_store, original.len() as u64, &patch).expect("capture");
    let reparsed = parse_and_verify_journal(&encoded).expect("round-trip journal");
    assert_eq!(reparsed, parsed);

    let target_expected = expected_target_bytes(&original, &patch);
    let fwd = forward_steps(original.len(), &patch);
    let init = ModelState {
        store: init_store,
        has_journal: true,
        phase: Phase::Patching { step: 0 },
        crashes: 0,
    };

    let mut visited = HashSet::new();
    let mut queue = VecDeque::new();
    visited.insert(init.clone());
    queue.push_back(init);

    let mut transitions = 0usize;
    let mut reached_double_crash_recovery = false;

    while let Some(state) = queue.pop_front() {
        assert_ne!(
            state.phase,
            Phase::SetAside,
            "own journal must never be set aside: {state:?}"
        );
        if !state.has_journal {
            assert!(
                state.store.disk == original || state.store.disk == target_expected,
                "durable disk corrupted after journal removed: disk={:?}, original={original:?}, target={target_expected:?}",
                state.store.disk
            );
            assert_eq!(
                state.store.cache, state.store.disk,
                "unsynced cache left after journal removed: {state:?}"
            );
        }

        let mut next_states = Vec::new();
        match state.phase {
            Phase::IdleClean | Phase::SetAside => {}
            Phase::Patching { step } => {
                if let Some(next) = step_patching(&state, step, &fwd) {
                    next_states.push(next);
                }
                if state.has_journal && state.crashes < max_crashes {
                    next_states.extend(crash_transitions(
                        &state,
                        &parsed,
                        allow_weak_disk_len_before_data,
                    ));
                }
            }
            Phase::Recovering {
                start_len,
                start_class,
                op,
                byte_idx,
            } => {
                next_states.push(step_recovering(
                    &state,
                    &parsed,
                    start_len,
                    start_class,
                    op,
                    byte_idx,
                ));
                if state.crashes < max_crashes {
                    reached_double_crash_recovery |= state.crashes >= 1;
                    next_states.extend(crash_transitions(
                        &state,
                        &parsed,
                        allow_weak_disk_len_before_data,
                    ));
                }
            }
        }

        for next in next_states {
            transitions += 1;
            if visited.insert(next.clone()) {
                queue.push_back(next);
            }
        }
    }

    if max_crashes >= 2 {
        assert!(reached_double_crash_recovery);
    }
    (visited.len(), transitions)
}

fn crash_transitions(
    state: &ModelState,
    parsed: &ParsedJournal,
    allow_weak_disk_len_before_data: bool,
) -> Vec<ModelState> {
    let mut out = Vec::new();
    let variants: Vec<MemStore> = {
        let mut list = vec![state.store.clone()];
        let mut power_lost = state.store.clone();
        power_lost.crash_power_loss();
        list.push(power_lost);
        if allow_weak_disk_len_before_data {
            let mut weak = state.store.clone();
            weak.flush_length_only_before_bytes();
            weak.crash_power_loss();
            list.push(weak);
        }
        list
    };
    for mut store in variants {
        let start_len = store.file_len().expect("len after crash");
        let class = classify_target(&mut store, parsed).expect("classify after crash");
        let phase = if class == TargetJournalMatch::Mismatch {
            Phase::SetAside
        } else {
            Phase::Recovering {
                start_len,
                start_class: class,
                op: 0,
                byte_idx: 0,
            }
        };
        out.push(ModelState {
            store,
            has_journal: true,
            phase,
            crashes: state.crashes + 1,
        });
    }
    out
}

#[test]
fn bfs_model_proves_all_patch_shapes_safe_under_double_crash_and_weak_disks() {
    let original = vec![10u8, 11, 12, 13, 14, 15];

    let same_size = SurgicalPatch {
        edits: vec![ByteEdit {
            offset: 2,
            data: vec![22, 23],
        }],
        final_len: 6,
        layout_before: "moov_end",
        layout_after: "moov_end",
        mdat_ranges: vec![(0, 2)],
        bytes_written: 2,
    };
    let (s1, t1) = explore_patch_crash_safety(original.clone(), same_size, 2, true);
    assert!(s1 > 20 && t1 > 40);

    let growing = SurgicalPatch {
        edits: vec![ByteEdit {
            offset: 4,
            data: vec![34, 35, 36, 37],
        }],
        final_len: 8,
        layout_before: "moov_end",
        layout_after: "moov_end",
        mdat_ranges: vec![(0, 4)],
        bytes_written: 4,
    };
    let (s2, t2) = explore_patch_crash_safety(original.clone(), growing, 2, true);
    assert!(s2 > 50 && t2 > 100);

    let shrinking = SurgicalPatch {
        edits: vec![ByteEdit {
            offset: 2,
            data: vec![42, 43],
        }],
        final_len: 4,
        layout_before: "moov_end",
        layout_after: "moov_end",
        mdat_ranges: vec![(0, 2)],
        bytes_written: 2,
    };
    let (s3, t3) = explore_patch_crash_safety(original.clone(), shrinking, 2, true);
    assert!(s3 > 50 && t3 > 100);

    let relocating = SurgicalPatch {
        edits: vec![
            ByteEdit {
                offset: 1,
                data: vec![0x66, 0x72],
            },
            ByteEdit {
                offset: 6,
                data: vec![56, 57],
            },
        ],
        final_len: 8,
        layout_before: "moov_front",
        layout_after: "moov_end",
        mdat_ranges: vec![(3, 6)],
        bytes_written: 4,
    };
    let (s4, t4) = explore_patch_crash_safety(original, relocating, 2, true);
    assert!(s4 > 50 && t4 > 100);
}

#[test]
fn already_original_recovery_plan_always_syncs_before_journal_removal() {
    let original = vec![10u8, 11, 12, 13, 14, 15];
    let mut store = MemStore::new(original.clone());
    let patch = SurgicalPatch {
        edits: vec![ByteEdit {
            offset: 2,
            data: vec![22, 23],
        }],
        final_len: 6,
        layout_before: "moov_end",
        layout_after: "moov_end",
        mdat_ranges: vec![(0, 2)],
        bytes_written: 2,
    };
    let (parsed, _) = capture_from_store(&mut store, 6, &patch).expect("capture");
    let ops = plan_rollback(6, &parsed, TargetJournalMatch::AlreadyOriginal);
    assert_eq!(ops, vec![RollbackOp::Sync]);
}

#[test]
fn shrinking_classifier_rejects_isolated_external_zero_inside_tail() {
    let original = vec![10u8, 11, 12, 13, 14, 15];
    let mut store = MemStore::new(original);
    let patch = SurgicalPatch {
        edits: vec![ByteEdit {
            offset: 2,
            data: vec![42, 43],
        }],
        final_len: 4,
        layout_before: "moov_end",
        layout_after: "moov_end",
        mdat_ranges: vec![(0, 2)],
        bytes_written: 2,
    };
    let (parsed, _) = capture_from_store(&mut store, 6, &patch).expect("capture");

    let mut isolated_zero = MemStore::new(vec![10, 11, 12, 13, 0, 15]);
    assert_eq!(
        classify_target(&mut isolated_zero, &parsed).expect("classify"),
        TargetJournalMatch::Mismatch
    );

    let mut contiguous_zero_suffix = MemStore::new(vec![10, 11, 42, 43, 14, 0]);
    assert_eq!(
        classify_target(&mut contiguous_zero_suffix, &parsed).expect("classify"),
        TargetJournalMatch::MatchesInterruptedWrite
    );
}
