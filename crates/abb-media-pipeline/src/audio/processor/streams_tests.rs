use super::{
    aac_object_type_from_parameters, build_aac_decoder_candidates_for_object_type,
    build_decoder_candidates_from_parameters, detect_aac_decoder_availability,
    parse_aac_audio_object_type, AacDecoder, AacDecoderAvailability, AudioStreamParams,
    DecoderCandidate,
};
use abb_ffmpeg::{profile, AudioFrame, AudioShape, ChannelLayout, CodecId, Rational, SampleFormat};

fn stream_params(codec: CodecId, profile: i32, extradata: Option<Vec<u8>>) -> AudioStreamParams {
    AudioStreamParams {
        index: 0,
        codec,
        profile,
        sample_rate: 44_100,
        bit_rate: 0,
        time_base: Rational::new(1, 44_100),
        duration: None,
        extradata,
    }
}

const FIVE_POINT_ONE_SIDE: u64 = 0x60f;

#[test]
fn coherent_downmix_keeps_float_samples_within_full_scale() {
    let format = SampleFormat::F32_PLANAR;
    let shape = |layout| AudioShape {
        format,
        layout,
        rate: 44_100,
    };
    let surround = ChannelLayout::from_mask(FIVE_POINT_ONE_SIDE).expect("5.1 layout");
    for (input_layout, output_layout) in [
        (ChannelLayout::default_for(2), ChannelLayout::default_for(1)),
        (surround, ChannelLayout::default_for(2)),
    ] {
        let mut input = AudioFrame::allocate(format, input_layout, 44_100, 1_024).expect("input");
        for channel in 0..usize::from(input_layout.channels()) {
            let plane = input.plane_f32_mut(channel).expect("input plane");
            for (index, sample) in plane.iter_mut().enumerate() {
                *sample = 0.9 * (std::f32::consts::TAU * index as f32 / 100.0).sin();
            }
        }
        let mut resampler = abb_ffmpeg::Resampler::new(
            shape(input_layout),
            shape(output_layout),
            &super::resampler_options().expect("options"),
        )
        .expect("create normalized downmix");
        let mut output =
            AudioFrame::allocate(format, output_layout, 44_100, input.samples()).expect("output");
        resampler
            .convert(&input, &mut output)
            .expect("downmix coherent signal");
        assert_eq!(output.samples(), input.samples());
        for channel in 0..usize::from(output_layout.channels()) {
            for (actual, expected) in output
                .plane_f32(channel)
                .expect("output plane")
                .iter()
                .zip(input.plane_f32(0).expect("first input plane"))
            {
                assert!(
                    (actual - expected).abs() < 0.000_01,
                    "{input_layout:?} -> {output_layout:?}: {actual} differs from {expected}"
                );
            }
        }
    }
}

#[test]
fn linked_ffmpeg_provides_required_aac_decoders() {
    let availability = detect_aac_decoder_availability();

    assert!(availability.default_aac, "FFmpeg AAC decoder is not linked");
    assert_eq!(
        availability.aac_at,
        cfg!(target_os = "macos"),
        "Apple AAC decoder linkage must match the macOS target"
    );
}

#[test]
fn aac_candidates_put_apple_first_only_for_xhe_aac() {
    const DEFAULT: DecoderCandidate = DecoderCandidate::Default;
    const APPLE: DecoderCandidate = DecoderCandidate::Named("aac_at");
    for (object_type, aac_at, expected) in [
        (2, true, vec![DEFAULT, APPLE]),
        (2, false, vec![DEFAULT]),
        (42, true, vec![APPLE, DEFAULT]),
        (42, false, vec![DEFAULT]),
    ] {
        let availability = AacDecoderAvailability {
            default_aac: true,
            aac_at,
        };
        let expected: Vec<_> = expected
            .into_iter()
            .filter(|candidate| cfg!(target_os = "macos") || *candidate != APPLE)
            .collect();
        assert_eq!(
            build_aac_decoder_candidates_for_object_type(availability, Some(object_type)),
            expected,
            "object type {object_type}, aac_at {aac_at}"
        );
    }
}

#[test]
fn a_chosen_faad_is_the_only_candidate_for_the_profiles_it_decodes_and_never_offered_otherwise() {
    for (codec, profile, faad) in [
        (CodecId::AAC, profile::UNKNOWN, true),
        (CodecId::AAC, profile::AAC_LOW, true),
        (CodecId::AAC, profile::AAC_HE, true),
        (CodecId::AAC, profile::AAC_HE_V2, true),
        (CodecId::AAC, profile::AAC_MAIN, false),
        (CodecId::AAC, profile::AAC_LD, false),
        (CodecId::AAC, profile::AAC_ELD, false),
        (CodecId::AAC, profile::AAC_USAC, false),
        (CodecId::MP3, profile::UNKNOWN, false),
    ] {
        let params = stream_params(codec, profile, None);
        let candidates = build_decoder_candidates_from_parameters(&params, AacDecoder::Faad);
        if faad {
            assert_eq!(candidates, [DecoderCandidate::Faad], "{codec:?} {profile}");
        } else {
            assert!(
                candidates.contains(&DecoderCandidate::Default)
                    && !candidates.contains(&DecoderCandidate::Faad),
                "{codec:?} {profile}: {candidates:?}"
            );
        }
        if codec == CodecId::MP3 {
            assert_eq!(candidates, [DecoderCandidate::Default]);
        }
    }
}

#[test]
fn non_aac_extradata_is_not_read_as_an_aac_object_type() {
    let params = stream_params(CodecId::FLAC, profile::UNKNOWN, Some(vec![0x28, 0x00]));

    assert_eq!(aac_object_type_from_parameters(&params), None);
}

#[test]
fn parses_aac_audio_object_types_from_extradata() {
    assert_eq!(parse_aac_audio_object_type(&[0x12, 0x12]), Some(2));
    assert_eq!(
        parse_aac_audio_object_type(&[0xF9, 0x48, 0x44, 0x22]),
        Some(42)
    );
}
