use super::*;
use crate::test_cases::support::audio::{failed, probed_audio, probed_mut, ready};
use abb_media_pipeline::audio::{
    AudiobookFormat, EncoderSettings, OutputAudio, SampleRateConfig, TitleAudioPlan,
};
use abb_media_pipeline::metadata::{CueSource, CueStatus};

fn source(name: &str, seconds: f64, bytes: f64) -> AudioFile {
    let mut file = ready(
        format!("/books/{name}.m4b"),
        abb_media_pipeline::audio::ProbedAudio {
            duration: seconds,
            size: bytes,
            ..probed_audio()
        },
    );
    file.input_id = name.to_string();
    file
}

fn request(intent: AudioIntent, settings: EncoderSettings) -> TitleAudioRequest {
    TitleAudioRequest {
        output: OutputAudio::M4b { settings },
        intent,
        sample_rate: SampleRateConfig::Auto,
    }
}

fn cbr(kbps: u16) -> EncoderSettings {
    EncoderSettings {
        bitrate_kbps: kbps,
        ..EncoderSettings::default()
    }
}

fn chapter_plan(from_cue: bool) -> ChapterPlan {
    ChapterPlan {
        chapters: Vec::new(),
        from_cue,
        source_fingerprint: "fingerprint".to_string(),
    }
}

#[test]
fn a_cue_sheet_waiting_for_confirmation_refuses_the_title() {
    let mut file = source("alpha", 60.0, 1.0);
    probed_mut(&mut file).cue_source = Some(CueSource::new(
        "alpha.cue".to_string(),
        CueStatus::NeedsConfirmation,
        String::new(),
    ));

    let error = chapter_plans_for(&[file]).expect_err("refused");
    assert!(error.contains("alpha.cue"), "{error}");
}

#[test]
fn a_merged_title_cannot_carry_cue_chapters() {
    let mut first = source("one", 60.0, 1.0);
    probed_mut(&mut first).chapter_plan = chapter_plan(true);
    let second = source("two", 60.0, 1.0);

    assert!(chapter_plans_for(&[first.clone(), second]).is_err());
    assert_eq!(chapter_plans_for(&[first]).expect("plans").len(), 1);
}

fn input<'a>(request: &'a TitleAudioRequest, file: &AudioFile) -> PlanInput<'a> {
    PlanInput {
        title_id: "alpha",
        request,
        sources: vec![file.clone()],
        choice_required: false,
    }
}

#[test]
fn a_plan_is_resolved_again_only_when_its_request_or_sources_change() {
    let mut plans = Plans::default();
    let alpha = source("alpha", 60.0, 1.0);
    let encode = &request(AudioIntent::Encode, cbr(64));

    let tickets = plans.refresh([input(encode, &alpha)]);
    assert_eq!(tickets.len(), 1);
    assert_eq!(plans.plan("alpha"), TitlePlan::Pending);
    plans.finish(&tickets[0], Err("no".to_string().into()));
    assert!(plans.refresh([input(encode, &alpha)]).is_empty());

    let preserve = &request(AudioIntent::Preserve, cbr(64));
    let stale = tickets[0].clone();
    let fresh = plans.refresh([input(preserve, &alpha)]);
    plans.finish(&stale, Err("late".to_string().into()));
    assert_eq!(plans.plan("alpha"), TitlePlan::Pending);
    plans.finish(&fresh[0], Err("current".to_string().into()));
    assert_eq!(
        plans.plan("alpha"),
        TitlePlan::Failed {
            message: "current".to_string(),
            field: None,
        }
    );
    assert!(plans.refresh([]).is_empty());
    assert_eq!(plans.plan("alpha"), TitlePlan::Pending);
}

#[test]
fn kept_audio_is_estimated_from_source_sizes_and_encoded_audio_from_bitrate() {
    let sources = [source("one", 100.0, 1_000.0), source("two", 50.0, 2_000.0)];
    let preserve = request(AudioIntent::Preserve, cbr(64));
    let encode = request(AudioIntent::Encode, cbr(64));

    assert_eq!(
        estimate_size(&preserve, &TitlePlan::Pending, sources.iter(), None),
        Some(SizeEstimate::Bytes { bytes: 3_000 })
    );
    let expected_bytes = 150 * 64_000 / 8 * 103 / 100;
    assert_eq!(
        estimate_size(&encode, &TitlePlan::Pending, sources.iter(), Some(64)),
        Some(SizeEstimate::Bytes {
            bytes: expected_bytes
        })
    );
    assert_eq!(
        estimate_size(&encode, &TitlePlan::Pending, sources.iter(), None),
        Some(SizeEstimate::VariesWithAudio)
    );
}

#[test]
fn auto_waits_for_its_plan_and_a_missing_fact_means_no_estimate() {
    let sources = [source("one", 100.0, 1_000.0)];
    let auto = request(AudioIntent::Auto, cbr(64));
    assert_eq!(
        estimate_size(&auto, &TitlePlan::Pending, sources.iter(), Some(64)),
        None
    );

    let kept = TitlePlan::Resolved {
        plan: TitleAudioPlan {
            format: AudiobookFormat::M4b,
            handling: AudioHandling::Preserve,
            sample_rate: 44_100,
            channels: 2,
            source_codec: "aac".to_string(),
            reason: None,
        },
    };
    assert_eq!(
        estimate_size(&auto, &kept, sources.iter(), Some(64)),
        Some(SizeEstimate::Bytes { bytes: 1_000 })
    );
}

#[test]
fn a_failure_one_audio_setting_causes_names_that_setting() {
    let resolve = |file: &AudioFile| {
        let encode = request(AudioIntent::Encode, cbr(64));
        let mut plans = Plans::default();
        let ticket = plans.refresh([input(&encode, file)]).remove(0);
        ticket.resolve().expect_err("refused")
    };
    let dir = tempfile::TempDir::new().expect("tempdir");
    let on_disk = || {
        let path = dir.path().join("alpha.m4b");
        std::fs::write(&path, b"audio").expect("source");
        let mut file = source("alpha", 60.0, 1.0);
        probed_mut(&mut file).chapter_plan.source_fingerprint =
            abb_media_pipeline::metadata::source_fingerprint(&path).expect("fingerprint");
        file.path = path;
        file
    };
    let mut surround = on_disk();
    probed_mut(&mut surround).sample_rate = Some(44_100);
    probed_mut(&mut surround).channels = Some(6);
    let failure = resolve(&surround);
    assert_eq!(failure.field, Some(AudioPlanField::Channels));
    assert!(failure.message.starts_with("'"), "{}", failure.message);

    let mut unknown_rate = on_disk();
    probed_mut(&mut unknown_rate).channels = Some(2);
    assert_eq!(
        resolve(&unknown_rate).field,
        Some(AudioPlanField::SampleRate)
    );

    let mut cue = unknown_rate.clone();
    probed_mut(&mut cue).cue_source = Some(CueSource::new(
        "alpha.cue".to_string(),
        CueStatus::NeedsConfirmation,
        String::new(),
    ));
    assert_eq!(resolve(&cue).field, None);
}

fn saved(source: &AudioFile) -> AudioFile {
    let mut saved = source.clone();
    saved.label = "Saved Title".to_string();
    saved.artist = Some("Saved Author".to_string());
    probed_mut(&mut saved).size = 9_999.0;
    probed_mut(&mut saved).chapter_plan.source_fingerprint = "after the write".to_string();
    saved
}

fn resolved_plan() -> TitleAudioPlan {
    TitleAudioPlan {
        format: AudiobookFormat::M4b,
        handling: AudioHandling::Preserve,
        sample_rate: 44_100,
        channels: 2,
        source_codec: "AAC".to_string(),
        reason: None,
    }
}

#[test]
fn a_saved_tag_leaves_a_resolved_plan_resolved_with_no_new_ticket() {
    let request = request(AudioIntent::Auto, cbr(64));
    let mut source = source("alpha", 60.0, 1_000.0);
    probed_mut(&mut source).chapter_plan = chapter_plan(false);
    let mut plans = Plans::default();
    let tickets = plans.refresh([input(&request, &source)]);
    plans.finish(&tickets[0], Ok(resolved_plan()));

    assert!(plans.refresh([input(&request, &saved(&source))]).is_empty());
    assert!(matches!(plans.plan("alpha"), TitlePlan::Resolved { .. }));

    let mut resampled = saved(&source);
    probed_mut(&mut resampled).sample_rate = Some(22_050);
    assert_eq!(plans.refresh([input(&request, &resampled)]).len(), 1);
    assert_eq!(plans.plan("alpha"), TitlePlan::Pending);
}

#[test]
fn a_plan_read_across_a_tag_write_is_dropped_and_read_again() {
    let request = request(AudioIntent::Auto, cbr(64));
    let mut source = source("alpha", 60.0, 1_000.0);
    probed_mut(&mut source).chapter_plan = chapter_plan(false);
    let mut plans = Plans::default();
    let across_the_write = plans.refresh([input(&request, &source)]).remove(0);

    let again = plans.refresh([input(&request, &saved(&source))]);
    assert_eq!(again.len(), 1);

    let stale = PlanFailure::from("Audio changed since chapter inspection.".to_string());
    plans.finish(&across_the_write, Err(stale.clone()));
    assert_eq!(plans.plan("alpha"), TitlePlan::Pending);

    plans.finish(&again[0], Err(stale));
    assert!(matches!(plans.plan("alpha"), TitlePlan::Failed { .. }));
    let settled = saved(&source);
    assert!(plans.refresh([input(&request, &settled)]).is_empty());

    let mut rewritten = settled;
    probed_mut(&mut rewritten).chapter_plan.source_fingerprint = "after a later write".to_string();
    assert_eq!(plans.refresh([input(&request, &rewritten)]).len(), 1);
}

#[test]
fn an_invalid_source_has_no_size_estimate() {
    let mut broken = source("alpha", 60.0, 1_000.0);
    broken.status = failed("unreadable");

    for intent in [AudioIntent::Preserve, AudioIntent::Encode] {
        let estimate = estimate_size(
            &request(intent, cbr(64)),
            &TitlePlan::Pending,
            std::iter::once(&broken),
            Some(64),
        );
        assert_eq!(estimate, None, "{intent:?}");
    }
}
