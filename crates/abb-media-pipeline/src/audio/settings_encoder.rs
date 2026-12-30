use crate::errors::{MediaError, Result};
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EncoderType {
    Auto,
    AacAt,
    NativeAac,
    Faac,
    Opus,
}

impl fmt::Display for EncoderType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let label = match self {
            EncoderType::Auto => "auto",
            EncoderType::AacAt => "aac_at",
            EncoderType::NativeAac => "native_aac",
            EncoderType::Faac => "faac",
            EncoderType::Opus => "opus",
        };
        write!(f, "{}", label)
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FaacProfile {
    #[default]
    Auto,
    AacLc,
    HeAacV1,
}

impl FaacProfile {
    pub const ALL: [Self; 3] = [Self::Auto, Self::AacLc, Self::HeAacV1];
}

pub const FAAC_QUALITY_PRESETS: &[u16] = &[50, 100, 200];
pub const DEFAULT_FAAC_QUALITY: u16 = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BitrateMode {
    Cbr,
    Cvbr,
    Abr,
    Vbr(u16),
    VbrTarget,
}

impl BitrateMode {
    pub fn fixed_kbps(self, bitrate_kbps: u16) -> Option<u16> {
        match self {
            Self::Vbr(_) => None,
            Self::Cbr | Self::Cvbr | Self::Abr | Self::VbrTarget => Some(bitrate_kbps),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BitrateModeKind {
    Cbr,
    Cvbr,
    Abr,
    Vbr,
}

impl BitrateModeKind {
    fn from_mode(mode: BitrateMode) -> Self {
        match mode {
            BitrateMode::Cbr => Self::Cbr,
            BitrateMode::Cvbr => Self::Cvbr,
            BitrateMode::Abr => Self::Abr,
            BitrateMode::Vbr(_) | BitrateMode::VbrTarget => Self::Vbr,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ChannelConfig {
    Auto,
    Mono,
    Stereo,
}

impl ChannelConfig {
    pub const ALL: [Self; 3] = [Self::Auto, Self::Mono, Self::Stereo];

    pub fn forced_channels(self) -> Option<u8> {
        match self {
            ChannelConfig::Auto => None,
            ChannelConfig::Mono => Some(1),
            ChannelConfig::Stereo => Some(2),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncoderSettings {
    pub encoder_type: EncoderType,
    pub bitrate_kbps: u16,
    pub bitrate_mode: BitrateMode,
    pub channels: ChannelConfig,
    pub native_aac_speed: u8,
    pub faac_profile: FaacProfile,
}

impl Default for EncoderSettings {
    fn default() -> Self {
        Self {
            encoder_type: EncoderType::NativeAac,
            bitrate_kbps: 65,
            bitrate_mode: BitrateMode::Cbr,
            channels: ChannelConfig::Auto,
            native_aac_speed: 0,
            faac_profile: FaacProfile::Auto,
        }
    }
}

impl EncoderSettings {
    pub(in crate::audio) fn resolve_encoder(&mut self, encoder: EncoderType) {
        if self.encoder_type == EncoderType::Auto
            && !allowed_bitrate_mode_kinds_for(encoder)
                .contains(&BitrateModeKind::from_mode(self.bitrate_mode))
        {
            self.bitrate_mode = default_bitrate_mode_for(encoder);
        }
        self.encoder_type = encoder;
    }
}

pub const ALL_ENCODER_TYPES: [EncoderType; 5] = [
    EncoderType::Auto,
    EncoderType::AacAt,
    EncoderType::NativeAac,
    EncoderType::Faac,
    EncoderType::Opus,
];

const MAX_ENCODER_BITRATE: u16 = 1152;
pub const NATIVE_SPEED_MAX: u8 = 4;

pub fn encoder_bitrate_range(encoder: EncoderType) -> std::ops::RangeInclusive<u16> {
    if encoder == EncoderType::Opus {
        6..=510
    } else {
        1..=MAX_ENCODER_BITRATE
    }
}

pub fn allowed_bitrate_mode_kinds_for(encoder_type: EncoderType) -> &'static [BitrateModeKind] {
    match encoder_type {
        EncoderType::Opus => &[BitrateModeKind::Vbr],
        EncoderType::AacAt => &[BitrateModeKind::Cvbr],
        EncoderType::Auto | EncoderType::NativeAac => &[BitrateModeKind::Cbr],
        EncoderType::Faac => &[BitrateModeKind::Abr, BitrateModeKind::Vbr],
    }
}

pub fn default_bitrate_mode_for(encoder_type: EncoderType) -> BitrateMode {
    match encoder_type {
        EncoderType::Auto | EncoderType::NativeAac => BitrateMode::Cbr,
        EncoderType::AacAt => BitrateMode::Cvbr,
        EncoderType::Faac => BitrateMode::Abr,
        EncoderType::Opus => BitrateMode::VbrTarget,
    }
}

pub fn validate_encoder_settings(settings: &EncoderSettings) -> Result<()> {
    if (settings.encoder_type == EncoderType::Opus)
        != (settings.bitrate_mode == BitrateMode::VbrTarget)
    {
        return Err(MediaError::InvalidInput(
            "Opus uses a VBR target bitrate.".into(),
        ));
    }
    let bitrate_range = encoder_bitrate_range(settings.encoder_type);
    if !matches!(settings.bitrate_mode, BitrateMode::Vbr(_))
        && !bitrate_range.contains(&settings.bitrate_kbps)
    {
        return Err(MediaError::InvalidInput(format!(
            "Target bitrate must be {}..={} kbps; the encoder, sample rate and channels may lower this ceiling.",
            bitrate_range.start(),
            bitrate_range.end()
        )));
    }
    if matches!(
        settings.encoder_type,
        EncoderType::NativeAac | EncoderType::Auto
    ) && settings.native_aac_speed > NATIVE_SPEED_MAX
    {
        return Err(MediaError::InvalidInput(format!(
            "NMR speed must be 0..={NATIVE_SPEED_MAX}"
        )));
    }
    validate_encoder_mode_combo(settings.encoder_type, settings.bitrate_mode)?;
    validate_bitrate_mode(settings.encoder_type, settings.bitrate_mode)?;

    Ok(())
}

pub(super) fn validate_native_target_bitrate(
    bitrate_kbps: u16,
    sample_rate: u32,
    channels: u32,
) -> Result<()> {
    let max_bps = 6 * u64::from(sample_rate) * u64::from(channels);
    if u64::from(bitrate_kbps) * 1000 > max_bps {
        return Err(MediaError::InvalidInput(format!(
            "Native target bitrate exceeds {} kbps at {sample_rate} Hz / {channels} channel(s)",
            max_bps / 1000
        )));
    }
    Ok(())
}

fn validate_bitrate_mode(encoder: EncoderType, mode: BitrateMode) -> Result<()> {
    let BitrateMode::Vbr(quality) = mode else {
        return Ok(());
    };
    if encoder == EncoderType::Faac && FAAC_QUALITY_PRESETS.contains(&quality) {
        return Ok(());
    }
    Err(MediaError::InvalidInput(format!(
        "Unsupported VBR quality {quality} for {encoder}."
    )))
}

fn validate_encoder_mode_combo(encoder_type: EncoderType, mode: BitrateMode) -> Result<()> {
    let allowed =
        allowed_bitrate_mode_kinds_for(encoder_type).contains(&BitrateModeKind::from_mode(mode));
    if allowed {
        Ok(())
    } else {
        Err(MediaError::InvalidInput(format!(
            "Bitrate mode {:?} is not supported for encoder {:?}",
            mode, encoder_type
        )))
    }
}

fn is_native_nmr_available() -> bool {
    let mut options = abb_ffmpeg::Tags::default();
    let step = abb_ffmpeg::Step::OpenEncoder;
    options.push("aac_coder", "nmr", step).is_ok()
        && options
            .push("aac_nmr_speed", &NATIVE_SPEED_MAX.to_string(), step)
            .is_ok()
        && abb_ffmpeg::encoder_takes_options("aac", &options)
}

pub(super) fn linked_encoder_available(encoder: EncoderType) -> bool {
    match encoder {
        EncoderType::NativeAac => is_native_nmr_available(),
        EncoderType::AacAt => cfg!(target_os = "macos") && abb_ffmpeg::has_encoder("aac_at"),
        EncoderType::Faac => true,
        EncoderType::Opus => abb_ffmpeg::has_encoder("libopus"),
        EncoderType::Auto => false,
    }
}

pub const AUTO_ENCODER: EncoderType = EncoderType::NativeAac;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EncoderAvailability {
    pub aac_at: bool,
    pub native_aac: bool,
}

impl EncoderAvailability {
    pub fn detect() -> Self {
        Self {
            aac_at: linked_encoder_available(EncoderType::AacAt),
            native_aac: linked_encoder_available(EncoderType::NativeAac),
        }
    }

    pub fn offers(self, encoder: EncoderType) -> bool {
        match encoder {
            EncoderType::AacAt => self.aac_at,
            EncoderType::NativeAac => self.native_aac,
            EncoderType::Auto | EncoderType::Faac | EncoderType::Opus => true,
        }
    }
}

pub(super) fn validate_encoder_available(requested: EncoderType, available: bool) -> Result<()> {
    if available {
        return Ok(());
    }
    let message = match requested {
        EncoderType::AacAt if cfg!(target_os = "macos") => {
            "Apple AAC is unavailable in this build."
        }
        EncoderType::AacAt => "Apple AAC (aac_at) is only available on macOS.",
        EncoderType::NativeAac => "Native AAC (FFmpeg) is unavailable in this build.",
        EncoderType::Opus => "Opus is unavailable in this build.",
        EncoderType::Auto | EncoderType::Faac => {
            unreachable!("{requested} is not a linked encoder")
        }
    };
    Err(MediaError::InvalidInput(message.into()))
}

pub fn resolve_encoder_name(encoder_type: EncoderType) -> &'static str {
    match encoder_type {
        EncoderType::Auto => unreachable!("resolve_encoder_name requires a resolved encoder type"),
        EncoderType::NativeAac => "aac",
        EncoderType::AacAt => "aac_at",
        EncoderType::Faac => "faac",
        EncoderType::Opus => "libopus",
    }
}
