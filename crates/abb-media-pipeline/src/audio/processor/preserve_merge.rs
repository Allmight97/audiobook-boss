use super::workspace::Workspace;
use crate::audio::AudioFile;
use crate::errors::{MediaError, Result};
use crate::execution::ProcessingContext;
use crate::metadata::{AudiobookMetadata, CoverArtPassthroughPolicy};
use abb_ffmpeg::{CodecId, IndexEntry, Input, Medium, Packet, Rational, StreamFacts};
use std::path::{Path, PathBuf};

fn incompatible(detail: &str) -> MediaError {
    MediaError::InvalidInput(format!("Pass-through is unavailable: {detail}."))
}

pub(in crate::audio) fn trimmed_join() -> MediaError {
    incompatible("a source has trimmed or padded audio frames")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinShape {
    extradata: Vec<u8>,
    time_base: Rational,
}

fn join_stream(input: &Input, path: &Path) -> Result<(StreamFacts, JoinShape)> {
    let streams = input.streams();
    if streams
        .iter()
        .filter(|stream| stream.medium == Medium::Audio)
        .count()
        != 1
    {
        return Err(incompatible(
            "each source must contain exactly one audio stream",
        ));
    }
    let encoder_tag = input.tags().get("encoder").map(abb_ffmpeg::Text::display);
    if super::he_timing::is_abb_faac_he(encoder_tag.as_deref()) {
        return Err(incompatible(
            "a source has encoder priming that must be removed at a join",
        ));
    }
    let stream = input
        .best_audio_stream()
        .and_then(|index| streams.into_iter().nth(index))
        .ok_or_else(|| incompatible("an audio stream is missing"))?;
    if stream.codec != CodecId::AAC {
        return Err(incompatible(&format!(
            "merging without re-encoding currently supports AAC; '{}' contains {}",
            crate::errors::sanitize_path_for_display(path),
            stream.codec.name().to_uppercase(),
        )));
    }
    let shape = JoinShape {
        extradata: input
            .stream_extradata(stream.index)
            .ok_or_else(|| incompatible("AAC configuration is missing"))?,
        time_base: stream.time_base,
    };
    Ok((stream, shape))
}

pub(in crate::audio) fn read_join(
    input: &Input,
    path: &Path,
    index: &[IndexEntry],
) -> Result<JoinShape> {
    let (stream, shape) = join_stream(input, path)?;
    let duration = playable_duration(&stream)?;
    let mut timeline = Timeline::default();
    for pair in index.windows(2) {
        let step = pair[1].timestamp - pair[0].timestamp;
        timeline.advance(pair[0].timestamp, step, pair[0].discarded)?;
    }
    if let Some(last) = index.last() {
        let step = timeline.step.unwrap_or(duration);
        timeline.advance(last.timestamp, step, last.discarded)?;
    }
    if timeline.end < duration {
        let mut reopened = crate::metadata::open_input(path)?;
        visit_packets(&mut reopened, &stream, |_| Ok(()))?;
        return Ok(shape);
    }
    timeline.finish(duration)?;
    Ok(shape)
}

fn open_source(file: &AudioFile) -> Result<(Input, StreamFacts, JoinShape)> {
    let path = crate::audio::validate_input_audio_path(&file.path)?;
    let input = crate::metadata::open_input(&path)?;
    let (stream, shape) = join_stream(&input, &path)?;
    Ok((input, stream, shape))
}

fn playable_duration(stream: &StreamFacts) -> Result<i64> {
    stream
        .duration
        .filter(|duration| stream.start_time == Some(0) && *duration > 0)
        .ok_or_else(|| incompatible("a source has a shifted or unknown playable interval"))
}

#[derive(Default)]
struct Timeline {
    end: i64,
    step: Option<i64>,
}

impl Timeline {
    fn advance(&mut self, start: i64, duration: i64, trimmed: bool) -> Result<()> {
        if start != self.end || duration <= 0 {
            return Err(incompatible(
                "a source has priming, gaps, or overlapping timestamps",
            ));
        }
        let step = *self.step.get_or_insert(duration);
        if step != duration || trimmed {
            return Err(trimmed_join());
        }
        self.end = self
            .end
            .checked_add(step)
            .ok_or_else(|| incompatible("the audio timeline is too long"))?;
        Ok(())
    }

    fn advance_packet(&mut self, packet: &Packet) -> Result<()> {
        let trimmed = !matches!(
            packet.skip_samples(),
            Ok(None
                | Some(abb_ffmpeg::SkipSamples {
                    start: 0,
                    end: 0,
                    ..
                }))
        );
        let start = packet
            .pts()
            .filter(|pts| packet.dts() == Some(*pts))
            .ok_or_else(|| incompatible("a source has priming, gaps, or overlapping timestamps"))?;
        self.advance(start, packet.duration(), trimmed)
    }

    fn finish(self, duration: i64) -> Result<i64> {
        if self.end != duration {
            return Err(incompatible(
                "a source's packet duration differs from its playable duration",
            ));
        }
        Ok(self.end)
    }
}

fn visit_packets(
    input: &mut Input,
    stream: &StreamFacts,
    mut visit: impl FnMut(&mut Packet) -> Result<()>,
) -> Result<i64> {
    let duration = playable_duration(stream)?;
    let mut timeline = Timeline::default();
    let mut packet = Packet::new()?;
    while input.read_packet(&mut packet)? {
        if packet.stream_index() != stream.index {
            continue;
        }
        timeline.advance_packet(&packet)?;
        visit(&mut packet)?;
    }
    timeline.finish(duration)
}

type Joinable<'a> = (&'a JoinShape, Option<u32>, Option<u32>);

fn joinable(file: &AudioFile) -> Result<Joinable<'_>> {
    let probed = crate::audio::validate_preservation_source(file)?;
    let shape = probed
        .join
        .as_ref()
        .map_err(|reason| MediaError::InvalidInput(reason.clone()))?;
    Ok((shape, probed.sample_rate, probed.channels))
}

pub(super) fn validate(files: &[AudioFile]) -> Result<()> {
    let mut expected = None;
    for file in files {
        let shape = joinable(file)?;
        if *expected.get_or_insert(shape) != shape {
            return Err(incompatible(
                "Audio configurations, sample rates, or channel layouts differ",
            ));
        }
    }
    Ok(())
}

fn create_output(destination: &Path) -> Result<abb_ffmpeg::Output> {
    let muxer = crate::audio::muxer_for_path(destination)?;
    Ok(abb_ffmpeg::Output::create(
        destination,
        muxer.ffmpeg_name(),
    )?)
}

fn remux(files: &[AudioFile], destination: &Path, context: &ProcessingContext) -> Result<Vec<f64>> {
    validate(files)?;
    let first = files
        .first()
        .ok_or_else(|| incompatible("there are no sources"))?;
    let (input, stream, expected) = open_source(first)?;
    let mut output = create_output(destination)?;
    output.add_stream_copied_from(&input, stream.index)?;
    output.set_stream_time_base(0, expected.time_base)?;
    drop(input);
    let mut muxer = crate::audio::write_output_header(output, &abb_ffmpeg::Tags::default())?;
    let time_base = muxer.stream_time_base(0)?;
    let mut offset = 0_i64;
    let mut durations = Vec::with_capacity(files.len());
    for (source_index, file) in files.iter().enumerate() {
        let (mut input, stream, configuration) = open_source(file)?;
        if configuration != expected {
            return Err(incompatible("Audio configurations differ"));
        }
        let duration = visit_packets(&mut input, &stream, |packet| {
            if context.is_cancelled() {
                return Err(MediaError::cancelled());
            }
            let timestamp = packet
                .dts()
                .and_then(|value| value.checked_add(offset))
                .ok_or_else(|| incompatible("the audio timeline is too long"))?;
            packet.set_pts(Some(timestamp));
            packet.set_dts(Some(timestamp));
            packet.set_stream_index(0);
            packet.clear_position();
            packet.rescale_ts(configuration.time_base, time_base);
            muxer.write_interleaved(packet)?;
            Ok(())
        })?;
        let seconds_per_tick = f64::from(configuration.time_base.numerator)
            / f64::from(configuration.time_base.denominator);
        durations.push(duration as f64 * seconds_per_tick);
        offset = offset
            .checked_add(duration)
            .ok_or_else(|| incompatible("the audio timeline is too long"))?;
        super::preserve::emit_progress(
            context,
            0.5 + 0.5 * (source_index + 1) as f32 / files.len() as f32,
            "Joining original audio without re-encoding...",
        );
    }
    muxer.finish()?;
    Ok(durations)
}

pub(super) fn write_fresh_mux(
    context: &ProcessingContext,
    workspace: &Workspace,
    mut copies: Vec<AudioFile>,
    metadata: Option<AudiobookMetadata>,
    cover_policy: CoverArtPassthroughPolicy,
) -> Result<(PathBuf, Vec<String>)> {
    let staged: PathBuf = workspace
        .dir()
        .join("merged")
        .with_extension(context.output.final_path().extension().unwrap_or_default());
    super::preserve::emit_progress(
        context,
        0.5,
        "Joining original audio without re-encoding...",
    );
    let durations = remux(&copies, &staged, context)?;
    for (probed, duration) in copies
        .iter_mut()
        .filter_map(AudioFile::probed_mut)
        .zip(durations)
    {
        probed.duration = duration;
    }
    if context.is_cancelled() {
        return Err(MediaError::cancelled());
    }
    let sources = super::passthrough_sources_from_audio_files(&copies);
    let mut extracted = crate::metadata::extract_passthrough_metadata(&sources);
    let passthrough_warnings = std::mem::take(&mut extracted.warnings);
    let passthrough = cover_policy.apply_to_passthrough(extracted.into_option());
    let (metadata, passthrough, cover_warning) =
        crate::metadata::prepare_output_cover_art(metadata, passthrough, cover_policy)?;
    context
        .new_emitter()
        .emit_metadata_start("Writing title metadata and chapters...");
    crate::metadata::finalize_artifact_metadata(&staged, metadata.as_ref(), passthrough.as_ref())?;
    Ok((
        staged,
        passthrough_warnings
            .into_iter()
            .chain(cover_warning)
            .collect(),
    ))
}

#[cfg(test)]
#[path = "preserve_merge_tests.rs"]
mod tests;
