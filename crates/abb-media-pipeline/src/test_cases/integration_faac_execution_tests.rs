use super::media_fixtures::{
    assert_auto_merge_stereo, chapters_of, title_audio_request, MediaLane,
};
use super::support::encoders::{faac_encoder_settings, native_encoder_settings};
use crate::audio::{
    execute_audio_engine, get_file_list_info, AacDecoder, AudioExecutionRequest, BitrateMode,
    ChannelConfig, EncoderSettings, EncoderType, FaacProfile, SampleRateConfig,
};
use crate::metadata::{
    read_metadata, save_metadata_intent, AudiobookMetadata, CoverArtPassthroughPolicy,
    MetadataIntentPatch, PatchOp,
};
use crate::processing::{AudioHandling, OutputConfig, ProcessingContext};
use crate::test_cases::support::audio::probed;
use crate::test_cases::support::session::idle_session;
use abb_test_fixtures::media::ffmpeg;
use abb_test_fixtures::media::{
    assert_ffprobe_tag, audio_duration_ts, decode_pcm_f32, ffprobe_format_tags,
};
use abb_test_fixtures::wav::SAMPLE_RATE;
use std::fs;
use std::sync::Arc;

#[tokio::test]
async fn faac_he_merge_preserves_metadata_chapters_and_resampled_channels() {
    for (sample_rate, source_rate, expected_rate) in [
        (SampleRateConfig::Explicit(32000), 44100_u32, 32000),
        (SampleRateConfig::Explicit(44100), 44100, 44100),
        (SampleRateConfig::Explicit(48000), 44100, 48000),
        (SampleRateConfig::Auto, 22050, 32000),
    ] {
        let lane = MediaLane::with_fixtures(&[0.13, 0.17])
            .with_encoder(faac_encoder_settings())
            .with_sample_rate(sample_rate);
        if source_rate != SAMPLE_RATE {
            for path in &lane.inputs {
                let mut bytes = fs::read(path).expect("fixture value");
                bytes[24..28].copy_from_slice(&source_rate.to_le_bytes());
                bytes[28..32].copy_from_slice(&(source_rate * 2).to_le_bytes());
                fs::write(path, bytes).expect("fixture value");
            }
            let plan = crate::audio::resolve_title_audio(
                &title_audio_request(crate::audio::AudioIntent::Encode, faac_encoder_settings()),
                &get_file_list_info(&lane.inputs, AacDecoder::Auto).expect("fixture value"),
                false,
            )
            .expect("FAAC HE Auto plans its required source-rate conversion");
            assert_eq!(plan.sample_rate, expected_rate);
        }
        let mut metadata = AudiobookMetadata::new();
        metadata.title = Some("FAAC Merge".into());
        let output = lane.process(Some(metadata)).await;
        let probe = get_file_list_info(&[&output], AacDecoder::Auto).expect("fixture value");
        assert_eq!(probe.valid_count, 1);
        assert_eq!(probed(&probe.files[0]).sample_rate, Some(expected_rate));
        assert_eq!(
            probed(&probe.files[0]).channels,
            Some(1),
            "mono HE must not be inferred as PS stereo"
        );
        assert!(
            (probe.total_duration - 0.3 * f64::from(SAMPLE_RATE) / f64::from(source_rate)).abs()
                < 0.002
        );
        let tags = read_metadata(&output).expect("fixture value");
        assert_eq!(tags.title.as_deref(), Some("FAAC Merge"));
        assert_eq!(probed(&probe.files[0]).chapters.len(), 2);
        assert!(lane.residual_workspace_dirs().is_empty());
    }
}

#[tokio::test]
async fn faac_auto_merge_preserves_distinct_stereo_in_either_input_order() {
    assert_auto_merge_stereo(faac_encoder_settings()).await;
}

#[tokio::test]
async fn faac_preview_cuts_each_excerpt_at_an_exact_sample_without_chapters() {
    let resampled_to_faac_he_rate = 22_050;
    for (durations, source_rate, output_rate) in [
        ([35.0, 10.0, 35.0], SAMPLE_RATE, 44_100_u32),
        ([17.5, 5.0, 17.5], resampled_to_faac_he_rate, 32_000),
    ] {
        let lane = MediaLane::with_fixtures(&durations).with_encoder(faac_encoder_settings());
        if source_rate != SAMPLE_RATE {
            for path in &lane.inputs {
                let mut bytes = fs::read(path).expect("fixture value");
                bytes[24..28].copy_from_slice(&source_rate.to_le_bytes());
                bytes[28..32].copy_from_slice(&(source_rate * 2).to_le_bytes());
                fs::write(path, bytes).expect("fixture value");
            }
        }
        let mut context = lane.context(idle_session());
        context.output = OutputConfig::new_preview(lane.output_path());
        let info = get_file_list_info(&lane.inputs, AacDecoder::Auto).expect("fixture value");
        execute_audio_engine(AudioExecutionRequest::new(
            context,
            info,
            None,
            CoverArtPassthroughPolicy::Preserve,
            lane.handling(),
        ))
        .await
        .expect("fixture value");
        let excerpt_seconds = 30_u64 + 10 + 30;
        assert_eq!(
            audio_duration_ts(&lane.output_path()),
            excerpt_seconds * u64::from(output_rate),
            "{source_rate} Hz source: 30 s + the whole 10 s file + 30 s at {output_rate} Hz"
        );
        assert!(
            chapters_of(&lane.output_path()).is_empty(),
            "{source_rate} Hz"
        );
        assert!(lane.residual_workspace_dirs().is_empty());
    }
}

#[tokio::test]
async fn faac_he_refuses_an_explicit_22050_hz_rate_before_output_and_leaves_no_residue() {
    let lane = MediaLane::with_fixtures(&[0.1])
        .with_encoder(faac_encoder_settings())
        .with_sample_rate(SampleRateConfig::Explicit(22050));
    assert!(
        execute_audio_engine(lane.execution_request(idle_session(), None))
            .await
            .is_err()
    );
    assert!(!lane.output_path().exists());
    assert!(lane.residual_workspace_dirs().is_empty());
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn faac_apple_readback_preserves_short_clip_and_final_tail() {
    for profile in [
        crate::audio::FaacProfile::HeAacV1,
        crate::audio::FaacProfile::AacLc,
    ] {
        for samples in [257, 4096, 12117] {
            let lane = MediaLane::with_fixtures(&[f64::from(samples) / f64::from(SAMPLE_RATE)])
                .with_encoder(EncoderSettings {
                    faac_profile: profile,
                    ..faac_encoder_settings()
                });
            let source = decode_pcm_f32(&lane.inputs[0]);
            let output = lane.process(None).await;
            let decoded_path = lane.tmp.path().join("apple.wav");
            let converted = std::process::Command::new("afconvert")
                .args(["-f", "WAVE", "-d", "LEF32"])
                .arg(&output)
                .arg(&decoded_path)
                .output()
                .expect("fixture value");
            assert!(
                converted.status.success(),
                "{}",
                String::from_utf8_lossy(&converted.stderr)
            );
            let decoded = decode_pcm_f32(&decoded_path);
            let tolerance =
                usize::from(profile == crate::audio::FaacProfile::HeAacV1 && samples % 2 != 0);
            assert!(
                decoded.len().abs_diff(source.len()) <= tolerance,
                "Apple playable sample count: source={} decoded={}",
                source.len(),
                decoded.len()
            );
            let tail = &decoded[decoded.len() - 32..];
            let rms = (tail
                .iter()
                .map(|value| f64::from(*value).powi(2))
                .sum::<f64>()
                / 32.0)
                .sqrt();
            assert!(rms > 0.05, "missing final audio tail: {rms}");
        }
    }
}

#[tokio::test]
async fn faac_reimport_preserves_audio_alignment_and_tail() {
    assert_faac_reimport(
        faac_encoder_settings(),
        "AudioBook Boss FAAC HE-AAC timing-2",
        native_encoder_settings(),
        &[
            (32000, 4096),
            (44100, 12117),
            (48000, 22050),
            (44100, 22050),
        ],
    )
    .await;
}

#[tokio::test]
async fn faac_lc_and_auto_vbr_reimport_preserve_audio_interval() {
    use crate::audio::FaacProfile;
    for (profile, mode, tool) in [
        (
            FaacProfile::AacLc,
            BitrateMode::Abr,
            "AudioBook Boss FAAC AAC-LC",
        ),
        (
            FaacProfile::Auto,
            BitrateMode::Vbr(100),
            "AudioBook Boss FAAC AAC-LC",
        ),
        (
            FaacProfile::Auto,
            BitrateMode::Vbr(50),
            "AudioBook Boss FAAC HE-AAC timing-2",
        ),
    ] {
        let input = EncoderSettings {
            faac_profile: profile,
            bitrate_mode: mode,
            ..faac_encoder_settings()
        };
        let cases: &[(u32, u32)] = if profile == FaacProfile::AacLc {
            &[(22050, 8192), (44100, 12117)]
        } else {
            &[(44100, 12117), (48000, 22050), (96000, 32768)]
        };
        assert_faac_reimport(input, tool, native_encoder_settings(), cases).await;
    }
}

fn fill_with_filtered_noise(pcm16: &mut [u8]) {
    let mut state = 42u32;
    let mut filtered = 0.0_f64;
    for sample in pcm16.as_chunks_mut::<2>().0 {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        let noise = f64::from(state) / f64::from(u32::MAX) - 0.5;
        filtered = filtered * 0.85 + noise * 0.15;
        sample.copy_from_slice(&((filtered * 50000.0) as i16).to_le_bytes());
    }
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn apple_he_aac_with_itunsmpb_reimports_aligned_and_full_length_with_both_decoders() {
    let lane = MediaLane::with_fixtures(&[2.0]);
    let mut wav = fs::read(&lane.inputs[0]).expect("fixture value");
    fill_with_filtered_noise(&mut wav[44..]);
    fs::write(&lane.inputs[0], wav).expect("fixture value");
    let source = decode_pcm_f32(&lane.inputs[0]);
    let he = lane.tmp.path().join("apple-he.m4a");
    let encoded = std::process::Command::new("afconvert")
        .args(["-f", "m4af", "-d", "aach", "-b", "32000"])
        .arg(&lane.inputs[0])
        .arg(&he)
        .output()
        .expect("fixture value");
    assert!(
        encoded.status.success(),
        "{}",
        String::from_utf8_lossy(&encoded.stderr)
    );
    for aac_decoder in [AacDecoder::Auto, AacDecoder::Faad] {
        let reimport = MediaLane::for_inputs(vec![he.clone()]).with_aac_decoder(aac_decoder);
        let output = reimport.process(None).await;
        let decoded = decode_pcm_f32(&output);
        assert_eq!(
            decoded.len(),
            source.len(),
            "{aac_decoder:?}: playable sample count"
        );
        let lag = best_signal_lag(&source, &decoded, 1200);
        assert!(
            lag.abs() <= 2,
            "{aac_decoder:?}: audio shifted by {lag} samples"
        );
    }
}

async fn assert_faac_reimport(
    input_settings: EncoderSettings,
    expected_tool: &str,
    output_settings: EncoderSettings,
    cases: &[(u32, u32)],
) {
    for &(rate, samples) in cases {
        let lane = MediaLane::with_fixtures(&[f64::from(samples) / f64::from(SAMPLE_RATE)])
            .with_encoder(input_settings.clone());
        let mut wav = fs::read(&lane.inputs[0]).expect("fixture value");
        wav[24..28].copy_from_slice(&rate.to_le_bytes());
        wav[28..32].copy_from_slice(&(rate * 2).to_le_bytes());
        fill_with_filtered_noise(&mut wav[44..]);
        fs::write(&lane.inputs[0], wav).expect("fixture value");
        let source = decode_pcm_f32(&lane.inputs[0]);
        let faac_output = lane.process(None).await;
        if rate == 44100 && samples == 22050 {
            save_metadata_intent(
                &faac_output,
                &MetadataIntentPatch {
                    title: Some(PatchOp::Set("Edited FAAC book".into())),
                    ..Default::default()
                },
            )
            .expect("unrelated metadata edit preserves timing provenance");
        }
        assert_ffprobe_tag(&ffprobe_format_tags(&faac_output), "encoder", expected_tool);
        assert_reimport_matches_source(&source, &faac_output, &output_settings, rate).await;
    }
}

async fn assert_reimport_matches_source(
    source: &[f32],
    faac_output: &std::path::Path,
    output_settings: &EncoderSettings,
    rate: u32,
) {
    let samples = source.len();
    for aac_decoder in [AacDecoder::Auto, AacDecoder::Faad] {
        let reimport = MediaLane::for_inputs(vec![faac_output.to_path_buf()])
            .with_encoder(output_settings.clone())
            .with_aac_decoder(aac_decoder);
        let second_output = reimport.process(None).await;
        let expected_channels = if output_settings.channels == ChannelConfig::Stereo {
            2
        } else {
            1
        };
        let inspected = get_file_list_info(std::slice::from_ref(&second_output), aac_decoder)
            .expect("fixture value");
        assert_eq!(
            probed(&inspected.files[0]).channels,
            Some(expected_channels),
            "declared output channels"
        );
        let decoded = decode_pcm_f32(&second_output);
        let decoded = if output_settings.channels == ChannelConfig::Stereo {
            decoded
                .as_chunks::<2>()
                .0
                .iter()
                .map(|frame| frame[0])
                .collect::<Vec<_>>()
        } else {
            decoded
        };
        assert_eq!(
            decoded.len(),
            samples,
            "{aac_decoder:?}: playable count at {rate} Hz / {samples} samples"
        );
        let lag = best_signal_lag(source, &decoded, 1200);
        assert!(
            lag.abs() <= 2,
            "{aac_decoder:?}: audio shifted by {lag} samples at {rate} Hz"
        );
        let tail = &decoded[decoded.len() - 512..];
        let energy = tail.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / tail.len() as f64;
        assert!(
            energy.sqrt() > 0.03,
            "{aac_decoder:?}: missing tail at {rate} Hz / {samples} samples: rms={}",
            energy.sqrt()
        );
    }
}

#[tokio::test]
async fn faac_he_preserve_with_repaired_chapters_keeps_reimport_timing() {
    let samples = 22050_u32;
    let lane = MediaLane::with_fixtures(&[f64::from(samples) / f64::from(SAMPLE_RATE)])
        .with_encoder(faac_encoder_settings());
    let mut wav = fs::read(&lane.inputs[0]).expect("fixture value");
    fill_with_filtered_noise(&mut wav[44..]);
    fs::write(&lane.inputs[0], wav).expect("fixture value");
    let source = decode_pcm_f32(&lane.inputs[0]);
    let faac_output = lane.process(None).await;
    let tool = "AudioBook Boss FAAC HE-AAC timing-2";
    assert_ffprobe_tag(&ffprobe_format_tags(&faac_output), "encoder", tool);

    crate::metadata::mp4::write_chapters(
        &faac_output,
        &[(0, "One"), (200, "Marker"), (200, "Two")],
    )
    .expect("write drifting chapters");
    assert_eq!(
        chapters_of(&faac_output).len(),
        3,
        "fixture premise: the zero-length marker is in the file"
    );
    let info = get_file_list_info(std::slice::from_ref(&faac_output), AacDecoder::Auto)
        .expect("import FAAC HE book");
    assert_eq!(
        probed(&info.files[0]).chapter_plan.chapters.len(),
        2,
        "fixture premise: repair drops the marker"
    );

    let preserved = lane.tmp.path().join("preserved.m4b");
    execute_audio_engine(AudioExecutionRequest::new(
        ProcessingContext::new_headless_with_workspace_root(
            Arc::new(idle_session()),
            SAMPLE_RATE,
            OutputConfig::new(&preserved),
            lane.workspace_root(),
        ),
        info,
        None,
        CoverArtPassthroughPolicy::Preserve,
        AudioHandling::Preserve,
    ))
    .await
    .expect("preserve with repaired chapters");
    assert_eq!(
        chapters_of(&preserved).len(),
        2,
        "repaired chapters written"
    );
    assert_ffprobe_tag(&ffprobe_format_tags(&preserved), "encoder", tool);
    assert_reimport_matches_source(&source, &preserved, &native_encoder_settings(), 44100).await;
}

const LAG_WINDOW_SAMPLES: usize = 4096;
const LAG_COARSE_STEP: i32 = 4;

fn best_signal_lag(reference: &[f32], decoded: &[f32], radius: i32) -> i32 {
    let margin = radius as usize;
    let available = reference.len().min(decoded.len()) - 2 * margin;
    let window = available.min(LAG_WINDOW_SAMPLES);
    let start = margin + (available - window) / 2;
    let score = |lag: i32| {
        (start..start + window)
            .map(|i| f64::from(reference[i]) * f64::from(decoded[(i as i32 + lag) as usize]))
            .sum::<f64>()
    };
    let best_of = |lags: &mut dyn Iterator<Item = i32>| {
        lags.map(|lag| (lag, score(lag)))
            .max_by(|left, right| left.1.total_cmp(&right.1))
            .expect("fixture value")
            .0
    };
    let coarse = best_of(&mut (-radius..=radius).step_by(LAG_COARSE_STEP as usize));
    best_of(
        &mut (coarse - LAG_COARSE_STEP..=coarse + LAG_COARSE_STEP)
            .filter(|lag| lag.abs() <= radius),
    )
}

fn write_center_only_surround_aac(path: &std::path::Path) {
    let source = format!("aevalsrc=0|0|0.3*sin(2*PI*440*t):c=3.0:s={SAMPLE_RATE}:d=1");
    ffmpeg([
        "-hide_banner",
        "-loglevel",
        "error",
        "-f",
        "lavfi",
        "-i",
        source.as_str(),
        "-c:a",
        "aac",
        "-b:a",
        "192k",
        "-y",
        path.to_str().expect("utf8 path"),
    ]);
}

#[tokio::test]
async fn faad_keeps_center_dialogue_when_a_surround_source_is_downmixed_to_stereo() {
    let fixtures = tempfile::tempdir().expect("fixture directory");
    let source = fixtures.path().join("center.m4a");
    write_center_only_surround_aac(&source);
    let stereo = EncoderSettings {
        channels: ChannelConfig::Stereo,
        ..native_encoder_settings()
    };
    for aac_decoder in [AacDecoder::Auto, AacDecoder::Faad] {
        let lane = MediaLane::for_inputs(vec![source.clone()])
            .with_encoder(stereo.clone())
            .with_aac_decoder(aac_decoder);
        let decoded = decode_pcm_f32(&lane.process(None).await);
        for channel in 0..2 {
            let samples: Vec<f32> = decoded.iter().skip(channel).step_by(2).copied().collect();
            let steady = &samples[samples.len() / 4..samples.len() * 3 / 4];
            let rms = (steady.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>()
                / steady.len() as f64)
                .sqrt();
            assert!(
                rms > 0.05,
                "{aac_decoder:?}: channel {channel} lost the center dialogue (rms {rms})"
            );
        }
    }
}

const ROUNDTRIP_SOURCE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/support/codec-roundtrip-source.m4b"
);
const ROUNDTRIP_RECORD: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/support/codec-roundtrip.json"
));

fn sha256_hex(bytes: impl AsRef<[u8]>) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn pcm_level(samples: &[f32]) -> (f64, f64) {
    let peak = samples
        .iter()
        .fold(0.0_f32, |peak, sample| peak.max(sample.abs()));
    let rms = (samples
        .iter()
        .map(|sample| f64::from(*sample).powi(2))
        .sum::<f64>()
        / samples.len() as f64)
        .sqrt();
    (rms, f64::from(peak))
}

fn left_channel(samples: &[f32]) -> Vec<f32> {
    samples.iter().step_by(2).copied().collect()
}

fn waveform_error(reference: &[f32], decoded: &[f32], lag: i32) -> f64 {
    let mut energy = 0.0_f64;
    let mut count = 0_usize;
    for (index, sample) in reference.iter().enumerate() {
        let other = index as i32 + lag;
        if other < 0 || other as usize >= decoded.len() {
            continue;
        }
        let delta = f64::from(*sample) - f64::from(decoded[other as usize]);
        energy += delta * delta;
        count += 1;
    }
    (energy / count as f64).sqrt()
}

fn closest_lag(reference: &[f32], decoded: &[f32], lags: impl Iterator<Item = i32>) -> (i32, f64) {
    lags.map(|lag| (lag, waveform_error(reference, decoded, lag)))
        .min_by(|left, right| left.1.total_cmp(&right.1))
        .expect("lag window")
}

fn assert_roundtrip_audio(label: &str, source: &[f32], decoded: &[f32], recorded_samples: usize) {
    assert!(
        source.len().abs_diff(recorded_samples) <= 2,
        "{label}: source sample count {} recorded {recorded_samples}",
        source.len()
    );
    assert!(
        decoded.len().abs_diff(source.len()) <= 2,
        "{label}: sample count source={} decoded={}",
        source.len(),
        decoded.len()
    );
    let (source_rms, source_peak) = pcm_level(source);
    let (decoded_rms, decoded_peak) = pcm_level(decoded);
    let rms_ratio = (decoded_rms / source_rms - 1.0).abs();
    let peak_ratio = (decoded_peak / source_peak - 1.0).abs();
    assert!(
        rms_ratio <= 0.05,
        "{label}: rms {decoded_rms} vs source {source_rms}"
    );
    assert!(
        peak_ratio <= 0.15,
        "{label}: peak {decoded_peak} vs source {source_peak}"
    );
    let reference = left_channel(source);
    let decoded_left = left_channel(decoded);
    let (reference_rms, _) = pcm_level(&reference);
    let limit = 0.2 * reference_rms;
    let (_, aligned_error) = closest_lag(&reference, &decoded_left, -2..=2);
    if aligned_error <= limit {
        return;
    }
    let (sbr_lag, sbr_error) = closest_lag(&reference, &decoded_left, 960..=964);
    assert!(
        (sbr_lag - 962).abs() <= 2 && sbr_error <= limit,
        "{label}: HE decode is not aligned within 2 samples of the source or of the 962-sample SBR delay (lag {sbr_lag}, error {sbr_error})"
    );
}

fn pcm_s16_sha256(path: &std::path::Path) -> String {
    let path = path.to_str().expect("fixture path");
    sha256_hex(ffmpeg([
        "-v",
        "error",
        "-i",
        path,
        "-map",
        "0:a:0",
        "-f",
        "s16le",
        "-acodec",
        "pcm_s16le",
        "-",
    ]))
}

fn roundtrip_settings(encoder: EncoderType) -> EncoderSettings {
    let faac = encoder == EncoderType::Faac;
    EncoderSettings {
        encoder_type: encoder,
        bitrate_kbps: 64,
        bitrate_mode: if faac {
            BitrateMode::Abr
        } else {
            BitrateMode::Cbr
        },
        channels: ChannelConfig::Auto,
        faac_profile: if faac {
            FaacProfile::Auto
        } else {
            FaacProfile::AacLc
        },
        ..native_encoder_settings()
    }
}

#[tokio::test]
async fn committed_m4b_roundtrip_keeps_chapters_and_pcm() {
    let record: serde_json::Value =
        serde_json::from_str(ROUNDTRIP_RECORD).expect("round-trip record");
    let source = std::path::PathBuf::from(ROUNDTRIP_SOURCE);
    assert_eq!(
        sha256_hex(fs::read(&source).expect("round-trip source")),
        record["source_sha256"].as_str().expect("source file hash"),
        "committed round-trip file"
    );
    let source_pcm = decode_pcm_f32(&source);
    let recorded_source_samples = record["lanes"]["source"]["samples"]
        .as_u64()
        .expect("source sample count") as usize;
    if cfg!(target_os = "linux") {
        assert_eq!(
            pcm_s16_sha256(&source),
            record["lanes"]["source"]["pcm_sha256"]
                .as_str()
                .expect("source hash"),
            "committed source PCM"
        );
    }
    assert!(
        source_pcm.len().abs_diff(recorded_source_samples) <= 2,
        "source sample count {} recorded {recorded_source_samples}",
        source_pcm.len()
    );
    let cases = [
        (
            "native_aac",
            roundtrip_settings(EncoderType::NativeAac),
            AacDecoder::Auto,
        ),
        (
            "faac",
            roundtrip_settings(EncoderType::Faac),
            AacDecoder::Auto,
        ),
        (
            "faad_then_native",
            roundtrip_settings(EncoderType::NativeAac),
            AacDecoder::Faad,
        ),
    ];
    let metadata = read_metadata(&source).expect("source metadata");
    assert_eq!(metadata.title.as_deref(), Some("Before Original"));
    assert_eq!(metadata.artist.as_deref(), Some("Before Author"));
    assert_eq!(metadata.genre.as_deref(), Some("Proof"));
    for (label, settings, decoder) in cases {
        let lane = MediaLane::for_inputs(vec![source.clone()])
            .with_encoder(settings)
            .with_aac_decoder(decoder);
        let output = lane.process(Some(metadata.clone())).await;
        let tags = read_metadata(&output).expect("encoded metadata");
        assert_eq!(tags.title.as_deref(), Some("Before Original"), "{label}");
        assert_eq!(tags.artist.as_deref(), Some("Before Author"), "{label}");
        assert_eq!(tags.genre.as_deref(), Some("Proof"), "{label}");
        let chapters = chapters_of(&output);
        assert_eq!(chapters.len(), 2, "{label} chapters");
        assert_eq!(chapters[0].0.as_deref(), Some("Chapter One — café"));
        assert_eq!(chapters[0].1, 0, "{label} chapter start");
        assert_eq!(chapters[1].0.as_deref(), Some("Chapter Two"));
        assert_eq!(chapters[1].1, 2_000, "{label} chapter start");
        if cfg!(target_os = "linux") {
            let pcm = pcm_s16_sha256(&output);
            let expected = record["lanes"][label]["pcm_sha256"]
                .as_str()
                .expect("lane hash");
            assert_eq!(
                pcm, expected,
                "{label} PCM against the recorded before/after hash"
            );
        }
        let recorded_samples = record["lanes"][label]["samples"]
            .as_u64()
            .expect("lane sample count") as usize;
        assert_roundtrip_audio(
            label,
            &source_pcm,
            &decode_pcm_f32(&output),
            recorded_samples,
        );
    }
    assert!(ROUNDTRIP_RECORD.contains("\"before\": 0.27"));
    assert!(ROUNDTRIP_RECORD.contains("\"after\": 0.29"));
}

#[tokio::test]
async fn untagged_he_aac_without_itunsmpb_does_not_shift_by_sbr_delay() {
    let samples = 44_100_u32;
    let lane = MediaLane::with_fixtures(&[f64::from(samples) / f64::from(SAMPLE_RATE)])
        .with_encoder(faac_encoder_settings());
    let mut wav = fs::read(&lane.inputs[0]).expect("fixture value");
    fill_with_filtered_noise(&mut wav[44..]);
    fs::write(&lane.inputs[0], wav).expect("fixture value");
    let source = decode_pcm_f32(&lane.inputs[0]);
    let faac_output = lane.process(None).await;
    let stripped = lane.tmp.path().join("untagged-he.m4b");
    let faac_output = faac_output.to_str().expect("fixture path");
    let stripped_arg = stripped.to_str().expect("fixture path");
    ffmpeg([
        "-y",
        "-i",
        faac_output,
        "-map",
        "0:a",
        "-c",
        "copy",
        "-map_metadata",
        "-1",
        stripped_arg,
    ]);
    let tags = ffprobe_format_tags(&stripped);
    assert_ne!(
        tags.get("encoder").and_then(|value| value.as_str()),
        Some("AudioBook Boss FAAC HE-AAC timing-2"),
        "stripped file must not keep the ABB HE window tag"
    );
    assert!(
        tags.keys()
            .all(|key| !key.to_ascii_lowercase().contains("itunsmpb")),
        "Nero-style HE file has no iTunSMPB: {tags:?}"
    );
    let decoded = decode_pcm_f32(
        &MediaLane::for_inputs(vec![stripped])
            .with_encoder(native_encoder_settings())
            .with_aac_decoder(AacDecoder::Auto)
            .process(None)
            .await,
    );
    let lag = best_signal_lag(&source, &decoded, 4000);
    assert!(
        (lag.abs() - 962).abs() > 100,
        "untagged HE-AAC without iTunSMPB shifted by the 962-sample SBR delay ({lag})"
    );
    assert!(
        lag.abs() <= 2,
        "untagged HE-AAC without iTunSMPB shifted by {lag} samples"
    );
}
