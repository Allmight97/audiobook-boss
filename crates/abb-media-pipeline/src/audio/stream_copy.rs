use std::path::Path;

use crate::errors::{MediaError, Result};

pub fn stream_copy_to_mp4(
    input: &Path,
    output: &Path,
    demuxer_options: &[(&str, &str)],
    is_stopped: impl Fn() -> bool,
    mut on_fraction: impl FnMut(f32),
) -> Result<()> {
    let mut input = open_with_options(input, demuxer_options)?;
    let mut out = abb_ffmpeg::Output::create(output, crate::audio::Muxer::Mp4.ffmpeg_name())
        .map_err(|error| failure("creating the output", error))?;
    let mapping = copy_streams(&input, &mut out)?;
    let chapters = input.chapters();
    copy_chapters(&chapters, &mut out)?;
    out.set_tags(&input.tags())
        .map_err(|error| failure("copying the tags", error))?;
    let mut muxer = crate::audio::write_output_header(out, &abb_ffmpeg::Tags::default())
        .map_err(|error| failure("writing the output header", error))?;
    copy_packets(
        &mut input,
        &mut muxer,
        &mapping,
        &is_stopped,
        &mut on_fraction,
    )?;
    muxer
        .finish()
        .map_err(|error| failure("finishing the output", error))?;
    crate::metadata::verify_chapters(output, &crate::metadata::chapter_specs(&chapters))
        .map_err(|error| failure("checking the chapters", error))
}

fn failure(step: &str, detail: impl std::fmt::Display) -> MediaError {
    MediaError::General(format!("{step}: {detail}"))
}

fn open_with_options(input: &Path, options: &[(&str, &str)]) -> Result<abb_ffmpeg::Input> {
    let mut secret = abb_ffmpeg::SecretOptions::default();
    for (name, value) in options {
        secret
            .push(name, value)
            .map_err(|error| failure("opening the download", error))?;
    }
    let opened = abb_ffmpeg::Input::open(input, &secret)
        .map_err(|error| failure("opening the download", error))?;
    if opened.unused_options.is_empty() {
        Ok(opened.input)
    } else {
        Err(failure(
            "opening the download",
            format!(
                "FFmpeg did not take the options {}",
                opened.unused_options.join(", ")
            ),
        ))
    }
}

fn is_copied(stream: &abb_ffmpeg::StreamFacts) -> bool {
    use abb_ffmpeg::{Disposition, Medium};
    stream.medium == Medium::Audio
        || (stream.medium == Medium::Video
            && stream.disposition.contains(Disposition::ATTACHED_PIC))
}

fn copy_streams(
    input: &abb_ffmpeg::Input,
    output: &mut abb_ffmpeg::Output,
) -> Result<Vec<Option<usize>>> {
    let streams = input.streams();
    let mut mapping = vec![None; streams.len()];
    for istream in streams.iter().filter(|stream| is_copied(stream)) {
        let index = output
            .add_stream_copied_from(input, istream.index)
            .map_err(|error| failure("creating an output stream", error))?;
        output
            .set_stream_time_base(index, istream.time_base)
            .and_then(|()| output.set_stream_tags(index, &istream.tags))
            .and_then(|()| {
                output.set_stream_disposition_and_clear_codec_tag(index, istream.disposition)
            })
            .map_err(|error| failure("creating an output stream", error))?;
        mapping[istream.index] = Some(index);
    }
    Ok(mapping)
}

fn copy_chapters(chapters: &[abb_ffmpeg::Chapter], output: &mut abb_ffmpeg::Output) -> Result<()> {
    for chapter in chapters {
        crate::metadata::titled_chapter(chapter)
            .and_then(|chapter| output.add_chapter(&chapter))
            .map_err(|error| failure(&format!("copying chapter {}", chapter.id), error))?;
    }
    Ok(())
}

fn copy_packets(
    input: &mut abb_ffmpeg::Input,
    muxer: &mut abb_ffmpeg::Muxer,
    mapping: &[Option<usize>],
    is_stopped: &impl Fn() -> bool,
    on_fraction: &mut impl FnMut(f32),
) -> Result<()> {
    let duration_seconds = input.duration_micros().unwrap_or(0) as f64 / 1_000_000.0;
    let time_bases: Vec<abb_ffmpeg::Rational> = input
        .streams()
        .iter()
        .map(|stream| stream.time_base)
        .collect();
    let mut packet = abb_ffmpeg::Packet::new().map_err(|error| failure("reading audio", error))?;
    while next_packet(input, &mut packet, is_stopped)? {
        let Some(out_index) = mapping.get(packet.stream_index()).copied().flatten() else {
            continue;
        };
        let in_base = time_bases
            .get(packet.stream_index())
            .copied()
            .ok_or_else(|| failure("reading audio", "a packet names a missing stream"))?;
        if let Some(fraction) = packet_fraction(packet.pts(), in_base, duration_seconds) {
            on_fraction(fraction);
        }
        let out_base = muxer
            .stream_time_base(out_index)
            .map_err(|error| failure("writing audio", error))?;
        packet.set_stream_index(out_index);
        packet.rescale_ts(in_base, out_base);
        muxer
            .write_interleaved(&mut packet)
            .map_err(|error| failure("writing audio", error))?;
    }
    Ok(())
}

fn next_packet(
    input: &mut abb_ffmpeg::Input,
    packet: &mut abb_ffmpeg::Packet,
    is_stopped: &impl Fn() -> bool,
) -> Result<bool> {
    if is_stopped() {
        return Err(MediaError::cancelled());
    }
    input
        .read_packet(packet)
        .map_err(|error| failure("reading audio", error))
}

fn packet_fraction(
    pts: Option<i64>,
    time_base: abb_ffmpeg::Rational,
    duration_seconds: f64,
) -> Option<f32> {
    if duration_seconds <= 0.0 || time_base.denominator == 0 {
        return None;
    }
    let seconds = pts? as f64 * f64::from(time_base.numerator) / f64::from(time_base.denominator);
    Some((seconds / duration_seconds).clamp(0.0, 1.0) as f32)
}

#[cfg(test)]
#[path = "stream_copy_tests.rs"]
mod tests;
