mod context;
mod faac;
mod options;
mod pieces;
mod session;
mod write;

pub(super) use context::setup_encoder;
pub(crate) use faac::library_version as faac_library_version;
pub(super) use pieces::worth_splitting;
pub(crate) use session::EncoderSession;

pub(super) fn validate_faac_configuration(
    settings: &crate::audio::EncoderSettings,
    rate: u32,
    channels: u32,
) -> crate::errors::Result<()> {
    faac::FaacEncoder::open(rate, channels as i32, settings).map(|_| ())
}
