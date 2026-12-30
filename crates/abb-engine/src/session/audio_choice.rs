use crate::app_settings::EncoderDefaults;
use abb_media_pipeline::audio::{
    allowed_bitrate_mode_kinds_for, default_bitrate_mode_for, encoder_bitrate_range,
    encoder_sample_rates, validate_sample_rate_config, AudioIntent, AudiobookFormat, BitrateMode,
    BitrateModeKind, ChannelConfig, CodecFamily, EncoderAvailability, EncoderSettings, EncoderType,
    FaacProfile, OutputAudio, SampleRateConfig, TitleAudioRequest, ALL_ENCODER_TYPES, AUTO_ENCODER,
    DEFAULT_FAAC_QUALITY, FAAC_QUALITY_PRESETS, FORMATS, NATIVE_SPEED_MAX,
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FaacRateControl {
    #[default]
    Abr,
    Vbr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioEdit {
    Format(AudiobookFormat),
    Intent(AudioIntent),
    Encoder(EncoderType),
    FaacProfile(FaacProfile),
    RateControl(FaacRateControl),
    Quality(u16),
    NativeSpeed(u8),
    Bitrate(u16),
    SampleRate(SampleRateConfig),
    Channels(ChannelConfig),
}

impl AudioEdit {
    fn selects_encode(self) -> bool {
        !matches!(self, Self::Format(_) | Self::Intent(_))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EditResult {
    Changed,
    Same,
    Refused,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EditScope {
    Defaults,
    Title,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioChoice {
    pub format: AudiobookFormat,
    pub intent: AudioIntent,
    pub encoder: EncoderType,
    pub aac_bitrate_kbps: u16,
    pub opus_bitrate_kbps: u16,
    pub faac_profile: FaacProfile,
    pub faac_rate_control: FaacRateControl,
    pub faac_quality: u16,
    pub native_speed: u8,
    pub channels: ChannelConfig,
    pub sample_rate: SampleRateConfig,
}

impl Default for AudioChoice {
    fn default() -> Self {
        let settings = EncoderSettings::default();
        Self {
            format: AudiobookFormat::M4b,
            intent: AudioIntent::Auto,
            encoder: settings.encoder_type,
            aac_bitrate_kbps: settings.bitrate_kbps,
            opus_bitrate_kbps: 64,
            faac_profile: FaacProfile::Auto,
            faac_rate_control: FaacRateControl::Abr,
            faac_quality: DEFAULT_FAAC_QUALITY,
            native_speed: 0,
            channels: ChannelConfig::Auto,
            sample_rate: SampleRateConfig::Auto,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncoderOption {
    pub encoder: EncoderType,
    pub available: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormatOption {
    pub format: AudiobookFormat,
    pub codec_family: CodecFamily,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioChoiceFacts {
    pub format_options: Vec<FormatOption>,
    pub codec_family: CodecFamily,
    pub intent_options: Vec<AudioIntent>,
    pub channel_options: Vec<ChannelConfig>,
    pub effective_encoder: EncoderType,
    pub encoder_options: Vec<EncoderOption>,
    pub encoder_locked: bool,
    pub downmix_warning: bool,
    pub bitrate_mode: BitrateMode,
    pub bitrate_kbps: u16,
    pub bitrate_kbps_min: u16,
    pub bitrate_kbps_max: u16,
    pub allowed_modes: Vec<BitrateModeKind>,
    pub faac_profiles: Vec<FaacProfile>,
    pub native_speed_options: Vec<u8>,
    pub allowed_sample_rates: Vec<u32>,
    pub sample_rate_supported: bool,
    pub estimate_kbps: Option<u16>,
}

impl AudioChoice {
    pub(crate) fn from_defaults(defaults: &EncoderDefaults) -> Self {
        let mut choice = Self::default();
        choice.take_settings(&defaults.settings);
        choice.format = defaults.format;
        choice.intent = defaults.intent;
        choice.sample_rate = defaults.sample_rate;
        choice.fit();
        choice
    }

    pub(crate) fn for_title(&self, request: &TitleAudioRequest) -> Self {
        let mut choice = self.clone();
        choice.take_settings(request.output.encoder_settings());
        choice.format = request.format();
        choice.intent = request.intent;
        choice.sample_rate = request.sample_rate;
        choice
    }

    fn take_settings(&mut self, settings: &EncoderSettings) {
        if settings.encoder_type == EncoderType::Opus {
            self.opus_bitrate_kbps = settings.bitrate_kbps;
        } else {
            self.encoder = settings.encoder_type;
            self.aac_bitrate_kbps = settings.bitrate_kbps;
        }
        self.faac_profile = settings.faac_profile;
        if settings.encoder_type == EncoderType::Faac {
            match settings.bitrate_mode {
                BitrateMode::Vbr(quality) => {
                    self.faac_rate_control = FaacRateControl::Vbr;
                    self.faac_quality = quality;
                }
                BitrateMode::Cbr
                | BitrateMode::Cvbr
                | BitrateMode::Abr
                | BitrateMode::VbrTarget => self.faac_rate_control = FaacRateControl::Abr,
            }
        }
        self.native_speed = settings.native_aac_speed;
        self.channels = settings.channels;
    }

    fn fit(&mut self) {
        let within = |encoder, kbps: u16| {
            let range = encoder_bitrate_range(encoder);
            kbps.clamp(*range.start(), *range.end())
        };
        self.aac_bitrate_kbps = within(self.encoder, self.aac_bitrate_kbps);
        self.opus_bitrate_kbps = within(EncoderType::Opus, self.opus_bitrate_kbps);
        if !FAAC_QUALITY_PRESETS.contains(&self.faac_quality) {
            self.faac_quality = DEFAULT_FAAC_QUALITY;
        }
        self.native_speed = self.native_speed.min(NATIVE_SPEED_MAX);
        self.sample_rate = self.request_sample_rate();
    }

    pub(crate) fn edit(
        &mut self,
        edit: AudioEdit,
        encoders: EncoderAvailability,
        scope: EditScope,
    ) -> EditResult {
        let result = self.apply(edit, encoders);
        let selects = match result {
            EditResult::Changed => true,
            EditResult::Same => scope == EditScope::Title,
            EditResult::Refused => false,
        };
        if selects && edit.selects_encode() {
            self.intent = AudioIntent::Encode;
        }
        result
    }

    fn apply(&mut self, edit: AudioEdit, encoders: EncoderAvailability) -> EditResult {
        match edit {
            AudioEdit::Format(format) => set(&mut self.format, format),
            AudioEdit::Intent(intent) => set(&mut self.intent, intent),
            AudioEdit::Encoder(encoder) => {
                if encoder == EncoderType::Opus || !encoders.offers(encoder) {
                    return EditResult::Refused;
                }
                set(&mut self.encoder, encoder)
            }
            AudioEdit::FaacProfile(profile) => set(&mut self.faac_profile, profile),
            AudioEdit::RateControl(mode) => {
                if self.encoder != EncoderType::Faac {
                    return EditResult::Refused;
                }
                set(&mut self.faac_rate_control, mode)
            }
            AudioEdit::Quality(quality) => {
                if self.encoder != EncoderType::Faac || !FAAC_QUALITY_PRESETS.contains(&quality) {
                    return EditResult::Refused;
                }
                set(&mut self.faac_quality, quality)
            }
            AudioEdit::NativeSpeed(speed) => {
                if speed > NATIVE_SPEED_MAX {
                    return EditResult::Refused;
                }
                set(&mut self.native_speed, speed)
            }
            AudioEdit::Bitrate(kbps) => {
                if !encoder_bitrate_range(self.effective_encoder()).contains(&kbps) {
                    return EditResult::Refused;
                }
                if self.format.is_opus() {
                    set(&mut self.opus_bitrate_kbps, kbps)
                } else {
                    set(&mut self.aac_bitrate_kbps, kbps)
                }
            }
            AudioEdit::SampleRate(rate) => {
                if !self.accepts(rate) {
                    return EditResult::Refused;
                }
                set(&mut self.sample_rate, rate)
            }
            AudioEdit::Channels(channels) => set(&mut self.channels, channels),
        }
    }

    fn effective_encoder(&self) -> EncoderType {
        let chosen = self.settings_encoder();
        if chosen == EncoderType::Auto {
            AUTO_ENCODER
        } else {
            chosen
        }
    }

    fn settings_encoder(&self) -> EncoderType {
        self.format.spec().fixed_encoder().unwrap_or(self.encoder)
    }

    fn allowed_sample_rates(&self) -> &'static [u32] {
        encoder_sample_rates(self.effective_encoder(), self.faac_profile)
    }

    fn accepts(&self, rate: SampleRateConfig) -> bool {
        match rate {
            SampleRateConfig::Auto => true,
            SampleRateConfig::Explicit(hz) => self.allowed_sample_rates().contains(&hz),
        }
    }

    fn bitrate_mode(&self) -> BitrateMode {
        match (self.effective_encoder(), self.faac_rate_control) {
            (EncoderType::Faac, FaacRateControl::Vbr) => BitrateMode::Vbr(self.faac_quality),
            (encoder, _) => default_bitrate_mode_for(encoder),
        }
    }

    fn settings(&self) -> EncoderSettings {
        EncoderSettings {
            encoder_type: self.settings_encoder(),
            bitrate_kbps: if self.format.is_opus() {
                self.opus_bitrate_kbps
            } else {
                self.aac_bitrate_kbps
            },
            bitrate_mode: self.bitrate_mode(),
            channels: self.channels,
            native_aac_speed: self.native_speed,
            faac_profile: self.faac_profile,
        }
    }

    fn request_sample_rate(&self) -> SampleRateConfig {
        if validate_sample_rate_config(&self.sample_rate).is_ok() {
            self.sample_rate
        } else {
            SampleRateConfig::Auto
        }
    }

    pub(crate) fn request(&self) -> TitleAudioRequest {
        TitleAudioRequest {
            output: OutputAudio::new(self.format, self.settings()),
            intent: self.intent,
            sample_rate: self.request_sample_rate(),
        }
    }

    pub(crate) fn defaults(&self) -> EncoderDefaults {
        EncoderDefaults {
            format: self.format,
            intent: self.intent,
            settings: self.settings(),
            sample_rate: self.request_sample_rate(),
        }
    }

    pub(crate) fn facts(&self, encoders: EncoderAvailability) -> AudioChoiceFacts {
        let encoder = self.effective_encoder();
        let bitrate_range = encoder_bitrate_range(encoder);
        let settings = self.settings();
        let spec = self.format.spec();
        AudioChoiceFacts {
            format_options: FORMATS
                .into_iter()
                .map(|spec| FormatOption {
                    format: spec.format,
                    codec_family: spec.codec_family,
                })
                .collect(),
            codec_family: spec.codec_family,
            intent_options: AudioIntent::ALL.to_vec(),
            channel_options: ChannelConfig::ALL.to_vec(),
            effective_encoder: encoder,
            encoder_options: ALL_ENCODER_TYPES
                .into_iter()
                .filter(|encoder| *encoder != EncoderType::Auto && spec.encoders.contains(encoder))
                .map(|encoder| EncoderOption {
                    encoder,
                    available: encoders.offers(encoder),
                })
                .collect(),
            encoder_locked: spec.fixed_encoder().is_some(),
            downmix_warning: false,
            bitrate_mode: settings.bitrate_mode,
            bitrate_kbps: settings.bitrate_kbps,
            bitrate_kbps_min: *bitrate_range.start(),
            bitrate_kbps_max: *bitrate_range.end(),
            allowed_modes: allowed_bitrate_mode_kinds_for(encoder).to_vec(),
            faac_profiles: if encoder == EncoderType::Faac {
                FaacProfile::ALL.to_vec()
            } else {
                Vec::new()
            },
            native_speed_options: (0..=NATIVE_SPEED_MAX).collect(),
            allowed_sample_rates: self.allowed_sample_rates().to_vec(),
            sample_rate_supported: self.accepts(self.sample_rate),
            estimate_kbps: settings.bitrate_mode.fixed_kbps(settings.bitrate_kbps),
        }
    }
}

fn set<T: PartialEq>(slot: &mut T, value: T) -> EditResult {
    if *slot == value {
        return EditResult::Same;
    }
    *slot = value;
    EditResult::Changed
}

#[cfg(test)]
#[path = "audio_choice_tests.rs"]
mod tests;
