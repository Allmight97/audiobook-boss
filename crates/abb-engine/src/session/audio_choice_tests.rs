use super::*;

const WITHOUT_APPLE_AAC: EncoderAvailability = EncoderAvailability {
    aac_at: false,
    native_aac: true,
};

#[test]
fn fresh_defaults_are_m4b_auto_native_aac_at_65_kbps_constant() {
    let request = AudioChoice::default().request();

    assert_eq!(request.intent, AudioIntent::Auto);
    let abb_media_pipeline::audio::OutputAudio::M4b { settings } = request.output else {
        panic!("fresh defaults are M4B: {:?}", request.output);
    };
    assert_eq!(settings.encoder_type, EncoderType::NativeAac);
    assert_eq!(settings.bitrate_kbps, 65);
    assert_eq!(settings.bitrate_mode, BitrateMode::Cbr);
}

#[test]
fn editing_how_audio_is_encoded_selects_encode() {
    let mut choice = AudioChoice::default();

    choice.edit(
        AudioEdit::Bitrate(96),
        WITHOUT_APPLE_AAC,
        EditScope::Defaults,
    );
    assert_eq!(choice.intent, AudioIntent::Encode);

    let mut title = AudioChoice::default();
    title.edit(
        AudioEdit::Channels(ChannelConfig::Auto),
        WITHOUT_APPLE_AAC,
        EditScope::Title,
    );
    assert_eq!(title.intent, AudioIntent::Encode);
    let mut defaults = AudioChoice::default();
    defaults.edit(
        AudioEdit::Channels(ChannelConfig::Auto),
        WITHOUT_APPLE_AAC,
        EditScope::Defaults,
    );
    assert_eq!(defaults.intent, AudioIntent::Auto);

    let mut format = AudioChoice::default();
    format.edit(
        AudioEdit::Format(AudiobookFormat::M4aOpus),
        WITHOUT_APPLE_AAC,
        EditScope::Title,
    );
    assert_eq!(format.intent, AudioIntent::Auto);
}

#[test]
fn aac_and_opus_keep_their_own_bitrates_across_format_switches() {
    let mut choice = AudioChoice::default();
    choice.edit(
        AudioEdit::Bitrate(96),
        WITHOUT_APPLE_AAC,
        EditScope::Defaults,
    );
    choice.edit(
        AudioEdit::Format(AudiobookFormat::MkaOpus),
        WITHOUT_APPLE_AAC,
        EditScope::Defaults,
    );
    choice.edit(
        AudioEdit::Bitrate(40),
        WITHOUT_APPLE_AAC,
        EditScope::Defaults,
    );

    let opus = choice.request().output.encoder_settings().clone();
    assert_eq!(
        (opus.encoder_type, opus.bitrate_kbps, opus.bitrate_mode),
        (EncoderType::Opus, 40, BitrateMode::VbrTarget)
    );
    choice.edit(
        AudioEdit::Format(AudiobookFormat::M4b),
        WITHOUT_APPLE_AAC,
        EditScope::Defaults,
    );
    let aac = choice.request().output.encoder_settings().clone();
    assert_eq!(
        (aac.encoder_type, aac.bitrate_kbps),
        (EncoderType::NativeAac, 96)
    );
}

#[test]
fn values_outside_the_capabilities_are_refused() {
    let mut choice = AudioChoice::default();

    for edit in [
        AudioEdit::Bitrate(1_153),
        AudioEdit::Encoder(EncoderType::AacAt),
        AudioEdit::Encoder(EncoderType::Opus),
        AudioEdit::NativeSpeed(9),
        AudioEdit::Quality(100),
        AudioEdit::SampleRate(SampleRateConfig::Explicit(12_345)),
    ] {
        let before = choice.clone();
        assert_eq!(
            choice.edit(edit, WITHOUT_APPLE_AAC, EditScope::Title),
            EditResult::Refused,
            "{edit:?}"
        );
        assert_eq!(choice, before, "{edit:?} changed the choice");
    }
}

#[test]
fn facts_name_the_speed_range_and_the_bitrate_the_request_carries() {
    let mut choice = AudioChoice::default();
    choice.edit(
        AudioEdit::Bitrate(96),
        WITHOUT_APPLE_AAC,
        EditScope::Defaults,
    );

    let facts = choice.facts(WITHOUT_APPLE_AAC);
    assert_eq!(facts.bitrate_kbps, 96);
    assert_eq!(facts.native_speed_options, [0, 1, 2, 3, 4]);

    choice.edit(
        AudioEdit::Format(AudiobookFormat::MkaOpus),
        WITHOUT_APPLE_AAC,
        EditScope::Defaults,
    );
    choice.edit(
        AudioEdit::Bitrate(40),
        WITHOUT_APPLE_AAC,
        EditScope::Defaults,
    );
    let opus = choice.facts(WITHOUT_APPLE_AAC);
    assert_eq!(
        (opus.bitrate_kbps, opus.codec_family),
        (40, CodecFamily::Opus)
    );
}

#[test]
fn faac_quality_owns_the_bitrate_and_has_no_estimate() {
    let mut choice = AudioChoice::default();
    choice.edit(
        AudioEdit::Encoder(EncoderType::Faac),
        WITHOUT_APPLE_AAC,
        EditScope::Defaults,
    );
    assert_eq!(
        choice.facts(WITHOUT_APPLE_AAC).bitrate_mode,
        BitrateMode::Abr
    );
    assert_eq!(choice.facts(WITHOUT_APPLE_AAC).estimate_kbps, Some(65));

    choice.edit(
        AudioEdit::RateControl(FaacRateControl::Vbr),
        WITHOUT_APPLE_AAC,
        EditScope::Defaults,
    );
    choice.edit(
        AudioEdit::Quality(200),
        WITHOUT_APPLE_AAC,
        EditScope::Defaults,
    );

    let facts = choice.facts(WITHOUT_APPLE_AAC);
    assert_eq!(facts.bitrate_mode, BitrateMode::Vbr(200));
    assert_eq!(facts.estimate_kbps, None);
}

#[test]
fn an_explicit_rate_the_encoder_rejects_is_kept_for_the_user_to_replace() {
    let mut choice = AudioChoice::default();
    choice.edit(
        AudioEdit::SampleRate(SampleRateConfig::Explicit(22_050)),
        WITHOUT_APPLE_AAC,
        EditScope::Defaults,
    );
    choice.edit(
        AudioEdit::Encoder(EncoderType::Faac),
        WITHOUT_APPLE_AAC,
        EditScope::Defaults,
    );
    choice.edit(
        AudioEdit::FaacProfile(FaacProfile::HeAacV1),
        WITHOUT_APPLE_AAC,
        EditScope::Defaults,
    );
    choice.fit();

    assert_eq!(choice.sample_rate, SampleRateConfig::Explicit(22_050));
    let facts = choice.facts(WITHOUT_APPLE_AAC);
    assert!(!facts.sample_rate_supported);
    assert_eq!(facts.allowed_sample_rates, [32_000, 44_100, 48_000]);
    assert_eq!(
        choice.request().sample_rate,
        SampleRateConfig::Explicit(22_050)
    );
}

#[test]
fn saved_defaults_are_fitted_to_the_capabilities() {
    let defaults = EncoderDefaults {
        format: AudiobookFormat::M4b,
        intent: AudioIntent::Encode,
        settings: EncoderSettings {
            bitrate_kbps: 2_000,
            native_aac_speed: 12,
            ..EncoderSettings::default()
        },
        sample_rate: SampleRateConfig::Explicit(12_345),
    };

    let choice = AudioChoice::from_defaults(&defaults);

    assert_eq!(choice.aac_bitrate_kbps, 1_152);
    assert_eq!(choice.native_speed, 4);
    assert_eq!(choice.sample_rate, SampleRateConfig::Auto);
    assert_eq!(choice.intent, AudioIntent::Encode);
}

#[test]
fn an_opus_title_keeps_its_bitrate_off_the_aac_choice_when_it_returns_to_m4b() {
    let defaults = AudioChoice::default();
    let aac_bitrate = defaults.aac_bitrate_kbps;
    let opus = TitleAudioRequest {
        output: OutputAudio::MkaOpus {
            settings: EncoderSettings {
                encoder_type: EncoderType::Opus,
                bitrate_kbps: 12,
                ..EncoderSettings::default()
            },
        },
        intent: AudioIntent::Encode,
        sample_rate: SampleRateConfig::Auto,
    };

    let mut title = defaults.for_title(&opus);

    assert!(
        aac_bitrate >= 16,
        "AAC's minimum is above this Opus bitrate"
    );
    assert_eq!(title.opus_bitrate_kbps, 12);
    assert_eq!(title.aac_bitrate_kbps, aac_bitrate);
    assert_eq!(
        title.edit(
            AudioEdit::Format(AudiobookFormat::M4b),
            WITHOUT_APPLE_AAC,
            EditScope::Title,
        ),
        EditResult::Changed
    );
    let restored = title.request();
    let settings = restored.output.encoder_settings();
    assert_eq!(
        (settings.encoder_type, settings.bitrate_kbps),
        (EncoderType::NativeAac, aac_bitrate)
    );
}

#[test]
fn a_title_choice_is_the_defaults_with_its_own_request_on_top() {
    let mut defaults = AudioChoice::default();
    defaults.edit(
        AudioEdit::Format(AudiobookFormat::M4aOpus),
        WITHOUT_APPLE_AAC,
        EditScope::Defaults,
    );
    defaults.edit(
        AudioEdit::Bitrate(48),
        WITHOUT_APPLE_AAC,
        EditScope::Defaults,
    );
    let request = crate::test_cases::support::audio::default_m4b(AudioIntent::Preserve);

    let title = defaults.for_title(&request);

    assert_eq!(
        (title.format, title.intent),
        (AudiobookFormat::M4b, AudioIntent::Preserve)
    );
    assert_eq!(title.opus_bitrate_kbps, 48);
}

#[test]
fn encoder_choices_are_engine_facts_for_the_selected_format_and_build() {
    let mut choice = super::AudioChoice::default();
    let facts = choice.facts(WITHOUT_APPLE_AAC);
    assert!(facts.encoder_options.iter().all(|option| !matches!(
        option.encoder,
        abb_media_pipeline::audio::EncoderType::Opus | abb_media_pipeline::audio::EncoderType::Auto
    )));
    assert!(facts.encoder_options.iter().any(|option| option.encoder
        == abb_media_pipeline::audio::EncoderType::AacAt
        && !option.available));
    choice.format = abb_media_pipeline::audio::AudiobookFormat::MkaOpus;
    let facts = choice.facts(WITHOUT_APPLE_AAC);
    assert!(facts.encoder_locked);
    assert_eq!(
        facts
            .encoder_options
            .iter()
            .map(|option| option.encoder)
            .collect::<Vec<_>>(),
        [abb_media_pipeline::audio::EncoderType::Opus]
    );
}
