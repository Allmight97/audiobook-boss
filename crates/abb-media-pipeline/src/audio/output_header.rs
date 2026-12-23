use crate::errors::{MediaError, Result};

pub fn write_output_header(
    output: abb_ffmpeg::Output,
    options: &abb_ffmpeg::Tags,
) -> Result<abb_ffmpeg::Muxer> {
    #[expect(
        clippy::disallowed_methods,
        reason = "write_output_header owns every output header so an ignored option is an error"
    )]
    let (muxer, unused) = output.write_header(options)?;
    if unused.is_empty() {
        Ok(muxer)
    } else {
        Err(MediaError::General(format!(
            "FFmpeg did not take the output options {}",
            unused.join(", ")
        )))
    }
}

#[cfg(test)]
#[path = "output_header_tests.rs"]
mod tests;
