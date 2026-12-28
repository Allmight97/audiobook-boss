use std::collections::{BTreeSet, HashSet, VecDeque};
use std::sync::atomic::AtomicU64;
use std::sync::Arc;

use super::core::{Aside, Change, Done, Persistence, SaveJob, SettingsCore, Task, Work};
use super::recovery::SaveSource;
use super::storage::{LoadIssue, Loaded};
use super::{
    AppSettings, EditStamp, LatestEdit, OutputDefaults, SettingsIntent, SettingsRecovery,
    SettingsStatus,
};
use crate::AppError;
use abb_media_pipeline::processing::JobRegistry;

const KEPT: &str = "settings.toml.unusable-1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum FileKind {
    Readable,
    Blocked,
    Corrupt,
    Missing,
}

#[derive(Clone)]
struct File {
    kind: FileKind,
    values: AppSettings,
    copy_kept: bool,
    copy_named: bool,
}

#[derive(Clone)]
struct Asked {
    values: AppSettings,
    keep_awake: bool,
    template: bool,
    pinned: bool,
    reset: bool,
}

#[derive(Clone)]
struct Node {
    core: SettingsCore,
    writing: Option<Work>,
    file: File,
    first: FileKind,
    unreadable_values: AppSettings,
    asked: Asked,
    edits: u8,
    broken: BTreeSet<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Edit {
    KeepAwakeOff,
    Type(&'static str),
    Pin,
    Reset,
    Retry,
    Flush,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fault {
    None,
    Copy,
    Save,
}

#[derive(Debug, Clone, Copy)]
enum Act {
    Call(Edit),
    Unblock(FileKind),
    PauseEnds,
    Start,
    Finish(Fault),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mutant {
    Faithful,
    TypingIsDropped,
    AcknowledgeNewestEdit,
    RecoverWritesEverything,
    ResetMerges,
    ReplaceCorruptWithoutCopy,
    ForgetTheCopyWasMade,
    LoseTheFailure,
}

struct Proof {
    states: usize,
    transitions: usize,
    broken: BTreeSet<&'static str>,
}

type Shown = (bool, bool, Option<String>, Option<Option<String>>);

fn shown(settings: &AppSettings) -> Shown {
    (
        settings.keep_awake_while_working,
        settings.press_quit_twice,
        settings
            .output_defaults
            .output_naming
            .custom_template
            .clone(),
        settings
            .pinned_defaults
            .as_ref()
            .map(|pinned| pinned.output_defaults.output_naming.custom_template.clone()),
    )
}

fn with_template(output: &OutputDefaults, template: &str) -> OutputDefaults {
    let mut output = output.clone();
    output.output_naming.custom_template = Some(template.to_string());
    output
}

fn original() -> AppSettings {
    let mut settings = AppSettings {
        press_quit_twice: false,
        ..AppSettings::default()
    };
    settings.output_defaults = with_template(&settings.output_defaults, "{original}");
    let mut pinned = settings.launch();
    pinned.output_defaults = with_template(&pinned.output_defaults, "{pinned}");
    settings.pinned_defaults = Some(pinned);
    settings
}

fn io_error() -> std::io::Error {
    std::io::Error::other("refused")
}

fn start(first: FileKind) -> Node {
    let (settings, issue) = match first {
        FileKind::Readable => (original(), None),
        FileKind::Missing => (AppSettings::default(), None),
        FileKind::Blocked => (
            AppSettings::default(),
            Some(LoadIssue::ReadFailed(io_error())),
        ),
        FileKind::Corrupt => (
            AppSettings::default(),
            Some(LoadIssue::CorruptSetAside(Err(io_error()))),
        ),
    };
    let core = SettingsCore::new(Loaded {
        settings,
        reset: Vec::new(),
        issue,
    });
    Node {
        asked: Asked {
            values: (*core.accepted).clone(),
            keep_awake: false,
            template: false,
            pinned: false,
            reset: false,
        },
        core,
        writing: None,
        file: File {
            kind: first,
            values: original(),
            copy_kept: false,
            copy_named: false,
        },
        first,
        unreadable_values: original(),
        edits: 0,
        broken: BTreeSet::new(),
    }
}

impl Asked {
    fn ask(&mut self, edit: Edit) {
        match edit {
            Edit::KeepAwakeOff => {
                self.values.keep_awake_while_working = false;
                self.keep_awake = true;
            }
            Edit::Type(template) => {
                self.values.output_defaults = with_template(&self.values.output_defaults, template);
                self.template = true;
            }
            Edit::Pin => {
                self.values.pinned_defaults = Some(self.values.launch());
                self.pinned = true;
            }
            Edit::Reset => {
                *self = Self {
                    values: AppSettings::default(),
                    keep_awake: false,
                    template: false,
                    pinned: false,
                    reset: true,
                }
            }
            Edit::Retry | Edit::Flush => {}
        }
    }
}

impl File {
    fn copied_aside(&mut self, fault: Fault) -> bool {
        if fault == Fault::Copy {
            return false;
        }
        self.kind = FileKind::Missing;
        self.values = AppSettings::default();
        self.copy_kept = true;
        true
    }

    fn commit(&mut self, job: &SaveJob, fault: Fault) -> Done {
        let failed = |aside| Done {
            aside,
            result: Err(AppError::General("not saved".into())),
        };
        let mut aside = job.aside.clone();
        if aside == Aside::Needed {
            if self.kind == FileKind::Missing {
                aside = Aside::NotNeeded;
            } else if self.copied_aside(fault) {
                aside = Aside::Kept(KEPT.into());
            } else {
                return failed(aside);
            }
        }
        let mut found = None;
        if !matches!(job.source, SaveSource::Session) {
            if self.kind == FileKind::Blocked {
                return failed(aside);
            }
            if self.kind == FileKind::Corrupt {
                if !self.copied_aside(fault) {
                    return failed(aside);
                }
                found = Some(SettingsRecovery {
                    reset: Vec::new(),
                    set_aside_as: Some(KEPT.into()),
                });
            }
        }
        if fault == Fault::Save {
            return failed(aside);
        }
        self.values = match &job.source {
            SaveSource::Session | SaveSource::Reset => (*job.settings).clone(),
            SaveSource::Recover(edits) => edits
                .merged(&self.values, &job.settings)
                .expect("the model only uses valid settings"),
        };
        self.kind = FileKind::Readable;
        Done {
            aside,
            result: Ok(found),
        }
    }
}

impl Node {
    fn call(&mut self, edit: Edit, mutant: Mutant, jobs: &JobRegistry) {
        self.asked.ask(edit);
        if !matches!(edit, Edit::Retry | Edit::Flush) {
            self.edits += 1;
        }
        let intent = match edit {
            Edit::KeepAwakeOff => SettingsIntent::SetKeepAwake { enabled: false },
            Edit::Pin => SettingsIntent::PinCurrentDefaults,
            Edit::Reset => SettingsIntent::Reset,
            Edit::Retry => SettingsIntent::Retry,
            Edit::Flush => {
                self.core.begin_flush(jobs);
                return;
            }
            Edit::Type(template) => {
                let latest = if mutant == Mutant::TypingIsDropped {
                    2
                } else {
                    1
                };
                self.core.type_output(
                    with_template(&self.core.accepted.output_defaults, template),
                    EditStamp::default(),
                    LatestEdit(Arc::new(AtomicU64::new(latest)), 1),
                );
                return;
            }
        };
        let call = self.core.call(Change::Intent(intent), jobs).call;
        if *call_settings(&self.core, &call, jobs) != *self.core.accepted {
            self.broken.insert("reply_shows_another_call");
        }
    }

    fn finish(&mut self, work: &Work, fault: Fault, mutant: Mutant) {
        let mut done = match &work.task {
            Task::CheckReadable => Done {
                aside: Aside::NotNeeded,
                result: if self.file.kind == FileKind::Blocked {
                    Err(AppError::General("not read".into()))
                } else {
                    Ok(None)
                },
            },
            Task::Save(job) => {
                if job.aside == Aside::Needed && self.file.kind == FileKind::Readable {
                    self.broken.insert("good_file_set_aside");
                }
                let blocked = self.file.kind == FileKind::Blocked;
                let done = self.file.commit(job, fault);
                if blocked && self.file.kind != FileKind::Blocked {
                    self.broken.insert("blocked_file_changed");
                }
                done
            }
        };
        let mut work = work.clone();
        match mutant {
            Mutant::AcknowledgeNewestEdit => {
                work.through = self.core.requested;
                if let Task::Save(job) = &mut work.task {
                    job.generation = self.core.generation;
                }
            }
            Mutant::ForgetTheCopyWasMade => {
                if done.aside != Aside::NotNeeded {
                    done.aside = Aside::Needed;
                }
            }
            Mutant::LoseTheFailure => {
                if done.result.is_err() {
                    done.result = Ok(None);
                }
            }
            Mutant::Faithful
            | Mutant::TypingIsDropped
            | Mutant::RecoverWritesEverything
            | Mutant::ResetMerges
            | Mutant::ReplaceCorruptWithoutCopy => {}
        }
        let saved = done.result.is_ok();
        self.core.finish(&work, done);
        if saved && self.first == FileKind::Corrupt && !self.file.copy_named {
            self.file.copy_named = true;
            let named = self.core.recovery.as_ref();
            if named.and_then(|found| found.set_aside_as.as_deref()) != Some(KEPT) {
                self.broken.insert("kept_copy_not_named");
            }
        }
    }

    fn step(&self, act: Act, mutant: Mutant, jobs: &JobRegistry) -> Option<Self> {
        let mut next = self.clone();
        match act {
            Act::Call(edit) => next.call(edit, mutant, jobs),
            Act::Unblock(kind) => {
                next.file.kind = kind;
                if kind != FileKind::Readable {
                    next.unreadable_values = AppSettings::default();
                    next.file.values = AppSettings::default();
                }
            }
            Act::PauseEnds => {
                next.core.typed_output()?;
                next.core.settle_typing(jobs);
            }
            Act::Start => {
                if self.writing.is_some() {
                    return None;
                }
                let mut work = self.core.next_work(self.core.requested)?;
                if let Task::Save(job) = &mut work.task {
                    mutate_job(job, mutant);
                }
                next.writing = Some(work);
            }
            Act::Finish(fault) => {
                let work = next.writing.take()?;
                next.finish(&work, fault, mutant);
            }
        }
        next.check();
        Some(next)
    }

    fn expected_file(&self) -> AppSettings {
        if self.first != FileKind::Blocked || self.asked.reset {
            return self.asked.values.clone();
        }
        let asked = &self.asked;
        let mut expected = self.unreadable_values.clone();
        if asked.keep_awake {
            expected.keep_awake_while_working = asked.values.keep_awake_while_working;
        }
        if asked.template {
            expected.output_defaults = asked.values.output_defaults.clone();
        }
        if asked.pinned {
            expected
                .pinned_defaults
                .clone_from(&asked.values.pinned_defaults);
        }
        expected
    }

    fn check(&mut self) {
        let mut live = (*self.core.accepted).clone();
        if let Some(typed) = self.core.typed_output() {
            live.output_defaults = typed.clone();
        }
        let due = self.core.requested > self.core.attempted;
        let resting = self.writing.is_none() && !due;
        let saved = matches!(self.core.persistence, Persistence::Saved);
        let expected = self.expected_file();
        let mut broken = |bad: bool, name| {
            if bad {
                self.broken.insert(name);
            }
        };
        broken(live != self.asked.values, "call_order_lost");
        broken(
            self.first == FileKind::Corrupt
                && self.file.kind != FileKind::Corrupt
                && !self.file.copy_kept,
            "corrupt_file_lost",
        );
        broken(saved && due, "saved_while_work_is_due");
        broken(
            due != self.core.next_work(self.core.requested).is_some(),
            "due_work_cannot_start",
        );
        broken(
            resting && !saved && self.core.status() == SettingsStatus::Current,
            "unsaved_edit_not_reported",
        );
        let settled = saved && self.core.typed_output().is_none() && self.edits > 0;
        broken(
            settled && self.file.values != expected,
            "accepted_edit_not_saved",
        );
        if self.first == FileKind::Blocked && !self.asked.reset {
            let kept = shown(&self.file.values);
            let before = shown(&self.unreadable_values);
            broken(
                kept.1 != before.1
                    || (!self.asked.keep_awake && kept.0 != before.0)
                    || (!self.asked.template && kept.2 != before.2)
                    || (!self.asked.pinned && kept.3 != before.3),
                "unedited_field_lost",
            );
        }
    }

    fn quits_cleanly(&self, jobs: &JobRegistry) -> bool {
        let mut last = self.clone();
        last.core.begin_flush(jobs);
        let mut turns = 0;
        while let Some(work) = last
            .writing
            .take()
            .or_else(|| last.core.next_work(last.core.requested))
        {
            last.finish(&work, Fault::None, Mutant::Faithful);
            turns += 1;
            if turns > 2 {
                return false;
            }
        }
        last.check();
        let saved = last.edits == 0 || last.file.values == last.expected_file();
        last.broken.is_empty() && (last.file.kind == FileKind::Blocked || saved)
    }

    fn key(&self) -> String {
        let core = &self.core;
        let writing = self.writing.as_ref().map(|work| {
            let covers = work.through == core.requested;
            match &work.task {
                Task::CheckReadable => (covers, None),
                Task::Save(job) => (
                    covers,
                    Some((
                        job.generation == core.generation,
                        shown(&job.settings),
                        &job.source,
                        &job.aside,
                    )),
                ),
            }
        });
        let asked = &self.asked;
        format!(
            "{:?}",
            (
                (shown(&core.accepted), core.typed_output(), &core.source),
                (&core.persistence, core.requested > core.attempted, writing),
                (
                    self.first,
                    self.file.kind,
                    shown(&self.file.values),
                    self.file.copy_kept,
                    self.file.copy_named
                ),
                (
                    shown(&asked.values),
                    asked.keep_awake,
                    asked.template,
                    asked.pinned,
                    asked.reset
                ),
                (shown(&self.unreadable_values), self.edits),
            )
        )
    }
}

fn call_settings(
    core: &SettingsCore,
    call: &super::core::Call,
    jobs: &JobRegistry,
) -> Arc<AppSettings> {
    core.settled_view(call, jobs).settings
}

fn mutate_job(job: &mut SaveJob, mutant: Mutant) {
    match mutant {
        Mutant::RecoverWritesEverything if matches!(job.source, SaveSource::Recover(_)) => {
            job.source = SaveSource::Session;
        }
        Mutant::ResetMerges if matches!(job.source, SaveSource::Reset) => {
            job.source = SaveSource::Recover(Default::default());
        }
        Mutant::ReplaceCorruptWithoutCopy => job.aside = Aside::NotNeeded,
        Mutant::Faithful
        | Mutant::TypingIsDropped
        | Mutant::AcknowledgeNewestEdit
        | Mutant::RecoverWritesEverything
        | Mutant::ResetMerges
        | Mutant::ForgetTheCopyWasMade
        | Mutant::LoseTheFailure => {}
    }
}

fn acts(node: &Node, max_edits: u8) -> Vec<Act> {
    let mut acts = vec![
        Act::Call(Edit::Retry),
        Act::Call(Edit::Flush),
        Act::PauseEnds,
        Act::Start,
        Act::Finish(Fault::None),
        Act::Finish(Fault::Copy),
        Act::Finish(Fault::Save),
    ];
    if node.edits < max_edits {
        acts.extend(
            [
                Edit::KeepAwakeOff,
                Edit::Type("{one}"),
                Edit::Type("{two}"),
                Edit::Pin,
                Edit::Reset,
            ]
            .map(Act::Call),
        );
    }
    if node.file.kind == FileKind::Blocked {
        acts.extend([FileKind::Readable, FileKind::Corrupt, FileKind::Missing].map(Act::Unblock));
    }
    acts
}

fn explore(mutant: Mutant, max_edits: u8) -> Proof {
    let jobs = JobRegistry::auto();
    let mut seen = HashSet::new();
    let mut queue = VecDeque::new();
    for first in [
        FileKind::Readable,
        FileKind::Blocked,
        FileKind::Corrupt,
        FileKind::Missing,
    ] {
        let node = start(first);
        seen.insert(node.key());
        queue.push_back(node);
    }
    let mut proof = Proof {
        states: 0,
        transitions: 0,
        broken: BTreeSet::new(),
    };
    while let Some(node) = queue.pop_front() {
        proof.states += 1;
        if mutant == Mutant::Faithful && !node.quits_cleanly(&jobs) {
            proof.broken.insert("quit_loses_an_edit");
        }
        for act in acts(&node, max_edits) {
            let Some(next) = node.step(act, mutant, &jobs) else {
                continue;
            };
            proof.transitions += 1;
            if !next.broken.is_empty() {
                proof.broken.extend(&next.broken);
                continue;
            }
            if seen.insert(next.key()) {
                queue.push_back(next);
            }
        }
    }
    proof
}

#[test]
fn settings_survive_every_order_of_edits_faults_retry_reset_and_quit() {
    let proof = explore(Mutant::Faithful, 3);
    assert_eq!(proof.broken, BTreeSet::new());
    assert_eq!((proof.states, proof.transitions), (19778, 113169));
}

#[test]
fn the_model_catches_each_broken_variant() {
    for (mutant, expected) in [
        (Mutant::TypingIsDropped, "call_order_lost"),
        (Mutant::AcknowledgeNewestEdit, "accepted_edit_not_saved"),
        (Mutant::RecoverWritesEverything, "blocked_file_changed"),
        (Mutant::RecoverWritesEverything, "unedited_field_lost"),
        (Mutant::ResetMerges, "accepted_edit_not_saved"),
        (Mutant::ReplaceCorruptWithoutCopy, "corrupt_file_lost"),
        (Mutant::ForgetTheCopyWasMade, "kept_copy_not_named"),
        (Mutant::LoseTheFailure, "accepted_edit_not_saved"),
    ] {
        let broken = explore(mutant, 2).broken;
        assert!(broken.contains(expected), "{mutant:?}: {broken:?}");
    }
}
